//! In-process commands for a live window.
//!
//! `REMOTIF_E2E=1` listens on 127.0.0.1:47321 and injects those commands on the
//! window's own thread. Nothing here activates the window, moves the cursor,
//! or captures the pointer.
//! An explicit `REMOTIF_E2E_PORT` selects another loopback port for isolated
//! parallel app smoke; invalid values disable the listener instead of falling back.

use super::*;
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{Mutex, mpsc},
    time::Duration,
};

/// Explicit loopback address takes precedence; malformed overrides disable E2E.
fn address() -> Option<std::net::SocketAddr> {
    if let Ok(value) = std::env::var("REMOTIF_E2E_ADDR") {
        return value.parse::<std::net::SocketAddr>().ok()
            .filter(|address| address.ip().is_loopback() && address.port() >= 1024);
    }
    let port = match std::env::var("REMOTIF_E2E_PORT") {
        Ok(value) => match value.parse::<u16>() {
            Ok(port) if port >= 1024 => port,
            _ => { eprintln!("Invalid REMOTIF_E2E_PORT; E2E listener disabled"); return None; }
        },
        Err(std::env::VarError::NotPresent) => 47321,
        Err(_) => return None,
    };
    Some(std::net::SocketAddr::from(([127, 0, 0, 1], port)))
}

#[cfg(feature = "perf")]
#[path = "e2e_perf.rs"]
mod perf;

struct Job {
    line: String,
    reply: mpsc::Sender<String>,
}

fn sender() -> &'static Mutex<Option<mpsc::Sender<Job>>> {
    static TX: Mutex<Option<mpsc::Sender<Job>>> = Mutex::new(None);
    &TX
}

pub fn enabled() -> bool {
    std::env::var("REMOTIF_E2E").ok().as_deref() == Some("1")
}

pub fn start(window: &mut Window, cx: &mut Context<TvApp>) {
    let (tx, rx) = mpsc::channel();
    *sender().lock().expect("e2e sender") = Some(tx);
    std::thread::Builder::new()
        .name("remotif-e2e".into())
        .spawn(listen)
        .expect("e2e listener");
    let handle = window
        .window_handle()
        .downcast::<TvApp>()
        .expect("e2e window");
    cx.spawn(async move |_this, cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(30))
                .await;
            let mut jobs = Vec::new();
            while let Ok(job) = rx.try_recv() {
                jobs.push(job);
                if jobs.len() == 8 {
                    break;
                }
            }
            if jobs.is_empty() {
                continue;
            }
            if handle
                .update(cx, |view, window, cx| {
                    for job in jobs {
                        let answer = view.apply_command(&job.line, window, cx);
                        let _ = job.reply.send(answer);
                    }
                })
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
}

fn listen() {
    let Some(addr) = address() else { return };
    let Ok(listener) = TcpListener::bind(addr) else {
        eprintln!("e2e listener could not bind {addr}");
        return;
    };
    eprintln!("e2e listener on {addr}");
    for conn in listener.incoming() {
        let Ok(conn) = conn else { continue };
        let Ok(peer) = conn.peer_addr() else { continue };
        if !peer.ip().is_loopback() {
            continue;
        }
        let _ = answer(conn);
    }
}

fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut line = String::new();
    BufReader::new(stream.try_clone()?).read_line(&mut line)?;
    let (reply_tx, reply_rx) = mpsc::channel();
    let Some(tx) = sender().lock().expect("e2e sender").clone() else {
        writeln!(stream, "not-ready")?;
        return Ok(());
    };
    if tx
        .send(Job {
            line: line.trim().to_string(),
            reply: reply_tx,
        })
        .is_err()
    {
        writeln!(stream, "closed")?;
        return Ok(());
    }
    let answer = reply_rx
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or_else(|_| "timeout".into());
    writeln!(stream, "{answer}")?;
    Ok(())
}

impl TvApp {
    fn apply_command(&mut self, line: &str, window: &mut Window, cx: &mut Context<Self>) -> String {
        let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
        #[cfg(debug_assertions)]
        if verb.starts_with("kit-") {
            return self.kit_command(verb, rest, window, cx);
        }
        match verb {
            "ping" => "pong".into(),
            "window-state" => {
                let bounds = window.window_bounds().get_bounds();
                let content = crate::chrome::content_viewport(window);
                serde_json::json!({"maximized":window.is_maximized(),"fullscreen":window.is_fullscreen(),
                    "decorations":format!("{:?}",window.window_decorations()),
                    "bounds":[f32::from(bounds.origin.x),f32::from(bounds.origin.y),f32::from(bounds.size.width),f32::from(bounds.size.height)],
                    "content":[f32::from(content.width),f32::from(content.height)]}).to_string()
            },
            "stream-status" => {
                let state = self.mirror.shared.lock().unwrap();
                let input_ready = state.is_fresh()
                    && state.latest.as_ref().is_some_and(|f| f.id == self.preview_id);
                serde_json::json!({
                    "status": format!("{:?}", state.status),
                    "fresh": state.is_fresh(),
                    "frame_id": state.latest.as_ref().map(|f| f.id),
                    "frame_age_ms": state.last_frame_at.map(|at| at.elapsed().as_millis()),
                    "quality_level": state.level,
                    "displayed_frame_id": self.preview_id,
                    "retained_image": self.live_image.is_some(),
                    "window_visible": window.is_visible(),
                    "fresh_displayed_frame": input_ready,
                }).to_string()
            },
            "window-activate" => {window.activate_window();"owned-window-activated".into()},
            "knowledge-state" => serde_json::json!({
                "selected":self.knowledge_profile,
                "reports":tvadb::knowledge::catalog().ok().map(|c|c.profiles.len()),
                "source":tvadb::knowledge::catalog().ok().and_then(|c|c.profile(&self.knowledge_profile)).map(|p|&p.source),
                "source_offset_y":f32::from(self.knowledge_scroll.offset().y),
                "read_only":true,
            }).to_string(),
            #[cfg(feature = "perf")]
            "perf-start" => perf::start(window, cx),
            #[cfg(feature = "perf")]
            "perf-report" => perf::report(window),
            "pointer" | "wheel" => pointer_command(verb, rest, window, cx),
            "designs-state" => self.designs_diagnostic(cx).to_string(),
            "designer-state" => {
                let bounds = self.designer.stage.get();
                serde_json::json!({
                    "editing": self.designer.editing,
                    "dirty": self.designer.dirty(),
                    "origin": self.designer.origin_label(),
                    "document": self.designer.editor.as_ref().map(|e| e.doc()),
                    "selected": self.designer.editor.as_ref().and_then(|e| e.selected.as_ref()),
                    "stage": [f32::from(bounds.origin.x), f32::from(bounds.origin.y), f32::from(bounds.size.width), f32::from(bounds.size.height)],
                }).to_string()
            }
            "designer-open" => {
                self.focus.focus(window, cx);
                window.dispatch_action(Box::new(crate::designer::DesignerOpen { design: rest.into() }), cx);
                "designer-open-requested".into()
            }
            "viewport" => {
                let values = rest.split_whitespace().filter_map(|s|s.parse::<f32>().ok()).collect::<Vec<_>>();
                if values.len()!=2 {return "viewport width height".into();}
                window.resize(size(px(values[0].clamp(960.,1920.)),px(values[1].clamp(640.,1200.))));
                "viewport-requested".into()
            },
            "page" => {
                if self.settings {
                    "Settings".into()
                } else {
                    self.studio.page.label().into()
                }
            }
            "nav" => self.navigate_command(rest, window, cx),
            // The same action the "Confirm design" button dispatches, for driving a pending MCP design
            // review in an isolated test window (debug builds with REMOTIF_E2E=1 only).
            #[cfg(debug_assertions)]
            "design-confirm" => {
                if self.agent_bridge.design_pending.is_none() { return "no design review is pending".into(); }
                window.dispatch_action(Box::new(DesignConfirm), cx);
                "design-confirm-dispatched".into()
            },
            // The same action the "Confirm options" button dispatches (debug builds with REMOTIF_E2E=1 only).
            #[cfg(debug_assertions)]
            "options-confirm" => {
                if self.agent_bridge.options_pending.is_none() { return "no widget options review is pending".into(); }
                window.dispatch_action(Box::new(OptionsConfirm), cx);
                "options-confirm-dispatched".into()
            },
            // The same action the "Confirm save"/"Confirm delete" button dispatches (debug builds with REMOTIF_E2E=1 only).
            #[cfg(debug_assertions)]
            "saved-confirm" => {
                if self.agent_bridge.saved_pending.is_none() { return "no saved design review is pending".into(); }
                window.dispatch_action(Box::new(SavedConfirm), cx);
                "saved-confirm-dispatched".into()
            },
            "agent-panel" => {self.focus.focus(window,cx);window.dispatch_action(Box::new(AgentToggle),cx);"agent-panel-toggled".into()},
            "composer-catalog" => serde_json::json!({
                "checked":self.agent.discovery_checked,"busy":self.agent.discovery_busy,"error":self.agent.discovery_error,
                "providers":self.agent.catalog.providers,
                "models":self.agent.catalog.models.iter().map(|m|serde_json::json!({"provider":m.provider,"name":m.name,"eligible":m.eligible,"reason":m.reason,"host_tools":m.host_tools,"options":m.selection["options"]})).collect::<Vec<_>>(),
                "host_mcp":self.agent.catalog.host_mcp,"native_tools":self.agent.catalog.native_tools,
            }).to_string(),
            "agent-view" => serde_json::json!({"docked":self.agent_docked,"page":self.studio.page.label(),"settings":self.settings,"composer_busy":self.agent.composer_busy,"picker_open":self.agent.picker_open,"model_review":self.agent.model_review,"access_message":self.agent.access_message,"model":self.agent.selected_model,"selected_identity":self.agent.selected_model_identity(),"home_pending":self.agent_bridge.home_pending.is_some(),"cleanup_pending":self.agent_bridge.pending.is_some(),"design_pending":self.agent_bridge.design_pending.is_some(),"review_pending":self.agent_bridge.has_pending_review(),"drafting":self.motif_drafting(),"window_active":window.is_window_active(),"window_visible":window.is_visible(),"visual_permission_prompt":self.visual_edit_control.has_prompt()}).to_string(),
            "composer-threads" => self.agent.thread_state().to_string(),
            "motif-run-status" => self.agent.run.diagnostic().to_string(),
            #[cfg(debug_assertions)]
            "motif-run-toggle" => {window.dispatch_action(Box::new(ComposerToggleRun),cx); "toggled".into()},
            #[cfg(debug_assertions)]
            "motif-run-fixture" => {
                if self.agent.composer_busy || self.agent_bridge.pending.is_some() || self.agent_bridge.home_or_design_pending() || self.agent.native_approval.is_some() {
                    return "Fixture refused: a real run or review is active.".into();
                }
                self.focus.focus(window,cx);
                if rest == "clear" {self.agent.run=crate::motif_run::Run::default();cx.notify();return "fixture-cleared".into();}
                if !matches!(rest,"working"|"approval"|"completed"|"error"|"cancelled") {return "Choose working, approval, completed, error, cancelled or clear.".into();}
                self.agent.run.start("GPT-6.1-Sol · event fixture".into());
                self.agent.run.fixture=true;
                self.agent.run.started=Some(std::time::Instant::now()-Duration::from_secs(8));
                self.agent.run.observe("read_setup · completed");
                self.agent.run.observe("read_home · completed");
                self.agent.run.observe("preview_design · running");
                match rest {
                    "approval" => self.agent.run.phase="Review fixture",
                    "completed" => {self.agent.run.observe("preview_design · completed");self.agent.run.finish(false,true);},
                    "error" => {self.agent.run.observe("preview_design · failed");self.agent.run.finish(false,false);},
                    "cancelled" => self.agent.run.finish(true,false),
                    _=>{}
                }
                self.agent.run.toggle(); cx.notify(); "fixture-loaded-no-execution".into()
            },

            "device-data" => {
                let state=self.runtime.state();
                serde_json::json!({"health_ready":!self.runtime.health_text.lock().unwrap().is_empty(),"apps_ready":!self.runtime.apps_text.lock().unwrap().is_empty(),"animations":self.runtime.animation_text.lock().unwrap().clone(),"home_ready":self.connected_data.home.lock().unwrap().as_ref().is_some_and(Result::is_ok),"debloat_reading":state.debloat.reading,"debloat_apps":state.debloat.inventory.as_ref().map(|i|i.apps.iter().filter(|a|a.blocked.is_none()).map(|a|a.package.clone()).collect::<Vec<_>>()),"debloat_message":state.debloat.message,"cleanup_ready":state.cleanup.inventory.is_some(),"cleanup_message":state.cleanup.message}).to_string()
            },
            "composer-draft" => {
                if !rest.is_empty() {self.composer_input.update(cx,|field,cx| {field.set_content(rest,cx);field.focus_handle(cx).focus(window,cx);});}
                serde_json::json!({"text":self.composer_input.read(cx).content()}).to_string()
            },
            "composer-picker" => {window.dispatch_action(Box::new(ComposerToggleModels),cx);"model-picker-toggled".into()},
            "command-query" => {self.command.update(cx, |menu,cx| menu.set_query(rest,cx));"query-set".into()},
            "github-status" => serde_json::json!({"managed_accounts":false,"prompt_driven":true}).to_string(),
            "key" => self.key_command(rest, window, cx),
            // Debug-only: a real press, released, so focused controls see the
            // same keyboard activation an operating system delivers.
            #[cfg(debug_assertions)]
            "keypress" => {
                let Ok(keystroke) = Keystroke::parse_with_os(rest, cx.platform_info().os) else {
                    return format!("bad key {rest}");
                };
                let up = keystroke.clone();
                window.defer(cx, move |window, cx| {
                    window.dispatch_event(
                        PlatformInput::KeyDown(KeyDownEvent {
                            keystroke,
                            is_held: false,
                            prefer_character_input: false,
                        }),
                        cx,
                    );
                    window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: up }), cx);
                });
                "ok".into()
            }
            "click" => self.click_command(rest, window, cx),
            "backup" => {
                self.runtime.save_first_backup();
                "backup-started".into()
            }
            "checkpoint" => {
                self.runtime.save_restore_point();
                "checkpoint-started".into()
            }
            "restore" => {
                let state = self.runtime.state();
                let device = state
                    .selected_device
                    .and_then(|i| state.devices.get(i))
                    .map(|tv| tv.id.clone())
                    .unwrap_or_default();
                match self.runtime.restore_session(&crate::runtime::BackupId {
                    device,
                    session: rest.trim().to_string(),
                }) {
                    Ok(()) => "restore-started".into(),
                    Err(error) => error,
                }
            }
            "backup?" => format!("{:?}", self.runtime.state().first_backup),
            "backups" => serde_json::json!({
                "setup": self.runtime.saved_backup().map(|backup| backup.session),
                "checkpoint": self.runtime.saved_restore_point().map(|backup| backup.session),
                "first": format!("{:?}", self.runtime.state().first_backup),
            })
            .to_string(),
            "status" => {
                let state = self.runtime.state();
                serde_json::json!({
                    "busy": state.busy,
                    "phase": format!("{:?}", state.phase),
                    "status": self.private_text(&state.status),
                    "note": self.private_text(self.runtime.note.lock().unwrap().clone()),
                })
                .to_string()
            }
            "pushhome" => {
                self.runtime.push_home(false);
                "push-started".into()
            }
            "undohome" => {
                self.runtime.push_home(true);
                "undo-started".into()
            }
            "dns" => {
                self.runtime.apply_adguard();
                "dns-started".into()
            }
            "dns-undo" => {
                self.runtime.undo_adguard();
                "dns-undo-started".into()
            }
            "note" => self.runtime.note.lock().unwrap().clone(),
            "clock" => {
                if rest.is_empty() {
                    crate::tv_controls::format_clock(&crate::tv_controls::load_clock())
                } else {
                    self.runtime.set_clock(rest);
                    "clock-started".into()
                }
            }
            "install" => {
                if self.studio.apk_review_loading {
                    return "review-busy".into();
                }
                let path = rest.trim();
                if path.is_empty() || !path.to_ascii_lowercase().ends_with(".apk") {
                    return "Choose one .apk file to review.".into();
                }
                if let Err(error) = std::fs::write(crate::tv_controls::queue_apk_path(), path) {
                    return format!("Could not queue APK: {error}");
                }
                window.dispatch_action(Box::new(InstallQueuedApk), cx);
                "install-review-requested".into()
            }
            "install-confirm" => {
                if !rest.trim().is_empty() {
                    return "Confirmation accepts the reviewed file only; no path argument.".into();
                }
                if self.studio.apk_review_loading || self.studio.apk_review.is_none() {
                    return "no-ready-review".into();
                }
                window.dispatch_action(Box::new(ConfirmApkInstall), cx);
                "install-confirm-requested".into()
            }
            "install-cancel" => {
                window.dispatch_action(Box::new(CancelApkInstall), cx);
                "install-cancel-requested".into()
            }
            "install-status" => {
                if self.studio.apk_review_loading {
                    "loading".into()
                } else if let Some(review) = &self.studio.apk_review {
                    format!(
                        "review package={} sha256={} bytes={}",
                        review.package, review.sha256, review.bytes
                    )
                } else {
                    "none".into()
                }
            }
            "install-undo" => {
                self.runtime.undo_apk();
                "install-undo-started".into()
            }
            "clock-due" => {
                let mut parts = rest.split_whitespace();
                let day = parts.next().unwrap_or("");
                let hour = parts.next().unwrap_or("0").parse().unwrap_or(0);
                let minute = parts.next().unwrap_or("0").parse().unwrap_or(0);
                if crate::tv_controls::clock_is_due(
                    &crate::tv_controls::load_clock(),
                    day,
                    hour,
                    minute,
                ) {
                    "due".into()
                } else {
                    "not-due".into()
                }
            }
            "remote" => {
                self.runtime.send_key(rest);
                "remote-started".into()
            }
            // Debug-only: land the shell on the app's own demo TV so the
            // titlebar controls can be smoked without any TV I/O.
            #[cfg(debug_assertions)]
            "demo-shell" => {
                if !self.dev_mode {
                    return "dev-mode-only".into();
                }
                self.runtime.demo_stage(Phase::Found);
                self.poll_preview();
                self.onboarded = true;
                self.studio.page = studio::Page::Home;
                cx.notify();
                "demo-shell-ready".into()
            }
            // Debug-only: the visual capture and the smoke run open and close
            // the titlebar panel without a pointer or a real TV.
            #[cfg(debug_assertions)]
            "remote-popover" => {
                let state = self.runtime.state();
                match rest.trim() {
                    "open" => {
                        if !self.remote_popover_allowed(&state) {
                            return "blocked".into();
                        }
                        self.remote_popover.open = true;
                        self.remote_popover.follow(true, cx.reduce_motion());
                        cx.notify();
                        "remote-popover-open".into()
                    }
                    "close" => {
                        self.remote_popover.close();
                        cx.notify();
                        "remote-popover-closed".into()
                    }
                    "focus" => {
                        self.remote_focus.focus(window, cx);
                        "remote-popover-focused".into()
                    }
                    "" | "toggle" => {
                        self.toggle_remote(&state, cx);
                        format!(
                            "remote-popover-{}",
                            if self.remote_popover.open {
                                "open"
                            } else {
                                "closed"
                            }
                        )
                    }
                    _ => "remote-popover open|close|toggle".into(),
                }
            }
            #[cfg(debug_assertions)]
            "remote-popover-state" => {
                let state = self.runtime.state();
                let anchor = self.remote_anchor.get();
                let reason = self.remote_blocked_reason(&state);
                serde_json::json!({
                    "open": self.remote_popover.open,
                    "reveal": self.remote_popover.value(),
                    "focused": self.remote_focus.is_focused(window),
                    "enabled": reason.is_none(),
                    "reason": reason,
                    "tv": self.tv_name(&state),
                    "demo": state.demo,
                    "anchored": anchor.is_some(),
                    "anchor": anchor.map(|b| [
                        f32::from(b.origin.x),
                        f32::from(b.origin.y),
                        f32::from(b.size.width),
                        f32::from(b.size.height),
                    ]),
                    "last": self.remote_popover.last.as_ref().map(|(label, _)| label.clone()),
                    "note": self.private_text(self.runtime.note.lock().unwrap().clone()),
                    "page": self.studio.page.label(),
                })
                .to_string()
            }
            "type" => {
                self.runtime.send_text(rest);
                "type-started".into()
            }
            "snappier" => {
                self.runtime.snappier(false);
                "snappier-started".into()
            }
            "undosnappier" => {
                self.runtime.snappier(true);
                "undosnappier-started".into()
            }
            "health" => {
                self.runtime.read_health();
                "health-started".into()
            }
            "apps" => {
                self.runtime.read_apps();
                "apps-started".into()
            }
            "trim" => {
                self.runtime.trim_caches();
                "trim-started".into()
            }
            "shot" => {
                self.runtime.capture_still();
                "shot-started".into()
            }
            "clip" => {
                self.runtime.capture_clip();
                "clip-started".into()
            }
            "devices" => self
                .runtime
                .state()
                .devices
                .iter()
                .map(|tv| format!("{} {}", tv.state, tv.id))
                .collect::<Vec<_>>()
                .join(","),
            "ask" => {self.composer_follow.follow();match self.agent.start_prompt(rest.trim()) { Ok(()) => "ask-started".into(), Err(e) => e }},
            "composer-models" => serde_json::Value::Array(self.agent.catalog.models.iter().enumerate().map(|(i,m)| serde_json::json!({"index":i,"name":m.name,"provider":m.provider,"eligible":m.eligible,"reason":m.reason,"tv_tools":m.host_tools,"declared":m.declared,"paid":m.paid})).collect()).to_string(),
            "composer-notices" => serde_json::to_string(&self.agent.catalog.notices).unwrap_or_else(|_| "[]".into()),
            "composer-groups" => {
                let groups = self.agent.model_groups().into_iter().map(|(provider, indexes)| {
                    let label = crate::composer::provider_label(&provider).to_string();
                    let ready = indexes.iter().filter(|&&index| self.agent.catalog.models.get(index).is_some_and(|model| model.eligible && model.host_tools)).count();
                    let models = indexes.iter().filter_map(|&index| self.agent.catalog.models.get(index).map(|model| serde_json::json!({
                        "index": index, "name": model.name, "selectable": model.eligible,
                        "tv_ready": model.eligible && model.host_tools, "note": crate::agent_page::model_status(model)
                    }))).collect::<Vec<_>>();
                    serde_json::json!({"provider": provider, "label": label, "ready": ready, "total": indexes.len(), "models": models})
                }).collect::<Vec<_>>();
                serde_json::Value::Array(groups).to_string()
            },
            "composer-filter" => {
                self.agent.model_query = rest.trim().to_string();
                cx.notify();
                format!("filtered {} groups", self.agent.model_groups().len())
            },
            "composer-select" => match rest.trim().parse::<usize>() { Ok(i) => {let changed=self.agent.selected_model!=Some(i);match self.agent.select_model(i) {Ok(())=>{if changed && self.agent.selected_model==Some(i) {self.agent_bridge.cancel();}cx.notify();if self.agent.selected_model==Some(i) {"model-selected".into()} else {"model-details-opened".into()}},Err(e)=>e}},Err(_)=>"Pass a model index.".into()},
            "composer-mode" => "mode-automatic".into(),
            "composer-approval" => match rest.trim() {
                "allow" | "decline" => {window.dispatch_action(Box::new(ComposerApproval {approval_id:self.agent.native_approval.as_ref().map(|a|a.id.clone()).unwrap_or_default(),allow:rest.trim()=="allow"}),cx);"approval-response-sent".into()},
                _ => serde_json::json!({"pending":self.agent.native_approval.is_some(),"action":self.agent.native_approval.as_ref().map(|a|&a.action),"detail":self.agent.native_approval.as_ref().map(|a|&a.detail)}).to_string(),
            },
            "composer-stop" => {window.dispatch_action(Box::new(ComposerStop),cx);"stop-requested".into()},
            "composer-new" => {if self.agent.composer_busy {"Wait for the current request to finish.".into()}else{window.dispatch_action(Box::new(ComposerNew),cx);"new-conversation".into()}},
            "home-confirm" => {self.focus.focus(window,cx);window.dispatch_action(Box::new(HomeConfirm),cx);"home-confirm-requested".into()},
            "home-cancel" => {self.focus.focus(window,cx);window.dispatch_action(Box::new(HomeCancel),cx);"home-cancel-requested".into()},
            "home-status" => serde_json::json!({"pending":self.agent_bridge.home_pending.is_some(),"plan":self.agent_bridge.home_plan.as_ref().map(|p|&p.id),"busy":self.agent_bridge.busy,"message":self.agent_bridge.message}).to_string(),
            "composer-scroll" => {
                if rest=="latest" {self.composer_follow.follow();}
                else if let Ok(y)=rest.parse::<f32>() {self.agent_scroll.set_offset(point(px(0.),px(-y.max(0.))));}
                cx.notify();
                let bounds=self.agent_scroll.bounds();
                serde_json::json!({"offset":f32::from(self.agent_scroll.offset().y),"max":f32::from(self.agent_scroll.max_offset().y),"following":self.composer_follow.following(),"top":f32::from(bounds.origin.y),"bottom":f32::from(bounds.bottom())}).to_string()
            },
            "scroll" => {let y=rest.parse::<f32>().unwrap_or(0.).clamp(0.,10000.);self.workspace_scroll.set_offset(point(px(0.),px(-y)));cx.notify();"scrolled".into()},
            "reply" => {
                let state = if self.agent.composer_busy {
                    "busy"
                } else if self.agent.composer_failed {
                    "error"
                } else {
                    "ready"
                };
                format!(
                    "{state} {}",
                    self.agent.composer_reply.replace(['\n', '\r'], " ")
                )
            }
            "composer-refresh" => {
                self.agent.start_discovery();
                cx.notify();
                "checking-connections".into()
            }
            "composer-status" => {
                let status = if self.agent.discovery_busy {
                    "checking"
                } else if self.agent.discovery_error.is_some() {
                    "error"
                } else if self.agent.discovery_checked {
                    "ready"
                } else {
                    "unchecked"
                };
                format!(
                    "{status} providers={} {}",
                    self.agent.providers.join(","),
                    self.agent.discovery_error.as_deref().unwrap_or("")
                )
            }
            "agent" => format!(
                "pending={} busy={} {}",
                self.agent_bridge.pending.is_some(),
                self.agent_bridge.busy,
                self.agent_bridge.message
            ),
            "agent-undo" => {
                let Some(snapshot_id) = self.agent_bridge.undo.as_ref().map(|undo| undo.id.clone()) else {return "no-recovery".into();};
                window.dispatch_action(Box::new(AgentUndo {snapshot_id}),cx);
                "undo-confirm-requested".into()
            },
            "agent-check" => {window.dispatch_action(Box::new(AgentCheckRecovery),cx);"recheck-requested".into()},
            "agent-confirm" => {
                let Some(id) = self
                    .agent_bridge
                    .pending
                    .as_ref()
                    .map(|pending| pending.plan.id.clone())
                else {
                    return "no-plan".into();
                };
                self.agent_bridge.confirm(&self.runtime, &id);
                format!("confirm {id}")
            }
            _ => format!("unknown {verb}"),
        }
    }

    fn navigate_command(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> String {
        // A clicked control can leave no GPUI keyboard focus. Route shell actions
        // through our root without activating the operating-system window.
        self.focus.focus(window, cx);
        if name.eq_ignore_ascii_case("Settings") {
            window.dispatch_action(Box::new(Settings), cx);
            return "ok Settings".into();
        }
        let Some(page) = studio::Page::all().find(|page| {
            page.label().eq_ignore_ascii_case(name) || page.rail_label().eq_ignore_ascii_case(name)
        }) else {
            return format!("unknown page {name}");
        };
        window.dispatch_action(Box::new(Navigate { page }), cx);
        format!("ok {}", page.label())
    }

    fn key_command(&mut self, spec: &str, window: &mut Window, cx: &mut Context<Self>) -> String {
        let Ok(keystroke) = Keystroke::parse_with_os(spec, cx.platform_info().os) else {
            return format!("bad key {spec}");
        };
        // Dispatch after releasing TvApp's command-handler borrow. Input
        // listeners update the same entity and must not be called recursively.
        window.defer(cx, move |window, cx| {
            window.dispatch_keystroke(keystroke, cx);
        });
        "ok".into()
    }

    fn click_command(&mut self, spec: &str, window: &mut Window, cx: &mut Context<Self>) -> String {
        let Some((x, y)) = spec.split_once(' ') else {
            return "click x y".into();
        };
        let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>()) else {
            return "click x y".into();
        };
        let position = point(px(x), px(y));
        window.defer(cx, move |window, cx| {
            window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers: Modifiers::none(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            window.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers: Modifiers::none(),
                    click_count: 1,
                }),
                cx,
            );
        });
        "ok".into()
    }
}

/// Exercise the same hit testing, scrolling and drag handlers as native input,
/// without moving or capturing the operating-system pointer.
fn pointer_command(verb: &str, rest: &str, window: &mut Window, cx: &mut App) -> String {
    let mut parts = rest.split_whitespace();
    let kind = if verb == "pointer" {
        parts.next().unwrap_or("")
    } else {
        "wheel"
    };
    let values = parts.map(str::parse::<f32>).collect::<Result<Vec<_>, _>>();
    let Ok(values) = values else {
        return "invalid coordinates".into();
    };
    if values.len() != if kind == "wheel" { 3 } else { 2 }
        || values.iter().any(|v| !v.is_finite() || v.abs() > 10000.)
    {
        return "pointer move|drag|down|up x y; wheel x y delta_y".into();
    }
    let position = point(px(values[0]), px(values[1]));
    let event = match kind {
        "move" | "drag" => PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: (kind == "drag").then_some(MouseButton::Left),
            modifiers: Modifiers::none(),
        }),
        "down" => PlatformInput::MouseDown(MouseDownEvent {
            position,
            button: MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        }),
        "up" => PlatformInput::MouseUp(MouseUpEvent {
            position,
            button: MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count: 1,
        }),
        "wheel" => PlatformInput::Scroll(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.), px(values[2]))),
            ..Default::default()
        }),
        _ => return "unknown pointer event".into(),
    };
    window.defer(cx, move |window, cx| {
        window.dispatch_event(event, cx);
    });
    "ok".into()
}
