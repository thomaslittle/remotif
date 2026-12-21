//! Sanitized usage delivery, separate from persistent Home/design documents.
use crate::Tv;
use serde_json::Value;
use tvadb::Transport;
/// Caller holds the selected-TV mutation guard. The reviewed design's native source is opt-in.
pub fn deliver<T: Transport>(
    tv: &mut Tv<T>,
    owner: &Value,
    before: &Option<String>,
    data: &Value,
) -> Result<(), String> {
    if tv.owner()? != *owner || tv.design_value()? != *before {
        return Err("The physical TV or design changed. No usage was delivered.".into());
    }
    let document = before
        .as_deref()
        .and_then(crate::design::decode)
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or(Value::Null);
    if !tvadb::ai_usage::enabled(&document) || tv.launcher_version()? < tvadb::ai_usage::MIN_VERSION
    {
        return Err(
            "The TV has not enabled a supported native usage source. Nothing was changed.".into(),
        );
    }
    let text = serde_json::to_string(data).map_err(|_| "Usage projection unavailable")?;
    if text.len() > 16384 || data["schemaVersion"] != 1 {
        return Err("Invalid usage projection".into());
    }
    tv.write_setting("global", tvadb::ai_usage::SETTING, &Some(text))
}
