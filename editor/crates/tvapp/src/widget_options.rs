//! This TV's widget options (`Settings.Global remotif_tv_options`, see `tvadb::tv_options`) for the
//! MCP: read, an exact device-bound preview, and a write only after the person's native
//! Confirm options click. Every function here does ADB I/O: call it off the UI thread.
use serde_json::{Map, Value, json};
use tvadb::tv_options;

#[derive(Clone)]
pub struct Plan {
    pub id: String,
    pub created: u64,
    pub target: String,
    pub name: String,
    pub owner: Value,
    /// Raw setting before (None = absent) and the exact compact JSON to write (None = delete).
    pub before: Option<String>,
    pub after: Option<String>,
    pub before_options: Map<String, Value>,
    pub after_options: Map<String, Value>,
}

pub struct Pending {
    pub request_id: String,
    pub plan: Plan,
}

fn raw<T: tvadb::Transport>(tv: &mut remotif_live::Tv<T>) -> Result<Option<String>, String> {
    tv.read_setting("global", tv_options::SETTING, tv_options::MAX_BYTES * 2)
}

pub fn read(device: &str) -> Result<Value, String> {
    let mut tv = crate::design_home::native_tv(device);
    let current = tv_options::parse(raw(&mut tv)?.as_deref());
    Ok(json!({
        "current": current,
        "options": tv_options::reference(),
        "next_step": "Change with preview_widget_options {options:{...}} then apply_widget_options; null resets a key to the design's value.",
    }))
}

pub fn preview(target: String, name: String, patch: Value) -> Result<Plan, String> {
    let mut tv = crate::design_home::native_tv(&target);
    let owner = tv.owner()?;
    if !tv.installed()? {
        return Err("Install Remotif Home through the reviewed setup first. Nothing was changed.".into());
    }
    let before = raw(&mut tv)?;
    let before_options = tv_options::parse(before.as_deref());
    let after_options = tv_options::merge(&before_options, &patch)?;
    let after = (!after_options.is_empty())
        .then(|| serde_json::to_string(&after_options).unwrap_or_default());
    Ok(Plan {
        id: crate::agent_inbox::id(),
        created: crate::agent_inbox::now(),
        target,
        name,
        owner,
        before,
        after,
        before_options,
        after_options,
    })
}

pub fn plan_json(plan: &Plan) -> Value {
    json!({"plan_id": plan.id, "tv_name": crate::ip_privacy::IpPrivacy::default().text(&plan.name),
        "before": plan.before_options, "after": plan.after_options, "tv_writes": false,
        "expires_in_seconds": tvadb::agent::TTL})
}

/// Write a confirmed plan after fresh owner/state checks, then read it back.
pub fn execute(plan: &Plan, device: &str) -> Result<Value, String> {
    if device != plan.target || crate::agent_inbox::now().saturating_sub(plan.created) > tvadb::agent::TTL {
        return Err("The TV selection or preview expired. Request a new preview.".into());
    }
    let mut tv = crate::design_home::native_tv(device);
    if tv.owner()? != plan.owner || raw(&mut tv)? != plan.before {
        return Err("The physical TV or its widget options changed since review. Nothing was changed.".into());
    }
    tv.write_setting("global", tv_options::SETTING, &plan.after)?;
    Ok(json!({
        "message": "Widget options updated and verified. Home re-renders with them.",
        "previous": plan.before_options,
        "current": plan.after_options,
        "restore": "To go back, preview_widget_options with the previous values (null for keys that were unset).",
    }))
}
