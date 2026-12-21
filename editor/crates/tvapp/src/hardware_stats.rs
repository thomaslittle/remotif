//! Bounded, in-process telemetry collector for the `hardware` widget.
//!
//! The desktop computer is the only source. Linux probes read procfs/sysfs directly and use one
//! fixed NVIDIA helper when that driver is present; no shell, no privileged service and no
//! background daemon. Windows and macOS compile to explicit `unsupported` readings.
//!
//! The collector keeps a small per-metric ring in memory. Values are canonical Celsius/percent
//! until projection, where the configured display unit and thresholds are applied.
use serde_json::Value;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tvadb::hardware::{self, Config, MetricKey, Reading, Sample, Severity, Snapshot, State};

/// A one-shot read waits this long for a second `/proc/stat` sample. Persistent collectors use
/// their normal refresh interval instead.
const CPU_SAMPLE_WINDOW: Duration = Duration::from_millis(120);
const FIRST_CPU_ERROR: &str = "Collecting the first CPU utilization sample.";
const PENDING_ERROR: &str = "Waiting for the first sample.";

#[derive(Clone, Copy)]
struct Probe {
    state: State,
    /// Canonical value: Celsius or percent. `None` for every failed state.
    value: Option<f64>,
    error: Option<&'static str>,
    source: &'static str,
}

impl Probe {
    fn fresh(value: f64, source: &'static str) -> Self {
        Self {
            state: State::Fresh,
            value: Some(value),
            error: None,
            source,
        }
    }

    fn failed(state: State, error: &'static str, source: &'static str) -> Self {
        Self {
            state,
            value: None,
            error: Some(error),
            source,
        }
    }
}

#[derive(Clone)]
struct Cached {
    probe: Probe,
    observed_at: Option<u64>,
    checked_at: u64,
}

impl Cached {
    fn pending(now: u64) -> Self {
        Self {
            probe: Probe::failed(State::Unavailable, PENDING_ERROR, hardware::SOURCE_NONE),
            observed_at: None,
            checked_at: now,
        }
    }
}

#[derive(Default)]
struct NvidiaCache {
    checked: Option<Instant>,
    helper: Option<std::path::PathBuf>,
}

// ---------------------------------------------------------------------------------------------
// Platform probes
// ---------------------------------------------------------------------------------------------

#[cfg(target_os = "linux")]
mod probes {
    use super::{Probe, State, hardware};
    use std::{
        io::{BufRead, BufReader, Read},
        path::{Path, PathBuf},
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    const NO_CPU_TEMP: &str = "No CPU temperature sensor is exposed on this computer.";
    const READ_FAILED: &str = "The local sensor could not be read.";
    const DENIED: &str = "Permission denied while reading the local sensor.";
    const NVIDIA_MISSING: &str = "The NVIDIA driver is present but its helper is not installed.";
    const NVIDIA_FAILED: &str = "The NVIDIA driver helper did not return a reading.";
    const NVIDIA_TIMEOUT: &str = "The NVIDIA driver helper did not answer in time.";
    const NVIDIA_TEMP_MISSING: &str = "The NVIDIA driver did not report GPU temperature.";
    const NVIDIA_UTIL_MISSING: &str = "The NVIDIA driver did not report GPU utilization.";
    const NVIDIA_TIMEOUT_WINDOW: Duration = Duration::from_millis(700);
    const NVIDIA_RECHECK: Duration = Duration::from_secs(60);

    fn read_bounded(path: &Path, max: usize) -> Result<String, std::io::Error> {
        let mut bytes = Vec::with_capacity(max.min(4096));
        std::fs::File::open(path)?
            .take(max as u64)
            .read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn read_line_bounded(path: &Path, max: usize) -> Result<String, std::io::Error> {
        let mut line = String::new();
        BufReader::new(std::fs::File::open(path)?)
            .take(max as u64)
            .read_line(&mut line)?;
        Ok(line)
    }

    fn io_failure(error: std::io::Error, missing: &'static str, source: &'static str) -> Probe {
        if error.kind() == std::io::ErrorKind::PermissionDenied {
            Probe::failed(State::PermissionDenied, DENIED, source)
        } else if error.kind() == std::io::ErrorKind::NotFound {
            Probe::failed(State::Unavailable, missing, source)
        } else {
            Probe::failed(State::Unavailable, READ_FAILED, source)
        }
    }

    // ---- CPU utilization -------------------------------------------------------------------

    /// Returns `(total jiffies, idle jiffies)` for the aggregate `cpu` line.
    pub(crate) fn parse_cpu_line(line: &str) -> Option<(u64, u64)> {
        let mut parts = line.split_whitespace();
        if parts.next()? != "cpu" {
            return None;
        }
        let mut values = [0u64; 8];
        let mut count = 0;
        for part in parts.take(8) {
            values[count] = part.parse().ok()?;
            count += 1;
        }
        if count < 4 {
            return None;
        }
        let total: u64 = values[..count].iter().sum();
        let idle = values[3] + values[4];
        (total > 0 && idle <= total).then_some((total, idle))
    }

    pub(crate) fn cpu_utilization(previous: (u64, u64), current: (u64, u64)) -> Option<f64> {
        let total = current.0.checked_sub(previous.0)?;
        let idle = current.1.checked_sub(previous.1)?;
        if total == 0 || idle > total {
            return None;
        }
        Some(((total - idle) as f64 / total as f64 * 100.0).clamp(0.0, 100.0))
    }

    pub(super) fn cpu_util(previous: &mut Option<(u64, u64)>) -> Probe {
        let line = match read_line_bounded(Path::new("/proc/stat"), 32 * 1024) {
            Ok(line) => line,
            Err(error) => {
                return io_failure(
                    error,
                    "This computer does not expose CPU counters.",
                    hardware::SOURCE_CPU,
                );
            }
        };
        let Some(counters) = parse_cpu_line(&line) else {
            return Probe::failed(
                State::Unavailable,
                "The CPU counters were not in the expected format.",
                hardware::SOURCE_CPU,
            );
        };
        let Some(before) = previous.replace(counters) else {
            return Probe::failed(
                State::Unavailable,
                super::FIRST_CPU_ERROR,
                hardware::SOURCE_CPU,
            );
        };
        match cpu_utilization(before, counters) {
            Some(value) => Probe::fresh(value, hardware::SOURCE_CPU),
            None => Probe::failed(
                State::Unavailable,
                "The CPU counters did not advance since the last sample.",
                hardware::SOURCE_CPU,
            ),
        }
    }

    // ---- Memory ----------------------------------------------------------------------------

    pub(crate) fn parse_meminfo(text: &str) -> Option<f64> {
        let mut total = None;
        let mut available = None;
        let mut free = None;
        for line in text.lines().take(256) {
            let Some((key, rest)) = line.split_once(':') else {
                continue;
            };
            let Some(value) = rest
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<u64>().ok())
            else {
                continue;
            };
            match key {
                "MemTotal" => total = Some(value),
                "MemAvailable" => available = Some(value),
                "MemFree" => free = Some(value),
                _ => {}
            }
        }
        let total = total?;
        let available = available.or(free)?;
        if total == 0 || available > total {
            return None;
        }
        Some((total - available) as f64 / total as f64 * 100.0)
    }

    pub(super) fn ram() -> Probe {
        let text = match read_bounded(Path::new("/proc/meminfo"), 64 * 1024) {
            Ok(text) => text,
            Err(error) => {
                return io_failure(
                    error,
                    "This computer does not expose memory counters.",
                    hardware::SOURCE_RAM,
                );
            }
        };
        match parse_meminfo(&text) {
            Some(value) => Probe::fresh(value, hardware::SOURCE_RAM),
            None => Probe::failed(
                State::Unavailable,
                "The memory counters were not in the expected format.",
                hardware::SOURCE_RAM,
            ),
        }
    }

    // ---- CPU temperature -------------------------------------------------------------------

    pub(crate) fn parse_millidegrees(text: &str) -> Option<f64> {
        let raw: i64 = text.trim().parse().ok()?;
        let celsius = raw as f64 / 1000.0;
        (celsius.is_finite() && (-20.0..=150.0).contains(&celsius)).then_some(celsius)
    }

    fn cpu_thermal_rank(kind: &str) -> Option<u8> {
        let kind = kind.trim().to_ascii_lowercase();
        for (rank, needle) in [
            (0, "x86_pkg_temp"),
            (0, "coretemp"),
            (0, "k10temp"),
            (0, "zenpower"),
            (1, "cpu_thermal"),
            (1, "soc_thermal"),
            (1, "package"),
            (1, "tdie"),
            (1, "cpu"),
        ] {
            if kind.contains(needle) {
                return Some(rank);
            }
        }
        None
    }

    pub(super) fn cpu_temp() -> Probe {
        cpu_temp_from(
            Path::new("/sys/class/thermal"),
            Path::new("/sys/class/hwmon"),
        )
    }

    fn cpu_temp_from(thermal: &Path, hwmon: &Path) -> Probe {
        let mut best: Option<(u8, f64)> = None;
        let mut denied = false;
        let zones = std::fs::read_dir(thermal).ok();
        for entry in zones.into_iter().flatten().take(64) {
            let Ok(entry) = entry else {
                continue;
            };
            if !entry
                .file_name()
                .to_string_lossy()
                .starts_with("thermal_zone")
            {
                continue;
            }
            let path = entry.path();
            let kind = match read_bounded(&path.join("type"), 64) {
                Ok(kind) => kind,
                Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                    denied = true;
                    continue;
                }
                Err(_) => continue,
            };
            let Some(rank) = cpu_thermal_rank(&kind) else {
                continue;
            };
            let raw = match read_bounded(&path.join("temp"), 32) {
                Ok(raw) => raw,
                Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                    denied = true;
                    continue;
                }
                Err(_) => continue,
            };
            let Some(value) = parse_millidegrees(&raw) else {
                continue;
            };
            if best.is_none_or(|(best_rank, _)| rank < best_rank) {
                best = Some((rank, value));
            }
        }
        if best.is_none() {
            if let Some(value) = hwmon_cpu_temp(hwmon) {
                best = Some((0, value));
            }
        }
        match best {
            Some((_, value)) => Probe::fresh(value, hardware::SOURCE_THERMAL),
            None if denied => {
                Probe::failed(State::PermissionDenied, DENIED, hardware::SOURCE_THERMAL)
            }
            None => Probe::failed(State::Unavailable, NO_CPU_TEMP, hardware::SOURCE_THERMAL),
        }
    }

    /// Bounded fallback for CPUs whose package sensor is only exposed by hwmon
    /// (k10temp/coretemp/zenpower). Driver and label ranking reject GPU, NVMe
    /// and network sensors that also live under /sys/class/hwmon.
    fn hwmon_cpu_temp(root: &Path) -> Option<f64> {
        let entries = std::fs::read_dir(root).ok()?;
        let mut best: Option<(u8, u8, f64)> = None;
        for entry in entries.take(32) {
            let Ok(entry) = entry else { continue };
            let dir = entry.path();
            let Ok(driver) = read_bounded(&dir.join("name"), 64) else {
                continue;
            };
            let Some(driver_rank) = cpu_hwmon_rank(&driver) else {
                continue;
            };
            let mut sensor: Option<(u8, f64)> = None;
            for index in 1..=16 {
                let label =
                    read_bounded(&dir.join(format!("temp{index}_label")), 64).unwrap_or_default();
                let Some(label_rank) = cpu_temp_label_rank(&label) else {
                    continue;
                };
                let Ok(raw) = read_bounded(&dir.join(format!("temp{index}_input")), 32) else {
                    continue;
                };
                let Some(value) = parse_millidegrees(&raw) else {
                    continue;
                };
                if sensor.is_none_or(|(rank, _)| label_rank < rank) {
                    sensor = Some((label_rank, value));
                }
            }
            if let Some((label_rank, value)) = sensor
                && best.is_none_or(|(driver_best, label_best, _)| {
                    (driver_rank, label_rank) < (driver_best, label_best)
                })
            {
                best = Some((driver_rank, label_rank, value));
            }
        }
        best.map(|(_, _, value)| value)
    }

    fn cpu_hwmon_rank(driver: &str) -> Option<u8> {
        let driver = driver.trim().to_ascii_lowercase();
        for (rank, needle) in [(0, "k10temp"), (0, "coretemp"), (0, "zenpower")] {
            if driver.contains(needle) {
                return Some(rank);
            }
        }
        None
    }

    fn cpu_temp_label_rank(label: &str) -> Option<u8> {
        let label = label.trim().to_ascii_lowercase();
        for (rank, needle) in [
            (0, "tctl"),
            (0, "tdie"),
            (1, "package"),
            (2, "tccd"),
            (2, "cpu"),
        ] {
            if label.contains(needle) {
                return Some(rank);
            }
        }
        None
    }

    // ---- GPU -------------------------------------------------------------------------------

    pub(crate) fn parse_percent(text: &str) -> Option<f64> {
        let value: f64 = text.trim().parse().ok()?;
        (value.is_finite() && (0.0..=100.0).contains(&value)).then_some(value)
    }

    fn card_names() -> Result<Vec<String>, std::io::Error> {
        let mut cards: Vec<String> = std::fs::read_dir("/sys/class/drm")?
            .take(64)
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let suffix = name.strip_prefix("card")?;
                (!suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())).then_some(name)
            })
            .collect();
        cards.sort();
        cards.truncate(16);
        Ok(cards)
    }

    fn gpu_temp_from_card(card: &Path) -> Result<Option<f64>, std::io::Error> {
        let hwmon = match std::fs::read_dir(card.join("device/hwmon")) {
            Ok(hwmon) => hwmon,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut monitors: Vec<_> = hwmon
            .take(16)
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("hwmon"))
            .collect();
        monitors.sort_by_key(|entry| entry.file_name());
        for monitor in monitors {
            let raw = match read_bounded(&monitor.path().join("temp1_input"), 32) {
                Ok(raw) => raw,
                Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                    return Err(error);
                }
                Err(_) => continue,
            };
            if let Some(value) = parse_millidegrees(&raw) {
                return Ok(Some(value));
            }
        }
        Ok(None)
    }

    pub(super) fn gpu_sysfs() -> (Probe, Probe) {
        let cards = match card_names() {
            Ok(cards) => cards,
            Err(error) => {
                let probe = io_failure(
                    error,
                    "This computer does not expose GPU sensors.",
                    hardware::SOURCE_GPU_SYSFS,
                );
                return (probe, probe);
            }
        };
        let mut temperature = None;
        let mut utilization = None;
        let mut denied = false;
        for card in &cards {
            let card = Path::new("/sys/class/drm").join(card);
            if temperature.is_none() {
                match gpu_temp_from_card(&card) {
                    Ok(value) => temperature = value,
                    Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                        denied = true;
                    }
                    Err(_) => {}
                }
            }
            if utilization.is_none() {
                match read_bounded(&card.join("device/gpu_busy_percent"), 32) {
                    Ok(raw) => utilization = parse_percent(&raw),
                    Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                        denied = true;
                    }
                    Err(_) => {}
                }
            }
            if temperature.is_some() && utilization.is_some() {
                break;
            }
        }
        let make = |value: Option<f64>, missing: &'static str| match value {
            Some(value) => Probe::fresh(value, hardware::SOURCE_GPU_SYSFS),
            None if denied => {
                Probe::failed(State::PermissionDenied, DENIED, hardware::SOURCE_GPU_SYSFS)
            }
            None => Probe::failed(State::Unavailable, missing, hardware::SOURCE_GPU_SYSFS),
        };
        (
            make(
                temperature,
                "No GPU temperature sensor is exposed on this computer.",
            ),
            make(
                utilization,
                "No GPU utilization sensor is exposed on this computer.",
            ),
        )
    }

    fn nvidia_present() -> bool {
        Path::new("/proc/driver/nvidia/version").exists()
            || Path::new("/sys/module/nvidia").exists()
    }

    fn find_nvidia_smi() -> Option<PathBuf> {
        [
            "/usr/bin/nvidia-smi",
            "/usr/local/bin/nvidia-smi",
            "/bin/nvidia-smi",
            "/usr/lib/wsl/lib/nvidia-smi",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
    }

    pub(crate) fn parse_nvidia_csv(text: &str) -> (Option<f64>, Option<f64>) {
        let line = text
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("");
        let mut parts = line.split(',');
        let parse = |field: Option<&str>| {
            field.and_then(|field| {
                let field = field.trim().trim_matches(|c| c == '[' || c == ']');
                if field.eq_ignore_ascii_case("n/a") || field.eq_ignore_ascii_case("not supported")
                {
                    return None;
                }
                field.parse::<f64>().ok().filter(|value| value.is_finite())
            })
        };
        let temperature = parse(parts.next()).filter(|value| (-20.0..=150.0).contains(value));
        let utilization = parse(parts.next()).filter(|value| (0.0..=100.0).contains(value));
        (temperature, utilization)
    }

    fn query_nvidia(cache: &mut super::NvidiaCache) -> (Probe, Probe) {
        if !nvidia_present() {
            return (
                Probe::failed(
                    State::Unavailable,
                    "No NVIDIA GPU driver is present.",
                    hardware::SOURCE_NVIDIA,
                ),
                Probe::failed(
                    State::Unavailable,
                    "No NVIDIA GPU driver is present.",
                    hardware::SOURCE_NVIDIA,
                ),
            );
        }
        let now = Instant::now();
        if cache
            .checked
            .is_none_or(|checked| now.duration_since(checked) >= NVIDIA_RECHECK)
        {
            cache.helper = find_nvidia_smi();
            cache.checked = Some(now);
        }
        let Some(helper) = cache.helper.as_ref() else {
            return (
                Probe::failed(State::Unavailable, NVIDIA_MISSING, hardware::SOURCE_NVIDIA),
                Probe::failed(State::Unavailable, NVIDIA_MISSING, hardware::SOURCE_NVIDIA),
            );
        };
        let mut child = match Command::new(helper)
            .args([
                "--query-gpu=temperature.gpu,utilization.gpu",
                "--format=csv,noheader,nounits",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                return (
                    Probe::failed(State::PermissionDenied, DENIED, hardware::SOURCE_NVIDIA),
                    Probe::failed(State::PermissionDenied, DENIED, hardware::SOURCE_NVIDIA),
                );
            }
            Err(_) => {
                return (
                    Probe::failed(State::Unavailable, NVIDIA_FAILED, hardware::SOURCE_NVIDIA),
                    Probe::failed(State::Unavailable, NVIDIA_FAILED, hardware::SOURCE_NVIDIA),
                );
            }
        };
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return (
                Probe::failed(State::Unavailable, NVIDIA_FAILED, hardware::SOURCE_NVIDIA),
                Probe::failed(State::Unavailable, NVIDIA_FAILED, hardware::SOURCE_NVIDIA),
            );
        };
        let reader = thread::spawn(move || {
            let mut bytes = Vec::with_capacity(128);
            stdout.take(4096).read_to_end(&mut bytes).map(|_| bytes)
        });
        let deadline = Instant::now() + NVIDIA_TIMEOUT_WINDOW;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(20));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    return (
                        Probe::failed(State::Unavailable, NVIDIA_TIMEOUT, hardware::SOURCE_NVIDIA),
                        Probe::failed(State::Unavailable, NVIDIA_TIMEOUT, hardware::SOURCE_NVIDIA),
                    );
                }
            }
        };
        let bytes = match reader.join() {
            Ok(Ok(bytes)) => bytes,
            _ => {
                return (
                    Probe::failed(State::Unavailable, NVIDIA_FAILED, hardware::SOURCE_NVIDIA),
                    Probe::failed(State::Unavailable, NVIDIA_FAILED, hardware::SOURCE_NVIDIA),
                );
            }
        };
        if !status.success() {
            return (
                Probe::failed(State::Unavailable, NVIDIA_FAILED, hardware::SOURCE_NVIDIA),
                Probe::failed(State::Unavailable, NVIDIA_FAILED, hardware::SOURCE_NVIDIA),
            );
        }
        let text = String::from_utf8_lossy(&bytes);
        let (temperature, utilization) = parse_nvidia_csv(&text);
        let make = |value: Option<f64>, missing: &'static str| match value {
            Some(value) => Probe::fresh(value, hardware::SOURCE_NVIDIA),
            None => Probe::failed(State::Unavailable, missing, hardware::SOURCE_NVIDIA),
        };
        (
            make(temperature, NVIDIA_TEMP_MISSING),
            make(utilization, NVIDIA_UTIL_MISSING),
        )
    }

    pub(super) fn gpu(cache: &mut super::NvidiaCache) -> (Probe, Probe) {
        if nvidia_present() {
            query_nvidia(cache)
        } else {
            gpu_sysfs()
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn cpu_fixture_reports_only_the_delta_between_samples() {
            let first = parse_cpu_line("cpu  100 0 100 800 0 0 0 0 0 0").unwrap();
            let second = parse_cpu_line("cpu  300 0 100 1600 0 0 0 0 0 0").unwrap();
            assert_eq!(first, (1_000, 800));
            assert_eq!(second, (2_000, 1_600));
            assert_eq!(cpu_utilization(first, second), Some(20.0));
            assert_eq!(cpu_utilization(first, first), None);
            assert_eq!(parse_cpu_line("intr 1 2 3"), None);
            assert_eq!(parse_cpu_line("cpu 1 2"), None);
        }

        #[test]
        fn meminfo_fixture_uses_available_then_free() {
            let text = "MemTotal:       16000000 kB\nMemFree:         2000000 kB\nMemAvailable:    6000000 kB\n";
            assert_eq!(parse_meminfo(text), Some(62.5));
            let fallback = "MemTotal:       16000000 kB\nMemFree:         2000000 kB\n";
            assert_eq!(parse_meminfo(fallback), Some(87.5));
            assert_eq!(parse_meminfo("MemTotal: 0 kB\nMemAvailable: 0 kB\n"), None);
            assert_eq!(parse_meminfo("garbage"), None);
        }

        #[test]
        fn thermal_and_gpu_fixtures_reject_out_of_range_values() {
            assert_eq!(parse_millidegrees("45000\n"), Some(45.0));
            assert_eq!(parse_millidegrees("-5000"), Some(-5.0));
            assert_eq!(parse_millidegrees("250000"), None);
            assert_eq!(parse_millidegrees("hot"), None);
            assert_eq!(parse_percent("37\n"), Some(37.0));
            assert_eq!(parse_percent("100"), Some(100.0));
            assert_eq!(parse_percent("101"), None);
            assert_eq!(parse_percent("n/a"), None);
        }

        #[test]
        fn nvidia_csv_fixture_keeps_missing_fields_explicit() {
            assert_eq!(parse_nvidia_csv("55, 30\n"), (Some(55.0), Some(30.0)));
            assert_eq!(parse_nvidia_csv("[N/A], 12\n"), (None, Some(12.0)));
            assert_eq!(
                parse_nvidia_csv("62, [Not Supported]\n"),
                (Some(62.0), None)
            );
            assert_eq!(parse_nvidia_csv("garbage\n"), (None, None));
            assert_eq!(parse_nvidia_csv(""), (None, None));
        }

        #[test]
        fn permission_errors_map_to_the_explicit_state_without_a_value() {
            let probe = io_failure(
                std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied"),
                NO_CPU_TEMP,
                hardware::SOURCE_THERMAL,
            );
            assert_eq!(probe.state, State::PermissionDenied);
            assert_eq!(probe.value, None);
            assert!(probe.error.is_some());
            let missing = io_failure(
                std::io::Error::new(std::io::ErrorKind::NotFound, "missing"),
                NO_CPU_TEMP,
                hardware::SOURCE_THERMAL,
            );
            assert_eq!(missing.state, State::Unavailable);
            assert_eq!(missing.value, None);
        }
    }

    #[cfg(test)]
    mod hwmon_tests {
        use super::{cpu_hwmon_rank, cpu_temp_from, cpu_temp_label_rank};
        use std::path::{Path, PathBuf};

        fn root(name: &str) -> PathBuf {
            let path = std::env::temp_dir().join(format!(
                "remotif-hwmon-{name}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            path
        }

        fn monitor(root: &Path, name: &str, entries: &[(&str, &str, &str)]) {
            let dir = root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("name"), name).unwrap();
            for (label, input, index) in entries {
                std::fs::write(dir.join(format!("temp{index}_label")), label).unwrap();
                std::fs::write(dir.join(format!("temp{index}_input")), input).unwrap();
            }
        }

        #[test]
        fn k10temp_prefers_tctl_even_without_thermal_zones() {
            let thermal = root("thermal-empty");
            let hwmon = root("hwmon-k10");
            monitor(
                &hwmon,
                "k10temp",
                &[("Tccd1", "46500", "3"), ("Tctl", "52125", "1")],
            );
            let probe = cpu_temp_from(&thermal, &hwmon);
            assert_eq!(probe.value, Some(52.125));
            assert_eq!(probe.source, "Linux thermal zone or hwmon");
        }

        #[test]
        fn coretemp_package_is_a_cpu_sensor() {
            let thermal = root("thermal-empty2");
            let hwmon = root("hwmon-core");
            monitor(&hwmon, "coretemp", &[("Package id 0", "61000", "1")]);
            assert_eq!(cpu_temp_from(&thermal, &hwmon).value, Some(61.0));
        }

        #[test]
        fn gpu_and_nvme_temperatures_are_rejected() {
            let thermal = root("thermal-empty3");
            let hwmon = root("hwmon-gpu");
            monitor(&hwmon, "amdgpu", &[("edge", "72000", "1")]);
            monitor(&hwmon, "nvme", &[("Composite", "48000", "1")]);
            assert_eq!(cpu_temp_from(&thermal, &hwmon).value, None);
            assert!(cpu_hwmon_rank("amdgpu").is_none());
            assert!(cpu_temp_label_rank("edge").is_none());
            assert!(cpu_temp_label_rank("Composite").is_none());
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod probes {
    use super::{NvidiaCache, Probe, State, hardware};

    const UNSUPPORTED: &str = "Hardware sensors are not implemented for this platform yet.";

    fn unsupported() -> Probe {
        Probe::failed(State::Unsupported, UNSUPPORTED, hardware::SOURCE_NONE)
    }

    pub(super) fn cpu_util(_previous: &mut Option<(u64, u64)>) -> Probe {
        unsupported()
    }

    pub(super) fn ram() -> Probe {
        unsupported()
    }

    pub(super) fn cpu_temp() -> Probe {
        unsupported()
    }

    pub(super) fn gpu(_cache: &mut NvidiaCache) -> (Probe, Probe) {
        (unsupported(), unsupported())
    }
}

// ---------------------------------------------------------------------------------------------
// Collector
// ---------------------------------------------------------------------------------------------

/// In-process collector. Call `sample` on the widget's refresh tick; it probes only when the
/// configured interval has elapsed and otherwise re-projects the cached readings (marking them
/// stale once they age out). No thread is started here.
pub struct Collector {
    config: Config,
    cached: [Cached; 5],
    history: [std::collections::VecDeque<Sample>; 5],
    visible: [bool; 5],
    capacity: usize,
    stale_after: Duration,
    cpu_interval: Duration,
    gpu_interval: Duration,
    cpu_due: Option<Instant>,
    gpu_due: Option<Instant>,
    cpu_previous: Option<(u64, u64)>,
    nvidia: NvidiaCache,
}

impl Collector {
    pub fn new(config: Config) -> Result<Self, String> {
        hardware::validate(&config)?;
        let now = now_ms();
        let capacity = hardware::history_capacity(&config);
        let mut visible = [false; 5];
        for metric in &config.metrics {
            visible[metric.key.index()] = metric.visible;
        }
        Ok(Self {
            stale_after: Duration::from_millis(hardware::stale_after_ms(&config)),
            cpu_interval: Duration::from_secs(config.refresh_seconds),
            gpu_interval: Duration::from_secs(
                config
                    .refresh_seconds
                    .max(hardware::MIN_GPU_INTERVAL_SECONDS),
            ),
            cached: std::array::from_fn(|_| Cached::pending(now)),
            history: std::array::from_fn(|_| {
                std::collections::VecDeque::with_capacity(capacity.min(hardware::MAX_SAMPLES))
            }),
            visible,
            capacity,
            config,
            cpu_due: None,
            gpu_due: None,
            cpu_previous: None,
            nvidia: NvidiaCache::default(),
        })
    }

    pub fn with_defaults() -> Self {
        Self::new(Config::default()).expect("the default hardware configuration is valid")
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Apply visual-only changes (labels, colors, units, thresholds, chart options) without
    /// discarding genuine history. Callers must only do this when `same_data` is true.
    pub fn update_config(&mut self, config: Config) {
        debug_assert!(same_data(&self.config, &config));
        self.config = config;
    }

    /// CPU/RAM sampling period. Delivery may use this value directly.
    #[cfg(test)]
    pub fn cpu_interval(&self) -> Duration {
        self.cpu_interval
    }

    /// GPU sampling period, never below two seconds while a driver subprocess may be used.
    #[cfg(test)]
    pub fn gpu_interval(&self) -> Duration {
        self.gpu_interval
    }

    /// Refresh whichever group is due, otherwise return the current projection. CPU/RAM and GPU
    /// have independent schedules so a one-second chart never launches nvidia-smi every second.
    pub fn sample(&mut self) -> Snapshot {
        let now = Instant::now();
        let cpu_due = self.cpu_due.is_none_or(|due| now >= due);
        let gpu_due = self.gpu_due.is_none_or(|due| now >= due);
        if !cpu_due && !gpu_due {
            return self.snapshot();
        }
        self.probe(cpu_due, gpu_due)
    }

    /// Force a probe pass now, for a one-shot MCP/Designer read.
    pub fn refresh(&mut self) -> Snapshot {
        self.probe(true, true)
    }

    fn probe(&mut self, cpu_due: bool, gpu_due: bool) -> Snapshot {
        let now = now_ms();
        if cpu_due {
            if self.visible[MetricKey::CpuUtil.index()] {
                let probe = probes::cpu_util(&mut self.cpu_previous);
                self.store(MetricKey::CpuUtil, probe, now);
            }
            if self.visible[MetricKey::RamUsage.index()] {
                let probe = probes::ram();
                self.store(MetricKey::RamUsage, probe, now);
            }
            if self.visible[MetricKey::CpuTemp.index()] {
                let probe = probes::cpu_temp();
                self.store(MetricKey::CpuTemp, probe, now);
            }
            self.cpu_due = Some(Instant::now() + self.cpu_interval);
        }
        if gpu_due {
            if self.visible[MetricKey::GpuTemp.index()] || self.visible[MetricKey::GpuUtil.index()]
            {
                let (temperature, utilization) = probes::gpu(&mut self.nvidia);
                if self.visible[MetricKey::GpuTemp.index()] {
                    self.store(MetricKey::GpuTemp, temperature, now);
                }
                if self.visible[MetricKey::GpuUtil.index()] {
                    self.store(MetricKey::GpuUtil, utilization, now);
                }
            }
            self.gpu_due = Some(Instant::now() + self.gpu_interval);
        }
        self.snapshot()
    }

    /// Project the cache without touching the OS.
    pub fn snapshot(&self) -> Snapshot {
        assemble(
            &self.config,
            &self.cached,
            &self.history,
            now_ms(),
            platform(),
            self.stale_after,
        )
    }

    fn store(&mut self, key: MetricKey, probe: Probe, checked_at: u64) {
        let observed_at = if probe.state == State::Fresh {
            probe.value.map(|_| checked_at)
        } else {
            None
        };
        if probe.state == State::Fresh {
            if let Some(value) = probe.value {
                self.push_history(key, checked_at, value);
            }
        }
        self.cached[key.index()] = Cached {
            probe,
            observed_at,
            checked_at,
        };
    }

    fn push_history(&mut self, key: MetricKey, at: u64, value: f64) {
        if self.capacity == 0 {
            return;
        }
        let ring = &mut self.history[key.index()];
        while ring.len() >= self.capacity {
            ring.pop_front();
        }
        ring.push_back(Sample { at, value });
        let cutoff = at.saturating_sub(self.config.history_seconds * 1000);
        while ring.front().is_some_and(|sample| sample.at < cutoff) {
            ring.pop_front();
        }
    }
}

/// The collector only depends on which metrics are sampled, their visibility and the two time
/// windows. Editing a label, color, threshold, chart style or animation keeps real history.
fn same_data(a: &Config, b: &Config) -> bool {
    a.refresh_seconds == b.refresh_seconds
        && a.history_seconds == b.history_seconds
        && a.metrics.len() == b.metrics.len()
        && a.metrics
            .iter()
            .zip(&b.metrics)
            .all(|(left, right)| left.key == right.key && left.visible == right.visible)
}

/// One-shot read used by MCP discovery and the Designer. It takes a baseline CPU sample, waits
/// a bounded 120 ms for a second one, and returns the same snapshot contract as a persistent
/// collector. Invalid configuration produces explicit unavailable readings, never demo values.
pub fn read(config: &Config) -> Snapshot {
    match Collector::new(config.clone()) {
        Ok(mut collector) => {
            collector.refresh();
            if collector.visible[MetricKey::CpuUtil.index()]
                && collector.cpu_previous.is_some()
                && collector.cached[MetricKey::CpuUtil.index()].probe.state == State::Unavailable
            {
                std::thread::sleep(CPU_SAMPLE_WINDOW);
                let now = now_ms();
                let probe = probes::cpu_util(&mut collector.cpu_previous);
                collector.store(MetricKey::CpuUtil, probe, now);
            }
            collector.snapshot()
        }
        Err(error) => config_error_snapshot(&error),
    }
}

/// MCP-friendly JSON entry point. Parsing and validation happen against the bounded contract.
pub fn read_json(value: &Value) -> Value {
    let snapshot = match Config::from_json(value) {
        Ok(config) => read(&config),
        Err(error) => config_error_snapshot(&error),
    };
    serde_json::to_value(&snapshot).expect("a hardware snapshot is serializable")
}

/// Re-exported discovery for callers that only depend on the collector module.
pub fn discovery() -> Value {
    hardware::discovery()
}

fn config_error_snapshot(error: &str) -> Snapshot {
    let now = now_ms();
    let message = format!("Widget configuration rejected: {error}");
    let readings = hardware::CATALOG
        .iter()
        .map(|spec| Reading {
            key: spec.key,
            label: spec.label.into(),
            unit: spec.unit,
            value: None,
            state: State::Unavailable,
            severity: Severity::Unknown,
            observed_at: None,
            checked_at: now,
            error: Some(message.clone()),
            source: hardware::SOURCE_NONE.into(),
            warning: spec.warning,
            critical: spec.critical,
            color: None,
            history: Vec::new(),
        })
        .collect::<Vec<_>>();
    let mut snapshot = Snapshot {
        schema_version: hardware::SCHEMA_VERSION,
        source: hardware::SOURCE.into(),
        state: State::Unavailable,
        checked_at: now,
        platform: platform().into(),
        readings,
    };
    hardware::sanitize(&mut snapshot);
    snapshot
}

fn assemble(
    config: &Config,
    cached: &[Cached; 5],
    history: &[std::collections::VecDeque<Sample>; 5],
    now: u64,
    platform: &str,
    stale_after: Duration,
) -> Snapshot {
    let mut readings = Vec::with_capacity(config.metrics.len());
    for metric in &config.metrics {
        if !metric.visible {
            continue;
        }
        let index = metric.key.index();
        let entry = &cached[index];
        let mut state = entry.probe.state;
        if state == State::Fresh
            && now.saturating_sub(entry.checked_at) > stale_after.as_millis() as u64
        {
            state = State::Stale;
        }
        let unit = hardware::unit_for(metric);
        let (warning, critical) = hardware::thresholds_for(metric);
        let canonical = state.carries_value().then_some(entry.probe.value).flatten();
        let value = canonical.map(|value| hardware::to_display(value, unit));
        let severity = match value {
            Some(value) if state.carries_value() => {
                hardware::severity_for(value, warning, critical)
            }
            _ => Severity::Unknown,
        };
        let cutoff = now.saturating_sub(config.history_seconds * 1000);
        let points: Vec<Sample> = if state.carries_value() {
            history[index]
                .iter()
                .filter(|sample| sample.at >= cutoff && sample.at <= entry.checked_at)
                .map(|sample| Sample {
                    at: sample.at,
                    value: hardware::to_display(sample.value, unit),
                })
                .collect()
        } else {
            Vec::new()
        };
        readings.push(Reading {
            key: metric.key,
            label: hardware::label_for(metric).to_owned(),
            unit,
            value,
            state,
            severity,
            observed_at: entry.observed_at,
            checked_at: entry.checked_at,
            error: entry.probe.error.map(str::to_owned),
            source: entry.probe.source.to_owned(),
            warning,
            critical,
            color: metric.color.clone(),
            history: points,
        });
    }
    let state = hardware::aggregate_state(&readings);
    let mut snapshot = Snapshot {
        schema_version: hardware::SCHEMA_VERSION,
        source: hardware::SOURCE.into(),
        state,
        checked_at: now,
        platform: platform.to_owned(),
        readings,
    };
    hardware::sanitize(&mut snapshot);
    snapshot
}

fn platform() -> &'static str {
    if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "other"
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tvadb::hardware::Unit;

    fn cached(state: State, value: Option<f64>, at: u64, source: &'static str) -> Cached {
        Cached {
            probe: Probe {
                state,
                value: if state.carries_value() { value } else { None },
                error: if state.carries_value() {
                    None
                } else {
                    Some("The local sensor could not be read.")
                },
                source,
            },
            observed_at: state.carries_value().then_some(at),
            checked_at: at,
        }
    }

    fn empty_history() -> [std::collections::VecDeque<Sample>; 5] {
        std::array::from_fn(|_| std::collections::VecDeque::new())
    }

    #[test]
    fn unavailable_metrics_keep_null_values_and_an_explicit_reason() {
        let config = Config::default();
        let now = 10_000;
        let cached: [Cached; 5] = std::array::from_fn(|index| {
            if index == MetricKey::RamUsage.index() {
                cached(State::Fresh, Some(50.0), now - 500, hardware::SOURCE_RAM)
            } else {
                cached(State::Unavailable, None, now - 500, hardware::SOURCE_NONE)
            }
        });
        let snapshot = assemble(
            &config,
            &cached,
            &empty_history(),
            now,
            "linux",
            Duration::from_secs(6),
        );
        assert_eq!(snapshot.readings.len(), 5);
        let ram = snapshot
            .readings
            .iter()
            .find(|reading| reading.key == MetricKey::RamUsage)
            .unwrap();
        assert_eq!((ram.state, ram.value), (State::Fresh, Some(50.0)));
        for reading in snapshot
            .readings
            .iter()
            .filter(|reading| reading.key != MetricKey::RamUsage)
        {
            assert_eq!(reading.value, None, "a failed metric is never zero-filled");
            assert!(reading.error.is_some());
            assert_eq!(reading.severity, Severity::Unknown);
        }
        assert_eq!(snapshot.state, State::Unavailable);
        assert!(hardware::validate_snapshot(&snapshot).is_ok());
    }

    #[test]
    fn stale_readings_keep_their_last_value_and_stop_being_fresh() {
        let mut config = Config::default();
        config
            .metrics
            .retain(|metric| metric.key == MetricKey::RamUsage);
        let now = 10_000;
        let cached = std::array::from_fn(|index| {
            if index == MetricKey::RamUsage.index() {
                cached(State::Fresh, Some(50.0), now - 7_000, hardware::SOURCE_RAM)
            } else {
                cached(State::Unavailable, None, now - 7_000, hardware::SOURCE_NONE)
            }
        });
        let mut history = empty_history();
        history[MetricKey::RamUsage.index()].push_back(Sample {
            at: now - 7_000,
            value: 50.0,
        });
        let snapshot = assemble(
            &config,
            &cached,
            &history,
            now,
            "linux",
            Duration::from_secs(6),
        );
        let reading = &snapshot.readings[0];
        assert_eq!(reading.state, State::Stale);
        assert_eq!(reading.value, Some(50.0));
        assert_eq!(reading.observed_at, Some(now - 7_000));
        assert_eq!(reading.checked_at, now - 7_000);
        assert_eq!(reading.severity, Severity::Normal);
        assert!(reading.error.is_none());
        assert_eq!(snapshot.state, State::Stale);
        assert!(hardware::validate_snapshot(&snapshot).is_ok());
    }

    #[test]
    fn configuration_rejections_are_explicit_and_never_demo_data() {
        let mut config = Config::default();
        config.refresh_seconds = 0;
        let snapshot = read(&config);
        assert_eq!(snapshot.state, State::Unavailable);
        assert_eq!(snapshot.readings.len(), 5);
        for reading in &snapshot.readings {
            assert_eq!(reading.value, None);
            assert_eq!(reading.observed_at, None);
            assert!(
                reading
                    .error
                    .as_deref()
                    .is_some_and(|error| error.contains("configuration"))
            );
        }
        assert!(hardware::valid_snapshot(
            &serde_json::to_value(&snapshot).unwrap()
        ));
        let json = read_json(&json!({"metrics": "", "refreshSeconds": 2}));
        assert_eq!(json["state"], "unavailable");
        assert!(
            json["readings"]
                .as_array()
                .unwrap()
                .iter()
                .all(|reading| reading["value"].is_null())
        );
    }

    #[test]
    fn history_ring_is_bounded_and_converts_to_the_display_unit() {
        let mut config = Config::default();
        config
            .metrics
            .retain(|metric| metric.key == MetricKey::CpuTemp);
        config.metrics[0].unit = Some(Unit::Fahrenheit);
        config.refresh_seconds = 1;
        config.history_seconds = 120;
        assert_eq!(hardware::history_capacity(&config), 120);
        let mut collector = Collector::new(config.clone()).unwrap();
        for index in 0..1_000u64 {
            collector.push_history(MetricKey::CpuTemp, index + 1, 40.0);
        }
        assert_eq!(collector.history[MetricKey::CpuTemp.index()].len(), 120);
        let now = 1_000;
        let cached = std::array::from_fn(|index| {
            if index == MetricKey::CpuTemp.index() {
                cached(State::Fresh, Some(40.0), now, hardware::SOURCE_THERMAL)
            } else {
                cached(State::Unavailable, None, now, hardware::SOURCE_NONE)
            }
        });
        let snapshot = assemble(
            &config,
            &cached,
            &collector.history,
            now,
            "linux",
            Duration::from_secs(6),
        );
        let reading = &snapshot.readings[0];
        assert_eq!(reading.unit, Unit::Fahrenheit);
        assert_eq!(reading.value, Some(104.0));
        assert_eq!(reading.warning, 176.0);
        assert!(reading.history.iter().all(|sample| sample.value == 104.0));
        assert!(hardware::validate_snapshot(&snapshot).is_ok());
    }

    #[test]
    fn hidden_metrics_are_omitted_and_order_follows_the_configuration() {
        let mut config = Config::default();
        config.metrics.reverse();
        config.metrics[0].visible = false;
        let now = 10_000;
        let cached: [Cached; 5] =
            std::array::from_fn(|_| cached(State::Fresh, Some(10.0), now, hardware::SOURCE_RAM));
        let snapshot = assemble(
            &config,
            &cached,
            &empty_history(),
            now,
            "linux",
            Duration::from_secs(6),
        );
        assert_eq!(
            snapshot
                .readings
                .iter()
                .map(|reading| reading.key)
                .collect::<Vec<_>>(),
            vec![
                MetricKey::GpuUtil,
                MetricKey::CpuUtil,
                MetricKey::GpuTemp,
                MetricKey::CpuTemp
            ]
        );
        assert!(hardware::validate_snapshot(&snapshot).is_ok());
    }

    #[test]
    fn failed_probe_after_success_never_keeps_the_old_value_live() {
        let mut collector = Collector::with_defaults();
        let key = MetricKey::CpuTemp;
        collector.store(key, Probe::fresh(42.0, hardware::SOURCE_THERMAL), now_ms());
        assert!(collector.cached[key.index()].observed_at.is_some());
        assert!(!collector.history[key.index()].is_empty());
        collector.store(
            key,
            Probe::failed(
                State::PermissionDenied,
                "Permission denied while reading the local sensor.",
                hardware::SOURCE_THERMAL,
            ),
            now_ms(),
        );
        let snapshot = collector.snapshot();
        let reading = snapshot
            .readings
            .iter()
            .find(|reading| reading.key == key)
            .unwrap();
        assert_eq!(reading.state, State::PermissionDenied);
        assert_eq!(reading.value, None);
        assert!(reading.history.is_empty(), "a failed sensor has no graph");
        assert!(reading.error.is_some());
        assert!(hardware::validate_snapshot(&snapshot).is_ok());
    }

    #[test]
    fn cadence_is_one_second_for_cpu_ram_and_never_below_two_for_the_gpu() {
        let mut config = Config::default();
        config.refresh_seconds = 1;
        let collector = Collector::new(config.clone()).unwrap();
        assert_eq!(collector.cpu_interval(), Duration::from_secs(1));
        assert_eq!(collector.gpu_interval(), Duration::from_secs(2));

        config.refresh_seconds = 2;
        let collector = Collector::new(config.clone()).unwrap();
        assert_eq!(collector.cpu_interval(), Duration::from_secs(2));
        assert_eq!(collector.gpu_interval(), Duration::from_secs(2));

        config.refresh_seconds = 0;
        assert!(Collector::new(config).is_err());
    }

    #[test]
    fn a_sample_probes_only_the_group_whose_interval_elapsed() {
        let mut config = Config::default();
        config
            .metrics
            .retain(|metric| matches!(metric.key, MetricKey::RamUsage | MetricKey::GpuUtil));
        config.refresh_seconds = 1;
        let mut collector = Collector::new(config).unwrap();
        let first = collector.refresh();
        let ram_at = first
            .readings
            .iter()
            .find(|reading| reading.key == MetricKey::RamUsage)
            .unwrap()
            .checked_at;
        let gpu_at = first
            .readings
            .iter()
            .find(|reading| reading.key == MetricKey::GpuUtil)
            .unwrap()
            .checked_at;
        let cpu_due = collector
            .cpu_due
            .expect("cpu schedule starts on first probe");
        let gpu_due = collector
            .gpu_due
            .expect("gpu schedule starts on first probe");

        // Immediately after a probe neither group is due: no extra work and no new timestamps.
        let second = collector.sample();
        assert_eq!(
            second
                .readings
                .iter()
                .find(|reading| reading.key == MetricKey::RamUsage)
                .unwrap()
                .checked_at,
            ram_at
        );
        assert_eq!(
            second
                .readings
                .iter()
                .find(|reading| reading.key == MetricKey::GpuUtil)
                .unwrap()
                .checked_at,
            gpu_at
        );
        assert_eq!(collector.cpu_due, Some(cpu_due));
        assert_eq!(collector.gpu_due, Some(gpu_due));

        // Force CPU due only. The GPU keeps its timestamp and its future deadline.
        collector.cpu_due = Some(Instant::now() - Duration::from_millis(1));
        let third = collector.sample();
        assert!(
            third
                .readings
                .iter()
                .find(|reading| reading.key == MetricKey::RamUsage)
                .unwrap()
                .checked_at
                >= ram_at
        );
        assert_eq!(
            third
                .readings
                .iter()
                .find(|reading| reading.key == MetricKey::GpuUtil)
                .unwrap()
                .checked_at,
            gpu_at
        );
        assert_eq!(collector.gpu_due, Some(gpu_due));
        assert!(collector.cpu_due.expect("cpu rescheduled") > cpu_due);
    }

    #[test]
    fn visual_only_config_changes_keep_real_history() {
        let mut config = Config::default();
        config
            .metrics
            .retain(|metric| metric.key == MetricKey::CpuTemp);
        let mut collector = Collector::new(config.clone()).unwrap();
        collector.store(
            MetricKey::CpuTemp,
            Probe::fresh(47.0, hardware::SOURCE_THERMAL),
            now_ms(),
        );
        let before = collector.snapshot();
        assert_eq!(before.readings[0].history.len(), 1);

        let mut visual = config.clone();
        visual.chart_style = hardware::ChartStyle::Bars;
        visual.grouping = hardware::Grouping::Metrics;
        visual.temperature_scale = hardware::TemperatureScale::Narrow;
        visual.show_grid = false;
        visual.animation_ms = 0;
        visual.metrics[0].label = Some("CPU PACKAGE".into());
        visual.metrics[0].color = Some("#7FE8C8".into());
        assert!(same_data(&config, &visual));
        collector.update_config(visual);
        let after = collector.snapshot();
        assert_eq!(after.readings[0].label, "CPU PACKAGE");
        assert_eq!(after.readings[0].color.as_deref(), Some("#7FE8C8"));
        assert_eq!(after.readings[0].history, before.readings[0].history);

        let mut retimed = config.clone();
        retimed.refresh_seconds = 2;
        assert!(!same_data(&config, &retimed));
        let mut reordered = config.clone();
        reordered.metrics[0].visible = false;
        assert!(!same_data(&config, &reordered));
    }

    #[test]
    fn one_shot_read_respects_the_contract_on_this_host() {
        let snapshot = read(&Config::default());
        assert_eq!(snapshot.readings.len(), 5);
        for reading in &snapshot.readings {
            if reading.state.carries_value() {
                assert!(reading.value.is_some());
                assert!(reading.observed_at.is_some());
            } else {
                assert_eq!(reading.value, None);
                assert!(reading.error.is_some());
            }
        }
        assert!(hardware::valid_snapshot(
            &serde_json::to_value(&snapshot).unwrap()
        ));
    }
}

/// Explicit error projection for an invalid design configuration.
pub fn error_snapshot(error: &str) -> Snapshot {
    config_error_snapshot(error)
}

/// MCP/Designer discovery: static contract, live one-shot readings and a usable widget.
pub fn read_source() -> Value {
    let config = Config::default();
    let snapshot = read(&config);
    serde_json::json!({
        "source": hardware::SOURCE,
        "discovery": hardware::discovery(),
        "snapshot": snapshot,
        "suggested_widget": suggested_widget(),
        "next_step": "Add suggested_widget to the requested surface with preview_edit_design, then apply_design and native Confirm. The open desktop must remain selected to this TV for delivery.",
        "privacy": "Only the bounded readings above leave the desktop. No command, path, process, username, environment value, credential or TV hardware reading is included."
    })
}

/// A valid native widget with the default five metrics, editable through its plain props.
pub fn suggested_widget() -> Value {
    serde_json::json!({
        "id": "computer-stats",
        "type": "hardware",
        "rect": {"x": 104, "y": 620, "w": 720, "h": 300},
        "props": {
            "metrics": ["cpu_temp", "gpu_temp", "cpu_util", "gpu_util", "ram_usage"],
            "hidden": [],
            "labels": [],
            "colors": [],
            "units": [],
            "warnings": [],
            "criticals": [],
            "chartStyle": "filled",
            "grouping": "pairs",
            "temperatureScale": "standard",
            "showGrid": true,
            "animationMs": 450,
            "refreshSeconds": 1,
            "historySeconds": 60
        }
    })
}

/// Deliver computer readings to the selected TV after the reviewed design opts in. Returns the
/// next delivery interval: the widget's configured 1–2 seconds while it is live, or a longer
/// idle check so a design without the widget does not keep hitting ADB.
static SYNC_COLLECTOR: std::sync::OnceLock<std::sync::Mutex<Option<(Config, Collector)>>> =
    std::sync::OnceLock::new();

const IDLE_CHECK: Duration = Duration::from_secs(5);
const UNSUPPORTED_CHECK: Duration = Duration::from_secs(60);
const RETRY_INTERVAL: Duration = Duration::from_secs(2);

pub fn sync(device: &str, runtime: &crate::runtime::Runtime) -> Result<Duration, String> {
    let mut tv = crate::design_home::native_tv(device);
    if tv.launcher_version()? < hardware::MIN_VERSION {
        return Ok(UNSUPPORTED_CHECK);
    }
    let owner = tv.owner()?;
    let before = tv.design_value()?;
    let document: Value = before
        .as_deref()
        .and_then(crate::design_home::decode)
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    if !hardware::enabled(&document) {
        return Ok(IDLE_CHECK);
    }
    let props = ["home", "screensaver"]
        .iter()
        .find_map(|surface| {
            document["surfaces"][surface]["widgets"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|widget| widget["type"] == hardware::WIDGET_TYPE)
                .map(|widget| widget["props"].clone())
        })
        .unwrap_or(Value::Null);
    let (data, interval) = match hardware::config_from_props(&props) {
        Ok(config) => {
            // Reuse one collector across syncs so the bounded history is real;
            // a one-shot read produced a single sample and blank sparklines.
            let interval = Duration::from_secs(config.refresh_seconds);
            let cache = SYNC_COLLECTOR.get_or_init(|| std::sync::Mutex::new(None));
            let snapshot = {
                let mut guard = cache.lock().unwrap();
                let same = guard
                    .as_ref()
                    .is_some_and(|(cached, _)| same_data(cached, &config));
                if !same {
                    *guard = None;
                }
                if guard.is_none() {
                    match Collector::new(config.clone()) {
                        Ok(collector) => *guard = Some((config.clone(), collector)),
                        Err(error) => {
                            let data =
                                serde_json::to_value(error_snapshot(&error)).unwrap_or(Value::Null);
                            let (selected, _guard) =
                                crate::tv_controls::begin_background(runtime)?;
                            if selected != device {
                                return Ok(RETRY_INTERVAL);
                            }
                            remotif_live::hardware::deliver(&mut tv, &owner, &before, &data)?;
                            return Ok(RETRY_INTERVAL);
                        }
                    }
                }
                let (cached, collector) = guard.as_mut().unwrap();
                if cached != &config {
                    *cached = config.clone();
                    collector.update_config(config.clone());
                }
                collector.sample()
            };
            (
                serde_json::to_value(snapshot).unwrap_or(Value::Null),
                interval,
            )
        }
        Err(error) => (
            serde_json::to_value(error_snapshot(&error)).unwrap_or(Value::Null),
            RETRY_INTERVAL,
        ),
    };
    let (selected, _guard) = crate::tv_controls::begin_background(runtime)?;
    if selected != device {
        return Ok(RETRY_INTERVAL);
    }
    remotif_live::hardware::deliver(&mut tv, &owner, &before, &data)?;
    Ok(interval)
}
