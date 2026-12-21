//! Native cleanup inspector; selection never writes to a TV.
// Hallmark · pre-emit critique: P5 H4 E4 S5 R5 V4. Existing Outfit tokens only.
use crate::{
    components::{self, ButtonKind},
    runtime::DeviceAccess,
    *,
};
use std::collections::BTreeSet;
use tvadb::cleanup::Provider;

pub struct CleanupUi {
    target: Option<String>,
    pub open: bool,
    pub return_to_custom: bool,
    pub return_to_settings: bool,
    pub confirming: bool,
    pub provider: Provider,
    pub packages: BTreeSet<String>,
    pub hostname: Entity<TextField>,
}
impl CleanupUi {
    pub fn new(cx: &mut Context<TvApp>) -> Self {
        Self {
            target: None,
            open: false,
            return_to_custom: false,
            return_to_settings: false,
            confirming: false,
            provider: Provider::Unchanged,
            packages: BTreeSet::new(),
            hostname: cx.new(|cx| TextField::new(cx).with_placeholder("abc123.dns.nextdns.io")),
        }
    }
}
impl TvApp {
    pub(super) fn sync_cleanup_target(&mut self, cx: &mut Context<Self>) {
        let state = self.runtime.state();
        let target = state.selected_device.and_then(|i| state.devices.get(i)).map(|tv| tv.id.clone());
        if self.cleanup.target != target {
            self.cleanup.target = target;
            self.cleanup.packages.clear();
            self.cleanup.provider = Provider::Unchanged;
            self.cleanup.confirming = false;
            self.cleanup.hostname.update(cx, |field,cx| field.set_content("",cx));
        }
    }
    pub fn cleanup_panel(&self, state: &State, _cx: &mut Context<Self>) -> impl IntoElement {
        let session = &state.cleanup;
        let writable = state.demo || self.runtime.access == DeviceAccess::Full;
        let ready = !state.busy && (state.demo || state.inventory_ready());
        let title = if self.cleanup.confirming {
            "Confirm cleanup"
        } else if session.preview.is_some() {
            "Cleanup preview"
        } else {
            "Ads and tracking"
        };
        // Everything that can grow scrolls in `body`; decisions stay in `footer`.
        let mut body = div()
            .id("cleanup-scroll")
            .debug_selector(|| "cleanup-scroll".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.));
        let mut footer = div()
            .flex_shrink_0()
            .px(px(16.))
            .py(px(12.))
            .border_t(px(hairline()))
            .border_color(rgb(pal().border))
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(8.));
        let mut note: Option<String> = None;
        if let Some(plan) = &session.preview {
            body = body.child(small_caps("Selected TV"))
                .child(muted(self.private_text(state.selected_device.and_then(|i| state.devices.get(i)).map(|t|t.name.as_str()).unwrap_or("No TV selected"))))
                .child(muted(format!("Plan {} · {} service changes", plan.id, plan.packages.len())))
                .child(muted("Private DNS sends domain lookups to your chosen provider. Filtering can break apps or internet access. Keep this computer connected for undo."))
                .child(small_caps("Commands to apply"));
            for (index, command) in plan.preview(false).into_iter().enumerate() {
                body = body.child(command_line(
                    self.private_text(format!("{}  {command}", index + 1)),
                ));
            }
            body = body.child(small_caps("Exact undo commands"));
            for command in plan.preview(true) {
                body = body.child(command_line(self.private_text(command)));
            }
            footer = footer.child(components::action(
                "cleanup-edit",
                "Change selection",
                ButtonKind::Secondary,
                !state.busy,
                CleanupEdit,
            ));
            if self.cleanup.confirming {
                note = Some("Confirm only if this is the TV and plan you just reviewed. A durable backup is saved before the first write.".into());
            }
        } else {
            footer = footer.child(components::action(
                "cleanup-read",
                if state.busy {
                    "Reading TV…"
                } else {
                    "Refresh"
                },
                ButtonKind::Secondary,
                ready && !state.demo,
                CleanupRead,
            )
            .when(state.demo, |b| {
                b.tooltip(|_, cx| crate::chrome::Tooltip::view("Connect a TV first", None, cx))
            }));
            if let Some(inventory) = &session.inventory {
                body = body.child(small_caps("Supported services"));
                if inventory.targets.is_empty() {
                    body = body.child(muted("No supported services found for this TV. OEM controls stay unavailable until a verified target exists."));
                }
                let mut services = ui::card().px(px(12.)).flex().flex_col();
                for target in &inventory.targets {
                    let selected = self.cleanup.packages.contains(&target.package);
                    let enabled = !state.busy && target.original <= 1;
                    let package = target.package.clone();
                    services = services.child(
                        components::control(
                            ElementId::Name(format!("cleanup-target-{package}").into()),
                            "",
                            ButtonKind::Ghost,
                            enabled,
                        )
                        .debug_selector(move || format!("cleanup-target-{package}"))
                        .w_full()
                        .h_auto()
                        .min_h(px(56.))
                        .px(px(0.))
                        .py(px(8.))
                        .gap(px(8.))
                        .when(target.original >= 2, |d| d.opacity(1.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .line_height(px(20.))
                                        .text_color(rgb(pal().text_1))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(target.title.clone()),
                                )
                                .child(muted(target.description.clone())),
                        )
                        .child(if target.original >= 2 {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .flex_shrink_0()
                                .child(components::chip("Already off", false))
                                .child(ui::icon(bezel::icons::glyph::Check).text_color(rgb(pal().success)))
                                .into_any_element()
                        } else {
                            components::switch(
                                ElementId::Name(format!("cleanup-switch-{}", target.package).into()),
                                selected,
                                enabled,
                            ).accessibility_label(target.title.clone()).on_change({
                                let package = target.package.clone();
                                move |_, window, cx| {
                                    cx.stop_propagation();
                                    if enabled { window.dispatch_action(Box::new(CleanupTarget { package: package.clone() }), cx); }
                                }
                            })
                            .into_any_element()
                        })
                        .on_click({
                            let package = target.package.clone();
                            move |_, w, cx| {
                                if enabled {
                                    w.dispatch_action(
                                        Box::new(CleanupTarget {
                                            package: package.clone(),
                                        }),
                                        cx,
                                    );
                                }
                            }
                        }),
                    );
                }
                body = body.when(!inventory.targets.is_empty(), |d| d.child(services))
                    .child(small_caps("Advertising ID"))
                    .child(muted("Unavailable: no verified reversible ad-ID control for this TV. Resetting or deleting an ID cannot be undone exactly."))
                    .child(small_caps("Private DNS"));
                let dns_enabled = !state.busy && inventory.sdk >= 28;
                body = body.child(
                    div()
                        .flex()
                        .gap(px(2.))
                        .p(px(2.))
                        .rounded(px(8.))
                        .bg(crate::window_effects::surface(pal().surface_0))
                        .max_w(px(420.))
                        .children(
                            [
                                ("Keep", Provider::Unchanged),
                                ("AdGuard", Provider::AdGuard),
                                ("NextDNS", Provider::NextDns),
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(index, (label, provider))| {
                                components::segment(
                                    ElementId::Name(format!("cleanup-provider-{index}").into()),
                                    label,
                                    self.cleanup.provider == provider,
                                )
                                .debug_selector(move || format!("cleanup-provider-{index}"))
                                .when(!dns_enabled, |d| d.opacity(0.4))
                                .on_click(move |_, w, cx| {
                                    if dns_enabled {
                                        w.dispatch_action(Box::new(CleanupProvider { index }), cx);
                                    }
                                })
                            }),
                        ),
                );
                if inventory.sdk < 28 {
                    body = body.child(muted("Unavailable: Private DNS needs Android 9 or later."));
                }
                if self.cleanup.provider != Provider::Unchanged {
                    body = body.child(muted(if self.cleanup.provider == Provider::AdGuard { "AdGuard hostname · blank uses public DNS" } else { "NextDNS hostname · from your Setup page" }))
                        .child(div().max_w(px(420.)).debug_selector(||"cleanup-hostname".into()).child(crate::kit_controls::text_field(&self.cleanup.hostname, "DNS hostname")))
                        .child(muted("Filtering may break apps or internet access. DNS does not block ads served from the same domain as the content."));
                }
            } else if state.demo {
                body = body.child(ui::notice(
                    ui::NoticeTone::Info,
                    "Demo TV: ads and tracking settings aren't read in demo mode.",
                    None,
                ));
            } else if !state.busy && session.message.is_empty() {
                body = body.child(ui::empty_state(
                    bezel::icons::glyph::ShieldCheck,
                    "Loading TV settings",
                    "Remotif lists only the services it can turn off and restore exactly, plus Android Private DNS options.",
                    None,
                ));
            }
        }
        if !session.message.is_empty() {
            body = body.child(
                div()
                    .debug_selector(|| "cleanup-message".into())
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(if session.error { pal().danger } else { pal().text_2 }))
                    .child(self.private_text(&session.message)),
            );
        }
        if let Some(backup) = &session.undo {
            let same_tv = state
                .selected_device
                .and_then(|i| state.devices.get(i))
                .is_some_and(|tv| tv.id == backup.original.device);
            body = body
                .child(small_caps("Saved cleanup backup"))
                .child(muted(format!(
                    "Backup {} · exact service and DNS state",
                    backup.id
                )));
            for command in backup.preview(true) {
                body = body.child(command_line(self.private_text(command)));
            }
            footer = footer.child(components::action(
                "cleanup-undo",
                "Undo cleanup",
                ButtonKind::Secondary,
                ready && writable && same_tv,
                CleanupUndo,
            ));
        }
        if !ready && !state.busy {
            note = Some("Connect and inspect your TV to use cleanup.".into());
        }
        if !writable {
            note = Some("Read-only review: applying and undo are unavailable.".into());
        }
        footer = footer
            .child(
                div()
                    .flex_1()
                    .min_w(px(120.))
                    .when_some(note, |d, note| d.child(muted(note))),
            )
            .when(session.preview.is_some(), |d| {
                d.child(if self.cleanup.confirming {
                    components::action(
                        "cleanup-apply",
                        "Confirm and apply cleanup",
                        ButtonKind::Primary,
                        ready && writable,
                        CleanupApply,
                    )
                } else {
                    components::action(
                        "cleanup-confirm",
                        "Review confirmation",
                        ButtonKind::Primary,
                        ready && writable,
                        CleanupConfirm,
                    )
                })
            })
            .when(
                session.preview.is_none() && session.inventory.is_some(),
                |d| {
                    d.child(if state.demo {
                        components::action(
                            "cleanup-preview",
                            "Preview cleanup",
                            ButtonKind::Primary,
                            ready
                                && (!self.cleanup.packages.is_empty()
                                    || self.cleanup.provider != Provider::Unchanged),
                            CleanupPreview,
                        )
                        .into_any_element()
                    } else {
                        components::action(
                            "cleanup-apply-now",
                            "Apply changes",
                            ButtonKind::Primary,
                            ready
                                && writable
                                && (!self.cleanup.packages.is_empty()
                                    || self.cleanup.provider != Provider::Unchanged),
                            CleanupApplyNow,
                        )
                        .debug_selector(|| "cleanup-apply-now".into())
                        .into_any_element()
                    })
                },
            );
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(16.))
            .child(ui::page_header(
                "Clean up",
                title,
                "Reduce supported promotions and tracking. This cannot remove every ad.",
                self.grid.headline,
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .when(state.demo, |d| {
                            d.child(ui::badge("Demo · no TV changes", ui::Tone::Neutral))
                        })
                        .child(div().track_focus(&self.sheet_focus))
                        .into_any_element(),
                ),
            ))
            .child(ui::pane().flex_1().child(body).child(footer))
    }
}
fn command_line(command: String) -> Div {
    div()
        .w_full()
        .min_w_0()
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(rgb(pal().text_2))
        .child(command)
}

pub fn bind_actions(root: Stateful<Div>, cx: &mut Context<TvApp>) -> Stateful<Div> {
    root.on_action(cx.listener(|this, _: &CleanupOpen, window, cx| {
        if !this.runtime.state().busy {
            if this.cleanup.open {
                let custom = this.cleanup.return_to_custom;
                let settings = this.cleanup.return_to_settings;
                this.go(studio::Page::Home, window, cx);
                this.customize = custom;
                this.set_settings(settings);
            } else {
                let custom = this.customize;
                let settings = this.settings;
                this.go(studio::Page::Privacy, window, cx);
                this.cleanup.return_to_custom = custom;
                this.cleanup.return_to_settings = settings;
            }
            if this.cleanup.open || this.settings {
                this.sheet_focus.focus(window, cx);
            } else {
                this.focus.focus(window, cx);
            }
        }
        cx.notify();
    }))
    .on_action(cx.listener(|this, _: &CleanupRead, _, cx| {
        this.cleanup.packages.clear();
        this.cleanup.confirming = false;
        this.runtime.cleanup_read();
        cx.notify();
    }))
    .on_action(cx.listener(|this, action: &CleanupProvider, _, cx| {
        if this.runtime.state().busy {
            return;
        }
        this.cleanup.provider = match action.index {
            1 => tvadb::cleanup::Provider::AdGuard,
            2 => tvadb::cleanup::Provider::NextDns,
            _ => tvadb::cleanup::Provider::Unchanged,
        };
        this.cleanup
            .hostname
            .update(cx, |f, cx| f.set_content("", cx));
        this.runtime.shared.lock().unwrap().cleanup.preview = None;
        this.cleanup.confirming = false;
        cx.notify();
    }))
    .on_action(cx.listener(|this, action: &CleanupTarget, _, cx| {
        if this.runtime.state().busy {
            return;
        }
        if !this.cleanup.packages.remove(&action.package) {
            this.cleanup.packages.insert(action.package.clone());
        }
        this.runtime.shared.lock().unwrap().cleanup.preview = None;
        this.cleanup.confirming = false;
        cx.notify();
    }))
    .on_action(cx.listener(|this, _: &CleanupApplyNow, _, cx| {
        this.sync_cleanup_target(cx);
        match tvadb::cleanup::dns_host(
            this.cleanup.provider,
            this.cleanup.hostname.read(cx).content(),
        ) {
            Ok(host) => {
                this.runtime
                    .cleanup_preview(this.cleanup.packages.iter().cloned().collect(), host);
                if let Some(plan) = this.runtime.state().cleanup.preview {
                    this.runtime.cleanup_run(Some(plan.id));
                }
            }
            Err(error) => {
                let mut state = this.runtime.shared.lock().unwrap();
                state.cleanup.error = true;
                state.cleanup.message = error;
            }
        }
        cx.notify();
    }))
    .on_action(cx.listener(|this, _: &CleanupPreview, _, cx| {
        let host = tvadb::cleanup::dns_host(
            this.cleanup.provider,
            this.cleanup.hostname.read(cx).content(),
        );
        match host {
            Ok(host) => this
                .runtime
                .cleanup_preview(this.cleanup.packages.iter().cloned().collect(), host),
            Err(error) => {
                let mut state = this.runtime.shared.lock().unwrap();
                state.cleanup.error = true;
                state.cleanup.message = error;
            }
        }
        this.cleanup.confirming = false;
        cx.notify();
    }))
    .on_action(cx.listener(|this, _: &CleanupConfirm, _, cx| {
        this.cleanup.confirming = this.runtime.state().cleanup.preview.is_some();
        cx.notify();
    }))
    .on_action(cx.listener(|this, _: &CleanupApply, _, cx| {
        if this.cleanup.confirming {
            if let Some(plan) = this.runtime.state().cleanup.preview {
                this.runtime.cleanup_run(Some(plan.id));
            }
            this.cleanup.confirming = false;
        }
        cx.notify();
    }))
    .on_action(cx.listener(|this, _: &CleanupUndo, _, cx| {
        this.runtime.cleanup_run(None);
        cx.notify();
    }))
    .on_action(cx.listener(|this, _: &CleanupEdit, _, cx| {
        if !this.runtime.state().busy {
            this.runtime.shared.lock().unwrap().cleanup.preview = None;
            this.cleanup.confirming = false;
        }
        cx.notify();
    }))
}
