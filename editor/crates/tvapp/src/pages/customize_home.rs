//! Home screen: widgets, app row order, wallpaper and layout for the Remotif
//! launcher, drawn on a mock Google TV Home. Preview data; queued changes only.
use super::*;
use crate::studio::{Page, Studio};

pub const WIDGETS: [(&str, &str, &str); 5] = [
    (
        "widget.clock",
        "Clock",
        "Time and date in the corner of Home.",
    ),
    (
        "widget.weather",
        "Weather",
        "Current conditions for your city.",
    ),
    (
        "widget.usage",
        "Usage meters",
        "Values from a LAN JSON endpoint you provide.",
    ),
    (
        "widget.nowplaying",
        "Now playing",
        "What is playing on the TV right now.",
    ),
    (
        "widget.calendar",
        "Calendar",
        "Your next event at a glance.",
    ),
];

/// Flat tile colors for well-known apps on the mock Home. Data, not theme.
const APP_TILES: [(&str, u32, u32); 6] = [
    ("YouTube", 0xff0033, 0xffffff),
    ("SmartTube", 0xc62828, 0xffffff),
    ("Plex", 0x1f1f1f, 0xe5a00d),
    ("Twitch", 0x9146ff, 0xffffff),
    ("Spotify", 0x1db954, 0x0b0b0b),
    ("Netflix", 0x0b0b0b, 0xe50914),
];

const WALLPAPERS: [(&str, u32); 3] = [
    ("Galaxy", 0x110f16),
    ("Night sky", 0x0c1119),
    ("Solid", 0x141414),
];

/// Mock Google TV Home, scaled to the frame. Overlay chips are the only frosted
/// surfaces in the app.
/// The TV mock is TV output: fixed ink, never the interface theme.
const TV_INK: u32 = 0xf2f2f2;

pub fn google_tv_home(studio: &Studio, width: f32, _height: f32, label: &str) -> Div {
    let k = (width / 880.).clamp(0.4, 1.4);
    let on = |key: &str| studio.value(key) == "On";
    let wallpaper = studio.value("home.wallpaper");
    let fill = WALLPAPERS
        .iter()
        .find(|(name, _)| *name == wallpaper)
        .map(|(_, color)| *color)
        .unwrap_or(0x110f16);
    let centered = studio.value("home.layout") == "Center";
    let order = &studio.app_order;
    let frosted = |text: &'static str, lead: &'static [u8]| {
        preview_chip()
            .h(px(28. * k))
            .px(px(12. * k))
            .flex()
            .items_center()
            .gap(px(6. * k))
            .child(
                bezel::icons::icon(lead)
                    .size(px(14. * k))
                    .text_color(rgb(TV_INK)),
            )
            .child(
                div()
                    .text_size(px(12. * k))
                    .line_height(px(16. * k))
                    .child(text),
            )
    };
    let widget_card = |content: Div| {
        preview_chip()
            .rounded(px(12. * k))
            .p(px(12. * k))
            .w(px(220. * k))
            .child(content)
    };
    div()
        .size_full()
        .bg(rgb(fill))
        .text_color(rgb(TV_INK))
        .p(px(28. * k))
        .flex()
        .flex_col()
        .justify_between()
        .child(
            div()
                .flex()
                .justify_between()
                .items_start()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4. * k))
                        .when(centered, |d| d.flex_1().items_center())
                        .when(on("widget.clock"), |d| {
                            d.child(
                                div()
                                    .text_size(px(11. * k))
                                    .line_height(px(14. * k))
                                    .text_color(alpha(TV_INK, 0.7))
                                    .child("GOOD EVENING"),
                            )
                            .child(
                                div()
                                    .text_size(px(56. * k))
                                    .line_height(px(60. * k))
                                    .font_weight(FontWeight(300.))
                                    .child("5:51"),
                            )
                            .child(
                                div()
                                    .text_size(px(12. * k))
                                    .line_height(px(16. * k))
                                    .text_color(alpha(TV_INK, 0.7))
                                    .child("SUNDAY 18 OCTOBER"),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap(px(8. * k))
                        .child(
                            div()
                                .flex()
                                .gap(px(6. * k))
                                .child(frosted("Inputs", glyph::Cable))
                                .child(frosted("Wi-Fi", glyph::Wifi))
                                .child(frosted("Settings", glyph::Settings)),
                        )
                        .when(on("widget.weather"), |d| {
                            d.child(widget_card(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(30. * k))
                                            .line_height(px(36. * k))
                                            .font_weight(FontWeight(300.))
                                            .child("60°"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .items_end()
                                            .child(div().text_size(px(13. * k)).child("Clear"))
                                            .child(
                                                div()
                                                    .text_size(px(10. * k))
                                                    .text_color(alpha(TV_INK, 0.7))
                                                    .child("H 62°  L 38°"),
                                            ),
                                    ),
                            ))
                        })
                        .when(on("widget.usage"), |d| {
                            d.child(widget_card(
                                div().flex().flex_col().gap(px(6. * k)).children(
                                    [("Session", 0.14), ("Week", 0.49)].map(|(name, value)| {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(4. * k))
                                            .child(
                                                div()
                                                    .flex()
                                                    .justify_between()
                                                    .text_size(px(10. * k))
                                                    .line_height(px(12. * k))
                                                    .child(name)
                                                    .child(format!("{}%", (value * 100.) as u32)),
                                            )
                                            .child(
                                                div()
                                                    .h(px(3. * k))
                                                    .rounded_full()
                                                    .bg(alpha(TV_INK, 0.18))
                                                    .child(
                                                        div()
                                                            .h_full()
                                                            .w(relative(value))
                                                            .rounded_full()
                                                            .bg(rgb(TV_INK)),
                                                    ),
                                            )
                                    }),
                                ),
                            ))
                        })
                        .when(on("widget.nowplaying"), |d| {
                            d.child(widget_card(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(10. * k))
                                            .text_color(alpha(TV_INK, 0.7))
                                            .child("NOW PLAYING"),
                                    )
                                    .child(
                                        div().text_size(px(13. * k)).child("Lo-fi beats · Spotify"),
                                    ),
                            ))
                        })
                        .when(on("widget.calendar"), |d| {
                            d.child(widget_card(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(10. * k))
                                            .text_color(alpha(TV_INK, 0.7))
                                            .child("NEXT · 7:30 PM"),
                                    )
                                    .child(div().text_size(px(13. * k)).child("Movie night")),
                            ))
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10. * k))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(13. * k))
                                .line_height(px(16. * k))
                                .text_color(alpha(TV_INK, 0.8))
                                .child("Your apps"),
                        )
                        .child(
                            preview_chip()
                                .px(px(8. * k))
                                .h(px(20. * k))
                                .text_size(px(10. * k))
                                .line_height(px(20. * k))
                                .child(label.to_owned()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10. * k))
                        .children(order.iter().enumerate().map(|(index, name)| {
                            let (_, fill, ink) = APP_TILES
                                .iter()
                                .find(|(tile, _, _)| tile == name)
                                .copied()
                                .unwrap_or((name, 0x2a2a2c, TV_INK));
                            div()
                                .flex_1()
                                .h(px(64. * k))
                                .rounded(px(8. * k))
                                .bg(rgb(fill))
                                .when(index == 0, |d| {
                                    d.border(px(2. * k)).border_color(rgb(WHITE))
                                })
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(13. * k))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(ink))
                                .child(*name)
                        })),
                ),
        )
}

impl TvApp {
    pub(super) fn home_screen_page(&mut self, frame: Frame, cx: &mut Context<Self>) -> AnyElement {
        let state = self.runtime.state();
        self.motif_cards_sync();
        let budget = self.body_budget(&state, frame);
        if !state.demo {
            let enabled = !state.busy
                && self.connected(&state)
                && self.runtime.access == runtime::DeviceAccess::Full;
            if self.studio.open_home_review {
                return div().flex().flex_col().gap(px(16.))
                    .debug_selector(|| "open-home-review".into())
                    .child(ui::page_header("Cards & dock", "Switch the TV screen?", "Choose which Home experience to show.", frame.display, None))
                    .child(ui::card().p(px(24.)).flex().flex_col().gap(px(16.))
                        .child(ui::body("This leaves the current TV screen and opens classic Remotif Home with its stored design."))
                        .child(ui::body("No design is applied or erased. Your saved designs, default Home and existing Undo records stay unchanged."))
                        .child(div().flex().flex_wrap().gap(px(8.))
                            .child(components::action("open-home-cancel", "Stay here", components::ButtonKind::Secondary, true, CancelOpenTvHome).debug_selector(|| "open-home-cancel".into()))
                            .child(components::action("open-home-confirm", "Switch TV screen", components::ButtonKind::Primary, enabled, ConfirmOpenTvHome).debug_selector(|| "open-home-confirm".into()))))
                    .into_any_element();
            }
            let preview_w = (frame.work * 0.58).min((budget - 24.) * 16. / 9.).max(220.);
            self.grid.preview_w = preview_w;
            self.grid.row_h = preview_w * 9. / 16.;
            return div().flex().flex_col().h_full().min_h_0().gap(px(16.))
                .child(ui::page_header("Customize","Cards & dock","Edit classic Home cards and settings. Whole-Home designs have their own editor.",frame.display,
                    Some(components::action("design-home-ai","Design with Motif",components::ButtonKind::Primary,true,Navigate{page:Page::Agents})
                        .debug_selector(|| "design-home-ai".into()).into_any_element())))
                .child(div().flex_1().min_h_0().flex().gap(px(20.))
                    .child(div().id("home-controls-scroll").w(px(preview_w)).min_h_0().overflow_y_scroll().flex_shrink_0().flex().flex_col().gap(px(8.))
                        .child(ui::label("Actual TV screen"))
                        .child(self.tv(&state,cx))
                        .child(ui::meta(if self.mirror_frame { "Live TV · video without audio" } else { "Connecting to the TV’s live picture…" }))
                        .child(components::action("open-tv-home","Switch to classic / design Home…",components::ButtonKind::Secondary,enabled,OpenTvHome)
                            .debug_selector(|| "open-tv-home".into()).self_start())
                        .child(div().pt(px(4.)).child(ui::label("Start from")))
                        .child(ui::card().p(px(12.)).flex().flex_col().gap(px(8.))
                            .child(ui::meta("Classic Home preset: replaces its dock, colors and screensaver settings. Exact Undo is saved first. This is separate from your design document."))
                            .child(div().flex().flex_wrap().gap(px(8.))
                                .child(components::action("home-night-sky","Apply night-sky settings",components::ButtonKind::Secondary,enabled,PushHome))
                                .child(components::action("home-restore-custom","Restore custom Home…",components::ButtonKind::Secondary,enabled,HomeReviewUndo))))
                        .child(ui::card().p(px(12.)).flex().flex_col().gap(px(6.))
                            .child(ui::label("Also on this Home"))
                            .child(self.installed_widgets_panel())))
                    .child(div().flex_1().min_w_0().min_h_0().flex().flex_col().gap(px(8.))
                        .child(ui::label("Cards Motif wrote"))
                        .child(ui::card().p(px(12.)).flex_1().min_h_0().flex().flex_col().gap(px(8.))
                            .child(self.motif_cards_panel(cx)))))
                .into_any_element();
        }
        let width = (frame.work * 0.6)
            .min((budget - 24. - 140.) * 16. / 9.)
            .max(220.);
        let height = width * 9. / 16.;
        let changes = self
            .studio
            .pending
            .iter()
            .filter(|item| item.page == Page::HomeScreen)
            .count();
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(16.))
            .child(ui::page_header(
                "Make it yours",
                "Home screen",
                "Widgets, app row and wallpaper for the Remotif launcher.",
                frame.display,
                None,
            ))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(20.))
                    .child(
                        div()
                            .w(px(width))
                            .flex_shrink_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(ui::label("Preview"))
                            .child(
                                div()
                                    .w(px(width))
                                    .h(px(height))
                                    .flex_shrink_0()
                                    .rounded(px(RADIUS_MEDIA))
                                    .border(px(hairline()))
                                    .border_dashed()
                                    .border_color(rgb(pal().border_strong))
                                    .overflow_hidden()
                                    .child(google_tv_home(
                                        &self.studio,
                                        width,
                                        height,
                                        &format!("Preview · {changes} changes"),
                                    )),
                            )
                            .child(ui::provenance(ui::Provenance::Demo, None))
                            .child(div().pt(px(4.)).child(ui::label("App row order")))
                            .child(
                                ui::pane()
                                    .flex_1()
                                    .id("home-app-order-scroll")
                                    .overflow_y_scroll()
                                    .p(px(4.))
                                    .children(self.studio.app_order.clone().into_iter().enumerate().map(
                                        |(index, name)| {
                                            let last = self.studio.app_order.len() - 1;
                                            ui::row(
                                                ("order", index),
                                                Some(glyph::GripVertical),
                                                name,
                                                format!("Position {}", index + 1),
                                            )
                                            .h(px(44.))
                                            .child(
                                                ui::icon_button(
                                                    ["up-0", "up-1", "up-2", "up-3", "up-4", "up-5"][index % 6],
                                                    glyph::ArrowUp,
                                                    "Move up",
                                                    None,
                                                )
                                                .when(index == 0, |d| d.opacity(0.4))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if index > 0 {
                                                        this.move_app(index, index - 1);
                                                    }
                                                    cx.notify();
                                                })),
                                            )
                                            .child(
                                                ui::icon_button(
                                                    ["down-0", "down-1", "down-2", "down-3", "down-4", "down-5"][index % 6],
                                                    glyph::ArrowDown,
                                                    "Move down",
                                                    None,
                                                )
                                                .when(index == last, |d| d.opacity(0.4))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if index < last {
                                                        this.move_app(index, index + 1);
                                                    }
                                                    cx.notify();
                                                })),
                                            )
                                        },
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(ui::label("Widgets"))
                            .child(
                                ui::pane()
                                    .h(px(210.))
                                    .flex_shrink_0()
                                    .id("home-widgets-scroll")
                                    .overflow_y_scroll()
                                    .p(px(4.))
                                    .children(WIDGETS.iter().enumerate().map(|(index, (key, name, detail))| {
                                        let key = *key;
                                        let name = *name;
                                        let on = self.studio.value(key) == "On";
                                        let selected = self.studio.selected_widget == index;
                                        ui::row_wrap(("widget", index), None, name, *detail)
                                            .debug_selector(move || format!("widget-{index}"))
                                            .cursor_pointer()
                                            .when(selected, |d| d.bg(crate::window_effects::surface(pal().surface_2)))
                                            .when(self.studio.is_pending(key), |d| {
                                                d.child(ui::badge("Pending", ui::Tone::Amber))
                                            })
                                            .child(components::switch(
                                                SharedString::from(format!("widget-switch-{index}")).into(),
                                                on,
                                                true,
                                            ).tab_stop(true).accessibility_label(name).on_change(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.studio.toggle(key, Page::HomeScreen, name);
                                                this.studio.selected_widget = index;
                                                cx.notify();
                                            })))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.studio.toggle(key, Page::HomeScreen, name);
                                                this.studio.selected_widget = index;
                                                cx.notify();
                                            }))
                                    })),
                            )
                            .child(div().pt(px(4.)).child(ui::label("Cards Motif wrote")))
                            .child(ui::card().flex_1().min_h_0().p(px(12.)).flex().flex_col().gap(px(8.))
                                .child(self.motif_cards_panel(cx))),
                    ),
            )
            .into_any_element()
    }
    /// Reorder the queued row; the pending change carries the full order.
    pub(crate) fn move_app(&mut self, from: usize, to: usize) {
        self.studio.app_order.swap(from, to);
        self.studio.propose_order();
    }

    pub(super) fn home_screen_inspector(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.runtime.state();
        let enabled = !state.busy
            && !state.demo
            && self.connected(&state)
            && self.runtime.access == runtime::DeviceAccess::Full;
        if !state.demo {
            return div().flex().flex_col().gap(px(16.))
                .child(ui::eyebrow("Live Home"))
                .child(ui::heading("A design you can put on your TV"))
                .child(ui::body("Motif reads this TV's capabilities before planning. Review the dock, colors and cards in its native confirmation panel, then apply. A durable backup preserves the exact previous layout and screensaver."))
                .child(ui::meta("Custom cards need Remotif Home 3. Motif can fetch supported news and connected account snapshots on this computer. Cards refresh when you ask."))
                .child(components::action("home-custom-undo","Restore custom Home…",components::ButtonKind::Secondary,enabled,HomeReviewUndo).w_full())
                .child(components::action("home-preset-undo","Undo night-sky preset",components::ButtonKind::Secondary,enabled,UndoHome).w_full())
                .into_any_element();
        }
        let index = self.studio.selected_widget.min(WIDGETS.len() - 1);
        let (key, name, detail) = WIDGETS[index];
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(ui::eyebrow("Widget"))
            .child(ui::heading(name))
            .child(ui::body(detail))
            .child(self.setting_row(key, Page::HomeScreen, name, "Show on Home", None, cx))
            .child(ui::divider())
            .child(ui::eyebrow("Wallpaper"))
            .child(self.inspector_choice("home.wallpaper", "Wallpaper", &["Galaxy", "Night sky", "Solid"], cx))
            .child(ui::eyebrow("Layout"))
            .child(self.inspector_choice("home.layout", "Layout", &["Left", "Center"], cx))
            .child(ui::divider())
            .child(
                components::action(
                    "apply-home-layout",
                    "Apply night sky to this TV",
                    components::ButtonKind::Primary,
                    enabled,
                    PushHome,
                )
                .w_full(),
            )
            .child(
                components::action(
                    "undo-home-layout",
                    "Undo home layout",
                    components::ButtonKind::Secondary,
                    enabled,
                    UndoHome,
                )
                .w_full(),
            )
            .child(components::action("undo-custom-home","Restore custom Home…",components::ButtonKind::Secondary,enabled,HomeReviewUndo).w_full())
            .child(ui::meta(
                "Apply sets the installed Remotif launcher's dock to Spotify, Netflix, Twitch and Plex, adds a quote, and selects a night-sky Home and screensaver. It opens Remotif without changing the default Home. Undo restores this TV's exact saved layout and screensaver. Widget and wallpaper controls above are local previews.",
            ))
            .into_any_element()
    }
}
