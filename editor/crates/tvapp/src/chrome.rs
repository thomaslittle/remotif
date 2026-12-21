//! Remotif titlebar. Native hit-test regions remain owned by GPUI and bezel's grip.
use crate::{
    actions::Settings,
    runtime::{DeviceAccess, Phase, State},
    theme::*,
};
use bezel::ui::titlebar::{self, CaptionSide, DragState};
use gpui::{prelude::*, *};
use gpui_base::ElementExt as _;

/// A TV remote, not a game controller. Same 24px stroke geometry as the
/// bundled Lucide set so it sits with the rest of the titlebar.
const REMOTE_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="2" width="12" height="20" rx="2.5"/><circle cx="12" cy="7" r="1.5"/><path d="M9 11h.01M12 11h.01M15 11h.01M9 15h.01M12 15h.01M15 15h.01M12 19h.01"/></svg>"#;
pub(super) fn connecting_alpha(progress: f32, reduced: bool) -> f32 {
    if reduced {
        1.
    } else {
        0.7 + 0.3 * (progress * std::f32::consts::TAU).cos()
    }
}
pub fn mark() -> Div {
    // Approved master has transparent margins. Crop the viewport, never its paths.
    div()
        .relative()
        .w(px(16.))
        .h(px(16.))
        .flex_shrink_0()
        .overflow_hidden()
        .child(
            svg()
                .data(include_bytes!("../../../../brand/remotif-mark.svg"))
                .absolute()
                .w(px(22.7556))
                .h(px(22.7556))
                .left(px(-4.4889))
                .top(px(-3.3778))
                .text_color(rgb(ACCENT)),
        )
}
/// The Motif agent mark: the approved amber glyph, drawn at its own aspect.
pub fn motif_mark() -> Div {
    div()
        .relative()
        .w(px(15.))
        .h(px(16.))
        .flex_shrink_0()
        .child(
            svg()
                .data(include_bytes!("../../../../brand/motif-mark.svg"))
                .w(px(15.))
                .h(px(16.))
                .text_color(rgb(ACCENT)),
        )
}
pub fn line_icon(data: &[u8]) -> Svg {
    svg()
        .data(data)
        .size(px(16.))
        .text_color(rgb(pal().text_2))
        .flex_shrink_0()
}
pub const SHIELD_ICON:&[u8]=br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3 3 7v5c0 5 9 9 9 9s9-4 9-9V7Z"/><path d="m8 12 3 3 5-6"/></svg>"#;
pub const MONITOR_ICON:&[u8]=br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4"/></svg>"#;
pub struct Tooltip {
    text: SharedString,
    hint: Option<SharedString>,
}
impl Tooltip {
    pub fn view(
        text: impl Into<SharedString>,
        hint: Option<SharedString>,
        cx: &mut App,
    ) -> AnyView {
        cx.new(|_| Self {
            text: text.into(),
            hint,
        })
        .into()
    }
}
impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .debug_selector({
                let text = self.text.clone();
                move || format!("tooltip:{text}")
            })
            .bg(crate::window_effects::surface(pal().surface_2))
            .border(px(hairline()))
            .border_color(rgb(pal().border_strong))
            .rounded(px(6.))
            .px(px(8.))
            .py(px(6.))
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(pal().text_1))
            .flex()
            .items_center()
            .gap(px(16.))
            .shadow(vec![BoxShadow {
                inset: false,
                color: alpha(0, 0.4),
                offset: point(px(0.), px(4.)),
                blur_radius: px(12.),
                spread_radius: px(0.),
            }])
            .child(text!(self.text.clone()))
            .when_some(self.hint.clone(), |d, h| {
                d.child(div().text_color(rgb(pal().text_3)).child(h))
            })
    }
}
fn controls(side: CaptionSide, window: &Window, cx: &App) -> Div {
    let row = div().flex().flex_shrink_0().h_full();
    if cfg!(target_os = "macos") || window.is_fullscreen() {
        return row;
    }
    let layout = titlebar::CaptionStyle::Rectangular
        .button_layout(cx.button_layout(), window.window_controls());
    let buttons = match side {
        CaptionSide::Left => layout.left,
        CaptionSide::Right => layout.right,
    };
    let buttons: Vec<_> = buttons.into_iter().flatten().collect();
    // Zed's Linux controls (platform_linux.rs): `gap_3` between targets and
    // `px_3` around the group, vertically centred. The titlebar's own 12px left
    // padding already supplies the leading inset, so only the trailing side adds it.
    let row = if cfg!(target_os = "linux") && !buttons.is_empty() {
        row.items_center().gap(px(8.)).when(matches!(side, CaptionSide::Right), |d| d.pr(px(12.)))
    } else {
        row
    };
    buttons
        .into_iter()
        .fold(row, |d, b| d.child(caption(b, window, cx)))
}
fn caption(button: WindowButton, window: &Window, cx: &App) -> Stateful<Div> {
    let (area, glyph) = match button {
        WindowButton::Minimize => (WindowControlArea::Min, "\u{e921}"),
        WindowButton::Maximize => (
            WindowControlArea::Max,
            if window.is_maximized() {
                "\u{e923}"
            } else {
                "\u{e922}"
            },
        ),
        WindowButton::Close => (WindowControlArea::Close, "\u{e8bb}"),
    };
    let close = button == WindowButton::Close;
    let label = match button {
        WindowButton::Minimize => "Minimize window",
        WindowButton::Maximize if window.is_maximized() => "Restore window",
        WindowButton::Maximize => "Maximize window",
        WindowButton::Close => "Close window",
    };
    let active = window.is_window_active();
    // App-owned captures must not depend on which external window has OS focus.
    #[cfg(feature = "headless")]
    let active = active || crate::dev_capture::requested();
    let ink = if active {
        pal().text_1
    } else {
        pal().text_3
    };
    let linux = cfg!(target_os = "linux");
    animate_control(
        div()
            .id(button.id())
            .role(Role::Button)
            .aria_label(label)
            .tooltip(move |_, cx| Tooltip::view(label, None, cx))
            // Linux: compact round targets like Zed's `WindowControl` (20px, `rounded_2xl`),
            // enlarged to 24px for pointer comfort. Windows keeps 46x40 rectangles.
            .when(linux, |d| d.size(px(24.)).rounded_full().cursor_pointer())
            .when(!linux, |d| d.w(px(46.)).h(px(40.)))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(ink))
            .hover(move |s| s.text_color(rgb(if close && !linux { WHITE } else { pal().text_1 })))
            .active(move |s| s.text_color(rgb(if close && !linux { WHITE } else { pal().text_1 })))
            .when(cfg!(target_os = "windows"), |d| {
                d.child(
                    div()
                        .font_family(if cfg!(target_os = "windows") {
                            if cx
                                .text_system()
                                .all_font_names()
                                .iter()
                                .any(|n| n == "Segoe Fluent Icons")
                            {
                                "Segoe Fluent Icons"
                            } else {
                                "Segoe MDL2 Assets"
                            }
                        } else {
                            FONT
                        })
                        .text_size(px(10.))
                        .line_height(px(12.))
                        .child(glyph),
                )
            })
            .when(!cfg!(target_os = "windows"), |d| {
                // GPUI's SVG painter needs an explicit color; share the caption's
                // active/hover/pressed ink through the existing control state.
                d.child(caption_paths(
                    button,
                    window.is_maximized(),
                    control_ink(button.id().into(), ink, if close && !linux { WHITE } else { pal().text_1 }),
                ))
            })
            .window_control_area(area)
            .when(!cfg!(target_os = "windows"), |d| {
                d.focusable().tab_stop(true)
                .on_key_down(move |event, w, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        match button {
                            WindowButton::Minimize => w.minimize_window(),
                            WindowButton::Maximize => w.zoom_window(),
                            WindowButton::Close => w.remove_window(),
                        }
                        cx.stop_propagation();
                    }
                })
                .on_click(move |_, w, _| match button {
                    WindowButton::Minimize => w.minimize_window(),
                    WindowButton::Maximize => w.zoom_window(),
                    WindowButton::Close => w.remove_window(),
                })
            }),
        motion_key(button.id().into()),
        [
            rgb(pal().surface_0).into(),
            rgb(if close && !linux { CLOSE_HOVER } else { pal().border }).into(),
            rgb(if close && !linux { CLOSE_PRESSED } else { pal().pressed }).into(),
        ],
        true,
        true,
        true,
    )
}
fn caption_paths(button: WindowButton, maximized: bool, ink: Hsla) -> Svg {
    let path = match button {
        WindowButton::Minimize => "M0 5.5h10",
        WindowButton::Maximize if maximized => "M2.5.5h7v7h-2m-7-5h7v7h-7Z",
        WindowButton::Maximize => "M.5.5h9v9h-9Z",
        WindowButton::Close => "M.5.5l9 9m0-9-9 9",
    };
    svg().data(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="{path}" fill="none" stroke="currentColor" stroke-width="1"/></svg>"#).as_bytes()).size(px(if cfg!(target_os = "linux") { 12. } else { 10. })).text_color(ink)
}
const BACK_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M19 12H5m7-7-7 7 7 7"/></svg>"#;
const FORWARD_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14m-7-7 7 7-7 7"/></svg>"#;
pub fn tv_selector(state: &State, privacy: &crate::ip_privacy::IpPrivacy, collapsed: bool, cx: &App) -> Div {
    let tv = state.selected_device.and_then(|i| state.devices.get(i));
    let name = tv.map(|d| privacy.text(&d.name)).unwrap_or_else(|| "No TV connected".into());
    let (status, color) = if state.demo { ("Demo TV · not connected", pal().text_3) } else if state.phase == Phase::Error { ("Connection needs attention", ERROR) } else if tv.is_some_and(|d| d.state == "device") { ("Connected", GREEN) } else if state.busy { ("Connecting", ACCENT) } else { ("Offline", pal().text_3) };
    let tip = format!("{name} · {status}");
    div().px(px(10.)).pt(px(10.)).pb(px(6.)).flex().when(collapsed, |d| d.flex_col()).items_center().gap(px(2.)).child(
        div().id("device-breadcrumb").debug_selector(|| "tv-switcher".into())
        .when(!collapsed, |d| d.flex_1().py(px(4.))).when(collapsed, |d| d.w(px(40.)).h(px(32.))).min_w_0().min_h(px(32.)).px(px(if collapsed { 0. } else { 8. })).flex().items_center().gap(px(6.))
        .when(collapsed, |d| d.justify_center()).rounded(px(RADIUS_CONTROL))
        .cursor_pointer().tab_index(0).hover(|s| s.bg(crate::window_effects::surface(pal().surface_2))).focus_visible(focus_ring)
        .on_click(trigger(crate::actions::ToggleSwitcher))
        .child(div().size(px(16.)).flex_none().flex().items_center().justify_center().child(status_dot(status, color, tip, cx)))
        .when(!collapsed, |d| d.child(div().flex_1().min_w_0().whitespace_normal().text_size(px(13.)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(pal().text_1)).child(text!(name)))
            .child(bezel::icons::icon(bezel::icons::glyph::ChevronDown).size(px(14.)).flex_none().text_color(rgb(pal().text_3))))
    ).child(
        crate::ui::icon_button("sidebar-search", bezel::icons::glyph::Search, "Search", Some(if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl+K" }))
            .tab_stop(false).on_click(trigger(crate::actions::Commands)))
}
pub fn render(
    state: &State,
    access: DeviceAccess,
    drag: &DragState,
    window: &Window,
    cx: &App,
    settings_focus: &FocusHandle,
    presentation: (&crate::ip_privacy::IpPrivacy, bool),
    compact: bool,
    agent_open: bool,
    agent_review: bool,
    remote: (bool, &crate::remote_popover::Anchor, &FocusHandle),
    nav: (bool, bool),
) -> Stateful<Div> {
    let (remote_open, remote_anchor, remote_focus) = remote;
    let (_, shell) = presentation;
    let _ = (state, access);
    let inset = if cfg!(target_os = "macos") && !window.is_fullscreen() {
        bezel::theme::Theme::TRAFFIC_LIGHT_INSET + 12.
    } else {
        12.
    };
    titlebar::titlebar("titlebar", cfg!(target_os = "macos"), window)
        .h(px(TITLEBAR))
        .flex_shrink_0()
        .bg(crate::window_effects::surface(pal().surface_0))
        .pl(px(inset))
        .child(controls(CaptionSide::Left, window, cx))
        .when(shell, |d| d.child(
            div().h_full().flex().items_center().gap(px(2.))
                .child(crate::components::control("history-back", "", crate::components::ButtonKind::Ghost, nav.0)
                    .debug_selector(|| "history-back".into()).aria_label("Back").w(px(28.)).h(px(28.)).min_h(px(28.)).p_0()
                    .child(line_icon(BACK_ICON).text_color(rgb(if nav.0 { pal().text_2 } else { pal().text_3 }))).on_click(trigger(crate::actions::HistoryBack)))
                .child(crate::components::control("history-forward", "", crate::components::ButtonKind::Ghost, nav.1)
                    .debug_selector(|| "history-forward".into()).aria_label("Forward").w(px(28.)).h(px(28.)).min_h(px(28.)).p_0()
                    .child(line_icon(FORWARD_ICON).text_color(rgb(if nav.1 { pal().text_2 } else { pal().text_3 }))).on_click(trigger(crate::actions::HistoryForward)))
                .child(crate::ui::icon_button("header-sidebar", if compact { bezel::icons::glyph::PanelLeftOpen } else { bezel::icons::glyph::PanelLeftClose }, "Toggle sidebar", Some("Ctrl+B"))
                    .on_click(trigger(crate::actions::ToggleSidebar)))
        ))
        .child(titlebar::grip("window-drag", drag, window))
        .when(shell, |d| {
            // The global remote: one control for the TV on every page. Its own
            // bounds choose where the panel opens, so no offset is guessed.
            d
            .child({
                let anchor = remote_anchor.clone();
                crate::components::control(
                    "titlebar-remote",
                    "",
                    if remote_open {
                        crate::components::ButtonKind::Secondary
                    } else {
                        crate::components::ButtonKind::Ghost
                    },
                    true,
                )
                .role(Role::Button)
                .aria_label("Quick remote")
                .debug_selector(|| "titlebar-remote".into())
                .track_focus(remote_focus)
                .w(px(28.))
                .h(px(28.))
                .min_h(px(28.))
                .p_0()
                .rounded(px(RADIUS_CONTROL))
                .when(!remote_open, |d| d.border_0())
                .child(
                    crate::ui::icon(REMOTE_ICON).text_color(if remote_open {
                        rgb(ACCENT).into()
                    } else {
                        control_ink("titlebar-remote".into(), pal().text_2, pal().text_1)
                    }),
                )
                .on_prepaint(move |bounds, _, _| anchor.set(Some(bounds)))
                .tooltip_show_delay(std::time::Duration::from_millis(500))
                .tooltip(|_, cx| Tooltip::view("Quick remote", Some("Opens without leaving this page".into()), cx))
                .on_click(trigger(crate::actions::RemotePopover))
            })
            .child(div().w(px(2.)))
        })
        // Settings stays reachable during setup (manual connect, appearance);
        // the panel toggle and Motif appear once a TV is set up.
        .when(!shell, |d| d.child(
                crate::components::control("settings", "", crate::components::ButtonKind::Ghost, true)
                    // The native journey clicks the real titlebar button; name it so
                    // that click can be located by bounds wherever the caption
                    // cluster sits (macOS keeps native traffic lights on the left).
                    .debug_selector(|| "titlebar-settings".into())
                    .track_focus(settings_focus)
                    .w(px(28.))
                    .h(px(28.))
                    .min_h(px(28.))
                    .p_0()
                    .rounded(px(6.))
                    .border_0()
                    .child(
                        crate::ui::icon(bezel::icons::glyph::Settings).text_color(control_ink(
                            "settings".into(),
                            pal().text_2,
                            pal().text_1,
                        )),
                    )
                    .tooltip_show_delay(std::time::Duration::from_millis(500))
                    .tooltip(|_, cx| Tooltip::view("Settings", Some("Ctrl+,".into()), cx))
                    .on_click(trigger(Settings)),))
        .when(shell, |d| {
            d.child(div().w(px(2.)))
                .child(
                    crate::ui::icon_button(
                        "titlebar-inspector",
                        bezel::icons::glyph::PanelRight,
                        "Show or hide right panel",
                        Some("Ctrl+I"),
                    )
                    .tab_stop(false)
                    .on_click(trigger(crate::actions::ToggleInspector)),
                )
            .child(div().w(px(2.)))
            // Motif sits next to the dock it opens. One fixed width in every
            // state: a pending review shows as a tally dot, not extra text.
            .child(
                crate::components::control(
                    "titlebar-agent",
                    "",
                    if agent_open {
                        crate::components::ButtonKind::Secondary
                    } else {
                        crate::components::ButtonKind::Ghost
                    },
                    true,
                )
                .role(Role::Button)
                .aria_label(if agent_review {
                    "Motif · review waiting"
                } else {
                    "Motif"
                })
                .debug_selector(|| "titlebar-agent".into())
                .relative()
                .h(px(28.))
                .min_h(px(28.))
                .px(px(10.))
                .gap(px(6.))
                .rounded(px(RADIUS_CONTROL))
                .when(!agent_open, |d| d.border_0())
                .child(motif_mark())
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .child("Motif"),
                )
                .when(agent_review, |d| {
                    d.child(
                        div()
                            .debug_selector(|| "titlebar-agent-review".into())
                            .absolute()
                            .top(px(4.))
                            .right(px(4.))
                            .size(px(7.))
                            .rounded_full()
                            .border(px(1.5))
                            .border_color(rgb(pal().surface_0))
                            .bg(rgb(ACCENT)),
                    )
                })
                .tooltip(move |_, cx| {
                    Tooltip::view(
                        if agent_review {
                            "Motif · a review is waiting"
                        } else {
                            "Motif"
                        },
                        Some(
                            if cfg!(target_os = "macos") {
                                "⌘J"
                            } else {
                                "Ctrl+J"
                            }
                            .into(),
                        ),
                        cx,
                    )
                })
                .on_click(trigger(crate::actions::AgentToggle)),
            )
    
        })
        .child(
            titlebar::grip("settings-gap", drag, window)
                .flex_none()
                .w(px(if cfg!(target_os = "windows") { 8. } else { 6. })),
        )
        .when(cfg!(target_os = "windows"), |d| {
            d.child(div().w(px(1.)).h(px(16.)).bg(rgb(pal().border)))
        })
        .child(
            titlebar::grip("caption-gap", drag, window)
                .flex_none()
                .w(px(if cfg!(target_os = "windows") { 8. } else { 6. })),
        )
        .child(controls(CaptionSide::Right, window, cx))
}

fn status_dot(status: &'static str, color: u32, tip: String, cx: &App) -> AnyElement {
    let dot = div()
        .id("connection-status")
        .size(px(6.))
        .rounded_full()
        .bg(rgb(color))
        .tooltip(move |_, cx| Tooltip::view(tip.clone(), None, cx));
    if status == "Connecting" && !cx.reduce_motion() {
        dot.with_animation(
            "connecting-pulse",
            Animation::new(std::time::Duration::from_millis(1200)).repeat(),
            |dot, t| {
                #[cfg(feature = "headless")]
                let t = sampled_animation_progress(t, 1200.);
                dot.opacity(connecting_alpha(t, false))
            },
        )
        .into_any_element()
    } else {
        dot.into_any_element()
    }
}

/// Provider identity marks shared with the Local AI Kit model picker.
pub fn provider_mark(provider: &str) -> Svg {
    let data: &[u8] = match provider {
        "codex" | "codex_managed" => include_bytes!("../assets/providers/codex.svg"),
        "claude_code" => include_bytes!("../assets/providers/claude-code.svg"),
        "opencode" | "opencode-go" => include_bytes!("../assets/providers/opencode.svg"),
        "ollama" => include_bytes!("../assets/providers/ollama.svg"),
        "lmstudio" => include_bytes!("../assets/providers/lmstudio.svg"),
        "gemini_cli" | "gemini_api" => include_bytes!("../assets/providers/gemini.svg"),
        "antigravity" => include_bytes!("../assets/providers/antigravity.svg"),
        "grok" => include_bytes!("../assets/providers/grok.svg"),
        "openai_api" => include_bytes!("../assets/providers/openai.svg"),
        "anthropic_api" => include_bytes!("../assets/providers/anthropic.svg"),
        "xai_api" => include_bytes!("../assets/providers/xai.svg"),
        _ => include_bytes!("../assets/providers/local.svg"),
    };
    svg()
        .data(data)
        .size(px(16.))
        .flex_shrink_0()
        .text_color(rgb(pal().text_2))
}

/// Match the existing Bezel client frame's content box, including tiled edges.
pub fn content_viewport(window: &Window) -> Size<Pixels> {
    let viewport = window.viewport_size();
    let Decorations::Client { tiling } = window.window_decorations() else { return viewport };
    let tiling = if window.is_maximized() { Tiling::tiled() } else { tiling };
    let band = px(bezel::theme::Theme::CLIENT_INSET + 1.);
    size(viewport.width - if tiling.left { px(0.) } else { band } - if tiling.right { px(0.) } else { band },
         viewport.height - if tiling.top { px(0.) } else { band } - if tiling.bottom { px(0.) } else { band })
}
