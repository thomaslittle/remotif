//! Bounded procedural authoring and widget/action contract. No I/O or model authority.
use serde_json::Value;
pub const MIN_SCOPED_VERSION: u64 = 19;
pub fn widget_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && !id.chars().any(char::is_control)
}
pub fn validate_recipe(v: &Value, allow_file: bool) -> Result<(), String> {
    recipe(v, allow_file, false)
}
fn recipe(v: &Value, allow_file: bool, layer: bool) -> Result<(), String> {
    if let Some(name) = v.as_str() {
        return if !layer && (name == "none" || crate::design::SOUND_PRESETS.contains(&name)) {
            Ok(())
        } else {
            Err("Unknown sound preset.".into())
        };
    }
    if v.is_null() && !layer && allow_file {
        return Ok(());
    }
    let o = v
        .as_object()
        .ok_or("Use a preset, silence or a sound recipe.")?;
    if v.to_string().len() > 4000 {
        return Err("Sound recipe exceeds 4000 bytes.".into());
    }
    for (k, value) in o {
        let bounds = match k.as_str() {
            "pitch" | "pitchEnd" => Some((30., 12000.)),
            "ms" => Some((4., 1500.)),
            "attackMs" => Some((0., 1350.)),
            "gain" | "bright" | "brightEnd" => Some((0., 1.)),
            "echo" => Some((0., 0.8)),
            "grains" => Some((1., 40.)),
            _ => None,
        };
        if let Some((lo, hi)) = bounds {
            if !value
                .as_f64()
                .is_some_and(|x| x.is_finite() && x >= lo && x <= hi)
            {
                return Err(format!("{k} is outside {lo}–{hi}."));
            }
            continue;
        }
        match k.as_str() {
            "preset" => {
                if !value
                    .as_str()
                    .is_some_and(|s| s == "none" || crate::design::SOUND_PRESETS.contains(&s))
                {
                    return Err("Unknown preset.".into());
                }
            }
            "wave" => {
                if !value
                    .as_str()
                    .is_some_and(|s| ["sine", "triangle", "square", "noise", "glass"].contains(&s))
                {
                    return Err("Unknown wave.".into());
                }
            }
            "file" if allow_file && !layer => {
                if !value.as_str().is_some_and(crate::design::sound_file_ok) {
                    return Err("Use a staged sound filename, never a path.".into());
                }
            }
            "layers" if !layer => {
                let layers = value
                    .as_array()
                    .filter(|a| a.len() <= 6)
                    .ok_or("Use at most six layers.")?;
                for v in layers {
                    recipe(v, false, true)?;
                }
            }
            _ => return Err(format!("Unsupported sound field {k}.")),
        }
    }
    Ok(())
}
pub fn validate_author(v: &Value) -> Result<(), String> {
    let o = v.as_object().ok_or("Pass an authoring object.")?;
    if v.to_string().len() > 8192 {
        return Err("Authoring request exceeds 8192 bytes.".into());
    }
    match v["engine"].as_str() {
        Some("remotif") => {
            if o.keys()
                .any(|k| !["engine", "recipe"].contains(&k.as_str()))
            {
                return Err("Remotif accepts engine and recipe only.".into());
            }
            validate_recipe(&v["recipe"], false)
        }
        Some("earshot") => {
            if o.keys()
                .any(|k| !["engine", "sound", "duration_ms", "seed"].contains(&k.as_str()))
            {
                return Err("Earshot accepts sound, duration_ms and seed only.".into());
            }
            let sid = v["sound"].as_str().ok_or("Choose a procedural sound.")?;
            let bank = sid.split_once('/').is_some_and(|(a, b)| {
                !a.is_empty()
                    && !b.is_empty()
                    && a.bytes()
                        .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == b'_')
                    && b.bytes()
                        .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || b"_-".contains(&x))
            });
            if !["thunder", "focus", "select", "open"].contains(&sid) && !bank {
                return Err("Choose thunder, focus, select, open or a shipped bank id.".into());
            }
            if let Some(ms) = o.get("duration_ms") {
                let low = if sid == "thunder" { 160. } else { 40. };
                if !ms.as_f64().is_some_and(|x| x >= low && x <= 2800.) {
                    return Err("Sound duration is outside the supported short-cue range.".into());
                }
            }
            if o.get("seed")
                .is_some_and(|n| !n.as_u64().is_some_and(|x| x <= u32::MAX as u64))
            {
                return Err("Seed must be an unsigned 32-bit integer.".into());
            }
            Ok(())
        }
        _ => Err("engine must be remotif or earshot.".into()),
    }
}
pub fn scoped(document: &Value) -> bool {
    document["sounds"]["widgets"]
        .as_object()
        .is_some_and(|o| !o.is_empty())
        || document["sounds"]["set"] == "inherit"
}
pub fn validate_bindings(doc: &Value) -> Result<(), String> {
    let Some(scopes) = doc["sounds"].get("widgets") else {
        return Ok(());
    };
    let scopes = scopes
        .as_object()
        .ok_or("sounds.widgets must map widget ids to event maps.")?;
    let widgets = doc["surfaces"]["home"]["widgets"].as_array();
    for (id, scope) in scopes {
        if !widget_id(id)
            || !widgets.is_some_and(|ws| ws.iter().any(|w| w["id"].as_str() == Some(id)))
        {
            return Err(format!("Unknown Home widget in sounds.widgets: {id}."));
        }
        for (event, sound) in scope
            .as_object()
            .ok_or("Each widget sound scope is an event map.")?
        {
            if !crate::design::SOUND_EVENTS.contains(&event.as_str()) {
                return Err(format!("Unknown sound action {event}."));
            }
            validate_recipe(sound, true)?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn scoped_assets_are_discovered_and_unknown_widgets_are_rejected() {
        let doc = json!({"surfaces":{"home":{"widgets":[{"id":"weather"}]}},"sounds":{"widgets":{"weather":{"open":{"file":"thunder.wav"}}}}});
        assert_eq!(
            crate::design::sound_files(&doc),
            vec![("widgets.weather.open".into(), "thunder.wav".into())]
        );
        assert!(validate_bindings(&doc).is_ok());
        let mut bad = doc.clone();
        bad["sounds"]["widgets"]["missing"] = json!({"open":"tick"});
        assert!(validate_bindings(&bad).is_err());
        assert!(scoped(&doc));
    }
    #[test]
    fn sound_changes_remain_outside_visual_scope() {
        let before = json!({"schemaVersion":1,"surfaces":{"home":{"widgets":[{"id":"weather","type":"weather"}]}}});
        let mut after = before.clone();
        after["sounds"] = json!({"widgets":{"weather":{"open":"thud"}}});
        assert!(crate::visual_policy::assess(&before, &after).is_err());
    }
}

/// Human-readable exact binding differences for the native Apply review.
pub fn changes(before: &Value, after: &Value) -> Vec<String> {
    use std::collections::BTreeSet;
    fn describe(v: Option<&Value>) -> String {
        match v {
            None => "inherited".into(),
            Some(Value::Null) => "silent".into(),
            Some(Value::String(s)) => s.clone(),
            Some(v) => {
                if let Some(f) = v["file"].as_str() {
                    format!("file {f}")
                } else if let Some(p) = v["preset"].as_str() {
                    format!("{p} recipe")
                } else {
                    format!(
                        "{} recipe ({} ms)",
                        v["wave"].as_str().unwrap_or("sine"),
                        v["ms"].as_f64().unwrap_or(60.)
                    )
                }
            }
        }
    }
    let mut out = Vec::new();
    for key in ["enabled", "set", "volume"] {
        if before["sounds"][key] != after["sounds"][key] {
            out.push(format!(
                "Sound {key}: {} → {}",
                before["sounds"][key], after["sounds"][key]
            ));
        }
    }
    for event in crate::design::SOUND_EVENTS {
        let b = before["sounds"]["events"].get(event);
        let a = after["sounds"]["events"].get(event);
        if b != a {
            out.push(format!(
                "All widgets / {event}: {} → {}",
                describe(b),
                describe(a)
            ));
        }
    }
    let ids: BTreeSet<&str> = [before, after]
        .into_iter()
        .flat_map(|doc| {
            doc["sounds"]["widgets"]
                .as_object()
                .into_iter()
                .flat_map(|o| o.keys().map(String::as_str))
        })
        .collect();
    for id in ids {
        for event in crate::design::SOUND_EVENTS {
            let b = before["sounds"]["widgets"][id].get(event);
            let a = after["sounds"]["widgets"][id].get(event);
            if b != a {
                out.push(format!("{id} / {event}: {} → {}", describe(b), describe(a)));
            }
        }
    }
    out
}
