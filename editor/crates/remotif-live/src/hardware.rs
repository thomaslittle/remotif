//! Sanitized computer-hardware delivery, separate from the design and the TV's own hardware.
use crate::Tv;
use serde_json::Value;
use tvadb::Transport;

/// Caller holds the selected-TV mutation guard. The reviewed design's hardware widget is the
/// opt-in; snapshots contain only the bounded read-only contract from `tvadb::hardware`.
pub fn deliver<T: Transport>(
    tv: &mut Tv<T>,
    owner: &Value,
    before: &Option<String>,
    data: &Value,
) -> Result<(), String> {
    if tv.owner()? != *owner || tv.design_value()? != *before {
        return Err("The physical TV or design changed. No hardware data was delivered.".into());
    }
    let document = before
        .as_deref()
        .and_then(crate::design::decode)
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or(Value::Null);
    if !tvadb::hardware::enabled(&document)
        || tv.launcher_version()? < tvadb::hardware::MIN_VERSION
    {
        return Err(
            "The TV has not enabled a supported native hardware source. Nothing was changed."
                .into(),
        );
    }
    if !tvadb::hardware::valid_snapshot(data) {
        return Err("Invalid hardware snapshot. Nothing was delivered.".into());
    }
    let text = serde_json::to_string(data).map_err(|_| "Hardware snapshot unavailable")?;
    if text.len() > tvadb::hardware::MAX_BYTES {
        return Err("Hardware snapshot exceeds the supported size. Nothing was delivered.".into());
    }
    tv.write_setting("global", tvadb::hardware::SETTING, &Some(text))
}
