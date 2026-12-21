//! Native owner opt-in for versioned visual-only MCP changes. No MCP operation grants it.
use crate::{native, runtime::Runtime};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
};
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    version: u64,
    scope_version: u64,
    owner: Value,
    enabled: bool,
}
impl Grant {
    fn allows(&self, owner: &Value) -> bool {
        self.version == 1
            && self.scope_version == tvadb::visual_policy::SCOPE_VERSION
            && self.enabled
            && &self.owner == owner
    }
}
fn path(owner: &Value) -> Option<PathBuf> {
    Some(native::data().join("visual-permissions-v1").join(format!(
        "{}.json",
        native::safe_name(owner["device"].as_str()?)
    )))
}
fn read_grant(path: &Path, owner: &Value) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > 8192 {
        return false;
    }
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let mut bytes = Vec::new();
    if file.take(8193).read_to_end(&mut bytes).is_err() || bytes.len() > 8192 {
        return false;
    }
    serde_json::from_slice::<Grant>(&bytes).is_ok_and(|g| g.allows(owner))
}
pub fn enabled(owner: &Value) -> bool {
    path(owner).is_some_and(|p| read_grant(&p, owner))
}
fn save(owner: &Value, enabled: bool) -> Result<(), String> {
    let path = path(owner).ok_or("Physical TV identity unavailable")?;
    let parent = path.parent().unwrap();
    std::fs::create_dir_all(parent).map_err(|_| "Could not save visual mode")?;
    if std::fs::symlink_metadata(parent).map_or(true, |m| m.file_type().is_symlink() || !m.is_dir())
    {
        return Err("Linked permission folders are not supported".into());
    }
    if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("Linked permission records are not supported".into());
    }
    let grant = Grant {
        version: 1,
        scope_version: tvadb::visual_policy::SCOPE_VERSION,
        owner: owner.clone(),
        enabled,
    };
    crate::agent_inbox::atomic(
        &path,
        &serde_json::to_value(&grant).map_err(|_| "Could not encode visual mode")?,
    )
}
pub fn eligible(plan: &crate::design_home::Plan) -> Result<(), String> {
    if plan.summary["warnings"]
        .as_array()
        .is_some_and(|w| !w.is_empty())
    {
        return Err("Resolve preview warnings before direct visual apply".into());
    }

    if plan.action == crate::design_home::Action::Clear || plan.before.dream != plan.after.dream {
        return Err("Template removal or screensaver selection requires review".into());
    }
    let parse = |s: &Option<String>| {
        s.as_deref()
            .and_then(crate::design_home::decode)
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .ok_or("Existing design document unavailable".to_string())
    };
    let before = parse(&plan.before.design)?;
    let after = parse(&plan.after.design)?;
    assess_transition(&before, &after, plan.action == crate::design_home::Action::Undo)
}
fn assess_transition(before: &Value, after: &Value, undo: bool) -> Result<(), String> {
    if undo { tvadb::visual_policy::assess(after, before) }
    else { tvadb::visual_policy::assess(before, after) }
}
pub fn assessment(plan: &crate::design_home::Plan) -> Value {
    let scope = eligible(plan);
    let on = enabled(&plan.owner);
    json!({"owner_enabled":on,"scope_version":tvadb::visual_policy::SCOPE_VERSION,"eligible":scope.is_ok(),"direct_apply_available":on&&scope.is_ok(),"review_reason":scope.err(),"setting":"Settings → Connection → Visual edits","scope":"Layout, palette, type, pure decoration, and the fixed validated NASA lunar artwork source. Other data sources, arbitrary URLs, accounts, actions, installs, services, permissions, security and destructive operations require review."})
}
pub fn discovery(device: &str) -> Value {
    match crate::tv_controls::tv_owner(device) {
        Ok(owner) => {
            json!({"owner_enabled":enabled(&owner),"scope_version":tvadb::visual_policy::SCOPE_VERSION,"setting":"Settings → Connection → Visual edits","grant_via_mcp":false,"screenshot":"Successful direct visual apply returns an actual screenshot path; inspect and attach using the connected file workflow."})
        }
        Err(_) => json!({"owner_enabled":false,"state":"unavailable","grant_via_mcp":false}),
    }
}
pub fn execute(
    runtime: &Runtime,
    plan: &crate::design_home::Plan,
    device: &str,
) -> Result<Value, String> {
    // Caller holds the normal native device-selection/mutation guard. Re-read grant
    // here; exact physical owner/current bytes/TTL/recovery are checked by execute.
    eligible(plan)?;
    if !enabled(&plan.owner) {
        return Err("Owner visual mode is off or was revoked. Use native review.".into());
    }
    let mut result = crate::design_home::execute(runtime, plan, device)?;
    result["applied"] = json!(true);
    result["approval_mode"] = json!("owner_visual_scope_v1");
    // Screenshot failure must never invite repetition of a completed TV write.
    match crate::render_tools::capture(device) {
        Ok(c) => result["screenshot"] = c,
        Err(e) => result["screenshot_error"] = json!(e),
    }
    result["diagnostics_tool"] = json!("read_shader_diagnostics");
    Ok(result)
}
struct Prompt {
    device: String,
    owner: Value,
}
enum Outcome {
    Prompt(Prompt, bool),
    Saved(String, bool),
}
#[derive(Default)]
pub struct Control {
    selected: Option<String>,
    pending: Option<Prompt>,
    receiver: Option<Receiver<Result<Outcome, String>>>,
    pub message: String,
    pub known: Option<bool>,
}
impl Control {
    pub fn follow(&mut self, device: Option<&str>) {
        if self.selected.as_deref() != device {
            self.selected = device.map(str::to_owned);
            self.pending = None;
            self.known = None;
            self.message.clear();
        }
    }
    pub fn busy(&self) -> bool {
        self.receiver.is_some()
    }
    pub fn has_prompt(&self) -> bool {
        self.pending.is_some()
    }
    pub fn cancel(&mut self) {
        self.pending = None;
        self.message = "Visual mode unchanged.".into();
    }
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.receiver else {
            return false;
        };
        match rx.try_recv() {
            Ok(result) => {
                self.receiver = None;
                match result {
                    Ok(Outcome::Prompt(p, on)) if self.selected.as_deref() == Some(&p.device) => {
                        self.pending = Some(p);
                        self.known = Some(on);
                        self.message =
                            "Review the scope, then choose Allow visual edits for this TV.".into();
                    }
                    Ok(Outcome::Saved(device, on)) if self.selected.as_deref() == Some(&device) => {
                        self.pending = None;
                        self.known = Some(on);
                        self.message=if on{"Visual-only edits allowed for this TV. Other changes still require review."}else{"Visual mode off. All changes require review."}.into();
                    }
                    Err(e) => {
                        self.pending = None;
                        self.message = e;
                    }
                    Ok(_) => {}
                }
                true
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.receiver = None;
                self.message = "Visual setting could not be checked; no permission granted.".into();
                true
            }
            Err(_) => false,
        }
    }
    pub fn prepare(&mut self, runtime: &Runtime) {
        self.start(runtime, None, false);
    }
    pub fn allow(&mut self, runtime: &Runtime) {
        let Some(p) = self.pending.take() else { return };
        self.start(runtime, Some(p), false);
    }
    pub fn revoke(&mut self, runtime: &Runtime) {
        self.start(runtime, None, true);
    }
    fn start(&mut self, runtime: &Runtime, prompt: Option<Prompt>, revoke: bool) {
        if self.busy() {
            return;
        }
        let (device, guard) = match crate::tv_controls::begin_mutation(runtime) {
            Ok(v) => v,
            Err(e) => {
                self.message = e;
                return;
            }
        };
        if prompt.as_ref().is_some_and(|p| p.device != device) {
            self.message = "Selected TV changed; review the setting again.".into();
            return;
        }
        self.selected = Some(device.clone());
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(rx);
        self.message = "Checking this TV's identity…".into();
        std::thread::spawn(move || {
            let _guard = guard;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let owner = crate::tv_controls::tv_owner(&device)?;
                if let Some(p) = prompt {
                    if p.owner != owner {
                        return Err("Physical TV changed; no permission granted.".into());
                    }
                    save(&owner, true)?;
                    Ok(Outcome::Saved(device, true))
                } else if revoke {
                    save(&owner, false)?;
                    Ok(Outcome::Saved(device, false))
                } else {
                    let on = enabled(&owner);
                    Ok(Outcome::Prompt(Prompt { device, owner }, on))
                }
            }))
            .unwrap_or_else(|_| {
                Err("Could not update visual mode; check the owner setting.".into())
            });
            let _ = tx.send(result);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visual_undo_reverses_only_an_eligible_change() {
        let original = json!({"schemaVersion":1,"meta":{"id":"current"},"sources":[],"surfaces":{"home":{"widgets":[]},"screensaver":{"widgets":[]}}});
        let mut edited = original.clone();
        edited["surfaces"]["home"]["widgets"].as_array_mut().unwrap().push(json!({"id":"decoration","type":"canvas","focusable":false,"props":{"draw":[{"op":"circle","r":4}]}}));
        assert!(assess_transition(&edited, &original, true).is_ok());
        edited["sources"] = json!([{"id":"private","url":"https://example.com"}]);
        assert!(assess_transition(&edited, &original, true).is_err());
        assert!(assess_transition(&edited, &original, false).is_err());
    }
    #[test]
    fn existing_owner_grant_permits_bundled_moon_and_reversible_decoration() {
        let owner = json!({"device":"tv","serial":"fake","user":0});
        let grant = Grant { version:1, scope_version:tvadb::visual_policy::SCOPE_VERSION, owner:owner.clone(), enabled:true };
        let surface = json!({"widgets":[{"id":"moon","type":"moon","props":{}},{"id":"decoration","type":"canvas","focusable":false,"visible":true,"props":{"draw":[]}}]});
        let before = json!({"schemaVersion":1,"sources":[],"surfaces":{"home":surface.clone(),"screensaver":surface}});
        let mut after=before.clone();
        for name in ["home","screensaver"] {
            after["surfaces"][name]["widgets"][0]["props"]["artwork"] = json!("nasa_nearside");
            after["surfaces"][name]["widgets"][1]["visible"] = json!(false);
        }
        assert!(grant.allows(&owner));
        assert!(assess_transition(&before,&after,false).is_ok());
        assert!(assess_transition(&after,&before,true).is_ok());
        after["surfaces"]["home"]["widgets"][0]["props"]["artwork"] = json!("nasa_hourly");
        after["surfaces"]["screensaver"]["widgets"][0]["props"]["artwork"] = json!("nasa_hourly");
        assert!(assess_transition(&before,&after,false).is_ok());
        assert!(assess_transition(&after,&before,true).is_ok());
        after["surfaces"]["home"]["widgets"][0]["props"]["artwork"] = json!("untrusted");
        assert!(assess_transition(&before,&after,false).is_err());
    }
    #[test]
    fn grants_bind_exact_physical_owner_and_scope_version() {
        let owner = json!({"device":"192.0.2.1:5555","serial":"FAKE-TV","user":0});
        let mut grant = Grant {
            version: 1,
            scope_version: tvadb::visual_policy::SCOPE_VERSION,
            owner: owner.clone(),
            enabled: true,
        };
        assert!(grant.allows(&owner));
        let mut other = owner.clone();
        other["serial"] = json!("OTHER-TV");
        assert!(!grant.allows(&other));
        grant.scope_version += 1;
        assert!(!grant.allows(&owner));
        grant.scope_version -= 1;
        grant.enabled = false;
        assert!(!grant.allows(&owner));
    }
    #[test]
    fn unknown_grant_fields_do_not_expand_authority() {
        assert!(serde_json::from_value::<Grant>(json!({"version":1,"scope_version":1,"owner":{},"enabled":true,"allow_accounts":true})).is_err());
    }
    #[test]
    fn absent_permission_is_off_and_never_creates_a_grant() {
        let folder =
            std::env::temp_dir().join(format!("remotif-mode-test-{}", crate::agent_inbox::id()));
        let p = folder.join("mode.json");
        assert!(!read_grant(&p, &json!({"device":"fake"})));
        assert!(!folder.exists());
    }
}
