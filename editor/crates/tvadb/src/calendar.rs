//! Read-only Google Calendar delivery (`Settings.Global remotif_calendar`).
//!
//! The desktop owns OAuth and tokens. The TV receives only a bounded, sanitized snapshot of
//! connection state and events, so no Google credential, OAuth verifier, refresh token or
//! private calendar address ever enters a design document or a TV setting.
use serde_json::{Value, json};

pub const SOURCE: &str = "google_calendar";
pub const SETTING: &str = "remotif_calendar";
/// First launcher build that renders the native Today window and reads this setting.
pub const MIN_VERSION: u64 = 24;
pub const MAX_BYTES: usize = 65536;
pub const MAX_EVENTS: usize = 400;

const STATES: [&str; 7] = [
    "connecting",
    "setup_required",
    "disconnected",
    "fresh",
    "empty",
    "stale",
    "error",
];

/// True when a home or screensaver surface shows a native calendar widget. A design opts in
/// simply by using the widget; no URL, token or account identifier appears in the document.
pub fn enabled(document: &Value) -> bool {
    ["home", "screensaver"].iter().any(|surface| {
        document["surfaces"][surface]["widgets"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|widget| widget["type"] == "calendar")
    })
}

/// Empty connection state, safe to deliver before a person has connected anything.
pub fn state_snapshot(state: &str, checked_at: u64) -> Value {
    json!({
        "schemaVersion": 1,
        "source": SOURCE,
        "state": state,
        "checkedAt": checked_at,
        "timeZone": "",
        "calendars": [],
        "events": [],
    })
}

/// Validate exactly what the TV may read. Unknown fields are refused so a desktop bug cannot
/// widen the contract into account data or arbitrary URLs.
pub fn valid_snapshot(value: &Value) -> bool {
    if !value.is_object()
        || !value.as_object().is_some_and(|object| {
            object.keys().all(|key| {
                [
                    "schemaVersion",
                    "source",
                    "state",
                    "checkedAt",
                    "timeZone",
                    "calendars",
                    "events",
                    "error",
                ]
                .contains(&key.as_str())
            })
        })
    {
        return false;
    }
    if value["schemaVersion"] != 1 || value["source"] != SOURCE {
        return false;
    }
    if !value["error"].is_null()
        && !value["error"]
            .as_str()
            .is_some_and(|text| text.len() <= 300 && !text.chars().any(char::is_control))
    {
        return false;
    }
    let Some(state) = value["state"].as_str() else {
        return false;
    };
    if !STATES.contains(&state) {
        return false;
    }
    if value["checkedAt"].as_u64().is_none() {
        return false;
    }
    if !value["timeZone"].is_null() && value["timeZone"].as_str().is_none() {
        return false;
    }
    let Some(calendars) = value["calendars"].as_array() else {
        return false;
    };
    if calendars.len() > 12 || calendars.iter().any(|calendar| !valid_calendar(calendar)) {
        return false;
    }
    let Some(events) = value["events"].as_array() else {
        return false;
    };
    events.len() <= MAX_EVENTS && events.iter().all(valid_event)
}

fn bounded(value: &Value, field: &str, max: usize) -> bool {
    value[field]
        .as_str()
        .is_some_and(|text| text.len() <= max && !text.chars().any(char::is_control))
}

fn valid_calendar(value: &Value) -> bool {
    value.is_object()
        && value.as_object().is_some_and(|object| {
            object.keys().all(|key| ["id", "name", "color"].contains(&key.as_str()))
        })
        && bounded(value, "id", 256)
        && bounded(value, "name", 120)
        && (value["color"].is_null() || bounded(value, "color", 16))
}

fn valid_event(value: &Value) -> bool {
    value.is_object()
        && value.as_object().is_some_and(|object| {
            object.keys().all(|key| {
                [
                    "id",
                    "calendarId",
                    "calendar",
                    "calendarColor",
                    "title",
                    "location",
                    "start",
                    "end",
                    "allDay",
                ]
                .contains(&key.as_str())
            })
        })
        && bounded(value, "id", 256)
        && bounded(value, "calendarId", 256)
        && bounded(value, "calendar", 120)
        && (value["calendarColor"].is_null() || bounded(value, "calendarColor", 16))
        && bounded(value, "title", 200)
        && bounded(value, "location", 160)
        && bounded(value, "start", 64)
        && value["end"].is_null().then_some(true).unwrap_or_else(|| bounded(value, "end", 64))
        && value["allDay"].is_boolean()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(events: Value) -> Value {
        json!({
            "schemaVersion":1,"source":SOURCE,"state":"fresh","checkedAt":1,"timeZone":"Europe/Berlin",
            "calendars":[{"id":"primary","name":"Personal","color":"#4285F4"}],"events":events
        })
    }

    #[test]
    fn a_calendar_widget_opts_in_without_a_url_or_token() {
        assert!(enabled(
            &json!({"surfaces":{"home":{"widgets":[{"type":"calendar"}]}}})
        ));
        assert!(!enabled(&json!({"surfaces":{"home":{"widgets":[{"type":"canvas"}]}}})));
        assert!(!enabled(&json!({"note":{"type":"calendar"}})));
    }

    #[test]
    fn snapshots_are_whitelisted() {
        let event = json!({
            "id":"e1","calendarId":"primary","calendar":"Personal","calendarColor":"#4285F4",
            "title":"Dinner","location":"Home","start":"2026-10-29T19:00:00+01:00",
            "end":"2026-10-29T20:00:00+01:00","allDay":false
        });
        assert!(valid_snapshot(&snapshot(json!([event.clone()]))));
        let mut private = event;
        private["description"] = json!("private notes");
        assert!(!valid_snapshot(&snapshot(json!([private]))));
        assert!(!valid_snapshot(&json!({
            "schemaVersion":1,"source":SOURCE,"state":"fresh","checkedAt":1,
            "timeZone":"","calendars":[],"events":[],"refresh_token":"secret"
        })));
    }

    #[test]
    fn connection_states_are_honest() {
        assert!(valid_snapshot(&state_snapshot("setup_required", 1)));
        assert!(valid_snapshot(&state_snapshot("disconnected", 1)));
        assert!(!valid_snapshot(&state_snapshot("connected", 1)));
    }
}
