//! Supported live controls, with isolated layout previews in demo mode.
use super::{helpers::section, *};
use crate::studio::Page;

impl TvApp {
    pub(super) fn launcher_page(&mut self, frame: Frame, cx: &mut Context<Self>) -> AnyElement {
        let state = self.runtime.state();
        let mut page = div()
            .min_w_0()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(if frame.compact { 12. } else { 16. }))
            .child(ui::page_header(
                "Customize",
                "Home setup",
                if state.demo {
                    "Explore sample Home choices."
                } else {
                    "Review an optional Remotif Home installation."
                },
                frame.display,
                None,
            ));
        if state.demo {
            page = page.child(ui::notice(
                ui::NoticeTone::Info,
                "Demo choices. Nothing is read from, installed on or sent to a TV.",
                None,
            ));
        }
        if !state.demo {
            let original_home = state
                .selected_device
                .and_then(|index| state.devices.get(index))
                .and_then(|tv| crate::first_backup::load(&crate::first_backup::root(), &tv.id))
                .map(|snapshot| snapshot.home)
                .filter(|home| !home.trim().is_empty());
            return page
                .child(ui::card().p(px(24.)).flex().flex_col().gap(px(16.))
                    .child(ui::heading("Review Home setup"))
                    .when_some(original_home, |d, home| d.child(ui::meta(self.private_text(format!("Home when Remotif first backed up this TV: {home}")))))
                    .child(ui::meta(match state.home {
                        crate::runtime::HomePresence::Installed => "Remotif Home is installed on this TV.".to_owned(),
                        crate::runtime::HomePresence::Missing => "Remotif Home isn't installed on this TV yet. The plan below installs it.".to_owned(),
                        crate::runtime::HomePresence::Unknown => "Remotif Home presence is read when this TV connects.".to_owned(),
                    }))
                    .child(ui::body("Open the setup plan to inspect the optional launcher installation and selected app changes. Installation starts only after the setup confirmation and backup."))
                    .child(ui::body("The installed launcher uses its built-in layout. This page does not select the TV's default Home. Home-button behavior depends on the TV; check the reviewed plan and saved Undo record."))
                    .child(components::action(
                        "launcher-review-setup",
                        "Review Home setup",
                        components::ButtonKind::Primary,
                        !state.busy && self.connected(&state) && self.runtime.access == runtime::DeviceAccess::Full,
                        Customize,
                    ).self_start()))
                .into_any_element();
        }
        let current = self.studio.value("launcher.home");
        for (id, name, detail, lead) in [
            (
                "launcher-stock",
                "Google TV",
                "Sample stock Home choice.",
                glyph::Tv,
            ),
            (
                "launcher-remotif",
                "Remotif",
                "Sample Remotif Home choice; does not install or change the TV.",
                glyph::Rocket,
            ),
        ] {
            let selected = current == name;
            page = page.child(
                ui::card()
                    .id(id)
                    .debug_selector(move || id.into())
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .border_color(rgb(if selected { pal().border_strong } else { pal().border }))
                    .when(selected, |d| d.bg(rgb(pal().amber_tint)))
                    .border_dashed()
                    .cursor_pointer()
                    .child(ui::icon(lead).text_color(rgb(pal().focus)))
                    .child(ui::heading(name))
                    .child(ui::body(detail))
                    .when(selected, |d| {
                        d.child(ui::badge("Selected", ui::Tone::Neutral).self_start())
                    })
                    .child(ui::provenance(ui::Provenance::DemoData, None))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.studio.propose(
                            "launcher.home",
                            Page::Launcher,
                            "Default Home preview",
                            name,
                            20,
                        );
                        cx.notify();
                    })),
            );
        }
        page.into_any_element()
    }

    pub(super) fn privacy_page(&self, state: &State, cx: &mut Context<Self>) -> AnyElement {
        self.cleanup_panel(state, cx).into_any_element()
    }

    pub(super) fn performance_page(&mut self, frame: Frame, cx: &mut Context<Self>) -> AnyElement {
        let state = self.runtime.state();
        let enabled = !state.demo
            && !state.busy
            && self.connected(&state)
            && self.runtime.access == runtime::DeviceAccess::Full;
        let page = div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(if frame.compact { 12. } else { 16. }))
            .child(ui::page_header(
                "Clean up",
                "Snappier TV",
                if state.demo {
                    "Sample animation, timer and display choices."
                } else {
                    "Choose how fast your TV moves, or free temporary cache space."
                },
                frame.display,
                None,
            ));
        if !state.demo {
            let current = self.runtime.animation_text.lock().unwrap().clone();
            let read = self.runtime.animation_read.lock().unwrap().clone();
            let mut scales = div().flex().flex_wrap().gap(px(8.));
            for scale in ["0", "0.25", "0.5", "0.75", "1", "1.5", "2", "5", "10"] {
                scales = scales.child(components::action(
                    format!("perf-scale-{scale}"),
                    if scale == "0" {
                        String::from("Off · 0×")
                    } else {
                        format!("{scale}×")
                    },
                    if current.split('·').all(|part| part.split_once(':').is_some_and(|(_, value)| value.trim().parse::<f32>().ok() == scale.parse::<f32>().ok())) {
                        components::ButtonKind::Primary
                    } else {
                        components::ButtonKind::Secondary
                    },
                    enabled,
                    SetAnimationScale {
                        scale: scale.into(),
                    },
                ));
            }
            let current = if let Some(error) = read.error.as_deref() {
                format!("Could not read current animation scales: {}", self.private_text(error))
            } else if current.is_empty() && !read.reading && read.device.is_some() {
                "No animation scale values were returned. Refresh to try again.".to_owned()
            } else if current.is_empty() {
                "Loading current animation scales…".to_owned()
            } else {
                current
            };
            return page
                .child(ui::card().p(px(24.)).flex().flex_col().gap(px(16.))
                    .child(ui::heading("Animation speed"))
                    .child(ui::body("Current window, transition and animator scales load automatically. Choose a speed to apply it immediately. Before the first write, Remotif saves the exact values locally, including settings that were unset. Undo checks the TV and current values before restoring."))
                    .child(components::action("perf-read-animations", "Refresh current values", components::ButtonKind::Secondary, enabled && !read.reading, ReadAnimations).self_start())
                    .child(ui::body(current))
                    .child(scales)
                    .child(components::action("perf-undo", "Undo saved animation changes", components::ButtonKind::Secondary, enabled, UndoSnappier).self_start())
                    .child(div().border_t(px(hairline())).border_color(rgb(pal().border)).pt(px(12.))
                        .child(ui::heading("Trim caches"))
                    .child(ui::body("Ask Android to trim package caches. Android decides what it can drop, so freed storage is not guaranteed. App data and sign-ins stay."))
                        .child(components::action("perf-trim-caches", "Trim Android caches", components::ButtonKind::Secondary, enabled, TrimCaches).self_start())))
                .into_any_element();
        }
        page.child(ui::notice(
            ui::NoticeTone::Info,
            "Demo choices. Nothing here is sent to a TV.",
            None,
        ))
        .child(section(
            "Motion",
            vec![
                self.choice_row(
                    "perf.animation",
                    Page::Performance,
                    "Animation speed",
                    "How fast menus and transitions move.",
                    &["1x", "0.5x", "Off"],
                    cx,
                )
                .into_any_element(),
            ],
        ))
        .child(section(
            "Timers",
            vec![
                self.choice_row(
                    "perf.screensaver",
                    Page::Performance,
                    "Screensaver",
                    "When the screensaver starts.",
                    &["5 min", "15 min", "Off"],
                    cx,
                )
                .into_any_element(),
                self.choice_row(
                    "perf.sleep",
                    Page::Performance,
                    "Sleep",
                    "When the TV goes to sleep.",
                    &["Never", "1 h", "4 h"],
                    cx,
                )
                .into_any_element(),
            ],
        ))
        .child(section(
            "Display",
            vec![
                self.setting_row(
                    "perf.framerate",
                    Page::Performance,
                    "Match frame rate",
                    "Switch the display to the video's frame rate.",
                    None,
                    cx,
                )
                .into_any_element(),
            ],
        ))
        .into_any_element()
    }

    pub(super) fn routines_page(&mut self, frame: Frame, cx: &mut Context<Self>) -> AnyElement {
        let state = self.runtime.state();
        let enabled = !state.demo
            && !state.busy
            && self.connected(&state)
            && self.runtime.access == runtime::DeviceAccess::Full;
        let page = div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(if frame.compact { 12. } else { 16. }))
            .child(ui::page_header(
                "Library",
                "Routines",
                if state.demo {
                    "Sample routine choices. Nothing is scheduled."
                } else {
                    "A daily 0.5× animation action while Remotif is open."
                },
                frame.display,
                None,
            ));
        if !state.demo {
            let clock = crate::tv_controls::load_clock();
            return page
                .child(ui::card().p(px(24.)).flex().flex_col().gap(px(16.))
                    .child(ui::heading(format!("Animation clock · {}", crate::tv_controls::format_clock(&clock))))
                    .child(ui::body("Arm a daily run at 23:59 on this computer's local clock. Remotif must stay open, and the selected TV must be connected when the minute arrives. The clock does not run between midnight and 08:00."))
                    .child(ui::body("Each run sets the three animation scales to 0.5× with the same saved-value Undo as Snappier TV. It does not change Home, dim the TV, hide apps or install a TV-side schedule."))
                    .child(div().flex().flex_wrap().gap(px(8.))
                        .child(components::action("routine-run", "Set animations to 0.5× now", components::ButtonKind::Primary, enabled, RunRoutine))
                        .child(components::action("routine-arm", "Arm daily at 23:59", components::ButtonKind::Secondary, enabled, ArmRoutineClock))
                        .child(components::action("routine-off", "Turn clock off", components::ButtonKind::Secondary,
                            !state.busy && clock.armed && self.runtime.access == runtime::DeviceAccess::Full, DisarmRoutineClock))))
                .into_any_element();
        }
        page.child(ui::notice(
            ui::NoticeTone::Info,
            "Preview only. Nothing here is scheduled or sent to a TV.",
            None,
        ))
        .child(section(
            "Scheduled",
            vec![
                self.setting_row(
                    "routine.bedtime",
                    Page::Routines,
                    "Bedtime screen",
                    "Does not dim the TV.",
                    None,
                    cx,
                )
                .into_any_element(),
                self.setting_row(
                    "routine.kids",
                    Page::Routines,
                    "Kids limits",
                    "Does not hide apps.",
                    None,
                    cx,
                )
                .into_any_element(),
            ],
        ))
        .child(section(
            "Automatic",
            vec![
                self.setting_row(
                    "routine.reapply",
                    Page::Routines,
                    "Reapply after an update",
                    "Does not change Home.",
                    None,
                    cx,
                )
                .into_any_element(),
            ],
        ))
        .into_any_element()
    }

    pub(super) fn system_inspector(&self, page: Page, state: &State) -> AnyElement {
        if state.demo {
            return self.notes_inspector(page, state);
        }
        let detail = match page {
            Page::Launcher => {
                "Review Home setup opens the guarded setup plan. This page does not select a default Home. Inspect the exact installation and app changes before confirming."
            }
            Page::Performance => {
                "Current Android animation scales load on connection. Each speed button applies all three values immediately and saves the exact original settings locally; Undo checks the TV and rejects unrelated changes. Cache trimming asks Android to drop package caches while preserving app data and sign-ins."
            }
            Page::Routines => {
                "The clock is local to this computer. An armed 23:59 run needs Remotif open and a connected selected TV. Turn clock off disarms future runs; animation Undo is available on Snappier TV."
            }
            _ => "Select a supported action to continue.",
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(ui::eyebrow(page.label()))
            .child(
                ui::badge(
                    if self.connected(state) {
                        "Connected TV"
                    } else {
                        "Connect a TV"
                    },
                    ui::Tone::Neutral,
                )
                .self_start(),
            )
            .child(ui::body(detail))
            .into_any_element()
    }
}
