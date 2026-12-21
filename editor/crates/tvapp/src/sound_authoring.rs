//! Inert authoring/import and lossless widget/action assignments. No device I/O here.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
const AUTHOR: &str = include_str!("../../../../tools/sound-authoring/author.py");
pub(crate) const THUNDER: &str =
    include_str!("../../../../tools/sound-authoring/remotif-thunder.json");

#[cfg(test)]
mod tests {
    use super::*;
    fn document() -> Value {
        json!({"surfaces":{"home":{"widgets":[{"id":"weather/a~b"},{"id":"news"}]}},"meta":{"name":"Example"}})
    }
    #[test]
    fn assignment_preserves_global_silence_and_undo_bytes() {
        let mut doc = document();
        let before = doc.clone();
        assign(
            &mut doc,
            "weather/a~b",
            "open",
            Some(json!({"wave":"noise","ms":1200})),
        )
        .unwrap();
        assert_eq!(doc["sounds"]["set"], "inherit");
        assert_eq!(doc["sounds"]["widgets"]["weather/a~b"]["open"]["ms"], 1200);
        assert!(doc["sounds"]["widgets"]["news"].is_null());
        let after = doc.clone();
        let mut editor = crate::designer_model::Editor::new(before.clone());
        editor.edit(None, |d| *d = after.clone());
        assert!(editor.undo());
        assert_eq!(editor.doc(), &before);
        assert!(editor.redo());
        assert_eq!(editor.doc(), &after);
    }
    #[test]
    fn inherit_removes_only_one_override_and_invalid_target_is_atomic() {
        let mut doc = document();
        doc["sounds"] = json!({"events":{"open":"chime"},"widgets":{"weather/a~b":{"open":"none","focus":"tick"}}});
        assign(&mut doc, "weather/a~b", "open", None).unwrap();
        assert_eq!(doc["sounds"]["events"]["open"], "chime");
        assert_eq!(doc["sounds"]["widgets"]["weather/a~b"]["focus"], "tick");
        let before = doc.clone();
        assert!(assign(&mut doc, "missing", "open", Some(json!("none"))).is_err());
        assert_eq!(doc, before);
        assert!(assign(&mut doc, "weather/a~b", "oops", Some(json!("none"))).is_err());
        assert_eq!(doc, before);
    }
    #[test]
    fn widget_identity_edits_preserve_scoped_sounds_and_undo() {
        let mut doc = document();
        assign(&mut doc, "weather/a~b", "open", Some(json!("thud"))).unwrap();
        let mut editor = crate::designer_model::Editor::new(doc.clone());
        editor.rename_widget("weather/a~b", "weather-new").unwrap();
        assert_eq!(
            editor.doc()["sounds"]["widgets"]["weather-new"]["open"],
            "thud"
        );
        assert!(editor.doc()["sounds"]["widgets"]["weather/a~b"].is_null());
        assert!(editor.undo());
        assert_eq!(editor.doc(), &doc);
        let duplicate = editor.duplicate("weather/a~b").unwrap();
        assert_eq!(
            editor.doc()["sounds"]["widgets"][&duplicate]["open"],
            "thud"
        );
        editor.delete("weather/a~b");
        assert!(editor.doc()["sounds"]["widgets"]["weather/a~b"].is_null());
    }

    fn wav(format: u16, bits: u16, frames: u32) -> Vec<u8> {
        let width = bits / 8;
        let data = frames * width as u32;
        let mut bytes = Vec::new();
        bytes.extend(b"RIFF");
        bytes.extend((36 + data).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(format.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(44100u32.to_le_bytes());
        bytes.extend((44100 * width as u32).to_le_bytes());
        bytes.extend(width.to_le_bytes());
        bytes.extend(bits.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(data.to_le_bytes());
        bytes.resize(44 + data as usize, 0);
        bytes
    }
    #[test]
    fn rejects_nonfinite_float_audio_and_inconsistent_frame_size() {
        let mut bad = wav(3, 32, 1);
        bad[44..48].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(validate_import("wav", &bad, Path::new("/unused")).is_err());
        let mut bad = wav(1, 16, 441);
        bad[32..34].copy_from_slice(&99u16.to_le_bytes());
        assert!(validate_import("wav", &bad, Path::new("/unused")).is_err());
    }
    #[test]
    fn imports_valid_audio_once_without_overwriting_existing_assets() {
        let base = std::env::temp_dir().join(format!(
            "remotif-sound-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&base).unwrap();
        let source = base.join("My Thunder.WAV");
        let target = base.join("staging");
        let bytes = wav(1, 16, 441);
        std::fs::write(&source, &bytes).unwrap();
        let first = import_into(&source, &target).unwrap();
        let second = import_into(&source, &target).unwrap();
        assert_eq!(first, second);
        let saved = target.join(first["file"].as_str().unwrap());
        assert_eq!(std::fs::read(&saved).unwrap(), bytes);
        std::fs::write(&saved, b"existing other data").unwrap();
        assert!(import_into(&source, &target).is_err());
        assert_eq!(std::fs::read(&saved).unwrap(), b"existing other data");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn import_rejects_paths_containers_and_oversize() {
        assert!(validate_import("wav", b"bad", Path::new("/nonexistent")).is_err());
        assert!(validate_import("exe", b"RIFF", Path::new("/nonexistent")).is_err());
        assert!(
            validate_import("wav", &vec![0; 512 * 1024 + 1], Path::new("/nonexistent")).is_err()
        );
    }
}

/// Only alters the draft. Existing design transactions retain the exact before document for Undo.
pub(crate) fn assign(
    doc: &mut Value,
    widget: &str,
    event: &str,
    sound: Option<Value>,
) -> Result<(), String> {
    if !tvadb::design::SOUND_EVENTS.contains(&event) {
        return Err("Unknown sound action.".into());
    }
    let exists = doc["surfaces"]["home"]["widgets"]
        .as_array()
        .is_some_and(|ws| ws.iter().any(|w| w["id"].as_str() == Some(widget)));
    if !exists {
        return Err("This widget is no longer in the Home draft.".into());
    }
    if !doc.is_object()
        || (!doc["sounds"].is_null() && !doc["sounds"].is_object())
        || (!doc["sounds"]["widgets"].is_null() && !doc["sounds"]["widgets"].is_object())
        || (!doc["sounds"]["widgets"][widget].is_null()
            && !doc["sounds"]["widgets"][widget].is_object())
    {
        return Err(
            "The draft contains an invalid sound scope; preserve it before editing.".into(),
        );
    }
    if let Some(value) = sound {
        if doc["sounds"].is_null() {
            doc["sounds"] = json!({"enabled":true,"set":"inherit"});
        }
        doc["sounds"]["widgets"][widget][event] = value;
    } else if let Some(scope) = doc["sounds"]["widgets"][widget].as_object_mut() {
        scope.remove(event);
    }
    Ok(())
}

pub(super) fn validate_import(ext: &str, bytes: &[u8], path: &Path) -> Result<f64, String> {
    if !["wav", "ogg", "mp3"].contains(&ext) || bytes.is_empty() || bytes.len() > 512 * 1024 {
        return Err("Choose a WAV, OGG or MP3 sound under 512 KiB.".into());
    }
    if ext == "wav" {
        if bytes.len() < 44
            || &bytes[..4] != b"RIFF"
            || &bytes[8..12] != b"WAVE"
            || u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize + 8 != bytes.len()
        {
            return Err("The WAV is incomplete or its container size is invalid.".into());
        }
        let mut at = 12;
        let mut data = false;
        let mut fmt = false;
        let mut frame = 0usize;
        let mut floating = false;
        let mut payload = &bytes[0..0];
        while at + 8 <= bytes.len() {
            let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
            let end = at
                .checked_add(8)
                .and_then(|n| n.checked_add(size))
                .ok_or("Invalid WAV chunk size.")?;
            if end > bytes.len() {
                return Err("The WAV has a truncated chunk.".into());
            }
            if &bytes[at..at + 4] == b"fmt " {
                if size < 16 {
                    return Err("Invalid WAV format chunk.".into());
                }
                let format = u16::from_le_bytes(bytes[at + 8..at + 10].try_into().unwrap());
                if ![1, 3].contains(&format) || fmt {
                    return Err("Export the sound as PCM16 or standard float WAV.".into());
                }
                let channels =
                    u16::from_le_bytes(bytes[at + 10..at + 12].try_into().unwrap()) as usize;
                let rate = u32::from_le_bytes(bytes[at + 12..at + 16].try_into().unwrap()) as usize;
                let byte_rate =
                    u32::from_le_bytes(bytes[at + 16..at + 20].try_into().unwrap()) as usize;
                let align =
                    u16::from_le_bytes(bytes[at + 20..at + 22].try_into().unwrap()) as usize;
                let bits = u16::from_le_bytes(bytes[at + 22..at + 24].try_into().unwrap()) as usize;
                if !(1..=2).contains(&channels)
                    || !(8000..=48000).contains(&rate)
                    || ![8, 16, 24, 32].contains(&bits)
                    || (format == 3 && bits != 32)
                    || align != channels * (bits / 8)
                    || byte_rate != rate * align
                {
                    return Err("The WAV frame metadata is inconsistent.".into());
                }
                frame = align;
                floating = format == 3;
                fmt = true;
            }
            if &bytes[at..at + 4] == b"data" {
                if size == 0 || data {
                    return Err("The WAV needs one nonempty audio data chunk.".into());
                }
                data = true;
                payload = &bytes[at + 8..end];
            }
            at = end + (size & 1);
        }
        if !fmt || !data || at != bytes.len() || payload.len() % frame != 0 {
            return Err("Invalid WAV chunks.".into());
        }
        if floating
            && payload
                .chunks_exact(4)
                .any(|v| !f32::from_le_bytes(v.try_into().unwrap()).is_finite())
        {
            return Err("The sound contains nonfinite audio samples.".into());
        }
    } else {
        let probe = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file,pipe",
                "-show_streams",
                "-show_format",
                "-of",
                "json",
            ])
            .arg(path)
            .output()
            .map_err(|_| {
                "Install ffprobe to validate compressed sound files, or choose PCM16 WAV."
                    .to_string()
            })?;
        if !probe.status.success() {
            return Err("The compressed sound could not be decoded.".into());
        }
        let value: Value =
            serde_json::from_slice(&probe.stdout).map_err(|_| "Invalid sound metadata.")?;
        let streams = value["streams"].as_array().ok_or("No audio stream.")?;
        if streams.len() != 1
            || streams[0]["codec_type"] != "audio"
            || !streams[0]["channels"]
                .as_u64()
                .is_some_and(|n| (1..=2).contains(&n))
            || !streams[0]["sample_rate"]
                .as_str()
                .and_then(|s| s.parse::<u32>().ok())
                .is_some_and(|r| (8000..=48000).contains(&r))
        {
            return Err("Choose one mono/stereo audio stream at 8–48 kHz, without video.".into());
        }
    }
    let (seconds, _) = super::check_sound(&format!("sound.{ext}"), bytes, path)?;
    let seconds = seconds
        .ok_or("The sound duration could not be checked; choose PCM16 WAV or install ffprobe.")?;
    if !seconds.is_finite() || seconds <= 0. || seconds > 3. {
        return Err("Sounds must contain audio and be at most 3 seconds.".into());
    }
    Ok(seconds)
}

/// Native file-picker entry point only. Do not expose an arbitrary-path MCP operation.
pub(crate) fn import_selected(path: &Path) -> Result<Value, String> {
    import_into(path, &super::staging_dir())
}
fn import_into(path: &Path, directory: &Path) -> Result<Value, String> {
    let ext = path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let file =
        std::fs::File::open(path).map_err(|e| format!("Could not open the selected sound: {e}"))?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file()
        || meta.len() == 0
        || meta.len() > 512 * 1024
        || !["wav", "ogg", "mp3"].contains(&ext.as_str())
    {
        return Err("Choose a WAV, OGG or MP3 sound under 512 KiB.".into());
    }
    let mut bytes = Vec::new();
    file.take(512 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 512 * 1024 {
        return Err("The selected file grew beyond 512 KiB.".into());
    }
    std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let name = format!("custom-{}.{ext}", &hash[..24]);
    let destination = directory.join(&name);
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = directory.join(format!(".import-{}-{nonce}.{ext}", std::process::id()));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        file.write_all(&bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        let seconds = validate_import(&ext, &bytes, &temp)?;
        match std::fs::hard_link(&temp, &destination) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if {
                    let meta =
                        std::fs::symlink_metadata(&destination).map_err(|e| e.to_string())?;
                    meta.file_type().is_symlink() || meta.len() != bytes.len() as u64
                } || std::fs::read(&destination).map_err(|e| e.to_string())? != bytes
                {
                    return Err(
                        "The staging name contains different content; nothing was overwritten."
                            .into(),
                    );
                }
            }
            Err(e) => return Err(e.to_string()),
        }
        Ok(
            json!({"file":name,"recipe":{"file":name,"gain":1.0},"bytes":bytes.len(),"seconds":seconds,"sha256":hash,"applied":false,"license":"User-selected import; confirm rights before redistribution."}),
        )
    })();
    let _ = std::fs::remove_file(temp);
    result
}

/// Native picker only: an agent request cannot supply or change an executable path.
pub(crate) fn configure_python(path: &Path) -> Result<(), String> {
    if !path.is_absolute()
        || !path.is_file()
        || !path
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.to_ascii_lowercase().starts_with("python"))
    {
        return Err(
            "Choose the Python executable in an installed Earshot 0.4.0 procedural environment."
                .into(),
        );
    }
    let text = serde_json::to_string(
        &json!({"python":path.to_str().ok_or("Choose a UTF-8 executable path.")?}),
    )
    .map_err(|e| e.to_string())?;
    crate::designer_model::write_atomic(&crate::native::data().join("sound-authoring.json"), &text)
}
fn configured_python() -> Option<PathBuf> {
    std::env::var_os("REMOTIF_EARSHOT_PYTHON")
        .map(PathBuf::from)
        .or_else(|| {
            let path = crate::native::data().join("sound-authoring.json");
            if std::fs::metadata(&path).ok()?.len() > 4096 {
                return None;
            }
            let value: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
            value["python"].as_str().map(PathBuf::from)
        })
        .filter(|p| p.is_absolute() && p.is_file())
}

/// Optional, explicitly configured local Python environment; no installer or temporary path defaults.
pub(crate) fn generate(request: &Value) -> Result<Value, String> {
    let text = request.to_string();
    if text.len() > 8192 {
        return Err("Sound request exceeds 8192 bytes.".into());
    }
    let python: PathBuf = if request["engine"] == "earshot" {
        configured_python().ok_or("Earshot is optional. Use Configure Earshot in the widget Sounds controls to select an installed 0.4.0 procedural environment. Remotif never installs packages or models.")?
    } else {
        PathBuf::from("python3")
    };
    let directory = super::staging_dir();
    let mut child = Command::new(python)
        .args(["-c", AUTHOR, "--staging-dir"])
        .arg(&directory)
        .env("EARSHOT_OFFLINE", "1")
        .env("HF_HUB_OFFLINE", "1")
        .env("TRANSFORMERS_OFFLINE", "1")
        .env("EARSHOT_HOME", directory.join("earshot-cache"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start offline authoring: {e}"))?;
    if let Err(e) = child
        .stdin
        .take()
        .ok_or("No authoring input.")?
        .write_all(text.as_bytes())
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(e.to_string());
    }
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < Duration::from_secs(20) => {
                std::thread::sleep(Duration::from_millis(25))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Offline authoring did not finish within 20 seconds.".into());
            }
        }
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if output.stdout.len() > 64 * 1024 {
        return Err("Authoring returned too much metadata.".into());
    }
    let result: Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| "The optional authoring environment did not return a sound result.")?;
    if !output.status.success() {
        return Err(result["error"]
            .as_str()
            .unwrap_or("Offline sound authoring failed.")
            .to_string());
    }
    if let Some(name) = result["file"].as_str() {
        super::media_id(name)?;
        let path = directory.join(name);
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        validate_import("wav", &bytes, &path)?;
    }
    Ok(result)
}
