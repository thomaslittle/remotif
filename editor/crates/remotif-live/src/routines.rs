//! Safe, reversible display routines: Android animation scale and the screensaver switch.
//!
//! The animation rules and recovery record shape deliberately match the desktop's
//! `tv_controls::snappier`: one `animations` record holds the exact original values of
//! `window_animation_scale`, `transition_animation_scale` and `animator_duration_scale`,
//! plus the scales Remotif is allowed to have written. Undo restores all three exactly.
//!
//! The screensaver switch (`secure screensaver_enabled`) has its own record. Remotif never
//! changes `screensaver_components` here: that belongs to launcher designs and their backup.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tvadb::Transport;

use crate::Tv;

pub const ANIMATION_KEYS: [&str; 3] = [
    "window_animation_scale",
    "transition_animation_scale",
    "animator_duration_scale",
];
pub const ANIMATION_SCALES: [&str; 9] = ["0", "0.25", "0.5", "0.75", "1", "1.5", "2", "5", "10"];
pub const ANIMATION_KIND: &str = "animations";
pub const SCREENSAVER_KIND: &str = "screensaver-switch";
pub const SCREENSAVER_KEY: &str = "screensaver_enabled";
pub const DREAM_KEY: &str = "screensaver_components";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnimationState {
    pub window: Option<String>,
    pub transition: Option<String>,
    pub animator: Option<String>,
    /// The current common scale when all three agree, otherwise None.
    pub scale: Option<String>,
    pub options: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScreensaverState {
    pub enabled: Option<String>,
    pub components: Option<String>,
    /// True when the installed Remotif screensaver is the active dream component.
    pub remotif: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub animation: AnimationState,
    pub screensaver: ScreensaverState,
    pub animation_undo: bool,
    pub screensaver_undo: bool,
}

pub fn read<T: Transport>(tv: &mut Tv<T>, root: &Path) -> Result<State, String> {
    let window = tv.read_setting("global", ANIMATION_KEYS[0], 32768)?;
    let transition = tv.read_setting("global", ANIMATION_KEYS[1], 32768)?;
    let animator = tv.read_setting("global", ANIMATION_KEYS[2], 32768)?;
    let scale = (window == transition && transition == animator)
        .then(|| window.clone())
        .flatten();
    let enabled = tv.read_setting("secure", SCREENSAVER_KEY, 32768)?;
    let components = tv.read_setting("secure", DREAM_KEY, 32768)?;
    let animation_undo =
        crate::recovery_path(root, &tv.device.clone(), ANIMATION_KIND).is_file();
    let screensaver_undo =
        crate::recovery_path(root, &tv.device.clone(), SCREENSAVER_KIND).is_file();
    Ok(State {
        animation: AnimationState {
            window,
            transition,
            animator,
            scale,
            options: ANIMATION_SCALES.iter().map(|s| (*s).to_string()).collect(),
        },
        screensaver: ScreensaverState {
            enabled,
            remotif: components.as_deref() == Some(tvadb::design::dream().as_str()),
            components,
        },
        animation_undo,
        screensaver_undo,
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    Animation { scale: String },
    Screensaver { enabled: bool },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    pub id: String,
    pub created: u64,
    pub target: String,
    pub name: String,
    pub owner: Value,
    pub change: Change,
    /// Human-readable before → after lines for the confirmation sheet.
    pub before: Vec<String>,
    pub after: Vec<String>,
    pub undo: bool,
    pub recovery: Option<Value>,
}

fn scale_ok(value: &str) -> bool {
    ANIMATION_SCALES.contains(&value)
}

fn animation_original(record: &Value) -> Result<[Option<String>; 3], String> {
    if record["version"] != 1 || record["owner"].is_null() {
        return Err("The saved animation backup is invalid. Nothing was changed.".into());
    }
    Ok([
        crate::saved_setting(&record["before"], ANIMATION_KEYS[0])?,
        crate::saved_setting(&record["before"], ANIMATION_KEYS[1])?,
        crate::saved_setting(&record["before"], ANIMATION_KEYS[2])?,
    ])
}

fn animation_owns(current: &[Option<String>; 3], record: &Value) -> Result<bool, String> {
    let original = animation_original(record)?;
    let allowed = record["allowed"]
        .as_array()
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|| {
            record["applied"]
                .as_str()
                .map(|value| vec![value.to_owned()])
                .unwrap_or_default()
        });
    if allowed.iter().any(|value| !scale_ok(value)) {
        return Err("The saved animation transition is invalid. Nothing was changed.".into());
    }
    Ok(current.iter().enumerate().all(|(index, value)| {
        value == &original[index]
            || value
                .as_deref()
                .is_some_and(|value| allowed.iter().any(|allowed| allowed == value))
    }))
}

fn screensaver_original(record: &Value) -> Result<Option<String>, String> {
    if record["version"] != 1 || record["kind"] != SCREENSAVER_KIND {
        return Err("The saved screensaver backup is invalid. Nothing was changed.".into());
    }
    crate::saved_setting(&record["before"], "enabled")
}

fn screensaver_owns(current: &Option<String>, record: &Value) -> Result<bool, String> {
    let original = screensaver_original(record)?;
    let after = crate::saved_setting(&record["after"], "enabled")?;
    Ok(current == &original || current == &after)
}

fn read_animation(tv: &mut impl FnMut(&str) -> Result<Option<String>, String>) -> Result<[Option<String>; 3], String> {
    Ok([
        tv(ANIMATION_KEYS[0])?,
        tv(ANIMATION_KEYS[1])?,
        tv(ANIMATION_KEYS[2])?,
    ])
}

/// Prepare an exact, device-bound plan. Reads only; never changes the TV.
pub fn preview<T: Transport>(
    tv: &mut Tv<T>,
    root: &Path,
    name: String,
    change: Change,
) -> Result<Plan, String> {
    let owner = tv.owner()?;
    let (path, recovery) = match &change {
        Change::Animation { scale } => {
            if !scale_ok(scale) {
                return Err("Choose a supported animation scale. Nothing was changed.".into());
            }
            let path = crate::recovery_path(root, &tv.device.clone(), ANIMATION_KIND);
            let recovery = if path.exists() {
                Some(crate::load_record(&path, &owner)?)
            } else {
                None
            };
            (path, recovery)
        }
        Change::Screensaver { .. } => {
            let path = crate::recovery_path(root, &tv.device.clone(), SCREENSAVER_KIND);
            let recovery = if path.exists() {
                Some(crate::load_record(&path, &owner)?)
            } else {
                None
            };
            (path, recovery)
        }
    };
    // Re-check ownership from the live TV before returning anything.
    let current = read_animation(&mut |key| tv.read_setting("global", key, 32768))?;
    let mut before = Vec::new();
    let mut after = Vec::new();
    let undo = false;
    match &change {
        Change::Animation { scale } => {
            if let Some(record) = &recovery {
                if !animation_owns(&current, record)? {
                    return Err("Animation speed changed outside this action. The backup is retained; nothing was changed.".into());
                }
            }
            let names = ["Window", "Transition", "Animator duration"];
            for (index, name) in names.iter().enumerate() {
                before.push(format!(
                    "{name}: {}",
                    current[index].as_deref().unwrap_or("unset (Android default)")
                ));
                after.push(format!("{name}: {scale}×"));
            }
        }
        Change::Screensaver { enabled } => {
            let now = tv.read_setting("secure", SCREENSAVER_KEY, 32768)?;
            if let Some(record) = &recovery {
                if !screensaver_owns(&now, record)? {
                    return Err("The screensaver switch changed outside this action. The backup is retained; nothing was changed.".into());
                }
            }
            before.push(format!(
                "Screensaver: {}",
                describe_switch(now.as_deref())
            ));
            after.push(format!(
                "Screensaver: {}",
                describe_switch(Some(if *enabled { "1" } else { "0" }))
            ));
        }
    }
    let _ = path;
    Ok(Plan {
        id: crate::id(),
        created: crate::now(),
        target: tv.device.clone(),
        name,
        owner,
        change,
        before,
        after,
        undo,
        recovery,
    })
}

fn describe_switch(value: Option<&str>) -> &'static str {
    match value {
        Some("1") => "on",
        Some("0") => "off",
        Some(_) => "an unrecognised value",
        None => "not set (TV default)",
    }
}

/// Which routine backup to restore.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Undo {
    Animation,
    Screensaver,
}

/// Restore the exact saved values for one routine. Reads only; never changes the TV.
pub fn preview_undo<T: Transport>(
    tv: &mut Tv<T>,
    root: &Path,
    name: String,
    kind: Undo,
) -> Result<Plan, String> {
    let owner = tv.owner()?;
    let animation_path = crate::recovery_path(root, &tv.device.clone(), ANIMATION_KIND);
    let screensaver_path = crate::recovery_path(root, &tv.device.clone(), SCREENSAVER_KIND);
    let (_path, change, recovery, before, after) = match kind {
        Undo::Animation if animation_path.exists() => {
            let record = crate::load_record(&animation_path, &owner)?;
            let current = read_animation(&mut |key| tv.read_setting("global", key, 32768))?;
            if !animation_owns(&current, &record)? {
                return Err("Animation speed changed outside this action. Exact Undo is blocked to preserve it. Nothing was changed.".into());
            }
            let original = animation_original(&record)?;
            let names = ["Window", "Transition", "Animator duration"];
            (
                animation_path,
                Change::Animation { scale: String::new() },
                Some(record),
                names
                    .iter()
                    .enumerate()
                    .map(|(index, name)| {
                        format!(
                            "{name}: {}",
                            current[index].as_deref().unwrap_or("unset (Android default)")
                        )
                    })
                    .collect(),
                names
                    .iter()
                    .enumerate()
                    .map(|(index, name)| {
                        format!(
                            "{name}: {}",
                            original[index].as_deref().unwrap_or("unset (Android default)")
                        )
                    })
                    .collect(),
            )
        }
        Undo::Screensaver if screensaver_path.exists() => {
            let record = crate::load_record(&screensaver_path, &owner)?;
            let current = tv.read_setting("secure", SCREENSAVER_KEY, 32768)?;
            if !screensaver_owns(&current, &record)? {
                return Err("The screensaver switch changed outside this action. Exact Undo is blocked to preserve it. Nothing was changed.".into());
            }
            let original = screensaver_original(&record)?;
            (
                screensaver_path,
                Change::Screensaver { enabled: false },
                Some(record),
                vec![format!(
                    "Screensaver: {}",
                    describe_switch(current.as_deref())
                )],
                vec![format!(
                    "Screensaver: {}",
                    describe_switch(original.as_deref())
                )],
            )
        }
        _ => {
            return Err("No saved routine backup exists for this TV. Nothing was changed.".into())
        }
    };
    Ok(Plan {
        id: crate::id(),
        created: crate::now(),
        target: tv.device.clone(),
        name,
        owner,
        change,
        before,
        after,
        undo: true,
        recovery,
    })
}

/// Execute a reviewed routine after fresh owner/state/backup checks.
pub fn execute<T: Transport>(tv: &mut Tv<T>, root: &Path, plan: &Plan) -> Result<Value, String> {
    if tv.device != plan.target || crate::now().saturating_sub(plan.created) > tvadb::agent::TTL {
        return Err("The TV selection or preview expired. Request a new preview.".into());
    }
    let owner = tv.owner()?;
    if owner != plan.owner {
        return Err("The physical TV changed since review. Nothing was changed.".into());
    }
    let path = match &plan.change {
        Change::Animation { .. } => crate::recovery_path(root, &plan.target, ANIMATION_KIND),
        Change::Screensaver { .. } => {
            crate::recovery_path(root, &plan.target, SCREENSAVER_KIND)
        }
    };
    let saved = if path.exists() {
        Some(crate::load_record(&path, &owner)?)
    } else {
        None
    };
    if saved != plan.recovery {
        return Err("The saved routine backup changed since preview. Request a new preview; nothing was changed.".into());
    }
    match &plan.change {
        Change::Animation { scale } => {
            if plan.undo {
                let record = saved
                    .as_ref()
                    .ok_or("No saved animation backup exists for this TV. Nothing was changed.")?;
                let original = animation_original(record)?;
                let current = read_animation(&mut |key| tv.read_setting("global", key, 32768))?;
                if !animation_owns(&current, record)? {
                    return Err("Animation speed changed outside this action. Exact Undo is blocked to preserve it. Nothing was changed.".into());
                }
                for (key, value) in ANIMATION_KEYS.iter().zip(original) {
                    tv.write_setting("global", key, &value)?;
                }
                std::fs::remove_file(&path).map_err(|_| "Animation speed was restored, but its recovery record could not be cleared. Retry Undo to finish.")?;
                return Ok(json!({
                    "message": "All three animation scales restored to this TV's saved values.",
                    "undo": true,
                    "animation": read(tv, root)?.animation,
                }));
            }
            if !scale_ok(scale) {
                return Err("Choose a supported animation scale. Nothing was changed.".into());
            }
            let current = read_animation(&mut |key| tv.read_setting("global", key, 32768))?;
            if saved.is_none() {
                let mut fields = serde_json::Map::new();
                for (key, value) in ANIMATION_KEYS.iter().zip(current) {
                    fields.insert((*key).into(), json!(value));
                }
                let record = json!({"version":1,"owner":owner,"before":fields,
                    "applied":scale,"allowed":[scale]});
                crate::save_record(&path, &record)?;
            } else {
                let record = saved.as_ref().unwrap();
                if !animation_owns(&current, record)? {
                    return Err("Animation speed changed outside this action. The backup is retained; nothing was changed.".into());
                }
                let mut allowed = record["allowed"]
                    .as_array()
                    .map(|values| {
                        values
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                allowed.push(scale.clone());
                allowed.sort();
                allowed.dedup();
                let mut transition = record.clone();
                transition["applied"] = json!(scale);
                transition["allowed"] = json!(allowed);
                crate::save_record(&path, &transition)?;
            }
            for key in ANIMATION_KEYS {
                tv.write_setting("global", key, &Some(scale.clone()))?;
            }
            let mut completed = crate::load_record(&path, &owner)?;
            completed["applied"] = json!(scale);
            completed["allowed"] = json!([scale]);
            crate::save_record(&path, &completed)?;
            Ok(json!({
                "message": format!("All three animation scales verified at {scale}×. Undo is saved for this TV."),
                "undo": false,
                "animation": read(tv, root)?.animation,
            }))
        }
        Change::Screensaver { enabled } => {
            if plan.undo {
                let record = saved
                    .as_ref()
                    .ok_or("No saved screensaver backup exists for this TV. Nothing was changed.")?;
                let original = screensaver_original(record)?;
                let current = tv.read_setting("secure", SCREENSAVER_KEY, 32768)?;
                if !screensaver_owns(&current, record)? {
                    return Err("The screensaver switch changed outside this action. Exact Undo is blocked to preserve it. Nothing was changed.".into());
                }
                tv.write_setting("secure", SCREENSAVER_KEY, &original)?;
                std::fs::remove_file(&path).map_err(|_| "The screensaver switch was restored, but its recovery record could not be cleared. Retry Undo to finish.")?;
                return Ok(json!({
                    "message": "The screensaver switch was restored to this TV's saved value.",
                    "undo": true,
                    "screensaver": read(tv, root)?.screensaver,
                }));
            }
            let target = Some(if *enabled { "1".to_string() } else { "0".to_string() });
            let current = tv.read_setting("secure", SCREENSAVER_KEY, 32768)?;
            if saved.is_none() {
                crate::save_record(
                    &path,
                    &json!({"version":1,"kind":SCREENSAVER_KIND,"owner":owner,
                        "before":{"enabled":current},"after":{"enabled":target}}),
                )?;
            } else if !screensaver_owns(&current, saved.as_ref().unwrap())? {
                return Err("The screensaver switch changed outside this action. The backup is retained; nothing was changed.".into());
            }
            tv.write_setting("secure", SCREENSAVER_KEY, &target)?;
            let mut completed = crate::load_record(&path, &owner)?;
            completed["after"] = json!({"enabled": target});
            crate::save_record(&path, &completed)?;
            Ok(json!({
                "message": format!("The screensaver switch was turned {}.", if *enabled {"on"} else {"off"}),
                "undo": false,
                "screensaver": read(tv, root)?.screensaver,
            }))
        }
    }
}
