//! The Designer's inspector: widget geometry, style and spec-typed props;
//! typography, colors, background and sources, motion, layers and the design's
//! own details. Every control edits the open document through `Editor`.
use super::*;
#[path = "designer_sound_ui.rs"]
mod designer_sound_ui;
#[path = "designer_hardware_ui.rs"]
mod designer_hardware_ui;
#[path = "designer_radar_ui.rs"]
mod designer_radar_ui;
use crate::designer::{ClearWidgetLocation, CopyWidgetLocation};
use crate::{
    components::{self as c, ButtonKind as Kind},
    designer::Tab,
    designer_canvas as dc,
    designer_model::{self as m, Editor, Kind as PropKind, MotionScope, Rect},
};
use bezel::icons::glyph;
use gpui_base::slider::{Slider, SliderEvent, SliderIndicator, SliderState, SliderThumb, SliderTrack};
use serde_json::{Value, json};
use std::rc::Rc;

type Pick = Rc<dyn Fn(&mut TvApp, &str, &mut Context<TvApp>)>;
fn pick(f: impl Fn(&mut TvApp, &str, &mut Context<TvApp>) + 'static) -> Pick {
    Rc::new(f)
}
fn ed(app: &mut TvApp) -> Option<&mut Editor> {
    app.designer.editor.as_mut()
}
fn num(text: &str) -> Option<Value> {
    let t = text.trim();
    if let Ok(i) = t.parse::<i64>() {
        return Some(json!(i));
    }
    t.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| json!(v))
}
fn list(text: &str) -> Value {
    Value::Array(
        text.split([',', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| Value::String(s.into()))
            .collect(),
    )
}
fn list_text(v: &Value) -> String {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}
fn num_text(v: &Value) -> String {
    match v {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        _ => String::new(),
    }
}
fn swatch(color: Hsla, size: f32) -> Div {
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded(px(4.))
        .border(px(hairline()))
        .border_color(alpha(WHITE, 0.2))
        .bg(linear_gradient(
            135.,
            linear_color_stop(rgb(0x3a3a3a), 0.5),
            linear_color_stop(rgb(0x6a6a6a), 0.5),
        ))
        .child(div().size_full().rounded(px(4.)).bg(color))
}
/// Sentence-case label above its control (WP1 `form_field`).
fn label_row(label: impl Into<SharedString>, control: impl IntoElement) -> Div {
    ui::form_field(label, control).min_w_0()
}
/// Unit suffix for a numeric property key ("px", "ms", "s", "°", or none).
fn number_unit(key: &str) -> &'static str {
    let name = key.rsplit(':').next().unwrap_or(key);
    if key.contains(":rect:") {
        return "px";
    }
    match name {
        "durationMs" | "staggerMs" | "delayMs" => "ms",
        "intervalSeconds" | "rotateSeconds" => "s",
        "angle" | "rotation" => "°",
        "size" | "padding" | "borderWidth" | "blur" | "iconSize" | "spacing" | "thickness"
        | "artworkSize" | "trail" | "footerRuleInset" | "titleSize" | "captionSize"
        | "iconOffsetX" | "iconOffsetY" | "titleOffsetX" | "titleOffsetY" | "captionOffsetX"
        | "captionOffsetY" | "footerRuleThickness" | "reflectionGap" => "px",
        _ => "",
    }
}
fn pair_field(label: &str, control: impl IntoElement) -> Div {
    ui::form_field(label.to_string(), control).min_w_0()
}
fn section_title(title: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(pal().text_1))
        .child(title.into())
}
fn section(title: &str) -> Div {
    div()
        .pt(px(8.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(ui::section(title.to_string()))
}

impl TvApp {
    pub(crate) fn designer_inspector(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.designer.editing || self.designer.editor.is_none() {
            return self.designer_gallery_inspector(cx);
        }
        let tab = self.designer.tab;
        let app = cx.entity().downgrade();
        let section_picker = crate::kit_controls::ChoiceControl::new(
            "designer-inspector-section",
            tab.label(),
            Tab::ALL
                .into_iter()
                .map(|section| {
                    crate::kit_controls::Choice::new(
                        section.label(),
                        if section == Tab::Type {
                            "Typography"
                        } else {
                            section.label()
                        },
                    )
                })
                .collect(),
            move |value, _, cx| {
                let _ = app.update(cx, |this, cx| {
                    if let Some(section) = Tab::ALL
                        .into_iter()
                        .find(|section| section.label() == value)
                    {
                        this.designer.tab = section;
                        this.designer.picker = None;
                        cx.notify();
                    }
                });
            },
        );
        let context = if self.designer.editor.as_ref().unwrap().surface == "home" {
            "Home"
        } else {
            "Screensaver"
        };
        let header = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section_title("Inspector"))
                    .child(ui::meta(context)),
            )
            .child(section_picker);
        let body = match tab {
            Tab::Widget => self.designer_widget_tab(window, cx),
            Tab::Layers => self.designer_layers_tab(cx),
            Tab::Type => self.designer_type_tab(window, cx),
            Tab::Colors => self.designer_colors_tab(window, cx),
            Tab::Scene => self.designer_scene_tab(window, cx),
            Tab::Motion => self.designer_motion_tab(window, cx),
            Tab::Design => self.designer_design_tab(window, cx),
        };
        // The shell's inspector scroller already insets 16 px, so only the
        // panel_body rhythm (16 px between children) is taken here.
        ui::panel_body()
            .p_0()
            .debug_selector(|| "designer-inspector".into())
            .child(header)
            .child(ui::divider())
            .child(body)
            .into_any_element()
    }

    fn designer_gallery_inspector(&mut self, _cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(ui::section("Designer"))
            .child(ui::heading("Make the whole launcher yours"))
            .child(ui::body("Start from a Remotif design, move and resize widgets, change fonts, colors, backgrounds and motion, then apply it to your TV. Your previous Home is saved first, so Undo is exact."))
            .child(ui::meta("Designs need Remotif Home 5 on the TV. Classic Home brings back your v4 layout unchanged."))
            .child(ui::divider())
            .child(ui::section("Keyboard"))
            .children([("Arrows", "Nudge · Shift ×10"), ("Ctrl+D", "Duplicate"), ("Delete", "Remove widget"), ("Ctrl+Z", "Undo · Shift to redo"), ("Ctrl+S", "Save"), ("Esc", "Deselect")].map(|(k, v)| {
                div().flex().items_center().justify_between().child(ui::meta(v)).child(ui::badge(k, ui::Tone::Neutral))
            }))
            .into_any_element()
    }

    // ---------------------------------------------------------------- controls

    fn designer_text(
        &mut self,
        key: String,
        value: String,
        placeholder: &'static str,
        _window: &Window,
        cx: &mut Context<Self>,
        apply: impl Fn(&mut TvApp, &str, &mut Context<TvApp>) + 'static,
    ) -> AnyElement {
        let app = cx.entity().downgrade();
        crate::kit_controls::ValueInput::new(
            format!("designer-field-{key}"),
            value,
            placeholder,
            move |value, _, cx| {
                let _ = app.update(cx, |this, cx| {
                    apply(this, value, cx);
                    cx.notify();
                });
            },
        )
        .into_any_element()
    }

    fn designer_typed(
        &mut self,
        numeric: bool,
        key: String,
        value: String,
        placeholder: &'static str,
        window: &Window,
        cx: &mut Context<Self>,
        apply: impl Fn(&mut TvApp, &str, &mut Context<TvApp>) + 'static,
    ) -> AnyElement {
        if numeric {
            self.designer_number(key, value, placeholder, window, cx, apply)
        } else {
            self.designer_text(key, value, placeholder, window, cx, apply)
        }
    }

    fn designer_number(
        &mut self,
        key: String,
        value: String,
        _placeholder: &'static str,
        _window: &Window,
        cx: &mut Context<Self>,
        apply: impl Fn(&mut TvApp, &str, &mut Context<TvApp>) + 'static,
    ) -> AnyElement {
        let rules = crate::kit_controls::number_rules(&key);
        let unit = number_unit(&key);
        let app = cx.entity().downgrade();
        c::stepper(
            format!("designer-field-{key}"),
            value,
            unit,
            rules,
            move |value, _, cx| {
                // Keep incomplete input visible without writing it to the document.
                if rules.accepts_value(value) {
                    let _ = app.update(cx, |this, cx| {
                        apply(this, value, cx);
                        cx.notify();
                    });
                }
            },
        )
        .into_any_element()
    }

    /// A choice: segmented for a few short options, otherwise an anchored, searchable Kit Select.
    fn designer_choice(
        &mut self,
        key: &str,
        current: &str,
        options: Vec<(String, String)>,
        cx: &mut Context<Self>,
        on_pick: Pick,
    ) -> AnyElement {
        let short = options.len() <= 3 && options.iter().map(|o| o.1.len()).sum::<usize>() <= 26;
        if short {
            let selected = options
                .iter()
                .position(|(value, _)| value == current)
                .unwrap_or(0);
            let app = cx.entity().downgrade();
            return c::tab_bar(options.iter().enumerate().map(|(index, (value, label))| {
                let app = app.clone();
                let on_pick = on_pick.clone();
                let value = value.clone();
                c::tab(
                    SharedString::from(format!("designer-choice-{key}-{index}")),
                    label.clone(),
                    index == selected,
                )
                .on_click(move |_, _, cx| {
                    let _ = app.update(cx, |this, cx| {
                        on_pick(this, &value, cx);
                        cx.notify();
                    });
                })
            }))
            .into_any_element();
        }
        let app = cx.entity().downgrade();
        crate::kit_controls::ChoiceControl::new(
            format!("designer-pick-{key}"),
            current,
            options
                .into_iter()
                .map(|(value, label)| crate::kit_controls::Choice::new(value, label))
                .collect(),
            move |value, _, cx| {
                let _ = app.update(cx, |this, cx| {
                    on_pick(this, value, cx);
                    cx.notify();
                });
            },
        )
        .into_any_element()
    }

    /// Color token or literal, with swatches for every token.
    fn designer_color(
        &mut self,
        key: &str,
        current: Option<&str>,
        optional: bool,
        _window: &Window,
        cx: &mut Context<Self>,
        on_pick: Pick,
    ) -> AnyElement {
        // Hex or empty values use the shared swatch field; a value that names a
        // colour token keeps the token-aware popover below.
        if current.is_none_or(|v| v.is_empty() || v.starts_with('#')) {
            let tokens = if key.starts_with("token:") {
                Vec::new()
            } else {
                self.designer.editor.as_ref().unwrap().color_tokens()
            };
            let app = cx.entity().downgrade();
            return ui::swatch_field(
                format!("designer-color-{key}"),
                current.unwrap_or_default().to_string(),
                move |value, _, cx| {
                    let _ = app.update(cx, |this, cx| {
                        on_pick(this, value, cx);
                        cx.notify();
                    });
                },
            )
            .tokens(tokens)
            .optional(optional)
            .into_any_element();
        }
        let editor = self.designer.editor.as_ref().unwrap();
        let doc = editor.doc().clone();
        let tokens = if key.starts_with("token:") {
            Vec::new()
        } else {
            editor.color_tokens()
        };
        let open = self.designer.picker.as_deref() == Some(key);
        let shown = current.unwrap_or("none");
        let toggle_key = key.to_string();
        let handle = crate::color_picker::PickerHandle::default();
        let close_handle = handle.clone();
        let app = cx.entity().downgrade();
        let mut el = gpui_component::popover::Popover::new(SharedString::from(format!(
            "designer-color-popover-{key}"
        )))
        .open(open)
        .trigger_style(StyleRefinement::default().w_full())
        .on_open_change(move |open, window, cx| {
            if !open {
                close_handle.finish(window, cx);
            }
            let _ = app.update(cx, |this, cx| {
                this.designer.picker = open.then(|| toggle_key.clone());
                cx.notify();
            });
        })
        .trigger(
            gpui_component::button::Button::new(SharedString::from(format!(
                "designer-color-{key}"
            )))
            .accessibility_label(shown.to_string())
            .w_full()
            .h(px(28.))
            .rounded(px(4.))
            .bg(crate::window_effects::surface(pal().surface_2))
            .border_color(rgb(pal().surface_2))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .child(div().min_w_0().truncate().child(shown.to_string()))
                    .child(swatch(
                        current
                            .map(|v| dc::rgba8(m::resolve_color(&doc, v)))
                            .unwrap_or(alpha(WHITE, 0.)),
                        16.,
                    )),
            ),
        )
        .w(px(280.));
        if open {
            let app = cx.entity().downgrade();
            let gesture_app = app.clone();
            let history_app = app.clone();
            el = el.child(
                div()
                    .id(SharedString::from(format!("designer-color-content-{key}")))
                    .max_h(px(500.))
                    .overflow_y_scroll()
                    .rounded(px(4.))
                    .bg(crate::window_effects::surface(pal().surface_0))
                    .border_1()
                    .border_color(rgb(pal().border))
                    .child(crate::color_picker::ColorEditor {
                        handle,
                        id: key.to_string(),
                        value: current.unwrap_or_default().to_string(),
                        resolved: current
                            .map(|v| m::resolve_color(&doc, v))
                            .unwrap_or([255, 255, 255, 0]),
                        tokens,
                        optional,
                        on_change: Rc::new(move |value, _, cx| {
                            let _ = app.update(cx, |this, cx| {
                                on_pick(this, value, cx);
                                cx.notify();
                            });
                        }),
                        history: Rc::new(move |redo, _, cx| {
                            let _ = history_app.update(cx, |this, cx| {
                                if let Some(editor) = ed(this) {
                                    if redo {
                                        editor.redo();
                                    } else {
                                        editor.undo();
                                    }
                                }
                                cx.notify();
                            });
                        }),
                        gesture: Rc::new(move |begin, _, cx| {
                            let _ = gesture_app.update(cx, |this, cx| {
                                if let Some(editor) = ed(this) {
                                    if begin {
                                        editor.begin_gesture();
                                    } else {
                                        editor.end_gesture();
                                    }
                                }
                                cx.notify();
                            });
                        }),
                    }),
            );
        }
        el.into_any_element()
    }

    fn designer_switch(
        &self,
        id: String,
        label: &str,
        on: bool,
        cx: &mut Context<Self>,
        toggle: impl Fn(&mut TvApp, &mut Context<TvApp>) + 'static,
    ) -> AnyElement {
        let app = cx.entity().downgrade();
        c::toggle(SharedString::from(id), label.to_string(), on, true, move |_, _, cx| {
            let _ = app.update(cx, |this, cx| {
                toggle(this, cx);
                cx.notify();
            });
        })
        .into_any_element()
    }

    fn font_options(&self) -> Vec<(String, String)> {
        let editor = self.designer.editor.as_ref().unwrap();
        editor
            .font_tokens()
            .into_iter()
            .map(|t| {
                let f = m::font(editor.doc(), &t);
                (
                    t.clone(),
                    format!("{t} · {} {} {}", f.family, f.weight as i32, f.size as i32),
                )
            })
            .collect()
    }
    fn source_options(&self) -> Vec<(String, String)> {
        let editor = self.designer.editor.as_ref().unwrap();
        editor
            .sources()
            .iter()
            .filter_map(|s| {
                let id = s["id"].as_str()?;
                Some((
                    id.to_string(),
                    format!("{id} · {}", s["type"].as_str().unwrap_or("?")),
                ))
            })
            .collect()
    }

    /// The live Home dock stored on the TV, if any (`remotif_home.dock`).
    fn tv_dock(&self) -> Option<Vec<String>> {
        let home = self.connected_data.home.lock().unwrap();
        let value = home.as_ref()?.as_ref().ok()?;
        value["layout"]["dock"].as_array().map(|apps| {
            apps.iter()
                .filter_map(|app| app.as_str().map(String::from))
                .collect()
        })
    }

    /// The live Home weather object, if the TV has one stored.
    fn tv_weather(&self) -> Option<(String, f64, f64, String, bool)> {
        let home = self.connected_data.home.lock().unwrap();
        let value = home.as_ref()?.as_ref().ok()?;
        let weather = &value["layout"]["weather"];
        let latitude = weather["latitude"].as_f64()?;
        let longitude = weather["longitude"].as_f64()?;
        if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
            return None;
        }
        Some((
            weather["place"].as_str().unwrap_or("").to_string(),
            latitude,
            longitude,
            weather["units"].as_str().unwrap_or("celsius").to_string(),
            weather["enabled"].as_bool() == Some(true),
        ))
    }

    // ---------------------------------------------------------------- app picker

    /// Include/exclude the selected TV's launchable apps, with a live count and dock order.
    fn designer_apps_section(
        &mut self,
        w: &Value,
        app_list: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use crate::designer_apps;
        let id = w["id"].as_str().unwrap_or("").to_string();
        let props = &w["props"];
        let explicit: Vec<String> = props["apps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|app| app.as_str().map(String::from))
            .collect();
        let excluded: Vec<String> = props["exclude"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|app| app.as_str().map(String::from))
            .collect();
        let show_all = props["showAll"].as_bool() == Some(true);
        let limit = props["limit"].as_i64().unwrap_or(0).max(0) as usize;
        let state = self.designer.apps.clone();
        let filter = self
            .designer
            .picked
            .get("app-filter")
            .cloned()
            .unwrap_or_default()
            .to_lowercase();
        let chosen = if app_list { &excluded } else { &explicit };

        let mut ordered: Vec<designer_apps::DeviceApp> = if app_list || show_all {
            state.apps.clone()
        } else {
            explicit
                .iter()
                .map(|package| {
                    state
                        .apps
                        .iter()
                        .find(|app| &app.package == package)
                        .cloned()
                        .unwrap_or_else(|| designer_apps::DeviceApp {
                            package: package.clone(),
                            label: designer_apps::label(package),
                        })
                })
                .chain(
                    state
                        .apps
                        .iter()
                        .filter(|app| !explicit.contains(&app.package))
                        .cloned(),
                )
                .collect()
        };
        ordered.retain(|app| {
            filter.is_empty()
                || app.label.to_lowercase().contains(&filter)
                || app.package.to_lowercase().contains(&filter)
        });

        let mut col = section(if app_list { "Apps on this TV" } else { "Dock apps" });
        let found = state.apps.len();
        let status = if state.device.as_deref() == Some("demo") {
            format!("Sample apps · {found} stand-ins. Connect your TV to choose its real apps.")
        } else if state.loading {
            "Reading launchable apps from this TV…".into()
        } else if let Some(error) = &state.error {
            error.clone()
        } else if state.device.is_none() {
            "Connect a TV to list its launchable apps. Package ids can still be typed below.".into()
        } else {
            format!("{found} launchable apps on this TV.")
        };
        col = col.child(
            ui::meta(status).text_color(rgb(if state.error.is_some() {
                ERROR
            } else if state.device.as_deref() == Some("demo") {
                ACCENT
            } else {
                pal().text_3
            })),
        );

        let shown = if app_list {
            found.saturating_sub(excluded.len())
        } else if show_all {
            found
        } else if explicit.is_empty() {
            self.tv_dock().map(|dock| dock.len()).unwrap_or(0)
        } else {
            explicit.len()
        };        let count = if app_list {
            format!(
                "{shown} of {found} apps shown{}",
                if limit > 0 {
                    format!(" · first {limit}")
                } else {
                    String::new()
                }
            )
        } else if show_all {
            format!(
                "Showing every launchable app{}{}",
                if found > 0 {
                    format!(" ({found})")
                } else {
                    String::new()
                },
                if limit > 0 {
                    format!(" · first {limit}")
                } else {
                    String::new()
                }
            )
        } else if explicit.is_empty() {
            "This TV's dock order".to_string()
        } else {
            format!(
                "{} chosen{}",
                explicit.len(),
                if limit > 0 {
                    format!(" · first {limit} shown")
                } else {
                    String::new()
                }
            )
        };
        let badge = if app_list {
            format!("{shown}/{found}")
        } else if show_all {
            format!("all {found}")
        } else if explicit.is_empty() {
            "TV dock".to_string()
        } else {
            format!("{}", explicit.len())
        };
        col = col.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(ui::meta(count).text_color(rgb(pal().text_1)))
                .child(ui::badge(
                    badge,
                    if shown == 0 && !(explicit.is_empty() && !show_all && !app_list) {
                        ui::Tone::Neutral
                    } else {
                        ui::Tone::Amber
                    },
                )),
        );

        if !app_list {
            let all_on = show_all;
            col = col.child(self.designer_switch(
                "designer-app-show-all".into(),
                "Show all apps",
                all_on,
                cx,
                {
                    let id = id.clone();
                    move |this, cx| {
                        this.designer_edit(cx, |e| {
                            e.set_prop(
                                &id,
                                "showAll",
                                Some(json!(!all_on)),
                                None,
                            );
                        });
                    }
                },
            ));
            col = col.child(ui::meta(if show_all {
                "Every launchable app is used. A dock shows the tiles that fit its rect; use an Apps widget for a scrolling list, or set Columns for a grid. The chosen list below is kept but ignored."
            } else if explicit.is_empty() {
                "No explicit apps: the launcher uses this TV's dock. Tick an app to pin an explicit list instead."
            } else {
                "Ticked apps are used in this order. Untick every app to return to this TV's dock."
            }));

            let dock = self.tv_dock();
            let tid = id.clone();
            let mut actions = div().flex().flex_wrap().gap(px(6.));
            actions = actions.child(
                c::control("designer-use-tv-dock", "Use this TV's dock", Kind::Secondary, !explicit.is_empty() || show_all)
                    .h(px(26.))
                    .min_h(px(26.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.designer_edit(cx, |e| {
                            e.set_prop(&tid, "apps", Some(json!([])), None);
                            e.set_prop(&tid, "showAll", Some(json!(false)), None);
                        });
                    })),
            );
            if let Some(dock) = &dock {
                let tid = id.clone();
                let apps = dock.clone();
                actions = actions.child(
                    c::control("designer-copy-tv-dock", "Copy TV dock order", Kind::Secondary, true)
                        .h(px(26.))
                        .min_h(px(26.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.designer_edit(cx, |e| {
                                e.set_prop(&tid, "apps", Some(json!(apps)), None);
                                e.set_prop(&tid, "showAll", Some(json!(false)), None);
                            });
                        })),
                );
            }
            col = col.child(actions);
        } else {
            let tid = id.clone();
            let tid2 = id.clone();
            let all: Vec<String> = state.apps.iter().map(|app| app.package.clone()).collect();
            col = col.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(
                        c::control("designer-apps-select-all", "Show all apps", Kind::Secondary, !excluded.is_empty())
                            .h(px(26.))
                            .min_h(px(26.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.designer_edit(cx, |e| {
                                    e.set_prop(&tid, "exclude", Some(json!([])), None);
                                });
                            })),
                    )
                    .child(
                        c::control("designer-apps-select-none", "Show none", Kind::Secondary, !all.is_empty())
                            .h(px(26.))
                            .min_h(px(26.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.designer_edit(cx, |e| {
                                    e.set_prop(&tid2, "exclude", Some(json!(all)), None);
                                });
                            })),
                    ),
            );
            col = col.child(ui::meta(
                "Every launchable app is included unless unticked. The TV keeps its own order.",
            ));
        }

        let filter_value = self
            .designer
            .picked
            .get("app-filter")
            .cloned()
            .unwrap_or_default();
        let field = self.designer_field(
            "designer-app-filter".into(),
            filter_value,
            "Filter by name or package",
            window,
            cx,
            |this, text, _| {
                this.designer
                    .picked
                    .insert("app-filter".into(), text.to_string());
                this.designer.app_scroll.set_offset(point(px(0.), px(0.)));
            },
        );
        let mut filter_field = div().child(crate::kit_controls::text_field(&field, "Filter apps"));
        #[cfg(debug_assertions)]
        if crate::e2e::enabled() {
            filter_field = filter_field.relative().child(crate::kit_e2e::bounds_probe(
                "designer-app-filter".into(),
            ));
        }
        col = col.child(filter_field);

        let mut rows = div()
            .id("designer-app-list")
            .max_h(px(240.))
            .flex_shrink_0()
            .overflow_y_scroll()
            .track_scroll(&self.designer.app_scroll)
            .on_scroll({
                let scroll = self.designer.app_scroll.clone();
                move |event, window, cx| {
                    // GPUI's built-in scroll listener runs first and leaves an
                    // unclamped offset. Consume a wheel only when this list moved;
                    // at either edge the enclosing inspector may scroll instead.
                    let wheel = event.delta.pixel_delta(window.line_height());
                    // Match this vertical scroller's GPUI axis fallback too:
                    // an X-only trackpad gesture is applied to its Y offset.
                    let delta = if wheel.y.is_zero() { wheel.x } else { wheel.y };
                    let raw = scroll.offset();
                    let max = scroll.max_offset().y;
                    let before = (raw.y - delta).clamp(-max, px(0.));
                    let after = raw.y.clamp(-max, px(0.));
                    scroll.set_offset(point(raw.x, after));
                    if before != after {
                        cx.stop_propagation();
                    }
                }
            })
            .flex()
            .flex_col()
            .gap(px(2.));
        #[cfg(debug_assertions)]
        if crate::e2e::enabled() {
            rows = rows.relative().child(crate::kit_e2e::bounds_probe(
                "designer-app-list".into(),
            ));
        }
        if ordered.is_empty() {
            rows = rows.child(ui::meta(if state.loading {
                "Loading apps…"
            } else if filter.is_empty() {
                "No apps to list. Type package ids below."
            } else {
                "No app matches this filter."
            }));
        }
        for app in ordered.iter() {
            let selected = if app_list {
                !chosen.contains(&app.package)
            } else {
                chosen.contains(&app.package)
            };
            let mut row = div()
                .id(SharedString::from(format!("designer-app-{}", app.package)))
                .debug_selector({
                    let package = app.package.clone();
                    move || format!("designer-app-{package}")
                })
                .h(px(32.))
                .flex_shrink_0()
                .px(px(4.))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(px(4.))
                .cursor_pointer()
                .when(selected, |d| d.bg(crate::window_effects::surface(pal().surface_2)))
                .hover(|s| s.bg(crate::window_effects::surface(pal().surface_3)))
                .child(
                    div()
                        .size(px(16.))
                        .flex_shrink_0()
                        .rounded(px(3.))
                        .border_1()
                        .border_color(rgb(if selected { ACCENT } else { pal().border }))
                        .bg(if selected { rgb(ACCENT) } else { rgb(pal().surface_0) })
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(selected, |d| {
                            d.child(ui::icon(glyph::Check).text_color(rgb(pal().surface_0)))
                        }),
                )
                .child(
                    div()
                        .size(px(20.))
                        .flex_shrink_0()
                        .rounded(px(4.))
                        .bg(rgb(designer_apps::monogram_color(&app.package)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(pal().text_1))
                        .child(
                            app.label
                                .chars()
                                .next()
                                .map(|c| c.to_uppercase().to_string())
                                .unwrap_or_default(),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.))
                                .line_height(px(14.))
                                .text_color(rgb(pal().text_1))
                                .child(app.label.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(10.))
                                .line_height(px(12.))
                                .text_color(rgb(pal().text_3))
                                .child(app.package.clone()),
                        ),
                );
            #[cfg(debug_assertions)]
            if crate::e2e::enabled() {
                row = row.relative().child(crate::kit_e2e::bounds_probe(
                    format!("designer-app-{}", app.package).into(),
                ));
            }
            if let Some(position) = explicit
                .iter()
                .position(|p| p == &app.package)
                .filter(|_| !app_list && !show_all)
            {
                let package = app.package.clone();
                let mut reorder = div().flex().flex_shrink_0().gap(px(2.));
                for (up, enabled) in [(true, position > 0), (false, position + 1 < explicit.len())]
                {
                    let package = package.clone();
                    let id = id.clone();
                    let apps = explicit.clone();
                    let icon = if up { glyph::ArrowUp } else { glyph::ArrowDown };
                    let label = if up { "Move up" } else { "Move down" };
                    reorder = reorder.child(
                        div()
                            .id(SharedString::from(format!(
                                "designer-app-{}-{}",
                                if up { "up" } else { "down" },
                                package
                            )))
                            .p(px(3.))
                            .rounded(px(3.))
                            .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(crate::window_effects::surface(pal().surface_3))))
                            .when(!enabled, |d| d.opacity(0.25))
                            .child(ui::icon(icon).text_color(rgb(pal().text_2)))
                            .when(crate::e2e::enabled(), |d| {
                                #[cfg(debug_assertions)]
                                { d.relative().child(crate::kit_e2e::bounds_probe(
                                    format!("designer-app-{}-{}", if up { "up" } else { "down" }, package).into(),
                                )) }
                                #[cfg(not(debug_assertions))]
                                { d }
                            })
                            .tooltip(move |_, cx| chrome::Tooltip::view(label, None, cx))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if !enabled {
                                    return;
                                }
                                let mut next = apps.clone();
                                let to = if up {
                                    position.saturating_sub(1)
                                } else {
                                    (position + 1).min(next.len().saturating_sub(1))
                                };
                                if to != position {
                                    next.swap(position, to);
                                    this.designer_edit(cx, |e| {
                                        e.set_prop(&id, "apps", Some(json!(next)), None);
                                    });
                                }
                            })),
                    );
                }
                row = row.child(reorder);
            }
            let package = app.package.clone();
            let id = id.clone();
            let next = if app_list {
                let mut next = excluded.clone();
                if selected {
                    next.push(package.clone());
                } else {
                    next.retain(|p| p != &package);
                }
                ("exclude", next)
            } else {
                let mut next = explicit.clone();
                if selected {
                    next.retain(|p| p != &package);
                } else {
                    next.push(package.clone());
                }
                ("apps", next)
            };
            let (key, value) = next;
            rows = rows.child(row.on_click(cx.listener(move |this, _, _, cx| {
                this.designer_edit(cx, |e| {
                    e.set_prop(&id, key, Some(json!(value)), None);
                });
            })));
        }
        col = col.child(rows);

        let advanced = self.designer_text(
            format!("prop:{id}:{}", if app_list { "exclude" } else { "apps" }),
            if app_list {
                list_text(&Value::Array(
                    excluded.iter().cloned().map(Value::String).collect(),
                ))
            } else {
                list_text(&Value::Array(
                    explicit.iter().cloned().map(Value::String).collect(),
                ))
            },
            if app_list {
                "excluded package ids"
            } else {
                "package ids, in dock order"
            },
            window,
            cx,
            {
                let id = id.clone();
                let key = if app_list { "exclude" } else { "apps" };
                move |this, text, cx| {
                    this.designer_edit(cx, |e| {
                        e.set_prop(&id, key, Some(list(text)), None);
                    });
                }
            },
        );
        col = col.child(label_row("Package ids", advanced)).child(ui::meta(
            "Advanced: the picker names come from package ids. The TV shows each app's real label and icon.",
        ));
        col.into_any_element()
    }

    // ---------------------------------------------------------------- widget tab

    fn designer_widget_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.designer.editor.as_ref().unwrap();
        let Some(w) = editor.selected_widget().cloned() else {
            return div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(ui::empty_state(glyph::Pointer, "Nothing selected", "Click a widget on the canvas or pick one in Layers. Add widgets from the toolbar.", None))
                .into_any_element();
        };
        let id = w["id"].as_str().unwrap_or("").to_string();
        let ty = w["type"].as_str().unwrap_or("").to_string();
        let spec = m::spec(&ty);
        let r = Rect::of(&w);
        let locked = w["locked"].as_bool() == Some(true);
        let visible = w["visible"].as_bool() != Some(false);
        let mut col = div().flex().flex_col().gap(px(8.));
        col = col.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(section_title(
                    spec.map(|s| s.title.clone()).unwrap_or(ty.clone()),
                ))
                .child(ui::badge(ty.clone(), ui::Tone::Neutral)),
        );
        let wid = id.clone();
        col = col.child(label_row(
            "Id",
            self.designer_text(
                format!("w:{id}:id"),
                id.clone(),
                "widget id",
                window,
                cx,
                move |this, text, _| {
                    if let Some(e) = ed(this) {
                        let _ = e.rename_widget(&wid, text);
                    }
                },
            ),
        ));
        if matches!(ty.as_str(), "dock" | "applist") {
            col = col
                .child(ui::divider())
                .child(self.designer_apps_section(&w, ty == "applist", window, cx))
                .child(ui::divider());
        }
        col = col.child(self.designer_sound_section(&id, cx));
        // Geometry
        let mut geo = div().grid().grid_cols(2).gap(px(6.));
        for (i, (name, value)) in [("X", r.x), ("Y", r.y), ("W", r.w), ("H", r.h)]
            .into_iter()
            .enumerate()
        {
            let wid = id.clone();
            let f = self.designer_number(
                format!("w:{id}:rect:{i}"),
                value.to_string(),
                "0",
                window,
                cx,
                move |this, text, _| {
                    let Ok(v) = text.trim().parse::<i32>() else {
                        return;
                    };
                    if let Some(e) = ed(this)
                        && let Some(r) = e.widget(&wid).map(Rect::of)
                    {
                        let r = match i {
                            0 => Rect { x: v, ..r },
                            1 => Rect { y: v, ..r },
                            2 => Rect { w: v, ..r },
                            _ => Rect { h: v, ..r },
                        };
                        e.set_rect(&wid, r, Some(&format!("rect:{wid}:{i}")));
                    }
                },
            );
            geo = geo.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .w(px(14.))
                            .text_size(px(12.))
                            .text_color(rgb(pal().text_3))
                            .child(name),
                    )
                    .child(div().flex_1().min_w_0().child(f)),
            );
        }
        col = col.child(section("Position and size").child(geo)).when(
            spec.is_some_and(|s| r.w < s.min_w || r.h < s.min_h),
            |d| {
                let s = spec.unwrap();
                d.child(
                    ui::meta(format!(
                        "Smaller than the recommended {}×{} for this widget.",
                        s.min_w, s.min_h
                    ))
                    .text_color(rgb(ACCENT)),
                )
            },
        );
        let z = w["z"].as_i64().unwrap_or(0);
        let wid = id.clone();
        let zfield = self.designer_number(
            format!("w:{id}:z"),
            z.to_string(),
            "0",
            window,
            cx,
            move |this, text, _| {
                if let (Ok(v), Some(e)) = (text.trim().parse::<i64>(), ed(this)) {
                    e.set_field(&wid, "z", Some(json!(v)), Some(&format!("z:{wid}")));
                }
            },
        );
        let zbtn = |this: &Self,
                    sel: &'static str,
                    icon: &'static [u8],
                    label: &'static str,
                    up: Option<bool>,
                    cx: &mut Context<Self>| {
            let wid = id.clone();
            this.designer_icon(sel, icon, label, cx, move |this, cx| {
                this.designer_edit(cx, |e| {
                    match up {
                        Some(u) => e.z_step(&wid, u),
                        None => e.z_extreme(&wid, true),
                    };
                })
            })
        };
        col = col.child(label_row(
            "Layer (z)",
            div()
                .flex()
                .gap(px(4.))
                .child(div().flex_1().child(zfield))
                .child(zbtn(
                    self,
                    "designer-z-up",
                    glyph::ArrowUp,
                    "Bring forward",
                    Some(true),
                    cx,
                ))
                .child(zbtn(
                    self,
                    "designer-z-down",
                    glyph::ArrowDown,
                    "Send backward",
                    Some(false),
                    cx,
                )),
        ));
        let (a, b) = (id.clone(), id.clone());
        col = col
            .child(self.designer_switch(
                "designer-visible".into(),
                "Visible",
                visible,
                cx,
                move |this, cx| {
                    this.designer_edit(cx, |e| {
                        e.toggle_visible(&a);
                    })
                },
            ))
            .child(self.designer_switch(
                "designer-locked".into(),
                "Locked in place",
                locked,
                cx,
                move |this, cx| {
                    this.designer_edit(cx, |e| {
                        e.toggle_locked(&b);
                    })
                },
            ));
        let (a, b) = (id.clone(), id.clone());
        col = col.child(
            div()
                .flex()
                .gap(px(8.))
                .child(
                    c::control("designer-duplicate", "Duplicate", Kind::Secondary, true)
                        .debug_selector(|| "designer-duplicate".into())
                        .flex_1()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.designer_edit(cx, |e| {
                                e.duplicate(&a);
                            })
                        })),
                )
                .child(
                    c::control("designer-delete", "Delete", Kind::Secondary, true)
                        .debug_selector(|| "designer-delete".into())
                        .flex_1()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.designer_edit(cx, |e| {
                                e.delete(&b);
                            })
                        })),
                ),
        );
        col = col
            .child(ui::divider())
            .child(self.designer_style_section(&w, window, cx));
        if let Some(spec) = spec
            && !spec.props.is_empty()
        {
            col = col.child(ui::divider());
            if ty == "hardware" {
                col = col.child(designer_hardware_ui::hardware_section(self, &w, window, cx));
            } else if ty == "radar" {
                col = col.child(designer_radar_ui::radar_section(self, &w, cx));
            } else {
                col = col.child(self.designer_props_section(&w, spec, window, cx));
            }
        }
        col = col
            .child(ui::divider())
            .child(self.designer_widget_motion(&w, cx));
        col.into_any_element()
    }

    fn designer_icon(
        &self,
        id: &'static str,
        icon: &'static [u8],
        label: &'static str,
        cx: &mut Context<Self>,
        f: impl Fn(&mut TvApp, &mut Context<TvApp>) + 'static,
    ) -> AnyElement {
        c::control(id, "", Kind::Ghost, true)
            .debug_selector(move || id.into())
            .w(px(30.))
            .h(px(30.))
            .min_h(px(30.))
            .p_0()
            .child(ui::icon(icon))
            .tooltip(move |_, cx| chrome::Tooltip::view(label, None, cx))
            .on_click(cx.listener(move |this, _, _, cx| f(this, cx)))
            .into_any_element()
    }

    fn designer_style_section(
        &mut self,
        w: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = w["id"].as_str().unwrap_or("").to_string();
        let ty = w["type"].as_str().unwrap_or("");
        let text_widget = !matches!(ty, "shape" | "divider" | "image");
        let s = w["style"].clone();
        let set = |key: &'static str| {
            let id = id.clone();
            pick(move |this, v, cx| {
                let value = if v.is_empty() {
                    None
                } else {
                    Some(Value::String(v.into()))
                };
                this.designer_edit(cx, |e| {
                    e.set_style(&id, key, value, None);
                })
            })
        };
        let mut sec = section("Style");
        let fonts = self.font_options();
        if text_widget {
            for (key, label, default) in [("font", "Font", "body"), ("font2", "Small font", "label")] {
                let current = s[key].as_str().unwrap_or(default).to_string();
                let el = self.designer_choice(
                    &format!("style:{id}:{key}"),
                    &current,
                    fonts.clone(),
                    cx,
                    set(key),
                );
                sec = sec.child(label_row(label, el));
            }
        }
        for (key, label) in [
            ("size", "Text size"),
            ("padding", "Padding"),
            ("borderWidth", "Border width"),
            ("opacity", "Opacity"),
        ] {
            if key == "size" && !text_widget {
                continue;
            }
            let wid = id.clone();
            let f = self.designer_number(
                format!("style:{id}:{key}"),
                num_text(&s[key]),
                "default",
                window,
                cx,
                move |this, text, _| {
                    let value = if text.trim().is_empty() {
                        None
                    } else {
                        num(text)
                    };
                    if (value.is_some() || text.trim().is_empty())
                        && let Some(e) = ed(this)
                    {
                        e.set_style(&wid, key, value, Some(&format!("style:{wid}:{key}")));
                    }
                },
            );
            sec = sec.child(label_row(label, f));
        }
        let wid = id.clone();
        let radius = self.designer_text(
            format!("style:{id}:radius"),
            num_text(&s["radius"]),
            "0 or a radius token",
            window,
            cx,
            move |this, text, _| {
                let t = text.trim();
                let value = if t.is_empty() {
                    None
                } else {
                    Some(num(t).unwrap_or_else(|| Value::String(t.into())))
                };
                if let Some(e) = ed(this) {
                    e.set_style(&wid, "radius", value, Some(&format!("style:{wid}:radius")));
                }
            },
        );
        sec = sec.child(label_row("Corner radius", radius));
        for (key, label, default, optional) in [
            ("color", "Ink", Some("text"), false),
            ("muted", "Muted ink", Some("muted"), false),
            ("accent", "Accent", Some("accent"), false),
            ("background", "Panel fill", None, true),
            ("border", "Border", None, true),
            ("shadow", "Glow", None, true),
        ] {
            let current = s[key].as_str().or(default).map(String::from);
            let el = self.designer_color(
                &format!("style:{id}:{key}"),
                current.as_deref(),
                optional,
                window,
                cx,
                set(key),
            );
            sec = sec.child(label_row(label, el));
        }
        if text_widget {
            for (key, label, values) in [
                ("align", "Align", &m::ALIGNS[..]),
                ("valign", "Vertical", &m::VALIGNS[..]),
            ] {
                let current = s[key].as_str().unwrap_or(values[0]).to_string();
                let opts = values
                    .iter()
                    .map(|v| (v.to_string(), v.to_string()))
                    .collect();
                let el = self.designer_choice(
                    &format!("style:{id}:{key}"),
                    &current,
                    opts,
                    cx,
                    set(key),
                );
                sec = sec.child(label_row(label, el));
            }
            let current = s["case"].as_str().unwrap_or("").to_string();
            let opts = vec![
                ("".into(), "Font".into()),
                ("none".into(), "Aa".into()),
                ("upper".into(), "AA".into()),
                ("lower".into(), "aa".into()),
            ];
            let el =
                self.designer_choice(&format!("style:{id}:case"), &current, opts, cx, set("case"));
            sec = sec.child(label_row("Case", el));
        }
        if !text_widget {
            sec = sec.child(ui::meta(
                "This widget draws no text, so font, size and alignment settings are hidden.",
            ));
        }
        sec.into_any_element()
    }

    fn designer_slider(
        &mut self,
        key: String,
        id: String,
        name: String,
        value: f64,
        min: f64,
        max: f64,
        step: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = if let Some(state) = self.designer.sliders.get(&key).cloned() {
            state
        } else {
            let state = cx.new(|_| {
                SliderState::new()
                    .min(min as f32)
                    .max(max as f32)
                    .step(step as f32)
                    .default_value(value as f32)
            });
            let id_for_change = id.clone();
            let name_for_change = name.clone();
            let sub = cx.subscribe_in(&state, window, move |this, _, event, _, cx| {
                if let SliderEvent::Change(value) = event {
                    let n = value.end() as f64;
                    this.designer_edit(cx, |e| {
                        e.set_prop(&id_for_change, &name_for_change, Some(json!(n)),
                            Some(&format!("prop:{id_for_change}:{name_for_change}")));
                    });
                }
            });
            self.designer.sliders.insert(key.clone(), state.clone());
            self.designer.slider_subs.push(sub);
            state
        };
        let current = state.read(cx).value().end();
        if (current - value as f32).abs() > 0.0001 {
            state.update(cx, |slider, cx| slider.set_value(value as f32, window, cx));
        }
        let fraction = (((value - min) / (max - min).max(0.0001)) as f32).clamp(0.0, 1.0);
        div().h(px(20.)).w_full().child(
            Slider::new(&state).w_full().h_full().child(
                SliderTrack::new(&state).w_full().h_full().flex().items_center().child(
                    SliderIndicator::new(&state).relative().w_full().h(px(6.)).rounded_full()
                        .bg(rgb(pal().border)).child(
                            SliderThumb::new(&state).absolute().left(relative(fraction))
                                .top(px(-4.)).size(px(14.)).rounded_full().bg(rgb(pal().text_1)),
                        ),
                ),
            ),
        ).into_any_element()
    }

    fn designer_props_section(
        &mut self,
        w: &Value,
        spec: &'static m::Spec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = w["id"].as_str().unwrap_or("").to_string();
        let ty = spec.type_name.as_str();
        let mut sec = section(&format!("{} settings", spec.title));
        if (ty == "applist" || ty == "dock")
            && (w["props"]["backdropBlur"].as_f64().unwrap_or(0.) > 0.
                || w["props"]["bodyOpacity"].as_f64().is_some_and(|v| v < 1.))
        {
            sec = sec.child(ui::meta(
                "The local preview shows body translucency but cannot sample the TV backdrop. Use TV render for the exact clipped blur; foreground labels and icons remain opaque.",
            ));
        }
        let tile = w["props"]["tileStyle"]
            .as_str()
            .unwrap_or("banner")
            .to_string();
        let mut last_group = "";
        for p in &spec.props {
            let name = p.name.clone();
            // The app picker above owns these; showing their raw values here would duplicate it.
            if (ty == "dock" && matches!(name.as_str(), "apps" | "showAll"))
                || (ty == "applist" && name == "exclude")
            {
                continue;
            }
            // Only these tile styles draw the app icon at iconSize or use the swatch palette.
            if name == "iconSize"
                && !matches!(tile.as_str(), "icon" | "circle" | "swatch")
            {
                continue;
            }
            if name == "palette" && !matches!(tile.as_str(), "swatch" | "row" | "shard") {
                continue;
            }
            // Text, index and row tiles draw no app icon.
            if matches!(name.as_str(), "showIcon" | "iconOffsetX" | "iconOffsetY")
                && matches!(tile.as_str(), "text" | "index" | "row")
            {
                continue;
            }
            // These controls only draw on the shard card; elsewhere they would be silent no-ops.
            if tile != "shard"
                && matches!(
                    name.as_str(),
                    "tileCaption"
                        | "iconFrame"
                        | "showIndexBadge"
                        | "captionSize"
                        | "captionOffsetX"
                        | "captionOffsetY"
                        | "footerRuleInset"
                        | "footerRuleThickness"
                        | "footerRuleColor"
                        | "footerRuleOpacity"
                        | "sideShade"
                        | "sideShadeOpacity"
                        | "sideShadeExtent"
                        | "reflection"
                        | "reflectionHeight"
                        | "reflectionGap"
                        | "reflectionOpacity"
                        | "rim"
                        | "rimOpacity"
                        | "watermark"
                        | "watermarkOpacity"
                        | "watermarkAngle"
                        | "watermarkSize"
                        | "watermarkX"
                        | "watermarkY"
                        | "hexOrnament"
                        | "hexOpacity"
                        | "hexColor"
                        | "hexSize"
                        | "art"
                        | "artHeight"
                        | "artOpacity"
                        | "artDissolve"
                        | "titleShadow"
                        | "titleShadowOpacity"
                )
            {
                continue;
            }
            // Multi-line title controls only change the card title layouts.
            if matches!(name.as_str(), "titleMaxLines" | "titleLineSpacing")
                && !matches!(tile.as_str(), "shard" | "swatch")
            {
                continue;
            }
            let value = if w["props"][&name].is_null() {
                p.default.clone()
            } else {
                w["props"][&name].clone()
            };
            let label = prop_label(&name);
            if let Some(group) = prop_group(&name)
                && group != last_group
            {
                sec = sec.child(ui::meta(group));
                last_group = group;
            }
            let setter = {
                let id = id.clone();
                let name = name.clone();
                move |value: Option<Value>| {
                    let id = id.clone();
                    let name = name.clone();
                    move |e: &mut Editor| {
                        e.set_prop(&id, &name, value, Some(&format!("prop:{id}:{name}")));
                    }
                }
            };
            // The footer rule is either auto (badge-aware, prop absent) or an explicit 0-200 px
            // inset. A plain number field could not express "Auto" without writing a magic value.
            if name == "footerRuleInset" {
                let auto = value.as_i64().map_or(true, |px| px < 0);
                let explicit = value.as_i64().filter(|px| *px >= 0).unwrap_or(0);
                let choose = setter.clone();
                let mode = self.designer_choice(
                    &format!("prop:{id}:footerRuleInset:mode"),
                    if auto { "auto" } else { "px" },
                    vec![("auto".into(), "Auto".into()), ("px".into(), "Px".into())],
                    cx,
                    pick(move |this, mode, cx| {
                        let next = if mode == "auto" {
                            None
                        } else {
                            Some(json!(explicit))
                        };
                        this.designer_edit(cx, choose(next));
                    }),
                );
                sec = sec.child(label_row(label, mode));
                if !auto {
                    let set = setter.clone();
                    let field = self.designer_number(
                        format!("prop-int:{id}:{name}"),
                        num_text(&value),
                        "",
                        window,
                        cx,
                        move |this, text, cx| {
                            if text.trim().is_empty() {
                                this.designer_edit(cx, set(None));
                            } else if let Ok(px) = text.trim().parse::<i64>() {
                                this.designer_edit(cx, set(Some(json!(px.clamp(0, 200)))));
                            }
                        },
                    );
                    sec = sec.child(label_row("Right inset", field));
                }
                continue;
            }
            let el: AnyElement = match p.kind {
                PropKind::Bool => {
                    let on = value.as_bool().unwrap_or(false);
                    let s = setter.clone();
                    sec = sec.child(self.designer_switch(
                        format!("designer-prop-{name}"),
                        &label,
                        on,
                        cx,
                        move |this, cx| this.designer_edit(cx, s(Some(json!(!on)))),
                    ));
                    continue;
                }
                PropKind::Int | PropKind::Double => {
                    let s = setter.clone();
                    let int = p.kind == PropKind::Int;
                    let bounds = p.min.zip(p.max).map(|(min, max)| (min, max, false)).or_else(|| prop_bounds(&name));
                    let field = self.designer_number(
                        format!("prop{}:{id}:{name}", if int { "-int" } else { "" }),
                        num_text(&value),
                        "",
                        window,
                        cx,
                        move |this, text, cx| {
                            if text.trim().is_empty() {
                                this.designer_edit(cx, s(None));
                                return;
                            }
                            let Some(value) = num(text) else { return };
                            let value = match bounds {
                                Some((min, max, auto)) => {
                                    let mut n = value.as_f64().unwrap_or(min);
                                    if auto && n < 0. {
                                        n = -1.;
                                    } else {
                                        n = n.clamp(min, max);
                                    }
                                    if int { json!(n.round() as i64) } else { json!(n) }
                                }
                                None => value,
                            };
                            this.designer_edit(cx, s(Some(value)));
                        },
                    );
                    let reset = {
                        let s = setter.clone();
                        c::control(format!("designer-reset:{id}:{name}"), "Reset", Kind::Ghost, true)
                            .min_h(px(28.)).h(px(28.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.designer_edit(cx, s(None));
                            }))
                    };
                    sec = sec.child(label_row(label, div().flex().gap(px(6.)).min_w_0()
                        .child(field).child(reset)));
                    if name == "bodyOpacity" || name == "backdropBlur" {
                        let (min, max, step) = if name == "bodyOpacity" {
                            (0.2, 1.0, 0.01)
                        } else {
                            (0.0, 32.0, 0.5)
                        };
                        let current = num_text(&value).parse::<f64>().unwrap_or(min);
                        let slider = self.designer_slider(
                            format!("glass:{id}:{name}"), id.clone(), name.clone(), current,
                            min, max, step, window, cx);
                        sec = sec.child(label_row("", slider));
                    }
                    continue;
                }
                PropKind::Enum => {
                    let s = setter.clone();
                    let opts = p.values.iter().map(|v| (v.clone(), v.clone())).collect();
                    self.designer_choice(
                        &format!("prop:{id}:{name}"),
                        value.as_str().unwrap_or(""),
                        opts,
                        cx,
                        pick(move |this, v, cx| this.designer_edit(cx, s(Some(json!(v))))),
                    )
                }
                PropKind::ColorToken => {
                    let s = setter.clone();
                    self.designer_color(
                        &format!("prop:{id}:{name}"),
                        value.as_str(),
                        false,
                        window,
                        cx,
                        pick(move |this, v, cx| this.designer_edit(cx, s(Some(json!(v))))),
                    )
                }
                PropKind::FontToken => {
                    let s = setter.clone();
                    let opts = self.font_options();
                    self.designer_choice(
                        &format!("prop:{id}:{name}"),
                        value.as_str().unwrap_or("body"),
                        opts,
                        cx,
                        pick(move |this, v, cx| this.designer_edit(cx, s(Some(json!(v))))),
                    )
                }
                PropKind::Str if (name == "src" || name == "source") && ty != "headlines" => {
                    let s = setter.clone();
                    let opts = self.source_options();
                    self.designer_choice(
                        &format!("prop:{id}:{name}"),
                        value.as_str().unwrap_or(""),
                        opts,
                        cx,
                        pick(move |this, v, cx| this.designer_edit(cx, s(Some(json!(v))))),
                    )
                }
                PropKind::Str => {
                    let s = setter.clone();
                    self.designer_text(
                        format!("prop:{id}:{name}"),
                        value.as_str().unwrap_or("").to_string(),
                        "",
                        window,
                        cx,
                        move |this, text, cx| this.designer_edit(cx, s(Some(json!(text)))),
                    )
                }
                PropKind::IdList | PropKind::StrList => {
                    let s = setter.clone();
                    let hint = if name == "apps" {
                        "empty = this TV's dock"
                    } else {
                        "comma separated"
                    };
                    self.designer_text(
                        format!("prop:{id}:{name}"),
                        list_text(&value),
                        hint,
                        window,
                        cx,
                        move |this, text, cx| this.designer_edit(cx, s(Some(list(text)))),
                    )
                }
            };
            sec = sec.child(label_row(label, el));
        }
        if ty == "text" {
            sec = sec.child(ui::meta(
                "Placeholders: {weekday} {date} {place} {dayOfYear} {year} {week}",
            ));
        }
        if matches!(ty, "dock" | "applist") {
            sec = sec
                .child(ui::meta("Number of apps: 0 shows every app. Columns: 0 fits the widget width (app lists use 5)."))
                .child(ui::meta(match tile.as_str() {
                    "text" | "index" | "row" => "This tile style always shows the app label.",
                    "icon" | "circle" => "Icon size applies to icon and circle tiles.",
                    "swatch" => "Palette colors cycle across swatch tiles.",
                    _ => "Banner art and icons come from the installed apps on the TV.",
                }));
        }
        if matches!(ty, "weather" | "forecast" | "sun" | "moon" | "progress") {
            let widget_location = w["props"]["location"].clone();
            let design_location = self
                .designer
                .editor
                .as_ref()
                .map(|e| e.doc()["location"].clone())
                .unwrap_or(Value::Null);
            let tv = self.tv_weather();
            let source = if widget_location.is_object() {
                "this widget only".to_string()
            } else if design_location.is_object() {
                "this design".to_string()
            } else if let Some((place, _, _, _, true)) = tv.clone() {
                format!("this TV's weather ({place})")
            } else {
                "not set — this widget hides".to_string()
            };
            let id_clear = id.clone();
            let id_copy = id.clone();
            let copy_value = if design_location.is_object() {
                design_location.clone()
            } else if let Some((place, lat, lon, units, true)) = tv {
                json!({"latitude": lat, "longitude": lon, "place": place, "units": units})
            } else {
                Value::Null
            };
            let mut location = section("Weather location")
                .child(ui::meta(format!("Source: {source}")));
            if widget_location.is_object() {
                location = location.child(
                    c::action("designer-widget-location-clear", "Clear widget override", Kind::Secondary, true, ClearWidgetLocation { id: id_clear })
                        .debug_selector(|| "designer-widget-location-clear".into()),
                );
            }
            if copy_value.is_object() {
                location = location.child(
                    c::action("designer-widget-location-copy", "Use this place for this widget only", Kind::Secondary, true, CopyWidgetLocation { id: id_copy, location: copy_value })
                        .debug_selector(|| "designer-widget-location-copy".into()),
                );
            }
            sec = sec.child(ui::divider()).child(location);
        }
        sec.into_any_element()
    }

    fn designer_widget_motion(&mut self, w: &Value, cx: &mut Context<Self>) -> AnyElement {
        let id = w["id"].as_str().unwrap_or("").to_string();
        let entrance = w["motion"]["entrance"].as_str().unwrap_or("").to_string();
        let looping = w["motion"]["loop"].as_str().unwrap_or("none").to_string();
        let mut opts = vec![("".to_string(), "Design default".to_string())];
        opts.extend(
            m::ENTRANCES
                .iter()
                .map(|(v, d)| (v.to_string(), format!("{v} — {d}"))),
        );
        let a = id.clone();
        let entrance_el = self.designer_choice(
            &format!("wmotion:{id}:entrance"),
            &entrance,
            opts,
            cx,
            pick(move |this, v, cx| {
                let value = (!v.is_empty()).then(|| json!(v));
                this.designer_edit(cx, |e| {
                    e.set_widget_motion(&a, "entrance", value);
                })
            }),
        );
        let b = id.clone();
        let loop_el = self.designer_choice(
            &format!("wmotion:{id}:loop"),
            &looping,
            m::LOOPS
                .iter()
                .map(|v| (v.to_string(), v.to_string()))
                .collect(),
            cx,
            pick(move |this, v, cx| {
                let value = (v != "none").then(|| json!(v));
                this.designer_edit(cx, |e| {
                    e.set_widget_motion(&b, "loop", value);
                })
            }),
        );
        section("Motion for this widget")
            .child(label_row("Entrance", entrance_el))
            .child(label_row("Loop", loop_el))
            .into_any_element()
    }

    // ---------------------------------------------------------------- layers

    fn designer_layers_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.designer.editor.as_ref().unwrap();
        let widgets = editor.widgets().to_vec();
        let selected = editor.selected.clone();
        let order: Vec<usize> = editor.draw_order().into_iter().rev().collect();
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(ui::meta("Top of the list draws on top. Click to select."))
            .children(order.into_iter().map(|i| {
                let w = &widgets[i];
                let id = w["id"].as_str().unwrap_or("").to_string();
                let ty = w["type"].as_str().unwrap_or("").to_string();
                let visible = w["visible"].as_bool() != Some(false);
                let locked = w["locked"].as_bool() == Some(true);
                let is_sel = selected.as_deref() == Some(id.as_str());
                let (sel_id, eye_id, lock_id) = (id.clone(), id.clone(), id.clone());
                let dbg = id.clone();
                div()
                    .id(SharedString::from(format!("designer-layer-{id}")))
                    .debug_selector(move || format!("designer-layer-{dbg}"))
                    .h(px(36.))
                    .px(px(8.))
                    .rounded(px(RADIUS_CONTROL))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .cursor_pointer()
                    .when(is_sel, |d| d.bg(rgb(pal().amber_tint)))
                    .hover(|s| s.bg(crate::window_effects::surface(pal().surface_2)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.))
                                    .line_height(px(16.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(if visible { pal().text_1 } else { pal().text_3 }))
                                    .child(id.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .line_height(px(14.))
                                    .text_color(rgb(pal().text_3))
                                    .child(format!("{ty} · z {}", w["z"].as_i64().unwrap_or(0))),
                            ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("designer-layer-eye-{id}")))
                            .p(px(4.))
                            .rounded(px(4.))
                            .hover(|s| s.bg(crate::window_effects::surface(pal().surface_3)))
                            .child(ui::icon(if visible { glyph::Eye } else { glyph::EyeOff }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.designer_edit(cx, |e| {
                                    e.toggle_visible(&eye_id);
                                })
                            })),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("designer-layer-lock-{id}")))
                            .p(px(4.))
                            .rounded(px(4.))
                            .hover(|s| s.bg(crate::window_effects::surface(pal().surface_3)))
                            .child(ui::icon(glyph::Pin).text_color(if locked {
                                rgb(ACCENT)
                            } else {
                                rgb(pal().text_3)
                            }))
                            .tooltip(move |_, cx| {
                                chrome::Tooltip::view(
                                    if locked { "Unlock" } else { "Lock in place" },
                                    None,
                                    cx,
                                )
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.designer_edit(cx, |e| {
                                    e.toggle_locked(&lock_id);
                                })
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.designer_edit(cx, |e| e.select(Some(sel_id.clone())));
                        this.reveal_inspector();
                    }))
            }))
            .into_any_element()
    }

    // ---------------------------------------------------------------- typography

    fn designer_type_tab(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.designer.editor.as_ref().unwrap();
        let doc = editor.doc().clone();
        let tokens = editor.font_tokens();
        let mut col = div().flex().flex_col().gap(px(10.)).child(ui::meta(
            "Font tokens are shared by every widget that names them.",
        ));
        for token in tokens {
            let f = m::font(&doc, &token);
            let spec = doc["theme"]["fonts"][&token].clone();
            let family = dc::gpui_family(&f.family, f.weight);
            let specimen_size = 20.;
            let mut card = div()
                .border_t_1()
                .border_color(rgb(pal().border))
                .pt(px(12.))
                .pb(px(4.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(section_title(token.clone()))
                .child(
                    div()
                        .h(px(specimen_size * 1.4))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .font_family(family)
                        .font_weight(FontWeight(f.weight))
                        .when(f.italic, |d| d.italic())
                        .text_size(px(specimen_size))
                        .text_color(rgb(pal().text_1))
                        .child(f.apply_case("Aa Bb Cc · 0123456789")),
                );
            let t = token.clone();
            let opts: Vec<(String, String)> = m::FAMILIES
                .iter()
                .map(|f| (f.to_string(), f.to_string()))
                .collect();
            let fam = self.designer_family_choice(
                &token,
                &f.family,
                opts,
                cx,
                pick(move |this, v, cx| {
                    this.designer_edit(cx, |e| {
                        e.set_font_field(&t, "family", Some(json!(v)), None);
                    })
                }),
            );
            card = card.child(label_row("Family", fam));
            let mut metrics = div().grid().grid_cols(2).gap(px(8.));
            for (key, label) in [
                ("weight", "Weight"),
                ("size", "Size"),
                ("tracking", "Tracking (em)"),
                ("lineHeight", "Line height"),
            ] {
                let t = token.clone();
                let field = self.designer_number(
                    format!("font:{token}:{key}"),
                    num_text(&spec[key]),
                    "default",
                    window,
                    cx,
                    move |this, text, _| {
                        let value = if text.trim().is_empty() {
                            None
                        } else {
                            num(text)
                        };
                        if (value.is_some() || text.trim().is_empty())
                            && let Some(e) = ed(this)
                        {
                            e.set_font_field(&t, key, value, Some(&format!("font:{t}:{key}")));
                        }
                    },
                );
                metrics = metrics.child(pair_field(label, field));
            }
            card = card.child(metrics);
            let t = token.clone();
            let case = self.designer_choice(
                &format!("font:{token}:case"),
                spec["case"].as_str().unwrap_or("none"),
                vec![
                    ("none".into(), "Aa".into()),
                    ("upper".into(), "AA".into()),
                    ("lower".into(), "aa".into()),
                ],
                cx,
                pick(move |this, v, cx| {
                    let value = (v != "none").then(|| json!(v));
                    this.designer_edit(cx, |e| {
                        e.set_font_field(&t, "case", value, None);
                    })
                }),
            );
            card = card.child(label_row("Case", case));
            let t = token.clone();
            let italic = f.italic;
            card = card.child(self.designer_switch(
                format!("designer-italic-{token}"),
                "Italic",
                italic,
                cx,
                move |this, cx| {
                    this.designer_edit(cx, |e| {
                        e.set_font_field(&t, "italic", (!italic).then_some(json!(true)), None);
                    })
                },
            ));
            col = col.child(card);
        }
        let name_field = self.designer_field(
            "new-font".into(),
            String::new(),
            "new token name",
            window,
            cx,
            |_, _, _| {},
        );
        col.child(
            section("Add a font token").child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .child(crate::kit_controls::text_field(&name_field, "Token name")),
                    )
                    .child(
                        c::control("designer-add-font", "Add", Kind::Secondary, true)
                            .debug_selector(|| "designer-add-font".into())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let name = name_field.read(cx).content().to_string();
                                if let Some(e) = ed(this) {
                                    this.designer.message = Some(match e.add_font_token(&name) {
                                        Ok(t) => (format!("Added font token “{t}”."), false),
                                        Err(err) => (err, true),
                                    });
                                }
                                name_field.update(cx, |f, cx| f.clear(cx));
                                cx.notify();
                            })),
                    ),
            ),
        )
        .into_any_element()
    }

    /// Family list where each option is set in its own typeface.
    fn designer_family_choice(
        &mut self,
        token: &str,
        current: &str,
        options: Vec<(String, String)>,
        cx: &mut Context<Self>,
        on_pick: Pick,
    ) -> AnyElement {
        let app = cx.entity().downgrade();
        crate::kit_controls::ChoiceControl::new(
            format!("designer-pick-family:{token}"),
            current,
            options
                .into_iter()
                .map(|(value, label)| {
                    let family = dc::gpui_family(&value, 400.);
                    let mut item = crate::kit_controls::Choice::new(value, label);
                    item.family = Some(family);
                    item
                })
                .collect(),
            move |value, _, cx| {
                let _ = app.update(cx, |this, cx| {
                    on_pick(this, value, cx);
                    cx.notify();
                });
            },
        )
        .into_any_element()
    }

    // ---------------------------------------------------------------- colors

    fn designer_colors_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tokens = self.designer.editor.as_ref().unwrap().color_tokens();
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(ui::meta("Shared colors for your widgets and backgrounds."));
        for (token, hex) in tokens.clone() {
            let t = token.clone();
            let field = self.designer_color(
                &format!("token:{token}"),
                Some(&hex),
                false,
                window,
                cx,
                pick(move |this, value, _| {
                    if let Some(editor) = ed(this) {
                        let _ = editor.set_color(&t, value);
                    }
                }),
            );
            col = col.child(label_row(token, field));
        }
        let name = self.designer_field(
            "new-color:name".into(),
            String::new(),
            "name",
            window,
            cx,
            |_, _, _| {},
        );
        let value = self.designer_field(
            "new-color:hex".into(),
            String::new(),
            "#RRGGBBAA",
            window,
            cx,
            |_, _, _| {},
        );
        let (n, v) = (name.clone(), value.clone());
        col = col.child(
            section("Add a color")
                .child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex_1()
                                .child(crate::kit_controls::text_field(&name, "Name")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .child(crate::kit_controls::text_field(&value, "#RRGGBBAA")),
                        ),
                )
                .child(
                    c::control("designer-add-color", "Add color", Kind::Secondary, true)
                        .debug_selector(|| "designer-add-color".into())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let (name, hex) = (
                                n.read(cx).content().to_string(),
                                v.read(cx).content().to_string(),
                            );
                            if let Some(e) = ed(this) {
                                this.designer.message = Some(match e.add_color(&name, &hex) {
                                    Ok(t) => (format!("Added color “{t}”."), false),
                                    Err(err) => (err, true),
                                });
                            }
                            n.update(cx, |f, cx| f.clear(cx));
                            v.update(cx, |f, cx| f.clear(cx));
                            cx.notify();
                        })),
                ),
        );
        let from = self
            .designer
            .picked
            .get("rename-color-from")
            .cloned()
            .filter(|t| tokens.iter().any(|(k, _)| k == t))
            .unwrap_or_else(|| tokens.first().map(|t| t.0.clone()).unwrap_or_default());
        let opts = tokens.iter().map(|(t, _)| (t.clone(), t.clone())).collect();
        let from_el = self.designer_choice(
            "rename-color",
            &from,
            opts,
            cx,
            pick(|this, v, _| {
                this.designer
                    .picked
                    .insert("rename-color-from".into(), v.into());
            }),
        );
        let to = self.designer_field(
            "rename-color:to".into(),
            String::new(),
            "new name",
            window,
            cx,
            |_, _, _| {},
        );
        let to2 = to.clone();
        col = col.child(
            section("Rename a color")
                .child(label_row("Color", from_el))
                .child(div().flex().gap(px(6.)).child(div().flex_1().child(crate::kit_controls::text_field(&to, "New name"))).child(c::control("designer-rename-color", "Rename", Kind::Secondary, true).debug_selector(|| "designer-rename-color".into()).on_click(cx.listener(move |this, _, _, cx| {
                    let new = to2.read(cx).content().to_string();
                    let old = from.clone();
                    if let Some(e) = ed(this) {
                        this.designer.message = Some(match e.rename_color(&old, &new) {
                            Ok(()) => (format!("Renamed “{old}” to “{}” everywhere it is used.", new.trim()), false),
                            Err(err) => (err, true),
                        });
                    }
                    to2.update(cx, |f, cx| f.clear(cx));
                    cx.notify();
                })))),
        );
        col.children(self.designer_message_small())
            .into_any_element()
    }

    fn designer_message_small(&self) -> Option<AnyElement> {
        self.designer.message.as_ref().map(|(text, error)| {
            ui::meta(text.clone())
                .text_color(rgb(if *error { ERROR } else { GREEN }))
                .into_any_element()
        })
    }

    // ---------------------------------------------------------------- background and sources

    fn designer_scene_tab(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.designer.editor.as_ref().unwrap();
        let bg = editor.background().clone();
        let surface = editor.surface.clone();
        let sources = editor.sources().to_vec();
        let set = |key: &'static str| {
            pick(move |this, v, cx| {
                let value = if v.is_empty() || v == "none" {
                    None
                } else {
                    Some(json!(v))
                };
                this.designer_edit(cx, |e| {
                    e.set_background(key, value, None);
                })
            })
        };
        let mut sec = section(&format!(
            "{} background",
            if surface == "home" {
                "Home"
            } else {
                "Screensaver"
            }
        ));
        let src = bg["source"].as_str().unwrap_or("").to_string();
        let opts = self.source_options();
        sec = sec.child(label_row(
            "Source",
            self.designer_choice("bg:source", &src, opts, cx, set("source")),
        ));
        let src_type = sources
            .iter()
            .find(|s| s["id"].as_str() == Some(src.as_str()))
            .and_then(|s| s["type"].as_str())
            .unwrap_or("");
        let image = matches!(src_type, "nasa" | "wikimedia" | "urls" | "feed" | "image");
        if image {
            sec = sec.child(label_row(
                "Fit",
                self.designer_choice(
                    "bg:fit",
                    bg["fit"].as_str().unwrap_or("cover"),
                    m::FITS
                        .iter()
                        .map(|v| (v.to_string(), v.to_string()))
                        .collect(),
                    cx,
                    set("fit"),
                ),
            ));
        }
        for (key, label, hint) in [
            ("scrim", "Scrim", "0–1"),
            ("vignette", "Vignette", "0–1"),
            ("blur", "Blur", "units"),
        ] {
            if key == "blur" && !image {
                continue;
            }
            let field = self.designer_number(
                format!("bg:{surface}:{key}"),
                num_text(&bg[key]),
                hint,
                window,
                cx,
                move |this, text, _| {
                    let value = if text.trim().is_empty() {
                        None
                    } else {
                        num(text)
                    };
                    if (value.is_some() || text.trim().is_empty())
                        && let Some(e) = ed(this)
                    {
                        e.set_background(key, value, Some(&format!("bg:{key}")));
                    }
                },
            );
            sec = sec.child(label_row(label, field));
        }
        sec = sec.child(label_row(
            "Scrim shape",
            self.designer_choice(
                "bg:gradient",
                bg["gradient"].as_str().unwrap_or("none"),
                m::GRADIENTS
                    .iter()
                    .map(|v| {
                        (
                            v.to_string(),
                            if *v == "none" {
                                "flat".to_string()
                            } else {
                                v.to_string()
                            },
                        )
                    })
                    .collect(),
                cx,
                set("gradient"),
            ),
        ));
        let scrim_color = bg["scrimColor"].as_str().map(String::from);
        sec = sec.child(label_row(
            "Scrim color",
            self.designer_color(
                "bg:scrimColor",
                scrim_color.as_deref(),
                true,
                window,
                cx,
                set("scrimColor"),
            ),
        ));
        if image {
            let tint = bg["tint"].as_str().map(String::from);
            sec = sec.child(label_row(
                "Tint",
                self.designer_color("bg:tint", tint.as_deref(), true, window, cx, set("tint")),
            ));
            let duo: Vec<String> = bg["duotone"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            for (i, label) in [(0usize, "Duotone dark"), (1, "Duotone light")] {
                let current = duo.get(i).cloned();
                let other = duo.get(1 - i).cloned();
                let el = self.designer_color(
                    &format!("bg:duotone:{i}"),
                    current.as_deref(),
                    true,
                    window,
                    cx,
                    pick(move |this, v, cx| {
                        let value = if v.is_empty() {
                            None
                        } else {
                            let o = other.clone().unwrap_or_else(|| {
                                if i == 0 {
                                    "#FFFFFFFF".into()
                                } else {
                                    "#000000FF".into()
                                }
                            });
                            Some(if i == 0 { json!([v, o]) } else { json!([o, v]) })
                        };
                        this.designer_edit(cx, |e| {
                            e.set_background("duotone", value, None);
                        })
                    }),
                );
                sec = sec.child(label_row(label, el));
            }
            let gray = bg["grayscale"].as_bool() == Some(true);
            sec = sec.child(self.designer_switch(
                "designer-bg-grayscale".into(),
                "Grayscale",
                gray,
                cx,
                move |this, cx| {
                    this.designer_edit(cx, |e| {
                        e.set_background("grayscale", (!gray).then_some(json!(true)), None);
                    })
                },
            ));
        } else {
            sec = sec.child(ui::meta(
                "Fit, tint, duotone, grayscale and blur apply to image sources only; they are hidden for this source.",
            ));
        }
        let sky_opts = vec![
            ("auto".into(), "Now".into()),
            ("6.5".into(), "Dawn".into()),
            ("12".into(), "Day".into()),
            ("18".into(), "Dusk".into()),
            ("23".into(), "Night".into()),
        ];
        let sky_current = self
            .designer
            .sky
            .map(|h| h.to_string())
            .unwrap_or_else(|| "auto".into());
        let sky_el = self.designer_choice(
            "sky-preview",
            &sky_current,
            sky_opts,
            cx,
            pick(|this, v, _| this.designer.sky = v.parse().ok()),
        );
        sec = sec.child(label_row("Canvas sky preview", sky_el)).child(ui::meta(
            "Preview only: this chooses the time shown on this canvas and is not saved in the design. Image sources show a placeholder here; the TV loads the real pictures.",
        ));
        let mut list = section("Sources").child(ui::meta(
            "Change a source's type to switch where background images come from.",
        ));
        for (index, s) in sources.iter().enumerate() {
            list = list.child(self.designer_source_card(index, s, window, cx));
        }
        let add_opts: Vec<(String, String)> = m::SOURCE_TYPES
            .iter()
            .map(|(t, d)| (t.to_string(), format!("{t} — {d}")))
            .collect();
        let add = self.designer_choice(
            "add-source",
            "",
            add_opts,
            cx,
            pick(|this, v, cx| {
                let mut id = None;
                this.designer_edit(cx, |e| id = Some(e.add_source(v)));
                this.designer.message = id.map(|id| {
                    (
                        format!("Added source “{id}”. Choose it as a background or image."),
                        false,
                    )
                });
            }),
        );
        list = list.child(label_row("Add source", add));
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(sec)
            .child(ui::divider())
            .child(list)
            .children(self.designer_message_small())
            .into_any_element()
    }

    fn designer_source_card(
        &mut self,
        index: usize,
        s: &Value,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = s["id"].as_str().unwrap_or("").to_string();
        let ty = s["type"].as_str().unwrap_or("").to_string();
        let mut card = div()
            .border_t_1()
            .border_color(rgb(pal().border))
            .pt(px(12.))
            .pb(px(4.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .debug_selector({
                let id = id.clone();
                move || format!("designer-source-{id}")
            });
        card = card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(section_title(id.clone())),
        );
        let opts = m::SOURCE_TYPES
            .iter()
            .map(|(t, d)| (t.to_string(), format!("{t} — {d}")))
            .collect();
        card = card.child(label_row(
            "Type",
            self.designer_choice(
                &format!("source:{id}:type"),
                &ty,
                opts,
                cx,
                pick(move |this, v, cx| {
                    this.designer_edit(cx, |e| {
                        e.set_source_type(index, v);
                    })
                }),
            ),
        ));
        let fields: &[(&str, &str, u8)] = match ty.as_str() {
            "nasa" => &[
                ("queries", "Searches", 2),
                ("intervalSeconds", "Every (s)", 1),
            ],
            "wikimedia" => &[("intervalSeconds", "Every (s)", 1)],
            "urls" => &[
                ("urls", "Image links", 2),
                ("intervalSeconds", "Every (s)", 1),
            ],
            "feed" => &[
                ("feedUrl", "Feed URL", 0),
                ("intervalSeconds", "Every (s)", 1),
            ],
            "image" => &[("url", "Image URL", 0)],
            "solid" => &[("color", "Color", 3)],
            "gradient" => &[("colors", "Colors", 2), ("angle", "Angle (°)", 1)],
            _ => &[],
        };
        for (key, label, kind) in fields.iter().copied() {
            let value = match kind {
                2 => list_text(&s[key]),
                1 => num_text(&s[key]),
                _ => s[key].as_str().unwrap_or("").to_string(),
            };
            let field = self.designer_typed(
                kind == 1,
                format!("source:{id}:{key}"),
                value,
                if kind == 2 { "comma separated" } else { "" },
                window,
                cx,
                move |this, text, _| {
                    let v = match kind {
                        2 => Some(list(text)),
                        1 => num(text),
                        3 => m::normalize_hex(text)
                            .filter(|_| text.trim().trim_start_matches('#').len() >= 6)
                            .map(Value::String),
                        _ => Some(json!(text.trim())),
                    };
                    if (v.is_some() || (kind == 1 && text.trim().is_empty()))
                        && let Some(e) = ed(this)
                    {
                        e.set_source_field(index, key, v, Some(&format!("source:{index}:{key}")));
                    }
                },
            );
            card = card.child(label_row(label, field));
        }
        if ty == "sky" {
            card = card.child(ui::meta(
                "Follows the sun at this design's location (Design tab).",
            ));
        }
        card = card.child(
            c::control(
                SharedString::from(format!("designer-remove-source-{id}")),
                "Remove source",
                Kind::Secondary,
                true,
            )
            .h(px(26.))
            .min_h(px(26.))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(e) = ed(this)
                    && let Err(err) = e.remove_source(index)
                {
                    this.designer.message = Some((err, true));
                }
                cx.notify();
            })),
        );
        card.into_any_element()
    }

    // ---------------------------------------------------------------- motion

    fn designer_motion_tab(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.designer.editor.as_ref().unwrap();
        let scope = self.designer.motion_scope;
        let surface = editor.surface.clone();
        let has_own = editor.doc()["surfaces"][&surface]["motion"].is_object();
        let motion = editor.motion(scope).clone();
        let scope_el = self.designer_choice(
            "motion-scope",
            if scope == MotionScope::Theme {
                "theme"
            } else {
                "surface"
            },
            vec![
                ("theme".into(), "Design".into()),
                ("surface".into(), "This surface".into()),
            ],
            cx,
            pick(|this, v, _| {
                this.designer.motion_scope = if v == "theme" {
                    MotionScope::Theme
                } else {
                    MotionScope::Surface
                };
            }),
        );
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(label_row("Edit motion for", scope_el));
        if scope == MotionScope::Surface && !has_own {
            return col
                .child(ui::meta(format!("The {surface} surface uses the design's motion. Give it its own to make, say, a calmer screensaver.")))
                .child(c::control("designer-own-motion", "Use separate motion here", Kind::Secondary, true).debug_selector(|| "designer-own-motion".into()).on_click(cx.listener(|this, _, _, cx| this.designer_edit(cx, |e| {
                    e.set_surface_motion_override(true);
                }))))
                .into_any_element();
        }
        let set = move |group: &'static str, key: &'static str| {
            pick(move |this, v, cx| {
                let value = if v.is_empty() { None } else { Some(json!(v)) };
                this.designer_edit(cx, |e| {
                    e.set_motion(scope, group, key, value, None);
                })
            })
        };
        let groups: [(&str, &str, &[(&str, &str)]); 3] = [
            ("entrance", "Entrance", &m::ENTRANCES),
            ("focus", "Focus", &m::FOCUS_TYPES),
            ("ambient", "Ambient background", &m::AMBIENTS),
        ];
        for (group, title, types) in groups {
            let current = motion[group]["type"]
                .as_str()
                .unwrap_or(if group == "focus" { "lift" } else { "none" })
                .to_string();
            let desc = types
                .iter()
                .find(|t| t.0 == current)
                .map(|t| t.1)
                .unwrap_or("");
            let opts = types
                .iter()
                .map(|(v, d)| (v.to_string(), format!("{v} — {d}")))
                .collect();
            let mut sec = section(title)
                .child(self.designer_choice(
                    &format!("motion:{group}:type"),
                    &current,
                    opts,
                    cx,
                    set(group, "type"),
                ))
                .child(ui::meta(desc.to_string()));
            if group == "entrance" && current == "none" {
                sec = sec.child(ui::meta(
                    "No entrance: duration, stagger and delay have no effect and are hidden.",
                ));
            }
            if group == "focus" && !matches!(current.as_str(), "lift" | "tilt") {
                sec = sec.child(ui::meta(
                    "This focus effect does not scale; the scale setting is hidden.",
                ));
            }
            let overlay = motion["ambient"]["overlay"]
                .as_str()
                .unwrap_or("none")
                .to_string();
            let nums: &[(&str, &str)] = match group {
                "entrance" => &[
                    ("durationMs", "Duration (ms)"),
                    ("staggerMs", "Stagger (ms)"),
                    ("delayMs", "Delay (ms)"),
                ],
                "focus" => &[("scale", "Scale"), ("durationMs", "Duration (ms)")],
                _ => &[
                    ("speed", "Speed"),
                    ("intensity", "Intensity"),
                    ("overlayIntensity", "Overlay amount"),
                ],
            };
            for (key, label) in nums.iter().copied() {
                if group == "entrance" && current == "none" {
                    continue;
                }
                if group == "focus"
                    && key == "scale"
                    && !matches!(current.as_str(), "lift" | "tilt")
                {
                    continue;
                }
                if group == "ambient" && key == "overlayIntensity" && overlay == "none" {
                    continue;
                }
                let field = self.designer_number(
                    format!("motion:{scope:?}:{surface}:{group}:{key}"),
                    num_text(&motion[group][key]),
                    "default",
                    window,
                    cx,
                    move |this, text, _| {
                        let value = if text.trim().is_empty() {
                            None
                        } else {
                            num(text)
                        };
                        if (value.is_some() || text.trim().is_empty())
                            && let Some(e) = ed(this)
                        {
                            e.set_motion(
                                scope,
                                group,
                                key,
                                value,
                                Some(&format!("motion:{group}:{key}")),
                            );
                        }
                    },
                );
                sec = sec.child(label_row(label, field));
            }
            if group == "focus"
                && matches!(current.as_str(), "glow" | "outline" | "underline" | "fill")
            {
                let color = motion["focus"]["color"].as_str().map(String::from);
                sec = sec.child(label_row(
                    "Focus color",
                    self.designer_color(
                        "motion:focus:color",
                        color.as_deref(),
                        true,
                        window,
                        cx,
                        set("focus", "color"),
                    ),
                ));
            }
            if group == "ambient" {
                let opts = m::OVERLAYS
                    .iter()
                    .map(|v| (v.to_string(), v.to_string()))
                    .collect();
                sec = sec.child(label_row(
                    "Overlay",
                    self.designer_choice(
                        "motion:ambient:overlay",
                        &overlay,
                        opts,
                        cx,
                        pick(move |this, v, cx| {
                            let value = (v != "none").then(|| json!(v));
                            this.designer_edit(cx, |e| {
                                e.set_motion(scope, "ambient", "overlay", value, None);
                            })
                        }),
                    ),
                ));
            }
            col = col.child(sec);
        }
        if scope == MotionScope::Surface {
            col = col.child(
                c::control(
                    "designer-drop-motion",
                    "Use the design's motion here",
                    Kind::Secondary,
                    true,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.designer_edit(cx, |e| {
                        e.set_surface_motion_override(false);
                    })
                })),
            );
        }
        col.child(ui::meta("The canvas shows one still frame of grain, scanlines, stars, fireflies and aurora. The TV animates them.")).into_any_element()
    }

    // ---------------------------------------------------------------- design details

    fn designer_design_tab(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.designer.editor.as_ref().unwrap();
        let doc = editor.doc().clone();
        let issues = editor.validate();
        let size = editor.compact_json().len();
        let mut sec = section("About this design");
        let name = self.designer_text(
            "meta:name".into(),
            doc["meta"]["name"].as_str().unwrap_or("").into(),
            "Design name",
            window,
            cx,
            |this, text, _| {
                if let Some(e) = ed(this) {
                    e.rename(text);
                }
            },
        );
        sec = sec.child(label_row("Name", name)).child(label_row(
            "Id",
            ui::meta(doc["meta"]["id"].as_str().unwrap_or("").to_string()),
        ));
        for (key, label) in [
            ("designer", "Designer"),
            ("inspiration", "Inspiration"),
            ("description", "Description"),
        ] {
            let field = self.designer_text(
                format!("meta:{key}"),
                doc["meta"][key].as_str().unwrap_or("").into(),
                "",
                window,
                cx,
                move |this, text, _| {
                    if let Some(e) = ed(this) {
                        e.set_meta(key, text);
                    }
                },
            );
            sec = sec.child(label_row(label, field));
        }
        let l = &doc["location"];
        let place = l["place"].as_str().unwrap_or("").to_string();
        let latitude = l["latitude"].as_f64();
        let longitude = l["longitude"].as_f64();
        let valid = latitude.is_some_and(|v| (-90.0..=90.0).contains(&v))
            && longitude.is_some_and(|v| (-180.0..=180.0).contains(&v));
        let units = l["units"].as_str().unwrap_or("celsius").to_string();
        let mut loc = section("Weather location")
            .child(ui::meta("Weather, forecast, sun, moon and sky use this place. Leave it blank to use this TV's weather settings; location widgets hide when neither exists."));
        let place_field = self.designer_text(
            "loc:place".into(),
            place.clone(),
            "City or place name",
            window,
            cx,
            |this, text, _| {
                let value = if text.trim().is_empty() {
                    None
                } else {
                    Some(json!(text))
                };
                if let Some(e) = ed(this) {
                    e.set_location("place", value, Some("loc:place"));
                }
            },
        );
        loc = loc.child(label_row("Place name", place_field));
        for (key, label, value) in [
            ("latitude", "Latitude", latitude),
            ("longitude", "Longitude", longitude),
        ] {
            let field = self.designer_number(
                format!("loc:{key}"),
                value.map(|v| v.to_string()).unwrap_or_default(),
                if key == "latitude" { "−90 to 90" } else { "−180 to 180" },
                window,
                cx,
                move |this, text, _| {
                    let value = if text.trim().is_empty() {
                        None
                    } else {
                        num(text)
                    };
                    if (value.is_some() || text.trim().is_empty())
                        && let Some(e) = ed(this)
                    {
                        e.set_location(key, value, Some(key));
                    }
                },
            );
            loc = loc.child(label_row(label, field));
        }
        loc = loc.child(label_row(
            "Units",
            self.designer_choice(
                "loc:units",
                &units,
                vec![
                    ("celsius".into(), "°C".into()),
                    ("fahrenheit".into(), "°F".into()),
                ],
                cx,
                pick(|this, v, cx| {
                    this.designer_edit(cx, |e| {
                        e.set_location("units", Some(json!(v)), None);
                    })
                }),
            ),
        ));
        let resolved = if !l.is_object() {
            "No design location: using this TV's weather settings when it has them.".to_string()
        } else if valid {
            format!(
                "Resolved: {} · {:.4}, {:.4} · {}",
                if place.trim().is_empty() {
                    "unnamed place"
                } else {
                    place.trim()
                },
                latitude.unwrap_or_default(),
                longitude.unwrap_or_default(),
                if units == "fahrenheit" { "°F" } else { "°C" }
            )
        } else {
            "Add valid coordinates, or remove the location to use this TV's weather settings."
                .to_string()
        };
        loc = loc.child(
            ui::meta(resolved).text_color(rgb(if l.is_object() && !valid {
                ACCENT
            } else {
                pal().text_3
            })),
        );
        let weather = self.tv_weather();
        let mut actions = div().flex().flex_wrap().gap(px(6.));
        if let Some((tv_place, tv_lat, tv_lon, tv_units, enabled)) = weather {
            let units_for_copy = tv_units.clone();
            let label = if tv_place.trim().is_empty() {
                "Use this TV's weather location".to_string()
            } else {
                format!("Use TV location · {}", tv_place.trim())
            };
            actions = actions.child(
                c::control("designer-use-tv-weather", label, Kind::Secondary, true)
                    .h(px(26.))
                    .min_h(px(26.))
                    .on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.designer_edit(cx, |e| {
                                e.set_location_place(&tv_place, tv_lat, tv_lon, &units_for_copy);
                            });
                        },
                    )),
            );
            loc = loc.child(actions).child(ui::meta(if enabled {
                format!(
                    "Copied from the live Home weather ({:.4}, {:.4} · {}) — a snapshot of this TV's setting, not a forecast.",
                    tv_lat, tv_lon, tv_units
                )
            } else {
                "Weather is switched off on the TV, but its stored coordinates can still be copied."
                    .to_string()
            }));
        } else {
            let demo = self.runtime.state().demo;
            actions = actions.child(
                c::control(
                    "designer-use-tv-weather",
                    "Use this TV's weather location",
                    Kind::Secondary,
                    false,
                )
                .h(px(26.))
                .min_h(px(26.)),
            );
            loc = loc.child(actions).child(ui::meta(if demo {
                "Connect a real TV to copy its live weather location. Preview mode has no TV weather."
            } else {
                "No weather location is stored on this TV yet. Enter coordinates here, or set weather on the TV first."
            }));
        }
        loc = loc.child(
            c::control(
                "designer-clear-location",
                "Clear design location",
                Kind::Secondary,
                l.is_object(),
            )
            .h(px(26.))
            .min_h(px(26.))
            .on_click(cx.listener(|this, _, _, cx| {
                this.designer_edit(cx, |e| {
                    e.clear_location();
                })
            })),
        );
        let mut motif = section("Motif cards on this TV").child(ui::meta(
            "Static cards Motif wrote into this TV's live Home. They are separate from design widgets, so edit them where they live: Home screen → Cards Motif wrote.",
        ));
        let cards = {
            let home = self.connected_data.home.lock().unwrap();
            match home.as_ref() {
                Some(Ok(value)) => Some(crate::motif_cards::parse(&value["layout"])),
                Some(Err(_)) => None,
                None => None,
            }
        };
        if let Some(cards) = cards {
            if cards.is_empty() {
                motif = motif.child(ui::meta("No Motif cards are stored on this TV."));
            }
            for card in cards.iter().take(3) {
                motif = motif.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(11.))
                                .line_height(px(14.))
                                .text_color(rgb(pal().text_1))
                                .truncate()
                                .child(self.private_text(&card.title)),
                        )
                        .child(
                            div()
                                .text_size(px(10.))
                                .line_height(px(13.))
                                .text_color(rgb(pal().text_3))
                                .truncate()
                                .child(self.private_text(&card.text)),
                        ),
                );
            }
        } else if self.runtime.state().demo {
            motif = motif.child(ui::meta("Preview shows sample cards on the Home screen."));
        }
        motif = motif.child(
            c::control(
                "designer-edit-motif-cards",
                "Edit cards on Home screen",
                Kind::Secondary,
                true,
            )
            .debug_selector(|| "designer-edit-motif-cards".into())
            .on_click(cx.listener(|this, _, window, cx| {
                window.dispatch_action(
                    Box::new(Navigate {
                        page: studio::Page::HomeScreen,
                    }),
                    cx,
                );
                this.designer.message = Some((
                    "Cards Motif wrote are edited on the Home screen, where the live Home cards live."
                        .into(),
                    false,
                ));
                cx.notify();
            })),
        );
        let mut check = section("Check")
            .child(ui::meta(format!("{:.1} KB", size as f32 / 1024.)));
        if issues.is_empty() {
            check = check.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(ui::icon(glyph::Check).text_color(rgb(GREEN)))
                    .child(ui::meta("Ready for the TV.")),
            );
        }
        for issue in issues {
            let error = issue.level == m::Level::Error;
            check = check.child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        ui::icon(if error {
                            glyph::TriangleAlert
                        } else {
                            glyph::Info
                        })
                        .text_color(rgb(if error {
                            ERROR
                        } else {
                            pal().text_3
                        })),
                    )
                    .child(ui::meta(issue.text).flex_1()),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(sec)
            .child(ui::divider())
            .child(loc)
            .child(ui::divider())
            .child(motif)
            .child(ui::divider())
            .child(check)
            .into_any_element()
    }
}

/// Group heading for a card-control property, in inspector order.
fn prop_group(name: &str) -> Option<&'static str> {
    match name {
        "bodyOpacity" | "backdropBlur" => Some("Glass"),
        "showIcon" | "showTitle" | "tileCaption" | "showIndexBadge" => Some("Visibility"),
        "iconSize" | "titleSize" | "captionSize" | "iconOffsetX" | "iconOffsetY" | "titleOffsetX"
        | "titleOffsetY" | "captionOffsetX" | "captionOffsetY" | "titleMaxLines"
        | "titleLineSpacing" => Some("Sizing and placement"),
        "footerRuleInset" | "footerRuleThickness" | "footerRuleColor" | "footerRuleOpacity" => {
            Some("Separator")
        }
        "sideShade" | "sideShadeOpacity" | "sideShadeExtent" => Some("Side shade"),
        "reflection" | "reflectionHeight" | "reflectionGap" | "reflectionOpacity" | "rim"
        | "rimOpacity" | "watermark" | "watermarkOpacity" | "watermarkAngle" | "watermarkSize"
        | "watermarkX" | "watermarkY" | "hexOrnament" | "hexOpacity" | "hexColor" | "hexSize"
        | "art" | "artHeight" | "artOpacity" | "artDissolve" | "titleShadow"
        | "titleShadowOpacity" => Some("Decoration"),
        _ => None,
    }
}

/// Numeric bounds for card controls; the third value marks `-1` as automatic.
fn prop_bounds(name: &str) -> Option<(f64, f64, bool)> {
    match name {
        "titleSize" => Some((0., 300., false)),
        "captionSize" => Some((0., 200., false)),
        "iconOffsetX" | "iconOffsetY" => Some((-100., 100., false)),
        "titleOffsetX" | "titleOffsetY" | "captionOffsetX" | "captionOffsetY" => {
            Some((-200., 200., false))
        }
        "titleMaxLines" => Some((0., 4., false)),
        "titleLineSpacing" => Some((0., 2., true)),
        "footerRuleThickness" => Some((0., 12., false)),
        "footerRuleOpacity" => Some((0., 1., false)),
        "sideShadeOpacity" => Some((0., 1., false)),
        "sideShadeExtent" => Some((0.2, 1., false)),
        "reflectionHeight" => Some((0., 0.5, true)),
        "reflectionGap" => Some((0., 100., true)),
        "reflectionOpacity" => Some((0., 1., false)),
        "rimOpacity" => Some((0., 1., false)),
        "watermarkOpacity" => Some((0., 1., false)),
        "watermarkAngle" => Some((-180., 180., false)),
        "watermarkSize" => Some((0.05, 1., false)),
        "watermarkX" | "watermarkY" => Some((-0.5, 1.5, false)),
        "hexOpacity" => Some((0., 1., false)),
        "hexSize" => Some((0.02, 0.3, false)),
        "artHeight" | "artOpacity" | "artDissolve" | "titleShadowOpacity" => Some((0., 1., false)),
        _ => None,
    }
}

fn prop_label(name: &str) -> String {
    match name {
        "limit" => return "Number of apps".into(),
        "columns" => return "Columns (0 = auto)".into(),
        "rows" => return "Rows (0 = fit)".into(),
        "showAll" => return "Show every app".into(),
        "showLabels" => return "Show labels".into(),
        "showIndexBadge" => return "Show index badge".into(),
        "showIcon" => return "Show app icon".into(),
        "showTitle" => return "Show title".into(),
        "titleSize" => return "Title size".into(),
        "captionSize" => return "Caption size".into(),
        "iconOffsetX" => return "Icon offset X".into(),
        "iconOffsetY" => return "Icon offset Y".into(),
        "titleOffsetX" => return "Title offset X".into(),
        "titleOffsetY" => return "Title offset Y".into(),
        "captionOffsetX" => return "Caption offset X".into(),
        "captionOffsetY" => return "Caption offset Y".into(),
        "titleMaxLines" => return "Title lines (0 = auto)".into(),
        "titleLineSpacing" => return "Title line spacing (-1 = auto)".into(),
        "footerRuleInset" => return "Footer rule inset".into(),
        "footerRuleThickness" => return "Rule thickness".into(),
        "footerRuleColor" => return "Rule colour".into(),
        "footerRuleOpacity" => return "Rule opacity".into(),
        "sideShade" => return "Side shading".into(),
        "sideShadeOpacity" => return "Shading opacity".into(),
        "sideShadeExtent" => return "Shading extent".into(),
        "reflection" => return "Floor reflection".into(),
        "reflectionHeight" => return "Reflection height (-1 = auto)".into(),
        "reflectionGap" => return "Reflection gap (-1 = auto)".into(),
        "reflectionOpacity" => return "Reflection opacity".into(),
        "rim" => return "Rim light".into(),
        "rimOpacity" => return "Rim opacity".into(),
        "watermark" => return "Watermark".into(),
        "watermarkOpacity" => return "Watermark opacity".into(),
        "watermarkAngle" => return "Watermark angle".into(),
        "watermarkSize" => return "Watermark size".into(),
        "watermarkX" => return "Watermark X".into(),
        "watermarkY" => return "Watermark Y".into(),
        "hexOrnament" => return "Hex ornament".into(),
        "hexOpacity" => return "Hex opacity".into(),
        "hexColor" => return "Hex colour".into(),
        "hexSize" => return "Hex size".into(),
        "art" => return "Key art".into(),
        "artHeight" => return "Art height".into(),
        "artOpacity" => return "Art opacity".into(),
        "artDissolve" => return "Art dissolve".into(),
        "titleShadow" => return "Title shadow".into(),
        "titleShadowOpacity" => return "Title shadow opacity".into(),
        "bodyOpacity" => return "Body opacity".into(),
        "backdropBlur" => return "Backdrop blur".into(),
        "tileStyle" => return "Tile style".into(),
        "iconSize" => return "Icon size".into(),
        "spacing" => return "Spacing".into(),
        "palette" => return "Swatch palette".into(),
        "exclude" => return "Leave out".into(),
        "maxLines" => return "Maximum lines".into(),
        "minMagnitude" => return "Minimum magnitude".into(),
        "animateIcons" => return "Animate weather icon".into(),
        _ => {}
    }
    let mut out = String::new();
    for (i, ch) in name.chars().enumerate() {
        if ch.is_uppercase() {
            out.push(' ');
            out.extend(ch.to_lowercase());
        } else if i == 0 {
            out.extend(ch.to_uppercase());
        } else {
            out.push(ch);
        }
    }
    out
}
