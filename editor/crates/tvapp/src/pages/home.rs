//! Home: an overview of this TV — what's on screen, each area at a glance, and
//! the latest backup. Live view is the immersive stage; Home is the summary.
use super::*;
use crate::studio::Page;

impl TvApp {
    pub(super) fn home_page(
        &mut self,
        state: &State,
        frame: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // On a large window the overview keeps a composed width, centred,
        // instead of stretching cards and the TV image edge to edge.
        const MAX_W: f32 = 1360.;
        let mut frame = frame;
        frame.work = frame.work.min(MAX_W);
        let connected = self.connected(state);
        let (status, tone) = if state.phase == Phase::Done {
            ("Changes applied · your backup is saved", GREEN)
        } else if state.demo {
            ("Demo TV · nothing is connected", pal().text_3)
        } else if connected {
            ("Connected · every change is backed up first", GREEN)
        } else if state.busy {
            ("Connecting…", ACCENT)
        } else {
            ("Not connected", pal().text_3)
        };
        let count = selected_count(state);
        let summary = self.backup_summary(state);
        // The hero (display name + status) replaces the page header here.
        let hero = 76.;
        let budget = self.body_budget(state, frame) + 48. + 16. - hero;
        let thumb_w = (frame.work * if frame.work < 700. { 0.5 } else { 0.56 })
            .min((budget - 24. - 52. - 88. - 80.).max(90.) * 16. / 9.)
            .max(200.);
        self.grid.preview_w = thumb_w;
        self.grid.row_h = thumb_w * 9. / 16.;
        let areas: [(&str, &'static [u8], &str, String, Page); 4] = [
            (
                "area-customize",
                glyph::Palette,
                "Designs",
                if state.demo {
                    format!(
                        "Home screen · {} wallpaper",
                        self.studio.value("home.wallpaper")
                    )
                } else {
                    "Edit the design on your TV, or start from a template".into()
                },
                Page::Designer,
            ),
            (
                "area-cleanup",
                glyph::BrushCleaning,
                "Clean up",
                if count == 0 {
                    "Debloat, ads and tracking, animation speed".into()
                } else {
                    format!(
                        "{count} {} ready to review · nothing changes yet",
                        if count == 1 { "app" } else { "apps" }
                    )
                },
                Page::Cleanup,
            ),
            (
                "area-live",
                glyph::MonitorPlay,
                "Live",
                "Live view, remote, screenshots and health".into(),
                Page::Mirror,
            ),
            (
                "area-library",
                glyph::ArchiveRestore,
                "Library",
                if summary.demo {
                    format!("Demo · {} · {}", summary.title, summary.detail)
                } else if summary.saved {
                    format!("{} · {}", summary.title, summary.detail)
                } else {
                    "Your first backup is saved before your first change".into()
                },
                Page::Backups,
            ),
        ];
        let on_screen = if state.demo {
            self.grid.preview_w = (thumb_w - 8.).max(190.);
            self.grid.row_h = self.grid.preview_w * 9. / 16.;
            helpers::demo_frame(self.tv(state, cx)).into_any_element()
        } else if connected {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(self.tv(state, cx))
                .child(ui::meta(if self.still_preview {
                    "Screenshot preview · not live video"
                } else {
                    self.mirror.picture_status()
                }))
                .into_any_element()
        } else {
            ui::card()
                .w(px(thumb_w))
                .h(px(thumb_w * 9. / 16.))
                .flex()
                .items_center()
                .justify_center()
                .child(ui::empty_state(
                    glyph::MonitorPlay,
                    "Not watching",
                    "Connect a TV to see its screen.",
                    None,
                ))
                .into_any_element()
        };
        div()
            .debug_selector(|| "home-overview".into())
            .w_full()
            .max_w(px(MAX_W))
            .mx_auto()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(16.))
            .child(
                div()
                    .h(px(hero - 16.))
                    .flex_shrink_0()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .debug_selector(|| "home-tv-name".into())
                                    .truncate()
                                    .text_size(px(36.))
                                    .line_height(px(40.))
                                    .font_weight(FontWeight(300.))
                                    .text_color(rgb(pal().text_1))
                                    .child(self.tv_name(state)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(ui::dot(tone))
                                    .child(ui::body(status).truncate()),
                            ),
                    ),
                // The status line and the titlebar badge already say "Demo".
            )
            .when(connected && state.home.missing(), |d| {
                d.child(
                    ui::notice(
                        ui::NoticeTone::Warning,
                        "Remotif Home isn't installed on this TV. Designs, cards and the screensaver need it.",
                        Some(
                            components::action(
                                "home-set-up-remotif",
                                "Set up Remotif Home",
                                components::ButtonKind::Primary,
                                true,
                                Navigate {
                                    page: Page::Launcher,
                                },
                            )
                            .debug_selector(|| "home-set-up-remotif".into())
                            .into_any_element(),
                        ),
                    )
                    .debug_selector(|| "home-missing-remotif".into()),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(20.))
                    .child(
                        div()
                            .w(px(thumb_w))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(ui::label("On screen now"))
                            .child(on_screen)
                            .child(
                                div()
                                    .pt(px(4.))
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(8.))
                                    .child(
                                        components::action(
                                            "quick-remote",
                                            "Remote",
                                            components::ButtonKind::Ghost,
                                            true,
                                            Navigate { page: Page::Remote },
                                        )
                                        .debug_selector(|| "quick-remote".into()),
                                    ),
                            )
                            .child(div().pt(px(8.)).child(ui::label("Latest backup")))
                            .child({
                                let card = ui::card().px(px(4.)).flex().flex_col().child(
                                    ui::row(
                                        "recent-backup",
                                        Some(glyph::ArchiveRestore),
                                        summary.title.clone(),
                                        summary.detail.clone(),
                                    )
                                    .when(summary.saved && !summary.demo, |d| {
                                        d.child(ui::badge("Saved", ui::Tone::Success))
                                    })
                                    .on_click(|_, window, cx| {
                                        window.dispatch_action(
                                            Box::new(Navigate { page: Page::Backups }),
                                            cx,
                                        )
                                    }),
                                );
                                if summary.demo {
                                    card.border_dashed().into_any_element()
                                } else {
                                    card.into_any_element()
                                }
                            })
                            .when(summary.demo, |d| {
                                d.child(ui::provenance(ui::Provenance::DemoData, None))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(ui::label("Your TV, by area"))
                            .child(div().flex().flex_col().gap(px(6.)).children(
                                areas.into_iter().map(|(id, lead, title, detail, page)| {
                                    area_row(id, lead, title, detail, page)
                                }),
                            )),
                    ),
            )
            .child(
                div().flex_shrink_0().flex().gap(px(8.)).children(
                    [
                        ("quick-shot", glyph::Camera, "Screenshot", Page::Capture),
                        ("quick-health", glyph::HeartPulse, "Health", Page::Health),
                        ("quick-presets", glyph::Layers, "Designs", Page::Designer),
                        ("quick-apps", glyph::LayoutGrid, "Apps", Page::Apps),
                    ]
                    .map(|(id, lead, label, page)| {
                        div()
                            .id(id)
                            .debug_selector(move || id.into())
                            .flex_1()
                            .min_w_0()
                            .h(px(44.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .rounded(px(RADIUS))
                            .border(px(hairline()))
                            .border_color(rgb(pal().border))
                            .cursor_pointer()
                            .hover(|s| s.bg(crate::window_effects::surface(pal().surface_1)))
                            .child(ui::icon(lead))
                            .child(ui::body(label).text_color(rgb(pal().text_1)).truncate())
                            .on_click(move |_, window, cx| {
                                window.dispatch_action(Box::new(Navigate { page }), cx)
                            })
                    }),
                ),
            )
            .into_any_element()
    }

    /// The Home inspector keeps the original guarded cleanup states.
    pub(super) fn home_inspector(&mut self, state: &State, cx: &mut Context<Self>) -> AnyElement {
        if self.design_system {
            return self.design_tokens(cx).into_any_element();
        }
        let report = self.health_report(state);
        let readings: Vec<_> = report
            .lines()
            .filter_map(|line| {
                let mut parts = line.split('|');
                let label = parts.next()?.trim();
                let value = parts.next()?.trim();
                if !["Storage", "Memory", "Wi-Fi", "Network", "Temperature"].contains(&label)
                    || value.is_empty()
                {
                    return None;
                }
                let fraction = parts.next().and_then(|value| value.parse::<f32>().ok());
                let value = if label == "Temperature" {
                    health::thermal_word(value)
                } else {
                    value.to_string()
                };
                Some((label.to_string(), value, fraction))
            })
            .collect();
        let content = match state.phase {
            Phase::Setup | Phase::Searching => div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(ui::eyebrow("Connection"))
                .child(ui::title("Looking for your TV"))
                .child(ui::body(
                    "Keep it awake and on the same Wi-Fi as this computer.",
                ))
                .child(components::action(
                    "inspector-detect",
                    "Look for my TV",
                    components::ButtonKind::Secondary,
                    !state.busy,
                    Detect,
                ))
                .into_any_element(),
            Phase::Found => {
                if self
                    .selected_tv(state)
                    .is_some_and(|tv| tv.state == "unauthorized")
                {
                    self.allow_waiting().into_any_element()
                } else {
                    self.choose(state, cx).into_any_element()
                }
            }
            Phase::Applying | Phase::Restoring => self.progress(state).into_any_element(),
            Phase::Done => self.done(state, cx).into_any_element(),
            Phase::Error => self.error(state, cx).into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(content)
            .child(ui::divider())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(ui::eyebrow("TV status"))
                            .when(state.demo, |d| {
                                d.child(ui::provenance(ui::Provenance::DemoData, None))
                            })
                            .when(!state.demo && !readings.is_empty(), |d| {
                                d.child(ui::badge("Last read", ui::Tone::Neutral))
                            }),
                    )
                    .children(readings.iter().map(|(label, value, fraction)| {
                        health_line(label.clone(), self.private_text(value), *fraction)
                    }))
                    .when(readings.is_empty(), |d| {
                        d.child(ui::body(if self.connected(state) {
                            "Loading storage, memory and network details…"
                        } else {
                            "Connect a TV to read its status."
                        }))
                    })
                    .when(!state.demo, |d| {
                        d.child(components::action(
                            "inspector-health-read",
                            "Refresh status",
                            components::ButtonKind::Secondary,
                            self.connected(state)
                                && !state.busy
                                && self.runtime.access == runtime::DeviceAccess::Full,
                            ReadHealth,
                        ))
                    })
                    .child(
                        components::action(
                            "inspector-health",
                            "Open health report",
                            components::ButtonKind::Secondary,
                            true,
                            Navigate { page: Page::Health },
                        )
                        .self_start(),
                    ),
            )
            .into_any_element()
    }
}

fn health_line(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    fraction: Option<f32>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .justify_between()
                .child(ui::meta(label))
                .child(ui::meta(value).text_color(rgb(pal().text_1))),
        )
        .when_some(
            fraction.filter(|value| value.is_finite() && *value > 0.0),
            |d, fraction| d.child(ui::meter(fraction.clamp(0.0, 1.0), pal().text_2)),
        )
}

/// One area of the TV: icon tile, name, a real one-line status, and a way in.
fn area_row(
    id: &'static str,
    lead: &'static [u8],
    title: &'static str,
    detail: String,
    page: Page,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .h(px(64.))
        .flex_shrink_0()
        .px(px(14.))
        .flex()
        .items_center()
        .gap(px(14.))
        .rounded(px(RADIUS))
        .bg(crate::window_effects::surface(pal().surface_1))
        .border(px(hairline()))
        .border_color(rgb(pal().border))
        .cursor_pointer()
        .hover(|s| s.bg(crate::window_effects::surface(pal().surface_2)).border_color(rgb(pal().border_strong)))
        .child(
            div()
                .size(px(32.))
                .flex_shrink_0()
                .rounded(px(8.))
                .bg(alpha(pal().focus, 0.1))
                .flex()
                .items_center()
                .justify_center()
                .child(ui::icon(lead).text_color(rgb(pal().focus))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(ui::title(title))
                .child(ui::meta(detail).line_clamp(2)),
        )
        .child(ui::icon(glyph::ChevronRight).text_color(rgb(pal().text_3)))
        .on_click(move |_, window, cx| window.dispatch_action(Box::new(Navigate { page }), cx))
}
