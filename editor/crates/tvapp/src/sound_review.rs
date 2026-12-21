//! Native-reviewed, device-bound sound audition; authoring and assignment are separate.
use serde_json::Value;
use sha2::{Digest, Sha256};
#[derive(Clone)]
pub struct Plan {
    pub target: String,
    pub name: String,
    pub created: u64,
    pub event: Option<String>,
    pub widget: Option<String>,
    pub sound: Option<Value>,
    owner: Value,
    before: Option<String>,
    file: Option<(String, String, bool)>,
}
pub struct Pending {
    pub request_id: String,
    pub plan: Plan,
}
fn asset(device: &str, name: &str) -> Result<(String, bool), String> {
    if !tvadb::design::sound_file_ok(name) {
        return Err("Invalid staged sound filename.".into());
    }
    let local = crate::render_tools::staging_dir().join(name);
    let (bytes, is_local) = if local.is_file() {
        let meta = std::fs::metadata(&local).map_err(|e| e.to_string())?;
        if meta.len() > 512 * 1024 {
            return Err("Sound exceeds 512 KiB.".into());
        }
        let bytes = std::fs::read(&local).map_err(|e| e.to_string())?;
        super::sound_authoring::validate_import(
            name.rsplit_once('.').map(|(_, ext)| ext).unwrap_or(""),
            &bytes,
            &local,
        )?;
        (bytes, true)
    } else {
        let list = crate::render_tools::list(device)?;
        if !list["media"].as_array().is_some_and(|a| {
            a.iter().any(|f| {
                f["file"] == name
                    && f["bytes"]
                        .as_u64()
                        .is_some_and(|n| n > 0 && n <= 512 * 1024)
            })
        }) {
            return Err(
                "Sound is neither local nor staged on this TV. Import or generate it first.".into(),
            );
        }
        (
            crate::tv_controls::adb_raw(
                device,
                &[
                    "exec-out",
                    "cat",
                    &format!("/sdcard/Android/data/dev.remotif.launcher/files/media/{name}"),
                ],
            )?,
            false,
        )
    };
    if bytes.is_empty() || bytes.len() > 512 * 1024 {
        return Err("Invalid or oversized sound asset.".into());
    }
    Ok((format!("{:x}", Sha256::digest(&bytes)), is_local))
}
fn resolved(
    doc: &Value,
    event: Option<&str>,
    widget: Option<&str>,
    sound: Option<&Value>,
) -> Option<Value> {
    if let Some(sound) = sound {
        return Some(sound.clone());
    }
    let event = event?;
    widget
        .and_then(|id| doc["sounds"]["widgets"][id].get(event))
        .or_else(|| doc["sounds"]["events"].get(event))
        .cloned()
}
pub fn prepare(
    target: String,
    name: String,
    event: Option<String>,
    widget: Option<String>,
    sound: Option<Value>,
) -> Result<Plan, String> {
    if let Some(s) = &sound {
        tvadb::sounds::validate_recipe(s, true)?;
    }
    let mut tv = crate::design_home::native_tv(&target);
    let owner = tv.owner()?;
    let before = crate::design_home::read_value(&target)?;
    let doc = before
        .as_deref()
        .and_then(crate::design_home::decode)
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or(Value::Null);
    if let Some(id) = &widget {
        if tv.launcher_version()? < tvadb::sounds::MIN_SCOPED_VERSION {
            return Err("Widget sound previews require launcher 19+. Update through the approved setup flow first.".into());
        }
        if !doc["surfaces"]["home"]["widgets"]
            .as_array()
            .is_some_and(|ws| ws.iter().any(|w| w["id"] == id.as_str()))
        {
            return Err("That widget is not in the selected TV's active Home.".into());
        }
    }
    let resolved = resolved(&doc, event.as_deref(), widget.as_deref(), sound.as_ref());
    let file = resolved
        .as_ref()
        .and_then(|s| s["file"].as_str())
        .map(|f| asset(&target, f).map(|(hash, local)| (f.to_owned(), hash, local)))
        .transpose()?;
    Ok(Plan {
        target,
        name,
        created: crate::agent_inbox::now(),
        event,
        widget,
        sound,
        owner,
        before,
        file,
    })
}
pub fn execute(plan: &Plan) -> Result<Value, String> {
    if crate::agent_inbox::now().saturating_sub(plan.created) > tvadb::agent::TTL {
        return Err("Sound preview review expired. Request it again.".into());
    }
    let mut tv = crate::design_home::native_tv(&plan.target);
    if tv.owner()? != plan.owner || crate::design_home::read_value(&plan.target)? != plan.before {
        return Err("The physical TV or active design changed. Review the sound again.".into());
    }
    if let Some((name, hash, local)) = &plan.file {
        let fresh = asset(&plan.target, name)?;
        if &fresh.0 != hash || fresh.1 != *local {
            return Err("The sound asset changed since review. Nothing was played.".into());
        }
        if *local {
            crate::render_tools::stage(&plan.target, name)?;
        }
    }
    crate::render_tools::preview_sound_scoped(
        &plan.target,
        plan.event.as_deref(),
        plan.sound.as_ref(),
        plan.widget.as_deref(),
    )
}
pub fn assignment(
    target: String,
    name: String,
    widget: String,
    event: String,
    sound: Value,
    inherit: bool,
) -> Result<crate::design_home::Plan, String> {
    let mut document = crate::design_home::status(&target)?
        .document
        .ok_or("Apply a Home design before assigning a widget sound.")?;
    crate::render_tools::sound_authoring::assign(
        &mut document,
        &widget,
        &event,
        if inherit { None } else { Some(sound) },
    )?;
    crate::design_home::preview(
        target,
        name,
        crate::design_home::Change::Apply(document.to_string()),
    )
}
impl crate::TvApp {
    pub fn sound_review_panel(&self, state: &crate::State) -> gpui::AnyElement {
        use crate::*;
        use gpui::prelude::*;
        let plan = self.agent_bridge.sound_pending.as_ref().map(|p| &p.plan);
        let valid = plan.is_some_and(|p| {
            state
                .selected_device
                .and_then(|i| state.devices.get(i))
                .is_some_and(|tv| tv.id == p.target && tv.state == "device")
                && crate::agent_inbox::now().saturating_sub(p.created) <= tvadb::agent::TTL
        });
        div().w_full().flex().flex_col().gap(px(10.))
            .child(ui::heading("Review sound preview"))
            .child(ui::body(plan.map(|p|format!("{} · {}{}",self.private_text(&p.name),p.event.as_deref().unwrap_or("Custom cue"),p.widget.as_ref().map(|w|format!(" on {w}")).unwrap_or_default())).unwrap_or_default()))
            .child(ui::meta("Play this cue once on the selected TV? Its volume and mute determine audibility. No design assignment or default changes. A local sound file may be uploaded for this audition. Audio is outside visual-edit permission."))
            .child(div().flex().gap(px(8.))
                .child(components::action("sound-review-cancel","Cancel",components::ButtonKind::Secondary,!self.agent_bridge.busy,SoundPreviewCancel))
                .child(components::action("sound-review-play","Play once",components::ButtonKind::Primary,valid&&!state.busy&&!state.demo&&!self.agent_bridge.busy,SoundPreviewConfirm)))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn pending_sound_review_is_discoverable_and_cancellable() {
        let mut bridge = crate::agent_bridge::Bridge::default();
        bridge.sound_pending = Some(Pending {
            request_id: "123-456".into(),
            plan: Plan {
                target: "tv".into(),
                name: "TV".into(),
                created: crate::agent_inbox::now(),
                event: Some("open".into()),
                widget: Some("weather".into()),
                sound: Some(json!("thud")),
                owner: Value::Null,
                before: None,
                file: None,
            },
        });
        assert!(bridge.has_pending_review());
        assert!(bridge.home_or_design_pending());
        assert!(bridge.home_or_design_plan());
        bridge.cancel_sound();
        assert!(!bridge.has_pending_review());
        assert!(bridge.sound_pending.is_none());
    }
    #[test]
    fn scoped_sound_plan_enforces_version_upload_and_exact_undo() {
        use crate::design_fake;
        use std::path::PathBuf;
        let _serial = crate::design_fake::test_lock();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                design_fake::deactivate();
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let root = std::env::temp_dir().join(format!(
            "remotif-audio-engine-{}-{}",
            std::process::id(),
            crate::agent_inbox::now()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let _cleanup = Cleanup(root.clone());
        let (mut doc, widget) = crate::design_home::BUILT_IN
            .iter()
            .find_map(|(_, text)| {
                let doc: Value = serde_json::from_str(text).ok()?;
                let widget = doc["surfaces"]["home"]["widgets"]
                    .as_array()?
                    .iter()
                    .find(|w| w["type"] == "weather")?["id"]
                    .as_str()?
                    .to_string();
                Some((doc, widget))
            })
            .expect("built-in weather widget");
        super::super::sound_authoring::assign(
            &mut doc,
            &widget,
            "open",
            Some(json!({"wave":"noise","ms":1400,"bright":0.1})),
        )
        .unwrap();
        design_fake::activate(18);
        let mut tv = crate::design_home::Tv::new(
            design_fake::DesignTransport::new(),
            "audio-test-tv",
            root.join("tmp"),
        );
        let recovery = root.join("recovery.json");
        let preview = |tv: &mut crate::design_home::Tv<design_fake::DesignTransport>,
                       doc: &Value| {
            crate::design_home::preview_with(
                tv,
                &recovery,
                "Test TV".into(),
                crate::design_home::Change::Apply(doc.to_string()),
            )
        };
        assert!(preview(&mut tv, &doc).unwrap_err().contains("19"));
        design_fake::set_launcher_version(19);
        let mut missing = doc.clone();
        missing["sounds"]["widgets"][&widget]["open"] = json!({"file":"missing-thunder.wav"});
        assert!(
            preview(&mut tv, &missing)
                .unwrap_err()
                .contains("not uploaded")
        );
        assert!(design_fake::design().is_none());
        let plan = preview(&mut tv, &doc).unwrap();
        assert!(design_fake::design().is_none());
        crate::design_home::execute_with(&mut tv, &recovery, &plan).unwrap();
        let applied = design_fake::design()
            .and_then(|s| crate::design_home::decode(&s))
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .unwrap();
        assert_eq!(applied["sounds"]["widgets"][&widget]["open"]["ms"], 1400);
        let undo = crate::design_home::preview_with(
            &mut tv,
            &recovery,
            "Test TV".into(),
            crate::design_home::Change::Undo,
        )
        .unwrap();
        crate::design_home::execute_with(&mut tv, &recovery, &undo).unwrap();
        assert!(design_fake::design().is_none());
    }
    #[test]
    #[ignore = "needs a working offline Python authoring environment"]
    fn authoring_round_trip_from_mcp_parser_is_inert() {
        use tvadb::agent::{Operation, operation};
        let Operation::GenerateSound { request } = operation(
            "generate_sound",
            json!({"engine":"remotif","recipe":{"wave":"noise","ms":1400,"bright":0.1}}),
        )
        .unwrap() else {
            panic!("author operation")
        };
        let result = super::super::sound_authoring::generate(&request).unwrap();
        assert_eq!(result["kind"], "recipe");
        assert_eq!(result["applied"], false);
        let Operation::GenerateSound { request } = operation(
            "generate_sound",
            json!({"engine":"earshot","sound":"thunder","duration_ms":1644,"seed":94}),
        )
        .unwrap() else {
            panic!("author operation")
        };
        if std::env::var_os("REMOTIF_EARSHOT_PYTHON").is_some() {
            let result = super::super::sound_authoring::generate(&request).unwrap();
            assert_eq!(result["kind"], "file");
            assert_eq!(result["models_used"], false);
            assert_eq!(result["applied"], false);
            assert!(
                crate::render_tools::staging_dir()
                    .join(result["file"].as_str().unwrap())
                    .is_file()
            );
        } else {
            assert!(
                super::super::sound_authoring::generate(&request)
                    .unwrap_err()
                    .contains("optional")
            );
        }
    }
    #[test]
    fn sound_undo_preserves_the_current_design_with_existing_visual_history() {
        use crate::design_fake;
        let _serial = crate::design_fake::test_lock();
        let root = std::env::temp_dir().join(format!(
            "remotif-audio-history-{}-{}",
            std::process::id(),
            crate::agent_inbox::now()
        ));
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                crate::design_fake::deactivate();
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        std::fs::create_dir_all(&root).unwrap();
        let _cleanup = Cleanup(root.clone());
        let (mut doc, widget) = crate::design_home::BUILT_IN
            .iter()
            .find_map(|(_, text)| {
                let doc: Value = serde_json::from_str(text).ok()?;
                let id = doc["surfaces"]["home"]["widgets"]
                    .as_array()?
                    .iter()
                    .find(|w| w["type"] == "weather")?["id"]
                    .as_str()?
                    .to_string();
                Some((doc, id))
            })
            .unwrap();
        design_fake::activate(19);
        let mut tv = crate::design_home::Tv::new(
            design_fake::DesignTransport::new(),
            "sound-history-test",
            root.join("tmp"),
        );
        let backup = root.join("backup.json");
        for step in 0..2 {
            if step == 1 {
                doc["surfaces"]["home"]["widgets"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"id":"retained-overlay","type":"canvas","props":{"draw":[]}}));
            }
            let plan = crate::design_home::preview_with(
                &mut tv,
                &backup,
                "Test TV".into(),
                crate::design_home::Change::Apply(doc.to_string()),
            )
            .unwrap();
            crate::design_home::execute_with(&mut tv, &backup, &plan).unwrap();
        }
        let exact_before = design_fake::design();
        let dream_before = design_fake::dream();
        super::super::sound_authoring::assign(
            &mut doc,
            &widget,
            "open",
            Some(json!({"wave":"noise","ms":1400,"bright":0.1})),
        )
        .unwrap();
        let plan = crate::design_home::preview_with(
            &mut tv,
            &backup,
            "Test TV".into(),
            crate::design_home::Change::Apply(doc.to_string()),
        )
        .unwrap();
        crate::design_home::execute_with(&mut tv, &backup, &plan).unwrap();
        let undo = crate::design_home::preview_with(
            &mut tv,
            &backup,
            "Test TV".into(),
            crate::design_home::Change::Undo,
        )
        .unwrap();
        assert_eq!(
            undo.after.design, exact_before,
            "sound Undo must preserve prior visual edits instead of returning to the first historical baseline"
        );
        crate::design_home::execute_with(&mut tv, &backup, &undo).unwrap();
        assert_eq!(design_fake::design(), exact_before);
        assert_eq!(design_fake::dream(), dream_before);
    }
}
