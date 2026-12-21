//! Inspector customization; UI-only changes stay local until explicit confirmation.
use super::*;
use components::{self as c, ButtonKind as Kind};
pub fn matching_preset(state: &State) -> Option<usize> {
    (0..3).find(|&preset| {
        state.categories.iter().all(|category| {
            let selected = match preset {
                0 => ["home", "manufacturer_content"].contains(&category.id.as_str()),
                1 => ["home", "telemetry", "manufacturer_content", "preloaded"]
                    .contains(&category.id.as_str()),
                _ => [
                    "home",
                    "telemetry",
                    "manufacturer_content",
                    "preloaded",
                    "background",
                ]
                .contains(&category.id.as_str()),
            };
            category.enabled == selected
                && category
                    .entries
                    .iter()
                    .all(|entry| entry.enabled == (!entry.unknown && category.id != "ask_first"))
        })
    })
}
pub(super) fn backup_status(state: &State) -> &'static str {
    if state.phase == Phase::Restoring {
        "Restoring your original home and settings."
    } else if state.snapshot_available && state.busy {
        "Your backup is saved. Wait for the current task to finish."
    } else if state.snapshot_available {
        "Your original home and settings are saved on this computer."
    } else if state.busy {
        "Wait for the current task to finish."
    } else {
        "No saved backup is available on this computer."
    }
}
impl TvApp {
    pub(super) fn ensure_choice_focus(&mut self, state: &State, cx: &mut Context<Self>) {
        let rows = state
            .categories
            .iter()
            .map(|c| c.entries.len())
            .max()
            .unwrap_or(0)
            .max(state.categories.len())
            .max(1);
        // Grow without replacing existing handles, so rerenders retain row identity.
        self.row_focus
            .resize_with(rows.max(self.row_focus.len()), || {
                cx.focus_handle().tab_stop(true)
            });
    }
    pub(super) fn custom_category_indices(&self, state: &State) -> Vec<usize> {
        state
            .categories
            .iter()
            .enumerate()
            .filter(|(_, category)| {
                self.app_categories
                    || self.advanced
                    || !["unknown", "ask_first"].contains(&category.id.as_str())
            })
            .map(|(index, _)| index)
            .collect()
    }
    pub(super) fn reset_custom_scroll(&mut self) {
        self.last_choice_focus = None;
        self.custom_scroll.set_offset(point(px(0.), px(0.)));
    }
    pub(super) fn customize_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_category.take().is_none() {
            if self.app_categories {
                self.app_categories = false;
            } else {
                self.customize = false;
                self.studio.page = crate::studio::Page::Home;
            }
        }
        self.reset_custom_scroll();
        if self.customize {
            self.row_focus[0].focus(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn cleanup_styles(&self, state: &State, _cx: &Context<Self>) -> impl IntoElement {
        let selected = matching_preset(state);
        div()
            .flex()
            .h(px(32.))
            .p(px(2.))
            .rounded(px(8.))
            .bg(crate::window_effects::surface(pal().surface_0))
            .border(px(hairline()))
            .border_color(rgb(pal().border))
            .children(
                ["Light", "Clean", "Max"]
                    .iter()
                    .enumerate()
                    .map(|(index, label)| {
                        c::segment(("preset", index), *label, selected == Some(index))
                            .on_click(trigger(ChoosePreset { index }))
                    }),
            )
            .when(selected.is_none(), |d| {
                d.child(c::segment("custom-preset", "Custom", true))
            })
    }
    pub(super) fn customize_panel(
        &self,
        state: &State,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let count = selected_count(state);
        let changes = count;
        let category = self.selected_category.and_then(|i| state.categories.get(i));
        let enabled =
            !state.busy && ((state.demo && !state.devices.is_empty()) || state.inventory_ready());
        let custom = matching_preset(state).is_none();
        let mut rows = Vec::new();
        if state.busy {
            for _ in 0..3 {
                rows.push(
                    div()
                        .h(px(56.))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .w(px(200.))
                                .h(px(13.))
                                .rounded(px(4.))
                                .bg(crate::window_effects::surface(pal().surface_2)),
                        )
                        .child(
                            div()
                                .w(px(260.))
                                .h(px(12.))
                                .rounded(px(4.))
                                .bg(crate::window_effects::surface(pal().surface_2)),
                        )
                        .into_any_element(),
                );
            }
        } else if let Some(category) = category {
            for (index, entry) in category.entries.iter().enumerate() {
                let id = entry.id.clone();
                let hover_key = motion_key(("entry", index).into());
                let hovered = category.id.clone();
                let on = category.enabled && entry.enabled;
                let entry_enabled = enabled && !entry.already_disabled;
                rows.push(
                    c::option_row(
                        ("entry", index),
                        self.private_text(&entry.name),
                        self.private_text(&entry.explanation),
                        on,
                        entry_enabled,
                        (
                            entry.unknown || category.id == "ask_first",
                            entry.already_disabled,
                        ),
                        &self.row_focus[index],
                        ToggleEntry { id: id.clone(), enabled: !on },
                    )
                    .debug_selector(move || format!("app-entry-{index}"))
                    .on_hover(cx.listener(move |this, over, _, cx| {
                        hover_control(&hover_key, *over, cx);
                        this.hovered_choice = if *over { Some(hovered.clone()) } else { None };
                        cx.notify();
                    }))
                    .into_any_element(),
                );
            }
        } else {
            for (index, source_index) in self.custom_category_indices(state).into_iter().enumerate()
            {
                let category = &state.categories[source_index];
                if category.id == "dns" && !self.app_categories {
                    rows.push(
                        c::category_link(
                            ("category", index),
                            "Ads and tracking",
                            "Configure services and Private DNS",
                            enabled,
                            &self.row_focus[index],
                        )
                        .on_click(move |_, w, cx| {
                            if enabled {
                                w.dispatch_action(Box::new(CleanupOpen), cx);
                            }
                        })
                        .into_any_element(),
                    );
                    continue;
                }
                if self.app_categories {
                    rows.push(
                        c::category_link(
                            ("app-category", source_index),
                            category_name(&category.id),
                            format!("{} apps", category.entries.len()),
                            enabled,
                            &self.row_focus[index],
                        )
                        .debug_selector(move || format!("app-category-{source_index}"))
                        .on_click({
                            let id = category.id.clone();
                            move |_, w, cx| {
                                if enabled {
                                    w.dispatch_action(
                                        Box::new(ExpandCategory { id: id.clone() }),
                                        cx,
                                    );
                                }
                            }
                        })
                        .into_any_element(),
                    );
                    continue;
                }
                let id = category.id.clone();
                let hover_key = motion_key(("category", index).into());
                let hovered = id.clone();
                let on = category.enabled;
                rows.push(
                    c::option_row(
                        ("category", index),
                        category_name(&category.id),
                        self.private_text(if category_description(&category.id).is_empty() {
                            category.explanation.as_str()
                        } else {
                            category_description(&category.id)
                        }),
                        on,
                        enabled,
                        (
                            ["dns", "ask_first", "unknown"].contains(&category.id.as_str()),
                            false,
                        ),
                        &self.row_focus[index],
                        ToggleCategory { id: id.clone(), enabled: !on },
                    )
                    .on_hover(cx.listener(move |this, over, _, cx| {
                        hover_control(&hover_key, *over, cx);
                        this.hovered_choice = if *over { Some(hovered.clone()) } else { None };
                        cx.notify();
                    }))
                    .into_any_element(),
                );
            }
        }
        if rows.is_empty() {
            rows.push(muted("Nothing to change here.").into_any_element());
        }
        div()
            .h_full()
            .flex()
            .flex_col()
            .min_h_0()
            .child(
                div()
                    .h(px(40.))
                    .flex_shrink_0()
                    .px(px(PANEL_PAD))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(category.is_some() || self.app_categories, |d| {
                        d.child(
                            c::icon_button("category-back", c::BACK, "Back", "Esc")
                                .on_click(trigger(CustomizeBack)),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(15.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(
                                category
                                    .map(|c| self.private_text(&c.title))
                                    .unwrap_or_else(|| {
                                        if self.app_categories {
                                            "Every app".into()
                                        } else {
                                            "Customize".into()
                                        }
                                    }),
                            ),
                    )
                    .when(category.is_none() && !self.app_categories, |d| {
                        d.child(c::action(
                            "custom-styles",
                            "Home styles",
                            Kind::Ghost,
                            !state.busy,
                            OpenStyles,
                        ))
                        .child(
                            c::icon_button("customize-close", c::CLOSE, "Close", "Esc")
                                .on_click(trigger(Customize)),
                        )
                    }),
            )
            .child(
                div()
                    .px(px(PANEL_PAD))
                    .pb(px(12.))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(rgb(pal().text_2))
                            .child(format!(
                                "{count} {} to turn off · undo anytime",
                                if count == 1 { "app" } else { "apps" }
                            )),
                    )
                    .when(category.is_none() && !self.app_categories, |d| {
                        d.child(self.cleanup_styles(state, cx)).child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .text_color(rgb(pal().text_3))
                                .child(match matching_preset(state) {
                                    Some(0) => "Light: hides sponsored Home content.",
                                    Some(1) => "Clean: removes ads and tracking. Keeps your apps.",
                                    Some(_) => "Max: also turns off background apps.",
                                    None => "Custom: your own cleanup choices.",
                                }),
                        )
                    })
                    .when(!enabled && !state.busy, |d| {
                        d.child(muted("Connect your TV to change these"))
                    })
                    .when(state.phase == Phase::Error, |d| {
                        d.child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .text_color(rgb(ERROR))
                                .child("Could not refresh these choices. Try again."),
                        )
                        .child(c::action(
                            "custom-retry",
                            "Try again",
                            Kind::Ghost,
                            true,
                            Detect,
                        ))
                    })
                    .child(small_caps(if category.is_some() {
                        "Apps in this category"
                    } else if self.app_categories {
                        "Choose an app category"
                    } else {
                        "What to turn off"
                    })),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .group("custom-options")
                    .child(
                        div()
                            .id("custom-options")
                            .h_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.custom_scroll)
                            .px(px(12.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .children(rows),
                    )
                    .child(self.custom_scrollbar()),
            )
            .when(category.is_none() && !self.app_categories, |d| {
                d.child(
                    c::control("show-every-app", "Show every app", Kind::Ghost, enabled)
                        .debug_selector(|| "show-every-app".into())
                        .mx(px(16.))
                        .my(px(8.))
                        .justify_between()
                        .child(chrome::line_icon(c::FORWARD))
                        .on_click(move |_, window, cx| {
                            if enabled {
                                window.dispatch_action(Box::new(BrowseApps), cx);
                            }
                        }),
                )
            })
            .child(
                div()
                    .flex_shrink_0()
                    .border_t(px(hairline()))
                    .border_color(rgb(pal().border))
                    .p(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(rgb(pal().text_2))
                            .child(format!("{changes} changes")),
                    )
                    .when(custom, |d| {
                        d.child(
                            c::action(
                                "reset-clean",
                                "Reset to Clean",
                                Kind::Ghost,
                                enabled,
                                ChoosePreset { index: 1 },
                            )
                            .px(px(4.))
                            .text_size(px(12.))
                            .line_height(px(16.)),
                        )
                    })
                    .child(
                        c::action(
                            "customize-apply",
                            "Apply changes",
                            Kind::Primary,
                            enabled,
                            ReviewChanges,
                        )
                        .debug_selector(|| "customize-review".into())
                        .px(px(8.)),
                    ),
            )
    }
    fn custom_scrollbar(&self) -> impl IntoElement {
        c::scrollbar(&self.custom_scroll, "custom-options")
    }
    pub(super) fn cleanup_preview(&self, state: &State) -> impl IntoElement {
        let hovered = self.hovered_choice.as_deref();
        let count = selected_count(state);
        let selected = |id: &str| state.categories.iter().any(|c| c.id == id && c.enabled);
        // Scrolls inside the fixed 16:9 frame, so every region stays reachable at
        // the minimum window size without shrinking the type.
        div()
            .id("cleanup-preview")
            .absolute()
            .inset_0()
            .overflow_y_scroll()
            .bg(rgb(pal().preview))
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(20.))
                            .line_height(px(28.))
                            .font_weight(FontWeight::MEDIUM)
                            .child("Home"),
                    )
                    .child(
                        preview_chip()
                            .px(px(8.))
                            .h(px(24.))
                            .text_size(px(11.))
                            .line_height(px(22.))
                            .child(format!("Preview · {count} changes")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .opacity(if hovered.is_some() { 0.5 } else { 1. })
                    .child(small_caps("Your apps"))
                    .child(div().flex().gap(px(8.)).children(
                        ["Video", "Music", "Photos", "Games"].map(|name| {
                            div()
                                .w(px(96.))
                                .h(px(56.))
                                .rounded(px(6.))
                                .bg(crate::window_effects::surface(pal().surface_2))
                                .border(px(hairline()))
                                .border_color(rgb(pal().border))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(13.))
                                .line_height(px(20.))
                                .child(name)
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(preview_region(
                        "home",
                        "Sponsored",
                        ["Featured show", "New releases"],
                        selected("home"),
                        hovered,
                    ))
                    .child(preview_region(
                        "manufacturer_content",
                        "From your TV maker",
                        ["TV picks", "Explore"],
                        selected("manufacturer_content"),
                        hovered,
                    ))
                    .child(preview_region(
                        "preloaded",
                        "Bundled apps",
                        ["TV store", "TV extras"],
                        selected("preloaded"),
                        hovered,
                    ))
                    .child(preview_region(
                        "background",
                        "Continue watching",
                        ["Recent video", "Next episode"],
                        selected("background"),
                        hovered,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .opacity(if hovered.is_some() && hovered != Some("telemetry") {
                        0.5
                    } else {
                        1.
                    })
                    .child(chrome::line_icon(chrome::SHIELD_ICON).text_color(rgb(pal().text_3)))
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(rgb(pal().text_2))
                            .child(if selected("telemetry") {
                                "Viewing data sharing is off"
                            } else {
                                "Viewing data sharing is on"
                            }),
                    )
                    .when(hovered == Some("telemetry"), |d| {
                        d.border_2()
                            .border_color(alpha(ACCENT, 0.6))
                            .rounded(px(6.))
                    }),
            )
    }
}
fn category_description(id: &str) -> &'static str {
    match id {
        "home" => "Hides sponsored rows and banners.",
        "telemetry" => "Stops viewing data being sent to the TV maker.",
        "manufacturer_content" => "Hides promotional content from the TV maker.",
        "background" => "Stops services you do not use from running.",
        "preloaded" => "Turns off bundled apps you did not install.",
        "dns" => "Blocks ad servers. A few apps may break.",
        "ask_first" => "Review apps that other features may depend on.",
        _ => "Review apps that Remotif does not recognize.",
    }
}

fn preview_region(
    id: &str,
    label: &str,
    tiles: [&str; 2],
    removed: bool,
    hovered: Option<&str>,
) -> impl IntoElement {
    let highlight = hovered == Some(id);
    let dim = hovered.is_some() && !highlight;
    let shown = !removed || highlight;
    let identity = format!("preview-{id}-{shown}");
    div()
        .h(px(if shown { 64. } else { 0. }))
        .min_h_0()
        .flex_shrink_0()
        .overflow_hidden()
        .when(shown, |d| {
            d.border(px(if highlight { 2. } else { hairline() }))
                .border_color(if highlight {
                    alpha(ACCENT, 0.6)
                } else {
                    rgb(pal().border).into()
                })
        })
        .rounded(px(6.))
        .bg(crate::window_effects::surface(pal().surface_1))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
        .opacity(if dim { 0.5 } else { 1. })
        .child(
            div()
                .w(px(132.))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(rgb(pal().text_2))
                        .child(label.to_owned()),
                )
                .when(removed, |d| {
                    d.child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .text_color(rgb(pal().text_3))
                            .child("Hidden by your choices"),
                    )
                }),
        )
        .children(tiles.map(|tile| {
            div()
                .flex_1()
                .h(px(40.))
                .rounded(px(6.))
                .bg(crate::window_effects::surface(pal().surface_2))
                .flex()
                .items_center()
                .px(px(12.))
                .text_size(px(13.))
                .line_height(px(20.))
                .child(tile.to_owned())
        }))
        .with_animation(
            ElementId::Name(identity.into()),
            Animation::new(Duration::from_millis(160)).with_easing(|t| 1. - (1. - t).powi(3)),
            move |d, t| {
                d.h(px(64. * if shown { t } else { 1. - t }))
                    .opacity((if shown { t } else { 1. - t }) * if dim { 0.5 } else { 1. })
            },
        )
}
