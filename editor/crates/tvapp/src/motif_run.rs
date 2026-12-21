//! Ephemeral, observed run status. Never saved as review or execution authority.
use crate::{
    TvApp,
    actions::*,
    components::{self, ButtonKind},
    theme::*,
    ui,
};
use gpui::{prelude::*, *};
use std::time::{Duration, Instant};

pub struct Activity {
    pub label: String,
    pub status: String,
    pub at: Duration,
}
pub struct Run {
    pub started: Option<Instant>,
    pub ended: Option<Instant>,
    pub model: String,
    pub phase: &'static str,
    pub activity: Vec<Activity>,
    pub expanded: bool,
    pub motion: PanelTween,
    revision: u64,
    pub fixture: bool,
}
impl Default for Run {
    fn default() -> Self {
        Self {
            started: None,
            ended: None,
            model: String::new(),
            phase: "Connecting",
            activity: vec![],
            expanded: false,
            motion: PanelTween::new(0.),
            revision: 0,
            fixture: false,
        }
    }
}
impl Run {
    pub fn start(&mut self, model: String) {
        *self = Self::default();
        self.started = Some(Instant::now());
        self.model = model;
    }
    pub fn elapsed(&self) -> Duration {
        self.started
            .map(|s| {
                self.ended
                    .unwrap_or_else(Instant::now)
                    .saturating_duration_since(s)
            })
            .unwrap_or_default()
    }
    pub fn toggle(&mut self) {
        self.expanded = !self.expanded;
        self.revision += 1;
        self.motion.request();
        self.motion
            .follow(if self.expanded { 248. } else { 0. }, reduced_motion());
    }
    pub fn observe(&mut self, value: &str) {
        let (name, status) = value.rsplit_once(" · ").unwrap_or((value, "reported"));
        // Only public tool names and status; never tool arguments, paths or reasoning.
        let label = safe_name(name);
        let status = match status {
            "completed" | "failed" | "running" | "started" | "cancelled" => status,
            _ => "reported",
        }
        .to_string();
        if self.phase != "Stopping" {
            self.phase = "Working";
        }
        self.activity.push(Activity {
            label,
            status,
            at: self.elapsed(),
        });
        if self.activity.len() > 24 {
            self.activity.remove(0);
        }
    }
    pub fn finish(&mut self, stopped: bool, success: bool) {
        self.ended = Some(Instant::now());
        self.phase = if stopped {
            "Stopped"
        } else if success {
            "Completed"
        } else {
            "Error"
        };
    }
    pub fn diagnostic(&self) -> serde_json::Value {
        serde_json::json!({"visible":self.started.is_some(),"phase":self.phase,"expanded":self.expanded,
            "model":self.model,"elapsed_ms":self.elapsed().as_millis(),"fixture":self.fixture,
            "activity":self.activity.iter().map(|a|serde_json::json!({"label":a.label,"status":a.status,"at_ms":a.at.as_millis()})).collect::<Vec<_>>()})
    }
}
fn safe_name(name: &str) -> String {
    let name = name.trim_start_matches("mcp__remotif__");
    if name.len() > 80
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ' '))
    {
        return "Tool activity".into();
    }
    let name = name.replace(['_', '-'], " ");
    let mut chars = name.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_else(|| "Tool activity".into())
}
fn clock(d: Duration) -> String {
    format!("{}:{:02}", d.as_secs() / 60, d.as_secs() % 60)
}
impl TvApp {
    pub(crate) fn motif_run_card(&self) -> AnyElement {
        use bezel::icons::glyph;
        let run = &self.agent.run;
        if run.started.is_none() {
            return div().into_any_element();
        }
        let native_wait = self.agent.native_approval.is_some();
        let tv_wait =
            self.agent_bridge.pending.is_some() || self.agent_bridge.home_or_design_pending();
        let waiting = native_wait || tv_wait || (run.fixture && run.phase == "Review fixture");
        let phase = if waiting { "Review needed" } else { run.phase };
        let ended = run.ended.is_some();
        let tint = if waiting {
            ACCENT
        } else if run.phase == "Completed" {
            GREEN
        } else if run.phase == "Error" {
            ERROR
        } else {
            pal().text_2
        };
        let current = if waiting {
            if run.fixture {
                "Simulated review · no approval available"
            } else if native_wait {
                "Coding permission · allow once or decline"
            } else {
                "TV change · native review required"
            }
        } else if run.phase == "Working" {
            run.activity
                .last()
                .map(|a| a.label.as_str())
                .unwrap_or(phase)
        } else {
            phase
        };
        let current = if run.fixture {
            format!("Fixture · {current}")
        } else {
            current.to_owned()
        };
        let detail =
            div()
                .id("motif-run-details")
                .debug_selector(|| "motif-run-details".into())
                .flex()
                .flex_col()
                .gap(px(10.))
                .px(px(12.))
                .pb(px(10.))
                .pt(px(4.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(ui::meta(if run.fixture {
                            "EVENT FIXTURE · NO EXECUTION"
                        } else {
                            "SELECTED MODEL"
                        }))
                        .child(
                            div()
                                .id("motif-run-model")
                                .text_size(px(12.))
                                .text_color(rgb(pal().text_1))
                                .min_w_0()
                                .truncate()
                                .child(run.model.clone())
                                .tooltip({
                                    let model = run.model.clone();
                                    move |_, cx| {
                                        crate::chrome::Tooltip::view(model.clone(), None, cx)
                                    }
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(ui::meta(if ended {
                            "Reported activity"
                        } else if waiting {
                            "Waiting for your decision"
                        } else {
                            "Activity"
                        }))
                        .child(ui::meta("Observed at")),
                )
                .child(
                    div()
                        .id("motif-run-activity")
                        .h(px(112.))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .when(run.activity.is_empty(), |d| {
                            d.child(
                                div()
                                    .p(px(8.))
                                    .text_size(px(12.))
                                    .text_color(rgb(pal().text_3))
                                    .child(if waiting {
                                        "Review the request below. Nothing is approved here."
                                    } else if ended {
                                        "No tool activity was reported."
                                    } else {
                                        "Waiting for the model’s first activity…"
                                    }),
                            )
                        })
                        .children(run.activity.iter().rev().take(12).enumerate().map(
                            |(index, a)| {
                                let done = a.status == "completed";
                                let failed = a.status == "failed";
                                let active = index == 0 && !ended && !waiting;
                                div()
                                    .h(px(30.))
                                    .flex_shrink_0()
                                    .px(px(8.))
                                    .rounded(px(7.))
                                    .flex()
                                    .items_center()
                                    .gap(px(7.))
                                    .when(active, |d| d.bg(alpha(ACCENT, 0.09)))
                                    .child(
                                        ui::icon(if done {
                                            glyph::Check
                                        } else if failed {
                                            glyph::X
                                        } else {
                                            glyph::Activity
                                        })
                                        .size(px(12.))
                                        .text_color(rgb(
                                            if failed {
                                                ERROR
                                            } else if active {
                                                ACCENT
                                            } else {
                                                pal().text_3
                                            },
                                        )),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(12.))
                                            .text_color(rgb(if active {
                                                pal().text_1
                                            } else {
                                                pal().text_2
                                            }))
                                            .child(a.label.clone()),
                                    )
                                    .child(ui::meta(&a.status).flex_shrink_0())
                                    .child(
                                        ui::meta(&clock(a.at))
                                            .w(px(34.))
                                            .text_right()
                                            .flex_shrink_0(),
                                    )
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .when(self.agent.composer_busy && !run.fixture, |d| {
                            d.child(
                                components::action(
                                    "motif-run-stop",
                                    "Stop",
                                    ButtonKind::Secondary,
                                    run.phase != "Stopping",
                                    ComposerStop,
                                )
                                .debug_selector(|| "motif-run-stop".into()),
                            )
                        })
                        .child(div().flex_1())
                        .child(
                            components::action(
                                "motif-run-open",
                                if waiting { "Open review" } else { "Open run" },
                                ButtonKind::Ghost,
                                true,
                                ComposerOpenRun,
                            )
                            .debug_selector(|| "motif-run-open".into()),
                        ),
                );
        let tween = run.motion.clone();
        let body = div()
            .overflow_hidden()
            .h(px(tween.value()))
            .child(detail)
            .with_animation(
                SharedString::from(format!("run-expand-{}", run.revision)),
                Animation::new(Duration::from_millis(motion_ms(180).max(1))),
                move |d, _| d.h(px(tween.value())),
            );
        div()
            .id("motif-run-card")
            .debug_selector(|| "motif-run-card".into())
            .w_full()
            .flex_shrink_0()
            .rounded(px(14.))
            .bg(crate::window_effects::surface(pal().surface_1))
            .border(px(hairline()))
            .border_color(rgb(if waiting { ACCENT } else { pal().border_strong }))
            .overflow_hidden()
            .child(
                components::control("motif-run-toggle", "", ButtonKind::Ghost, true)
                    .accessibility_label(if run.expanded {
                        "Collapse run activity"
                    } else {
                        "Expand run activity"
                    })
                    .w_full()
                    .debug_selector(|| "motif-run-toggle".into())
                    .h(px(48.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .cursor_pointer()
                    .on_click(trigger(ComposerToggleRun))
                    .child(
                        div()
                            .size(px(28.))
                            .flex_shrink_0()
                            .rounded_full()
                            .border(px(1.))
                            .border_color(alpha(tint, 0.6))
                            .bg(alpha(ACCENT, 0.08))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(crate::chrome::motif_mark()),
                    )
                    .child(
                        ui::icon(if waiting {
                            glyph::ShieldCheck
                        } else if run.phase == "Completed" {
                            glyph::Check
                        } else if ended {
                            glyph::X
                        } else {
                            glyph::Activity
                        })
                        .size(px(14.))
                        .text_color(rgb(tint))
                        .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(pal().text_1))
                            .truncate()
                            .child(current)
                            .with_animation(
                                SharedString::from(format!(
                                    "run-action-{}-{}",
                                    phase,
                                    run.activity.len()
                                )),
                                Animation::new(Duration::from_millis(motion_ms(140).max(1))),
                                |d, p| d.opacity(0.5 + 0.5 * p).relative().top(px(3. * (1. - p))),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(pal().text_3))
                            .flex_shrink_0()
                            .child(clock(run.elapsed())),
                    )
                    .child(
                        ui::icon(if run.expanded {
                            glyph::ChevronUp
                        } else {
                            glyph::ChevronDown
                        })
                        .size(px(12.))
                        .text_color(rgb(pal().text_3)),
                    ),
            )
            .child(if !ended && !waiting && !reduced_motion() {
                div()
                    .h(px(2.))
                    .bg(alpha(ACCENT, 0.4))
                    .with_animation(
                        "run-working-pulse",
                        Animation::new(Duration::from_millis(1600))
                            .repeat()
                            .with_max_fps(30.),
                        |d, p| d.opacity(0.4 + 0.6 * (p * std::f32::consts::PI).sin()),
                    )
                    .into_any_element()
            } else {
                div()
                    .h(px(2.))
                    .bg(alpha(
                        if ended && run.phase == "Completed" {
                            GREEN
                        } else {
                            tint
                        },
                        if ended || waiting { 0.5 } else { 0.18 },
                    ))
                    .into_any_element()
            })
            .child(body)
            .into_any_element()
    }
}
