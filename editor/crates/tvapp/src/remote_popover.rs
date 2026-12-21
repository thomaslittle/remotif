//! Global Remote: the titlebar button and the panel under it, on every page.
//!
//! This is the Live > Remote command path in a small panel. Every press goes
//! through `Runtime::send_key` and the engine's own note — including a refusal —
//! is what the panel reports. Nothing here talks to a TV directly, and no
//! control is enabled when a press could not honestly reach one.

use crate::{
    TvApp, chrome,
    components::{self, ButtonKind},
    runtime::{DeviceAccess, Phase, State},
    theme::*,
    ui,
};
use bezel::icons::glyph;
use gpui::{prelude::*, *};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

/// Transport glyphs the pinned Lucide set does not carry. Same 24px stroke
/// geometry as the bundled set, so they sit with it.
const REWIND_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 6a2 2 0 0 0-3.414-1.414l-6 6a2 2 0 0 0 0 2.828l6 6A2 2 0 0 0 12 18z"/><path d="M22 6a2 2 0 0 0-3.414-1.414l-6 6a2 2 0 0 0 0 2.828l6 6A2 2 0 0 0 22 18z"/></svg>"#;
const FORWARD_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 6a2 2 0 0 1 3.414-1.414l6 6a2 2 0 0 1 0 2.828l-6 6A2 2 0 0 1 12 18z"/><path d="M2 6a2 2 0 0 1 3.414-1.414l6 6a2 2 0 0 1 0 2.828l-6 6A2 2 0 0 1 2 18z"/></svg>"#;

/// The titlebar button's own box, measured at prepaint so the panel opens from
/// it rather than from a guessed offset.
pub type Anchor = Rc<Cell<Option<Bounds<Pixels>>>>;

const WIDTH: f32 = 300.;
const RING: f32 = 156.;
const KEY: f32 = 40.;
/// Reveal from the button: 190 ms in, 140 ms out (design.md motion budget).
const IN_MS: u64 = 190;
const OUT_MS: u64 = 140;
/// How long the engine's note describes the press this panel made.
const RESULT_MS: u64 = 30_000;

#[cfg(feature = "headless")]
fn seconds(started: Instant) -> f32 {
    motion_seconds().unwrap_or_else(|| started.elapsed().as_secs_f32())
}

#[cfg(not(feature = "headless"))]
fn seconds(started: Instant) -> f32 {
    started.elapsed().as_secs_f32()
}

/// Panel reveal, sampled per frame. Reduced motion lands on the target value in
/// the same frame instead of moving.
pub struct Popover {
    pub open: bool,
    from: f32,
    to: f32,
    started: Instant,
    duration: Duration,
    /// The key this panel sent last, so the note below is known to be its own.
    pub last: Option<(String, Instant)>,
}

impl Default for Popover {
    fn default() -> Self {
        Self {
            open: false,
            from: 0.,
            to: 0.,
            started: Instant::now(),
            duration: Duration::ZERO,
            last: None,
        }
    }
}

impl Popover {
    /// Keep the reveal following the open flag. Called once per render.
    pub fn follow(&mut self, open: bool, reduced: bool) {
        let target = if open { 1. } else { 0. };
        if self.to == target {
            return;
        }
        self.from = self.value();
        self.to = target;
        self.started = Instant::now();
        self.duration = if reduced {
            Duration::ZERO
        } else {
            Duration::from_millis(if open { IN_MS } else { OUT_MS })
        };
    }
    pub fn value(&self) -> f32 {
        if self.duration.is_zero() || self.from == self.to {
            return self.to;
        }
        let t = (seconds(self.started) / self.duration.as_secs_f32()).clamp(0., 1.);
        self.from + (self.to - self.from) * (1. - (1. - t).powi(3))
    }
    pub fn active(&self) -> bool {
        !self.duration.is_zero()
            && self.from != self.to
            && seconds(self.started) < self.duration.as_secs_f32()
    }
    pub fn close(&mut self) {
        self.open = false;
    }
    /// A press is in flight: keep frames coming so the engine's note lands.
    pub fn waiting(&self) -> bool {
        self.last
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() < Duration::from_millis(2_500))
    }
}

impl TvApp {
    /// Why a press cannot honestly reach a TV right now, or `None` when it can.
    pub(super) fn remote_blocked_reason(&self, state: &State) -> Option<String> {
        if state.demo {
            return Some("Demo mode · no TV is connected, so nothing was sent.".into());
        }
        if self.runtime.access == DeviceAccess::Offline {
            return Some("Preview mode · this copy cannot reach a TV.".into());
        }
        if self.runtime.access != DeviceAccess::Full {
            return Some("Read-only connection · remote keys need control access.".into());
        }
        if !self.connected(state) {
            return Some("No TV connected. Connect one to use the remote.".into());
        }
        None
    }
    /// The panel belongs to the shell pages only; modals own the frame.
    pub(super) fn remote_popover_allowed(&self, state: &State) -> bool {
        self.onboarded
            && !self.onboarding_forced
            && !self.settings
            && !self.manual
            && !self.palette
            && !self.confirming
            && !self.customize
            && !self.design_system
            && !self.cleanup.open
            && !self.debloat_open
            && !self.studio.switcher
            && !matches!(state.phase, Phase::Applying | Phase::Restoring)
    }
    pub(super) fn toggle_remote(&mut self, state: &State, cx: &mut Context<Self>) {
        if self.remote_popover.open {
            self.remote_popover.close();
        } else if self.remote_popover_allowed(state) {
            self.remote_popover.open = true;
        }
        cx.notify();
    }
    /// Send one key on the same allowlisted path the Remote page uses.
    pub(super) fn remote_press(&mut self, label: &'static str, cx: &mut Context<Self>) {
        self.studio.remote_last = Some((label, Instant::now()));
        self.remote_popover.last = Some((label.to_owned(), Instant::now()));
        self.runtime.send_key(label);
        cx.notify();
    }
    fn remote_pad_key(
        &self,
        label: &'static str,
        tip: &'static str,
        svg: &'static [u8],
        size: f32,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> gpui_base::Button {
        let id: SharedString = format!("remote-pop-{label}").into();
        let ink = control_ink(id.clone().into(), pal().text_2, pal().text_1);
        components::control(id, "", ButtonKind::Ghost, enabled)
            .role(Role::Button)
            .aria_label(label)
            .debug_selector(move || format!("remote-pop-{label}"))
            .w(px(size))
            .h(px(size))
            .min_h(px(size))
            .p_0()
            .rounded_full()
            .child(bezel::icons::icon(svg).size(px(16.)).text_color(ink))
            .tooltip(move |_, cx| chrome::Tooltip::view(tip, None, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.remote_press(label, cx)))
    }
    fn remote_select(
        &self,
        label: &'static str,
        tip: &'static str,
        size: f32,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> gpui_base::Button {
        let id: SharedString = format!("remote-pop-{label}").into();
        // A disabled primary would dim differently from its neighbours; the
        // centre key goes quiet with the rest of the pad.
        let kind = if enabled { ButtonKind::Primary } else { ButtonKind::Secondary };
        components::control(id, "", kind, enabled)
            .role(Role::Button)
            .aria_label(tip)
            .debug_selector(move || format!("remote-pop-{label}"))
            .w(px(size))
            .h(px(size))
            .min_h(px(size))
            .p_0()
            .border_0()
            .rounded_full()
            .child(
                bezel::icons::icon(glyph::Circle)
                    .size(px(18.))
                    .text_color(if enabled {
                        rgb(ON_PRIMARY)
                    } else {
                        rgb(pal().text_3)
                    }),
            )
            .tooltip(move |_, cx| chrome::Tooltip::view(tip, None, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.remote_press(label, cx)))
    }
    /// One labelled row of the panel: a real Button, so Enter and Space work.
    fn remote_label_button(
        &self,
        id: &'static str,
        label: &'static str,
        enabled: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> gpui_base::Button {
        components::control(id, label, ButtonKind::Secondary, enabled)
            .role(Role::Button)
            .aria_label(label)
            .debug_selector(move || id.into())
            .h(px(28.))
            .min_h(px(28.))
            .tab_index(0)
            .on_click(cx.listener(move |this, _, window, cx| action(this, window, cx)))
    }
    /// The panel itself, anchored under the titlebar Remote button.
    pub(super) fn remote_popover_overlay(
        &self,
        state: &State,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let reveal = self.remote_popover.value();
        if !self.remote_popover.open && reveal <= 0.001 {
            return None;
        }
        let vw = f32::from(viewport.width);
        let anchor = self.remote_anchor.get();
        let left = anchor
            .map(|b| f32::from(b.origin.x) + f32::from(b.size.width) - WIDTH)
            .unwrap_or(vw - WIDTH - 16.)
            .clamp(12., (vw - WIDTH - 12.).max(12.));
        let top = anchor
            .map(|b| f32::from(b.bottom()) + 6.)
            .unwrap_or(TITLEBAR + 6.);
        let reason = self.remote_blocked_reason(state);
        let enabled = reason.is_none();
        let name = self.tv_name(state);
        let (status, color, tone) = if state.demo {
            ("Demo", pal().text_3, ui::Tone::Neutral)
        } else if !self.connected(state) {
            ("Offline", pal().text_3, ui::Tone::Neutral)
        } else if state.phase == Phase::Error {
            ("Needs attention", pal().danger, ui::Tone::Neutral)
        } else if state.busy {
            ("Working", pal().text_2, ui::Tone::Neutral)
        } else {
            ("Connected", pal().success, ui::Tone::Success)
        };
        // The last real result: the engine's own note while it describes the
        // press this panel made. Never a locally invented "sent".
        let (result, result_color) = if let Some(reason) = reason.clone() {
            (reason, pal().text_2)
        } else if let Some((label, at)) = self.remote_popover.last.as_ref()
            && at.elapsed() < Duration::from_millis(RESULT_MS)
        {
            let note = self
                .runtime
                .note
                .lock()
                .map(|note| note.clone())
                .unwrap_or_default();
            let note = if note.is_empty() {
                format!("Sending {label}…")
            } else {
                note
            };
            let color = if note.starts_with("Sent ") {
                pal().success
            } else if note.starts_with("sending") || note.starts_with("Sending") {
                pal().text_2
            } else {
                pal().danger
            };
            (note, color)
        } else {
            (format!("Press a key. It goes to {name}."), pal().text_2)
        };
        let ok = KEY + 8. * reveal;
        let guide = 30. - 6. * reveal;
        let rise = 8. * (1. - reveal);
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(TITLEBAR))
                .bottom_0()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.remote_popover.close();
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .id("remote-popover")
                        .debug_selector(|| "remote-popover".into())
                        .absolute()
                        .left(px(left))
                        .top(px(top - TITLEBAR + rise))
                        .w(px(WIDTH))
                        .p(px(12.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .rounded(px(RADIUS_SHEET))
                        .border(px(hairline()))
                        .border_color(rgb(pal().border_strong))
                        .bg(crate::window_effects::surface(pal().surface_1))
                        .text_color(rgb(pal().text_1))
                        .opacity(reveal.clamp(0., 1.))
                        .shadow(vec![
                            BoxShadow {
                                inset: false,
                                color: alpha(0, 0.55 * reveal),
                                offset: point(px(0.), px(14.)),
                                blur_radius: px(32. * reveal),
                                spread_radius: px(0.),
                            },
                            BoxShadow {
                                inset: true,
                                color: alpha(pal().border, reveal),
                                offset: point(px(0.), px(-1.)),
                                blur_radius: px(0.),
                                spread_radius: px(0.),
                            },
                        ])
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(ui::eyebrow("Remote"))
                                .child(ui::meta("Esc to close")),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(ui::dot(color))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(13.))
                                        .line_height(px(20.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(name.clone()),
                                )
                                .child(ui::badge(status, tone)),
                        )
                        .child(ui::divider())
                        .child(
                            div().flex().justify_center().py(px(4.)).child(
                                div()
                                    .relative()
                                    .size(px(RING))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .border(px(hairline()))
                                    .border_color(rgb(pal().border_strong))
                                    .bg(crate::window_effects::surface(pal().canvas))
                                    .child(
                                        div()
                                            .absolute()
                                            .left(px(guide))
                                            .top(px(guide))
                                            .size(px(RING - 2. * guide))
                                            .rounded_full()
                                            .border(px(hairline()))
                                            .border_color(alpha(pal().text_2, 0.10)),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .left(px((RING - KEY) / 2.))
                                            .top(px(8.))
                                            .child(self.remote_pad_key(
                                                "Up",
                                                "Up",
                                                glyph::ChevronUp,
                                                KEY,
                                                enabled,
                                                cx,
                                            )),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .left(px(8.))
                                            .top(px((RING - KEY) / 2.))
                                            .child(self.remote_pad_key(
                                                "Left",
                                                "Left",
                                                glyph::ChevronLeft,
                                                KEY,
                                                enabled,
                                                cx,
                                            )),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .left(px((RING - ok) / 2.))
                                            .top(px((RING - ok) / 2.))
                                            .child(self.remote_select("OK", "OK", ok, enabled, cx)),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .right(px(8.))
                                            .top(px((RING - KEY) / 2.))
                                            .child(self.remote_pad_key(
                                                "Right",
                                                "Right",
                                                glyph::ChevronRight,
                                                KEY,
                                                enabled,
                                                cx,
                                            )),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .left(px((RING - KEY) / 2.))
                                            .bottom(px(8.))
                                            .child(self.remote_pad_key(
                                                "Down",
                                                "Down",
                                                glyph::ChevronDown,
                                                KEY,
                                                enabled,
                                                cx,
                                            )),
                                    ),
                            ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .child(
                                    self.remote_label_button(
                                        "remote-pop-back",
                                        "Back",
                                        enabled,
                                        cx,
                                        |this, _, cx| this.remote_press("Back", cx),
                                    )
                                    .flex_1(),
                                )
                                .child(
                                    self.remote_label_button(
                                        "remote-pop-home",
                                        "Home",
                                        enabled,
                                        cx,
                                        |this, _, cx| this.remote_press("Home", cx),
                                    )
                                    .flex_1(),
                                ),
                        )
                        .child(ui::divider())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(self.remote_pad_key(
                                    "Volume down",
                                    "Volume down",
                                    glyph::Volume1,
                                    32.,
                                    enabled,
                                    cx,
                                ))
                                .child(self.remote_pad_key(
                                    "Volume up",
                                    "Volume up",
                                    glyph::Volume2,
                                    32.,
                                    enabled,
                                    cx,
                                ))
                                .child(self.remote_pad_key(
                                    "Mute",
                                    "Mute",
                                    glyph::VolumeX,
                                    32.,
                                    enabled,
                                    cx,
                                ))
                                .child(self.remote_pad_key(
                                    "Wake TV",
                                    "Power · wake the TV",
                                    glyph::Power,
                                    32.,
                                    enabled,
                                    cx,
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap(px(20.))
                                .pt(px(2.))
                                .child(self.remote_pad_key(
                                    "Rewind",
                                    "Rewind",
                                    REWIND_ICON,
                                    36.,
                                    enabled,
                                    cx,
                                ))
                                .child(self.remote_pad_key(
                                    "Play or pause",
                                    "Play or pause",
                                    glyph::Play,
                                    36.,
                                    enabled,
                                    cx,
                                ))
                                .child(self.remote_pad_key(
                                    "Fast forward",
                                    "Fast forward",
                                    FORWARD_ICON,
                                    36.,
                                    enabled,
                                    cx,
                                )),
                        )
                        .child(ui::divider())
                        .child(
                            div()
                                .debug_selector(|| "remote-pop-result".into())
                                .flex()
                                .items_start()
                                .gap(px(8.))
                                .rounded(px(RADIUS_CONTROL))
                                .bg(crate::window_effects::surface(pal().surface_2))
                                .px(px(10.))
                                .py(px(8.))
                                .child(ui::dot(result_color).mt(px(5.)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(12.))
                                        .line_height(px(16.))
                                        .text_color(rgb(result_color))
                                        .child(result),
                                ),
                        )
                        .child(
                            self.remote_label_button(
                                "remote-pop-live",
                                "Open Live view",
                                true,
                                cx,
                                |this, window, cx| {
                                    this.remote_popover.close();
                                    this.go(crate::studio::Page::Remote, window, cx);
                                },
                            )
                            .debug_selector(|| "remote-pop-live".into())
                            .w_full(),
                        ),
                )
                .into_any_element(),
        )
    }
}
