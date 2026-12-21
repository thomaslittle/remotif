//! TVs this computer can see. No second set is invented.
use super::*;

impl TvApp {
    pub(super) fn devices_page(
        &mut self,
        state: &State,
        frame: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(if frame.compact { 12. } else { 16. }))
            .child(ui::page_header(
                "TV",
                "TVs",
                "Only a TV this computer can see is listed. Changes go to the connected one.",
                frame.display,
                Some(
                    components::action(
                        "devices-add",
                        "Add a TV",
                        components::ButtonKind::Secondary,
                        true,
                        AddTv,
                    )
                    .child(ui::icon(glyph::Plus))
                    .into_any_element(),
                ),
            ))
            .child(
                ui::card()
                    .p(px(8.))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .children(state.devices.iter().enumerate().map(|(index, tv)| {
                        let selected = self.studio.selected_tv == index;
                        let connected = tv.state == "device";
                        ui::row(
                            ("tv", index),
                            Some(glyph::Tv),
                            self.private_text(&tv.name),
                            if state.demo {
                                "Demo TV · sample data"
                            } else if connected {
                                "Connected"
                            } else {
                                "Not connected"
                            },
                        )
                        .when(selected, |d| d.bg(rgb(pal().amber_tint)))
                        .cursor_pointer()
                        .when(state.selected_device == Some(index), |d| {
                            d.child(ui::badge("Current", ui::Tone::Success))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.studio.selected_tv = index;
                            cx.notify();
                        }))
                    })),
            )
            .child(self.second_monitor_card(self.selected_tv(&self.runtime.state()).map(|tv| tv.id.clone()), cx))
            .child(self.device_controls_panel(state,cx))
            .child(self.community_notes(cx))
            .into_any_element()
    }

    fn community_notes(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let catalog = match tvadb::knowledge::catalog() {
            Ok(catalog) => catalog,
            Err(message) => {
                return ui::card()
                    .p(px(16.))
                    .child(ui::body(message))
                    .into_any_element();
            }
        };
        let owner = cx.entity().downgrade();
        let choices = std::iter::once(crate::kit_controls::Choice::new(
            "",
            "Choose a model report…",
        ))
        .chain(
            catalog
                .profiles
                .iter()
                .map(|profile| crate::kit_controls::Choice::new(&profile.id, &profile.title)
                    .with_search_terms(format!("{}\n{}",profile.path,profile.text))),
        )
        .collect();
        let chooser = crate::kit_controls::ChoiceControl::new(
            "knowledge-model",
            &self.knowledge_profile,
            choices,
            move |value, _, cx| {
                let _ = owner.update(cx, |this, cx| {
                    this.knowledge_profile = value.to_owned();
                    this.knowledge_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                });
            },
        );
        let selected = catalog.profile(&self.knowledge_profile);
        let mut card = ui::card().p(px(16.)).min_w_0().min_h_0().flex_1().flex().flex_col().gap(px(10.))
            .child(ui::heading("Community device notes"))
            .child(ui::body(format!("{} CleanYourTV reports · {} · read-only", catalog.profiles.len(), catalog.upstream.commit_date.split('T').next().unwrap_or_default())))
            .child(ui::meta("Search by model, OS or firmware. Compare the build with your TV. These notes do not select apps or change your TV.").line_clamp(3))
            .child(chooser);
        if let Some(profile) = selected {
            let source = profile.source.clone();
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(ui::meta("Community report · not tested by Remotif"))
                    .child(
                        components::control(
                            "knowledge-original",
                            "View original ↗",
                            components::ButtonKind::Secondary,
                            true,
                        )
                        .on_click(move |_, _, cx| cx.open_url(&source)),
                    ),
            );
        }
        let content = selected.map_or(
            "Pick a report above to read it in full. A setup that works on one firmware may not work on another, and nothing here changes your TV or your cleanup plan.",
            |profile|profile.text.as_str(),
        );
        let source_pane = div()
            .id("knowledge-source")
            .relative()
            .min_w_0()
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&self.knowledge_scroll)
            .p(px(14.))
            .bg(crate::window_effects::surface(pal().surface_2))
            .rounded(px(6.))
            .child(ui::body(content.to_owned()).w_full().min_w_0());
        #[cfg(debug_assertions)]
        let source_pane = source_pane.when(crate::e2e::enabled(), |d| {
            d.child(crate::kit_e2e::bounds_probe("knowledge-source".into()))
        });
        card.child(source_pane)
            .child(
                components::control(
                    "knowledge-site",
                    "Explore CleanYourTV ↗",
                    components::ButtonKind::Secondary,
                    true,
                )
                .on_click(|_, _, cx| cx.open_url("https://cleanyour.tv/")),
            )
            .child(ui::meta(format!(
                "Gathin & CleanYourTV contributors · MIT · {}",
                &catalog.upstream.commit[..7]
            )))
            .into_any_element()
    }

    pub(super) fn devices_inspector(&self, state: &State) -> AnyElement {
        let index = self.studio.selected_tv;
        let real = state.devices.get(index);
        let (name, detail) = match real {
            Some(tv) => (
                self.private_text(&tv.name),
                if state.demo {
                    "Demo TV · nothing is connected"
                } else if tv.state == "device" {
                    "Connected to this computer"
                } else {
                    "Not connected"
                }
                .to_owned(),
            ),
            None => (
                "No other TV".into(),
                "This computer does not see a second TV.".into(),
            ),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(ui::eyebrow("TV"))
            .child(ui::heading(name))
            .child(ui::body(detail))
            .child(ui::divider())
            // Preset and launcher values were studio baselines ("Clean",
            // "Google TV"), not read from this TV, so they are not shown.
            .child(ui::meta(
                "A setup is sent only to the connected TV. Another set appears here after it is paired.",
            ))
            .into_any_element()
    }
}
