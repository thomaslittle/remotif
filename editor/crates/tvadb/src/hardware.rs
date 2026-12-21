//! Bounded computer-hardware telemetry for the `hardware` widget.
//!
//! The data source is the desktop computer running Remotif, never the TV. A widget design
//! carries only this configuration: an ordered metric list, chart presentation, refresh/history
//! windows and display overrides. It never names a command, URL, path or executable string.
//!
//! Readings are projected into a fixed allowlist. Raw filesystem contents, command output,
//! machine identifiers, process lists, usernames, environment variables and credentials never
//! enter a snapshot or a design document.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const SOURCE: &str = "computer_hardware";
pub const SCHEMA_VERSION: u64 = 1;
pub const SETTING: &str = "remotif_hardware";
/// First launcher build that renders the native hardware widget from a desktop snapshot.
pub const MIN_VERSION: u64 = 26;
pub const MAX_BYTES: usize = 32768;
/// Widget type a design uses to opt into this source.
pub const WIDGET_TYPE: &str = "hardware";

pub const MIN_REFRESH_SECONDS: u64 = 1;
pub const DEFAULT_REFRESH_SECONDS: u64 = 1;
pub const MAX_REFRESH_SECONDS: u64 = 2;
/// `nvidia-smi` is a subprocess, so the GPU is never queried more often than this even when
/// CPU/RAM refresh every second.
pub const MIN_GPU_INTERVAL_SECONDS: u64 = 2;

pub const DEFAULT_HISTORY_SECONDS: u64 = 60;
/// Bounded by the sample cap at the slowest supported refresh interval.
pub const MAX_HISTORY_SECONDS: u64 = MAX_SAMPLES as u64 * MAX_REFRESH_SECONDS;
/// Hard cap for one metric's in-process history ring and for a serialized snapshot.
pub const MAX_SAMPLES: usize = 120;

pub const DEFAULT_ANIMATION_MS: u64 = 450;
pub const MAX_ANIMATION_MS: u64 = 2_000;

pub const MAX_LABEL_CHARS: usize = 24;
pub const MAX_ERROR_CHARS: usize = 160;

pub const SOURCE_NONE: &str = "No supported sensor";
pub const SOURCE_CPU: &str = "Linux CPU counters";
pub const SOURCE_RAM: &str = "Linux memory counters";
pub const SOURCE_THERMAL: &str = "Linux thermal zone or hwmon";
pub const SOURCE_GPU_SYSFS: &str = "Linux GPU sysfs";
pub const SOURCE_NVIDIA: &str = "NVIDIA driver query";
pub const SOURCE_WINDOWS: &str = "Windows performance counters";
pub const SOURCE_MACOS: &str = "macOS system sensors";

/// Fixed source descriptions. A reading may use one of these, nothing else.
pub const SOURCE_DESCRIPTIONS: [&str; 8] = [
    SOURCE_NONE,
    SOURCE_CPU,
    SOURCE_RAM,
    SOURCE_THERMAL,
    SOURCE_GPU_SYSFS,
    SOURCE_NVIDIA,
    SOURCE_WINDOWS,
    SOURCE_MACOS,
];

/// Platforms a snapshot may name. Capability differs per platform and is reported separately.
pub const PLATFORMS: [&str; 4] = ["linux", "windows", "macos", "other"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricKey {
    CpuTemp,
    GpuTemp,
    CpuUtil,
    GpuUtil,
    RamUsage,
}

impl MetricKey {
    pub const ALL: [MetricKey; 5] = [
        MetricKey::CpuTemp,
        MetricKey::GpuTemp,
        MetricKey::CpuUtil,
        MetricKey::GpuUtil,
        MetricKey::RamUsage,
    ];

    pub fn index(self) -> usize {
        match self {
            MetricKey::CpuTemp => 0,
            MetricKey::GpuTemp => 1,
            MetricKey::CpuUtil => 2,
            MetricKey::GpuUtil => 3,
            MetricKey::RamUsage => 4,
        }
    }

    pub fn spec(self) -> &'static MetricSpec {
        &CATALOG[self.index()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Celsius,
    Fahrenheit,
    Percent,
}

impl Unit {
    pub fn symbol(self) -> &'static str {
        match self {
            Unit::Celsius => "°C",
            Unit::Fahrenheit => "°F",
            Unit::Percent => "%",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChartStyle {
    Filled,
    Bars,
}

impl ChartStyle {
    pub const ALL: [ChartStyle; 2] = [ChartStyle::Filled, ChartStyle::Bars];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grouping {
    /// Temperatures share one chart; utilization shares another; RAM is a bar.
    Pairs,
    /// One small fixed-scale chart per metric, in the widget's metric order.
    Metrics,
}

impl Grouping {
    pub const ALL: [Grouping; 2] = [Grouping::Pairs, Grouping::Metrics];
}

/// Stable temperature chart bounds in Celsius. Presets avoid an auto-scaled y-axis that makes
/// small changes look dramatic. Values are converted when a reading displays Fahrenheit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TemperatureScale {
    /// 20–100 °C: a realistic range for an idle-to-busy desktop CPU/GPU.
    Standard,
    /// 0–120 °C: headroom for unusually cold or hot sensors.
    Wide,
    /// 40–90 °C: more resolution around normal load.
    Narrow,
}

impl TemperatureScale {
    pub const ALL: [TemperatureScale; 3] = [
        TemperatureScale::Standard,
        TemperatureScale::Wide,
        TemperatureScale::Narrow,
    ];

    pub fn celsius_bounds(self) -> (f64, f64) {
        match self {
            TemperatureScale::Standard => (20.0, 100.0),
            TemperatureScale::Wide => (0.0, 120.0),
            TemperatureScale::Narrow => (40.0, 90.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Fresh,
    Stale,
    Unavailable,
    PermissionDenied,
    Unsupported,
}

impl State {
    pub const ALL: [State; 5] = [
        State::Fresh,
        State::Stale,
        State::Unavailable,
        State::PermissionDenied,
        State::Unsupported,
    ];

    /// States that may carry a value. Every other state keeps `value` null.
    pub fn carries_value(self) -> bool {
        matches!(self, State::Fresh | State::Stale)
    }
}

/// Threshold severity for a live value. `unknown` whenever there is no live value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Normal,
    Warning,
    Critical,
    Unknown,
}

/// One fixed metric definition. Values are canonical Celsius for temperatures and percent for
/// utilization/memory, independent of the configured display unit.
#[derive(Clone, Debug)]
pub struct MetricSpec {
    pub key: MetricKey,
    pub label: &'static str,
    pub description: &'static str,
    pub unit: Unit,
    pub min: f64,
    pub max: f64,
    pub warning: f64,
    pub critical: f64,
}

pub const CATALOG: [MetricSpec; 5] = [
    MetricSpec {
        key: MetricKey::CpuTemp,
        label: "CPU TEMP",
        description: "CPU temperature reported by a local thermal sensor.",
        unit: Unit::Celsius,
        min: -20.0,
        max: 150.0,
        warning: 80.0,
        critical: 90.0,
    },
    MetricSpec {
        key: MetricKey::GpuTemp,
        label: "GPU TEMP",
        description: "Discrete or integrated GPU temperature reported by the local driver.",
        unit: Unit::Celsius,
        min: -20.0,
        max: 150.0,
        warning: 83.0,
        critical: 95.0,
    },
    MetricSpec {
        key: MetricKey::CpuUtil,
        label: "CPU LOAD",
        description: "CPU utilization over the last sampling interval.",
        unit: Unit::Percent,
        min: 0.0,
        max: 100.0,
        warning: 80.0,
        critical: 95.0,
    },
    MetricSpec {
        key: MetricKey::GpuUtil,
        label: "GPU LOAD",
        description: "GPU utilization reported by the local driver.",
        unit: Unit::Percent,
        min: 0.0,
        max: 100.0,
        warning: 85.0,
        critical: 97.0,
    },
    MetricSpec {
        key: MetricKey::RamUsage,
        label: "RAM",
        description: "System memory in use, as a percentage of total memory.",
        unit: Unit::Percent,
        min: 0.0,
        max: 100.0,
        warning: 80.0,
        critical: 95.0,
    },
];

/// One selected metric. Array order is display order; `visible:false` hides it without losing
/// its overrides. Thresholds are in the metric's display unit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Metric {
    pub key: MetricKey,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<Unit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default = "visible_by_default")]
    pub visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critical: Option<f64>,
}

fn visible_by_default() -> bool {
    true
}

/// The widget's complete, bounded configuration. It is safe to embed in design JSON: every
/// field is an enum, a bounded number or display text with no executable meaning.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Config {
    pub metrics: Vec<Metric>,
    pub chart_style: ChartStyle,
    pub grouping: Grouping,
    pub temperature_scale: TemperatureScale,
    pub show_grid: bool,
    pub animation_ms: u64,
    pub refresh_seconds: u64,
    pub history_seconds: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            metrics: default_metrics(),
            chart_style: ChartStyle::Filled,
            grouping: Grouping::Pairs,
            temperature_scale: TemperatureScale::Standard,
            show_grid: true,
            animation_ms: DEFAULT_ANIMATION_MS,
            refresh_seconds: DEFAULT_REFRESH_SECONDS,
            history_seconds: DEFAULT_HISTORY_SECONDS,
        }
    }
}

pub fn default_metrics() -> Vec<Metric> {
    MetricKey::ALL
        .into_iter()
        .map(|key| Metric {
            key,
            label: None,
            unit: None,
            color: None,
            visible: true,
            warning: None,
            critical: None,
        })
        .collect()
}

/// True when a Home or screensaver surface has a hardware widget. A design opts in by using the
/// widget type; no source command or local path is named in the document.
pub fn enabled(document: &Value) -> bool {
    ["home", "screensaver"].iter().any(|surface| {
        document["surfaces"][surface]["widgets"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|widget| widget["type"] == WIDGET_TYPE)
    })
}

/// One timestamped value kept for sparklines. `at` is epoch milliseconds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sample {
    pub at: u64,
    pub value: f64,
}

/// One sanitized metric reading. `value` is null unless `state` is `fresh` or `stale`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reading {
    pub key: MetricKey,
    pub label: String,
    pub unit: Unit,
    pub value: Option<f64>,
    pub state: State,
    pub severity: Severity,
    /// Epoch milliseconds of the last successful observation. Null without a value.
    pub observed_at: Option<u64>,
    /// Epoch milliseconds of the last probe attempt.
    pub checked_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub source: String,
    pub warning: f64,
    pub critical: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub history: Vec<Sample>,
}

/// Sanitized snapshot delivered to the renderer/MCP. `state` is the weakest visible reading.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Snapshot {
    pub schema_version: u64,
    pub source: String,
    pub state: State,
    /// Epoch milliseconds of this projection.
    pub checked_at: u64,
    pub platform: String,
    pub readings: Vec<Reading>,
}

pub fn unit_for(metric: &Metric) -> Unit {
    metric.unit.unwrap_or(metric.key.spec().unit)
}

pub fn label_for(metric: &Metric) -> &str {
    metric
        .label
        .as_deref()
        .filter(|label| safe_text(label, MAX_LABEL_CHARS))
        .unwrap_or(metric.key.spec().label)
}

/// Supported display range for a metric in its display unit.
pub fn bounds_for(key: MetricKey, unit: Unit) -> (f64, f64) {
    let spec = key.spec();
    match unit {
        Unit::Celsius => (spec.min, spec.max),
        Unit::Fahrenheit => (
            celsius_to_fahrenheit(spec.min),
            celsius_to_fahrenheit(spec.max),
        ),
        Unit::Percent => (0.0, 100.0),
    }
}

pub fn celsius_to_fahrenheit(celsius: f64) -> f64 {
    celsius * 9.0 / 5.0 + 32.0
}

/// Convert a canonical probe value (Celsius or percent) into the configured display unit.
pub fn to_display(value: f64, unit: Unit) -> f64 {
    match unit {
        Unit::Celsius | Unit::Percent => value,
        Unit::Fahrenheit => celsius_to_fahrenheit(value),
    }
}

/// Effective thresholds in the metric's display unit. Defaults come from the catalog and are
/// converted when the display unit is Fahrenheit.
pub fn thresholds_for(metric: &Metric) -> (f64, f64) {
    let spec = metric.key.spec();
    let unit = unit_for(metric);
    let convert = |value: f64| match unit {
        Unit::Fahrenheit => celsius_to_fahrenheit(value),
        _ => value,
    };
    (
        metric.warning.unwrap_or_else(|| convert(spec.warning)),
        metric.critical.unwrap_or_else(|| convert(spec.critical)),
    )
}

pub fn severity_for(value: f64, warning: f64, critical: f64) -> Severity {
    if !value.is_finite() {
        Severity::Unknown
    } else if value >= critical {
        Severity::Critical
    } else if value >= warning {
        Severity::Warning
    } else {
        Severity::Normal
    }
}

/// Whether a display value is finite and inside the metric's supported range.
pub fn value_in_range(key: MetricKey, unit: Unit, value: f64) -> bool {
    let (min, max) = bounds_for(key, unit);
    value.is_finite() && (min..=max).contains(&value)
}

/// Number of history points retained for sparklines. Zero disables history.
pub fn history_capacity(config: &Config) -> usize {
    if config.history_seconds == 0 {
        return 0;
    }
    let refresh = config.refresh_seconds.max(1);
    config
        .history_seconds
        .div_ceil(refresh)
        .clamp(1, MAX_SAMPLES as u64) as usize
}

/// A reading older than this is stale. A missed refresh never reads as fresh.
pub fn stale_after_ms(config: &Config) -> u64 {
    config.refresh_seconds.max(1).saturating_mul(3).max(6) * 1000
}

/// Display text that may safely appear in design JSON. Rejects URLs, path-like values, shell
/// punctuation, control characters and empty strings.
pub fn safe_text(text: &str, limit: usize) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().count() > limit {
        return false;
    }
    if trimmed.contains("://") || trimmed.contains("..") {
        return false;
    }
    if trimmed.starts_with(&['/', '\\', '~', '.']) {
        return false;
    }
    trimmed.chars().all(|c| {
        !c.is_control()
            && (c.is_alphanumeric()
                || matches!(
                    c,
                    ' ' | '-'
                        | '_'
                        | '.'
                        | '%'
                        | '°'
                        | '/'
                        | '#'
                        | ':'
                        | '+'
                        | '('
                        | ')'
                        | ','
                        | '&'
                        | '\''
                ))
    })
}

fn clean_text(text: &str, limit: usize) -> Option<String> {
    let trimmed = text.trim();
    if safe_text(trimmed, limit) {
        Some(trimmed.to_owned())
    } else {
        None
    }
}

fn clean_message(text: &str, limit: usize) -> Option<String> {
    let filtered: String = text
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect();
    let trimmed = filtered.trim();
    if trimmed.is_empty() || trimmed.contains("://") || trimmed.contains("..") {
        return None;
    }
    if trimmed.starts_with(&['/', '\\', '~']) || trimmed.contains(&['`', '$', '\\']) {
        return None;
    }
    Some(trimmed.to_owned())
}

/// `#RRGGBB` or `#RRGGBBAA`, the design document's color form.
pub fn safe_color(color: &str) -> bool {
    let Some(hex) = color.strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

fn valid_units(key: MetricKey) -> &'static [Unit] {
    match key.spec().unit {
        Unit::Percent => &[Unit::Percent],
        _ => &[Unit::Celsius, Unit::Fahrenheit],
    }
}

impl Config {
    /// Parse and validate a design-provided object. Unknown fields fail instead of widening the
    /// contract, and the error text is bounded for display.
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let config: Config = serde_json::from_value(value.clone())
            .map_err(|error| format!("Hardware configuration is not valid: {error}"))?;
        validate(&config)?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), String> {
        validate(self)
    }
}

/// Build the bounded collector config from the widget's plain, designer-editable props.
/// Array props are parallel to `metrics`; empty entries mean "use the metric default".
pub fn config_from_props(props: &Value) -> Result<Config, String> {
    fn strings(value: &Value, key: &str) -> Vec<String> {
        value[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    }
    fn at(values: &[String], index: usize) -> Option<&str> {
        values
            .get(index)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
    }
    let defaults = Config::default();
    let keys = strings(props, "metrics");
    let keys = if keys.is_empty() {
        defaults
            .metrics
            .iter()
            .map(|metric| serde_json::to_value(metric.key).unwrap_or(Value::Null))
            .filter_map(|value| value.as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    } else {
        keys
    };
    let hidden = strings(props, "hidden");
    let labels = strings(props, "labels");
    let colors = strings(props, "colors");
    let units = strings(props, "units");
    let warnings = strings(props, "warnings");
    let criticals = strings(props, "criticals");
    let mut metrics = Vec::with_capacity(keys.len());
    for (index, key) in keys.iter().enumerate() {
        let key: MetricKey = serde_json::from_value(json!(key))
            .map_err(|_| format!("Unknown hardware metric \"{key}\"."))?;
        let unit = at(&units, index).and_then(|value| match value {
            "celsius" => Some(Unit::Celsius),
            "fahrenheit" => Some(Unit::Fahrenheit),
            "percent" => Some(Unit::Percent),
            _ => None,
        });
        let number = |value: Option<&str>| value.and_then(|value| value.trim().parse::<f64>().ok());
        metrics.push(Metric {
            key,
            label: at(&labels, index).map(str::to_owned),
            unit,
            color: at(&colors, index).map(str::to_owned),
            visible: !hidden.iter().any(|hidden| hidden == key_str(key)),
            warning: number(at(&warnings, index)),
            critical: number(at(&criticals, index)),
        });
    }
    let chart_style = match props["chartStyle"].as_str() {
        Some("bars") => ChartStyle::Bars,
        _ => ChartStyle::Filled,
    };
    let grouping = match props["grouping"].as_str() {
        Some("metrics") => Grouping::Metrics,
        _ => Grouping::Pairs,
    };
    let temperature_scale = match props["temperatureScale"].as_str() {
        Some("wide") => TemperatureScale::Wide,
        Some("narrow") => TemperatureScale::Narrow,
        _ => TemperatureScale::Standard,
    };
    let refresh_seconds = props["refreshSeconds"]
        .as_u64()
        .unwrap_or(DEFAULT_REFRESH_SECONDS)
        .clamp(MIN_REFRESH_SECONDS, MAX_REFRESH_SECONDS);
    let max_history = (refresh_seconds * MAX_SAMPLES as u64).min(MAX_HISTORY_SECONDS);
    let config = Config {
        metrics,
        chart_style,
        grouping,
        temperature_scale,
        show_grid: props["showGrid"].as_bool().unwrap_or(true),
        animation_ms: props["animationMs"]
            .as_u64()
            .unwrap_or(DEFAULT_ANIMATION_MS)
            .min(MAX_ANIMATION_MS),
        refresh_seconds,
        history_seconds: props["historySeconds"]
            .as_u64()
            .unwrap_or(DEFAULT_HISTORY_SECONDS)
            .min(max_history),
    };
    validate(&config)?;
    Ok(config)
}

fn key_str(key: MetricKey) -> &'static str {
    match key {
        MetricKey::CpuTemp => "cpu_temp",
        MetricKey::GpuTemp => "gpu_temp",
        MetricKey::CpuUtil => "cpu_util",
        MetricKey::GpuUtil => "gpu_util",
        MetricKey::RamUsage => "ram_usage",
    }
}

/// Validate everything the collector will later rely on: metric uniqueness/order, bounds,
/// units, colors, labels, threshold ordering and history capacity.
pub fn validate(config: &Config) -> Result<(), String> {
    if config.metrics.is_empty() || config.metrics.len() > MetricKey::ALL.len() {
        return Err("Choose 1–5 hardware metrics.".into());
    }
    if !(MIN_REFRESH_SECONDS..=MAX_REFRESH_SECONDS).contains(&config.refresh_seconds) {
        return Err(format!(
            "Refresh interval must be {MIN_REFRESH_SECONDS}–{MAX_REFRESH_SECONDS} seconds."
        ));
    }
    if config.history_seconds > MAX_HISTORY_SECONDS {
        return Err(format!(
            "History window must be 0–{MAX_HISTORY_SECONDS} seconds."
        ));
    }
    if config.history_seconds > 0
        && config.history_seconds.div_ceil(config.refresh_seconds) > MAX_SAMPLES as u64
    {
        return Err(format!(
            "History covers more than {MAX_SAMPLES} samples at this refresh interval."
        ));
    }
    if config.animation_ms > MAX_ANIMATION_MS {
        return Err(format!(
            "Chart animation must be 0–{MAX_ANIMATION_MS} milliseconds."
        ));
    }
    let mut seen = std::collections::HashSet::new();
    let mut visible = false;
    for metric in &config.metrics {
        if !seen.insert(metric.key) {
            return Err("Each hardware metric may appear only once.".into());
        }
        visible |= metric.visible;
        if metric
            .label
            .as_deref()
            .is_some_and(|label| !safe_text(label, MAX_LABEL_CHARS))
        {
            return Err(format!(
                "Metric labels must be 1–{MAX_LABEL_CHARS} characters without URLs or paths."
            ));
        }
        if metric
            .color
            .as_deref()
            .is_some_and(|color| !safe_color(color))
        {
            return Err("Metric colors must use #RRGGBB or #RRGGBBAA.".into());
        }
        if let Some(unit) = metric.unit {
            if !valid_units(metric.key).contains(&unit) {
                return Err("That unit is not supported for this metric.".into());
            }
        }
        let (min, max) = bounds_for(metric.key, unit_for(metric));
        let (warning, critical) = thresholds_for(metric);
        if !warning.is_finite()
            || !critical.is_finite()
            || warning < min
            || critical > max
            || warning >= critical
        {
            return Err(format!(
                "Warning and critical thresholds must be ordered and inside {min}–{max}."
            ));
        }
    }
    if !visible {
        return Err("At least one hardware metric must be visible.".into());
    }
    Ok(())
}

/// Replace anything outside the contract before a snapshot leaves the collector. Invalid values
/// are downgraded to explicit states; they are never clamped into a plausible-looking reading
/// and never become zero.
pub fn sanitize(snapshot: &mut Snapshot) {
    snapshot.schema_version = SCHEMA_VERSION;
    snapshot.source = SOURCE.to_owned();
    snapshot.platform = if PLATFORMS.contains(&snapshot.platform.as_str()) {
        snapshot.platform.clone()
    } else {
        "other".to_owned()
    };
    for reading in &mut snapshot.readings {
        let spec = reading.key.spec();
        reading.label =
            clean_text(&reading.label, MAX_LABEL_CHARS).unwrap_or_else(|| spec.label.to_owned());
        reading.color = reading
            .color
            .as_deref()
            .filter(|c| safe_color(c))
            .map(str::to_owned);
        reading.source = if SOURCE_DESCRIPTIONS.contains(&reading.source.as_str()) {
            reading.source.clone()
        } else {
            SOURCE_NONE.to_owned()
        };
        reading.error = reading
            .error
            .as_deref()
            .and_then(|error| clean_message(error, MAX_ERROR_CHARS));
        let (min, max) = bounds_for(reading.key, reading.unit);
        if !reading.warning.is_finite()
            || !reading.critical.is_finite()
            || reading.warning < min
            || reading.critical > max
            || reading.warning >= reading.critical
        {
            reading.warning = to_display(spec.warning, reading.unit);
            reading.critical = to_display(spec.critical, reading.unit);
        }
        reading.history.retain(|sample| sample.value.is_finite());
        reading.history.retain(|sample| {
            sample.at <= reading.checked_at
                && value_in_range(reading.key, reading.unit, sample.value)
        });
        if reading.history.len() > MAX_SAMPLES {
            let excess = reading.history.len() - MAX_SAMPLES;
            reading.history.drain(..excess);
        }
        let valid_value = reading
            .value
            .is_some_and(|value| value_in_range(reading.key, reading.unit, value));
        let valid_observation = reading
            .observed_at
            .is_some_and(|observed| observed <= reading.checked_at);
        if reading.state.carries_value() && valid_value && valid_observation {
            reading.severity = severity_for(
                reading.value.unwrap_or(f64::NAN),
                reading.warning,
                reading.critical,
            );
            reading.error = None;
        } else {
            reading.state = if reading.state.carries_value() {
                State::Unavailable
            } else {
                reading.state
            };
            reading.value = None;
            reading.observed_at = None;
            reading.severity = Severity::Unknown;
            reading.history.clear();
            if reading.error.is_none() {
                reading.error = Some(default_error(reading.state).to_owned());
            }
        }
    }
    snapshot.state = aggregate_state(&snapshot.readings);
}

fn default_error(state: State) -> &'static str {
    match state {
        State::Unavailable => "No reading is available.",
        State::PermissionDenied => "Permission denied while reading this sensor.",
        State::Unsupported => "This platform does not support this sensor.",
        State::Stale => "The last reading is outside the freshness window.",
        State::Fresh => "",
    }
}

/// Weakest visible state: every reading fresh is fresh, otherwise the most specific failure.
pub fn aggregate_state(readings: &[Reading]) -> State {
    if readings.is_empty() {
        return State::Unavailable;
    }
    if readings.iter().all(|reading| reading.state == State::Fresh) {
        return State::Fresh;
    }
    if readings
        .iter()
        .any(|reading| reading.state == State::Unsupported)
    {
        return State::Unsupported;
    }
    if readings
        .iter()
        .any(|reading| reading.state == State::PermissionDenied)
    {
        return State::PermissionDenied;
    }
    if readings
        .iter()
        .any(|reading| reading.state == State::Unavailable)
    {
        return State::Unavailable;
    }
    State::Stale
}

/// Structural validation of a sanitized snapshot, including the "no fabricated values" rules.
pub fn validate_snapshot(snapshot: &Snapshot) -> Result<(), String> {
    if snapshot.schema_version != SCHEMA_VERSION || snapshot.source != SOURCE {
        return Err("Snapshot schema or source is not the hardware contract.".into());
    }
    if snapshot.checked_at == 0 {
        return Err("Snapshot has no check time.".into());
    }
    if !PLATFORMS.contains(&snapshot.platform.as_str()) {
        return Err("Snapshot platform is not supported.".into());
    }
    if snapshot.readings.is_empty() || snapshot.readings.len() > MetricKey::ALL.len() {
        return Err("Snapshot must contain 1–5 readings.".into());
    }
    let mut seen = std::collections::HashSet::new();
    for reading in &snapshot.readings {
        if !seen.insert(reading.key) {
            return Err("Snapshot repeats a metric.".into());
        }
        if !safe_text(&reading.label, MAX_LABEL_CHARS) {
            return Err("Reading label is not safe display text.".into());
        }
        if !SOURCE_DESCRIPTIONS.contains(&reading.source.as_str()) {
            return Err("Reading source is not an allowlisted description.".into());
        }
        if reading
            .color
            .as_deref()
            .is_some_and(|color| !safe_color(color))
        {
            return Err("Reading color is not a design color.".into());
        }
        if reading.error.as_deref().is_some_and(|error| {
            error.is_empty()
                || error.chars().count() > MAX_ERROR_CHARS
                || error.chars().any(char::is_control)
        }) {
            return Err("Reading error text is not bounded display text.".into());
        }
        if reading.checked_at == 0 || reading.checked_at > snapshot.checked_at {
            return Err("Reading check time is invalid.".into());
        }
        let (min, max) = bounds_for(reading.key, reading.unit);
        if !reading.warning.is_finite()
            || !reading.critical.is_finite()
            || reading.warning < min
            || reading.critical > max
            || reading.warning >= reading.critical
        {
            return Err("Reading thresholds are invalid.".into());
        }
        if reading.history.len() > MAX_SAMPLES {
            return Err("Reading history exceeds the sample cap.".into());
        }
        let mut last_at = 0;
        for sample in &reading.history {
            if !sample.value.is_finite()
                || !value_in_range(reading.key, reading.unit, sample.value)
                || sample.at == 0
                || sample.at < last_at
            {
                return Err("Reading history is not ordered finite data.".into());
            }
            last_at = sample.at;
        }
        if reading.state.carries_value() {
            let Some(value) = reading.value else {
                return Err("A fresh or stale reading must carry a value.".into());
            };
            if !value_in_range(reading.key, reading.unit, value) {
                return Err("Reading value is outside its supported range.".into());
            }
            let Some(observed) = reading.observed_at else {
                return Err("A fresh or stale reading must carry an observation time.".into());
            };
            if observed > reading.checked_at || last_at > observed {
                return Err("Reading observation time is inconsistent.".into());
            }
            if reading.error.is_some() {
                return Err("A fresh or stale reading must not carry an error.".into());
            }
            if reading.severity != severity_for(value, reading.warning, reading.critical) {
                return Err("Reading severity does not match its thresholds.".into());
            }
        } else {
            if reading.value.is_some() || reading.observed_at.is_some() {
                return Err("A failed reading must not carry a value or observation time.".into());
            }
            if reading.severity != Severity::Unknown {
                return Err("A failed reading must not claim a severity.".into());
            }
            if !reading.history.is_empty() {
                return Err("A failed reading must not carry history.".into());
            }
            if reading.error.is_none() {
                return Err("A failed reading must explain its state.".into());
            }
        }
    }
    if snapshot.state != aggregate_state(&snapshot.readings) {
        return Err("Snapshot state does not match its readings.".into());
    }
    Ok(())
}

/// JSON-level validation for a design/launcher boundary.
pub fn valid_snapshot(value: &Value) -> bool {
    serde_json::from_value::<Snapshot>(value.clone())
        .ok()
        .is_some_and(|snapshot| validate_snapshot(&snapshot).is_ok())
}

/// Discovery for MCP and the Designer: what the source can report, on which platform, with
/// which bounds. It contains no executable instruction, URL, environment value or command.
pub fn discovery() -> Value {
    let metrics: Vec<Value> = CATALOG
        .iter()
        .map(|spec| {
            json!({
                "key": spec.key,
                "label": spec.label,
                "description": spec.description,
                "unit": spec.unit,
                "unitSymbol": spec.unit.symbol(),
                "min": spec.min,
                "max": spec.max,
                "warning": spec.warning,
                "critical": spec.critical,
                "requiresPrivilege": false,
            })
        })
        .collect();
    json!({
        "schemaVersion": SCHEMA_VERSION,
        "source": SOURCE,
        "title": "Computer hardware",
        "description": "CPU and GPU temperature and utilization plus memory usage from the computer running Remotif. TV hardware is never read.",
        "dataSource": "desktop",
        "syntheticValues": false,
        "requiresPrivilege": false,
        "network": false,
        "platforms": {
            "linux": "supported",
            "windows": "unsupported",
            "macos": "unsupported",
        },
        "chartStyles": ChartStyle::ALL.map(|p| serde_json::to_value(p).unwrap_or(Value::Null)),
        "groupings": Grouping::ALL.map(|p| serde_json::to_value(p).unwrap_or(Value::Null)),
        "temperatureScales": TemperatureScale::ALL.map(|preset| {
            let (min, max) = preset.celsius_bounds();
            json!({
                "value": serde_json::to_value(preset).unwrap_or(Value::Null),
                "minCelsius": min,
                "maxCelsius": max,
            })
        }),
        "utilizationScale": {"min": 0.0, "max": 100.0, "fixed": true},
        "metrics": metrics,
        "states": State::ALL,
        "defaults": serde_json::to_value(Config::default()).unwrap_or(Value::Null),
        "bounds": {
            "refreshSeconds": {"min": MIN_REFRESH_SECONDS, "max": MAX_REFRESH_SECONDS, "default": DEFAULT_REFRESH_SECONDS},
            "gpuSeconds": {"min": MIN_GPU_INTERVAL_SECONDS, "max": MIN_GPU_INTERVAL_SECONDS, "fixed": true},
            "historySeconds": {"min": 0, "max": MAX_HISTORY_SECONDS, "default": DEFAULT_HISTORY_SECONDS},
            "animationMs": {"min": 0, "max": MAX_ANIMATION_MS, "default": DEFAULT_ANIMATION_MS},
            "maxSamples": MAX_SAMPLES,
            "maxLabelChars": MAX_LABEL_CHARS,
            "maxErrorChars": MAX_ERROR_CHARS,
        },
        "notes": [
            "Missing sensors, permission denials, unsupported platforms and collector errors report an explicit state; value stays null.",
            "A reading older than the freshness window is marked stale and is never refreshed by rendering it.",
            "CPU and RAM are sampled at the configured 1–2 second interval; the GPU uses the same collector but is queried no more than once every 2 seconds because the driver helper is a subprocess.",
            "The configuration selects and displays readings only; it cannot run commands or read files.",
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reading(key: MetricKey, state: State, value: Option<f64>) -> Reading {
        let spec = key.spec();
        Reading {
            key,
            label: spec.label.into(),
            unit: spec.unit,
            value,
            state,
            severity: value
                .filter(|_| state.carries_value())
                .map(|value| severity_for(value, spec.warning, spec.critical))
                .unwrap_or(Severity::Unknown),
            observed_at: value.map(|_| 1_000),
            checked_at: 1_000,
            error: None,
            source: SOURCE_NONE.into(),
            warning: spec.warning,
            critical: spec.critical,
            color: None,
            history: Vec::new(),
        }
    }

    fn snapshot(readings: Vec<Reading>) -> Snapshot {
        Snapshot {
            schema_version: SCHEMA_VERSION,
            source: SOURCE.into(),
            state: aggregate_state(&readings),
            checked_at: 1_000,
            platform: "linux".into(),
            readings,
        }
    }

    #[test]
    fn defaults_cover_the_five_metrics_in_order() {
        let config = Config::default();
        assert_eq!(config.chart_style, ChartStyle::Filled);
        assert_eq!(config.grouping, Grouping::Pairs);
        assert_eq!(config.temperature_scale, TemperatureScale::Standard);
        assert!(config.show_grid);
        assert_eq!(config.animation_ms, DEFAULT_ANIMATION_MS);
        assert_eq!(config.refresh_seconds, 1);
        assert_eq!(config.history_seconds, 60);
        assert_eq!(
            config.metrics.iter().map(|m| m.key).collect::<Vec<_>>(),
            MetricKey::ALL
        );
        assert!(config.validate().is_ok());
        assert_eq!(history_capacity(&config), 60);
        assert_eq!(stale_after_ms(&config), 6_000);
        assert_eq!(TemperatureScale::Standard.celsius_bounds(), (20.0, 100.0));
        assert_eq!(bounds_for(MetricKey::CpuUtil, Unit::Percent), (0.0, 100.0));
    }

    #[test]
    fn json_rejects_unknown_fields_and_keys() {
        assert!(
            Config::from_json(&json!({"metrics":[{"key":"cpu_temp"}],"command":"sensors"}))
                .is_err()
        );
        assert!(Config::from_json(&json!({"metrics":[{"key":"cpu_temp","run":"x"}]})).is_err());
        assert!(Config::from_json(&json!({"metrics":[{"key":"disk_usage"}]})).is_err());
        let ok = Config::from_json(&json!({"metrics":[{"key":"ram_usage","chartStyle":"bars"}]}));
        assert!(ok.is_err(), "metric-local chart options must be refused");
        let ok = Config::from_json(&json!({"metrics":[{"key":"ram_usage"}],"chartStyle":"bars"}))
            .expect("valid config");
        assert_eq!(ok.chart_style, ChartStyle::Bars);
        let ok = Config::from_json(&json!({"metrics":[{"key":"ram_usage"}],"refreshSeconds":3}));
        assert!(
            ok.is_err(),
            "refresh above two seconds is outside the contract"
        );
    }

    #[test]
    fn bounds_units_colors_labels_and_thresholds_are_validated() {
        let base = Config::default();
        let mut bad = base.clone();
        bad.refresh_seconds = 0;
        assert!(bad.validate().is_err());
        bad.refresh_seconds = 3;
        assert!(bad.validate().is_err());
        bad = base.clone();
        bad.history_seconds = MAX_HISTORY_SECONDS + 1;
        assert!(bad.validate().is_err());
        bad = base.clone();
        bad.refresh_seconds = 1;
        bad.history_seconds = 240;
        assert!(
            bad.validate().is_err(),
            "history must not exceed 120 samples"
        );
        bad.refresh_seconds = 2;
        assert!(bad.validate().is_ok(), "240 seconds is 120 samples at 2 s");
        bad = base.clone();
        bad.animation_ms = MAX_ANIMATION_MS + 1;
        assert!(bad.validate().is_err());
        bad = base.clone();
        bad.metrics.push(base.metrics[0].clone());
        assert!(bad.validate().is_err());
        bad = base.clone();
        bad.metrics
            .iter_mut()
            .for_each(|metric| metric.visible = false);
        assert!(bad.validate().is_err());
        bad = base.clone();
        bad.metrics[0].label = Some("https://example.com".into());
        assert!(bad.validate().is_err());
        bad = base.clone();
        bad.metrics[0].label = Some("/etc/passwd".into());
        assert!(bad.validate().is_err());
        bad = base.clone();
        bad.metrics[0].color = Some("red".into());
        assert!(bad.validate().is_err());
        bad = base.clone();
        bad.metrics[0].unit = Some(Unit::Percent);
        assert!(
            bad.validate().is_err(),
            "temperature needs a temperature unit"
        );
        bad = base.clone();
        bad.metrics[0].warning = Some(95.0);
        bad.metrics[0].critical = Some(90.0);
        assert!(bad.validate().is_err());
        bad = base.clone();
        bad.metrics[0].warning = Some(-40.0);
        assert!(bad.validate().is_err());
        let mut good = base.clone();
        good.metrics[0].unit = Some(Unit::Fahrenheit);
        good.metrics[0].label = Some("CPU (PACKAGE)".into());
        good.metrics[0].color = Some("#7FE8C8".into());
        assert!(good.validate().is_ok());
        assert_eq!(
            bounds_for(MetricKey::CpuTemp, Unit::Fahrenheit),
            (-4.0, 302.0)
        );
    }

    #[test]
    fn fahrenheit_thresholds_convert_and_severity_follows_them() {
        let mut metric = default_metrics()[0].clone();
        assert_eq!(thresholds_for(&metric), (80.0, 90.0));
        metric.unit = Some(Unit::Fahrenheit);
        assert_eq!(thresholds_for(&metric), (176.0, 194.0));
        assert_eq!(to_display(80.0, Unit::Fahrenheit), 176.0);
        assert_eq!(severity_for(79.9, 80.0, 90.0), Severity::Normal);
        assert_eq!(severity_for(80.0, 80.0, 90.0), Severity::Warning);
        assert_eq!(severity_for(90.0, 80.0, 90.0), Severity::Critical);
    }

    #[test]
    fn failed_states_keep_null_values_and_explain_themselves() {
        for state in [
            State::Unavailable,
            State::PermissionDenied,
            State::Unsupported,
        ] {
            let mut value = snapshot(vec![reading(MetricKey::CpuTemp, state, None)]);
            sanitize(&mut value);
            let reading = &value.readings[0];
            assert_eq!(reading.state, state);
            assert_eq!(reading.value, None);
            assert!(reading.severity == Severity::Unknown);
            assert!(reading.error.is_some(), "failure needs explicit text");
            assert!(validate_snapshot(&value).is_ok());
        }
    }

    #[test]
    fn sanitize_downgrades_invalid_values_instead_of_faking_zero() {
        let mut value = snapshot(vec![
            reading(MetricKey::CpuTemp, State::Fresh, None),
            reading(MetricKey::GpuTemp, State::Fresh, Some(999.0)),
            reading(MetricKey::CpuUtil, State::Fresh, Some(f64::NAN)),
            reading(MetricKey::RamUsage, State::Fresh, Some(42.0)),
        ]);
        sanitize(&mut value);
        assert_eq!(value.readings[0].state, State::Unavailable);
        assert_eq!(value.readings[1].state, State::Unavailable);
        assert_eq!(value.readings[2].state, State::Unavailable);
        assert_eq!(value.readings[3].state, State::Fresh);
        assert_eq!(value.readings[3].value, Some(42.0));
        assert_eq!(value.readings[3].severity, Severity::Normal);
        for reading in &value.readings[..3] {
            assert_eq!(reading.value, None, "no zero or clamped substitute");
            assert!(reading.error.is_some());
        }
        assert!(validate_snapshot(&value).is_ok());
    }

    #[test]
    fn sanitize_bounds_text_and_history_and_keeps_stale_explicit() {
        let mut value = snapshot(vec![reading(MetricKey::CpuUtil, State::Stale, Some(55.0))]);
        value.readings[0].label = "CPU\u{0007} LOAD https://example.com".into();
        value.readings[0].error = Some("x".repeat(MAX_ERROR_CHARS + 40));
        value.readings[0].source = "/proc/stat".into();
        value.readings[0].history = (0..200)
            .map(|i| Sample {
                at: i as u64 + 1,
                value: if i == 0 { f64::INFINITY } else { 50.0 },
            })
            .collect();
        sanitize(&mut value);
        let reading = &value.readings[0];
        assert_eq!(reading.state, State::Stale);
        assert_eq!(reading.value, Some(55.0));
        assert_eq!(reading.label, "CPU LOAD");
        assert_eq!(reading.source, SOURCE_NONE);
        assert!(reading.error.is_none());
        assert!(reading.history.len() <= MAX_SAMPLES);
        assert!(reading.history.iter().all(|s| s.value.is_finite()));
        assert!(validate_snapshot(&value).is_ok());
    }

    #[test]
    fn snapshot_validation_rejects_unknown_fields_and_inconsistent_states() {
        let good = snapshot(vec![reading(MetricKey::RamUsage, State::Fresh, Some(50.0))]);
        assert!(validate_snapshot(&good).is_ok());
        let mut wrong_state = good.clone();
        wrong_state.state = State::Stale;
        assert!(validate_snapshot(&wrong_state).is_err());
        let mut invented = good.clone();
        invented.readings[0].state = State::Unavailable;
        invented.readings[0].error = Some("No reading is available.".into());
        invented.state = State::Unavailable;
        assert!(
            validate_snapshot(&invented).is_err(),
            "value must be cleared"
        );
        let mut json = serde_json::to_value(&good).unwrap();
        json["command"] = json!("sensors");
        assert!(!valid_snapshot(&json));
        json = serde_json::to_value(&good).unwrap();
        json["readings"][0]["machineId"] = json!("abc");
        assert!(!valid_snapshot(&json));
        assert!(valid_snapshot(&serde_json::to_value(&good).unwrap()));
    }

    #[test]
    fn safe_text_rejects_executable_paths_and_urls() {
        assert!(safe_text("CPU TEMP", 24));
        assert!(safe_text("GPU (PACKAGE)", 24));
        assert!(!safe_text("", 24));
        assert!(!safe_text("a\nb", 24));
        assert!(!safe_text("https://example.com", 24));
        assert!(!safe_text("/etc/shadow", 24));
        assert!(!safe_text("~/secret", 24));
        assert!(!safe_text("`id`", 24));
        assert!(!safe_text("$(reboot)", 24));
        assert!(!safe_text(&"x".repeat(25), 24));
    }

    #[test]
    fn a_design_opts_in_only_with_a_surface_hardware_widget() {
        assert!(enabled(
            &json!({"surfaces":{"home":{"widgets":[{"type":"hardware"}]}}})
        ));
        assert!(enabled(
            &json!({"surfaces":{"screensaver":{"widgets":[{"type":"hardware","props":{"metrics":[]}}]}}})
        ));
        assert!(!enabled(&json!({"hardware":{"type":"hardware"}})));
        assert!(!enabled(
            &json!({"surfaces":{"home":{"widgets":[{"type":"text"}]}}})
        ));
    }

    #[test]
    fn discovery_is_static_safe_and_has_no_command_surface() {
        let value = discovery();
        assert_eq!(value["source"], SOURCE);
        assert_eq!(value["syntheticValues"], false);
        assert_eq!(value["dataSource"], "desktop");
        assert_eq!(value["metrics"].as_array().unwrap().len(), 5);
        assert_eq!(value["states"].as_array().unwrap().len(), 5);
        let text = value.to_string();
        for forbidden in ["://", "/proc", "/sys", "nvidia-smi", "sudo", "$", "`"] {
            assert!(!text.contains(forbidden), "discovery leaked {forbidden}");
        }
        assert!(value["defaults"].get("command").is_none());
        assert_eq!(value["defaults"]["refreshSeconds"], 1);
        assert_eq!(value["bounds"]["gpuSeconds"]["fixed"], true);
        assert_eq!(value["utilizationScale"]["max"], 100.0);
        assert_eq!(value["temperatureScales"].as_array().unwrap().len(), 3);
    }
}

#[cfg(test)]
mod prop_tests {
    use super::*;

    #[test]
    fn plain_designer_props_build_the_bounded_config() {
        let config = config_from_props(&json!({
            "metrics":["gpu_temp","cpu_util","ram_usage"],
            "hidden":["ram_usage"],
            "labels":["GPU","CPU","MEM"],
            "units":["fahrenheit","percent","percent"],
            "colors":["#FF8800","","#00AAFF"],
            "warnings":["70","",""],
            "criticals":["85","",""],
            "chartStyle":"bars",
            "grouping":"metrics",
            "temperatureScale":"narrow",
            "showGrid":false,
            "animationMs":900,
            "refreshSeconds":2,
            "historySeconds":30
        }))
        .unwrap();
        assert_eq!(config.metrics.len(), 3);
        assert_eq!(config.metrics[0].key, MetricKey::GpuTemp);
        assert_eq!(config.metrics[0].unit, Some(Unit::Fahrenheit));
        assert!(!config.metrics[2].visible);
        assert_eq!(config.chart_style, ChartStyle::Bars);
        assert_eq!(config.grouping, Grouping::Metrics);
        assert_eq!(config.temperature_scale, TemperatureScale::Narrow);
        assert!(!config.show_grid);
        assert_eq!(config.animation_ms, 900);
        assert_eq!(config.refresh_seconds, 2);
        assert_eq!(config.history_seconds, 30);
        assert!(config_from_props(&json!({"metrics":["bogus"]})).is_err());
        let legacy = config_from_props(&json!({"metrics":["cpu_temp"],"refreshSeconds":5}))
            .expect("design values are normalized to the supported cadence");
        assert_eq!(legacy.refresh_seconds, MAX_REFRESH_SECONDS);
    }

    #[test]
    fn schema_properties_are_the_bounded_widget_props() {
        let schema: Value =
            serde_json::from_str(include_str!("../../../../schema/widgets/hardware.json"))
                .expect("bundled hardware schema");
        assert_eq!(schema["type"], WIDGET_TYPE);
        let props = schema["properties"].as_array().expect("properties");
        let names: Vec<&str> = props
            .iter()
            .filter_map(|prop| prop["name"].as_str())
            .collect();
        assert_eq!(
            names,
            [
                "metrics",
                "hidden",
                "labels",
                "colors",
                "units",
                "warnings",
                "criticals",
                "chartStyle",
                "grouping",
                "temperatureScale",
                "showGrid",
                "animationMs",
                "refreshSeconds",
                "historySeconds"
            ]
        );

        let defaults: serde_json::Map<String, Value> = props
            .iter()
            .filter_map(|prop| Some((prop["name"].as_str()?.to_owned(), prop["default"].clone())))
            .collect();
        let config = config_from_props(&Value::Object(defaults)).expect("schema defaults validate");
        assert_eq!(config.metrics.len(), 5);
        assert_eq!(
            config
                .metrics
                .iter()
                .map(|metric| metric.key)
                .collect::<Vec<_>>(),
            MetricKey::ALL
        );
        assert_eq!(config.chart_style, ChartStyle::Filled);
        assert_eq!(config.grouping, Grouping::Pairs);
        assert_eq!(config.temperature_scale, TemperatureScale::Standard);
        assert!(config.show_grid);
        assert_eq!(config.animation_ms, DEFAULT_ANIMATION_MS);
        assert_eq!(config.refresh_seconds, DEFAULT_REFRESH_SECONDS);
        assert_eq!(config.history_seconds, DEFAULT_HISTORY_SECONDS);

        let refresh = props
            .iter()
            .find(|prop| prop["name"] == "refreshSeconds")
            .expect("refresh prop");
        assert_eq!(refresh["default"], DEFAULT_REFRESH_SECONDS);
        assert_eq!(refresh["min"], MIN_REFRESH_SECONDS);
        assert_eq!(refresh["max"], MAX_REFRESH_SECONDS);
        assert_eq!(refresh["max"], 2);
        let animation = props
            .iter()
            .find(|prop| prop["name"] == "animationMs")
            .expect("animation prop");
        assert_eq!(animation["default"], DEFAULT_ANIMATION_MS);
        assert_eq!(animation["max"], MAX_ANIMATION_MS);
        let history = props
            .iter()
            .find(|prop| prop["name"] == "historySeconds")
            .expect("history prop");
        assert_eq!(history["default"], DEFAULT_HISTORY_SECONDS);
        assert_eq!(history["min"], 0);
        assert_eq!(history["max"], MAX_HISTORY_SECONDS);
    }

    #[test]
    fn config_json_round_trips_through_the_bounded_contract() {
        let config = Config::default();
        let value = serde_json::to_value(&config).expect("config serializes");
        assert_eq!(Config::from_json(&value).expect("config validates"), config);

        let mut tuned = config.clone();
        tuned.chart_style = ChartStyle::Bars;
        tuned.grouping = Grouping::Metrics;
        tuned.temperature_scale = TemperatureScale::Narrow;
        tuned.show_grid = false;
        tuned.animation_ms = 120;
        tuned.refresh_seconds = 2;
        tuned.history_seconds = 30;
        tuned.metrics[0].label = Some("CPU PACKAGE".into());
        tuned.metrics[0].unit = Some(Unit::Fahrenheit);
        tuned.metrics[0].color = Some("#7FE8C8".into());
        tuned.metrics[0].warning = Some(176.0);
        tuned.metrics[0].critical = Some(194.0);
        tuned.metrics[1].visible = false;
        let value = serde_json::to_value(&tuned).expect("tuned config serializes");
        assert_eq!(
            Config::from_json(&value).expect("tuned config validates"),
            tuned
        );
    }
}
