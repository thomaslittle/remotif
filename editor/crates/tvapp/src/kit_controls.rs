//! Remotif presentation and bindings for the upstream GPUI Kit controls.
//! Interaction, popup placement, search, scrolling and focus belong to Kit.
use crate::theme::*;
use gpui::{prelude::*, *};
use gpui_component::{
    Sizable,
    input::{Input, InputEvent, InputState},
    select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState},
};
use std::rc::Rc;

type Change = Rc<dyn Fn(&str, &mut Window, &mut App)>;

#[derive(Clone, PartialEq)]
pub struct Choice {
    pub value: String,
    pub label: String,
    pub family: Option<SharedString>,
    pub disabled: bool,
    pub search_terms: String,
}
impl Choice {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            family: None,
            disabled: false,
            search_terms: String::new(),
        }
    }
    pub fn with_search_terms(mut self, terms: impl Into<String>) -> Self {
        self.search_terms=terms.into().to_lowercase();self
    }
}
impl SelectItem for Choice {
    type Value = String;
    fn value(&self) -> &String {
        &self.value
    }
    fn title(&self) -> SharedString {
        self.label.clone().into()
    }
    fn matches(&self, query: &str) -> bool {
        let query=query.to_lowercase();
        self.label.to_lowercase().contains(&query)
            || self.value.to_lowercase().contains(&query)
            || self.search_terms.contains(&query)
    }
    fn disabled(&self) -> bool {
        self.disabled
    }
    fn display_title(&self) -> Option<AnyElement> {
        Some(
            div()
                .truncate()
                .when_some(self.family.clone(), |d, f| d.font_family(f))
                .child(self.label.clone())
                .into_any_element(),
        )
    }
    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .min_w_0()
            .flex_1()
            .when_some(self.family.clone(), |d, f| d.font_family(f))
            .child(self.label.clone())
    }
}

type Choices = SearchableVec<Choice>;
struct SelectBinding {
    state: Entity<SelectState<Choices>>,
    items: Vec<Choice>,
    value: Option<String>,
    on_change: Change,
    _subscription: Subscription,
}

#[derive(IntoElement)]
pub struct ChoiceControl {
    id: SharedString,
    value: String,
    items: Vec<Choice>,
    on_change: Change,
    disabled: bool,
    placeholder: Option<SharedString>,
}
impl ChoiceControl {
    pub fn new(
        id: impl Into<SharedString>,
        value: impl Into<String>,
        items: Vec<Choice>,
        on_change: impl Fn(&str, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            items,
            on_change: Rc::new(on_change),
            disabled: false,
            placeholder: None,
        }
    }
}
impl RenderOnce for ChoiceControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let items = self.items.clone();
        let callback = self.on_change.clone();
        let binding = window.use_keyed_state(self.id.clone(), cx, |window, cx| {
            let state = cx.new(|cx| {
                SelectState::new(Choices::new(items.clone()), None, window, cx).searchable(true)
            });
            let subscription = cx.subscribe_in(
                &state,
                window,
                |this: &mut SelectBinding, _, event, window, cx| {
                    if let SelectEvent::Confirm(Some(value)) = event {
                        (this.on_change)(value, window, cx);
                    }
                },
            );
            SelectBinding {
                state,
                items,
                value: None,
                on_change: callback,
                _subscription: subscription,
            }
        });
        let state = binding.update(cx, |binding, cx| {
            binding.on_change = self.on_change;
            if binding.items != self.items {
                binding.items = self.items.clone();
                binding.state.update(cx, |state, cx| {
                    state.set_items(Choices::new(self.items), window, cx)
                });
                binding.value = None;
            }
            if binding.value.as_ref() != Some(&self.value) {
                binding.state.update(cx, |state, cx| {
                    state.set_selected_value(&self.value, window, cx)
                });
                binding.value = Some(self.value.clone());
            }
            binding.state.clone()
        });
        let inspector = self.id.starts_with("designer-");
        let selector = self.id.clone();
        let probe_id = self.id.clone();
        div()
            .debug_selector(move || selector.to_string())
            .w_full()
            .min_w_0()
            .when(crate::e2e::enabled(), |d| {
                #[cfg(debug_assertions)]
                {
                    d.relative().child(crate::kit_e2e::bounds_probe(probe_id))
                }
                #[cfg(not(debug_assertions))]
                {
                    let _ = probe_id;
                    d
                }
            })
            .child(
                Select::new(&state)
                    .id(self.id)
                    .small()
                    .w_full()
                    .when(inspector, |control| {
                        control
                            .h(px(28.))
                            .bg(crate::window_effects::surface(pal().surface_2))
                            .border_color(rgb(pal().surface_2))
                            .rounded(px(RADIUS_CONTROL))
                    })
                    .menu_max_h(px(280.))
                    .search_placeholder("Search…")
                    .placeholder(self.placeholder.unwrap_or_else(|| {
                        if self.value.is_empty() {
                            "Inherit".into()
                        } else {
                            self.value.into()
                        }
                    }))
                    .disabled(self.disabled),
            )
    }
}

#[derive(Clone, Copy)]
pub struct NumberRules {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: f64,
    pub integer: bool,
    pub optional: bool,
}
impl Default for NumberRules {
    fn default() -> Self {
        Self {
            min: None,
            max: None,
            step: 1.,
            integer: false,
            optional: true,
        }
    }
}
impl NumberRules {
    pub fn accepts_value(self, value: &str) -> bool {
        if value.trim().is_empty() {
            return self.optional;
        }
        value.parse::<f64>().ok().is_some_and(|value| {
            value.is_finite()
                && self.min.is_none_or(|min| value >= min)
                && self.max.is_none_or(|max| value <= max)
        })
    }
}
/// Bounds follow the design document domains; optional inputs retain empty = inherit.
pub fn number_rules(key: &str) -> NumberRules {
    let name = key.rsplit(':').next().unwrap_or(key);
    let (min, max, step) = match name {
        "opacity" | "scrim" | "vignette" | "intensity" | "overlayIntensity" => {
            (Some(0.), Some(1.), 0.05)
        }
        "weight" => (Some(100.), Some(900.), 100.),
        "tracking" => (None, None, 0.01),
        "lineHeight" | "scale" | "speed" => (Some(0.), None, 0.1),
        "latitude" => (Some(-90.), Some(90.), 0.01),
        "longitude" => (Some(-180.), Some(180.), 0.01),
        "angle" | "rotation" => (None, None, 1.),
        "minMagnitude" => (Some(0.), None, 0.1),
        "days" => (Some(3.), Some(7.), 1.),
        "count" => (Some(1.), None, 1.),
        "limit" => (Some(0.), Some(64.), 1.),
        "columns" | "rows" => (Some(0.), Some(12.), 1.),
        "iconSize" => (Some(16.), Some(256.), 1.),
        "spacing" => (Some(0.), Some(200.), 1.),
        "maxLines" | "rotateSeconds" | "trail" | "artworkSize" | "thickness" => {
            (Some(0.), None, 1.)
        }
        "durationMs" | "staggerMs" | "delayMs" => (Some(0.), None, 50.),
        "intervalSeconds" => (Some(1.), None, 1.),
        "size" | "padding" | "borderWidth" | "blur" => (Some(0.), None, 1.),
        "2" | "3" if key.contains(":rect:") => {
            (Some(crate::designer_model::MIN_SIDE as f64), None, 1.)
        }
        _ => (None, None, 1.),
    };
    let geometry = key.contains(":rect:");
    NumberRules {
        min: if geometry {
            Some(min.unwrap_or(i32::MIN as f64))
        } else {
            min
        },
        max: if geometry { Some(i32::MAX as f64) } else { max },
        step,
        integer: geometry || name == "z" || key.starts_with("prop-int:"),
        optional: !geometry && name != "z",
    }
}
struct InputBinding {
    state: Entity<InputState>,
    value: String,
    last_input: String,
    pending_sync: bool,
    on_change: Change,
    _subscription: Subscription,
}
#[derive(IntoElement)]
pub struct ValueInput {
    id: SharedString,
    value: String,
    placeholder: SharedString,
    rules: Option<NumberRules>,
    suffix: Option<SharedString>,
    compact: bool,
    on_change: Change,
    requested_focus: Option<FocusHandle>,
}
impl ValueInput {
    pub fn new(
        id: impl Into<SharedString>,
        value: String,
        placeholder: impl Into<SharedString>,
        on_change: impl Fn(&str, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            value,
            placeholder: placeholder.into(),
            rules: None,
            suffix: None,
            compact: false,
            on_change: Rc::new(on_change),
            requested_focus: None,
        }
    }
    pub fn number(mut self, rules: NumberRules) -> Self {
        self.rules = Some(rules);
        self
    }
    #[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
    /// A faint unit after the value ("px", "ms", "%"). Empty means none. The
    /// field's label belongs to the caller (`ui::field_label`), never inside.
    /// Inspector density (28px, `surface_2` fill) for any id, not only the
    /// `designer-` ids that get it implicitly.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }
    #[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
    pub fn suffix(mut self, unit: impl Into<SharedString>) -> Self {
        let unit = unit.into();
        self.suffix = (!unit.is_empty()).then_some(unit);
        self
    }
}
impl RenderOnce for ValueInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let rules = self.rules;
        let callback = self.on_change.clone();
        let binding = window.use_keyed_state(self.id.clone(), cx, |window, cx| {
            let state = cx.new(|cx| {
                let mut input = InputState::new(window, cx)
                    .default_value(self.value.clone())
                    .placeholder(self.placeholder.clone());
                if let Some(rules) = rules {
                    input = input.step(rules.step);
                    if rules.integer {
                        input = input.validate(|value, _| {
                            value.is_empty() || value == "-" || value.parse::<i64>().is_ok()
                        });
                    }
                    if let Some(min) = rules.min {
                        input = input.min(min);
                    }
                    if let Some(max) = rules.max {
                        input = input.max(max);
                    }
                }
                input
            });
            #[cfg(debug_assertions)]
            let probe_id = self.id.clone();
            let subscription = cx.subscribe_in(
                &state,
                window,
                move |this: &mut InputBinding, input, event, window, cx| {
                    #[cfg(debug_assertions)]
                    if rules.is_some() {
                        crate::kit_e2e::input_probe(
                            &probe_id,
                            &input.read(cx).value(),
                            input.focus_handle(cx).is_focused(window),
                            Some(
                                match event {
                                    InputEvent::Change => "change",
                                    InputEvent::Focus => "focus",
                                    InputEvent::Blur => "blur",
                                    _ => "other",
                                }
                                .into(),
                            ),
                        );
                    }
                    if matches!(event, InputEvent::Change) {
                        let value = input.read(cx).value().to_string();
                        this.last_input = value.clone();
                        // An accepted edit can be normalized by the document even
                        // when that leaves its previous stored value unchanged.
                        this.pending_sync = rules.is_none_or(|rules| rules.accepts_value(&value));
                        (this.on_change)(&value, window, cx);
                    }
                },
            );
            InputBinding {
                state,
                value: self.value.clone(),
                last_input: self.value.clone(),
                pending_sync: false,
                on_change: callback,
                _subscription: subscription,
            }
        });
        let state = binding.update(cx, |binding, cx| {
            binding.on_change = self.on_change;
            let input = binding.state.read(cx);
            // Keep accepted model normalization pending while the user edits. Kit
            // can also clamp on blur before delivering Change, so never overwrite
            // text that the binding has not observed through that event yet.
            let focused = input.focus_handle(cx).is_focused(window);
            let input_value = input.value().to_string();
            let change_pending = input_value != binding.last_input;
            #[cfg(debug_assertions)]
            if rules.is_some() {
                crate::kit_e2e::input_probe(&self.id, &input.value(), focused, None);
            }
            let invalid_partial = rules.is_some_and(|rules| {
                let value = input.value();
                if value.trim().is_empty() {
                    !rules.optional
                } else {
                    value.parse::<f64>().is_err()
                }
            });
            if binding.value != self.value {
                binding.pending_sync = true;
                binding.value = self.value.clone();
            }
            if !focused && !change_pending && (binding.pending_sync || invalid_partial) {
                if input_value != self.value {
                    binding.state.update(cx, |input, cx| {
                        input.set_value(self.value.clone(), window, cx)
                    });
                    // Programmatic set_value is silent (it emits no Change).
                    binding.last_input = self.value.clone();
                }
                binding.pending_sync = false;
            }
            binding.state.clone()
        });
        if self
            .requested_focus
            .as_ref()
            .is_some_and(|focus| focus.is_focused(window))
        {
            state.focus_handle(cx).focus(window, cx);
        }
        let inspector = self.compact || self.id.starts_with("designer-");
        let selector = self.id.clone();
        let probe_id = self.id.clone();
        let suffix = self.suffix;
        div()
            .debug_selector(move || selector.to_string())
            .w_full()
            .min_w_0()
            .when(crate::e2e::enabled(), |d| {
                #[cfg(debug_assertions)]
                {
                    d.relative().child(crate::kit_e2e::bounds_probe(probe_id))
                }
                #[cfg(not(debug_assertions))]
                {
                    let _ = probe_id;
                    d
                }
            })
            .child(if rules.is_some() {
                inspector_number(&state, suffix, window, cx)
            } else {
                Input::new(&state)
                    .small()
                    .w_full()
                    .when_some(suffix, |control, unit| control.suffix(unit_suffix(unit)))
                    .when(inspector, |control| {
                        control
                            .h(px(28.))
                            .bg(crate::window_effects::surface(pal().surface_2))
                            .rounded(px(RADIUS_CONTROL))
                            .border_color(rgb(field_edge(
                                state.focus_handle(cx).is_focused(window),
                            )))
                    })
                    .into_any_element()
            })
    }
}

/// Only presentation changes: Kit's base spinbutton retains stepping, masks,
/// keyboard actions, accessibility and input focus ownership.
/// Inspector field edge: invisible at rest, `border_strong` while editing with
/// the pointer, the amber focus colour only when focus arrived by keyboard.
fn field_edge(focused: bool) -> u32 {
    match (focused, keyboard_mode()) {
        // Light surfaces are close in value; a hairline keeps fields readable.
        (false, _) if crate::shell_theme::is_light() => pal().border,
        (false, _) => pal().surface_2,
        (true, true) => ACCENT,
        (true, false) => pal().border_strong,
    }
}

/// Faint 12px unit text inside a field's trailing edge.
fn unit_suffix(unit: SharedString) -> Div {
    div()
        .flex_shrink_0()
        .pl(px(4.))
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(rgb(pal().text_3))
        .child(unit)
}

fn inspector_number(
    state: &Entity<InputState>,
    suffix: Option<SharedString>,
    window: &Window,
    cx: &App,
) -> AnyElement {
    use gpui_component::ThemeStyled as _;
    let focused = state.focus_handle(cx).is_focused(window);
    let step = |button: gpui_base::Button, up: bool| {
        button
            .w(px(18.))
            .min_h_0()
            .flex_1()
            .p_0()
            .text_color(rgb(pal().text_3))
            .hover(|s| s.bg(crate::window_effects::surface(pal().surface_3)).text_color(rgb(pal().text_1)))
            .active(|s| s.bg(crate::window_effects::surface(pal().surface_0)))
            .accessibility_label(if up {
                "Increase value"
            } else {
                "Decrease value"
            })
            .child(
                gpui_component::Icon::new(if up {
                    gpui_component::IconName::ChevronUp
                } else {
                    gpui_component::IconName::ChevronDown
                })
                .size(px(10.)),
            )
    };
    div()
        .h(px(28.))
        .w_full()
        .min_w_0()
        .rounded(px(RADIUS_CONTROL))
        .bg(crate::window_effects::surface(pal().surface_2))
        .border_1()
        .border_color(rgb(field_edge(focused)))
        .when(focused && keyboard_mode(), |d| d.focus_ring_style(window, cx))
        .child(
            gpui_base::NumberInput::new(state)
                .size_full()
                .controls_right()
                .input(
                    Input::new(state)
                        .small()
                        .appearance(false)
                        .h_full()
                        .w_full()
                        .px(px(8.))
                        .text_align(TextAlign::Left)
                        .when_some(suffix, |input, unit| input.suffix(unit_suffix(unit))),
                )
                .increment_button(move |button| step(button, true))
                .decrement_button(move |button| step(button, false)),
        )
        .into_any_element()
}

/// Keep existing action/persistence bindings while the text editor is Kit Input.
/// The Bezel entity is only a value/focus bridge; it is no longer rendered.
#[derive(IntoElement)]
pub struct BoundText {
    field: Entity<bezel::ui::input::TextField>,
    placeholder: &'static str,
}
pub fn text_field(
    field: &Entity<bezel::ui::input::TextField>,
    placeholder: &'static str,
) -> BoundText {
    BoundText {
        field: field.clone(),
        placeholder,
    }
}
impl RenderOnce for BoundText {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let value = self.field.read(cx).content().to_string();
        let focus = self.field.focus_handle(cx);
        let id = format!("kit-text-{}", self.field.entity_id());
        let field = self.field;
        let mut input = ValueInput::new(id, value, self.placeholder, move |value, _, cx| {
            if field.read(cx).content().as_ref() != value {
                field.update(cx, |field, cx| field.set_content(value.to_string(), cx));
            }
        });
        input.requested_focus = Some(focus);
        input
    }
}

pub fn init(cx: &mut App) {
    gpui_component::init(cx);
    gpui_component::Theme::update(cx, |theme| {
        theme.font_family = FONT.into();
        theme.font_size = px(13.);
        theme.radius = px(RADIUS_CONTROL);
    });
    sync_theme(cx);
}

/// Keep framework widgets (text inputs, menus) on the current shell palette.
/// The palette changes with Settings › Appearance and with the desktop's
/// light/dark and colours, so this runs from the root render and only writes
/// the component theme when the palette actually changed.
pub fn sync_theme(cx: &mut App) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static LAST: AtomicU64 = AtomicU64::new(0);
    let p = pal();
    let light = crate::shell_theme::is_light();
    let mut print = light as u64;
    for color in [p.surface_0, p.surface_1, p.surface_2, p.surface_3, p.text_1, p.text_3, p.border, p.border_strong, p.focus] {
        print = print.wrapping_mul(0x100000001b3).wrapping_add(color as u64 + 1);
    }
    if LAST.swap(print, Ordering::Relaxed) == print {
        return;
    }
    let family = cx.global::<gpui_component::Theme>().font_family.clone();
    gpui_component::Theme::change(
        if light { gpui_component::ThemeMode::Light } else { gpui_component::ThemeMode::Dark },
        None,
        cx,
    );
    gpui_component::Theme::update(cx, |theme| {
        theme.font_family = family;
        theme.font_size = px(13.);
        theme.radius = px(RADIUS_CONTROL);
        theme.colors.background = rgb(p.surface_1).into();
        theme.colors.foreground = rgb(pal().text_1).into();
        theme.colors.popover = rgb(pal().surface_1).into();
        theme.colors.popover_foreground = rgb(pal().text_1).into();
        theme.colors.input = rgb(pal().border_strong).into();
        theme.colors.border = rgb(pal().border_strong).into();
        theme.colors.primary = rgb(ACCENT).into();
        theme.colors.primary_foreground = rgb(ON_PRIMARY).into();
        theme.colors.ring = rgb(p.focus).into();
        // The stock light switch track disappears on Remotif's warm canvas.
        // Both track and thumb retain non-text contrast in either appearance.
        theme.colors.switch = rgb(if light { 0x756a5c } else { p.text_3 }).into();
        theme.colors.switch_thumb = rgb(ON_PRIMARY).into();
        theme.colors.accent = rgb(pal().surface_3).into();
        theme.colors.accent_foreground = rgb(pal().text_1).into();
        theme.colors.secondary = rgb(pal().surface_2).into();
        theme.colors.secondary_foreground = rgb(pal().text_1).into();
        theme.colors.muted = rgb(pal().surface_2).into();
        theme.colors.muted_foreground = rgb(pal().text_3).into();
        // Pressed/selected framework controls use the palette's own pressed fill,
        // never the stock near-black (dark) or mid-grey (light) defaults.
        theme.colors.secondary_hover = rgb(pal().surface_3).into();
        theme.colors.secondary_active = rgb(pal().pressed).into();
        theme.colors.accent_foreground = rgb(pal().text_1).into();
    });
}
