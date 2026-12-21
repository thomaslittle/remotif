//! Shared brand colors with desktop-specific geometry and UI type metrics.
use bezel::{
    motion::{self, Fade, Painter},
    theme::{AppExt as _, Appearance, Brand, Ink, Theme, Tint, Vibrancy},
    ui,
};
use gpui::{prelude::*, *};
use std::{
    cell::RefCell,
    collections::HashMap,
    time::{Duration, Instant},
};
pub const FONT: &str = "Outfit";
/// The family app chrome text uses (System by default, see `system_font`).
pub fn ui_font() -> SharedString {
    crate::system_font::resolved()
}
// Values shared with the Android launcher: background, ink, accent, status.
include!(concat!(env!("OUT_DIR"), "/ui_theme.rs"));
// Desktop shell tokens: see design.md (control-room system, 2026-10-20). The shell
// paints from the active preset in `shell_theme`, so the launcher's own warm values
// stay in schema/ui-theme.properties and the TV look never changes. Read them with
// `pal()` (re-exported below) or the `pal().surface_1` field directly.
pub use crate::shell_theme::pal;
pub const ACCENT_HOVER: u32 = 0xf2b544;
pub const ACCENT_END: u32 = ACCENT;
// Native caption reds are deliberate exceptions.
pub const CLOSE_HOVER: u32 = 0xc42b1c;
pub const CLOSE_PRESSED: u32 = 0xb22a1c;
pub const WHITE: u32 = 0xffffff;
pub const SPACE: [f32; 9] = [0., 4., 8., 12., 16., 24., 32., 48., 64.];
pub const RADIUS: f32 = 10.;
/// Sheets and modal surfaces.
pub const RADIUS_SHEET: f32 = 14.;
/// Buttons, inputs and other controls.
pub const RADIUS_CONTROL: f32 = 6.;
pub const RADIUS_MEDIA: f32 = 10.;
pub const STAGE_MS: u64 = 140;
// Visual system (docs/ui-review/2026-10-24/visual-system.md). Every value is a
// `SPACE` step or a control height; pages read these instead of literals.
// Pages migrate onto them package by package, so some are not used yet.
pub use visual::*;
#[allow(dead_code)]
mod visual {
    use super::*;
    /// Media inside a card (thumbnails): card radius minus padding reads concentric.
    pub const RADIUS_THUMB: f32 = 6.;
    /// The canvas stage, drawn with a 1px `border`.
    pub const RADIUS_STAGE: f32 = 8.;
    /// Inner groups inside a card: `surface_2` fill, no border (never a card in a card).
    pub const RADIUS_GROUP: f32 = 8.;
    /// Primary and secondary buttons, page inputs and selects.
    pub const CONTROL_H: f32 = 32.;
    /// Compact and toolbar icon buttons, inspector inputs, tabs, segment tracks.
    pub const CONTROL_H_COMPACT: f32 = 28.;
    /// A segment inside a `CONTROL_H_COMPACT` track.
    pub const SEGMENT_H: f32 = 24.;
    pub const TAB_H: f32 = CONTROL_H_COMPACT;
    /// Chips and badges.
    pub const CHIP_H: f32 = 20.;
    /// Single-line list row with a leading icon.
    pub const ROW_H: f32 = 48.;
    /// Two-line list row (title over description).
    pub const ROW_H_TWO_LINE: f32 = 56.;
    /// Sidebar navigation row.
    pub const NAV_ROW_H: f32 = 30.;
    /// Center workspace padding: 24 horizontal, 20 top, 24 bottom.
    pub const PAGE_PAD_X: f32 = 24.;
    pub const PAGE_PAD_TOP: f32 = 20.;
    pub const PAGE_PAD_BOTTOM: f32 = 24.;
    /// Between page sections.
    pub const SECTION_GAP: f32 = 24.;
    /// Heading to content inside a section, and between fields (both axes).
    pub const SECTION_INNER_GAP: f32 = 12.;
    pub const FIELD_GAP: f32 = 12.;
    /// Field label to its control.
    pub const LABEL_GAP: f32 = 6.;
    /// Card padding; `CARD_PAD_COMPACT` for compact frames.
    pub const CARD_PAD: f32 = 16.;
    pub const CARD_PAD_COMPACT: f32 = 12.;
    /// Toolbars: between icon buttons, and between groups.
    pub const TOOLBAR_GAP: f32 = 4.;
    pub const TOOLBAR_GROUP_GAP: f32 = 12.;
    /// Lucide sizes: default, meta lines and chips, empty-state tiles.
    pub const ICON: f32 = 16.;
    pub const ICON_SM: f32 = 14.;
    pub const ICON_LG: f32 = 20.;
    /// Hover and press color ease (ms).
    pub const HOVER_MS: u64 = 120;
    /// Popover and sheet fade plus a 4px rise (ms).
    pub const POPOVER_MS: u64 = 160;
    /// The single elevation level: popovers, menus, pickers, palettes and sheets.
    pub fn elevation_shadow() -> Vec<BoxShadow> {
        vec![BoxShadow {
            inset: false,
            // A dark-room shadow reads as a smudge on paper; light lifts lighter.
            color: hsla(0., 0., 0., if crate::shell_theme::is_light() { 0.16 } else { 0.45 }),
            offset: point(px(0.), px(12.)),
            blur_radius: px(32.),
            spread_radius: px(0.),
        }]
    }
    /// Raise a popover, menu or sheet: `surface_1`, 1px `border_strong`, the one shadow.
    /// Cards stay flat; they never use this.
    pub fn elevated<E: Styled>(element: E) -> E {
        element
            .bg(crate::window_effects::surface(pal().surface_1))
            .border(px(hairline()))
            .border_color(rgb(pal().border_strong))
            .shadow(elevation_shadow())
    }
    /// Whether the platform asked for reduced motion (sampled each frame).
    pub fn reduced_motion() -> bool {
        REDUCED.with(|value| value.get())
    }
    /// A motion duration that becomes 0 under reduced motion.
    pub fn motion_ms(ms: u64) -> u64 {
        if reduced_motion() { 0 } else { ms }
    }
}
pub const BODY_WEIGHT: f32 = 400.;
pub const CLOCK_TRACKING: f32 = 0.;
pub const INSET: f32 = 4.;
pub const STACK_TIGHT: f32 = 8.;
pub const STACK: f32 = 12.;
pub const PANEL_PAD: f32 = 16.;
pub const TITLEBAR: f32 = 40.;
pub const FOOTER: f32 = 32.;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub page_x: f32,
    pub page_y: f32,
    pub gap: f32,
    pub headline: f32,
    pub preview_w: f32,
    pub panel_w: f32,
    pub row_h: f32,
}
pub fn grid(width: f32, height: f32) -> Grid {
    let page_x = if width >= 1600. { 32. } else { 24. };
    let headline = if height >= 740. { 80. } else { 56. };
    let header = headline * 1.02 + 4. + 20.;
    let preview_w = (width - 2. * page_x - 24. - 360.)
        .max(1.)
        .min((height - TITLEBAR - FOOTER - 48. - header - 24.).max(1.) * 16. / 9.);
    Grid {
        page_x,
        page_y: 24.,
        gap: 24.,
        headline,
        preview_w,
        panel_w: 360.,
        row_h: preview_w * 9. / 16.,
    }
}
thread_local! {static ENV:RefCell<Option<(Theme,Painter)>>=const{RefCell::new(None)};}
thread_local! {static KEYBOARD: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};}
pub fn keyboard_mode() -> bool {
    KEYBOARD.with(|mode| mode.get())
}
/// Tab is consumed as a Bezel action before keydown listeners. Keep keyboard
/// focus visible until a pointer press, including native Windows key dispatch.
pub fn focus_traversal(element: Div) -> Div {
    element
        .on_action(|_: &ui::focus::FocusNext, window, cx| {
            if window
                .context_stack()
                .last()
                .is_some_and(|context| context.contains(ui::focus::CLAIMS_TAB))
            {
                return cx.propagate();
            }
            input_mode(true);
            window.focus_next(cx);
            window.refresh();
        })
        .on_action(|_: &ui::focus::FocusPrev, window, cx| {
            if window
                .context_stack()
                .last()
                .is_some_and(|context| context.contains(ui::focus::CLAIMS_TAB))
            {
                return cx.propagate();
            }
            input_mode(true);
            window.focus_prev(cx);
            window.refresh();
        })
}
pub fn input_mode(keyboard: bool) {
    KEYBOARD.with(|mode| mode.set(keyboard));
}
thread_local! {static REDUCED:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
thread_local! {static SCALE: std::cell::Cell<f32> = const {std::cell::Cell::new(1.)};}
pub fn hairline() -> f32 {
    SCALE.with(|scale| 1. / scale.get())
}
pub fn begin_render<T: 'static>(cx: &Context<T>, scale: f32) {
    SCALE.with(|value| value.set(scale));
    REDUCED.with(|value| value.set(cx.reduce_motion()));
    ENV.with(|e| *e.borrow_mut() = Some((Theme::of(cx).clone(), Painter::of(cx))));
}
pub fn alpha(color: u32, opacity: f32) -> Hsla {
    let mut c: Hsla = rgb(color).into();
    c.a = opacity;
    c
}
pub fn tracked_text(text: &str, size: f32, weight: f32, tracking: f32) -> Div {
    // Keep ordinary UI shaping/kerning and line metrics unchanged at zero tracking.
    if tracking != 0. {
        if text.contains('\n') {
            return div().flex().flex_col().items_start().children(
                text.split('\n')
                    .map(|line| tracked_text(line, size, weight, tracking)),
            );
        }
        return div()
            .flex()
            .items_center()
            .h(px(size * 1.02))
            .font_family(ui_font())
            .font_weight(FontWeight(weight))
            .text_size(px(size))
            .line_height(relative(1.02))
            .children(text.chars().map(move |ch| {
                if ch == ' ' {
                    div()
                        .flex_shrink_0()
                        .w(px(size * (0.25 + tracking)))
                        .into_any_element()
                } else {
                    div()
                        .flex_shrink_0()
                        .mr(px(size * tracking))
                        .child(ch.to_string())
                        .into_any_element()
                }
            }));
    }
    div()
        .font_family(ui_font())
        .font_weight(FontWeight(weight))
        .text_size(px(size))
        .line_height(px(if size <= 12. {
            16.
        } else if size <= 15. {
            20.
        } else {
            28.
        }))
        .child(text.to_owned())
}
pub fn display_heading(text: &str, size: f32) -> Div {
    tracked_text(text, size.min(20.), 600., 0.)
}
/// Group header: uppercase 11px/500, +0.12em, faint ink. Inspector group headers
/// and onboarding step counters only; never field labels.
pub fn small_caps(text: &str) -> Div {
    tracked_text(&text.to_uppercase(), 11., 500., 0.12).text_color(rgb(pal().text_3))
}
/// Preview-only translucent frost. This DirectX GPUI build has no per-element
/// backdrop blur; Mica is a window backdrop, not a blur of the mirrored TV image.
/// A frosted chip inside a TV preview. TV output keeps fixed TV colours in
/// every interface theme.
pub fn preview_chip() -> Div {
    div()
        .bg(alpha(0x2a2a2c, 0.6))
        .border(px(hairline()))
        .border_color(alpha(WHITE, 0.08))
        .rounded_full()
}
pub fn muted(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(rgb(pal().text_2))
        .child(text.into())
}
/// Ring opacity: the dark presets keep their translucent amber ring; on light
/// surfaces a translucent ring washes out, so it is drawn nearly solid.
fn ring_alpha() -> f32 {
    if crate::shell_theme::is_light() { 0.9 } else { 0.4 }
}
pub fn focus_ring(s: StyleRefinement) -> StyleRefinement {
    s.border_color(alpha(pal().focus, ring_alpha())).shadow(vec![BoxShadow {
        inset: false,
        color: alpha(pal().focus, ring_alpha()),
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(2.),
    }])
}
#[cfg(feature = "headless")]
thread_local! {static MOTION_SAMPLE:std::cell::Cell<Option<f32>>=const{std::cell::Cell::new(None)};}
#[cfg(feature = "headless")]
pub fn motion_sample(milliseconds: Option<u64>) {
    MOTION_SAMPLE.with(|sample| sample.set(milliseconds.map(|value| value as f32 / 1000.)));
}
#[cfg(feature = "headless")]
pub fn sampled_animation_progress(progress: f32, period_ms: f32) -> f32 {
    MOTION_SAMPLE.with(|sample| {
        sample
            .get()
            .map(|seconds| (seconds * 1000. / period_ms) % 1.)
            .unwrap_or(progress)
    })
}
/// The capture's frozen motion clock, in absolute seconds, when one is set.
#[cfg(feature = "headless")]
pub fn motion_seconds() -> Option<f32> {
    MOTION_SAMPLE.with(|sample| sample.get())
}
fn tween_elapsed(started: Instant) -> f32 {
    #[cfg(feature = "headless")]
    if let Some(sample) = MOTION_SAMPLE.with(|sample| sample.get()) {
        return sample;
    }
    started.elapsed().as_secs_f32()
}
/// Shell panel width transition; the app's standard cubic ease-out.
pub const PANEL_MS: u64 = 180;
/// Width transition for the sidebar and inspector panels. Layout still decides
/// the width; this only eases the change when a toggle asked for it.
#[derive(Clone)]
pub struct PanelTween {
    from: f32,
    to: f32,
    started: Instant,
    duration: Duration,
    requested: bool,
}
impl PanelTween {
    pub fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            started: Instant::now(),
            duration: Duration::ZERO,
            requested: false,
        }
    }
    /// Animate the next width change instead of jumping to it.
    pub fn request(&mut self) {
        self.requested = true;
    }
    pub fn follow(&mut self, width: f32, reduced: bool) {
        let animate = std::mem::take(&mut self.requested) && !reduced;
        if self.to == width && !animate {
            return;
        }
        self.from = self.value();
        self.to = width;
        self.started = Instant::now();
        self.duration = if animate {
            Duration::from_millis(PANEL_MS)
        } else {
            Duration::ZERO
        };
    }
    pub fn value(&self) -> f32 {
        if self.duration.is_zero() {
            return self.to;
        }
        let t = (tween_elapsed(self.started) / self.duration.as_secs_f32()).min(1.);
        self.from + (self.to - self.from) * (1. - (1. - t).powi(3))
    }
    pub fn active(&self) -> bool {
        !self.duration.is_zero()
            && self.from != self.to
            && tween_elapsed(self.started) < self.duration.as_secs_f32()
    }
}
/// Solid-color easing. This interpolates one uniform fill; it never paints a gradient.
#[derive(Clone)]
struct ControlTween {
    from: f32,
    to: f32,
    started: Instant,
    duration: Duration,
    hovered: bool,
    pressed: bool,
    generation: usize,
}
impl ControlTween {
    fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            started: Instant::now(),
            duration: Duration::ZERO,
            hovered: false,
            pressed: false,
            generation: 0,
        }
    }
    fn value(&self) -> f32 {
        if self.duration.is_zero() {
            return self.to;
        }
        let t = (tween_elapsed(self.started) / self.duration.as_secs_f32()).min(1.);
        self.from + (self.to - self.from) * (1. - (1. - t).powi(3))
    }
    fn target(&mut self, value: f32, ms: u64) {
        self.from = self.value();
        self.to = value;
        self.started = Instant::now();
        self.duration = Duration::from_millis(ms);
        self.generation += 1;
    }
}
thread_local! {static CONTROLS:RefCell<HashMap<Fade,ControlTween>>=RefCell::new(HashMap::new());}
pub fn motion_key(id: ElementId) -> Fade {
    ENV.with(|environment| {
        Fade::new(
            environment.borrow().as_ref().expect("render theme").1,
            format!("{id:?}"),
        )
    })
}
fn control_value(key: &Fade) -> f32 {
    CONTROLS.with(|store| {
        store
            .borrow_mut()
            .entry(key.clone())
            .or_insert_with(|| ControlTween::new(0.))
            .value()
    })
}
fn control_target(
    key: &Fade,
    hover: Option<bool>,
    press: Option<bool>,
    caption: bool,
    cx: &mut App,
) {
    let ms = CONTROLS.with(|store| {
        let mut store = store.borrow_mut();
        let tween = store
            .entry(key.clone())
            .or_insert_with(|| ControlTween::new(0.));
        if let Some(hover) = hover {
            tween.hovered = hover;
            if !hover {
                tween.pressed = false;
            }
        }
        if let Some(press) = press {
            tween.pressed = press;
        }
        let target = if tween.pressed {
            2.
        } else if tween.hovered {
            1.
        } else {
            0.
        };
        let ms = if cx.reduce_motion() {
            0
        } else if caption {
            if target == 0. { 100 } else { 0 }
        } else {
            140
        };
        tween.target(target, ms);
        ms
    });
    key.painter.lease(60., Duration::from_millis(ms + 20), cx);
}
pub fn control_ink(id: ElementId, rest: u32, hover: u32) -> Hsla {
    motion::mix(
        rgb(rest).into(),
        rgb(hover).into(),
        control_value(&motion_key(id)).min(1.),
    )
}
pub fn hover_control(key: &Fade, over: bool, cx: &mut App) {
    control_target(key, Some(over), None, false, cx);
}
pub fn animate_control<E: Styled + StatefulInteractiveElement + FluentBuilder>(
    element: E,
    key: Fade,
    colors: [Hsla; 3],
    enabled: bool,
    caption: bool,
    listen_hover: bool,
) -> E {
    let [rest, hover, pressed] = colors;
    let t = if enabled { control_value(&key) } else { 0. };
    let color = if t <= 1. {
        motion::mix(rest, hover, t)
    } else {
        motion::mix(hover, pressed, t - 1.)
    };
    element.bg(color).when(enabled, |d| {
        let enter = key.clone();
        let down = key.clone();
        let up = key.clone();
        let out = key.clone();
        d.when(listen_hover, |d| {
            d.on_hover(move |over, _, cx| control_target(&enter, Some(*over), None, caption, cx))
        })
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            control_target(&down, None, Some(true), caption, cx)
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| {
            control_target(&up, None, Some(false), caption, cx)
        })
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
            control_target(&out, Some(false), Some(false), caption, cx)
        })
    })
}
pub fn button_base(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    let label: SharedString = text.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .h(px(32.))
        .min_h(px(32.))
        .flex_shrink_0()
        .px(px(12.))
        .py_0()
        .rounded(px(RADIUS_CONTROL))
        .border(px(hairline()))
        .border_color(rgb(pal().border))
        .bg(crate::window_effects::surface(pal().surface_3))
        .text_color(rgb(pal().text_1))
        .text_size(px(13.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(focus_ring)
        .when(keyboard_mode(), |d| d.focus(focus_ring))
        // An always-present label slot also consumed the flex gap, which left
        // every icon-only button sitting right of its own box centre.
        .when(!label.is_empty(), |d| d.child(label))
}
pub fn button(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    let id = id.into();
    animate_control(
        button_base(id.clone(), text),
        motion_key(id),
        [
            rgb(pal().surface_3).into(),
            rgb(pal().border).into(),
            rgb(pal().surface_2).into(),
        ],
        true,
        false,
        true,
    )
}
pub fn trigger<A: Action + Clone + 'static>(
    action: A,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) {
    move |_, w, cx| w.dispatch_action(Box::new(action.clone()), cx)
}
fn palette(appearance: Appearance) -> Theme {
    // Resolve (and cache) the shell palette for the appearance Bezel settled on,
    // so `pal()` and the framework widgets always agree.
    let p = crate::shell_theme::resolve(appearance);
    let mut t = Theme::for_appearance(appearance);
    // Interface font only (System by default): designs and scenes keep theirs.
    let ui_font = crate::system_font::resolved();
    t.font_sans = ui_font.clone();
    t.font_body = ui_font.clone();
    t.font_mono = ui_font;
    t.bg = rgb(p.surface_0).into();
    t.surface = rgb(p.surface_1).into();
    t.surface_card = t.surface;
    t.surface_raised = rgb(p.surface_2).into();
    t.surface_dialog = t.surface_raised;
    t.surface_overlay = t.surface_raised;
    t.element_hover = rgb(p.surface_3).into();
    t.element_active = rgb(p.surface_1).into();
    t.border = rgb(p.border).into();
    t.border_strong = rgb(p.border_strong).into();
    t.text = rgb(p.text_1).into();
    t.text_muted = rgb(p.text_2).into();
    t.text_faint = rgb(p.text_3).into();
    t.accent = rgb(ACCENT).into();
    t.accent_strong = t.accent;
    t.success = rgb(GREEN).into();
    t.danger = rgb(ERROR).into();
    t.input_bg = rgb(p.surface_2).into();
    t.ring = alpha(p.focus, ring_alpha());
    t
}
pub fn install(cx: &mut App) {
    crate::kit_controls::init(cx);
    // The saved shell theme must be in place before the first frame.
    crate::shell_theme::load();
    use std::borrow::Cow;
    cx.text_system()
        .add_fonts(vec![Cow::Borrowed(include_bytes!(
            "../../../../launcher/app/src/main/res/font/outfit.ttf"
        ))])
        .expect("bundled Outfit registration");
    if !cfg!(test)
        && !std::env::args().any(|a| {
            a == "--headless" || a == "--e2e-matrix" || a == "--capture-pages"
        })
    {
        assert!(
            cx.text_system()
                .all_font_names()
                .iter()
                .any(|name| name == FONT),
            "Outfit must load from its embedded asset"
        );
        eprintln!("Embedded font family verified: {FONT}");
    }
    // Interface font choice needs the installed-family list, so resolve it now.
    crate::system_font::init(cx);
    let ui = crate::system_font::resolved();
    gpui_component::Theme::update(cx, |theme| theme.font_family = ui);
    cx.set_brand(Brand {
        tint: Tint::NONE,
        accent: Tint::NONE,
        radius: 8.,
        ink: Ink::ACCESSIBLE,
        vibrancy: Vibrancy::Auto,
        glass: false,
        ..Brand::default()
    });
    cx.set_palette(palette);
    // System (the default) follows the desktop; Light/Dark/custom pin one look.
    bezel::theme::appearance::init(crate::shell_theme::choice().bezel_mode(), cx);
    ui::focus::init(cx);
    ui::input::init(cx);
    ui::palette::init(cx);
}
