//! Hallmark · native inspector · existing warm Outfit tokens · no enrichment.
//! Hierarchy: installed apps / inspectable plan / confirmation / exact undo.
//! Hallmark · pre-emit critique: P4 H4 E4 S5 R4 V4.
use super::*;
use components::{self as c, ButtonKind as Kind};
impl TvApp {
    pub(super) fn ensure_debloat_focus(
        &mut self,
        state: &State,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.debloat_open || state.debloat.plan.is_some() {
            self.last_debloat_focus = None;
            return;
        }
        let rows = state.debloat.inventory.as_ref().map_or(0, |i| {
            i.apps.iter().filter(|app| app.blocked.is_none()).count()
        });
        self.debloat_focus
            .resize_with(rows.max(self.debloat_focus.len()), || {
                cx.focus_handle().tab_stop(true)
            });
        if let Some(index) = self
            .debloat_focus
            .iter()
            .take(rows)
            .position(|f| f.is_focused(window))
            && self.last_debloat_focus != Some(index)
        {
            self.debloat_scroll.scroll_to_item(index);
            self.last_debloat_focus = Some(index);
        }
    }
    pub(super) fn debloat_panel(&self, state: &State, _cx: &mut Context<Self>) -> impl IntoElement {
        let d = &state.debloat;
        let current = state.selected_device.and_then(|i| state.devices.get(i));
        let ready = !state.busy
            && current.is_some_and(|t| t.state == "device")
            && (state.demo || state.inventory_ready());
        let inventory = d
            .inventory
            .as_ref()
            .filter(|i| current.is_some_and(|t| t.id == i.device));
        let plan = d
            .plan
            .as_ref()
            .filter(|p| current.is_some_and(|t| t.id == p.device));
        let undo_ready = ready
            && d.backup
                .as_ref()
                .is_some_and(|b| current.is_some_and(|t| t.id == b.plan.device));
        let mut rows = Vec::new();
        let actionable_count = inventory.map_or(0, |i| {
            i.apps.iter().filter(|app| app.blocked.is_none()).count()
        });
        // A finished read with nothing to do has no apply action at all.
        let nothing_to_do = plan.is_none() && inventory.is_some() && actionable_count == 0;
        if let Some(plan) = plan {
            for (index, change) in plan.changes.iter().enumerate() {
                let app =
                    inventory.and_then(|i| i.apps.iter().find(|a| a.package == change.package));
                rows.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .py(px(8.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .truncate()
                                .child(change.package.clone()),
                        )
                        .child(meta(format!(
                            "Installed · {} → Off for user 0",
                            change.before.label()
                        )))
                        .when_some(app, |d, a| {
                            d.child(meta(format!("{} · {}", a.risk, a.name)))
                        })
                        .debug_selector(move || format!("debloat-plan-{index}"))
                        .into_any_element(),
                );
            }
        } else if let Some(inventory) = inventory {
            let actionable = inventory
                .apps
                .iter()
                .filter(|app| app.blocked.is_none())
                .collect::<Vec<_>>();
            for (index, app) in actionable.iter().enumerate() {
                let enabled = ready && app.blocked.is_none();
                let selected = d.selected.contains(&app.package);
                let description = app
                    .blocked
                    .as_ref()
                    .map(|reason| reason.explanation().to_owned())
                    .unwrap_or_else(|| {
                        format!(
                            "{} · {} · {}",
                            app.risk,
                            category_name(&app.category),
                            app.state.as_ref().map_or("Unreadable", |s| s.label())
                        )
                    });
                let tip = format!("{}\n{}", app.package, description);
                rows.push(
                    c::control(("debloat-app", index), "", Kind::Ghost, enabled)
                        // Keep the safety reason readable; the switch carries disabled styling.
                        .when(!enabled, |d| d.opacity(1.))
                        .track_focus(&self.debloat_focus[index].clone().tab_stop(enabled))
                        .debug_selector(move || format!("debloat-app-{index}"))
                        .h(px(64.))
                        .min_h(px(64.))
                        .flex_shrink_0()
                        .px(px(4.))
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .truncate()
                                        .text_color(rgb(pal().text_1))
                                        .child(self.private_text(&app.name)),
                                )
                                .child(meta(description).truncate()),
                        )
                        .child(c::switch(
                            ("debloat-switch", index).into(),
                            selected,
                            enabled,
                        ).accessibility_label(app.name.clone()).on_change({
                            let id = app.package.clone();
                            move |_, window, cx| {
                                cx.stop_propagation();
                                if enabled { window.dispatch_action(Box::new(DebloatToggle { id: id.clone() }), cx); }
                            }
                        }))
                        .tooltip(move |_, cx| chrome::Tooltip::view(tip.clone(), None, cx))
                        .on_click({
                            let id = app.package.clone();
                            move |_, w, cx| {
                                if enabled {
                                    w.dispatch_action(
                                        Box::new(DebloatToggle { id: id.clone() }),
                                        cx,
                                    );
                                }
                            }
                        })
                        .on_key_down(|event, w, cx| {
                            if event.keystroke.key == "down" {
                                w.focus_next(cx);
                                cx.stop_propagation();
                            } else if event.keystroke.key == "up" {
                                w.focus_prev(cx);
                                cx.stop_propagation();
                            }
                        })
                        .into_any_element(),
                );
            }
            if actionable.is_empty() {
                rows.push(
                    ui::empty_state(
                        bezel::icons::glyph::CircleCheck,
                        "Nothing to turn off",
                        "No installed apps can be turned off by the supported cleanup action.",
                        None,
                    )
                    .into_any_element(),
                );
            }
        } else if state.busy {
            rows.push(muted("Reading or checking your saved app states…").into_any_element());
        } else {
            rows.push(
                muted("Installed apps load automatically when your TV connects.")
                    .into_any_element(),
            );
        }
        let one_line = if d.confirming {
            "Confirm this exact plan for the selected TV. A durable local backup is saved before the first app changes.".to_owned()
        } else {
            format!(
                "{}{}{}",
                current.map(|t| self.private_text(&t.name)).unwrap_or_else(|| "No TV connected".into()),
                if state.demo { " · Demo" } else { "" },
                if inventory.is_some() {
                    format!(" · {actionable_count} {} can be turned off · APKs and data stay on your TV", if actionable_count == 1 { "app" } else { "apps" })
                } else {
                    " · Turn off optional apps; APKs and data stay on your TV".to_owned()
                },
            )
        };
        div().debug_selector(|| "debloat-page".into())
            .h_full().min_h_0().flex().flex_col().gap(px(12.))
            .child(ui::page_header("Clean up", if d.confirming {"Confirm cleanup"} else if plan.is_some() {"Cleanup preview"} else {"Debloat with undo"},
                "Inspect optional apps and restore their exact original state.", self.grid.headline,
                // The route is the sidebar's; focus still lands here for keyboard review.
                Some(div().track_focus(&self.sheet_focus).when(plan.is_none(), |d2| d2.child(c::action("debloat-refresh","Refresh",Kind::Secondary,ready,DebloatRefresh).debug_selector(||"debloat-refresh".into()))).into_any_element())))
            .child(div().flex_shrink_0().flex().flex_col().gap(px(6.))
                .child(meta(one_line))
                .when(!d.message.is_empty(),|e|e.child(meta(self.private_text(&d.message)).text_color(rgb(if d.error {pal().danger}else{pal().text_2}))))
                .when(state.demo,|e|e.child(ui::provenance(ui::Provenance::DemoData, None))))
            .child(ui::pane().flex_1()
            .child(div().relative().flex_1().min_h_0().group("debloat-list")
                .child(div().id("debloat-list").h_full().overflow_y_scroll().track_scroll(&self.debloat_scroll).px(px(12.)).py(px(4.)).flex().flex_col().gap(px(2.)).children(rows))
                .child(c::scrollbar(&self.debloat_scroll,"debloat-list")))
            .when(!nothing_to_do || d.backup.is_some(), |pane| pane.child(div().px(px(16.)).py(px(12.)).flex_shrink_0().border_t(px(hairline())).border_color(rgb(pal().border)).flex().flex_col().gap(px(8.))
                .child(div().flex().items_center().justify_between().gap(px(8.))
                    .child(if plan.is_some() {c::action("debloat-back","Back",Kind::Ghost,!state.busy,DebloatBack).into_any_element()}
                        else if nothing_to_do {div().into_any_element()}
                        else {meta(format!("{} selected",d.selected.len())).into_any_element()})
                    .child(if d.confirming {c::action("debloat-confirm","Confirm turn off",Kind::Primary,ready,DebloatConfirm).debug_selector(||"debloat-confirm".into()).into_any_element()}
                        else if plan.is_some() {c::action("debloat-review","Continue",Kind::Primary,ready,DebloatReview).debug_selector(||"debloat-review".into()).into_any_element()}
                        else if nothing_to_do {div().into_any_element()}
                        else if state.demo {c::action("debloat-preview","Preview cleanup",Kind::Primary,ready&&!d.selected.is_empty(),DebloatPreview).debug_selector(||"debloat-preview".into()).into_any_element()}
                        else {c::action("debloat-apply-now",format!("Turn off {} {}",d.selected.len(),if d.selected.len()==1{"app"}else{"apps"}),Kind::Primary,ready&&!d.selected.is_empty(),DebloatApplyNow).debug_selector(||"debloat-apply-now".into()).into_any_element()}))
                .when(d.backup.is_some(),|e|e.child(c::action("debloat-undo","Undo this cleanup",Kind::Secondary,undo_ready,DebloatUndo).debug_selector(||"debloat-undo".into()))))))
    }
}
fn meta(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(rgb(pal().text_2))
        .child(text.into())
}
