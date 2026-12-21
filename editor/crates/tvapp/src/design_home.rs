//! Launcher design documents on a TV (`Settings.Global remotif_design`, Remotif Home 5+).
//! Contract: docs/designs.md.
//!
//! The transport, exact device-bound backup, validation and long-value write live in
//! `remotif_live::design`, which the phone bridge uses as well. This module binds that engine
//! to the desktop's native ADB transport and data folder, and keeps the desktop note text and
//! IP privacy behavior unchanged.
//!
//! The desktop Designer's own Apply/Return buttons are the person's native confirmation and
//! call [`apply`]/[`clear`]/[`undo`] directly. MCP requests go through [`preview`] and the native
//! review before [`execute`]. Every function here does ADB I/O: call it off the UI thread.

use crate::{native, runtime::Runtime};
use serde_json::Value;


#[allow(unused_imports)]
pub use remotif_live::design::{
    Action, BUILT_IN, Change, DREAM_KEY, Encoded, LEGACY_MAX_JSON_BYTES, MANIFEST_KEY,
    MIN_LAUNCHER_VERSION, PENDING_KEY, Plan, RECOVERY_KIND, SETTING, Status, built_in, catalog,
    decode, describe, encode, gallery, read_result, summary,
};
#[allow(unused_imports)]
pub(crate) use remotif_live::design::{
    execute_with, original, owns_current, preview_with, record, recovery_available, status_with,
};
pub use remotif_live::design::Settings;
pub use remotif_live::Tv;

/// A pending MCP design review.
pub struct Pending {
    pub request_id: String,
    pub plan: Plan,
}

#[cfg(any(test, feature = "headless"))]
type DesignTransport = crate::design_fake::DesignTransport;
#[cfg(not(any(test, feature = "headless")))]
type DesignTransport = native::NativeTransport;

/// The transport for design operations: the native ADB transport, or the
/// recorded fake TV in tests/headless E2E once activated.
pub(crate) fn design_transport() -> DesignTransport {
    #[cfg(any(test, feature = "headless"))]
    return crate::design_fake::DesignTransport::new();
    #[cfg(not(any(test, feature = "headless")))]
    native::NativeTransport::new()
}

pub(crate) fn native_tv(device: &str) -> Tv<DesignTransport> {
    #[cfg(any(test, feature = "headless"))]
    let transport = crate::design_fake::DesignTransport::new();
    #[cfg(not(any(test, feature = "headless")))]
    let transport = native::NativeTransport::new();
    Tv::new(transport, device, native::data().join("tmp"))
}

fn tv_name(runtime: &Runtime, device: &str) -> String {
    let state = runtime.state();
    state
        .devices
        .iter()
        .find(|tv| tv.id == device)
        .map(|tv| tv.name.clone())
        .unwrap_or_else(|| "Your TV".into())
}

/// Prepare an exact, device-bound plan. Reads only; never changes the TV.
pub fn preview(target: String, name: String, change: Change) -> Result<Plan, String> {
    let mut tv = native_tv(&target);
    remotif_live::design::preview(&mut tv, &native::data(), name, change)
}

/// Execute a reviewed plan after fresh owner/state/backup checks.
pub fn execute(runtime: &Runtime, plan: &Plan, device: &str) -> Result<Value, String> {
    let mut tv = native_tv(device);
    let result = remotif_live::design::execute(&mut tv, &native::data(), plan)?;
    if let Some(message) = result["message"].as_str() {
        *runtime.note.lock().unwrap() = message.into();
    }
    Ok(result)
}

/// Raw `remotif_design` value of a TV (for discovery). Never changes the TV.
pub fn read_value(device: &str) -> Result<Option<String>, String> {
    let mut tv = native_tv(device);
    tv.design_value()
}

/// Describe a design using settings already read by another part of the Home discovery path.
pub(crate) fn describe_current(
    device: &str,
    installed: bool,
    version: u64,
    current: Settings,
) -> Status {
    let mut tv = native_tv(device);
    remotif_live::design::describe_current(
        &mut tv,
        &native::data(),
        device,
        installed,
        version,
        current,
    )
}

/// Read installed launcher version and active design for a TV. Never changes the TV.
pub fn status(device: &str) -> Result<Status, String> {
    let mut tv = native_tv(device);
    remotif_live::design::status(&mut tv, &native::data())
}

/// `read_design` result: discovery, active document, catalog and authoring reference.
pub fn read(device: &str, design: Option<&str>) -> Result<Value, String> {
    match design {
        Some(id) => remotif_live::design::built_in_document(id),
        None => Ok(read_result(&status(device)?)),
    }
}

/// Write a design with an exact backup and set the Remotif screensaver. Native click only.
pub fn apply(runtime: &Runtime, device: &str, document_json: &str) -> Result<Value, String> {
    let plan = preview(
        device.into(),
        tv_name(runtime, device),
        Change::Apply(document_json.into()),
    )?;
    execute(runtime, &plan, device)
}

/// Return to the classic Home (remove `remotif_design`) with an exact backup. Native click only.
pub fn clear(runtime: &Runtime, device: &str) -> Result<Value, String> {
    let plan = preview(device.into(), tv_name(runtime, device), Change::Clear)?;
    execute(runtime, &plan, device)
}

/// Restore the exact state saved before the last design write on this physical TV.
pub fn undo(runtime: &Runtime, device: &str) -> Result<Value, String> {
    let plan = preview(device.into(), tv_name(runtime, device), Change::Undo)?;
    execute(runtime, &plan, device)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_inbox as inbox;
    use crate::tv_controls;
    use tvadb::Transport;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    /// A recorded-behaviour TV: settings tables, a pushed-file area and a command log.
    #[derive(Default)]
    struct FakeTv {
        global: BTreeMap<String, String>,
        secure: BTreeMap<String, String>,
        files: BTreeMap<String, String>,
        version: u64,
        installed: bool,
        serial: String,
        calls: Vec<Vec<String>>,
        drop_writes: bool,
    }
    impl FakeTv {
        fn new(version: u64) -> Self {
            let mut tv = Self {
                version,
                installed: true,
                serial: "SER-1".into(),
                ..Default::default()
            };
            tv.global.insert("adb_enabled".into(), "1".into());
            tv.global.insert("remotif_home".into(), "7b7d".into());
            tv.secure.insert("android_id".into(), "abc".into());
            tv
        }
        fn table(&mut self, ns: &str) -> &mut BTreeMap<String, String> {
            if ns == "global" {
                &mut self.global
            } else {
                &mut self.secure
            }
        }
    }
    impl Transport for FakeTv {
        fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
            assert_eq!(&args[..4], ["-P", "5038", "-s", "tv-1"]);
            let a = args[4..].iter().map(String::as_str).collect::<Vec<_>>();
            self.calls.push(a.iter().map(|s| s.to_string()).collect());
            // Every host command line must fit Windows' CreateProcess limit.
            assert!(args.iter().map(|s| s.len() + 1).sum::<usize>() < 32_000);
            let out = match a.as_slice() {
                ["shell", "am", "get-current-user"] => "0".into(),
                ["shell", "getprop", "ro.serialno"] => self.serial.clone(),
                ["shell", "getprop", "ro.product.manufacturer"] => "Sony".into(),
                ["shell", "getprop", "ro.product.model"] => "BRAVIA".into(),
                ["shell", "pm", "list", "packages", "--user", "0", _] => {
                    if self.installed {
                        format!("package:{}", tvadb::LAUNCHER)
                    } else {
                        String::new()
                    }
                }
                ["shell", "dumpsys", "package", _] => {
                    format!("  versionCode={} minSdk=26 targetSdk=34", self.version)
                }
                ["shell", "settings", "list", ns] => {
                    let ns = ns.to_string();
                    self.table(&ns)
                        .iter()
                        .map(|(k, v)| format!("{k}={v}\n"))
                        .collect()
                }
                ["shell", "settings", "get", ns, key] => {
                    let ns = ns.to_string();
                    self.table(&ns)
                        .get(*key)
                        .cloned()
                        .unwrap_or_else(|| "null".into())
                }
                ["shell", "settings", "put", ns, key, value] => {
                    let value = if let Some(file) = value
                        .strip_prefix("\"$(cat ")
                        .and_then(|v| v.strip_suffix(")\""))
                    {
                        self.files.get(file).cloned().ok_or("no such file")?
                    } else {
                        value.trim_matches('\'').to_string()
                    };
                    if !self.drop_writes {
                        let (ns, key) = (ns.to_string(), key.to_string());
                        self.table(&ns).insert(key, value);
                    }
                    String::new()
                }
                ["shell", "settings", "delete", ns, key] => {
                    let (ns, key) = (ns.to_string(), key.to_string());
                    self.table(&ns).remove(&key);
                    String::new()
                }
                ["push", local, remote] => {
                    let text = std::fs::read_to_string(local).map_err(|e| e.to_string())?;
                    self.files.insert(remote.to_string(), text);
                    String::new()
                }
                ["shell", "rm", "-f", remote] => {
                    self.files.remove(*remote);
                    String::new()
                }
                ["shell", "input", "keyevent", _] | ["shell", "am", "start", "-n", _] => {
                    String::new()
                }
                other => panic!("unexpected command {other:?}"),
            };
            Ok(out.into_bytes())
        }
    }

    fn fake(version: u64) -> (Tv<FakeTv>, PathBuf) {
        let root = std::env::temp_dir().join(format!("remotif-design-{}", inbox::id()));
        let tv = Tv {
            transport: FakeTv::new(version),
            device: "tv-1".into(),
            scratch: root.join("tmp"),
        };
        (tv, root.join("design-home.json"))
    }
    fn writes(tv: &Tv<FakeTv>) -> Vec<String> {
        tv.transport
            .calls
            .iter()
            .filter(|c| {
                c.first().is_some_and(|c| c == "push")
                    || c.get(1).is_some_and(|c| c == "settings")
                        && c.get(2).is_some_and(|c| c == "put" || c == "delete")
            })
            .map(|c| c.join(" "))
            .collect()
    }

    /// Simulate an older writer that only knows the legacy key: it replaces the whole store.
    fn outside_legacy(tv: &mut Tv<FakeTv>, value: &str) {
        let keys: Vec<String> = tv
            .transport
            .global
            .keys()
            .filter(|key| key.starts_with("remotif_design."))
            .cloned()
            .collect();
        for key in keys {
            tv.transport.global.remove(&key);
        }
        tv.transport.global.insert(SETTING.into(), value.into());
    }

    fn usage_document() -> String {
        let mut doc:Value=serde_json::from_str(built_in("ma").unwrap()).unwrap();
        doc["surfaces"]["screensaver"]["widgets"].as_array_mut().unwrap().push(tvadb::ai_usage::widget());
        doc.to_string()
    }
    #[test]
    fn native_usage_delivery_changes_only_its_snapshot_and_checks_owner_and_design() {
        let (mut tv,_)=fake(15);
        let encoded=encode(&usage_document()).unwrap();
        tv.transport.global.insert(SETTING.into(),encoded.hex);
        let before=tv.design_value().unwrap();let owner=tv.owner().unwrap();
        let old_home=tv.transport.global["remotif_home"].clone();
        remotif_live::ai_usage::deliver(&mut tv,&owner,&before,&json!({"schemaVersion":1,"fetchedAt":1})).unwrap();
        assert!(tv.transport.global.contains_key(tvadb::ai_usage::SETTING));
        assert_eq!(tv.design_value().unwrap(),before);
        assert_eq!(tv.transport.global["remotif_home"],old_home);
        tv.transport.calls.clear();tv.transport.serial="different-owner".into();
        assert!(remotif_live::ai_usage::deliver(&mut tv,&owner,&before,&json!({})).is_err());
        assert!(writes(&tv).is_empty());
        tv.transport.serial="SER-1".into();tv.transport.global.remove(SETTING);
        assert!(remotif_live::ai_usage::deliver(&mut tv,&owner,&before,&json!({})).is_err());
        assert!(writes(&tv).is_empty());
    }
    #[test]
    fn native_sun_gradient_validates_colours_and_allows_clearing() {
        for value in [json!(42),json!("#INVALID"),json!("unknown-token")] {
            let (mut tv,path)=fake(17);let mut doc:Value=serde_json::from_str(built_in("ma").unwrap()).unwrap();
            let widgets=doc["surfaces"]["home"]["widgets"].as_array_mut().unwrap();
            let sun=widgets.iter_mut().find(|w|w["type"]=="sun").unwrap();sun["props"]["progressStart"]=value;
            assert!(preview_with(&mut tv,&path,"TV".into(),Change::Apply(doc.to_string())).is_err());assert!(writes(&tv).is_empty());
        }
        for value in [json!("#E3C690"),json!("accent"),json!(""),Value::Null] {
            let (mut tv,path)=fake(17);let mut doc:Value=serde_json::from_str(built_in("ma").unwrap()).unwrap();
            let sun=doc["surfaces"]["home"]["widgets"].as_array_mut().unwrap().iter_mut().find(|w|w["type"]=="sun").unwrap();
            sun["props"]["progressStart"]=value;assert!(preview_with(&mut tv,&path,"TV".into(),Change::Apply(doc.to_string())).is_ok());
        }
    }
    #[test]
    fn lunar_artwork_requires_v20_at_preview_and_apply() {
        let (mut tv,path)=fake(19);
        let mut doc:Value=serde_json::from_str(built_in("ma").unwrap()).unwrap();
        doc["surfaces"]["home"]["widgets"].as_array_mut().unwrap().push(json!({"id":"moon-test","type":"moon","rect":{"x":0,"y":0,"w":320,"h":120},"props":{"artwork":"nasa_nearside"}}));
        assert!(preview_with(&mut tv,&path,"TV".into(),Change::Apply(doc.to_string())).unwrap_err().contains("20"));
        assert!(writes(&tv).is_empty());tv.transport.version=20;
        let plan=preview_with(&mut tv,&path,"TV".into(),Change::Apply(doc.to_string())).unwrap();
        tv.transport.version=19;assert!(execute_with(&mut tv,&path,&plan).unwrap_err().contains("20"));assert!(writes(&tv).is_empty());
    }
    #[test]
    fn canvas_artwork_requires_v20_and_declared_sources() {
        let (mut tv,path)=fake(19);
        let mut doc:Value=serde_json::from_str(built_in("ma").unwrap()).unwrap();
        let canvas=json!({"id":"art-test","type":"canvas","rect":{"x":0,"y":0,"w":100,"h":100},"props":{"draw":[{"op":"group","clip":[0,0,100,100],"clipKind":"oval","do":[{"op":"image","src":"artwork:lunar-nearside","x":0,"y":0,"w":100,"h":100}]}]}});
        doc["surfaces"]["home"]["widgets"].as_array_mut().unwrap().push(canvas);
        assert!(preview_with(&mut tv,&path,"TV".into(),Change::Apply(doc.to_string())).unwrap_err().contains("20"));
        assert!(writes(&tv).is_empty()); tv.transport.version=20;
        let plan=preview_with(&mut tv,&path,"TV".into(),Change::Apply(doc.to_string())).unwrap();
        tv.transport.version=19; assert!(execute_with(&mut tv,&path,&plan).unwrap_err().contains("20")); assert!(writes(&tv).is_empty());
        let ops=&mut doc["surfaces"]["home"]["widgets"].as_array_mut().unwrap().last_mut().unwrap()["props"]["draw"][0]["do"][0];
        ops["src"]=json!("missing_source");tv.transport.version=20;
        assert!(preview_with(&mut tv,&path,"TV".into(),Change::Apply(doc.to_string())).unwrap_err().contains("not declared"));
    }
    #[test]
    fn native_feed_metadata_and_sun_gradient_require_v17_at_preview_and_apply() {
        for widget in [
            json!({"id":"freshness","type":"canvas","rect":{"x":0,"y":0,"w":320,"h":100},"props":{"draw":[{"op":"text","text":"=dataMeta.gh.state","x":0,"y":20}]}}),
            json!({"id":"daylight","type":"sun","rect":{"x":0,"y":0,"w":320,"h":100},"props":{"progressStart":"#E3C690","progressEnd":"#7FE8C8"}}),
        ] {
            let (mut tv,path)=fake(16);
            let mut doc:Value=serde_json::from_str(built_in("ma").unwrap()).unwrap();
            doc["surfaces"]["home"]["widgets"].as_array_mut().unwrap().push(widget);
            assert!(preview_with(&mut tv,&path,"TV".into(),Change::Apply(doc.to_string())).unwrap_err().contains("17"));
            assert!(writes(&tv).is_empty());tv.transport.version=17;
            let plan=preview_with(&mut tv,&path,"TV".into(),Change::Apply(doc.to_string())).unwrap();
            tv.transport.version=16;assert!(execute_with(&mut tv,&path,&plan).unwrap_err().contains("17"));assert!(writes(&tv).is_empty());
        }
    }
    #[test]
    fn native_clock_format_requires_v16_at_preview_and_apply() {
        let (mut tv,path)=fake(15);let text=usage_document();
        assert!(preview_with(&mut tv,&path,"TV".into(),Change::Apply(text.clone())).unwrap_err().contains("16"));
        assert!(writes(&tv).is_empty());tv.transport.version=16;
        let plan=preview_with(&mut tv,&path,"TV".into(),Change::Apply(text)).unwrap();tv.transport.version=15;
        assert!(execute_with(&mut tv,&path,&plan).unwrap_err().contains("16"));assert!(writes(&tv).is_empty());
    }
    #[test]
    fn native_usage_requires_a_compatible_launcher_at_preview_and_apply() {
        let (mut tv,path)=fake(14);
        let text=usage_document().replace("clockFormat=='12h'?'EEE h:mm a':'EEE HH:mm'","'EEE HH:mm'");
        assert!(preview_with(&mut tv,&path,"TV".into(),Change::Apply(text.clone())).unwrap_err().contains("15"));
        assert!(writes(&tv).is_empty());
        tv.transport.version=15;
        let plan=preview_with(&mut tv,&path,"TV".into(),Change::Apply(text)).unwrap();
        tv.transport.version=14;
        assert!(execute_with(&mut tv,&path,&plan).unwrap_err().contains("15"));
        assert!(writes(&tv).is_empty());
    }
    #[test]
    fn built_ins_encode_and_round_trip() {
        for (id, text) in BUILT_IN {
            let encoded = encode(text).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert!(!encoded.json.contains('\n'), "compact");
            assert!(
                encoded
                    .hex
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            );
            assert_eq!(encoded.hex.len(), encoded.json.len() * 2);
            assert_eq!(decode(&encoded.hex).as_deref(), Some(encoded.json.as_str()));
            let meta = &serde_json::from_str::<Value>(&encoded.json).unwrap()["meta"];
            assert_eq!(meta["id"], id);
        }
        assert_eq!(catalog().as_array().unwrap().len(), BUILT_IN.len());
        assert_eq!(catalog()[0]["meta"]["name"], "Remotif Signature");
        assert_eq!(catalog()[1]["meta"]["name"], "Almanac");
        assert_eq!(catalog()[2]["meta"]["name"], "Night Drive");
        assert_eq!(catalog()[16]["meta"]["name"], "Ma");
        assert_eq!(catalog()[BUILT_IN.len() - 1]["meta"]["name"], "Neon Glass");
    }

    #[test]
    fn encode_rejects_invalid_and_oversize_documents() {
        assert!(encode("not json").is_err());
        assert!(encode(r#"{"schemaVersion":2,"surfaces":{"home":{}}}"#).is_err());
        assert!(encode(r#"{"schemaVersion":1,"surfaces":{"screensaver":{}}}"#).is_err());
        assert!(
            encode(r#"{"schemaVersion":1,"surfaces":{"home":{"widgets":[{"type":"clock"}]}}}"#)
                .is_err(),
            "tvcore requires widget ids"
        );
        // There is no total-document byte cap: a large valid document is accepted.
        let big = format!(
            r#"{{"schemaVersion":1,"surfaces":{{"home":{{}}}},"meta":{{"description":"{}"}}}}"#,
            "x".repeat(1024 * 1024)
        );
        assert!(encode(&big).is_ok());
        assert!(decode("").is_none());
        assert!(decode("7b").is_none());
        assert!(decode("zz").is_none());
        // Valid JSON that is not a design is invalid on the launcher too.
        assert!(decode("7b7d").is_none());
    }

    #[test]
    fn discovery_reports_only_installed_capability() {
        let v4 = describe(true, 4, None, false);
        assert!(!v4.supported);
        assert_eq!(v4.discovery()["launcher_version"], 4);
        assert_eq!(v4.discovery()["active"], Value::Null);
        assert!(!crate::live_home::capabilities(4).contains(&"design_documents"));
        assert_eq!(
            crate::live_home::capabilities(4),
            [
                "dock_order",
                "home_color",
                "quote_widget",
                "solid_or_nasa_screensaver",
                "clock_visibility",
                "native_static_cards",
                "live_weather"
            ]
        );
        assert!(crate::live_home::capabilities(5).contains(&"design_documents"));
        let hex = encode(built_in("ma").unwrap()).unwrap().hex;
        let v5 = describe(true, 5, Some(hex), true);
        assert!(v5.supported);
        assert_eq!(v5.discovery()["active"]["id"], "ma");
        assert_eq!(v5.discovery()["built_in"][0], "remotif-signature");
        assert_eq!(v5.discovery()["undo_available"], true);
        assert!(!describe(false, 9, None, false).supported);
        assert_eq!(
            describe(true, 5, Some("garbage".into()), false).active,
            None
        );
        let read = read_result(&v5);
        assert_eq!(read["document"]["meta"]["id"], "ma");
        assert!(serde_json::to_vec(&read).unwrap().len() < tvadb::agent::MAX_MESSAGE);
        assert_eq!(
            crate::live_home::version_code("x versionCode=5 minSdk=26"),
            5
        );
        assert_eq!(crate::live_home::version_code("nothing"), 0);
    }

    #[test]
    fn apply_backs_up_writes_by_file_and_undo_restores_exactly() {
        let (mut tv, path) = fake(5);
        tv.transport
            .secure
            .insert(DREAM_KEY.into(), "com.example/.Dream".into());
        let text = built_in("broadsheet").unwrap();
        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Apply(text.into())).unwrap();
        assert!(writes(&tv).is_empty(), "preview never writes");
        assert_eq!(plan.meta.as_ref().unwrap()["id"], "broadsheet");
        let result = execute_with(&mut tv, &path, &plan).unwrap();
        assert_eq!(result["changed"]["remotif_design"], true);
        assert_eq!(result["changed"]["remotif_home"], false);
        let hex = encode(text).unwrap().hex;
        assert_eq!(tv.transport.global.get(SETTING), Some(&hex));
        assert_eq!(
            tv.transport.secure.get(DREAM_KEY),
            Some(&tvadb::design::dream())
        );
        assert_eq!(tv.transport.global.get("remotif_home").unwrap(), "7b7d");
        assert!(tv.transport.files.is_empty(), "device scratch removed");
        let saved = tv_controls::load_record(&path, &plan.owner).unwrap();
        assert!(saved.get("previous").is_none());
        assert_eq!(
            saved["before"],
            json!({"design":null,"dream":"com.example/.Dream"})
        );
        assert!(status_with(&mut tv, &path).unwrap().can_undo);

        // A second design keeps the very first original.
        let plan = preview_with(
            &mut tv,
            &path,
            "TV".into(),
            Change::Apply(built_in("ma").unwrap().into()),
        )
        .unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();
        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Clear).unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();
        assert!(tv.transport.global.get(SETTING).is_none());

        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Undo).unwrap();
        assert_eq!(plan.action, Action::Undo);
        execute_with(&mut tv, &path, &plan).unwrap();
        assert!(tv.transport.global.get(SETTING).is_none());
        assert_eq!(
            tv.transport.secure.get(DREAM_KEY).unwrap(),
            "com.example/.Dream"
        );
        assert!(!path.exists(), "consumed backup removed");
        assert!(preview_with(&mut tv, &path, "TV".into(), Change::Undo).is_err());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn undo_restores_an_existing_foreign_design_value_byte_exact() {
        let (mut tv, path) = fake(5);
        let previous = encode(built_in("bauhaus").unwrap()).unwrap().hex;
        tv.transport.global.insert(SETTING.into(), previous.clone());
        let plan = preview_with(
            &mut tv,
            &path,
            "TV".into(),
            Change::Apply(built_in("departures").unwrap().into()),
        )
        .unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();
        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Undo).unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();
        assert_eq!(tv.transport.global.get(SETTING), Some(&previous));
        assert!(
            tv.transport.secure.get(DREAM_KEY).is_none(),
            "absence restored"
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn refuses_old_launchers_outside_changes_and_other_tvs() {
        let (mut tv, path) = fake(4);
        let text = built_in("ma").unwrap();
        let error =
            preview_with(&mut tv, &path, "TV".into(), Change::Apply(text.into())).unwrap_err();
        assert_eq!(error, tvadb::design::UPDATE_REQUIRED);
        assert!(preview_with(&mut tv, &path, "TV".into(), Change::Clear).is_err());
        tv.transport.installed = false;
        assert!(preview_with(&mut tv, &path, "TV".into(), Change::Apply(text.into())).is_err());

        let (mut tv, path) = fake(5);
        assert!(
            preview_with(&mut tv, &path, "TV".into(), Change::Clear)
                .unwrap_err()
                .contains("already")
        );
        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Apply(text.into())).unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();
        // Someone changes the screensaver outside Remotif: exact Undo must stop,
        // but a new Apply/Clear is allowed and starts a fresh exact baseline
        // from what the TV shows now.
        tv.transport
            .secure
            .insert(DREAM_KEY.into(), "com.other/.Dream".into());
        assert!(preview_with(&mut tv, &path, "TV".into(), Change::Undo).is_err());
        let rebase_clear = preview_with(&mut tv, &path, "TV".into(), Change::Clear).unwrap();
        assert!(rebase_clear.rebase);
        let rebase_apply =
            preview_with(&mut tv, &path, "TV".into(), Change::Apply(text.into())).unwrap();
        assert!(rebase_apply.rebase);
        tv.transport
            .secure
            .insert(DREAM_KEY.into(), tvadb::design::dream());
        // A different physical TV at the same address cannot use the backup.
        tv.transport.serial = "SER-2".into();
        assert!(preview_with(&mut tv, &path, "TV".into(), Change::Undo).is_err());
        tv.transport.serial = "SER-1".into();
        // State changed between review and confirmation.
        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Clear).unwrap();
        outside_legacy(&mut tv, "00");
        assert!(execute_with(&mut tv, &path, &plan).is_err());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// Regression for the outside-change guard: a person could open a design,
    /// press Apply, and be refused forever after anything changed the TV's
    /// design/screensaver outside Remotif. A new Apply/Clear must rebase onto
    /// the TV's current state and keep exact Undo for that state, while an
    /// exact Undo of the old history stays blocked.
    #[test]
    fn rebase_apply_after_an_outside_change_keeps_the_current_state_as_exact_undo() {
        let (mut tv, path) = fake(5);
        tv.transport
            .secure
            .insert(DREAM_KEY.into(), "com.example/.Dream".into());
        let broaddsheet = built_in("broadsheet").unwrap();
        let plan =
            preview_with(&mut tv, &path, "TV".into(), Change::Apply(broaddsheet.into())).unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();

        // Someone changes both settings outside Remotif (another launcher or
        // a phone on a different app), leaving the saved backup stale.
        let outside = encode(built_in("bauhaus").unwrap()).unwrap().hex;
        outside_legacy(&mut tv, &outside);
        tv.transport
            .secure
            .insert(DREAM_KEY.into(), "com.other/.Dream".into());
        let blocked = preview_with(&mut tv, &path, "TV".into(), Change::Undo).unwrap_err();
        assert!(blocked.contains("Exact Undo is blocked"), "{blocked}");

        // Applying is not blocked: the TV's current state becomes the baseline.
        let ma = built_in("ma").unwrap();
        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Apply(ma.into())).unwrap();
        assert!(plan.rebase, "apply after an outside change must rebase");
        let result = execute_with(&mut tv, &path, &plan).unwrap();
        assert_eq!(result["changed"]["remotif_design"], true);
        assert_eq!(
            tv.transport.global.get(SETTING),
            Some(&encode(ma).unwrap().hex)
        );
        assert_eq!(
            tv.transport.secure.get(DREAM_KEY),
            Some(&tvadb::design::dream())
        );
        let saved = tv_controls::load_record(&path, &plan.owner).unwrap();
        assert_eq!(
            saved["before"]["design"],
            json!(outside),
            "the rebase baseline is the outside-changed design"
        );
        assert_eq!(saved["before"]["dream"], json!("com.other/.Dream"));
        assert!(saved.get("previous").is_none());

        // Exact Undo now restores what the TV showed before this new apply,
        // not the pre-Remotif history that was already stale.
        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Undo).unwrap();
        assert!(!plan.rebase);
        execute_with(&mut tv, &path, &plan).unwrap();
        assert_eq!(
            tv.transport.global.get(SETTING),
            Some(&outside),
            "outside design restored byte-exact"
        );
        assert_eq!(
            tv.transport.secure.get(DREAM_KEY),
            Some(&"com.other/.Dream".to_string())
        );
        assert!(!path.exists(), "the consumed rebase backup is removed");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// The same rebase is available for Clear (return to the classic Home),
    /// and a second apply after a rebase keeps rebasing instead of resurrecting
    /// the stale original.
    #[test]
    fn rebase_clear_after_an_outside_change_succeeds_and_stays_rebased() {
        let (mut tv, path) = fake(5);
        let plan = preview_with(
            &mut tv,
            &path,
            "TV".into(),
            Change::Apply(built_in("terminal").unwrap().into()),
        )
        .unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();

        // A phone applies its own design: outside Remotif's history.
        let outside = encode(built_in("departures").unwrap()).unwrap().hex;
        outside_legacy(&mut tv, &outside);
        assert!(preview_with(&mut tv, &path, "TV".into(), Change::Undo).is_err());

        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Clear).unwrap();
        assert!(plan.rebase);
        execute_with(&mut tv, &path, &plan).unwrap();
        assert!(tv.transport.global.get(SETTING).is_none());
        let saved = tv_controls::load_record(&path, &plan.owner).unwrap();
        assert_eq!(saved["before"]["design"], json!(outside));

        // Undo brings the outside design back, exactly.
        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Undo).unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();
        assert_eq!(tv.transport.global.get(SETTING), Some(&outside));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn unverified_write_keeps_the_backup_and_accepts_the_transitional_state() {
        let (mut tv, path) = fake(5);
        let plan = preview_with(
            &mut tv,
            &path,
            "TV".into(),
            Change::Apply(built_in("ma").unwrap().into()),
        )
        .unwrap();
        tv.transport.drop_writes = true;
        assert!(execute_with(&mut tv, &path, &plan).is_err());
        let saved = tv_controls::load_record(&path, &plan.owner).unwrap();
        assert!(
            saved.get("previous").is_some(),
            "backup saved before the write"
        );
        tv.transport.drop_writes = false;
        assert!(owns_current(&plan.before, &saved).unwrap());
        // Retrying from the untouched state works, and Undo still restores the original.
        let plan = preview_with(
            &mut tv,
            &path,
            "TV".into(),
            Change::Apply(built_in("ma").unwrap().into()),
        )
        .unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();
        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Undo).unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();
        assert!(tv.transport.global.get(SETTING).is_none());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn chunked_apply_and_undo_round_trip_a_document_above_the_old_limit() {
        let (mut tv, path) = fake(5);
        tv.transport
            .secure
            .insert(DREAM_KEY.into(), "com.example/.Dream".into());
        let mut document: Value = serde_json::from_str(built_in("ma").unwrap()).unwrap();
        document["meta"]["description"] = json!("x".repeat(60 * 1024));
        let text = document.to_string();
        let encoded = encode(&text).unwrap();
        assert!(encoded.json.len() > LEGACY_MAX_JSON_BYTES);
        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Apply(text.clone())).unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();

        assert!(
            tv.transport.global.get(SETTING).is_none(),
            "an over-limit document must not be truncated into the legacy key"
        );
        let meta = tv.transport.global.get(MANIFEST_KEY).unwrap();
        let manifest: Value = serde_json::from_str(meta).unwrap();
        assert_eq!(manifest["version"], 1);
        assert!(manifest["chunks"].as_u64().unwrap() > 1);
        let generation = manifest["generation"].as_str().unwrap();
        assert!(!generation.is_empty());
        assert!(tv.transport.global.contains_key(&format!("remotif_design.{generation}.0")));
        assert!(!tv.transport.global.contains_key("remotif_design.0"));
        assert!(tv.transport.global.get(PENDING_KEY).is_none());
        assert_eq!(tv.design_value().unwrap().as_deref(), Some(encoded.hex.as_str()));
        assert_eq!(
            tv.read_chunked(SETTING).unwrap().as_deref(),
            Some(encoded.json.as_str())
        );

        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Undo).unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();
        assert!(tv.transport.global.get(SETTING).is_none());
        assert!(tv.transport.global.get(MANIFEST_KEY).is_none());
        assert!(tv.transport.global.get(PENDING_KEY).is_none());
        assert!(!tv.transport.global.contains_key("remotif_design.0"));
        assert!(!tv.transport.global.keys().any(|key| key.starts_with(&format!("remotif_design.{generation}."))));
        assert_eq!(
            tv.transport.secure.get(DREAM_KEY).unwrap(),
            "com.example/.Dream"
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn abandoned_and_previous_generations_are_deleted() {
        let (mut tv, path) = fake(5);
        // A prior writer died after announcing a generation but before publishing it.
        tv.transport.global.insert(
            PENDING_KEY.into(),
            json!({"generation": "dead", "chunks": 2}).to_string(),
        );
        tv.transport
            .global
            .insert("remotif_design.dead.0".into(), "aa".into());
        tv.transport
            .global
            .insert("remotif_design.dead.1".into(), "bb".into());

        let first = built_in("ma").unwrap();
        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Apply(first.into())).unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();
        assert!(!tv.transport.global.contains_key("remotif_design.dead.0"));
        assert!(!tv.transport.global.contains_key("remotif_design.dead.1"));
        assert!(tv.transport.global.get(PENDING_KEY).is_none());
        let generation_a = serde_json::from_str::<Value>(tv.transport.global.get(MANIFEST_KEY).unwrap())
            .unwrap()["generation"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(tv
            .transport
            .global
            .contains_key(&format!("remotif_design.{generation_a}.0")));

        let plan = preview_with(
            &mut tv,
            &path,
            "TV".into(),
            Change::Apply(built_in("bauhaus").unwrap().into()),
        )
        .unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();
        assert!(
            !tv.transport
                .global
                .keys()
                .any(|key| key.starts_with(&format!("remotif_design.{generation_a}."))),
            "the previous generation is deleted after publish"
        );
        assert!(tv.transport.global.get(PENDING_KEY).is_none());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_failed_new_generation_leaves_the_previous_generation_active() {
        let (mut tv, path) = fake(5);
        let first = built_in("ma").unwrap();
        let plan = preview_with(&mut tv, &path, "TV".into(), Change::Apply(first.into())).unwrap();
        execute_with(&mut tv, &path, &plan).unwrap();
        let active = tv.design_value().unwrap();
        let generation_a = serde_json::from_str::<Value>(tv.transport.global.get(MANIFEST_KEY).unwrap())
            .unwrap()["generation"]
            .as_str()
            .unwrap()
            .to_owned();

        let mut document: Value = serde_json::from_str(built_in("ma").unwrap()).unwrap();
        document["meta"]["description"] = json!("x".repeat(60 * 1024));
        let plan =
            preview_with(&mut tv, &path, "TV".into(), Change::Apply(document.to_string())).unwrap();
        tv.transport.drop_writes = true;
        assert!(execute_with(&mut tv, &path, &plan).is_err());
        tv.transport.drop_writes = false;

        assert_eq!(tv.design_value().unwrap(), active);
        assert_eq!(
            serde_json::from_str::<Value>(tv.transport.global.get(MANIFEST_KEY).unwrap()).unwrap()
                ["generation"]
                .as_str()
                .unwrap(),
            generation_a
        );
        assert!(tv.transport.global.get(PENDING_KEY).is_none());
        assert!(tv
            .transport
            .global
            .contains_key(&format!("remotif_design.{generation_a}.0")));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_partial_chunked_write_is_never_read_as_the_live_design() {
        let (mut tv, _) = fake(5);
        let mut document: Value = serde_json::from_str(built_in("ma").unwrap()).unwrap();
        document["meta"]["description"] = json!("x".repeat(60 * 1024));
        let encoded = encode(&document.to_string()).unwrap();
        let stored = remotif_live::design::stored(&encoded.json, "partial").unwrap();
        tv.transport.global.insert(MANIFEST_KEY.into(), stored.meta.clone());
        tv.transport
            .global
            .insert("remotif_design.partial.0".into(), stored.chunks[0].clone());
        assert!(
            tv.design_value()
                .unwrap_err()
                .contains("incomplete")
        );
        // With no manifest at all, a leftover chunk is ignored and the legacy value is read.
        tv.transport.global.remove(MANIFEST_KEY);
        tv.transport.global.insert(SETTING.into(), encode(built_in("ma").unwrap()).unwrap().hex);
        assert!(tv.design_value().unwrap().is_some());
    }

    #[test]
    fn records_stay_bounded_and_reject_tampering() {
        let owner = json!({"device":"tv-1","serial":"S","manufacturer":"M","model":"X","user":0});
        let sample = "a".repeat(100_000);
        let big = Settings {
            design: Some(sample.clone()),
            dream: Some("x/.Y".into()),
        };
        let applied = Settings {
            design: Some("b".repeat(100_000)),
            dream: Some(tvadb::design::dream()),
        };
        let saved = record(&owner, &big, &big, &applied);
        assert!(serde_json::to_vec_pretty(&saved).unwrap().len() < 512 * 1024);
        assert!(owns_current(&big, &saved).unwrap());
        assert!(owns_current(&applied, &saved).unwrap());
        assert!(
            !owns_current(
                &Settings {
                    design: Some("c".into()),
                    dream: applied.dream.clone()
                },
                &saved
            )
            .unwrap()
        );
        let mut tampered = saved.clone();
        tampered["after"]["design_sha256"] = json!("../../etc");
        assert!(owns_current(&big, &tampered).is_err());
        let mut tampered = saved.clone();
        tampered["kind"] = json!("custom-home");
        assert!(original(&tampered).is_err());
    }
}

