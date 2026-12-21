//! Shared shell controls: one visual and enabled-state contract.
use crate::{chrome, theme::*};
use gpui::{prelude::*, *};
#[derive(Clone, Copy)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
}
/// Upstream Kit's behavioral Button, using the established Remotif geometry.
fn kit_button_base(id: impl Into<ElementId>, label: impl Into<SharedString>) -> gpui_base::Button {
    let label = label.into();
    gpui_base::Button::new(id).flex().items_center().justify_center().gap(px(8.))
        .h(px(32.)).min_h(px(32.)).flex_shrink_0().px(px(12.)).py_0()
        .rounded(px(RADIUS_CONTROL)).border(px(hairline())).border_color(rgb(pal().border))
        .bg(crate::window_effects::surface(pal().surface_3)).text_color(rgb(pal().text_1)).text_size(px(13.)).line_height(px(20.))
        .font_weight(FontWeight::MEDIUM).cursor_pointer().tab_index(0)
        .focus_visible(focus_ring).when(keyboard_mode(), |d| d.focus(focus_ring))
        .when(!label.is_empty(), |d| d.child(label))
}
/// The real Lucide eye shares compact button focus, hover and activation behavior.
pub fn ip_toggle(id: &'static str, privacy: &crate::ip_privacy::IpPrivacy) -> gpui_base::Button {
    let label = privacy.label();
    let glyph = if privacy.revealed {
        bezel::icons::glyph::EyeOff
    } else {
        bezel::icons::glyph::Eye
    };
    control(id, "", ButtonKind::Ghost, true)
        .role(Role::Button)
        .aria_label(label)
        .debug_selector(move || id.into())
        .w(px(28.))
        .h(px(28.))
        .min_h(px(28.))
        .p_0()
        .rounded(px(6.))
        .child(
            bezel::icons::icon(glyph)
                .size(px(16.))
                .text_color(control_ink(id.into(), pal().text_2, pal().text_1)),
        )
        .tooltip(move |_, cx| chrome::Tooltip::view(label, None, cx))
        .on_click(trigger(crate::actions::ToggleIp))
}
pub fn control(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    enabled: bool,
) -> gpui_base::Button {
    let id = id.into();
    let label = label.into();
    // Every control is addressable by its stable id for E2E and accessibility
    // diagnostics. Callers may chain their own selector to override this one.
    let selector = id.to_string();
    // Text actions need a visible button surface. Empty-label list rows and
    // icon controls keep their own row/icon affordance.
    let kind = if matches!(kind, ButtonKind::Ghost) && !label.is_empty() {
        ButtonKind::Secondary
    } else {
        kind
    };
    // A disabled primary is graphite, not dimmed amber: the tally colour only
    // ever marks something you can press now (design.md).
    let (fill, ink, border) = match kind {
        ButtonKind::Primary if !enabled => (pal().surface_3, pal().text_3, pal().border),
        ButtonKind::Primary => (ACCENT, ON_PRIMARY, ACCENT),
        ButtonKind::Secondary => (pal().surface_3, pal().text_1, pal().border),
        ButtonKind::Ghost => (pal().surface_1, pal().text_2, pal().surface_1),
    };
    let rest = if matches!(kind, ButtonKind::Ghost) {
        alpha(pal().surface_1, 0.)
    } else {
        rgb(fill).into()
    };
    let hover = rgb(match kind {
        ButtonKind::Primary => ACCENT_HOVER,
        ButtonKind::Ghost => pal().surface_3,
        _ => pal().border,
    })
    .into();
    animate_control(
        kit_button_base(id.clone(), label)
            .debug_selector(move || selector.clone().into())
            .disabled(!enabled)
            .text_color(rgb(ink))
            .border_color(if matches!(kind, ButtonKind::Ghost) {
                alpha(border, 0.)
            } else {
                rgb(border).into()
            })
            .when(enabled, |d| {
                d.hover(move |s| {
                    s.text_color(rgb(if matches!(kind, ButtonKind::Primary) {
                        ON_PRIMARY
                    } else {
                        pal().text_1
                    }))
                })
            })
            .when(matches!(kind, ButtonKind::Ghost), |d| {
                d.focus_visible(|s| focus_ring(s.bg(crate::window_effects::surface(pal().surface_1))))
                    .when(keyboard_mode(), |d| {
                        d.focus(|s| focus_ring(s.bg(crate::window_effects::surface(pal().surface_1))))
                    })
            })
            .when(!enabled, |d| {
                d.opacity(if matches!(kind, ButtonKind::Primary) {
                    0.8
                } else {
                    0.4
                })
                .cursor_default()
                .tab_stop(false)
            }),
        motion_key(id),
        [rest, hover, rgb(fill).into()],
        enabled,
        false,
        true,
    )
}
pub fn action<A: Action + Clone + 'static>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    enabled: bool,
    action: A,
) -> gpui_base::Button {
    control(id, label, kind, enabled).on_click(move |_, w, cx| {
        if enabled {
            w.dispatch_action(Box::new(action.clone()), cx);
        }
    })
}
/// The surrounding row owns its click action and tab stop; the Kit switch
/// remains controlled and can also receive an explicit on_change handler.
pub fn switch(id: ElementId, on: bool, enabled: bool) -> gpui_component::switch::Switch {
    use gpui_component::{Disableable as _, Sizable as _};
    gpui_component::switch::Switch::new(id)
        .checked(on)
        .disabled(!enabled)
        .small()
        .tab_stop(false)
        .color(rgb(ACCENT))
}
pub fn chip(label: impl Into<SharedString>, warning: bool) -> Div {
    div()
        .h(px(20.))
        .px(px(8.))
        .rounded(px(6.))
        .flex_shrink_0()
        .text_size(px(11.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(if warning { ACCENT } else { pal().text_3 }))
        .bg(if warning {
            alpha(ACCENT, 0.12)
        } else {
            rgb(pal().surface_2).into()
        })
        .child(label.into())
}
/// One segment of a segmented control (place inside [`crate::ui::segment_track`]
/// or an existing 2px-inset track). Selected: amber tint, 1px focus-color
/// border, `text_1` medium. Unselected: transparent, `text_2`.
pub fn segment(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
) -> gpui_base::Button {
    let id = id.into();
    let label = label.into();
    let (rest, hover): (Hsla, Hsla) = if selected {
        (rgb(pal().amber_tint).into(), rgb(pal().amber_tint).into())
    } else {
        (alpha(pal().surface_2, 0.), rgb(pal().surface_2).into())
    };
    animate_control(
        kit_button_base(id.clone(), label.clone())
            .role(Role::RadioButton)
            .accessibility_label(label)
            .selected(selected)
            .aria_selected(selected)
            .flex_1()
            .min_w_0()
            .self_center()
            .h(px(SEGMENT_H))
            .min_h(px(SEGMENT_H))
            .px(px(8.))
            .rounded(px(RADIUS_CONTROL))
            .border_color(if selected {
                rgb(pal().focus).into()
            } else {
                alpha(pal().border, 0.)
            })
            .text_color(rgb(if selected { pal().text_1 } else { pal().text_2 }))
            .font_weight(if selected {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            })
            .hover(|s| s.text_color(rgb(pal().text_1))),
        motion_key(id),
        [rest, hover, rgb(pal().surface_3).into()],
        true,
        false,
        true,
    )
}
#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// One tab: 28px, 10px padding, 13/500. Selected: `surface_3` fill, `text_1`
/// and a 1px `border_strong` edge; unselected: transparent `text_2` with a
/// `surface_2` hover. Never amber. Put tabs in a [`tab_bar`].
pub fn tab(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
) -> gpui_base::Button {
    let id = id.into();
    let label = label.into();
    let selector = id.to_string();
    let (rest, hover): (Hsla, Hsla) = if selected {
        (rgb(pal().surface_3).into(), rgb(pal().surface_3).into())
    } else {
        (alpha(pal().surface_2, 0.), rgb(pal().surface_2).into())
    };
    animate_control(
        kit_button_base(id.clone(), label.clone())
            .debug_selector(move || selector.clone().into())
            .role(Role::Tab)
            .accessibility_label(label)
            .selected(selected)
            .aria_selected(selected)
            .h(px(TAB_H))
            .min_h(px(TAB_H))
            .px(px(10.))
            .border_color(if selected {
                rgb(pal().border_strong).into()
            } else {
                alpha(pal().border, 0.)
            })
            .text_color(rgb(if selected { pal().text_1 } else { pal().text_2 }))
            .hover(|s| s.text_color(rgb(pal().text_1))),
        motion_key(id),
        [rest, hover, rgb(pal().surface_3).into()],
        true,
        false,
        true,
    )
}
#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// A row of [`tab`]s with 2px gaps. Every tab is a tab stop; Left/Right move
/// focus between neighbours, and Enter/Space activates the focused tab.
pub fn tab_bar(tabs: impl IntoIterator<Item = gpui_base::Button>) -> Div {
    div()
        .flex_shrink_0()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(2.))
        .children(tabs.into_iter().map(|tab| {
            tab.on_key_down(|event, window, cx| match event.keystroke.key.as_str() {
                "left" => {
                    input_mode(true);
                    window.focus_prev(cx);
                    cx.stop_propagation();
                }
                "right" => {
                    input_mode(true);
                    window.focus_next(cx);
                    cx.stop_propagation();
                }
                _ => {}
            })
        }))
}
#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// 28px toolbar icon button with a verb tooltip ("Snap to grid"). `selected`
/// marks a toggled tool with the `surface_3` fill and primary ink.
pub fn toolbar_button(
    id: impl Into<ElementId>,
    glyph: &'static [u8],
    tooltip: &'static str,
    selected: bool,
) -> gpui_base::Button {
    let id = id.into();
    let selector = id.to_string();
    control(id.clone(), "", ButtonKind::Ghost, true)
        .debug_selector(move || selector.clone().into())
        .accessibility_label(tooltip)
        .selected(selected)
        .w(px(CONTROL_H_COMPACT))
        .h(px(CONTROL_H_COMPACT))
        .min_h(px(CONTROL_H_COMPACT))
        .p_0()
        .border_0()
        .when(selected, |d| d.bg(crate::window_effects::surface(pal().surface_3)))
        .child(
            bezel::icons::icon(glyph)
                .size(px(ICON))
                .flex_shrink_0()
                .text_color(if selected {
                    rgb(pal().text_1).into()
                } else {
                    control_ink(id, pal().text_2, pal().text_1)
                }),
        )
        .tooltip_show_delay(std::time::Duration::from_millis(500))
        .tooltip(move |_, cx| chrome::Tooltip::view(tooltip, None, cx))
}
#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// Numeric field with Kit stepping and a unit suffix ("px", "ms", "%"). The
/// caller renders the label with `ui::field_label` (or `ui::form_field`).
pub fn stepper(
    id: impl Into<SharedString>,
    value: impl Into<String>,
    unit: &'static str,
    rules: crate::kit_controls::NumberRules,
    on_change: impl Fn(&str, &mut Window, &mut App) + 'static,
) -> crate::kit_controls::ValueInput {
    crate::kit_controls::ValueInput::new(id, value.into(), "", on_change)
        .number(rules)
        .suffix(unit)
}
#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// A labelled on/off switch row: the whole 32px row is the click target and
/// one tab stop; Space or Enter toggles. `on_change` receives the new state.
pub fn toggle(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    enabled: bool,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> gpui_base::Button {
    let id = id.into();
    let label = label.into();
    let selector = id.to_string();
    let on_change = std::rc::Rc::new(on_change);
    let from_switch = on_change.clone();
    gpui_base::Button::new(id.clone())
        .debug_selector(move || selector.clone().into())
        .role(Role::Switch)
        .accessibility_label(label.clone())
        .selected(on)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .disabled(!enabled)
        .w_full()
        .min_w_0()
        .h(px(CONTROL_H))
        .min_h(px(CONTROL_H))
        .px(px(4.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .rounded(px(RADIUS_CONTROL))
        .tab_index(0)
        .focus_visible(focus_ring)
        .when(keyboard_mode(), |d| d.focus(focus_ring))
        .when(enabled, |d| {
            d.cursor_pointer().hover(|s| s.bg(crate::window_effects::surface(pal().surface_2)))
        })
        .when(!enabled, |d| d.opacity(0.4).cursor_default().tab_stop(false))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(rgb(pal().text_1))
                .child(label.clone()),
        )
        .child(
            switch(
                ElementId::Name(format!("{id}-switch").into()),
                on,
                enabled,
            )
            .accessibility_label(label)
            .on_change(move |value, window, cx| {
                cx.stop_propagation();
                if enabled {
                    from_switch(*value, window, cx);
                }
            }),
        )
        .on_click(move |_, window, cx| {
            if enabled {
                on_change(!on, window, cx);
            }
        })
}
pub const CLOSE:&[u8]=br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round"><path d="m6 6 12 12M6 18 18 6"/></svg>"#;
pub const BACK:&[u8]=br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="m15 6-6 6 6 6"/></svg>"#;
pub const FORWARD:&[u8]=br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="m9 6 6 6-6 6"/></svg>"#;
pub const COMPARE:&[u8]=br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M8 4v16M16 4v16M4 9l-3 3 3 3m16-6 3 3-3 3"/></svg>"#;
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: &[u8],
    label: &'static str,
    hint: &'static str,
) -> gpui_base::Button {
    let id = id.into();
    control(id.clone(), "", ButtonKind::Ghost, true)
        .w(px(28.))
        .h(px(28.))
        .min_h(px(28.))
        .p_0()
        .rounded(px(6.))
        .child(chrome::line_icon(icon).text_color(control_ink(id, pal().text_2, pal().text_1)))
        .tooltip(move |_, cx| chrome::Tooltip::view(label, Some(hint.into()), cx))
}
pub fn category_link(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    enabled: bool,
    focus: &FocusHandle,
) -> gpui_base::Button {
    control(id, "", ButtonKind::Ghost, enabled)
        .track_focus(&focus.clone().tab_stop(enabled))
        .h(px(56.))
        .min_h(px(56.))
        .flex_shrink_0()
        .px(px(4.))
        .justify_between()
        .child(
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(pal().text_1))
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(rgb(pal().text_2))
                        .child(detail.into()),
                ),
        )
        .child(chrome::line_icon(FORWARD))
        .on_key_down(|event, w, cx| {
            if event.keystroke.key == "down" {
                w.focus_next(cx);
                cx.stop_propagation();
            } else if event.keystroke.key == "up" {
                w.focus_prev(cx);
                cx.stop_propagation();
            }
        })
}
pub fn option_row<A: Action + Clone + 'static>(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    on: bool,
    enabled: bool,
    status: (bool, bool),
    focus: &FocusHandle,
    action: A,
) -> gpui_base::Button {
    let id = id.into();
    let key = motion_key(id.clone());
    let (warning, already_off) = status;
    let title = title.into();
    let description = description.into();
    let tip = format!("{} · {}", title, description);
    animate_control(
        gpui_base::Button::new(id.clone()).disabled(!enabled)
            .track_focus(&focus.clone().tab_stop(enabled))
            .h(px(56.))
            .min_h(px(56.))
            .flex_shrink_0()
            .px(px(4.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .when(enabled, |d| d.cursor_pointer())
            .focus_visible(focus_ring)
            .when(keyboard_mode(), |d| d.focus(focus_ring))
            .when(!enabled, |d| {
                d.opacity(0.4).cursor_default().tab_stop(false)
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(rgb(pal().text_2))
                            .truncate()
                            .child(description),
                    ),
            )
            .when(warning, |d| d.child(chip("Ask first", true)))
            .when(already_off, |d| d.child(chip("Already off", false)))
            .child(switch(id, on, enabled).accessibility_label(title.clone()).on_change({
                let action = action.clone();
                move |_, window, cx| {
                    cx.stop_propagation();
                    if enabled { window.dispatch_action(Box::new(action.clone()), cx); }
                }
            }))
            .on_click(move |_, window, cx| {
                if enabled { window.dispatch_action(Box::new(action.clone()), cx); }
            })
            .tooltip(move |_, cx| chrome::Tooltip::view(tip.clone(), None, cx))
            .on_key_down(|event, w, cx| {
                if event.keystroke.key == "down" {
                    w.focus_next(cx);
                    cx.stop_propagation();
                } else if event.keystroke.key == "up" {
                    w.focus_prev(cx);
                    cx.stop_propagation();
                }
            }),
        key,
        [
            rgb(pal().surface_1).into(),
            rgb(pal().surface_2).into(),
            rgb(pal().surface_0).into(),
        ],
        enabled,
        false,
        false,
    )
}

/// Thin overlay scrollbar; scroll geometry comes from GPUI, never the item count.
pub fn scrollbar(handle: &ScrollHandle, group: &'static str) -> Div {
    let handle = handle.clone();
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(px(10.))
        .invisible()
        .group_hover(group, |s| s.visible())
        .child(
            canvas(
                |bounds, _, _| bounds,
                move |_, bounds, window, _| {
                    let max = f32::from(handle.max_offset().y);
                    let viewport = f32::from(handle.bounds().size.height);
                    if max > 0. && viewport > 0. {
                        let height = (viewport * viewport / (viewport + max)).max(24.);
                        let offset = -f32::from(handle.offset().y);
                        let y = (offset / max * (viewport - height)).clamp(0., viewport - height);
                        window.paint_quad(fill(
                            Bounds::new(
                                point(bounds.origin.x + px(2.), bounds.origin.y + px(y)),
                                size(px(6.), px(height)),
                            ),
                            rgb(pal().border_strong),
                        ));
                    }
                },
            )
            .size_full(),
        )
}

/// Mini shell mock for one preset: caption, sidebar, canvas, raised panel and the
/// amber accent. Painted from that preset's own tokens, never the active palette,
/// so every option previews itself.
pub fn theme_swatch(palette: &crate::shell_theme::Palette, selected: bool) -> Div {
    let bar = |color: u32, width: f32| {
        div()
            .h(px(5.))
            .w(px(width))
            .flex_shrink_0()
            .rounded(px(2.))
            .bg(rgb(color))
    };
    div()
        .w_full()
        .h(px(56.))
        .flex_shrink_0()
        .overflow_hidden()
        .rounded(px(RADIUS_CONTROL))
        .border(px(hairline()))
        .border_color(rgb(if selected { ACCENT } else { palette.border }))
        .bg(rgb(palette.surface_0))
        .flex()
        .flex_col()
        // Caption: brand mark plus a secondary control.
        .child(
            div()
                .h(px(13.))
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(5.))
                .child(div().size(px(6.)).flex_shrink_0().rounded_full().bg(rgb(ACCENT)))
                .child(bar(palette.surface_3, 22.)),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                // Sidebar: one selected row in the amber tint, two plain rows.
                .child(
                    div()
                        .w(px(40.))
                        .h_full()
                        .p(px(5.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(bar(palette.amber_tint, 30.))
                        .child(bar(palette.surface_2, 30.))
                        .child(bar(palette.surface_2, 30.)),
                )
                .child(div().w(px(hairline())).h_full().bg(rgb(palette.border)))
                // Canvas inset with a raised panel and a hover row.
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .p(px(5.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .bg(rgb(palette.canvas))
                        .child(
                            div()
                                .flex_1()
                                .w_full()
                                .min_h_0()
                                .p(px(4.))
                                .rounded(px(3.))
                                .border(px(hairline()))
                                .border_color(rgb(palette.border))
                                .bg(rgb(palette.surface_1))
                                .child(bar(palette.surface_3, 26.)),
                        )
                        .child(bar(palette.surface_2, 34.)),
                ),
        )
}

/// One selectable shell theme: its own mini mock, name and one-line description,
/// with the current choice marked. Clicking applies immediately.
pub fn theme_option(
    index: usize,
    preset: &'static crate::shell_theme::Preset,
    selected: bool,
) -> gpui_base::Button {
    let id: ElementId = SharedString::from(format!("theme-{}", preset.id)).into();
    let key = motion_key(id.clone());
    animate_control(
        gpui_base::Button::new(id.clone())
            .debug_selector(move || format!("theme-{}", preset.id))
            .role(Role::RadioButton)
            .aria_label(preset.name)
            .flex()
            .flex_col()
            .items_stretch()
            .justify_start()
            .w_full()
            .min_w_0()
            .p(px(8.))
            .gap(px(8.))
            .rounded(px(RADIUS))
            .border(px(hairline()))
            .border_color(rgb(if selected { ACCENT } else { pal().border }))
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(focus_ring)
            .when(keyboard_mode(), |d| d.focus(focus_ring))
            .child(theme_swatch(&preset.palette, selected))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(pal().text_1))
                            .child(preset.name),
                    )
                    .when(selected, |d| {
                        d.child(
                            bezel::icons::icon(bezel::icons::glyph::Check)
                                .size(px(14.))
                                .flex_shrink_0()
                                .text_color(rgb(ACCENT)),
                        )
                    }),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(px(11.))
                    .line_height(px(15.))
                    .text_color(rgb(pal().text_3))
                    .child(preset.blurb),
            ),
        key,
        [
            rgb(if selected {
                pal().amber_tint
            } else {
                pal().surface_1
            })
            .into(),
            rgb(pal().surface_2).into(),
            rgb(pal().surface_3).into(),
        ],
        true,
        false,
        true,
    )
    .on_click(move |_, window, cx| {
        window.dispatch_action(Box::new(crate::actions::SetShellTheme { index }), cx)
    })
}
