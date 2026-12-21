//! Read-only TV health formatting shared by the desktop page and the LAN bridge.

/// Turn `df` and `meminfo` text into labelled lines the Health page can show.
pub fn format_health(dump: &str) -> String {
    let mut storage = "Storage unavailable".to_string();
    let mut memory = "Memory unavailable".to_string();
    let mut wifi = "Wi-Fi unavailable".to_string();
    let mut temp = "Temperature unavailable".to_string();
    for line in dump.lines() {
        let line = line.trim();
        if line.contains("%") && (line.contains("/data") || line.contains("/storage")) {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 5 {
                let used: f64 = parts[2].parse().unwrap_or(0.0);
                let available: f64 = parts[3].parse().unwrap_or(0.0);
                let total = used + available;
                if total > 0.0 {
                    let fraction = used / total;
                    storage = format!(
                        "Storage|{:.1} GB free of {:.1} GB|{:.3}",
                        available / 1024.0 / 1024.0,
                        total / 1024.0 / 1024.0,
                        fraction
                    );
                }
            }
        }
        if let Some(kb) = line.strip_prefix("MemTotal:") {
            if let Ok(total) = kb.split_whitespace().next().unwrap_or("0").parse::<f64>() {
                let available = dump
                    .lines()
                    .find_map(|line| line.trim().strip_prefix("MemAvailable:"))
                    .and_then(|rest| rest.split_whitespace().next())
                    .and_then(|n| n.parse::<f64>().ok())
                    .unwrap_or(0.0);
                let used = (total - available).max(0.0);
                memory = format!(
                    "Memory|{:.0} MB free of {:.0} MB|{:.3}",
                    available / 1024.0,
                    total / 1024.0,
                    if total > 0.0 { used / total } else { 0.0 }
                );
            }
        }
        if let Some(index) = line.find("RSSI:") {
            let rest = line[index + 5..].trim();
            let number: String = rest
                .chars()
                .skip_while(|ch| ch.is_whitespace())
                .take_while(|ch| *ch == '-' || ch.is_ascii_digit())
                .collect();
            if let Ok(rssi) = number.parse::<i32>() {
                let fraction = ((rssi + 90) as f32 / 60.0).clamp(0.05, 1.0);
                wifi = format!("Wi-Fi|{rssi} dBm|{fraction:.3}");
            }
        }
        if line.contains("dev eth") {
            wifi = "Network|Ethernet|1".into();
        }
        if let Some(rest) = line.strip_prefix("Thermal Status:") {
            let status = rest
                .trim()
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect::<String>();
            if !status.is_empty() {
                temp = format!("Temperature|Status {status}");
            }
        }
    }
    format!("{storage}\n{memory}\n{wifi}\n{temp}")
}

/// Count recent log lines. The text itself stays on the TV.
pub fn summarize_log(dump: &str) -> String {
    let mut lines = 0;
    let mut anr = 0;
    let mut low = 0;
    for line in dump.lines() {
        if line.trim().is_empty() || line.starts_with("---") {
            continue;
        }
        lines += 1;
        let lower = line.to_ascii_lowercase();
        if lower
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .any(|word| word == "anr")
        {
            anr += 1;
        }
        if lower.contains("lowmemory") || lower.contains("low memory") {
            low += 1;
        }
    }
    format!("Log|{lines} recent lines, {anr} ANR, {low} low-memory")
}
