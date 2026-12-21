//! Development-only, in-process action driver and native DirectX frame readback.
use super::*;
use std::path::PathBuf;
fn option(name: &str) -> Option<String> {
    let args = std::env::args().collect::<Vec<_>>();
    args.windows(2).find(|p| p[0] == name).map(|p| p[1].clone())
}
/// Development-only native scene scale; no bitmap resizing. The platform target
/// is enlarged while the root retains the requested logical viewport.
pub fn scale() -> f32 {
    if !requested() {
        return 1.;
    }
    option("--scale")
        .map(|v| v.parse::<f32>().expect("numeric scale"))
        .unwrap_or(1.)
}
pub fn logical_viewport() -> Option<Size<Pixels>> {
    if !requested() {
        return None;
    }
    let value = option("--viewport").unwrap_or_else(|| "1280x720".into());
    let (w, h) = value.split_once('x').expect("WIDTHxHEIGHT");
    Some(size(px(w.parse().unwrap()), px(h.parse().unwrap())))
}
fn prepare(window: &mut Window) {
    let scale = scale();
    assert!(
        [1., 1.25, 1.5].contains(&scale),
        "scale must be 1, 1.25 or 1.5"
    );
    window.set_scale_factor(scale);
}
pub fn requested() -> bool {
    std::env::args().any(|a| {
        matches!(
            a.as_str(),
            "--capture"
                | "--capture-flow"
                | "--capture-shell"
                | "--capture-connected"
                | "--capture-designer"
                | "--capture-pages"
                | "--capture-community"
        )
    })
}
pub fn start(handle: WindowHandle<TvApp>, cx: &mut App) {
    if let Some(directory) = option("--capture-pages") {
        start_pages(handle, PathBuf::from(directory), cx);
        return;
    }
    if let Some(directory) = option("--capture-community") {
        start_community(handle, PathBuf::from(directory), cx);
        return;
    }
    if let Some(directory) = option("--capture-designer") {
        crate::designer_capture::start(handle, PathBuf::from(directory), cx);
        return;
    }
    if let Some(directory) = option("--capture-shell").or_else(|| option("--capture-connected")) {
        start_real_shell(handle, PathBuf::from(directory), cx);
        return;
    }
    if let Some(directory) = option("--capture-flow") {
        start_flow(handle, PathBuf::from(directory), cx);
        return;
    }
    let path = PathBuf::from(option("--capture").expect("--capture requires a PNG path"));
    let state = option("--state").unwrap_or_else(|| "searching".into());
    if state.starts_with("review-") {
        assert_eq!(
            runtime::review_access(),
            runtime::DeviceAccess::Offline,
            "review captures require --review-shell"
        );
    }
    let before = option("--before").map(PathBuf::from);
    let after = option("--after").map(PathBuf::from);
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(200))
            .await;
        cx.update_window(handle.into(), |_, window, cx| {
            if let Some(value) = option("--viewport") {
                let (w, h) = value.split_once('x').expect("WIDTHxHEIGHT");
                window.resize(size(
                    px(w.parse::<f32>().unwrap() * scale()),
                    px(h.parse::<f32>().unwrap() * scale()),
                ));
            }
            prepare(window);
            window.draw(cx).clear(cx);
            let action: Box<dyn Action> = match state.as_str() {
                "found" => Box::new(DemoFound),
                "applying" => Box::new(DemoApplying),
                "done" | "privacy-log" => Box::new(DemoDone),
                "restore" | "settings-restoring" => Box::new(DemoRestoring),
                "settings-backup" | "restore-result" => Box::new(DemoDone),
                "settings-busy" => Box::new(DemoApplying),
                "review-connect" | "review-feedback" => Box::new(ChooseBrand{index:0}),
                "all-apps" => Box::new(DemoFound),
                "customize" | "items" | "settings" | "settings-blur" | "settings-reveal" | "advanced" | "manual" | "commands" | "confirmation" | "notice" | "tooltip" | "privacy-tooltip" | "settings-focus" | "settings-pressed" | "caption-close-hover" | "caption-close-pressed" | "motion-check" | "titlebar-hover" | "panel-motion" | "remote-popover" => Box::new(DemoFound),
                name if name.starts_with("agent-") => Box::new(DemoFound),
                name if name.starts_with("presets-") => Box::new(DemoFound),
                name if name.starts_with("mirror-") => Box::new(DemoFound),
                name if name.starts_with("custom-") => Box::new(DemoFound),
                name if name.starts_with("page-") || name.starts_with("shell-") || name.starts_with("theme-") => Box::new(DemoFound),
                name if name.starts_with("debloat-") => Box::new(DemoFound),
                name if name.starts_with("cleanup-") => Box::new(DemoFound),
                name if name.starts_with("manual-route-") => Box::new(DemoFound),
                "design-system" => Box::new(DesignSystem),
                name if SCENARIOS.contains(&name) => Box::new(PreviewState { name: name.into() }),
                _ => Box::new(DemoSearching),
            };
            window.dispatch_action(action, cx);
            if state.starts_with("agent-") {
                window.dispatch_action(Box::new(AgentOpen), cx);
                if state == "agent-freeform" { window.dispatch_action(Box::new(AgentFreeform), cx); }
                if state == "agent-copied" { window.dispatch_action(Box::new(AgentCopy), cx); }
                if state == "agent-commands" {
                    window.dispatch_action(Box::new(AdvancedMode),cx);
                    window.dispatch_action(Box::new(Commands),cx);
                }
            }
            if state == "customize" || state == "items" || state=="all-apps" || state.starts_with("custom-") {
                window.dispatch_action(Box::new(Customize), cx);
            }
            if ["settings","settings-blur","settings-reveal","privacy-tooltip","advanced","manual","settings-backup","settings-busy","settings-restoring","restore-result"].contains(&state.as_str()) {
                window.dispatch_action(Box::new(Settings), cx);
            }
            if state == "advanced" || state == "manual" || state == "items" {
                window.dispatch_action(Box::new(AdvancedMode), cx);
            }
            if state == "manual" {
                window.dispatch_action(Box::new(Settings), cx);
                window.dispatch_action(Box::new(ManualConnection), cx);
            }
            if state.starts_with("manual-route-") {
                window.dispatch_action(Box::new(Settings), cx);
                window.dispatch_action(Box::new(AdvancedMode), cx);
                window.dispatch_action(Box::new(ManualConnection), cx);
            }
            if state.starts_with("setup-") {
                window.dispatch_action(Box::new(ChooseBrand { index: 0 }), cx);
                let step: usize = state
                    .trim_start_matches("setup-")
                    .parse()
                    .expect("setup step 1..4");
                for _ in 1..step {
                    window.dispatch_action(Box::new(SetupNext), cx);
                }
            }
            if state=="all-apps" {window.dispatch_action(Box::new(BrowseApps),cx);}
            // Shell pages and the pending → confirm → run flow, all local preview data.
            if let Some(label) = state.strip_prefix("page-") {
                let page = studio::Page::all()
                    .find(|page| page.label().to_lowercase().replace([' ', '&'], "") == label)
                    .expect("page-<label> names a shell page");
                window.dispatch_action(Box::new(Navigate { page }), cx);
            }
            if state.starts_with("shell-") && !matches!(state.as_str(), "shell-switcher" | "shell-palette" | "shell-first-backup" | "shell-backup-confirm") {
                window.dispatch_action(Box::new(QuickAction { id: "ads".into() }), cx);
                window.dispatch_action(Box::new(QuickAction { id: "movie".into() }), cx);
                window.dispatch_action(Box::new(Navigate { page: studio::Page::Privacy }), cx);
            }
            if state == "shell-tray" { window.dispatch_action(Box::new(ToggleTray), cx); }
            if matches!(state.as_str(), "shell-confirm" | "shell-run" | "shell-success" | "shell-failure" | "shell-hidden") {
                window.dispatch_action(Box::new(ReviewQueue), cx);
            }
            if state == "shell-failure" { window.dispatch_action(Box::new(QuickAction { id: "fail".into() }), cx); }
            if matches!(state.as_str(), "shell-run" | "shell-success" | "shell-failure" | "shell-hidden") {
                window.dispatch_action(Box::new(ConfirmApply), cx);
            }
            if state == "shell-switcher" { window.dispatch_action(Box::new(ToggleSwitcher), cx); }
            if state == "shell-hidden" { window.dispatch_action(Box::new(CloseRun), cx); }
            if state == "shell-first-backup" { window.dispatch_action(Box::new(AddTv), cx); }
            if state == "shell-backup-confirm" { window.dispatch_action(Box::new(Navigate { page: studio::Page::Backups }), cx); }
            if state == "shell-palette" { window.dispatch_action(Box::new(Commands), cx); }
            if state=="restore-result" {window.dispatch_action(Box::new(Restore),cx);}
            if state=="review-feedback" {
                for _ in 0..3 {window.dispatch_action(Box::new(SetupNext),cx);}
                window.dispatch_action(Box::new(Detect),cx);
            }
            if state == "confirmation" {window.dispatch_action(Box::new(ReviewChanges),cx);}
            if state=="cleanup-return-blur" || state=="cleanup-command-pane" {
                window.dispatch_action(Box::new(Settings),cx);
                window.dispatch_action(Box::new(AdvancedMode),cx);
                window.dispatch_action(Box::new(ToggleIp),cx);
            }
            if state.starts_with("cleanup-") {window.dispatch_action(Box::new(CleanupOpen),cx);}
            if state == "commands" {window.dispatch_action(Box::new(Commands),cx);}
            // "theme-<id>" drives the real Settings › Appearance switch, so a
            // capture proves the click path (apply + persist), not just the palette.
            if let Some(id) = state.strip_prefix("theme-") {
                if let Some(index) = crate::shell_theme::index_of(id) {
                    window.dispatch_action(Box::new(SetShellTheme { index }), cx);
                }
            }
            if state == "custom-preset" || state=="custom-toggled" {window.dispatch_action(Box::new(ToggleCategory{id:"telemetry".into(),enabled:false}),cx);}
            if state == "items" || state=="custom-empty" || state=="custom-long" {
                window.dispatch_action(
                    Box::new(ExpandCategory {
                        id: "manufacturer_content".into(),
                    }),
                    cx,
                );
            }
        })
        .expect("capture window available");
        handle
            .update(cx, |view, window, cx| {
                if state == "custom-pending" {
                    view.studio.cleanup_queued = true;
                    view.studio.tray_open = true;
                }
                if state.starts_with("shell-") && !matches!(state.as_str(), "shell-switcher" | "shell-palette" | "shell-first-backup" | "shell-backup-confirm") {
                    view.studio.page = studio::Page::Routines;
                    view.studio.propose("routine.kids", studio::Page::Routines, "Kids limits", "On", 10);
                    view.studio.tray_open = state == "shell-tray";
                    if state == "shell-confirm" { view.confirming = true; }
                    if matches!(state.as_str(), "shell-run" | "shell-success" | "shell-failure" | "shell-hidden") {
                        view.confirming = false;
                        view.preview_fail = state == "shell-failure";
                        view.start_run(view.queue(&view.runtime.state()), &view.runtime.state());
                        view.studio.sheet_hidden = state == "shell-hidden";
                    }
                }
                if state.starts_with("cleanup-") {
                    view.studio.page = studio::Page::Privacy;
                    view.cleanup.open = true;
                    view.customize = false;
                    let mut engine=crate::cleanup_runtime::demo_engine("192.0.2.44:5555");
                    if state=="cleanup-empty" {engine.transport.manufacturer=Some("Unsupported OEM".into());}
                    let inventory=engine.cleanup_inventory().unwrap();
                    let plan=tvadb::cleanup::Plan::new(inventory.clone(),vec!["com.sony.dtv.promos".into()],Some("dns.adguard-dns.com".into()));
                    let mut fixture=view.runtime.shared.lock().unwrap();
                    fixture.devices[0].id="192.0.2.44:5555".into();
                    fixture.cleanup.inventory=Some(inventory);
                    if state=="cleanup-preview" || state=="cleanup-confirm" || state=="cleanup-commands" {fixture.cleanup.preview=Some(plan.clone().unwrap());}
                    if state=="cleanup-undo" {fixture.cleanup.undo=Some(plan.unwrap());fixture.cleanup.inventory=None;fixture.cleanup.message="Cleanup verified. Undo restores this exact backup.".into();}
                    if state=="cleanup-error" {fixture.cleanup.error=true;fixture.cleanup.message="Could not finish saving your cleanup backup. No TV changes were made. Free disk space and try again.".into();fixture.cleanup.inventory=None;}
                    if state=="cleanup-loading" {fixture.busy=true;fixture.cleanup.inventory=None;fixture.cleanup.message="Reading supported services and exact DNS settings…".into();}
                    view.cleanup.confirming=state=="cleanup-confirm";
                    if state=="cleanup-dns" {view.cleanup.provider=tvadb::cleanup::Provider::NextDns;}
                }
                if state=="notice" {view.toast=Some(("Your cleanup choices are saved locally.".into(),Instant::now()));}
                if matches!(state.as_str(), "shell-success" | "shell-failure") {
                    if let Some(run) = view.studio.run.as_mut() { run.started = Instant::now() - Duration::from_secs(3); }
                }
                if state == "shell-toast" {
                    view.studio.undo = Some((studio::Undo { items: view.studio.pending.clone(), real: false, demo: false, backup: None }, Instant::now()));
                }
                if state == "shell-undo-busy" {
                    // Representative local-only frame; the native journey drives
                    // the genuine worker/refusal/retry sequence separately.
                    view.runtime.demo_stage(Phase::Done);
                    view.runtime.shared.lock().unwrap().busy = true;
                    view.go(studio::Page::Cleanup, window, cx);
                    view.studio.cleanup_queued = true;
                    let items = view.queue(&view.runtime.state());
                    view.studio.commit(&items);
                    view.studio.undo = Some((studio::Undo { items, real: true, demo: true, backup: view.runtime.saved_backup() }, Instant::now()));
                    view.studio.pending.clear();
                    view.studio.cleanup_queued = false;
                    view.runtime.shared.lock().unwrap().debloat.message = "Demo · another task is reading installed apps. Exact session Undo is retained.".into();
                    view.toast = Some(("Wait for the current task to finish. Nothing was changed.".into(), Instant::now()));
                }

                // "page-health" opens the Health route itself; no extra report state remains.
                if state == "shell-backup-confirm" {
                    view.runtime.shared.lock().unwrap().snapshot_available = true;
                    view.studio.selected_backup = "demo".into();
                    view.studio.restore_confirm = Some(runtime::BackupId { device: "demo".into(), session: "demo".into() });
                }
                if std::env::args().any(|a| a == "--privacy-fixture") {
                    assert!(view.runtime.state().demo, "privacy fixture is local demo only");
                    let mut fixture = view.runtime.shared.lock().unwrap();
                    if let Some(tv) = fixture.devices.first_mut() { tv.id = "192.0.2.44:5555".into(); }
                    fixture.inspected_device = Some("192.0.2.44:5555".into());
                    if state == "privacy-log" {
                        fixture.status = "Saved /backup/192.0.2.44_5555.log".into();
                        fixture.detail = "Connection log: [2001:db8::44]:5555 ready".into();
                        view.advanced = true;
                        view.toast = Some(("Connected 192.0.2.44:5555".into(), Instant::now()));
                    }
                    drop(fixture);
                    view.address.update(cx, |f, cx| f.set_content("192.0.2.44:5555", cx));
                    view.pair_address.update(cx, |f, cx| f.set_content("[2001:db8::44]:37123", cx));
                }
                if state.starts_with("debloat-") { debloat_fixture(view, &state); view.studio.page = studio::Page::Cleanup; }
                if state=="agent-undo-ready" || state=="agent-recovered" {
                    let s=view.runtime.state();let tv=&s.devices[s.selected_device.unwrap()];
                    let fixture=agent_bridge::fixture(tv.id.clone(),tv.name.clone(),false);
                    let backup=std::path::PathBuf::from(option("--capture").unwrap()).parent().unwrap().join("demo-backup/snapshot.json");
                    std::fs::create_dir_all(backup.parent().unwrap()).unwrap();
                    std::fs::write(&backup,serde_json::to_vec(&fixture.plan.review.before).unwrap()).unwrap();
                    view.agent_bridge.undo=Some(agent_bridge::Undo{id:"700-800-900".into(),target:tv.id.clone(),name:tv.name.clone(),selection:fixture.plan.review.selection,original:fixture.plan.review.before,backup:backup.to_string_lossy().into_owned(),ready:true});
                    view.agent_bridge.message=if state=="agent-recovered" {"Demo reopened backup. Owner and exact app diff are shown; TV execution is blocked."}else{"Demo change completed; exact undo is available below."}.into();
                }
                if state=="agent-owner-blocked" {
                    view.agent_bridge.ownership_error=Some("Demo: Cannot acquire exclusive agent data ownership. Another Remotif instance owns this folder. Use the owning app or close it normally and reopen this app. Agent requests and recovery are blocked.".into());
                }
                if state=="agent-publication-error" {
                    view.agent_bridge.publication_error=Some("Demo: Result publication failed (completed). Resolve the local inbox issue, then retry only the result. TV changes are never repeated.".into());
                    view.agent_bridge.message="Demo publication failure; no TV execution or real result retry.".into();
                }
                if state=="agent-review" || state=="agent-undo" {
                    let s=view.runtime.state();
                    let tv=&s.devices[s.selected_device.unwrap()];
                    view.agent_bridge.pending=Some(agent_bridge::fixture(tv.id.clone(),tv.name.clone(),state=="agent-undo"));
                    view.agent_bridge.message="Agent request ready for native review. Nothing has been written.".into();
                }
                let mut fixture = view.runtime.shared.lock().unwrap();
                if state=="custom-offline" {fixture.devices.clear();fixture.selected_device=None;}
                if state=="custom-loading" {fixture.busy=true;}
                if state=="settings-busy" || state=="settings-restoring" {fixture.busy=true;fixture.snapshot_available=true;}
                if state=="connecting" || state=="connecting-pulse" {fixture.busy=true;fixture.devices.clear();fixture.selected_device=None;}
                if state=="custom-error" {fixture.phase=Phase::Error;}
                if state=="custom-empty" {if let Some(category)=fixture.categories.iter_mut().find(|c|c.id=="manufacturer_content"){category.entries.clear();}}
                if state=="custom-long" {if let Some(category)=fixture.categories.iter_mut().find(|c|c.id=="manufacturer_content"){for entry in &mut category.entries {entry.name="A very long application name that must truncate cleanly without moving the right toggle".into();entry.explanation="A detailed description that remains available in the tooltip when the row is too narrow.".into();}}}
                let state=&mut *fixture;
                if let Some(path) = before {
                    state.before = Some(path.clone());
                    state.preview = Some(path);
                }
                if let Some(path) = after {
                    state.after = Some(path);
                }
            })
            .expect("capture image inputs");
        cx.update_window(handle.into(), |_, window, cx| {
            prepare(window);
            window.draw(cx).clear(cx)
        })
        .expect("start state entrance");
        for frame in 0..45 {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            cx.update_window(handle.into(), |_, window, cx| {
                prepare(window);
                if state.starts_with("debloat-privacy-") {
                    let action: Option<Box<dyn Action>> = match frame {
                        4 => Some(Box::new(Settings)),
                        8 => Some(Box::new(ToggleIp)),
                        12 => Some(Box::new(Debloat)),
                        16 if state == "debloat-privacy-return" => Some(Box::new(Settings)),
                        _ => None,
                    };
                    if let Some(action) = action { window.dispatch_action(action, cx); }
                }
                if frame==4 && state=="cleanup-return-blur" {window.dispatch_action(Box::new(CleanupOpen),cx);}
                if frame==4 && state=="cleanup-command-pane" {
                    window.dispatch_event(PlatformInput::KeyDown(KeyDownEvent{keystroke:Keystroke::parse("ctrl-k").unwrap(),is_held:false,prefer_character_input:false}),cx);
                }
                if state.starts_with("manual-route-") {
                    let key = |window: &mut Window, cx: &mut App, value: &str| {
                        window.dispatch_event(PlatformInput::KeyDown(KeyDownEvent{keystroke:Keystroke::parse_with_os(value, cx.platform_info().os).unwrap(),is_held:false,prefer_character_input:false}), cx);
                    };
                    if frame == 4 { key(window, cx, "ctrl-k"); }
                    if frame == 8 {
                        for _ in 0..12 { key(window, cx, "down"); }
                    }
                    if frame == 9 && state != "manual-route-commands" && state != "manual-route-ctrl-k-close" {
                        key(window, cx, "enter");
                    }
                    if frame == 12 {
                        if state == "manual-route-ctrl-k-close" {
                            key(window, cx, "ctrl-k");
                        } else if state == "manual-route-cancel" {
                            window.dispatch_action(Box::new(ReviewChanges), cx);
                        } else if state == "manual-route-escape" || state == "manual-route-return" {
                            key(window, cx, "escape");
                        }
                    }
                    if frame == 16 && state == "manual-route-ctrl-k-close" {
                        window.dispatch_action(Box::new(ToggleIp), cx);
                    }
                    if frame == 16 && state == "manual-route-return" {
                        window.dispatch_action(Box::new(ManualConnection), cx);
                    }
                }
                if frame==4 && state=="cleanup-dns" {window.dispatch_event(PlatformInput::Scroll(ScrollEvent{position:point(px(1080.),px(580.)),delta:ScrollDelta::Pixels(point(px(0.),px(-480.))),modifiers:Default::default(),touch_phase:TouchPhase::Moved,source:Default::default()}),cx);}
                if frame==4 && state=="cleanup-commands" {window.dispatch_event(PlatformInput::Scroll(ScrollEvent{position:point(px(1080.),px(580.)),delta:ScrollDelta::Pixels(point(px(0.),px(-480.))),modifiers:Default::default(),touch_phase:TouchPhase::Moved,source:Default::default()}),cx);}
                if frame==4 && state=="tooltip" {window.simulate_mouse_move(point(px(1115.),px(20.)),cx);}
                if frame==4 && state=="settings-reveal" {window.dispatch_action(Box::new(ToggleIp),cx);}
                if frame==4 && state=="privacy-tooltip" {window.simulate_mouse_move(point(px(1226.),px(336.)),cx);}
                if frame==40 {
                    let position=if state.starts_with("custom-"){point(px(940.),px(376.))}else if state.starts_with("caption-"){point(px(1257.),px(20.))}else{point(px(1115.),px(20.))};
                    if state.ends_with("hover") || state.ends_with("pressed") {window.simulate_mouse_move(position,cx);}
                    if state.ends_with("pressed") {window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent{position,button:MouseButton::Left,click_count:1,..Default::default()}),cx);}
                    if state.ends_with("focus") {
                        window.dispatch_event(PlatformInput::KeyDown(KeyDownEvent{keystroke:Keystroke::parse("tab").unwrap(),is_held:false,prefer_character_input:false}),cx);

                    }
                }
                window.draw(cx).clear(cx)
            })
            .expect("advance native spring frame");
            if frame==40&&state.ends_with("focus") {handle.update(cx,|view,window,cx|{if state.starts_with("custom-"){view.row_focus[if state=="custom-dns-focus" {5}else{0}].focus(window,cx);}else{view.settings_focus.focus(window,cx);}}).unwrap();}
        }
        if state=="connecting-pulse" {
            let directory=path.parent().unwrap();
            std::fs::create_dir_all(directory).unwrap();
            for sample in [0,600,1200] {
                handle.update(cx,|_,_,cx|{motion_sample(Some(sample));cx.notify();}).unwrap();
                cx.update_window(handle.into(),|_,window,cx|{
                    prepare(window);window.refresh();window.draw(cx).clear(cx);
                    window.render_to_image().unwrap().save(directory.join(format!("pulse-{sample}.png"))).unwrap();
                }).unwrap();
            }
            cx.update_window(handle.into(),|_,window,cx|{
                cx.set_reduce_motion(true);window.refresh();window.draw(cx).clear(cx);
                window.render_to_image().unwrap().save(directory.join("pulse-reduced.png")).unwrap();
                cx.set_reduce_motion(false);motion_sample(None);
            }).unwrap();
        }
        if state=="motion-check" {
            let directory=path.parent().unwrap().to_path_buf();std::fs::create_dir_all(&directory).unwrap();
            for name in ["hover","switch","caption-out"] {
                if name=="switch" {
                    cx.update_window(handle.into(),|_,window,cx|{window.dispatch_action(Box::new(Customize),cx);window.refresh();window.draw(cx).clear(cx);}).unwrap();
                    for _ in 0..10 {cx.background_executor().timer(Duration::from_millis(20)).await;cx.update_window(handle.into(),|_,window,cx|{window.draw(cx).clear(cx);}).unwrap();}
                }
                cx.update_window(handle.into(),|_,window,cx|{
                    motion_sample(Some(0));
                    match name {
                        "hover"=>window.simulate_mouse_move(point(px(1060.),px(376.)),cx),
                        "switch"=>window.dispatch_action(Box::new(ToggleCategory{id:"telemetry".into(),enabled:false}),cx),
                        _=>window.simulate_mouse_move(point(px(1257.),px(20.)),cx),
                    }
                    window.refresh();window.draw(cx).clear(cx);
                    if name=="caption-out" {window.render_to_image().unwrap().save(directory.join("caption-in-0.png")).unwrap();window.simulate_mouse_move(point(px(500.),px(50.)),cx);}
                }).unwrap();
                for sample in if name=="caption-out"{[0,50,120]}else{[0,70,160]} {
                    handle.update(cx,|_,_,cx|{motion_sample(Some(sample));cx.notify();}).unwrap();
                    cx.update_window(handle.into(),|_,window,cx|{prepare(window);window.refresh();window.draw(cx).clear(cx);let frame=directory.join(format!("{name}-{sample}.png"));window.render_to_image().unwrap().save(&frame).unwrap();println!("MOTION {name}: deterministic_tween_sample={sample}ms native_frame={}",frame.display());}).unwrap();
                }
                motion_sample(None);
            }
        }
        if state=="remote-popover" {
            let directory=path.parent().unwrap().to_path_buf();std::fs::create_dir_all(&directory).unwrap();
            // Home, not Live: the panel must work away from the Remote route.
            cx.update_window(handle.into(),|_,window,cx|{
                window.dispatch_action(Box::new(Navigate{page:studio::Page::Home}),cx);
                window.refresh();window.draw(cx).clear(cx);
            }).unwrap();
            for _ in 0..30 {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                cx.update_window(handle.into(),|_,window,cx|{prepare(window);window.draw(cx).clear(cx);}).unwrap();
            }
            handle.update(cx,|_,_,cx|{motion_sample(Some(400));cx.notify();}).unwrap();
            cx.update_window(handle.into(),|_,window,cx|{
                prepare(window);window.refresh();window.draw(cx).clear(cx);
                window.render_to_image().unwrap().save(directory.join("remote-popover-closed.png")).unwrap();
                println!("REMOTE POPOVER closed: titlebar button at rest on Home");
            }).unwrap();
            // Open from the first sampled frame so the reveal is deterministic.
            handle.update(cx,|_,_,cx|{motion_sample(Some(0));cx.notify();}).unwrap();
            cx.update_window(handle.into(),|_,window,cx|{
                window.dispatch_action(Box::new(RemotePopover),cx);
                window.refresh();window.draw(cx).clear(cx);
            }).unwrap();
            for sample in [0u64,60,120,190,400] {
                handle.update(cx,|_,_,cx|{motion_sample(Some(sample));cx.notify();}).unwrap();
                cx.update_window(handle.into(),|_,window,cx|{
                    prepare(window);window.refresh();window.draw(cx).clear(cx);
                    window.render_to_image().unwrap().save(directory.join(format!("remote-popover-open-{sample}.png"))).unwrap();
                }).unwrap();
                let reveal=handle.update(cx,|view,_,_|view.remote_popover.value()).unwrap();
                println!("REMOTE POPOVER sample={sample}ms reveal={reveal:.3}");
            }
            // Reduced motion: closing and reopening lands in one frame each.
            cx.update_window(handle.into(),|_,window,cx|{
                cx.set_reduce_motion(true);
                motion_sample(Some(0));
                window.dispatch_action(Box::new(RemotePopover),cx);
                window.refresh();window.draw(cx).clear(cx);
            }).unwrap();
            cx.update_window(handle.into(),|_,window,cx|{
                window.refresh();window.draw(cx).clear(cx);
                window.dispatch_action(Box::new(RemotePopover),cx);
            }).unwrap();
            cx.update_window(handle.into(),|_,window,cx|{
                prepare(window);window.refresh();window.draw(cx).clear(cx);
                window.render_to_image().unwrap().save(directory.join("remote-popover-reduced.png")).unwrap();
                cx.set_reduce_motion(false);
            }).unwrap();
            let reveal=handle.update(cx,|view,_,_|view.remote_popover.value()).unwrap();
            println!("REMOTE POPOVER reduce_motion reveal={reveal:.3} (no travel)");
            motion_sample(None);
        }
        if state=="titlebar-hover" {
            let directory=path.parent().unwrap().to_path_buf();std::fs::create_dir_all(&directory).unwrap();
            cx.update_window(handle.into(),|_,window,cx|{
                window.dispatch_action(Box::new(Navigate{page:studio::Page::Home}),cx);
                window.refresh();window.draw(cx).clear(cx);
                // Hover the titlebar Commands button and let the ghost fill
                // finish, so the capture shows the button's own box around the
                // glyph at the same geometry the control uses.
                window.simulate_mouse_move(point(px(1050.),px(20.)),cx);
                motion_sample(Some(0));
                window.refresh();window.draw(cx).clear(cx);
                motion_sample(Some(200));
                window.refresh();window.draw(cx).clear(cx);
                window.render_to_image().unwrap().save(directory.join("titlebar-commands-hover.png")).unwrap();
                println!("TITLEBAR HOVER commands button captured at its own hover box");
                motion_sample(None);
            }).unwrap();
        }
        if state=="panel-motion" {
            let directory=path.parent().unwrap().to_path_buf();std::fs::create_dir_all(&directory).unwrap();
            cx.update_window(handle.into(),|_,window,cx|{
                window.dispatch_action(Box::new(Navigate{page:studio::Page::Home}),cx);
                window.dispatch_action(Box::new(ToggleSidebar),cx);
                window.refresh();window.draw(cx).clear(cx);
            }).unwrap();
            for sample in [0u64,40,80,120,160,180,240] {
                handle.update(cx,|_,_,cx|{motion_sample(Some(sample));cx.notify();}).unwrap();
                cx.update_window(handle.into(),|_,window,cx|{
                    prepare(window);window.refresh();window.draw(cx).clear(cx);
                    window.render_to_image().unwrap().save(directory.join(format!("sidebar-{sample}.png"))).unwrap();
                }).unwrap();
                let width=handle.update(cx,|view,_,_|view.sidebar_motion.value()).unwrap();
                let moving=handle.update(cx,|view,_,_|view.sidebar_motion.active()).unwrap();
                println!("PANEL sidebar sample={sample}ms width={width:.2}px moving={moving}");
            }
            // Reduce motion must land on the target in the same frame.
            cx.update_window(handle.into(),|_,window,cx|{
                cx.set_reduce_motion(true);
                window.dispatch_action(Box::new(ToggleSidebar),cx);
                window.refresh();window.draw(cx).clear(cx);
            }).unwrap();
            handle.update(cx,|_,_,cx|{motion_sample(Some(0));cx.notify();}).unwrap();
            cx.update_window(handle.into(),|_,window,cx|{
                prepare(window);window.refresh();window.draw(cx).clear(cx);
                window.render_to_image().unwrap().save(directory.join("sidebar-reduced-0.png")).unwrap();
                cx.set_reduce_motion(false);
            }).unwrap();
            let width=handle.update(cx,|view,_,_|view.sidebar_motion.value()).unwrap();
            let moving=handle.update(cx,|view,_,_|view.sidebar_motion.active()).unwrap();
            println!("PANEL sidebar reduce_motion sample=0ms width={width:.2}px moving={moving}");
            cx.update_window(handle.into(),|_,window,cx|{
                window.dispatch_action(Box::new(ToggleInspector),cx);
                window.refresh();window.draw(cx).clear(cx);
            }).unwrap();
            for sample in [0u64,40,96,180,240] {
                cx.update_window(handle.into(),|_,window,cx|{
                    motion_sample(Some(sample));
                    prepare(window);window.refresh();window.draw(cx).clear(cx);
                    window.render_to_image().unwrap().save(directory.join(format!("inspector-{sample}.png"))).unwrap();
                }).unwrap();
                let width=handle.update(cx,|view,_,_|view.inspector_motion.value()).unwrap();
                let moving=handle.update(cx,|view,_,_|view.inspector_motion.active()).unwrap();
                println!("PANEL inspector sample={sample}ms width={width:.2}px moving={moving}");
            }
            // A second toggle mid-flight keeps the motion continuous: the width
            // stays between the two states and still lands on the new target.
            cx.update_window(handle.into(),|_,window,cx|{
                window.dispatch_action(Box::new(ToggleSidebar),cx);
                motion_sample(Some(0));
                prepare(window);window.refresh();window.draw(cx).clear(cx);
                motion_sample(Some(80));
                window.refresh();window.draw(cx).clear(cx);
            }).unwrap();
            let mid=handle.update(cx,|view,_,_|view.sidebar_motion.value()).unwrap();
            cx.update_window(handle.into(),|_,window,cx|{
                window.dispatch_action(Box::new(ToggleSidebar),cx);
                window.refresh();window.draw(cx).clear(cx);
                window.render_to_image().unwrap().save(directory.join("sidebar-reverse.png")).unwrap();
            }).unwrap();
            let reversal=handle.update(cx,|view,_,_|view.sidebar_motion.value()).unwrap();
            handle.update(cx,|_,_,cx|{motion_sample(Some(240));cx.notify();}).unwrap();
            cx.update_window(handle.into(),|_,window,cx|{
                prepare(window);window.refresh();window.draw(cx).clear(cx);
            }).unwrap();
            let landed=handle.update(cx,|view,_,_|view.sidebar_motion.value()).unwrap();
            println!("PANEL sidebar reverse_test first_frame={mid:.2}px retarget_frame={reversal:.2}px settled={landed:.2}px");
            motion_sample(None);
        }
        handle.update(cx,|view,window,cx| {
            let fixture=view.runtime.state();
            if state=="cleanup-return-blur" {assert!(view.settings && !view.cleanup.open && !view.ip_privacy.revealed);println!("CLEANUP RETURN Settings=true; cleanup=false; revealed=false");}
            if state=="cleanup-command-pane" {assert!(view.palette && view.cleanup.open && !view.settings && !view.ip_privacy.revealed);println!("CLEANUP COMMANDS palette=true; cleanup_return=true; Settings=false; revealed=false");}
            if state=="custom-dns-focus" {assert_eq!(view.last_choice_focus,Some(5));}
            println!("CAPTURE state={state}; access={:?}; demo={}; phase={:?}; customize={}; settings={}; focused_choice={:?}",view.runtime.access,fixture.demo,fixture.phase,view.customize,view.settings,view.last_choice_focus);
            if state == "manual-route-ctrl-k-close" {
                assert!(view.settings && view.manual && !view.palette && view.ip_privacy.revealed,
                    "Ctrl+K close must restore active Manual Settings and permit eye reveal");
                println!("CTRL-K CLOSE settings=true; manual=true; palette=false; eye_revealed=true");
            }
            if state.starts_with("manual-route-") {
                println!("MANUAL ROUTE manual={}; commands={}; confirming={}; confirmation_focus={}; address_focus={}; return_settings={}; active_command={:?}", view.manual,view.palette,view.confirming,view.sheet_focus.is_focused(window),view.address.read(cx).focus_handle(cx).is_focused(window),view.manual_return_settings,view.command.read(cx).active_item());
            }
        }).unwrap();
        // Freeze the development fixture immediately before native readback: normal
        // offscreen cancellation remains active and must not be bypassed in production.
        if state.starts_with("mirror-") {
            handle.update(cx, |view, _, cx| {
                if state.starts_with("mirror-") {
                    view.set_settings(false); view.mirror_panel = true; view.studio.page = studio::Page::Mirror;
                    let status = match state.as_str() {
                        "mirror-loading" => mirroring::Status::Starting,
                        "mirror-stream" => mirroring::Status::Streaming,
                        "mirror-error" => mirroring::Status::CleanupNeeded,
                        _ => mirroring::Status::Fallback,
                    };
                    view.mirror.fixture(status, None);
                    if state == "mirror-missing" {
                        view.mirror.shared.lock().unwrap().message = format!("Demo · {}", mirror_native::dependencies().err().unwrap_or_else(|| "Local helpers available; live start still requires a TV and explicit confirmation.".into()));
                    }
                }
                view.poll_preview();
                let expected = match state.as_str() { "mirror-loading" => mirroring::Status::Starting, "mirror-stream" => mirroring::Status::Streaming, "mirror-error" => mirroring::Status::CleanupNeeded, _ => mirroring::Status::Fallback };
                assert_eq!(view.mirror.status(), expected);
                if state == "mirror-stream" { assert!(view.mirror_frame && view.live_image.is_some()); }
                println!("MIRROR CAPTURE status={:?}; decoded_GPUI_frame={}; demo=true; no TV I/O", view.mirror.status(), view.mirror_frame);
                cx.notify();
            }).unwrap();
        }
        let result = cx
            .update_window(handle.into(), |_, window, cx| {
                prepare(window);
                window.draw(cx).clear(cx);
                let viewport = window.viewport_size();
                println!(
                    "GPUI logical root: {:?} · physical target viewport {:?} · scene scale {} · native backdrop {:?}",
                    logical_viewport().unwrap(),viewport,
                    window.scale_factor(),
                    bezel::theme::Theme::of(cx).window_background_appearance()
                );
                let image = window.render_to_image().map_err(|e| e.to_string())?;
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                image.save(&path).map_err(|e| e.to_string())?;
                Ok::<_, String>((image.width(), image.height()))
            })
            .expect("capture native frame");
        match result {
            Ok((width, height)) => println!(
                "Native GPUI frame saved: {} · {width}×{height}",
                path.display()
            ),
            Err(error) => {
                eprintln!("Native frame capture failed: {error}");
                std::process::exit(2);
            }
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
}
/// Native frames of real UI state. No Demo* action or injected device/result data.
fn start_real_shell(handle: WindowHandle<TvApp>, directory: PathBuf, cx: &mut App) {
    cx.spawn(async move |cx| {
        std::fs::create_dir_all(&directory).expect("real shell output directory");
        let connected = runtime::review_access() == runtime::DeviceAccess::ReadOnly;
        cx.background_executor().timer(Duration::from_millis(200)).await;
        cx.update_window(handle.into(), |_, window, cx| {
            if let Some(value) = option("--viewport") {
                let (w, h) = value.split_once('x').expect("WIDTHxHEIGHT");
                window.resize(size(px(w.parse::<f32>().unwrap()*scale()), px(h.parse::<f32>().unwrap()*scale())));
            }
            prepare(window); window.draw(cx).clear(cx);
        }).expect("requested native viewport");
        for stage in 0..6 {
            if connected && stage == 1 {
                // Discovery and inventory are genuine reads through the guarded transport.
                let mut inspected = false;
                let deadline = Instant::now() + Duration::from_secs(25);
                let mut preview_deadline: Option<Instant> = None;
                loop {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    let (ready, preview) = handle.update(cx, |view, _, _| {
                        let state = view.runtime.state();
                        if !inspected && state.phase == Phase::Found && !state.busy {
                            view.runtime.inspect_selected();
                            inspected = true;
                        }
                        (state.inventory_ready(), view.live_image.is_some())
                    }).expect("real discovery view");
                    // The shell is ready once inventory is read. A preview frame
                    // is optional evidence: without the video helpers (or while
                    // they reconnect) the capture still shows the real app.
                    if ready {
                        if preview { break; }
                        let until = *preview_deadline
                            .get_or_insert_with(|| Instant::now() + Duration::from_secs(6));
                        if Instant::now() >= until {
                            println!("REAL SHELL preview: no frame within 6s; capturing the shell without it");
                            break;
                        }
                    }
                    assert!(Instant::now() < deadline, "Read-only connection did not become ready; no simulated fallback");
                }
            }
            cx.update_window(handle.into(), |_, window, cx| {
                if connected {
                    if stage == 3 { window.dispatch_action(Box::new(Customize), cx); }
                    if stage == 4 {
                        window.dispatch_action(Box::new(Customize), cx);
                        window.dispatch_action(Box::new(Settings), cx);
                    }
                } else if stage==5 { window.dispatch_action(Box::new(Settings),cx);
                } else if stage == 1 {
                    window.dispatch_action(Box::new(ChooseBrand { index: 0 }), cx);
                } else if stage > 1 {
                    window.dispatch_action(Box::new(SetupNext), cx);
                }
                prepare(window); window.draw(cx).clear(cx);
            }).expect("real UI navigation");
            for _ in 0..45 {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                cx.update_window(handle.into(), |_, window, cx| { prepare(window); window.draw(cx).clear(cx) }).expect("advance native frame");
            }
            let name = ["before", "after", "found", "applying", "done", "settings"][stage];
            handle.update(cx, |view, _, _| {
                let state = view.runtime.state();
                assert!(!state.demo);
                assert!(!matches!(state.phase, Phase::Applying | Phase::Done | Phase::Restoring));
                println!("REAL SHELL {name}: phase={:?}; demo={}; access={:?}; devices={}; inventory={}; preview={}; setup_step={}; customize={}; settings={}; changes={}; verified_home={}",
                    state.phase, state.demo, view.runtime.access, state.devices.len(), state.inventory_ready(), view.live_image.is_some(), view.setup_step,
                    view.customize, view.settings, state.changed_count, state.verified_home);
            }).expect("capture provenance");
            cx.update_window(handle.into(), |_, window, cx| {
                prepare(window); window.draw(cx).clear(cx);
                let image = window.render_to_image().expect("native DirectX readback");
                image.save(directory.join(format!("{name}.png"))).expect("save real shell frame");
                println!("Native GPUI {name}: {}x{}, logical root {:?}, physical target {:?}, scale {}", image.width(), image.height(), logical_viewport().unwrap(),window.viewport_size(), window.scale_factor());
            }).expect("capture actual window");
        }
        cx.update(|cx| cx.quit());
    }).detach();
}
/// Real Windows window evidence for every shell route and Designer tab.
/// Demo data only: no TV I/O. This is the pixel layer beside the in-process
/// `ui_matrix` state layer.
fn start_community(handle: WindowHandle<TvApp>, directory: PathBuf, cx: &mut App) {
    cx.spawn(async move |cx| {
        std::fs::create_dir_all(&directory).expect("community capture directory");
        cx.background_executor()
            .timer(Duration::from_millis(250))
            .await;
        cx.update_window(handle.into(), |_, window, cx| {
            if let Some(value) = option("--viewport") {
                let (w, h) = value.split_once('x').expect("WIDTHxHEIGHT");
                window.resize(
                    size(px(w.parse::<f32>().unwrap() * scale()), px(h.parse::<f32>().unwrap() * scale())),
                );
            }
            prepare(window);
            window.dispatch_action(Box::new(DemoFound), cx);
            window.draw(cx).clear(cx);
        })
        .expect("community capture demo state");
        for _ in 0..80 {
            cx.background_executor()
                .timer(Duration::from_millis(25))
                .await;
            if handle
                .update(cx, |view, _, _| {
                    view.runtime.state().phase == Phase::Found && !view.runtime.state().busy
                })
                .unwrap_or(false)
            {
                break;
            }
        }
        cx.update_window(handle.into(), |_, window, cx| {
            window.dispatch_action(
                Box::new(Navigate {
                    page: studio::Page::Designer,
                }),
                cx,
            );
            window.draw(cx).clear(cx);
        })
        .ok();
        println!(
            "COMMUNITY state: found={:?}",
            handle.update(cx, |view, _, _| view.runtime.state().phase == Phase::Found)
        );
        for _ in 0..20 {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            cx.update_window(handle.into(), |_, window, cx| {
                prepare(window);
                window.draw(cx).clear(cx)
            })
            .ok();
        }
        handle
            .update(cx, |view, _, cx| view.community_open(cx))
            .expect("community open");
        cx.update_window(handle.into(), |_, window, cx| {
            prepare(window);
            window.draw(cx).clear(cx);
        })
        .ok();
        // The list is read on a worker thread; give the live backend a bounded
        // moment before the first frame.
        for _ in 0..300 {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            let ready = handle
                .update(cx, |view, _, _| {
                    !view.community.loading && view.community.signed_in.is_some()
                })
                .unwrap_or(false);
            cx.update_window(handle.into(), |_, window, cx| {
                prepare(window);
                window.draw(cx).clear(cx)
            })
            .ok();
            if ready {
                break;
            }
        }
        if option("--seed-community").is_some()
            && handle
                .update(cx, |view, _, _| view.community_is_empty())
                .unwrap_or(false)
        {
            let seeds: Vec<(String, serde_json::Value)> = crate::designer_canvas::built_in_documents()
                .iter()
                .take(3)
                .cloned()
                .collect();
            for (id, document) in seeds {
                let name = crate::designs_current::design_display_name(&document);
                let title = name.clone();
                handle
                    .update(cx, |view, _, cx| {
                        view.community_seed(
                            format!("seed:{id}"),
                            name.clone(),
                            document.clone(),
                            title.clone(),
                            cx,
                        );
                    })
                    .ok();
                for _ in 0..300 {
                    cx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                    let done = handle
                        .update(cx, |view, _, _| !view.community.busy)
                        .unwrap_or(false);
                    if done {
                        break;
                    }
                }
            }
            handle
                .update(cx, |view, _, cx| {
                    view.designs.selected = None;
                    view.designer.editor = None;
                    cx.notify();
                })
                .ok();
            // The publish path refills the list on its worker thread.
            for _ in 0..100 {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                if handle
                    .update(cx, |view, _, _| !view.community.loading && !view.community.items.is_empty())
                    .unwrap_or(false)
                {
                    break;
                }
            }
        }
        // Settle the page tween.
        for _ in 0..20 {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            cx.update_window(handle.into(), |_, window, cx| {
                prepare(window);
                window.draw(cx).clear(cx)
            })
            .ok();
        }
        let mut manifest = String::from("# Remotif Community captures (live backend)\n");
        let shot = cx
            .update_window(handle.into(), |_, window, cx| {
                prepare(window);
                window.draw(cx).clear(cx);
                let image = window.render_to_image().expect("native DirectX readback");
                image
                    .save(directory.join("community-gallery.png"))
                    .expect("save community gallery");
                image.width()
            })
            .expect("community gallery capture");
        println!("COMMUNITY gallery: width={shot}");
        manifest.push_str(&format!("community-gallery: width={shot}\n"));
        let first = handle
            .update(cx, |view, _, _| {
                view.community
                    .items
                    .first()
                    .map(|design| (design.id.clone(), design.slug.clone()))
            })
            .expect("community first design");
        if let Some((id, slug)) = first {
            handle
                .update(cx, |view, _, cx| {
                    view.community_open_design(slug.clone(), cx);
                })
                .ok();
            cx.update_window(handle.into(), |_, window, cx| {
                prepare(window);
                window.draw(cx).clear(cx);
            })
            .ok();
            for _ in 0..120 {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let ready = handle
                    .update(cx, |view, _, _| view.community.detail.is_some() && !view.community.busy)
                    .unwrap_or(false);
                cx.update_window(handle.into(), |_, window, cx| {
                    prepare(window);
                    window.draw(cx).clear(cx)
                })
                .ok();
                if ready {
                    break;
                }
            }
            let width = cx
                .update_window(handle.into(), |_, window, cx| {
                    prepare(window);
                    window.draw(cx).clear(cx);
                    let image = window.render_to_image().expect("native DirectX readback");
                    image
                        .save(directory.join("community-detail.png"))
                        .expect("save community detail");
                    image.width()
                })
                .expect("community detail capture");
            println!("COMMUNITY detail: width={width}");
            manifest.push_str(&format!("community-detail: width={width}\n"));
            // Upvote through the same action the button uses, then clear it.
            handle
                .update(cx, |view, _, cx| view.community_vote(id.clone(), slug.clone(), 1, cx))
                .ok();
            for _ in 0..120 {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                if handle
                    .update(cx, |view, _, _| {
                        !view.community.busy
                            && view.community.detail.as_ref().is_some_and(|detail| detail.design.my_vote == 1)
                    })
                    .unwrap_or(false)
                {
                    break;
                }
            }
            let voted = handle
                .update(cx, |view, _, _| {
                    (
                        view.community
                            .detail
                            .as_ref()
                            .map(|detail| (detail.design.score, detail.design.my_vote)),
                        view.community.error.clone(),
                        view.community.message.clone(),
                    )
                })
                .ok();
            println!("COMMUNITY voted: {voted:?}");
            manifest.push_str(&format!("community-voted: {voted:?}\n"));
            cx.update_window(handle.into(), |_, window, cx| {
                prepare(window);
                window.draw(cx).clear(cx);
                let image = window.render_to_image().expect("native DirectX readback");
                image
                    .save(directory.join("community-voted.png"))
                    .expect("save community vote");
            })
            .ok();
            handle
                .update(cx, |view, _, cx| view.community_vote(id.clone(), slug.clone(), 0, cx))
                .ok();
            for _ in 0..120 {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                if handle
                    .update(cx, |view, _, _| {
                        !view.community.busy
                            && view.community.detail.as_ref().is_some_and(|detail| detail.design.my_vote == 0)
                    })
                    .unwrap_or(false)
                {
                    break;
                }
            }
            // Opening as a draft runs the fingerprint check and the normal
            // select path; nothing is applied to a TV here.
            let opened = handle
                .update(cx, |view, _, cx| {
                    let Some(design) = view.community.detail.as_ref().map(|detail| detail.design.clone())
                    else {
                        return (false, None);
                    };
                    view.community_use(&design, cx);
                    (
                        view.designs.selected.is_some(),
                        view.designs.selected.as_ref().map(|selection| selection.name.clone()),
                    )
                })
                .ok();
            println!("COMMUNITY draft: {opened:?}");
            manifest.push_str(&format!("community-draft: {opened:?}\n"));
            let outcome = handle
                .update(cx, |view, _, _| {
                    (
                        view.community.error.clone(),
                        view.community.message.clone(),
                    )
                })
                .ok();
            println!("COMMUNITY draft outcome: {outcome:?}");
            manifest.push_str(&format!("community-draft-outcome: {outcome:?}\n"));
            for _ in 0..20 {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                cx.update_window(handle.into(), |_, window, cx| {
                    prepare(window);
                    window.draw(cx).clear(cx)
                })
                .ok();
            }
            let width = cx
                .update_window(handle.into(), |_, window, cx| {
                    prepare(window);
                    window.draw(cx).clear(cx);
                    let image = window.render_to_image().expect("native DirectX readback");
                    image
                        .save(directory.join("community-draft.png"))
                        .expect("save community draft");
                    image.width()
                })
                .expect("community draft capture");
            println!("COMMUNITY draft frame: width={width}");
            manifest.push_str(&format!("community-draft-frame: width={width}\n"));
            // The share panel, with the just-opened draft as its subject.
            handle
                .update(cx, |view, _, cx| {
                    view.community.show = true;
                    view.community.detail = None;
                    view.community.share_open = true;
                    cx.notify();
                })
                .ok();
            for _ in 0..20 {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                cx.update_window(handle.into(), |_, window, cx| {
                    prepare(window);
                    window.draw(cx).clear(cx)
                })
                .ok();
            }
            let width = cx
                .update_window(handle.into(), |_, window, cx| {
                    prepare(window);
                    window.draw(cx).clear(cx);
                    let image = window.render_to_image().expect("native DirectX readback");
                    image
                        .save(directory.join("community-share.png"))
                        .expect("save community share panel");
                    image.width()
                })
                .expect("community share capture");
            println!("COMMUNITY share: width={width}");
            manifest.push_str(&format!("community-share: width={width}\n"));
        }
        std::fs::write(directory.join("manifest.md"), manifest).expect("community manifest");
        cx.update(|cx| cx.quit());
    })
    .detach();
}

fn start_pages(handle: WindowHandle<TvApp>, directory: PathBuf, cx: &mut App) {
    cx.spawn(async move |cx| {
        std::fs::create_dir_all(&directory).expect("page capture directory");
        cx.background_executor()
            .timer(Duration::from_millis(250))
            .await;
        // Fixed, documented viewport and theme.
        cx.update_window(handle.into(), |_, window, cx| {
            if let Some(value) = option("--viewport") {
                let (w, h) = value.split_once('x').expect("WIDTHxHEIGHT");
                window.resize(
                    size(px(w.parse::<f32>().unwrap() * scale()), px(h.parse::<f32>().unwrap() * scale())),
                );
            }
            prepare(window);
            window.dispatch_action(Box::new(DemoFound), cx);
            window.draw(cx).clear(cx);
        })
        .expect("page capture demo state");
        for _ in 0..80 {
            cx.background_executor()
                .timer(Duration::from_millis(25))
                .await;
            let ready = handle
                .update(cx, |view, _, _| {
                    view.runtime.state().phase == Phase::Found
                        && !view.runtime.state().busy
                })
                .expect("page capture phase");
            if ready {
                break;
            }
        }
        let mut manifest = String::from("# Remotif page captures (demo, no TV I/O)\nviewport=1440x900\ntheme=warm\n\n");
        let pages = studio::Page::all().collect::<Vec<_>>();
        for page in pages {
            // The dock is not a route in the rail.
            if page == studio::Page::Agents {
                cx.update_window(handle.into(), |_, window, cx| {
                    window.dispatch_action(Box::new(AgentToggle), cx)
                })
                .ok();
            } else {
                cx.update_window(handle.into(), |_, window, cx| {
                    window.dispatch_action(Box::new(Navigate { page }), cx)
                })
                .ok();
            }
            // Settle panel/page tweens on real frames.
            for _ in 0..24 {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                cx.update_window(handle.into(), |_, window, cx| {
                    prepare(window);
                    window.draw(cx).clear(cx)
                })
                .ok();
            }
            let name = format!(
                "page-{}",
                page.label().to_lowercase().replace(' ', "-").replace('&', "and")
            );
            let info = cx
                .update_window(handle.into(), |_, window, cx| {
                    prepare(window);
                    window.draw(cx).clear(cx);
                    let quads = window.painted_quads().len();
                    let image = window.render_to_image().expect("native DirectX readback");
                    image
                        .save(directory.join(format!("{name}.png")))
                        .expect("save page frame");
                    (image.width(), image.height(), quads)
                })
                .expect("capture page");
            println!("PAGE {name}: {}x{} quads={}", info.0, info.1, info.2);
            manifest.push_str(&format!(
                "{}: {}x{}, quads={}\n",
                name, info.0, info.1, info.2
            ));
            if page == studio::Page::Agents {
                cx.update_window(handle.into(), |_, window, cx| {
                    window.dispatch_action(Box::new(AgentToggle), cx)
                })
                .ok();
            }
        }
        // Settings, its form and the Designer (gallery, editor, every tab).
        cx.update_window(handle.into(), |_, window, cx| {
            window.dispatch_action(Box::new(Settings), cx)
        })
        .ok();
        for _ in 0..20 {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            cx.update_window(handle.into(), |_, window, cx| {
                prepare(window);
                window.draw(cx).clear(cx)
            })
            .ok();
        }
        cx.update_window(handle.into(), |_, window, cx| {
            prepare(window);
            window.draw(cx).clear(cx);
            let quads = window.painted_quads().len();
            window
                .render_to_image()
                .expect("native DirectX readback")
                .save(directory.join("settings.png"))
                .expect("save settings frame");
            println!("PAGE settings: quads={quads}");
        })
        .ok();
        manifest.push_str("settings\n");
        cx.update_window(handle.into(), |_, window, cx| {
            window.dispatch_action(Box::new(Settings), cx);
            window.dispatch_action(Box::new(crate::designer::DesignerOpen {
                design: "broadsheet".into(),
            }), cx);
        })
        .ok();
        for (index, tab) in crate::designer::Tab::ALL.into_iter().enumerate() {
            handle
                .update(cx, |view, _, cx| {
                    view.designer.tab = tab;
                    cx.notify();
                })
                .ok();
            for _ in 0..16 {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                cx.update_window(handle.into(), |_, window, cx| {
                    prepare(window);
                    window.draw(cx).clear(cx)
                })
                .ok();
            }
            let name = format!("designer-tab-{}", tab.label().to_lowercase());
            let quads = cx
                .update_window(handle.into(), |_, window, cx| {
                    prepare(window);
                    window.draw(cx).clear(cx);
                    let quads = window.painted_quads().len();
                    window
                        .render_to_image()
                        .expect("native DirectX readback")
                        .save(directory.join(format!("{name}.png")))
                        .expect("save designer tab");
                    quads
                })
                .expect("capture designer tab");
            println!("DESIGNER TAB {index} {name}: quads={quads}");
            manifest.push_str(&format!("{name}: quads={quads}\n"));
        }
        std::fs::write(directory.join("manifest.txt"), manifest).expect("write capture manifest");
        cx.update(|cx| cx.quit());
    })
    .detach();
}

fn start_flow(handle: WindowHandle<TvApp>, directory: PathBuf, cx: &mut App) {
    let before = option("--before").map(PathBuf::from);
    let after = option("--after").map(PathBuf::from);
    cx.spawn(async move |cx| {
        std::fs::create_dir_all(&directory).expect("frame output directory");
        cx.background_executor()
            .timer(Duration::from_millis(150))
            .await;
        cx.update_window(handle.into(), |_, window, cx| {
            prepare(window);
            window.draw(cx).clear(cx)
        })
        .expect("initial native frame");
        for stage in 0..5 {
            cx.update_window(handle.into(), |_, window, cx| {
                window.dispatch_action(command_action(6 + stage), cx)
            })
            .expect("demo state action");
            handle
                .update(cx, |view, _, _| {
                    let mut state = view.runtime.shared.lock().unwrap();
                    state.before = before.clone();
                    state.preview = before.clone();
                    state.after = after.clone();
                })
                .expect("recording image inputs");
            for frame in 0..10 {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let path = directory.join(format!("frame-{:04}.png", stage * 10 + frame));
                cx.update_window(handle.into(), |_, window, cx| {
                    if stage == 3 {
                        window.dispatch_action(
                            Box::new(Compare {
                                fraction: 0.05 + frame as f32 * 0.1,
                            }),
                            cx,
                        );
                    }
                    prepare(window);
                    window.draw(cx).clear(cx);
                    window
                        .render_to_image()
                        .expect("native DirectX readback")
                        .save(path)
                        .expect("save native frame");
                })
                .expect("record native frame");
            }
        }
        println!(
            "Saved 50 native GPUI frames at 10fps: {} · clearly labeled DEMO · no TV changes",
            directory.display()
        );
        cx.update(|cx| cx.quit());
    })
    .detach();
}

/// Real inspector states backed by the portable Engine and an in-process demo transport.
fn debloat_fixture(view: &mut TvApp, name: &str) {
    assert!(view.runtime.state().demo, "cleanup capture is demo only");
    view.debloat_open = !name.starts_with("debloat-privacy-");
    view.customize = false;
    let id = "192.0.2.44:5555";
    let catalog =
        serde_json::from_str(include_str!("../../../../schema/presets/catalog.json")).unwrap();
    let mut engine = crate::debloat_fake::engine(id);
    let mut inventory = engine.debloat_inventory(&catalog).unwrap();
    let selected = [
        "com.sony.dtv.promos".into(),
        "com.sony.dtv.sonyselect".into(),
    ]
    .into_iter()
    .collect();
    let plan = inventory.plan(&selected).unwrap();
    let mut d = crate::debloat_runtime::DebloatState {
        inventory: Some(inventory.clone()),
        message: "Select optional apps to turn off for user 0.".into(),
        ..Default::default()
    };
    match name {
        "debloat-preview" | "debloat-confirm" => {
            d.selected = selected;
            d.plan = Some(plan);
            d.confirming = name == "debloat-confirm";
            d.message = if d.confirming {
                "Only the listed apps are part of this cleanup."
            } else {
                "Review 2 selected apps before continuing."
            }
            .into();
        }
        "debloat-undo" | "debloat-restored" => {
            engine
                .debloat_apply(&plan, &catalog, "capture.cleanup")
                .unwrap();
            let backup = engine.storage.backup.clone().unwrap();
            d.backup = Some(backup.clone());
            d.inventory = None;
            d.message = "Selected apps are off. Your backup is saved. Undo is ready.".into();
            if name == "debloat-restored" {
                engine.debloat_restore(&backup, &catalog).unwrap();
                d.backup = None;
                d.message =
                    "Original install and enabled states verified. Backup kept on this computer."
                        .into();
            }
        }
        "debloat-empty" => {
            inventory.apps.clear();
            d.inventory = Some(inventory);
            d.message = "No apps were returned by this demo inventory.".into();
        }
        "debloat-error" => {
            engine.storage.fail = true;
            let error = engine
                .debloat_apply(&plan, &catalog, "capture.failed")
                .unwrap_err();
            d.inventory = None;
            d.error = true;
            d.message = error;
        }
        "debloat-loading" => {
            d.inventory = None;
            d.message = "Reading installed apps and exact user states…".into();
        }
        "debloat-offline" => {
            d.inventory = None;
            d.message = "Connect your TV to read installed apps.".into();
        }
        "debloat-default" | "debloat-privacy-entry" | "debloat-privacy-return" => {}
        _ => panic!("unknown cleanup capture state"),
    }
    let mut s = view.runtime.shared.lock().unwrap();
    s.devices[0].id = id.into();
    s.inspected_device = Some(id.into());
    s.debloat = d;
    s.busy = name == "debloat-loading";
    if name == "debloat-offline" {
        s.devices.clear();
        s.selected_device = None;
        s.inspected_device = None;
    }
}
