//! Crntly's HSV picker, adapted to native GPUI and upstream Kit controls.
//! Copyright (c) 2026 livestreaming.tools. MIT; see LICENSES/MIT-crntly.txt.
use crate::{
    designer_model as model,
    kit_controls::{NumberRules, ValueInput},
    theme::*,
};
use gpui::{prelude::*, *};
use gpui_base::slider::{
    Slider, SliderEvent, SliderIndicator, SliderState, SliderThumb, SliderTrack,
};
use std::rc::Rc;

type Change = Rc<dyn Fn(&str, &mut Window, &mut App)>;
type Gesture = Rc<dyn Fn(bool, &mut Window, &mut App)>;
const PRESETS: [&str; 12] = [
    "#FFFFFF", "#000000", "#EF4444", "#22C55E", "#3B82F6", "#A855F7", "#F59E0B", "#EC4899",
    "#14B8A6", "#6B7280", "#1E293B", "#F1F5F9",
];

#[derive(Clone, Copy)]
struct Hsva {
    h: f32,
    s: f32,
    v: f32,
    a: f32,
}
impl Hsva {
    fn from_rgba(c: [u8; 4], previous: Option<Self>) -> Self {
        let [r, g, b] = [c[0], c[1], c[2]].map(|v| v as f32 / 255.);
        let max = r.max(g).max(b);
        let delta = max - r.min(g).min(b);
        let hue = if delta == 0. {
            previous.map_or(0., |v| v.h)
        } else {
            let sector = if max == r {
                (g - b) / delta
            } else if max == g {
                (b - r) / delta + 2.
            } else {
                (r - g) / delta + 4.
            };
            (sector * 60.).rem_euclid(360.)
        };
        Self {
            h: hue,
            s: if max == 0. {
                previous.map_or(0., |v| v.s)
            } else {
                delta / max
            },
            v: max,
            a: c[3] as f32 / 255.,
        }
    }
    fn rgba(self) -> [u8; 4] {
        let f = |n: f32| {
            let k = (n + self.h / 60.).rem_euclid(6.);
            ((self.v - self.v * self.s * k.min(4. - k).clamp(0., 1.)) * 255.).round() as u8
        };
        [f(5.), f(3.), f(1.), (self.a * 255.).round() as u8]
    }
    fn hex(self) -> String {
        let [r, g, b, a] = self.rgba();
        if a == 255 {
            format!("#{r:02X}{g:02X}{b:02X}")
        } else {
            format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
        }
    }
}
fn color(c: [u8; 4]) -> Hsla {
    rgba(u32::from_be_bytes(c)).into()
}
fn gradient(angle: f32, a: Hsla, b: Hsla) -> Background {
    linear_gradient(angle, linear_color_stop(a, 0.), linear_color_stop(b, 1.)).into()
}
fn checker() -> Div {
    div()
        .absolute()
        .size_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .children((0..4).map(|row| {
            div()
                .h(px(6.))
                .flex_shrink_0()
                .flex()
                .children((0..48).map(move |col| {
                    div()
                        .size(px(6.))
                        .flex_shrink_0()
                        .bg(rgb(if (row + col) % 2 == 0 {
                            pal().surface_3
                        } else {
                            pal().text_3
                        }))
                }))
        }))
}
fn thumb(x: f32, y: f32) -> Div {
    div()
        .absolute()
        .left(relative(x))
        .top(relative(y))
        .ml(px(-5.))
        .mt(px(-5.))
        .size(px(10.))
        .rounded_full()
        .border_2()
        .border_color(rgb(WHITE))
        .bg(alpha(0x000000, 0.15))
}

struct PickerState {
    id: String,
    value: String,
    observed: Option<(String, [u8; 4])>,
    emitted: Option<String>,
    hsv: Hsva,
    tokens: Vec<(String, String)>,
    optional: bool,
    on_change: Change,
    gesture: Gesture,
    history: Gesture,
    gesturing: bool,
    square_drag: bool,
    square_bounds: Bounds<Pixels>,
    focus: [FocusHandle; 3],
    sliders: [Entity<SliderState>; 2],
    _subscriptions: Vec<Subscription>,
}
impl PickerState {
    fn new(id: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sliders = [
            cx.new(|_| SliderState::new().min(0.).max(359.9).step(0.1)),
            cx.new(|_| {
                SliderState::new()
                    .min(0.)
                    .max(1.)
                    .step(0.01)
                    .default_value(1.)
            }),
        ];
        let subscriptions = sliders
            .iter()
            .enumerate()
            .map(|(i, slider)| {
                cx.subscribe_in(
                    slider,
                    window,
                    move |this: &mut Self, _, event, window, cx| match event {
                        SliderEvent::Change(value) => {
                            this.begin(window, cx);
                            if i == 0 {
                                this.hsv.h = value.end();
                            } else {
                                this.hsv.a = value.end();
                            }
                            this.emit(window, cx);
                        }
                        SliderEvent::Release(_) => this.end(window, cx),
                    },
                )
            })
            .collect();
        Self {
            id,
            value: String::new(),
            observed: None,
            emitted: None,
            hsv: Hsva {
                h: 0.,
                s: 0.,
                v: 1.,
                a: 1.,
            },
            tokens: vec![],
            optional: false,
            on_change: Rc::new(|_, _, _| {}),
            gesture: Rc::new(|_, _, _| {}),
            history: Rc::new(|_, _, _| {}),
            gesturing: false,
            square_drag: false,
            square_bounds: Bounds::default(),
            focus: [cx.focus_handle(), cx.focus_handle(), cx.focus_handle()],
            sliders,
            _subscriptions: subscriptions,
        }
    }
    fn begin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.gesturing {
            self.gesturing = true;
            (self.gesture)(true, window, cx);
        }
    }
    fn end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.square_drag = false;
        if self.gesturing {
            self.gesturing = false;
            (self.gesture)(false, window, cx);
        }
    }
    fn emit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.hsv.hex();
        self.emitted = Some(value.clone());
        if value != self.value {
            self.value = value.clone();
            (self.on_change)(&value, window, cx);
        }
        self.sync_sliders(window, cx);
        cx.notify();
    }
    fn sync_sliders(&self, window: &mut Window, cx: &mut Context<Self>) {
        for (slider, value) in self.sliders.iter().zip([self.hsv.h, self.hsv.a]) {
            slider.update(cx, |s, cx| s.set_value(value, window, cx));
        }
    }
    fn choose(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.begin(window, cx);
        (self.on_change)(value, window, cx);
        self.end(window, cx);
    }
    fn square_at(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let b = self.square_bounds;
        let width: f32 = b.size.width.into();
        let height: f32 = b.size.height.into();
        if width <= 0. || height <= 0. {
            return;
        }
        self.hsv.s = (f32::from(position.x - b.left()) / width).clamp(0., 1.);
        self.hsv.v = 1. - (f32::from(position.y - b.top()) / height).clamp(0., 1.);
        self.emit(window, cx);
    }
    fn key(
        &mut self,
        area: usize,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.modifiers.secondary(cx)
            && matches!(event.keystroke.key.as_str(), "z" | "y")
        {
            cx.stop_propagation();
            self.end(window, cx);
            (self.history)(
                event.keystroke.key == "y" || event.keystroke.modifiers.shift,
                window,
                cx,
            );
            return;
        }
        let amount = if event.keystroke.modifiers.shift {
            10.
        } else {
            1.
        };
        let direction = match event.keystroke.key.as_str() {
            "left" | "down" => -amount,
            "right" | "up" => amount,
            _ => return,
        };
        cx.stop_propagation();
        self.begin(window, cx);
        match area {
            0 => {
                if matches!(event.keystroke.key.as_str(), "left" | "right") {
                    self.hsv.s = (self.hsv.s + direction / 100.).clamp(0., 1.);
                } else {
                    self.hsv.v = (self.hsv.v + direction / 100.).clamp(0., 1.);
                }
            }
            1 => self.hsv.h = (self.hsv.h + direction).rem_euclid(360.),
            _ => self.hsv.a = (self.hsv.a + direction / 100.).clamp(0., 1.),
        }
        self.emit(window, cx);
        self.end(window, cx);
    }
    fn strip(&self, index: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let value = if index == 0 {
            self.hsv.h / 360.
        } else {
            self.hsv.a
        };
        let focused = self.focus[index + 1].is_focused(window);
        let label = if index == 0 { "Hue" } else { "Opacity" };
        let mut track = div()
            .absolute()
            .size_full()
            .rounded_full()
            .overflow_hidden();
        if index == 0 {
            let hues = [
                0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000,
            ];
            track = track.flex().children((0..6).map(|i| {
                div().flex_1().h_full().bg(gradient(
                    90.,
                    rgb(hues[i]).into(),
                    rgb(hues[i + 1]).into(),
                ))
            }));
        } else {
            let mut solid = self.hsv.rgba();
            solid[3] = 255;
            let mut clear = solid;
            clear[3] = 0;
            track = track
                .child(checker())
                .child(
                    div()
                        .absolute()
                        .size_full()
                        .bg(gradient(90., color(clear), color(solid))),
                );
        }
        div()
            .id(SharedString::from(format!("{}-{label}", self.id)))
            .relative()
            .w_full()
            .h(px(22.))
            .debug_selector(move || format!("color-picker-{}", label.to_lowercase()))
            .track_focus(&self.focus[index + 1])
            .tab_index(0)
            .key_context("ColorPicker")
            .on_key_down(
                cx.listener(move |this, event, window, cx| this.key(index + 1, event, window, cx)),
            )
            .capture_any_mouse_down(
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if event.button == MouseButton::Left {
                        this.focus[index + 1].focus(window, cx);
                    }
                }),
            )
            .when(crate::e2e::enabled(), |d| {
                #[cfg(debug_assertions)]
                {
                    d.child(crate::kit_e2e::bounds_probe(
                        format!("color-picker-{}", label.to_lowercase()).into(),
                    ))
                }
                #[cfg(not(debug_assertions))]
                {
                    d
                }
            })
            .child(
                Slider::new(&self.sliders[index]).w_full().h_full().child(
                    SliderTrack::new(&self.sliders[index])
                        .w_full()
                        .h_full()
                        .flex()
                        .items_center()
                        .child(
                            SliderIndicator::new(&self.sliders[index])
                                .relative()
                                .w_full()
                                .h(px(12.))
                                .child(track)
                                .child(
                                    SliderThumb::new(&self.sliders[index])
                                        .absolute()
                                        .left(relative(value))
                                        .top(px(-1.))
                                        .ml(px(-7.))
                                        .size(px(14.))
                                        .rounded_full()
                                        .border_2()
                                        .border_color(rgb(if focused { ACCENT } else { WHITE }))
                                        .bg(color(self.hsv.rgba())),
                                ),
                        ),
                ),
            )
            .into_any_element()
    }
}

impl Render for PickerState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let own = cx.entity();
        let drag = own.clone();
        let hsv = self.hsv;
        let pure = color(
            Hsva {
                s: 1.,
                v: 1.,
                a: 1.,
                ..hsv
            }
            .rgba(),
        );
        let square = div()
            .id("color-picker-square")
            .debug_selector(|| "color-picker-square".into())
            .relative()
            .w_full()
            .h(px(140.))
            .rounded(px(4.))
            .bg(pure)
            .cursor_crosshair()
            .track_focus(&self.focus[0])
            .tab_index(0)
            .key_context("ColorPicker")
            .border_1()
            .border_color(rgb(if self.focus[0].is_focused(window) {
                ACCENT
            } else {
                pal().border
            }))
            .on_key_down(cx.listener(|this, e, w, cx| this.key(0, e, w, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.focus[0].focus(window, cx);
                    this.begin(window, cx);
                    this.square_drag = true;
                    this.square_at(e.position, window, cx);
                }),
            )
            .child(div().absolute().size_full().bg(gradient(
                90.,
                rgb(WHITE).into(),
                alpha(WHITE, 0.),
            )))
            .child(div().absolute().size_full().bg(gradient(
                180.,
                alpha(0x000000, 0.),
                rgb(0x000000).into(),
            )))
            .child(thumb(hsv.s, 1. - hsv.v))
            .child(
                canvas(
                    move |bounds, _, cx| own.update(cx, |s, _| s.square_bounds = bounds),
                    move |_, _, window, _| {
                        let moving = drag.clone();
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                            if phase.bubble() {
                                moving.update(cx, |s, cx| {
                                    if s.square_drag {
                                        cx.stop_propagation();
                                        s.square_at(e.position, window, cx);
                                    }
                                });
                            }
                        });
                        let released = drag.clone();
                        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                            if phase.bubble() && e.button == MouseButton::Left {
                                released.update(cx, |s, cx| {
                                    if s.square_drag {
                                        s.end(window, cx);
                                    }
                                });
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .when(crate::e2e::enabled(), |d| {
                #[cfg(debug_assertions)]
                {
                    d.child(crate::kit_e2e::bounds_probe("color-picker-square".into()))
                }
                #[cfg(not(debug_assertions))]
                {
                    d
                }
            });
        let state = cx.entity();
        let hex = ValueInput::new(
            format!("designer-picker-hex:{}", self.id),
            hsv.hex(),
            "#RRGGBBAA",
            move |text, window, cx| {
                let text = text.trim().trim_start_matches('#');
                if !matches!(text.len(), 6 | 8) {
                    return;
                }
                if let Some(mut rgba) = model::parse_hex(&format!("#{text}")) {
                    state.update(cx, |s, cx| {
                        if text.len() == 6 {
                            rgba[3] = (s.hsv.a * 255.).round() as u8;
                        }
                        s.hsv = Hsva::from_rgba(rgba, Some(s.hsv));
                        s.emit(window, cx);
                    });
                }
            },
        );
        let state = cx.entity();
        let opacity = ValueInput::new(
            format!("designer-picker-opacity:{}", self.id),
            format!("{}", (hsv.a * 100.).round()),
            "%",
            move |text, window, cx| {
                if let Ok(value) = text.parse::<f32>() {
                    if value.is_finite() {
                        state.update(cx, |s, cx| {
                            s.hsv.a = value.clamp(0., 100.) / 100.;
                            s.emit(window, cx);
                        });
                    }
                }
            },
        )
        .number(NumberRules {
            min: Some(0.),
            max: Some(100.),
            step: 1.,
            optional: false,
            integer: false,
        });
        let linked = !self.value.is_empty() && model::parse_hex(&self.value).is_none();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(10.))
            .w_full()
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if linked {
                        format!("Linked · {}", self.value)
                    } else {
                        "Color".into()
                    }),
            )
            .when(linked, |d| {
                d.child(
                    gpui_component::button::Button::new("color-picker-detach")
                        .label("Detach from token")
                        .w_full()
                        .h(px(26.))
                        .on_click(cx.listener(|s, _, w, cx| {
                            let literal = s.hsv.hex();
                            s.choose(&literal, w, cx);
                        })),
                )
            })
            .child(square)
            .child(self.strip(0, window, cx))
            .child(self.strip(1, window, cx))
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(div().flex_1().min_w_0().child(hex))
                    .child(
                        div()
                            .w(px(82.))
                            .flex()
                            .items_center()
                            .gap(px(3.))
                            .child(div().flex_1().min_w_0().child(opacity))
                            .child(div().text_size(px(11.)).text_color(rgb(pal().text_2)).child("%")),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(pal().text_2))
                    .child("Presets"),
            )
            .child(div().grid().grid_cols(6).gap(px(5.)).children(
                PRESETS.into_iter().enumerate().map(|(i, hex)| {
                    gpui_base::Button::new(("color-preset", i))
                        .accessibility_label(format!("Use {hex}"))
                        .debug_selector(move || format!("color-preset-{i}"))
                        .h(px(22.))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(rgb(pal().border))
                        .bg(color(model::parse_hex(hex).unwrap()))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.begin(w, cx);
                            let mut c = model::parse_hex(hex).unwrap();
                            c[3] = (s.hsv.a * 255.).round() as u8;
                            s.hsv = Hsva::from_rgba(c, Some(s.hsv));
                            s.emit(w, cx);
                            s.end(w, cx);
                        }))
                }),
            ))
            .when(!self.tokens.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(pal().text_2))
                        .child("Design tokens"),
                )
                .child(
                    div().flex().flex_wrap().gap(px(4.)).children(
                        self.tokens
                            .clone()
                            .into_iter()
                            .enumerate()
                            .map(|(i, (token, hex))| {
                                let label = token.clone();
                                gpui_base::Button::new(("color-token", i))
                                    .accessibility_label(token.clone())
                                    .debug_selector(move || format!("color-token-{label}"))
                                    .h(px(24.))
                                    .px(px(5.))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .rounded(px(3.))
                                    .bg(crate::window_effects::surface(pal().surface_2))
                                    .text_size(px(11.))
                                    .child(
                                        div()
                                            .size(px(12.))
                                            .border_1()
                                            .border_color(rgb(pal().border))
                                            .bg(color(model::parse_hex(&hex).unwrap_or([255; 4]))),
                                    )
                                    .child(token.clone())
                                    .on_click(
                                        cx.listener(move |s, _, w, cx| s.choose(&token, w, cx)),
                                    )
                            }),
                    ),
                )
            })
            .when(self.optional, |d| {
                d.child(
                    gpui_component::button::Button::new("color-picker-clear")
                        .label("Clear · inherit")
                        .w_full()
                        .h(px(26.))
                        .on_click(cx.listener(|s, _, w, cx| s.choose("", w, cx))),
                )
            })
    }
}
struct PickerBinding {
    picker: Entity<PickerState>,
}
fn binding(id: &str, window: &mut Window, cx: &mut App) -> Entity<PickerBinding> {
    let id = id.to_string();
    window.use_keyed_state(
        SharedString::from(format!("crntly-picker-{id}")),
        cx,
        move |window, cx| PickerBinding {
            picker: cx.new(|cx| PickerState::new(id, window, cx)),
        },
    )
}
#[derive(Clone, Default)]
pub struct PickerHandle(Rc<std::cell::RefCell<Option<WeakEntity<PickerState>>>>);
impl PickerHandle {
    pub fn finish(&self, window: &mut Window, cx: &mut App) {
        if let Some(state) = self.0.borrow().clone() {
            let _ = state.update(cx, |state, cx| state.end(window, cx));
        }
    }
}

#[derive(IntoElement)]
pub struct ColorEditor {
    pub handle: PickerHandle,
    pub id: String,
    pub value: String,
    pub resolved: [u8; 4],
    pub tokens: Vec<(String, String)>,
    pub optional: bool,
    pub on_change: Change,
    pub gesture: Gesture,
    pub history: Gesture,
}
impl RenderOnce for ColorEditor {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let binding = binding(&self.id, window, cx);
        let entity = binding.update(cx, |binding, cx| {
            let previous = binding.picker.read(cx);
            let observed = (self.value.clone(), self.resolved);
            let own_echo = model::parse_hex(&self.value).is_some()
                && previous.emitted.as_deref().and_then(model::parse_hex) == Some(self.resolved);
            if previous.observed.is_some()
                && previous.observed.as_ref() != Some(&observed)
                && !own_echo
                && !previous.gesturing
            {
                // A notify during parent render cannot invalidate an already
                // cached child in this frame. Replace only on external changes
                // (Undo/token changes), retaining focus and remembered hue.
                let hsv = Hsva::from_rgba(self.resolved, Some(previous.hsv));
                let focus = previous.focus.clone();
                binding.picker = cx.new(|cx| {
                    let mut picker = PickerState::new(self.id.clone(), window, cx);
                    picker.hsv = hsv;
                    picker.focus = focus;
                    picker
                });
            }
            binding.picker.clone()
        });
        *self.handle.0.borrow_mut() = Some(entity.downgrade());
        entity.update(cx, |s, cx| {
            s.on_change = self.on_change;
            s.gesture = self.gesture;
            s.history = self.history;
            s.tokens = self.tokens;
            s.optional = self.optional;
            let observed = (self.value.clone(), self.resolved);
            if s.observed.as_ref() != Some(&observed) {
                let own_echo = model::parse_hex(&self.value).is_some()
                    && s.emitted.as_deref().and_then(model::parse_hex) == Some(self.resolved);
                // Don't consume an external update while dragging: apply it on
                // the first parent render after release. Own emissions keep the
                // local HSV precision, including hue at gray/black.
                if own_echo || !s.gesturing {
                    if !own_echo {
                        s.hsv = Hsva::from_rgba(self.resolved, Some(s.hsv));
                    }
                    s.observed = Some(observed);
                    s.value = self.value;
                    s.sync_sliders(window, cx);
                    cx.notify();
                }
            }
        });
        entity
    }
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// 28px swatch plus hex input (`ui::swatch_field`). The swatch opens the same
/// HSV picker the design_v1 inspector uses, in a popover; typing a full hex
/// (`#RRGGBB` or `#RRGGBBAA`) or clearing the field reports a change.
#[derive(IntoElement)]
pub struct SwatchField {
    id: SharedString,
    value: String,
    tokens: Vec<(String, String)>,
    optional: bool,
    on_change: Change,
}
#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
impl SwatchField {
    pub fn new(
        id: impl Into<SharedString>,
        value: impl Into<String>,
        on_change: impl Fn(&str, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            tokens: Vec::new(),
            optional: true,
            on_change: Rc::new(on_change),
        }
    }
    /// Named colours offered as one-click chips in the picker.
    pub fn tokens(mut self, tokens: Vec<(String, String)>) -> Self {
        self.tokens = tokens;
        self
    }
    /// Whether an empty value ("inherit") is allowed. Default `true`.
    pub fn optional(mut self, optional: bool) -> Self {
        self.optional = optional;
        self
    }
}
impl RenderOnce for SwatchField {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let parsed = model::parse_hex(&self.value);
        let handle = PickerHandle::default();
        let close = handle.clone();
        let id = self.id.clone();
        let label: SharedString = if self.value.is_empty() {
            "Inherit".into()
        } else {
            self.value.clone().into()
        };
        let swatch = div()
            .relative()
            .size(px(20.))
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(px(4.))
            .border(px(hairline()))
            .border_color(rgb(pal().border_strong))
            .when(parsed.is_none_or(|c| c[3] < 255), |d| d.child(checker()))
            .when_some(parsed, |d, c| d.child(div().absolute().size_full().bg(color(c))));
        let typed = self.on_change.clone();
        let picked = self.on_change;
        let optional = self.optional;
        div()
            .debug_selector(move || id.to_string())
            .w_full()
            .min_w_0()
            .h(px(CONTROL_H_COMPACT))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                gpui_component::popover::Popover::new(SharedString::from(format!(
                    "{}-popover",
                    self.id
                )))
                .on_open_change(move |open, window, cx| {
                    if !*open {
                        close.finish(window, cx);
                    }
                })
                .trigger(
                    gpui_component::button::Button::new(SharedString::from(format!(
                        "{}-swatch",
                        self.id
                    )))
                    .accessibility_label(format!("Choose colour, {label}"))
                    .size(px(CONTROL_H_COMPACT))
                    .p_0()
                    .rounded(px(RADIUS_CONTROL))
                    .bg(crate::window_effects::surface(pal().surface_2))
                    .border_color(rgb(pal().surface_2))
                    .child(swatch),
                )
                .w(px(280.))
                .child(
                    div()
                        .id(SharedString::from(format!("{}-picker", self.id)))
                        .max_h(px(500.))
                        .overflow_y_scroll()
                        .child(ColorEditor {
                            handle,
                            id: self.id.to_string(),
                            value: self.value.clone(),
                            resolved: parsed.unwrap_or([255, 255, 255, 0]),
                            tokens: self.tokens,
                            optional,
                            on_change: picked,
                            gesture: Rc::new(|_, _, _| {}),
                            history: Rc::new(|_, _, _| {}),
                        }),
                ),
            )
            .child(
                div().flex_1().min_w_0().child(
                    ValueInput::new(
                        SharedString::from(format!("{}-hex", self.id)),
                        self.value,
                        if optional { "Inherit" } else { "#RRGGBB" },
                        move |text, window, cx| {
                            let text = text.trim();
                            if (text.is_empty() && optional) || model::parse_hex(text).is_some() {
                                typed(text, window, cx);
                            }
                        },
                    )
                    .compact(),
                ),
            )
    }
}
