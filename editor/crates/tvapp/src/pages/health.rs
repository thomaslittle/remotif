//! Health & diagnostics loaded from the connected TV.
use super::helpers::REFRESH;
use super::*;
use crate::studio::Page;
use std::sync::Mutex;

/// When this app first saw the current report, as local "hh:mm". The runtime
/// keeps no read time, so the label means "last updated here".
static SEEN: Mutex<Option<(u64, String)>> = Mutex::new(None);

fn updated_at(report: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    report.hash(&mut hasher);
    let key = hasher.finish();
    let mut seen = SEEN.lock().unwrap();
    if seen.as_ref().is_none_or(|(known, _)| *known != key) {
        let (_, hour, minute) = crate::tv_controls::local_day_hour_minute();
        *seen = Some((key, format!("{hour:02}:{minute:02}")));
    }
    seen.as_ref().map(|(_, at)| at.clone()).unwrap_or_default()
}

/// Android thermal status 0..=4+ in words.
pub(super) fn thermal_word(value: &str) -> String {
    let digits: String = value
        .trim()
        .trim_start_matches("Status")
        .trim()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    match digits.parse::<u32>() {
        Ok(0) => "Normal",
        Ok(1) => "Light",
        Ok(2) => "Moderate",
        Ok(3) => "Severe",
        Ok(_) => "Critical",
        Err(_) => return value.to_owned(),
    }
    .to_owned()
}

/// "3 recent lines, 1 ANR, 1 low-memory" in words.
fn stability_words(value: &str) -> (String, bool) {
    let count = |index: usize| {
        value
            .split(',')
            .nth(index)
            .and_then(|part| part.split_whitespace().next())
            .and_then(|n| n.parse::<u32>().ok())
    };
    match (count(1), count(2)) {
        (Some(0), Some(0)) => ("No app crashes recently".into(), false),
        (Some(anr), Some(low)) => {
            let mut parts = Vec::new();
            if anr > 0 {
                parts.push(format!("{anr} app not responding"));
            }
            if low > 0 {
                parts.push(format!("{low} low-memory stop{}", if low == 1 { "" } else { "s" }));
            }
            (parts.join(" · "), true)
        }
        _ => ("Not available".into(), false),
    }
}

impl TvApp {
    pub(super) fn health_page(&mut self, frame: Frame, _cx: &mut Context<Self>) -> AnyElement {
        let state = self.runtime.state();
        let read = self.runtime.health_read.lock().unwrap().clone();
        let report = self.health_report(&state);
        let rows: Vec<(String, String, f32)> = report
            .lines()
            .filter_map(|line| {
                let mut parts = line.split('|');
                let label = parts.next()?.trim().to_string();
                let value = parts.next()?.trim().to_string();
                let fraction = parts
                    .next()
                    .and_then(|part| part.parse().ok())
                    .unwrap_or(0.0);
                if label.is_empty() || value.is_empty() {
                    return None;
                }
                Some((label, value, fraction))
            })
            .collect();
        let refresh_on = !state.demo && !state.busy && self.connected(&state) && !read.reading;
        let updated = if state.demo {
            "Demo data".to_owned()
        } else if rows.is_empty() {
            String::new()
        } else {
            format!("Updated {}", updated_at(&report))
        };
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(if frame.compact { 12. } else { 16. }))
            .child(ui::page_header(
                "TV",
                "Health",
                "Storage, memory, temperature and network at a glance.",
                frame.display,
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(ui::meta(updated).debug_selector(|| "health-updated".into()))
                        .child(
                            components::control("health-read", "", components::ButtonKind::Secondary, refresh_on)
                                .debug_selector(|| "health-read".into())
                                .w(px(32.))
                                .px_0()
                                .child(ui::icon(REFRESH).text_color(rgb(pal().text_1)))
                                .tooltip(|_, cx| chrome::Tooltip::view("Refresh health", None, cx))
                                .on_click(move |_, window, cx| {
                                    if refresh_on {
                                        window.dispatch_action(Box::new(ReadHealth), cx);
                                    }
                                }),
                        )
                        .into_any_element(),
                ),
            ))
            .when(state.demo, |d| {
                d.child(ui::notice(
                    ui::NoticeTone::Info,
                    "Demo data. These readings are a sample, not your TV.",
                    None,
                ))
            })
            .child(if rows.is_empty() {
                if let Some(error) = read.error.as_deref() {
                    ui::card()
                        .p(px(24.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(ui::heading("Could not read TV health"))
                        .child(ui::meta(self.private_text(error)))
                        .into_any_element()
                } else if !read.reading && read.device.is_some() {
                    ui::card()
                        .p(px(24.))
                        .child(ui::empty_state(
                            glyph::Activity,
                            "No health readings returned",
                            "Refresh to try reading the TV again.",
                            None,
                        ))
                        .into_any_element()
                } else {
                    ui::card()
                        .child(ui::empty_state(
                            glyph::Activity,
                            "Loading TV health",
                            "Storage, memory and network details load automatically when your TV connects.",
                            None,
                        ))
                        .into_any_element()
                }
            } else {
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(16.))
                    .children(rows.into_iter().map(|(label, value, fraction)| {
                        let network = label == "Wi-Fi" || label == "Network";
                        let storage = label == "Storage";
                        let (name, headline, detail, color, flag): (
                            String,
                            String,
                            Option<String>,
                            u32,
                            bool,
                        ) = if storage {
                            let (word, color, flag) = if fraction >= 0.9 {
                                ("Storage almost full", pal().danger, true)
                            } else if fraction >= 0.75 {
                                ("Storage filling up", pal().warning_text, true)
                            } else {
                                ("Plenty of storage", pal().text_2, false)
                            };
                            ("Storage".into(), word.into(), Some(value), color, flag)
                        } else if label == "Temperature" {
                            let word = thermal_word(value.trim_start_matches("Status "));
                            let hot = !matches!(word.as_str(), "Normal" | "Light");
                            ("Temperature".into(), word, None, pal().text_2, hot)
                        } else if label == "Log" {
                            let (word, flag) = stability_words(&value);
                            ("Stability".into(), word, None, pal().text_2, flag)
                        } else if network {
                            (label.clone(), value, None, pal().success, false)
                        } else {
                            (label.clone(), value, None, pal().text_2, false)
                        };
                        ui::card()
                            .flex_1()
                            .min_w(px(200.))
                            .p(px(16.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(ui::field_label(name.clone()))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .when(flag, |d| {
                                        d.child(ui::icon(glyph::TriangleAlert).text_color(rgb(color)))
                                    })
                                    .child(ui::heading(headline).min_w_0()),
                            )
                            .when_some(detail, |d, detail| d.child(ui::meta(detail)))
                            .when(fraction > 0.0 && (storage || label == "Memory" || network), |card| {
                                card.child(ui::meter(fraction.min(1.0), color))
                            })
                            .when(storage && flag, |card| {
                                card.child(
                                    components::action(
                                        "health-free-space",
                                        "Free up space",
                                        components::ButtonKind::Secondary,
                                        true,
                                        Navigate { page: Page::Performance },
                                    )
                                    .debug_selector(|| "health-free-space".into())
                                    .self_start(),
                                )
                            })
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }
}
