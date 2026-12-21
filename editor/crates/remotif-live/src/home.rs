//! Reviewed, device-bound live launcher layouts (`Settings.Global remotif_home`).
//! Whole-Home design documents are separate (`crate::design`). These fields stay underneath a
//! design and remain the classic Home contract when no design is active.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tvadb::Transport;

use crate::Tv;

pub const LAYOUT_KEY: &str = "remotif_home";
pub const DREAM_NAMESPACE: &str = "secure";
pub const DREAM_KEY: &str = "screensaver_components";
pub const RECOVERY_KIND: &str = "custom-home";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub layout: Option<String>,
    pub dream: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    pub id: String,
    pub created: u64,
    pub target: String,
    pub name: String,
    pub owner: Value,
    pub before: Settings,
    pub after: Settings,
    pub undoing: bool,
    pub layout: Value,
    pub recovery: Option<Value>,
}

fn from_record(record: &Value, key: &str) -> Result<Settings, String> {
    Ok(Settings {
        layout: crate::saved_setting(&record[key], "layout")?,
        dream: crate::saved_setting(&record[key], "dream")?,
    })
}

fn matches(a: &Settings, b: &Settings) -> bool {
    a.layout == b.layout && a.dream == b.dream
}

fn owns_current(current: &Settings, record: &Value) -> Result<bool, String> {
    let original = from_record(record, "before")?;
    let applied = from_record(record, "after")?;
    let previous = if record.get("previous").is_some() {
        Some(from_record(record, "previous")?)
    } else {
        None
    };
    Ok([
        (
            &current.layout,
            &original.layout,
            &applied.layout,
            previous.as_ref().map(|s| &s.layout),
        ),
        (
            &current.dream,
            &original.dream,
            &applied.dream,
            previous.as_ref().map(|s| &s.dream),
        ),
    ]
    .iter()
    .all(|(now, old, new, prev)| now == old || now == new || prev.is_some_and(|p| *now == p)))
}

fn as_json(s: &Settings) -> Value {
    json!({"layout":s.layout,"dream":s.dream})
}

pub fn decode(value: &str) -> Option<Value> {
    if value.len() > 32768 || value.len() % 2 != 0 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let bytes = (0..value.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&value[i..i + 2], 16))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn encode(value: &Value) -> Result<String, String> {
    Ok(serde_json::to_vec(value)
        .map_err(|e| e.to_string())?
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Capability strings for an installed launcher versionCode.
pub fn capabilities(version: u64) -> Vec<&'static str> {
    let mut capabilities = vec![
        "dock_order",
        "home_color",
        "quote_widget",
        "solid_or_nasa_screensaver",
    ];
    if version >= 3 {
        capabilities.extend(["clock_visibility", "native_static_cards"]);
    }
    if version >= 4 {
        capabilities.push("live_weather");
    }
    if version >= tvadb::design::MIN_LAUNCHER_VERSION {
        capabilities.push(tvadb::design::CAPABILITY);
    }
    capabilities
}

/// Read installed state and the active layout. Never changes the TV.
pub fn read<T: Transport>(tv: &mut Tv<T>, root: &Path) -> Result<Value, String> {
    let installed = tv.installed()?;
    let version = if installed { tv.launcher_version()? } else { 0 };
    let settings = current(tv)?;
    let layout = settings.layout.as_deref().and_then(decode);
    let mut schema = tvadb::home::Layout::schema();
    if version < 3 {
        if let Some(props) = schema["properties"].as_object_mut() {
            props.remove("cards");
            props.remove("showClock");
        }
    }
    if version < 4 {
        if let Some(props) = schema["properties"].as_object_mut() {
            props.remove("weather");
        }
    }
    Ok(json!({
        "installed": installed,
        "launcher_version_code": version,
        "layout": layout,
        "raw_layout": settings.layout,
        "screensaver": settings.dream,
        "supported_layout": schema,
        "capabilities": capabilities(version),
        "undo_available": crate::recovery_path(root, &tv.device.clone(), RECOVERY_KIND).is_file(),
    }))
}

pub fn current<T: Transport>(tv: &mut Tv<T>) -> Result<Settings, String> {
    Ok(Settings {
        layout: tv.read_setting("global", LAYOUT_KEY, 32768)?,
        dream: tv.read_setting(DREAM_NAMESPACE, DREAM_KEY, 32768)?,
    })
}

pub fn preview<T: Transport>(
    tv: &mut Tv<T>,
    root: &Path,
    name: String,
    layout: Option<tvadb::home::Layout>,
) -> Result<Plan, String> {
    let owner = tv.owner()?;
    if !tv.installed()? {
        return Err("Install Remotif Home through the reviewed setup first. No launcher or package was changed.".into());
    }
    let before = current(tv)?;
    let path = crate::recovery_path(root, &tv.device.clone(), RECOVERY_KIND);
    let recovery = if path.exists() {
        Some(crate::load_record(&path, &owner)?)
    } else {
        None
    };
    let (after, document, undoing) = if let Some(layout) = layout {
        layout.validate()?;
        let patch = serde_json::to_value(&layout).map_err(|e| e.to_string())?;
        let version = tv.launcher_version()?;
        if (patch.get("cards").is_some() || patch.get("showClock").is_some()) && version < 3 {
            return Err("Custom cards and clock visibility require Remotif Home 3. Update the installed launcher before previewing these fields.".into());
        }
        if patch.get("weather").is_some() && version < 4 {
            return Err("Live weather settings require Remotif Home 4. Update the installed launcher before previewing this field.".into());
        }
        if let Some(apps) = &layout.dock {
            let packages = tv.installed_packages()?;
            for app in apps {
                if !packages.iter().any(|package| package == app) {
                    return Err(format!(
                        "{app} is not installed for user 0. Choose installed dock apps."
                    ));
                }
            }
        }
        // Patch only requested fields over the current live layout.
        let mut document = before
            .layout
            .as_deref()
            .and_then(decode)
            .unwrap_or(json!({}));
        if !document.is_object() {
            document = json!({});
        }
        let update = serde_json::to_value(&layout).map_err(|e| e.to_string())?;
        document
            .as_object_mut()
            .unwrap()
            .extend(update.as_object().unwrap().clone());
        let merged: tvadb::home::Layout =
            serde_json::from_value(document.clone()).map_err(|_| {
                "The current launcher layout has unsupported fields. Restore it before editing."
                    .to_string()
            })?;
        merged.validate()?;
        if path.exists() {
            let saved = crate::load_record(&path, &owner)?;
            if !owns_current(&before, &saved)? {
                return Err("Home changed outside Remotif's custom layout. Its Undo is retained; resolve it before editing.".into());
            }
        }
        let dream = if layout.backdrop_source.is_some() {
            Some(tvadb::design::dream())
        } else {
            before.dream.clone()
        };
        (
            Settings {
                layout: Some(encode(&document)?),
                dream,
            },
            document,
            false,
        )
    } else {
        let saved = crate::load_record(&path, &owner)?;
        let original = from_record(&saved, "before")?;
        if !owns_current(&before, &saved)? {
            return Err(
                "Home changed outside this action. Exact Undo is blocked to preserve it.".into(),
            );
        }
        let document = original
            .layout
            .as_deref()
            .and_then(decode)
            .unwrap_or(json!({"compiled_defaults":true}));
        (original, document, true)
    };
    Ok(Plan {
        id: crate::id(),
        created: crate::now(),
        target: tv.device.clone(),
        name,
        owner,
        before,
        after,
        undoing,
        layout: document,
        recovery,
    })
}

pub fn execute_with<T: Transport>(
    tv: &mut Tv<T>,
    path: &Path,
    plan: &Plan,
) -> Result<Value, String> {
    if tv.device != plan.target || crate::now().saturating_sub(plan.created) > tvadb::agent::TTL {
        return Err("The TV selection or preview expired. Request a new preview.".into());
    }
    let owner = tv.owner()?;
    if owner != plan.owner || !matches(&current(tv)?, &plan.before) {
        return Err(
            "The physical TV or Home settings changed since review. Nothing was changed.".into(),
        );
    }
    let saved = if path.exists() {
        Some(crate::load_record(path, &owner)?)
    } else {
        None
    };
    if saved != plan.recovery {
        return Err("The saved Home recovery changed since preview. Request a new preview; nothing was changed.".into());
    }
    if !plan.undoing {
        let original = if path.exists() {
            from_record(&crate::load_record(path, &owner)?, "before")?
        } else {
            plan.before.clone()
        };
        crate::save_record(
            path,
            &json!({"version":1,"owner":owner,"before":as_json(&original),"previous":as_json(&plan.before),"after":as_json(&plan.after)}),
        )?;
    }
    // write_setting verifies exact absent/empty/null semantics after each write.
    tv.write_setting("global", LAYOUT_KEY, &plan.after.layout)?;
    tv.write_setting(DREAM_NAMESPACE, DREAM_KEY, &plan.after.dream)?;
    tv.wake();
    let _ = tv.adb(&["shell", "am", "force-stop", tvadb::LAUNCHER]);
    let output = tv.adb(&["shell", "am", "start", "-n", &tvadb::activity()])?;
    if output.to_ascii_lowercase().contains("error") {
        return Err(
            "Layout settings were saved, but Home did not open. Exact Undo is retained.".into(),
        );
    }
    if plan.undoing {
        std::fs::remove_file(path).map_err(|_|"Home restored, but its completed recovery record could not be cleared. Retry Undo.")?;
    } else {
        // Only retire the transitional state after every write and launch check succeeded.
        let mut completed = crate::load_record(path, &owner)?;
        completed
            .as_object_mut()
            .ok_or("The Home recovery record is invalid.")?
            .remove("previous");
        crate::save_record(path, &completed)?;
    }
    let message = if plan.undoing {
        "Original live Home layout restored and verified."
    } else {
        "Live Home layout applied and verified. Exact Undo is saved on this computer."
    };
    Ok(json!({
        "message": message,
        "tv_name": plan.name,
        "layout": plan.layout,
        "undo_available": !plan.undoing,
        "default_home_changed": false,
    }))
}

/// Execute a reviewed Home plan.
pub fn execute<T: Transport>(tv: &mut Tv<T>, root: &Path, plan: &Plan) -> Result<Value, String> {
    let path = crate::recovery_path(root, &plan.target, RECOVERY_KIND);
    execute_with(tv, &path, plan)
}
