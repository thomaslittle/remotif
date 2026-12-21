//! Selected-TV usage delivery over its existing authorized ADB channel. No listener or new grant.
use crate::runtime::Runtime;
use serde_json::{Value, json};

pub fn sync(device: &str, runtime: &Runtime) -> Result<(), String> {
    let mut tv = crate::design_home::native_tv(device);
    if tv.launcher_version()? < tvadb::ai_usage::MIN_VERSION {
        return Ok(());
    }
    let owner = tv.owner()?;
    let before = tv.design_value()?;
    let document: Value = before
        .as_deref()
        .and_then(crate::design_home::decode)
        .and_then(|d| serde_json::from_str(&d).ok())
        .unwrap_or(Value::Null);
    if !tvadb::ai_usage::enabled(&document) {
        return Ok(());
    }
    let data = remotif_kit::usage::read().unwrap_or_else(|_| {
        let now = crate::agent_inbox::now() as i64;
        let mut value = remotif_kit::usage::project(&json!({}), now);
        value["bridgeState"] = json!("unavailable");
        value
    });
    let (selected, _guard) = crate::tv_controls::begin_background(runtime)?;
    if selected != device {
        return Ok(());
    }
    remotif_live::ai_usage::deliver(&mut tv, &owner, &before, &data)
}
