//! Coherent controls for the `hardware` widget.
//!
//! The widget's on-disk contract is a set of plain, parallel props
//! (`metrics`, `hidden`, `labels`, `colors`, `units`, `warnings`, `criticals`).
//! This section edits those real props with ordered metric rows instead of raw
//! comma-separated lists, and shows the same bounded desktop snapshot the TV
//! receives so a missing sensor is never mistaken for a zero reading.
use super::*;
use crate::hardware_stats;
use std::cell::RefCell;
use std::time::{Duration, Instant};
use tvadb::hardware::{
    self, Config, DEFAULT_ANIMATION_MS, DEFAULT_HISTORY_SECONDS, DEFAULT_REFRESH_SECONDS,
    MAX_ANIMATION_MS, MAX_HISTORY_SECONDS, MAX_LABEL_CHARS, MAX_REFRESH_SECONDS,
    MIN_REFRESH_SECONDS, Metric, MetricKey, Reading, Severity, Snapshot, State, Unit,
};

// ---------------------------------------------------------------------------------------------
// Editable props
// ---------------------------------------------------------------------------------------------

/// A parsed view of the hardware widget's plain props. Every mutation writes the real prop names
/// back to the document; the collector still parses the document with `config_from_props`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HardwareProps {
    metrics: Vec<String>,
    hidden: Vec<String>,
    labels: Vec<String>,
    colors: Vec<String>,
    units: Vec<String>,
    warnings: Vec<String>,
    criticals: Vec<String>,
    chart_style: String,
    grouping: String,
    temperature_scale: String,
    show_grid: bool,
    animation_ms: u64,
    refresh_seconds: u64,
    history_seconds: u64,
}

fn key_text(key: MetricKey) -> &'static str {
    match key {
        MetricKey::CpuTemp => "cpu_temp",
        MetricKey::GpuTemp => "gpu_temp",
        MetricKey::CpuUtil => "cpu_util",
        MetricKey::GpuUtil => "gpu_util",
        MetricKey::RamUsage => "ram_usage",
    }
}

fn default_keys() -> Vec<String> {
    MetricKey::ALL
        .iter()
        .map(|key| key_text(*key).to_owned())
        .collect()
}

fn string_list(value: &Value, key: &str) -> Vec<String> {
    value[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|text| text.trim().to_owned())
        .collect()
}

fn padded(values: &[String], len: usize) -> Vec<String> {
    (0..len)
        .map(|index| values.get(index).cloned().unwrap_or_default())
        .collect()
}

fn set_at(values: &mut Vec<String>, index: usize, text: String, len: usize) {
    if values.len() < len {
        values.resize(len, String::new());
    }
    if index < values.len() {
        values[index] = text;
    }
}

fn non_empty(values: &[String], index: usize) -> Option<String> {
    values
        .get(index)
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn parse_unit(text: &str) -> Option<Unit> {
    match text.trim() {
        "celsius" => Some(Unit::Celsius),
        "fahrenheit" => Some(Unit::Fahrenheit),
        "percent" => Some(Unit::Percent),
        _ => None,
    }
}

fn unit_text(unit: Unit) -> &'static str {
    match unit {
        Unit::Celsius => "celsius",
        Unit::Fahrenheit => "fahrenheit",
        Unit::Percent => "percent",
    }
}

fn parse_number(text: &str) -> Option<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

fn display_number(value: f64) -> String {
    if value.fract().abs() < 0.05 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

impl HardwareProps {
    pub(crate) fn from_value(value: &Value) -> Self {
        let mut metrics = string_list(value, "metrics");
        metrics.retain(|key| !key.is_empty());
        if metrics.is_empty() {
            metrics = default_keys();
        }
        let chart_style = match value["chartStyle"].as_str() {
            Some("bars") => "bars",
            _ => "filled",
        };
        let grouping = match value["grouping"].as_str() {
            Some("metrics") => "metrics",
            _ => "pairs",
        };
        let temperature_scale = match value["temperatureScale"].as_str() {
            Some("wide") => "wide",
            Some("narrow") => "narrow",
            _ => "standard",
        };
        let refresh_seconds = value["refreshSeconds"]
            .as_u64()
            .unwrap_or(DEFAULT_REFRESH_SECONDS)
            .clamp(MIN_REFRESH_SECONDS, MAX_REFRESH_SECONDS);
        let history_seconds = value["historySeconds"]
            .as_u64()
            .unwrap_or(DEFAULT_HISTORY_SECONDS)
            .min(MAX_HISTORY_SECONDS)
            .min(refresh_seconds.saturating_mul(hardware::MAX_SAMPLES as u64));
        Self {
            metrics,
            hidden: string_list(value, "hidden"),
            labels: string_list(value, "labels"),
            colors: string_list(value, "colors"),
            units: string_list(value, "units"),
            warnings: string_list(value, "warnings"),
            criticals: string_list(value, "criticals"),
            chart_style: chart_style.to_owned(),
            grouping: grouping.to_owned(),
            temperature_scale: temperature_scale.to_owned(),
            show_grid: value["showGrid"].as_bool().unwrap_or(true),
            animation_ms: value["animationMs"]
                .as_u64()
                .unwrap_or(DEFAULT_ANIMATION_MS)
                .min(MAX_ANIMATION_MS),
            refresh_seconds,
            history_seconds,
        }
    }

    pub(crate) fn to_value(&self) -> Value {
        let len = self.metrics.len();
        let mut hidden = Vec::new();
        for key in &self.metrics {
            if self.hidden.contains(key) && !hidden.contains(key) {
                hidden.push(key.clone());
            }
        }
        json!({
            "metrics": self.metrics.clone(),
            "hidden": hidden,
            "labels": padded(&self.labels, len),
            "colors": padded(&self.colors, len),
            "units": padded(&self.units, len),
            "warnings": padded(&self.warnings, len),
            "criticals": padded(&self.criticals, len),
            "chartStyle": self.chart_style.clone(),
            "grouping": self.grouping.clone(),
            "temperatureScale": self.temperature_scale.clone(),
            "showGrid": self.show_grid,
            "animationMs": self.animation_ms,
            "refreshSeconds": self.refresh_seconds,
            "historySeconds": self.history_seconds,
        })
    }

    pub(crate) fn config(&self) -> Result<Config, String> {
        hardware::config_from_props(&self.to_value())
    }

    fn len(&self) -> usize {
        self.metrics.len()
    }

    fn key(&self, index: usize) -> Option<MetricKey> {
        let text = self.metrics.get(index)?;
        serde_json::from_value(json!(text)).ok()
    }

    fn unit(&self, index: usize) -> Option<Unit> {
        self.units.get(index).and_then(|text| parse_unit(text))
    }

    fn threshold(&self, values: &[String], index: usize) -> Option<f64> {
        values.get(index).and_then(|text| parse_number(text))
    }

    /// The metric in the same shape the collector will see, including defaults for empty fields.
    fn metric(&self, index: usize) -> Option<Metric> {
        let key = self.key(index)?;
        Some(Metric {
            key,
            label: non_empty(&self.labels, index),
            unit: self.unit(index),
            color: non_empty(&self.colors, index),
            visible: !self
                .key(index)
                .is_some_and(|key| self.hidden.contains(&key_text(key).to_owned())),
            warning: self.threshold(&self.warnings, index),
            critical: self.threshold(&self.criticals, index),
        })
    }

    fn is_hidden(&self, index: usize) -> bool {
        self.key(index)
            .is_some_and(|key| self.hidden.contains(&key_text(key).to_owned()))
    }

    fn set_hidden(&mut self, index: usize, hidden: bool) {
        let Some(key) = self.key(index) else {
            return;
        };
        let key = key_text(key).to_owned();
        if hidden {
            if !self.hidden.contains(&key) {
                self.hidden.push(key);
            }
        } else {
            self.hidden.retain(|value| value != &key);
        }
    }

    fn move_metric(&mut self, from: usize, to: usize) {
        if from >= self.len() || to >= self.len() || from == to {
            return;
        }
        let len = self.len();
        let metric = self.metrics.remove(from);
        self.metrics.insert(to, metric);
        for values in [
            &mut self.labels,
            &mut self.colors,
            &mut self.units,
            &mut self.warnings,
            &mut self.criticals,
        ] {
            if values.len() < len {
                values.resize(len, String::new());
            }
            let value = values.remove(from);
            values.insert(to, value);
        }
    }

    fn remove_metric(&mut self, index: usize) {
        if self.len() <= 1 || index >= self.len() {
            return;
        }
        let old_len = self.len();
        let removed = self.metrics.remove(index);
        for values in [
            &mut self.labels,
            &mut self.colors,
            &mut self.units,
            &mut self.warnings,
            &mut self.criticals,
        ] {
            if values.len() < old_len {
                values.resize(old_len, String::new());
            }
            values.remove(index);
        }
        self.hidden.retain(|key| key != &removed);
    }

    fn add_metric(&mut self, key: &str) {
        if self.metrics.iter().any(|existing| existing == key) {
            return;
        }
        self.metrics.push(key.to_owned());
    }

    fn set_label(&mut self, index: usize, label: String) {
        let len = self.len();
        set_at(&mut self.labels, index, label, len);
    }

    fn set_color(&mut self, index: usize, color: String) {
        let len = self.len();
        set_at(&mut self.colors, index, color, len);
    }

    fn set_unit(&mut self, index: usize, unit: Unit) {
        let Some(metric) = self.metric(index) else {
            return;
        };
        let old = hardware::unit_for(&metric);
        if old != unit {
            let convert = |value: f64| match (old, unit) {
                (Unit::Celsius, Unit::Fahrenheit) => hardware::celsius_to_fahrenheit(value),
                (Unit::Fahrenheit, Unit::Celsius) => (value - 32.0) * 5.0 / 9.0,
                _ => value,
            };
            if let Some(value) = self.threshold(&self.warnings, index) {
                self.warnings[index] = display_number(convert(value));
            }
            if let Some(value) = self.threshold(&self.criticals, index) {
                self.criticals[index] = display_number(convert(value));
            }
        }
        let len = self.len();
        set_at(&mut self.units, index, unit_text(unit).to_owned(), len);
    }

    fn set_warning(&mut self, index: usize, value: f64) {
        let Some(metric) = self.metric(index) else {
            return;
        };
        let unit = hardware::unit_for(&metric);
        let (min, max) = hardware::bounds_for(metric.key, unit);
        let (_, critical) = hardware::thresholds_for(&metric);
        let warning = value.clamp(min, max.min((critical - 0.1).max(min)));
        let len = self.len();
        set_at(&mut self.warnings, index, display_number(warning), len);
    }

    fn set_critical(&mut self, index: usize, value: f64) {
        let Some(metric) = self.metric(index) else {
            return;
        };
        let unit = hardware::unit_for(&metric);
        let (_min, max) = hardware::bounds_for(metric.key, unit);
        let (warning, _) = hardware::thresholds_for(&metric);
        let critical = value.clamp((warning + 0.1).min(max), max);
        let len = self.len();
        set_at(&mut self.criticals, index, display_number(critical), len);
    }

    fn set_refresh(&mut self, seconds: u64) {
        self.refresh_seconds = seconds.clamp(MIN_REFRESH_SECONDS, MAX_REFRESH_SECONDS);
        self.history_seconds = self.history_seconds.min(MAX_HISTORY_SECONDS).min(
            self.refresh_seconds
                .saturating_mul(hardware::MAX_SAMPLES as u64),
        );
    }

    fn set_history(&mut self, seconds: u64) {
        self.history_seconds = seconds.min(MAX_HISTORY_SECONDS).min(
            self.refresh_seconds
                .max(1)
                .saturating_mul(hardware::MAX_SAMPLES as u64),
        );
    }

    fn set_chart_style(&mut self, style: &str) {
        self.chart_style = if style == "bars" { "bars" } else { "filled" }.to_owned();
    }

    fn set_grouping(&mut self, grouping: &str) {
        self.grouping = if grouping == "metrics" {
            "metrics"
        } else {
            "pairs"
        }
        .to_owned();
    }

    fn set_temperature_scale(&mut self, scale: &str) {
        self.temperature_scale = match scale {
            "wide" => "wide",
            "narrow" => "narrow",
            _ => "standard",
        }
        .to_owned();
    }

    fn set_animation(&mut self, milliseconds: u64) {
        self.animation_ms = milliseconds.min(MAX_ANIMATION_MS);
    }
}

// ---------------------------------------------------------------------------------------------
// Live state
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum LiveDisplay {
    Value {
        text: String,
        severity: Severity,
        stale: bool,
    },
    Unavailable {
        state: State,
        text: String,
    },
}

fn state_label(state: State) -> &'static str {
    match state {
        State::Fresh => "FRESH",
        State::Stale => "STALE",
        State::Unavailable => "UNAVAILABLE",
        State::PermissionDenied => "PERMISSION DENIED",
        State::Unsupported => "UNSUPPORTED",
    }
}

/// Turn one sanitized reading into display text without inventing a value. A non-value state
/// always keeps its explicit state and the collector's sensor error.
pub(crate) fn live_display(reading: &Reading) -> LiveDisplay {
    match reading.state {
        State::Fresh | State::Stale => {
            let Some(value) = reading.value else {
                return LiveDisplay::Unavailable {
                    state: State::Unavailable,
                    text: "No reading is available.".into(),
                };
            };
            let stale = reading.state == State::Stale;
            LiveDisplay::Value {
                text: format!(
                    "{}{}{}",
                    display_number(value),
                    reading.unit.symbol(),
                    if stale { " · stale" } else { "" }
                ),
                severity: reading.severity,
                stale,
            }
        }
        state => LiveDisplay::Unavailable {
            state,
            text: reading
                .error
                .clone()
                .unwrap_or_else(|| state_label(state).to_owned()),
        },
    }
}

struct LiveCache {
    key: String,
    snapshot: Option<Snapshot>,
    next_due: Option<Instant>,
}

thread_local! {
    static LIVE: RefCell<LiveCache> = const {
        RefCell::new(LiveCache {
            key: String::new(),
            snapshot: None,
            next_due: None,
        })
    };
}

fn cache_key(config: &Config) -> String {
    serde_json::to_string(config).unwrap_or_default()
}

fn live_snapshot(config: &Config) -> Snapshot {
    let key = cache_key(config);
    LIVE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let due = cache.key != key
            || cache
                .next_due
                .is_none_or(|deadline| Instant::now() >= deadline);
        if due || cache.snapshot.is_none() {
            let snapshot = hardware_stats::read(config);
            cache.key = key;
            cache.snapshot = Some(snapshot.clone());
            cache.next_due = Some(
                Instant::now()
                    + Duration::from_secs(
                        config
                            .refresh_seconds
                            .clamp(MIN_REFRESH_SECONDS, MAX_REFRESH_SECONDS),
                    ),
            );
            snapshot
        } else {
            cache.snapshot.clone().expect("snapshot was just checked")
        }
    })
}

fn invalidate_live(config: &Config) {
    let key = cache_key(config);
    LIVE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.key == key {
            cache.next_due = None;
        }
    });
}

// ---------------------------------------------------------------------------------------------
// Document writes
// ---------------------------------------------------------------------------------------------

/// Write the hardware props in one Undo step. Unknown props on the widget are preserved.
fn write_props(
    app: &mut TvApp,
    id: &str,
    next: HardwareProps,
    coalesce: Option<String>,
    cx: &mut Context<TvApp>,
) {
    let values = next.to_value();
    let Some(values) = values.as_object().cloned() else {
        return;
    };
    let Some(editor) = app.designer.editor.as_ref() else {
        return;
    };
    let surface = editor.surface.clone();
    let id = id.to_owned();
    app.designer_edit(cx, move |editor| {
        editor.edit(coalesce.as_deref(), |doc| {
            let Some(widgets) = doc["surfaces"][surface.as_str()]["widgets"].as_array_mut() else {
                return;
            };
            let Some(widget) = widgets
                .iter_mut()
                .find(|widget| widget["id"].as_str() == Some(id.as_str()))
            else {
                return;
            };
            let Some(widget) = widget.as_object_mut() else {
                return;
            };
            let props = widget.entry("props").or_insert_with(|| json!({}));
            if !props.is_object() {
                *props = json!({});
            }
            let props = props.as_object_mut().expect("props is an object");
            for (key, value) in values {
                props.insert(key, value);
            }
        });
    });
}

fn resolved_color(app: &TvApp, raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    if hardware::safe_color(raw) {
        return raw.to_owned();
    }
    let Some(editor) = app.designer.editor.as_ref() else {
        return String::new();
    };
    let [r, g, b, _] = m::resolve_color(editor.doc(), raw);
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn severity_color(severity: Severity) -> Hsla {
    match severity {
        Severity::Critical => rgb(ERROR).into(),
        Severity::Warning => rgb(ACCENT).into(),
        _ => rgb(pal().text_1).into(),
    }
}

// ---------------------------------------------------------------------------------------------
// Section
// ---------------------------------------------------------------------------------------------

/// Hardware-only inspector section. Generic spec props remain in use for every other widget.
pub(crate) fn hardware_section(
    app: &mut TvApp,
    widget: &Value,
    window: &Window,
    cx: &mut Context<TvApp>,
) -> AnyElement {
    let id = widget["id"].as_str().unwrap_or("").to_owned();
    let props = HardwareProps::from_value(&widget["props"]);
    let config = props.config();

    let mut live = section("Live on this computer").child(ui::meta(
        "These readings come from the computer running Remotif, never the TV. Failed sensors stay explicit.",
    ));
    match &config {
        Ok(config) => {
            let snapshot = live_snapshot(config);
            for metric in config.metrics.iter().filter(|metric| metric.visible) {
                let reading = snapshot
                    .readings
                    .iter()
                    .find(|reading| reading.key == metric.key);
                live = live.child(live_row(metric, reading));
            }
            live = live.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .child(ui::meta(format!(
                        "Computer state: {} · {}",
                        state_label(snapshot.state),
                        if snapshot.platform == "linux" {
                            "Linux sensors".to_string()
                        } else {
                            format!("{} (sensors not implemented)", snapshot.platform)
                        }
                    )))
                    .child({
                        let config = config.clone();
                        c::control("hardware-refresh", "Refresh now", Kind::Secondary, true)
                            .h(px(26.))
                            .min_h(px(26.))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                invalidate_live(&config);
                                cx.notify();
                            }))
                    }),
            );
        }
        Err(error) => {
            live = live.child(ui::meta(error.clone()).text_color(rgb(ERROR)));
        }
    }

    let mut col = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(live)
        .child(ui::divider())
        .child(presentation_controls(app, &id, &props, window, cx))
        .child(ui::divider())
        .child(metrics_section(app, &id, &props, window, cx))
        .child(ui::divider())
        .child(ui::meta(
            "The TV renders the delivered snapshot; it never probes its own hardware. Labels, colors, units and thresholds are stored in parallel with the metric order.",
        ));
    if let Err(error) = &config {
        col = col.child(ui::meta(error.clone()).text_color(rgb(ERROR)));
    }
    col.into_any_element()
}

fn live_row(metric: &Metric, reading: Option<&Reading>) -> AnyElement {
    let label = hardware::label_for(metric);
    let Some(reading) = reading else {
        return div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(ui::meta(label.to_owned()))
            .child(ui::badge("NOT SAMPLED", ui::Tone::Neutral))
            .into_any_element();
    };
    match live_display(reading) {
        LiveDisplay::Value {
            text,
            severity,
            stale,
        } => div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(ui::meta(reading.label.clone()))
                    .child(ui::meta(reading.source.clone())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .when(stale, |row| {
                        row.child(ui::badge(state_label(State::Stale), ui::Tone::Neutral))
                    })
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(severity_color(severity))
                            .child(text),
                    ),
            )
            .into_any_element(),
        LiveDisplay::Unavailable { state, text } => div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(ui::meta(reading.label.clone()))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(if state == State::Stale { ACCENT } else { ERROR }))
                            .child(state_label(state)),
                    ),
            )
            .child(ui::meta(text))
            .into_any_element(),
    }
}

fn presentation_controls(
    app: &mut TvApp,
    id: &str,
    props: &HardwareProps,
    window: &Window,
    cx: &mut Context<TvApp>,
) -> AnyElement {
    let mut sec = section("Charts");
    let chart_style = app.designer_choice(
        &format!("hardware:{id}:chartStyle"),
        &props.chart_style,
        vec![
            ("filled".into(), "Filled".into()),
            ("bars".into(), "Bars".into()),
        ],
        cx,
        {
            let base = props.clone();
            let id = id.to_owned();
            pick(move |this, value, cx| {
                let mut next = base.clone();
                next.set_chart_style(value);
                write_props(this, &id, next, None, cx);
            })
        },
    );
    sec = sec.child(label_row("Style", chart_style));
    let grouping = app.designer_choice(
        &format!("hardware:{id}:grouping"),
        &props.grouping,
        vec![
            ("pairs".into(), "Temperatures + utilization".into()),
            ("metrics".into(), "One chart per metric".into()),
        ],
        cx,
        {
            let base = props.clone();
            let id = id.to_owned();
            pick(move |this, value, cx| {
                let mut next = base.clone();
                next.set_grouping(value);
                write_props(this, &id, next, None, cx);
            })
        },
    );
    sec = sec.child(label_row("Grouping", grouping));
    let temperature_scale = app.designer_choice(
        &format!("hardware:{id}:temperatureScale"),
        &props.temperature_scale,
        vec![
            ("standard".into(), "Standard 20–100 °C".into()),
            ("wide".into(), "Wide 0–120 °C".into()),
            ("narrow".into(), "Narrow 40–90 °C".into()),
        ],
        cx,
        {
            let base = props.clone();
            let id = id.to_owned();
            pick(move |this, value, cx| {
                let mut next = base.clone();
                next.set_temperature_scale(value);
                write_props(this, &id, next, None, cx);
            })
        },
    );
    sec = sec.child(label_row("Temperature scale", temperature_scale));
    sec = sec.child(app.designer_switch(
        format!("hardware:{id}:showGrid"),
        "Grid and baseline",
        props.show_grid,
        cx,
        {
            let base = props.clone();
            let id = id.to_owned();
            move |this, cx| {
                let mut next = base.clone();
                next.show_grid = !next.show_grid;
                write_props(this, &id, next, None, cx);
            }
        },
    ));
    let animation = app.designer_number(
        format!("hardware:{id}:animationMs"),
        props.animation_ms.to_string(),
        "",
        window,
        cx,
        {
            let base = props.clone();
            let id = id.to_owned();
            move |this, text, cx| {
                let milliseconds = text.trim().parse::<u64>().unwrap_or(DEFAULT_ANIMATION_MS);
                let mut next = base.clone();
                next.set_animation(milliseconds);
                write_props(
                    this,
                    &id,
                    next,
                    Some(format!("hardware:{id}:animation")),
                    cx,
                );
            }
        },
    );
    sec = sec.child(label_row("Animation (milliseconds, 0–2000)", animation));
    let refresh = app.designer_number(
        format!("hardware:{id}:refreshSeconds"),
        props.refresh_seconds.to_string(),
        "",
        window,
        cx,
        {
            let base = props.clone();
            let id = id.to_owned();
            move |this, text, cx| {
                let seconds = text
                    .trim()
                    .parse::<u64>()
                    .unwrap_or(DEFAULT_REFRESH_SECONDS);
                let mut next = base.clone();
                next.set_refresh(seconds);
                write_props(this, &id, next, Some(format!("hardware:{id}:refresh")), cx);
            }
        },
    );
    sec = sec.child(label_row("Refresh interval (seconds, 1–2)", refresh));
    let history = app.designer_number(
        format!("hardware:{id}:historySeconds"),
        props.history_seconds.to_string(),
        "",
        window,
        cx,
        {
            let base = props.clone();
            let id = id.to_owned();
            move |this, text, cx| {
                let seconds = text
                    .trim()
                    .parse::<u64>()
                    .unwrap_or(DEFAULT_HISTORY_SECONDS);
                let mut next = base.clone();
                next.set_history(seconds);
                write_props(this, &id, next, Some(format!("hardware:{id}:history")), cx);
            }
        },
    );
    sec = sec
        .child(label_row("History window (seconds, 0–240)", history))
        .child(ui::meta(format!(
            "At most {} genuine samples are kept; zero turns history off. Utilization is always 0–100%.",
            hardware::MAX_SAMPLES
        )));
    sec.into_any_element()
}

fn metrics_section(
    app: &mut TvApp,
    id: &str,
    props: &HardwareProps,
    window: &Window,
    cx: &mut Context<TvApp>,
) -> AnyElement {
    let mut sec = section("Metrics").child(ui::meta(
        "Order is display order. Hiding keeps a metric's label, color, unit and thresholds so it can come back unchanged.",
    ));
    let count = props.len();
    for index in 0..count {
        sec = sec.child(metric_card(app, id, props, index, count, window, cx));
    }
    let missing: Vec<(String, String)> = MetricKey::ALL
        .iter()
        .filter(|key| {
            !props
                .metrics
                .iter()
                .any(|existing| existing == key_text(**key))
        })
        .map(|key| {
            (
                key_text(*key).to_owned(),
                format!("{} · {}", key_text(*key), key.spec().label),
            )
        })
        .collect();
    if missing.is_empty() {
        sec = sec.child(ui::meta("All five supported metrics are in this widget."));
    } else {
        let add = app.designer_choice(&format!("hardware:{id}:add"), "", missing, cx, {
            let base = props.clone();
            let id = id.to_owned();
            pick(move |this, value, cx| {
                let mut next = base.clone();
                next.add_metric(value);
                write_props(this, &id, next, None, cx);
            })
        });
        sec = sec.child(label_row("Add metric", add));
    }
    sec.into_any_element()
}

fn metric_card(
    app: &mut TvApp,
    id: &str,
    props: &HardwareProps,
    index: usize,
    count: usize,
    window: &Window,
    cx: &mut Context<TvApp>,
) -> AnyElement {
    let Some(key) = props.key(index) else {
        return div().into_any_element();
    };
    let metric = props.metric(index).expect("a parsed key builds a metric");
    let spec = key.spec();
    let unit = hardware::unit_for(&metric);
    let (warning, critical) = hardware::thresholds_for(&metric);
    let hidden = props.is_hidden(index);
    let mut card = div()
        .border_t_1()
        .border_color(rgb(pal().border))
        .pt(px(10.))
        .pb(px(4.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .debug_selector({
            let id = id.to_owned();
            let key = key_text(key);
            move || format!("designer-hardware-{id}-{key}")
        });
    card = card.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(section_title(format!(
                        "{} · {}",
                        hardware::label_for(&metric),
                        key_text(key)
                    )))
                    .child(ui::meta(spec.description)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(reorder_button(
                        app,
                        format!("designer-hardware-up-{id}-{index}"),
                        glyph::ArrowUp,
                        "Move up",
                        index > 0,
                        props.clone(),
                        id.to_owned(),
                        index,
                        true,
                        cx,
                    ))
                    .child(reorder_button(
                        app,
                        format!("designer-hardware-down-{id}-{index}"),
                        glyph::ArrowDown,
                        "Move down",
                        index + 1 < count,
                        props.clone(),
                        id.to_owned(),
                        index,
                        false,
                        cx,
                    ))
                    .child(
                        c::control(
                            SharedString::from(format!("designer-hardware-remove-{id}-{index}")),
                            "Remove",
                            Kind::Ghost,
                            count > 1,
                        )
                        .h(px(26.))
                        .min_h(px(26.))
                        .on_click(cx.listener({
                            let base = props.clone();
                            let id = id.to_owned();
                            move |this, _, _, cx| {
                                let mut next = base.clone();
                                next.remove_metric(index);
                                write_props(this, &id, next, None, cx);
                            }
                        })),
                    ),
            ),
    );
    card = card.child(app.designer_switch(
        format!("designer-hardware-show-{id}-{index}"),
        "Shown",
        !hidden,
        cx,
        {
            let base = props.clone();
            let id = id.to_owned();
            move |this, cx| {
                let mut next = base.clone();
                next.set_hidden(index, hidden);
                write_props(this, &id, next, None, cx);
            }
        },
    ));
    let label = app.designer_text(
        format!("hardware:{id}:label:{index}"),
        props.labels.get(index).cloned().unwrap_or_default(),
        spec.label,
        window,
        cx,
        {
            let base = props.clone();
            let id = id.to_owned();
            move |this, text, cx| {
                let text = text.trim().to_owned();
                if !text.is_empty() && !hardware::safe_text(&text, MAX_LABEL_CHARS) {
                    return;
                }
                let mut next = base.clone();
                next.set_label(index, text);
                write_props(
                    this,
                    &id,
                    next,
                    Some(format!("hardware:{id}:label:{index}")),
                    cx,
                );
            }
        },
    );
    card = card.child(label_row("Label", label));
    let color = app.designer_color(
        &format!("hardware:{id}:color:{index}"),
        non_empty(&props.colors, index).as_deref(),
        true,
        window,
        cx,
        {
            let base = props.clone();
            let id = id.to_owned();
            pick(move |this, value, cx| {
                let mut next = base.clone();
                next.set_color(index, resolved_color(this, value));
                write_props(
                    this,
                    &id,
                    next,
                    Some(format!("hardware:{id}:color:{index}")),
                    cx,
                );
            })
        },
    );
    card = card.child(label_row("Accent color", color));

    let units: Vec<(String, String)> = match spec.unit {
        Unit::Percent => vec![("percent".into(), "Percent (%)".into())],
        _ => vec![
            ("celsius".into(), "Celsius (°C)".into()),
            ("fahrenheit".into(), "Fahrenheit (°F)".into()),
        ],
    };
    let unit_el = app.designer_choice(
        &format!("hardware:{id}:unit:{index}"),
        unit_text(unit),
        units,
        cx,
        {
            let base = props.clone();
            let id = id.to_owned();
            pick(move |this, value, cx| {
                let Some(unit) = parse_unit(value) else {
                    return;
                };
                let mut next = base.clone();
                next.set_unit(index, unit);
                write_props(this, &id, next, None, cx);
            })
        },
    );
    card = card.child(label_row("Unit", unit_el));

    let mut thresholds = div().grid().grid_cols(2).gap(px(6.));
    let warning_el = app.designer_number(
        format!("hardware:{id}:warning:{index}"),
        display_number(warning),
        "",
        window,
        cx,
        {
            let base = props.clone();
            let id = id.to_owned();
            move |this, text, cx| {
                let mut next = base.clone();
                if let Some(value) = parse_number(text) {
                    next.set_warning(index, value);
                } else if text.trim().is_empty() {
                    next.warnings = padded(&next.warnings, next.len());
                    if index < next.warnings.len() {
                        next.warnings[index].clear();
                    }
                } else {
                    return;
                }
                write_props(
                    this,
                    &id,
                    next,
                    Some(format!("hardware:{id}:warning:{index}")),
                    cx,
                );
            }
        },
    );
    let critical_el = app.designer_number(
        format!("hardware:{id}:critical:{index}"),
        display_number(critical),
        "",
        window,
        cx,
        {
            let base = props.clone();
            let id = id.to_owned();
            move |this, text, cx| {
                let mut next = base.clone();
                if let Some(value) = parse_number(text) {
                    next.set_critical(index, value);
                } else if text.trim().is_empty() {
                    next.criticals = padded(&next.criticals, next.len());
                    if index < next.criticals.len() {
                        next.criticals[index].clear();
                    }
                } else {
                    return;
                }
                write_props(
                    this,
                    &id,
                    next,
                    Some(format!("hardware:{id}:critical:{index}")),
                    cx,
                );
            }
        },
    );
    thresholds = thresholds
        .child(pair_field("Warning at", warning_el))
        .child(pair_field("Critical at", critical_el));
    let (min, max) = hardware::bounds_for(key, unit);
    card = card.child(thresholds).child(ui::meta(format!(
        "Defaults: warning {} · critical {} · range {}{}–{}{}",
        display_number(hardware::to_display(spec.warning, unit)),
        display_number(hardware::to_display(spec.critical, unit)),
        display_number(min),
        unit.symbol(),
        display_number(max),
        unit.symbol()
    )));
    card.into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn reorder_button(
    app: &mut TvApp,
    key: String,
    icon: &'static [u8],
    label: &'static str,
    enabled: bool,
    props: HardwareProps,
    id: String,
    index: usize,
    up: bool,
    cx: &mut Context<TvApp>,
) -> AnyElement {
    let _ = app;
    c::control(key, "", Kind::Ghost, enabled)
        .w(px(26.))
        .h(px(26.))
        .min_h(px(26.))
        .p_0()
        .child(ui::icon(icon))
        .tooltip(move |_, cx| chrome::Tooltip::view(label, None, cx))
        .on_click(cx.listener(move |this, _, _, cx| {
            if !enabled {
                return;
            }
            let mut next = props.clone();
            let to = if up { index - 1 } else { index + 1 };
            next.move_metric(index, to);
            write_props(this, &id, next, None, cx);
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{HardwareProps, LiveDisplay, live_display};
    use serde_json::{Value, json};
    use tvadb::hardware::{
        self, DEFAULT_ANIMATION_MS, DEFAULT_HISTORY_SECONDS, DEFAULT_REFRESH_SECONDS,
        MAX_ANIMATION_MS, MAX_HISTORY_SECONDS, MAX_REFRESH_SECONDS, MIN_REFRESH_SECONDS, MetricKey,
        Reading, Severity, State, Unit,
    };

    fn props(value: Value) -> HardwareProps {
        HardwareProps::from_value(&value)
    }

    fn reading(key: MetricKey, state: State, value: Option<f64>, error: Option<&str>) -> Reading {
        let spec = key.spec();
        Reading {
            key,
            label: spec.label.into(),
            unit: spec.unit,
            value,
            state,
            severity: value
                .filter(|_| state.carries_value())
                .map(|value| hardware::severity_for(value, spec.warning, spec.critical))
                .unwrap_or(Severity::Unknown),
            observed_at: value.map(|_| 1_000),
            checked_at: 1_000,
            error: error.map(str::to_owned),
            source: hardware::SOURCE_NONE.into(),
            warning: spec.warning,
            critical: spec.critical,
            color: None,
            history: Vec::new(),
        }
    }

    #[test]
    fn defaults_are_the_five_supported_metrics_in_order() {
        let props = props(json!({}));
        assert_eq!(
            props.metrics,
            vec!["cpu_temp", "gpu_temp", "cpu_util", "gpu_util", "ram_usage"]
        );
        assert_eq!(props.chart_style, "filled");
        assert_eq!(props.grouping, "pairs");
        assert_eq!(props.temperature_scale, "standard");
        assert!(props.show_grid);
        assert_eq!(props.animation_ms, DEFAULT_ANIMATION_MS);
        assert_eq!(props.refresh_seconds, DEFAULT_REFRESH_SECONDS);
        assert_eq!(props.history_seconds, DEFAULT_HISTORY_SECONDS);
        let config = props.config().expect("defaults validate");
        assert_eq!(config.metrics.len(), 5);
    }

    #[test]
    fn reorder_moves_every_parallel_override() {
        let mut props = props(json!({
            "metrics": ["cpu_temp", "gpu_temp", "ram_usage"],
            "labels": ["CPU", "GPU", "MEM"],
            "colors": ["#FF0000", "#00FF00", "#0000FF"],
            "units": ["fahrenheit", "celsius", "percent"],
            "warnings": ["70", "72", "80"],
            "criticals": ["85", "88", "95"]
        }));
        props.move_metric(0, 2);
        assert_eq!(props.metrics, vec!["gpu_temp", "ram_usage", "cpu_temp"]);
        assert_eq!(props.labels, vec!["GPU", "MEM", "CPU"]);
        assert_eq!(props.colors, vec!["#00FF00", "#0000FF", "#FF0000"]);
        assert_eq!(props.units, vec!["celsius", "percent", "fahrenheit"]);
        assert_eq!(props.warnings, vec!["72", "80", "70"]);
        assert_eq!(props.criticals, vec!["88", "95", "85"]);
        let config = props.config().expect("reordered props validate");
        assert_eq!(config.metrics[2].key, MetricKey::CpuTemp);
    }

    #[test]
    fn hiding_keeps_the_metric_and_its_overrides() {
        let mut props = props(json!({
            "metrics": ["cpu_temp", "ram_usage"],
            "labels": ["CPU", "MEM"],
            "units": ["celsius", "percent"]
        }));
        props.set_hidden(1, true);
        assert_eq!(props.to_value()["hidden"], json!(["ram_usage"]));
        let config = props.config().expect("one visible metric is enough");
        assert_eq!(config.metrics.len(), 2);
        assert!(!config.metrics[1].visible);
        assert_eq!(config.metrics[1].label.as_deref(), Some("MEM"));
        props.set_hidden(1, false);
        assert_eq!(props.to_value()["hidden"], json!([]));
    }

    #[test]
    fn label_edit_writes_the_parallel_slot_and_round_trips() {
        let mut props = props(json!({
            "metrics": ["gpu_temp", "cpu_util"],
            "labels": ["", ""]
        }));
        props.set_label(1, "CPU BUSY".into());
        let value = props.to_value();
        assert_eq!(value["labels"], json!(["", "CPU BUSY"]));
        let config = hardware::config_from_props(&value).expect("label edit validates");
        assert_eq!(hardware::label_for(&config.metrics[1]), "CPU BUSY");
        assert_eq!(hardware::label_for(&config.metrics[0]), "GPU TEMP");
    }

    #[test]
    fn threshold_edits_stay_ordered_and_units_convert_them() {
        let mut props = props(json!({
            "metrics": ["cpu_temp"],
            "units": [""],
            "warnings": [""],
            "criticals": [""]
        }));
        props.set_warning(0, 91.0);
        let config = props.config().expect("warning below critical validates");
        let (warning, critical) = hardware::thresholds_for(&config.metrics[0]);
        assert!(warning < critical);
        assert_eq!(critical, 90.0);

        props.set_critical(0, 95.0);
        props.set_warning(0, 91.0);
        let config = props.config().expect("raised thresholds validate");
        assert_eq!(hardware::thresholds_for(&config.metrics[0]), (91.0, 95.0));

        props.set_unit(0, Unit::Fahrenheit);
        let config = props.config().expect("converted thresholds validate");
        let (warning, critical) = hardware::thresholds_for(&config.metrics[0]);
        assert!((warning - 195.8).abs() < 0.11, "{warning}");
        assert!((critical - 203.0).abs() < 0.11, "{critical}");
    }

    #[test]
    fn refresh_and_history_stay_inside_the_sample_contract() {
        let mut props = props(json!({}));
        props.set_refresh(1);
        props.set_history(600);
        assert_eq!(props.refresh_seconds, 1);
        assert_eq!(props.history_seconds, hardware::MAX_SAMPLES as u64);
        props.set_refresh(2);
        props.set_history(600);
        assert_eq!(props.history_seconds, MAX_HISTORY_SECONDS);
        let config = props.config().expect("bounded windows validate");
        assert_eq!(hardware::history_capacity(&config), hardware::MAX_SAMPLES);
        props.set_refresh(9);
        assert_eq!(props.refresh_seconds, MAX_REFRESH_SECONDS);
        props.set_refresh(0);
        assert_eq!(props.refresh_seconds, MIN_REFRESH_SECONDS);
        props.set_history(9_999);
        assert_eq!(props.history_seconds, hardware::MAX_SAMPLES as u64);
        props.set_animation(9_999);
        assert_eq!(props.animation_ms, MAX_ANIMATION_MS);
    }

    #[test]
    fn add_remove_and_color_edits_keep_parallel_arrays_aligned() {
        let mut props = props(json!({
            "metrics": ["cpu_temp"],
            "labels": ["CPU"],
            "colors": ["#112233"],
            "units": ["celsius"],
            "warnings": ["70"],
            "criticals": ["85"]
        }));
        props.add_metric("ram_usage");
        props.set_color(1, "#AABBCC".into());
        let value = props.to_value();
        assert_eq!(value["metrics"], json!(["cpu_temp", "ram_usage"]));
        assert_eq!(value["colors"], json!(["#112233", "#AABBCC"]));
        assert_eq!(value["labels"], json!(["CPU", ""]));
        props.remove_metric(0);
        assert_eq!(props.metrics, vec!["ram_usage"]);
        assert_eq!(props.labels, vec![""]);
        assert_eq!(props.colors, vec!["#AABBCC"]);
        assert!(props.config().is_ok());
    }

    #[test]
    fn failed_readings_render_their_explicit_state_and_error() {
        let display = live_display(&reading(
            MetricKey::CpuTemp,
            State::PermissionDenied,
            None,
            Some("Permission denied while reading the local sensor."),
        ));
        match display {
            LiveDisplay::Unavailable { state, text } => {
                assert_eq!(state, State::PermissionDenied);
                assert_eq!(text, "Permission denied while reading the local sensor.");
            }
            other => panic!("a permission failure must not carry a value: {other:?}"),
        }
        let display = live_display(&reading(
            MetricKey::GpuUtil,
            State::Unsupported,
            None,
            Some("This platform does not support this sensor."),
        ));
        assert!(matches!(
            display,
            LiveDisplay::Unavailable {
                state: State::Unsupported,
                ..
            }
        ));
    }

    #[test]
    fn fresh_and_stale_readings_show_the_value_but_stale_is_marked() {
        let fresh = live_display(&reading(
            MetricKey::RamUsage,
            State::Fresh,
            Some(42.5),
            None,
        ));
        assert_eq!(
            fresh,
            LiveDisplay::Value {
                text: "42.5%".into(),
                severity: Severity::Normal,
                stale: false
            }
        );
        let stale = live_display(&reading(MetricKey::CpuTemp, State::Stale, Some(55.0), None));
        match stale {
            LiveDisplay::Value { text, stale, .. } => {
                assert!(text.contains("55"));
                assert!(text.contains("stale"));
                assert!(stale);
            }
            other => panic!("stale must keep its last value: {other:?}"),
        }
    }

    #[test]
    fn a_value_less_fresh_state_never_invents_zero() {
        let display = live_display(&reading(MetricKey::CpuTemp, State::Fresh, None, None));
        assert!(matches!(
            display,
            LiveDisplay::Unavailable {
                state: State::Unavailable,
                ..
            }
        ));
    }
}
