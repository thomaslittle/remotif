//! Per-TV widget options (`Settings.Global remotif_tv_options`): a compact JSON object the
//! launcher applies on top of any design (`launcher/.../design/TvOptions.java`). An absent key
//! keeps the design's own value. The TV's Remotif panel and the MCP tools
//! read_widget_options / preview_widget_options / apply_widget_options edit the same object.
use serde_json::{Map, Value, json};

pub const SETTING: &str = "remotif_tv_options";
pub const MAX_BYTES: usize = 4096;

pub const UNITS: [&str; 2] = ["fahrenheit", "celsius"];
pub const CLOCK: [&str; 2] = ["12h", "24h"];
pub const NEWS: [&str; 12] = [
    "gnews-top", "gnews-nation", "gnews-world", "gnews-business", "gnews-technology",
    "gnews-science", "gnews-local", "hn-top", "hn-best", "hn-new", "hn-ask", "hn-show",
];
pub const GITHUB_EVERY: [u64; 4] = [60, 120, 300, 900];
pub const SOUNDS: [&str; 2] = ["on", "off"];
pub const SOUND_VOLUME: [u64; 4] = [25, 50, 75, 100];
pub const KEYS: [&str; 10] = ["units", "clock", "news", "newsPlace", "name", "githubUser", "githubEvery", "sounds", "soundVolume", "performanceHud"];

/// What each option means and accepts, for read_widget_options.
pub fn reference() -> Value {
    json!({
        "units": {"values": UNITS, "applies_to": "weather, forecast and every temperature (overrides the place's units)"},
        "clock": {"values": CLOCK, "applies_to": "format on clock, sun and worldclock widgets"},
        "news": {"values": NEWS, "applies_to": "every headlines widget: Google News public RSS (top stories, U.S., world, business, technology, science, or local for newsPlace, else the weather place) or a Hacker News list; replaces the widget's source, url, list and label"},
        "newsPlace": {"kind": "text, at most 60 characters", "applies_to": "the place gnews-local reads; empty or unset follows the weather location"},
        "name": {"kind": "text, at most 40 characters", "applies_to": "greeting name (\"Good morning, Thomas\"); empty shows only the greeting, unset keeps the design's greeting.name"},
        "githubUser": {"kind": "GitHub username", "applies_to": "canvas data URLs on https://api.github.com/users/<user>/...: whose public activity shows"},
        "githubEvery": {"values": GITHUB_EVERY, "applies_to": "refresh seconds for those GitHub canvas data URLs (GitHub's own poll floor is 60)"},
        "sounds": {"values": SOUNDS, "applies_to": "UI sounds on this TV: on plays the design's sound set (or the default set when the design has none), off silences them; unset follows the design's sounds (absent = off)"},
        "soundVolume": {"values": SOUND_VOLUME, "applies_to": "UI sound volume in percent, replacing the design's sounds.volume; always relative to the TV's own volume and mute"},
        "performanceHud": {"values": ["off", "on"], "applies_to": "small noninteractive rendered-frame HUD at the top of Home, the screensaver and the Remotif panel; off by default and stops all monitoring when off"},
        "reset": "Pass null (or \"design\") for a key to remove it so the design's own value shows again.",
        "weather_location": "The weather place is part of the live Home layout, not these options: read it with read_home (layout.weather) and change it with preview_home + apply_home."
    })
}

/// The stored object; absent or unreadable reads as `{}` (every option keeps the design's).
pub fn parse(raw: Option<&str>) -> Map<String, Value> {
    raw.and_then(|r| serde_json::from_str::<Value>(r).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn github_user_ok(user: &str) -> bool {
    !user.is_empty()
        && user.len() <= 39
        && user.as_bytes()[0].is_ascii_alphanumeric()
        && user.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn text_ok(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !text.chars().any(char::is_control)
}

/// Validate a patch: only the known keys, each a supported value or null to reset.
pub fn check_patch(patch: &Value) -> Result<(), String> {
    let object = patch
        .as_object()
        .filter(|o| !o.is_empty())
        .ok_or("Pass options as an object with at least one of: units, clock, news, newsPlace, name, githubUser, githubEvery, sounds, soundVolume.")?;
    for (key, value) in object {
        if value.is_null() || value == "design" {
            if !KEYS.contains(&key.as_str()) {
                return Err(format!("Unknown option {key}. Options: {}.", KEYS.join(", ")));
            }
            continue;
        }
        let ok = match key.as_str() {
            "units" => value.as_str().is_some_and(|v| UNITS.contains(&v)),
            "clock" => value.as_str().is_some_and(|v| CLOCK.contains(&v)),
            "news" => value.as_str().is_some_and(|v| NEWS.contains(&v)),
            "newsPlace" => value.as_str().is_some_and(|v| text_ok(v, 60)),
            "name" => value.as_str().is_some_and(|v| text_ok(v, 40)),
            "githubUser" => value.as_str().is_some_and(github_user_ok),
            "githubEvery" => value.as_u64().is_some_and(|v| GITHUB_EVERY.contains(&v)),
            "sounds" => value.as_str().is_some_and(|v| SOUNDS.contains(&v)),
            "soundVolume" => value.as_u64().is_some_and(|v| SOUND_VOLUME.contains(&v)),
            "performanceHud" => value.as_str().is_some_and(|v| v == "on" || v == "off"),
            _ => return Err(format!("Unknown option {key}. Options: {}.", KEYS.join(", "))),
        };
        if !ok {
            return Err(format!("Unsupported value for {key}. See read_widget_options for what it accepts."));
        }
    }
    Ok(())
}

/// The object after a checked patch; null or "design" removes the key.
pub fn merge(current: &Map<String, Value>, patch: &Value) -> Result<Map<String, Value>, String> {
    check_patch(patch)?;
    let mut next = current.clone();
    for (key, value) in patch.as_object().unwrap() {
        if value.is_null() || value == "design" {
            next.remove(key);
        } else {
            let value = match value {
                Value::String(s) => Value::String(s.trim().to_owned()),
                other => other.clone(),
            };
            next.insert(key.clone(), value);
        }
    }
    if serde_json::to_string(&next).map(|s| s.len()).unwrap_or(usize::MAX) > MAX_BYTES {
        return Err("The options are too large.".into());
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_validate_and_reset() {
        let current = parse(Some(r#"{"newsPlace":"Charlotte, NC","clock":"24h"}"#));
        let next = merge(&current, &json!({"name":" Thomas ","clock":null,"githubEvery":120})).unwrap();
        assert_eq!(Value::Object(next), json!({"newsPlace":"Charlotte, NC","name":"Thomas","githubEvery":120}));
        assert!(merge(&current, &json!({"units":"kelvin"})).is_err());
        assert!(merge(&current, &json!({"sounds":"on","soundVolume":50})).is_ok());
        assert!(merge(&current, &json!({"soundVolume":30})).is_err());
        assert!(merge(&current, &json!({"githubUser":"-bad"})).is_err());
        assert!(merge(&current, &json!({"shell":"rm"})).is_err());
        assert!(merge(&current, &json!({})).is_err());
        assert_eq!(parse(Some("not json")), Map::new());
    }
}
