//! Desktop remote: d-pad, system keys, volume and media. Presses go to the TV.
use super::*;

const PAD: [(&str, &[u8]); 5] = [
    ("Up", glyph::ChevronUp),
    ("Left", glyph::ChevronLeft),
    ("OK", glyph::Circle),
    ("Right", glyph::ChevronRight),
    ("Down", glyph::ChevronDown),
];

impl TvApp {
    fn remote_key(
        &self,
        label: &'static str,
        lead: &'static [u8],
        size: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let recent = self
            .studio
            .remote_last
            .is_some_and(|(key, at)| key == label && at.elapsed() < Duration::from_millis(400));
        div()
            .id(SharedString::from(format!("remote-{label}")))
            .debug_selector(move || format!("remote-{label}"))
            .size(px(size))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .rounded(px(RADIUS))
            .bg(rgb(if recent { pal().amber_tint } else { pal().surface_1 }))
            .border(px(hairline()))
            .border_color(rgb(if recent { ACCENT } else { pal().border }))
            .cursor_pointer()
            .hover(|s| s.bg(crate::window_effects::surface(pal().surface_2)))
            .active(|s| s.bg(rgb(pal().pressed)))
            .child(ui::icon(lead).text_color(rgb(pal().text_1)))
            .when(size >= 64., |d| d.child(ui::meta(label)))
            .tooltip(move |_, cx| chrome::Tooltip::view(label, None, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.studio.remote_last = Some((label, Instant::now()));
                this.runtime.send_key(label);
                cx.notify();
            }))
    }

    pub(super) fn remote_page(
        &mut self,
        state: &State,
        frame: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let last = self.studio.remote_last.map(|(key, _)| key);
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(if frame.compact { 12. } else { 16. }))
            .child(ui::page_header(
                "TV",
                "Remote",
                "Use your keyboard, mouse or this pad to control the TV.",
                frame.display,
                None,
            ))
            .child(
                div()
                    .flex()
                    .min_h_0()
                    .gap(px(if frame.compact { 12. } else { 32. }))
                    .items_start()
                    .child(
                        ui::card()
                            .p(px(if frame.compact { 12. } else { 24. }))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.))
                            .child(self.remote_key(PAD[0].0, PAD[0].1, if frame.compact { 52. } else { 64. }, cx))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(if frame.compact { 4. } else { 8. }))
                                    .child(self.remote_key(PAD[1].0, PAD[1].1, if frame.compact { 52. } else { 64. }, cx))
                                    .child(self.remote_key(PAD[2].0, PAD[2].1, if frame.compact { 52. } else { 64. }, cx))
                                    .child(self.remote_key(PAD[3].0, PAD[3].1, if frame.compact { 52. } else { 64. }, cx)),
                            )
                            .child(self.remote_key(PAD[4].0, PAD[4].1, if frame.compact { 52. } else { 64. }, cx))
                            .child(
                                div()
                                    .pt(px(if frame.compact { 8. } else { 16. }))
                                    .flex()
                                    .gap(px(if frame.compact { 4. } else { 8. }))
                                    .child(self.remote_key("Back", glyph::Undo2, if frame.compact { 40. } else { 48. }, cx))
                                    .child(self.remote_key("Home", glyph::House, if frame.compact { 40. } else { 48. }, cx))
                                    .child(self.remote_key("Menu", glyph::Menu, if frame.compact { 40. } else { 48. }, cx)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .min_h_0()
                            .gap(px(if frame.compact { 8. } else { 16. }))
                            .child(ui::eyebrow("Volume and media"))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(8.))
                                    .child(self.remote_key("Volume down", glyph::Volume1, 48., cx))
                                    .child(self.remote_key("Volume up", glyph::Volume2, 48., cx))
                                    .child(self.remote_key("Mute", glyph::VolumeX, 48., cx))
                                    .child(self.remote_key("Play or pause", glyph::Play, 48., cx))
                                    .child(self.remote_key("Wake TV", glyph::Power, 48., cx)),
                            )
                            .child(ui::eyebrow("Keyboard"))
                            .child(
                                ui::card()
                                    .p(px(16.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .gap(px(8.))
                                            .children(
                                                [("Arrows", "D-pad"), ("Enter", "OK"), ("Esc", "Back"), ("H", "Home"), ("= / −", "Radar zoom"), ("M", "Radar mode")]
                                                    .map(|(key, does)| {
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(6.))
                                                            .child(ui::kbd(key))
                                                            .child(ui::meta(does))
                                                    }),
                                            ),
                                    )
                                    .child(ui::meta(
                                        "Typing text and passwords from this computer arrives with Desktop remote. Passwords are never stored.",
                                    )),
                            )
                            .child(
                                ui::card()
                                    .px(px(16.))
                                    .py(px(12.))
                                    .flex()
                                    .items_center()
                                    .gap(px(12.))
                                    .child(ui::dot(if self.connected(state) { GREEN } else { pal().text_3 }))
                                    .child(ui::body(match last {
                                        Some(key) => format!("Sent {key} to your TV"),
                                        None => "Press a key. It is sent to the connected TV.".into(),
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }
}
