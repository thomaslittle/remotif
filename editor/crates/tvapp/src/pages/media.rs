//! Live view and Screenshots. Live view is the one full-bleed stage in the app:
//! Live TV shares one stream with the other actual-TV surfaces.
//! Actual TV surfaces use a live stream; authored previews are separate.
use super::*;

/// Keys on the stage strip. Same labels and TV path as the Remote page.
const STRIP: [(&str, &[u8]); 9] = [
    ("Back", glyph::Undo2),
    ("Home", glyph::House),
    ("Left", glyph::ChevronLeft),
    ("Up", glyph::ChevronUp),
    ("OK", glyph::Circle),
    ("Down", glyph::ChevronDown),
    ("Right", glyph::ChevronRight),
    ("Volume down", glyph::Volume1),
    ("Volume up", glyph::Volume2),
];

impl TvApp {
    pub(super) fn mirror_page(
        &mut self,
        state: &State,
        frame: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let has_frame = self.live_image.is_some() && self.mirror_frame && !state.demo;
        let live = has_frame && self.mirror.is_fresh() && self.connected(state);
        let connected = self.connected(state);
        // Stage padding 20, strip 44, gap 16, notes row 28.
        let stage_h = self.body_budget(state, frame) - 28. - 12.;
        // Reserve status space throughout recovery so the picture never jumps.
        let controls = 32.;
        let tv_w = (frame.work - 40.)
            .min((stage_h - 40. - 44. - 16. - controls).max(120.) * 16. / 9.)
            .max(200.);
        self.grid.preview_w = tv_w;
        self.grid.row_h = tv_w * 9. / 16.;
        let last = self.studio.remote_last;
        if state.demo {
            // The frame adds 8 px around the demo image.
            self.grid.preview_w = (tv_w - 8.).max(190.);
            self.grid.row_h = self.grid.preview_w * 9. / 16.;
        }
        let tv_image = if state.demo {
            helpers::demo_frame(self.tv(state, cx)).into_any_element()
        } else {
            self.tv(state, cx).into_any_element()
        };
        div()
            .debug_selector(|| "live-stage-page".into())
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(12.))
            .child(ui::page_header(
                "Live",
                "Live TV",
                "Watch and steer your TV from here.",
                frame.display,
                Some(if live {
                    ui::badge("Live video", ui::Tone::Success).into_any_element()
                } else if state.demo {
                    ui::badge("Demo screen", ui::Tone::Neutral).into_any_element()
                } else {
                    ui::badge(self.mirror.picture_status(), ui::Tone::Neutral).into_any_element()
                }),
            ))
            .child(
                div()
                    .debug_selector(|| "live-stage".into())
                    .flex_1()
                    .min_h_0()
                    .rounded(px(14.))
                    .bg(rgb(pal().preview))
                    .border(px(hairline()))
                    .border_color(rgb(pal().border))
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(16.))
                    .child(tv_image)
                    // Show automatic connection progress without manual controls.
                    .when(
                        !self.mirror.message().is_empty(),
                        |d| {
                            d.child(
                                ui::meta(if self.still_preview {
                                    "Screenshot preview · not live video"
                                } else {
                                    self.mirror.picture_status()
                                })
                                    .text_center()
                                    .max_w(px(520.))
                                    .debug_selector(|| "mirror-stage-message".into()),
                            )
                        },
                    )
                    .child(
                        div()
                            .h(px(44.))
                            .px(px(6.))
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .rounded(px(12.))
                            .bg(crate::window_effects::surface(pal().surface_1))
                            .border(px(hairline()))
                            .border_color(rgb(pal().border_strong))
                            .children(STRIP.iter().enumerate().map(|(index, (label, lead))| {
                                let label = *label;
                                let lead: &'static [u8] = lead;
                                let recent = last.is_some_and(|(key, at)| {
                                    key == label && at.elapsed() < Duration::from_millis(400)
                                });
                                div()
                                    .flex()
                                    .items_center()
                                    .when(index == 2 || index == 7, |d| {
                                        d.child(
                                            div().w(px(1.)).h(px(20.)).mx(px(4.)).bg(rgb(pal().border)),
                                        )
                                    })
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("stage-{label}")))
                                            .debug_selector(move || format!("stage-{label}"))
                                            .size(px(32.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded(px(8.))
                                            .when(recent, |d| d.bg(rgb(pal().amber_tint)))
                                            .when(connected, |d| {
                                                d.cursor_pointer()
                                                    .hover(|s| s.bg(crate::window_effects::surface(pal().surface_3)))
                                                    .active(|s| s.bg(rgb(pal().pressed)))
                                            })
                                            .when(!connected, |d| d.opacity(0.4))
                                            .child(ui::icon(lead).text_color(rgb(if recent {
                                                ACCENT
                                            } else {
                                                pal().text_1
                                            })))
                                            .tooltip(move |_, cx| {
                                                chrome::Tooltip::view(label, None, cx)
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if !this.connected(&this.runtime.state()) {
                                                    return;
                                                }
                                                this.studio.remote_last =
                                                    Some((label, Instant::now()));
                                                this.runtime.send_key(label);
                                                cx.notify();
                                            })),
                                    )
                            })),
                    ),
            )
            .child(
                div()
                    .h(px(28.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(live, |d| d.child(ui::badge("Live video · no audio", ui::Tone::Neutral)))
                    .child(components::action("live-full-remote", "More controls & typing", components::ButtonKind::Ghost, true, RemotePopover))
                    .child(div().flex_1())
                    .child(
                        ui::meta(match last {
                            Some((key, _)) if connected => format!("Sent {key}"),
                            _ if connected => "Keys go to the connected TV".into(),
                            _ => "Connect a TV to use the remote strip".into(),
                        })
                        .text_color(rgb(pal().text_3)),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn mirror_inspector(&self, state: &State) -> AnyElement {
        crate::mirror_ui::panel(
            &self.mirror,
            self.tv_name(state),
            !state.demo
                && !state.busy
                && state.inventory_ready()
                && self.runtime.access == runtime::DeviceAccess::Full,
            &self.sheet_focus,
            self.studio.mirror_diagnostics,
        )
        .into_any_element()
    }

    pub(super) fn capture_page(&mut self, frame: Frame, _cx: &mut Context<Self>) -> AnyElement {
        let state = self.runtime.state();
        let connected = self.connected(&state) && !state.demo;
        let capture = self.runtime.capture_state.lock().unwrap().clone();
        let files = crate::captures::list();
        let why_off = if state.demo {
            Some("Demo mode has no TV to capture")
        } else if !self.connected(&state) {
            Some("Connect a TV to capture its screen")
        } else {
            None
        };
        let shot_reason = why_off.or(capture.loading.then_some("A screenshot is already being taken"));
        let clip_reason = why_off.or(state.busy.then_some("Wait for the current task to finish"));
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(16.))
            .child(ui::page_header(
                "Live",
                "Screenshots",
                "Capture your TV. Saved images appear here automatically.",
                frame.display,
                Some(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            components::action(
                                "capture-shot",
                                if capture.loading {
                                    "Taking screenshot…"
                                } else {
                                    "Take screenshot"
                                },
                                components::ButtonKind::Primary,
                                connected && !capture.loading,
                                QuickAction { id: "shot".into() },
                            )
                            .debug_selector(|| "capture-shot".into())
                            .tooltip({
                                let reason = shot_reason;
                                move |_, cx| {
                                    chrome::Tooltip::view(
                                        reason.unwrap_or("Capture the TV's current screen"),
                                        None,
                                        cx,
                                    )
                                }
                            }),
                        )
                        .child(
                            components::action(
                                "capture-record",
                                "Record 3 seconds",
                                components::ButtonKind::Secondary,
                                connected && !state.busy,
                                CaptureClip,
                            )
                            .debug_selector(|| "capture-record".into())
                            .tooltip({
                                let reason = clip_reason;
                                move |_, cx| {
                                    chrome::Tooltip::view(
                                        reason.unwrap_or("Record a 3 second clip of the TV"),
                                        None,
                                        cx,
                                    )
                                }
                            }),
                        )
                        .into_any_element(),
                ),
            ))
            .when(!capture.message.is_empty(), |d| {
                d.child(
                    ui::meta(self.private_text(&capture.message))
                        .debug_selector(|| "capture-status".into()),
                )
            })
            .child(if files.is_empty() {
                ui::card()
                    .child(ui::empty_state(
                        glyph::Camera,
                        "No captures yet",
                        if connected {
                            "Take a screenshot to save the current TV screen."
                        } else {
                            "Connect your TV to take a screenshot."
                        },
                        None,
                    ))
                    .into_any_element()
            } else {
                div()
                    .id("capture-gallery")
                    .debug_selector(|| "capture-gallery".into())
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .content_start()
                    .gap(px(16.))
                    .children(files.into_iter().enumerate().map(|(index, file)| {
                        let path = file.path.clone();
                        ui::card()
                            .debug_selector(move || format!("saved-capture-{index}"))
                            .w(px(if frame.compact { 184. } else { 220. }))
                            .flex_shrink_0()
                            .overflow_hidden()
                            .child(div().h(px(124.)).w_full().bg(rgb(pal().preview)).child(
                                if file.clip {
                                    div()
                                        .size_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(ui::icon(glyph::Film))
                                        .into_any_element()
                                } else {
                                    img(file.thumbnail)
                                        .size_full()
                                        .object_fit(ObjectFit::Contain)
                                        .into_any_element()
                                },
                            ))
                            .child(
                                div()
                                    .p(px(12.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.))
                                    .child(ui::title(if file.clip {
                                        "Video clip"
                                    } else {
                                        "Screenshot"
                                    }))
                                    .child(ui::meta(file.name).truncate())
                                    .child(
                                        components::control(
                                            ("capture-reveal", index),
                                            "Show file",
                                            components::ButtonKind::Secondary,
                                            true,
                                        )
                                        .on_click(move |_, _, cx| cx.reveal_path(&path)),
                                    ),
                            )
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }
}
