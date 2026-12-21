//! Saved designs for the MCP (`tvadb::saved_designs`): custom documents kept by id on the TV
//! (Settings.Global index + one hex value each) and as `<id>.json` in the desktop's Your designs
//! folder, so both template pickers list them beside the built-ins. Saving and deleting wait for
//! the person's native Confirm; applying goes through the ordinary Confirm design review.
//! Every function here does ADB I/O: call it off the UI thread.
use serde_json::{Value, json};
use std::path::PathBuf;
use tvadb::saved_designs as store;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Save,
    Delete,
}

#[derive(Clone)]
pub struct Plan {
    pub created: u64,
    pub target: String,
    pub name: String,
    pub owner: Value,
    pub kind: Kind,
    pub id: String,
    pub design_name: String,
    /// Raw index before, and the exact index to write.
    pub before_index: Option<String>,
    pub after_index: Option<String>,
    /// Compact JSON and hex to save (None for delete).
    pub json: Option<String>,
    pub hex: Option<String>,
    /// The TV already keeps a design under this id (save replaces it).
    pub replaces: bool,
    pub warnings: Value,
}

pub struct Pending {
    pub request_id: String,
    pub plan: Plan,
}

fn desktop_path(id: &str) -> PathBuf {
    crate::designer::designs_dir().join(format!("{id}.json"))
}

fn index_raw<T: tvadb::Transport>(tv: &mut remotif_live::Tv<T>) -> Result<Option<String>, String> {
    tv.read_setting("global", store::INDEX, store::MAX_INDEX_BYTES)
}

fn tv_value<T: tvadb::Transport>(tv: &mut remotif_live::Tv<T>, id: &str) -> Result<Option<String>, String> {
    tv.chunked_value(&store::key(id))
}

fn desktop_document(id: &str) -> Option<Value> {
    let text = std::fs::read_to_string(desktop_path(id)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Saved designs on the TV (index order) and desktop-only copies.
pub fn entries(device: &str) -> Result<Vec<Value>, String> {
    let mut tv = crate::design_home::native_tv(device);
    let index = store::parse_index(index_raw(&mut tv)?.as_deref());
    let mut out: Vec<Value> = index
        .into_iter()
        .map(|mut e| {
            let id = e["id"].as_str().unwrap_or_default().to_string();
            e["on_tv"] = json!(true);
            e["on_desktop"] = json!(desktop_path(&id).is_file());
            e
        })
        .collect();
    if let Ok(dir) = std::fs::read_dir(crate::designer::designs_dir()) {
        let mut local: Vec<Value> = dir
            .flatten()
            .filter_map(|f| {
                let path = f.path();
                let id = path.file_stem()?.to_str()?.to_string();
                if path.extension()? != "json" || !store::valid_id(&id) || out.iter().any(|e| e["id"] == id) {
                    return None;
                }
                let doc = desktop_document(&id)?;
                let name = doc["meta"]["name"].as_str().unwrap_or(&id).to_string();
                Some(json!({"id": id, "name": name, "on_tv": false, "on_desktop": true}))
            })
            .collect();
        local.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
        out.extend(local);
    }
    Ok(out)
}

pub fn list(device: &str) -> Result<Value, String> {
    Ok(json!({
        "saved": entries(device)?,
        "desktop_folder": crate::designer::designs_dir(),
        "reference": store::reference(),
    }))
}

/// A saved design's JSON: the TV's copy, else the desktop's.
pub fn load(device: &str, id: &str) -> Result<String, String> {
    let mut tv = crate::design_home::native_tv(device);
    if let Some(hex) = tv_value(&mut tv, id)? {
        return crate::design_home::decode(&hex)
            .ok_or_else(|| format!("The TV's saved design {id} is not a valid design. Save it again."));
    }
    desktop_document(id)
        .map(|doc| doc.to_string())
        .ok_or_else(|| format!("No saved design {id}. See list_saved_designs."))
}

pub fn plan_save(target: String, name: String, id: String, design_name: Option<String>, document: Option<Value>) -> Result<Plan, String> {
    let mut tv = crate::design_home::native_tv(&target);
    let owner = tv.owner()?;
    if !tv.installed()? {
        return Err("Install Remotif Home through the reviewed setup first. Nothing was changed.".into());
    }
    let mut document = match document {
        Some(document) => document,
        None => {
            let value = tv.design_value()?.ok_or("No design is active on this TV; pass document to save one.")?;
            let json = crate::design_home::decode(&value).ok_or("The TV's active design could not be read; pass document.")?;
            serde_json::from_str(&json).map_err(|e| e.to_string())?
        }
    };
    if let Some(n) = &design_name {
        if !document["meta"].is_object() {
            document["meta"] = json!({});
        }
        document["meta"]["name"] = json!(n.trim());
    }
    let design_name = document["meta"]["name"].as_str().map(str::trim).filter(|n| !n.is_empty())
        .ok_or("Give the design a name: pass name, or save a document whose meta.name is set.")?
        .to_string();
    let encoded = crate::design_home::encode(&document.to_string())?;
    let before_index = index_raw(&mut tv)?;
    let index = store::parse_index(before_index.as_deref());
    let replaces = index.iter().any(|e| e["id"] == id.as_str());
    let next = store::with_entry(&index, &id, Some(store::entry(&id, &design_name, crate::agent_inbox::now(), encoded.json.len())))?;
    let after_index = Some(serde_json::to_string(&next).map_err(|e| e.to_string())?);
    if after_index.as_ref().is_some_and(|i| i.len() > store::MAX_INDEX_BYTES) {
        return Err("The saved designs list is full. Delete one first.".into());
    }
    Ok(Plan {
        created: crate::agent_inbox::now(),
        target,
        name,
        owner,
        kind: Kind::Save,
        warnings: crate::design_home::summary(&document)["warnings"].clone(),
        id,
        design_name,
        before_index,
        after_index,
        json: Some(encoded.json),
        hex: Some(encoded.hex),
        replaces,
    })
}

pub fn plan_delete(target: String, name: String, id: String) -> Result<Plan, String> {
    let mut tv = crate::design_home::native_tv(&target);
    let owner = tv.owner()?;
    let before_index = index_raw(&mut tv)?;
    let index = store::parse_index(before_index.as_deref());
    let entry = index.iter().find(|e| e["id"] == id.as_str()).cloned();
    let on_desktop = desktop_path(&id).is_file();
    if entry.is_none() && !on_desktop {
        return Err(format!("No saved design {id}. See list_saved_designs."));
    }
    let next = store::with_entry(&index, &id, None)?;
    let design_name = entry
        .and_then(|e| e["name"].as_str().map(String::from))
        .or_else(|| desktop_document(&id).and_then(|d| d["meta"]["name"].as_str().map(String::from)))
        .unwrap_or_else(|| id.clone());
    Ok(Plan {
        created: crate::agent_inbox::now(),
        target,
        name,
        owner,
        kind: Kind::Delete,
        id,
        design_name,
        before_index,
        after_index: (!next.is_empty()).then(|| serde_json::to_string(&next).unwrap_or_default()),
        json: None,
        hex: None,
        replaces: true,
        warnings: json!([]),
    })
}

pub fn plan_json(plan: &Plan) -> Value {
    json!({
        "action": if plan.kind == Kind::Save { "save" } else { "delete" },
        "id": plan.id,
        "name": plan.design_name,
        "replaces": plan.replaces,
        "json_bytes": plan.json.as_ref().map(|j| j.len()),
        "warnings": plan.warnings,
        "tv_name": crate::ip_privacy::IpPrivacy::default().text(&plan.name),
        "next_step": if plan.kind == Kind::Save { "Confirm save in the native Remotif review." } else { "Confirm delete in the native Remotif review." },
    })
}

/// Write a confirmed plan after fresh owner/index checks, then verify it.
pub fn execute(plan: &Plan, device: &str) -> Result<Value, String> {
    if device != plan.target || crate::agent_inbox::now().saturating_sub(plan.created) > tvadb::agent::TTL {
        return Err("The TV selection or review expired. Request it again.".into());
    }
    let mut tv = crate::design_home::native_tv(device);
    if tv.owner()? != plan.owner || index_raw(&mut tv)? != plan.before_index {
        return Err("The physical TV or its saved designs changed since review. Nothing was changed.".into());
    }
    let key = store::key(&plan.id);
    let path = desktop_path(&plan.id);
    match plan.kind {
        Kind::Save => {
            tv.write_chunked(&key, &plan.hex)?;
            tv.write_setting("global", store::INDEX, &plan.after_index)?;
            let json = plan.json.as_deref().unwrap_or_default();
            let pretty = serde_json::from_str::<Value>(json)
                .and_then(|v| serde_json::to_string_pretty(&v))
                .map_err(|e| e.to_string())?;
            crate::designer_model::write_atomic(&path, &pretty)?;
            if tv_value(&mut tv, &plan.id)? != plan.hex {
                return Err("The TV did not keep the saved design exactly.".into());
            }
            Ok(json!({
                "message": format!("Saved {} as {} on the TV and in Your designs.", plan.design_name, plan.id),
                "id": plan.id, "name": plan.design_name, "replaced": plan.replaces,
                "tv_setting": key, "desktop_file": path,
            }))
        }
        Kind::Delete => {
            tv.write_chunked(&key, &None)?;
            tv.write_setting("global", store::INDEX, &plan.after_index)?;
            if path.is_file() {
                std::fs::remove_file(&path).map_err(|e| format!("Could not remove {}: {e}", path.display()))?;
            }
            Ok(json!({
                "message": format!("Deleted saved design {} from the TV and Your designs. The design showing on the TV is unchanged.", plan.design_name),
                "id": plan.id,
            }))
        }
    }
}
