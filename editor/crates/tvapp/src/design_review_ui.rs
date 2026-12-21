//! Native review of an MCP design request. Only Confirm design here executes it.
//! The panel shows the plan's own change data; it never invents a screenshot.
use crate::{components::ButtonKind, *};

/// One readable line of the review's change summary. Built only from data the
/// plan already produced, so a standalone MCP review reads as a change list.
#[derive(Debug, PartialEq)]
pub(crate) struct ReviewLine {
    pub label: String,
    pub value: String,
}

impl TvApp {
    pub fn design_review_panel(&self, state: &State) -> AnyElement {
        if self.agent_bridge.options_pending.is_some()
            || self.agent_bridge.options_plan.is_some()
            || self.agent_bridge.expired_options.is_some()
        {
            return self.options_review_panel(state).into_any_element();
        }
        if self.agent_bridge.saved_pending.is_some() {
            return self.saved_review_panel(state).into_any_element();
        }
        let pending = self.agent_bridge.design_pending.as_ref();
        let expired = self.agent_bridge.expired_design.as_ref();
        let plan = pending
            .map(|p| &p.plan)
            .or(self.agent_bridge.design_plan.as_ref())
            .or(expired.map(|e| &e.plan));
        let valid = plan.is_some_and(|p| {
            state
                .selected_device
                .and_then(|i| state.devices.get(i))
                .is_some_and(|tv| tv.id == p.target && tv.state == "device")
                && crate::agent_inbox::now().saturating_sub(p.created) <= tvadb::agent::TTL
        });
        let action = plan.map(|p| p.action);
        let edits = plan.and_then(|p| p.summary["edits"].as_array()).filter(|e| !e.is_empty());
        let title = match (pending.is_some(), action) {
            (_, _) if expired.is_some() => "Refresh to review the latest changes.",
            (true, Some(crate::design_home::Action::Clear)) => "Review return to classic Home",
            (true, Some(crate::design_home::Action::Undo)) => "Review design undo",
            (true, _) if edits.is_some() => "Review requested edits",
            (true, _) => "Review launcher design",
            (false, _) => "Launcher design preview",
        };
        let design = plan
            .and_then(|p| p.meta.as_ref())
            .and_then(|m| m["name"].as_str())
            .map(|name| self.private_text(name))
            .unwrap_or_else(|| if plan.and_then(|p| p.meta.as_ref()).is_some() { "Untitled design".into() } else { "Classic Home".into() });
        let tv = plan
            .map(|p| self.private_text(&p.name))
            .or_else(|| state.selected_device.and_then(|i| state.devices.get(i)).map(|d| d.name.clone()))
            .unwrap_or_else(|| "this TV".into());
        let action_line = match action {
            Some(crate::design_home::Action::Apply) => format!("Apply this design to {tv}. Installed apps and the default Home stay unchanged."),
            Some(crate::design_home::Action::Clear) => format!("Return {tv} to the classic Home. Installed apps stay unchanged."),
            Some(crate::design_home::Action::Undo) => format!("Restore the exact design and screensaver settings saved before the last design change on {tv}."),
            None => String::new(),
        };
        let mut summary = div()
            .id("design-review-summary")
            .debug_selector(|| "design-review-summary".into())
            .flex()
            .flex_col()
            .gap(px(8.));
        if let Some(p) = plan {
            summary = summary.child(ui::eyebrow(if edits.is_some() { "Requested changes" } else { "What this design contains" }));
            let mut lines = review_change_lines(p);
            let total = lines.len();
            let shown = lines.drain(..total.min(8));
            for line in shown {
                summary = summary.child(review_line_row(self.private_text(&line.label), self.private_text(&line.value)));
            }
            if total > 8 {
                summary = summary.child(ui::disclosure(
                    "design-review-more",
                    "All changes",
                    format!("{} more", total - 8),
                    false,
                    div().id("design-review-more-scroll").debug_selector(|| "design-review-more-scroll".into())
                        .max_h(px(220.)).overflow_y_scroll().flex().flex_col().gap(px(6.))
                        .children(lines.into_iter().map(|line| review_line_row(
                            self.private_text(&line.label), self.private_text(&line.value)))),
                ));
            }
            if edits.is_none() {
                if let Some(meta) = &p.meta {
                    if let Some(text) = meta["description"].as_str().and_then(readable_description) {
                        summary = summary.child(ui::body(self.private_text(&text)));
                    }
                    if let Some(text) = meta["inspiration"].as_str().and_then(readable_description) {
                        summary = summary.child(ui::meta(format!("Inspired by {}", self.private_text(&text))));
                    }
                }
            }
            let before = p.before.design.as_deref().and_then(crate::design_home::decode).and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).unwrap_or(serde_json::Value::Null);
            let after = p.after.design.as_deref().and_then(crate::design_home::decode).and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).unwrap_or(serde_json::Value::Null);
            let audio = tvadb::sounds::changes(&before, &after);
            if !audio.is_empty() {
                summary = summary.child(ui::eyebrow("Audio changes"));
                for change in audio {
                    summary = summary.child(ui::body(self.private_text(change)));
                }
                summary = summary.child(ui::meta("Audio requires this native confirmation; visual-edit permission does not authorize it. Undo restores the previous assignments."));
            }
            let technical = if after.is_null() {
                "Classic Home (no design document).".to_string()
            } else {
                serde_json::to_string_pretty(&after).unwrap_or_else(|_| "Design JSON unavailable.".into())
            };
            summary = summary.child(ui::disclosure("design-review-technical", "Technical details", "Full design JSON", false,
                div().id("design-review-technical-scroll").max_h(px(240.)).overflow_y_scroll()
                    .child(ui::meta(technical))));
        }
        div().w_full().flex_1().h_full().min_h_0().overflow_hidden().flex().flex_col().gap(px(10.))
            .child(ui::heading(title))
            .child(ui::body(format!("{design} · {tv}")))
            .child(ui::meta(action_line))
            .when_some(expired.map(|e| e.reason.clone()), |d, reason| d.child(ui::meta(reason).text_color(rgb(ERROR))))
            .when(expired.is_some() && !self.agent_bridge.message.is_empty(), |d| d.child(
                div().debug_selector(|| "review-refresh-error".into())
                    .child(ui::meta(self.agent_bridge.message.clone()).text_color(rgb(ERROR)))))
            .when_some(plan.filter(|_| pending.is_some()), |d, p| d.child(ui::meta(format!("Review expires in {} seconds", tvadb::agent::TTL.saturating_sub(crate::agent_inbox::now().saturating_sub(p.created))))))
            .child(div().id("design-review-scroll").debug_selector(|| "design-review-scroll".into()).flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.review_scroll).flex().flex_col().gap(px(10.))
                .child(summary)
                .child(ui::meta(match action {
                    Some(crate::design_home::Action::Undo) => "Restores the exact design and screensaver settings in this device-bound backup.",
                    _ => "The exact previous design and screensaver settings are saved before writing. Undo design restores them.",
                })))
            .when(pending.is_some(), |d| d.child(div().flex_shrink_0().flex().flex_wrap().gap(px(8.))
                .child(components::action("design-agent-cancel", "Cancel", ButtonKind::Secondary, !self.agent_bridge.busy, DesignCancel))
                .child(components::action("design-agent-confirm", "Confirm design", ButtonKind::Primary, valid && !state.busy && !state.demo && !self.agent_bridge.busy, DesignConfirm))))
            .when(expired.is_some(), |d| d.child(div().flex_shrink_0().flex().flex_wrap().gap(px(8.))
                .child(components::action("design-review-refresh", "Refresh review", ButtonKind::Primary, !state.busy && !state.demo && !self.agent_bridge.busy, RefreshDesignReview))
                .child(components::action("design-review-dismiss", "Dismiss", ButtonKind::Secondary, !self.agent_bridge.busy, DismissExpiredDesignReview))))
            .when(pending.is_none() && expired.is_none(), |d| d.child(ui::meta("Preview only. Ask your agent to request Apply when you're ready to review.")))
            .into_any_element()
    }

    /// Native review of an MCP save or delete of a saved design. Only Confirm here writes it.
    fn saved_review_panel(&self, state: &State) -> impl IntoElement {
        let plan = self.agent_bridge.saved_pending.as_ref().map(|p| &p.plan);
        let valid = plan.is_some_and(|p| {
            state.selected_device.and_then(|i| state.devices.get(i))
                .is_some_and(|tv| tv.id == p.target && tv.state == "device")
                && crate::agent_inbox::now().saturating_sub(p.created) <= tvadb::agent::TTL
        });
        let save = plan.is_some_and(|p| p.kind == crate::saved_designs::Kind::Save);
        let detail = plan.map(|p| {
            let name = self.private_text(&p.design_name).to_string();
            match (save, p.replaces) {
                (true, true) => format!("Replace the saved design {} ({}) with this version.", name, p.id),
                (true, false) => format!("Save {} as {} on this TV and in Your designs.", name, p.id),
                (false, _) => format!("Delete the saved design {} ({}) from this TV and Your designs. The design showing now is not changed.", name, p.id),
            }
        }).unwrap_or_default();
        div().w_full().flex_1().h_full().min_h_0().overflow_hidden().flex().flex_col().gap(px(10.))
            .child(ui::heading(if save { "Review saved design" } else { "Review saved design removal" }))
            .child(ui::body(plan.map(|p| self.private_text(&p.name).to_string()).unwrap_or_default()))
            .child(ui::body(detail))
            .child(ui::meta("Saved designs are listed with the templates on the TV and on the Designs page, and stay after another template is applied."))
            .child(div().flex_1())
            .child(div().flex_shrink_0().flex().gap(px(8.))
                .child(components::action("saved-agent-cancel", "Cancel", ButtonKind::Secondary, !self.agent_bridge.busy, DesignCancel))
                .child(components::action("saved-agent-confirm", if save { "Confirm save" } else { "Confirm delete" }, ButtonKind::Primary, valid && !state.busy && !state.demo && !self.agent_bridge.busy, SavedConfirm)))
    }

    /// Native review of an MCP widget options change. Only Confirm options here writes it.
    /// An expired review is terminal: it can be dismissed, never confirmed or refreshed in place.
    fn options_review_panel(&self, state: &State) -> impl IntoElement {
        let pending = self.agent_bridge.options_pending.as_ref();
        let expired = self.agent_bridge.expired_options.as_ref();
        let plan = pending
            .map(|p| &p.plan)
            .or(self.agent_bridge.options_plan.as_ref())
            .or(expired.map(|e| &e.plan));
        let valid = plan.is_some_and(|p| {
            state.selected_device.and_then(|i| state.devices.get(i))
                .is_some_and(|tv| tv.id == p.target && tv.state == "device")
                && crate::agent_inbox::now().saturating_sub(p.created) <= tvadb::agent::TTL
        });
        let show = |v: Option<&serde_json::Value>| match v {
            None => "Design's own".to_string(),
            Some(serde_json::Value::String(s)) if s.is_empty() => "(empty)".into(),
            Some(serde_json::Value::String(s)) => self.private_text(s).to_string(),
            Some(other) => other.to_string(),
        };
        let mut rows = div().id("options-review-scroll").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(10.));
        if let Some(p) = plan {
            for key in tvadb::tv_options::KEYS {
                let (before, after) = (p.before_options.get(key), p.after_options.get(key));
                if before != after {
                    rows = rows.child(ui::row(SharedString::from(format!("options-{key}")), None, key, format!("{} → {}", show(before), show(after))));
                }
            }
        }
        let title = if expired.is_some() {
            "Refresh to review the latest changes."
        } else if pending.is_some() {
            "Review TV widget options"
        } else {
            "Widget options preview"
        };
        div().w_full().flex_1().h_full().min_h_0().overflow_hidden().flex().flex_col().gap(px(10.))
            .child(ui::heading(title))
            .child(ui::body(plan.map(|p| self.private_text(&p.name).to_string()).unwrap_or_default()))
            .child(ui::meta("Widget options are this TV's own data choices on top of any design: temperature units, clock, news, the greeting's name, GitHub and the performance HUD. The design itself is not changed."))
            .when_some(expired.map(|e| e.reason.clone()), |d, reason| d.child(ui::meta(reason).text_color(rgb(ERROR))))
            .child(rows)
            .when(pending.is_some() && !valid, |d| d.child(ui::meta(if state.demo {
                "Demo mode cannot confirm this review. Nothing will be written."
            } else if state.busy || self.agent_bridge.busy {
                "Another operation is running. This review is unchanged; confirm it when that finishes or cancel it."
            } else {
                "This review cannot be confirmed now. Cancel it and request a fresh preview_widget_options."
            }).text_color(rgb(ERROR))))
            .when(pending.is_some(), |d| d.child(div().flex_shrink_0().flex().flex_wrap().gap(px(8.))
                .child(components::action("options-agent-cancel", "Cancel", ButtonKind::Secondary, !self.agent_bridge.busy, DesignCancel))
                .child(components::action("options-agent-confirm", "Confirm options", ButtonKind::Primary, valid && !state.busy && !state.demo && !self.agent_bridge.busy, OptionsConfirm))))
            .when(expired.is_some(), |d| d.child(div().flex_shrink_0().flex().flex_wrap().items_center().gap(px(8.))
                .child(components::action("options-review-dismiss", "Dismiss", ButtonKind::Secondary, !self.agent_bridge.busy, DismissExpiredOptionsReview))
                .child(ui::meta("Nothing was written. An expired review cannot be confirmed, reused or reissued here; ask the agent for a fresh preview_widget_options."))))
            .when(pending.is_none() && expired.is_none(), |d| d.child(ui::meta("Preview only. Ask your agent to request Apply when you're ready to review.")))
    }
}

/// Compact label/value row: the review's change list, never a fake screenshot.
fn review_line_row(label: String, value: String) -> Div {
    div().w_full().flex_shrink_0().flex().items_start().gap(px(10.))
        .child(ui::meta(label).w(px(104.)).flex_shrink_0())
        .child(ui::body(value).flex_1().min_w_0())
}

/// Real lines from the plan: exact edits when the plan carries them, otherwise
/// the resulting surfaces, then what the write touches on this TV.
pub(crate) fn review_change_lines(plan: &crate::design_home::Plan) -> Vec<ReviewLine> {
    use crate::design_home::Action;
    let mut lines = Vec::new();
    if let Some(edits) = plan.summary["edits"].as_array().filter(|edits| !edits.is_empty()) {
        for edit in edits {
            let Some(target) = edit["target"].as_str() else { continue };
            let before = edit.get("before").unwrap_or(&serde_json::Value::Null);
            let after = edit.get("after").unwrap_or(&serde_json::Value::Null);
            lines.push(edit_line(target, before, after));
        }
    } else if plan.action == Action::Apply {
        if let Some(surfaces) = plan.summary["surfaces"].as_object() {
            for (name, surface) in surfaces {
                let widgets = surface["widgets"].as_u64().unwrap_or(0);
                let types = surface["types"].as_array()
                    .map(|types| types.iter().filter_map(serde_json::Value::as_str).collect::<Vec<_>>().join(", "))
                    .unwrap_or_default();
                let mut value = format!("{widgets} {}", if widgets == 1 { "widget" } else { "widgets" });
                if !types.is_empty() {
                    value.push_str(" · ");
                    value.push_str(&types);
                }
                lines.push(ReviewLine { label: surface_label(name), value });
            }
        }
        if let Some(fonts) = plan.summary["fonts"].as_array().filter(|fonts| !fonts.is_empty()) {
            lines.push(ReviewLine {
                label: "Type".into(),
                value: fonts.iter().filter_map(serde_json::Value::as_str).collect::<Vec<_>>().join(", "),
            });
        }
        if plan.summary["shader"].is_object() {
            lines.push(ReviewLine { label: "Motion".into(), value: "Animated background from this design".into() });
        }
    }
    let document = match plan.action {
        Action::Apply => "Design document written to this TV",
        Action::Clear => "Design document removed; classic Home",
        Action::Undo => "Design document restored from the exact backup",
    };
    let mut scope = document.to_string();
    if plan.before.dream != plan.after.dream {
        scope.push_str(" · Home settings: screensaver set to Remotif");
    }
    lines.push(ReviewLine { label: "Changes".into(), value: scope });
    if let Some(revert) = plan.summary["revert"].as_object() {
        let field = revert.get("field").and_then(serde_json::Value::as_str).unwrap_or("shader");
        lines.push(ReviewLine { label: "Revert".into(), value: format!("Remove the {field} from this design") });
    }
    lines
}

/// `home.today.detail.kind` → "Today opens the calendar"; other edits keep the
/// exact before → after values.
fn edit_line(target: &str, before: &serde_json::Value, after: &serde_json::Value) -> ReviewLine {
    let parts: Vec<&str> = target.split('.').collect();
    let widget = parts.get(1)
        .filter(|_| parts.first().is_some_and(|surface| *surface == "home" || *surface == "screensaver"))
        .map(|id| title_case(id));
    let field = if widget.is_some() && parts.len() > 2 { parts[2..].join(".") } else { target.to_string() };
    if field.ends_with("detail.kind") {
        if let Some(kind) = after.as_str() {
            return ReviewLine {
                label: widget.unwrap_or_else(|| "This widget".into()),
                value: format!("opens the {kind}"),
            };
        }
        if after.is_null() {
            return ReviewLine {
                label: widget.unwrap_or_else(|| "This widget".into()),
                value: "no longer opens a detail".into(),
            };
        }
    }
    let label = match widget {
        Some(widget) if !field.is_empty() => format!("{widget} · {field}"),
        Some(widget) => widget,
        None => target.to_string(),
    };
    ReviewLine { label, value: format!("{} → {}", readable_value(before), readable_value(after)) }
}

fn readable_value(value: &serde_json::Value) -> String {
    use serde_json::Value;
    match value {
        Value::Null => "none".into(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(text) => text.chars().take(72).collect(),
        Value::Array(values) => format!("{} {}", values.len(), if values.len() == 1 { "item" } else { "items" }),
        Value::Object(map) if matches!(map.get("summary_only"), Some(Value::Bool(true))) => {
            let kind = map.get("type").and_then(Value::as_str).unwrap_or("value");
            let count = ["items", "members", "characters"].iter()
                .find_map(|key| map.get(*key).and_then(Value::as_u64))
                .unwrap_or(0);
            format!("large {kind} ({count})")
        }
        Value::Object(map) if map.len() == 1 => {
            let (key, item) = map.iter().next().expect("one field");
            if key == "kind" {
                if let Some(kind) = item.as_str() { return kind.into(); }
            }
            format!("{key}: {}", readable_value(item))
        }
        Value::Object(map) => format!("{} {}", map.len(), if map.len() == 1 { "field" } else { "fields" }),
    }
}

fn surface_label(name: &str) -> String {
    match name {
        "home" => "Home".into(),
        "screensaver" => "Screensaver".into(),
        other => title_case(other),
    }
}

fn title_case(id: &str) -> String {
    let mut chars = id.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn readable_description(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty()
        || trimmed.len() > 280
        || trimmed.starts_with('{')
        || trimmed.starts_with('[')
        || trimmed.contains("\"schemaVersion\"")
        || trimmed.contains("You are Motif")
        || trimmed.contains("Return exactly one complete JSON")
    {
        return None;
    }
    let line = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(line.chars().take(280).collect())
}
