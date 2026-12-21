//! Agent tools for rendering workflows: what the TV's shader layer reports, a screenshot of what
//! is actually on screen, and looping video staged into the launcher's own media folder.
//!
//! None of these change a TV setting or the Home. Staged media is inert until a design names it
//! (`shader: {name: "video", video: "<id>"}`) and the person confirms that design.
#[path = "sound_authoring.rs"]
pub(crate) mod sound_authoring;
#[path = "sound_review.rs"]
pub(crate) mod sound_review;

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use remotif_live::media;

use crate::{native, tv_controls};

/// The launcher's app-specific external files folder, writable through adb.
const TV_FILES: &str = "/sdcard/Android/data/dev.remotif.launcher/files";
const MAX_FILE: u64 = 512 * 1024 * 1024;
const MAX_TOTAL: u64 = 1024 * 1024 * 1024;
const KEEP_CAPTURES: usize = 20;

/// Where an agent puts rendered files for `stage_media`; the only local folder these tools read.
pub(crate) fn staging_dir() -> PathBuf {
    native::data().join("media-staging")
}

fn tv_media() -> String {
    format!("{TV_FILES}/media")
}

fn adb(device: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    tv_controls::adb_raw(device, args)
}

fn adb_text(device: &str, args: &[&str]) -> Result<String, String> {
    adb(device, args).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Short UI sounds a design's `sounds` names: at most this many bytes and seconds.
const MAX_SOUND_FILE: u64 = 512 * 1024;
const MAX_SOUND_SECONDS: f64 = 3.0;

/// True for a staged sound (.wav, .ogg, .mp3), false for a video (.mp4).
fn is_sound(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| tvadb::design::SOUND_EXTENSIONS.contains(&ext))
}

/// A media id is its file stem: lowercase letters, digits, dot, dash, underscore; the launcher
/// accepts exactly this set. Videos end .mp4; sounds .wav, .ogg or .mp3.
pub(crate) fn media_id(name: &str) -> Result<&str, String> {
    let stem = name
        .strip_suffix(".mp4")
        .or_else(|| ["wav", "ogg", "mp3"].iter().find_map(|ext| name.strip_suffix(&format!(".{ext}") as &str)))
        .ok_or("Media files end in .mp4 (looping video) or .wav, .ogg, .mp3 (UI sounds).")?;
    let ok = !stem.is_empty()
        && stem.len() <= 64
        && stem.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && stem
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b));
    if ok {
        Ok(stem)
    } else {
        Err("Name the file with 1-64 lowercase letters, digits, dot, dash or underscore, e.g. nebula-loop.mp4 or chime-1.wav.".into())
    }
}

/// `(total, free)` bytes of the TV's user storage, from `df -k`.
pub(crate) fn storage(device: &str) -> Option<(u64, u64)> {
    let text = adb_text(device, &["shell", "df", "-k", "/sdcard"]).ok()?;
    media::parse_df(&text)
}

fn media_on_tv(device: &str) -> Vec<(String, u64)> {
    let listing = adb_text(device, &["shell", "ls", "-l", &tv_media()]).unwrap_or_default();
    media::parse_ls(&listing)
}

/// `read_shader_diagnostics`: the shader layer's own status file plus its recent log lines.
pub(crate) fn diagnostics(device: &str) -> Result<Value, String> {
    let path = format!("{TV_FILES}/diagnostics/shader.json");
    let status = adb_text(device, &["shell", "cat", &path])
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(text.trim()).ok());
    let widgets = adb_text(device, &["shell", "cat", &format!("{TV_FILES}/diagnostics/widgets.json")])
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(text.trim()).ok());
    let log = adb_text(
        device,
        &["logcat", "-d", "ShaderGL:V", "ShaderBackdrop:V", "AtmosVideo:V", "*:S"],
    )
    .unwrap_or_default();
    let lines: Vec<&str> = log.lines().rev().take(60).collect();
    let log: Vec<&str> = lines.into_iter().rev().collect();
    Ok(json!({
        "status": status,
        "widgets": widgets,
        "log": log,
        "how_to_read": "status.ok false means the layer failed and the design's declared gradient is showing; status.error is the driver's message with the author's own line numbers. status.fps/avgMs/p95Ms are measured on the TV; renderSize and tier show the adaptive governor lowering the render size when frames run long. For video, status.video is the media id and videoPlaying its decoder state. status is null when no shader layer has run since the launcher started. widgets holds each canvas widget by id: ok, errors (with the field path, like draw[3].rect.w), the op count and every data source's last fetch (ok, error, url, at); it is null when no canvas widget has run.",
    }))
}

/// `preview_sound`: one UI sound played by the launcher's SoundPreviewReceiver; changes nothing.
pub(crate) fn preview_sound(device: &str, event: Option<&str>, sound: Option<&Value>) -> Result<Value, String> {
    preview_sound_scoped(device,event,sound,None)
}

pub(crate) fn preview_sound_scoped(device: &str,event:Option<&str>,sound:Option<&Value>,widget:Option<&str>) -> Result<Value,String> {
    if widget.is_some() && crate::design_home::native_tv(device).launcher_version()? < tvadb::sounds::MIN_SCOPED_VERSION {
        return Err("Widget sound previews require launcher 19+. Nothing was played.".into());
    }
    let component = format!("{}/com.gathin.tvhome.design.SoundPreviewReceiver", tvadb::LAUNCHER);
    let hex: Option<String> = sound.map(|s| s.to_string().bytes().map(|b| format!("{b:02x}")).collect());
    let widget_hex=widget.map(|id|id.as_bytes().iter().map(|b|format!("{b:02x}")).collect::<String>());
    let mut args = vec!["shell", "am", "broadcast", "-n", &component];
    if let Some(hex)=&widget_hex {args.extend(["--es","widgetHex",hex]);}
    if let Some(event) = event {
        args.extend(["--es", "event", event]);
    }
    if let Some(hex) = &hex {
        args.extend(["--es", "recipe", hex.as_str()]);
    }
    adb_text(device, &["logcat", "-c"]).ok();
    let sent = adb_text(device, &args)?;
    if !sent.contains("Broadcast completed") {
        return Err("The launcher did not take the sound preview; install the current Remotif Home.".into());
    }
    std::thread::sleep(std::time::Duration::from_millis(900));
    let log = adb_text(device, &["logcat", "-d", "RemotifSound:V", "*:S"]).unwrap_or_default();
    let lines: Vec<&str> = log.lines().filter(|l| l.contains("RemotifSound")).collect();
    Ok(json!({
        "played": lines.iter().any(|l| l.contains("preview") && !l.contains("stream=0") && !l.contains("nothing")),
        "log": lines,
        "how_to_read": "stream>0 means it played; (TV muted) means the TV's mute or system volume silenced it. Put the sound in a design with preview_edit_design on /sounds/events/<event>.",
    }))
}

/// `capture_screen`: the TV's actual screen as a PNG in Remotif's captures folder.
pub(crate) fn capture(device: &str) -> Result<Value, String> {
    let bytes = adb(device, &["exec-out", "screencap", "-p"])?;
    if !bytes.starts_with(b"\x89PNG") {
        return Err("The TV did not return a screenshot.".into());
    }
    let image = image::load_from_memory(&bytes).map_err(|e| format!("The screenshot was unreadable: {e}"))?;
    let dir = tv_controls::captures_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let path = dir.join(format!("agent-{millis}.png"));
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    prune(&dir);
    Ok(json!({
        "path": path.display().to_string(),
        "bytes": bytes.len(),
        "width": image.width(),
        "height": image.height(),
        "note": "A PNG of what is on the TV right now. Open the file with an image-capable file reader to look at it; it shows the real result, including the native widgets over the shader or video.",
    }))
}

fn prune(dir: &Path) {
    let mut shots: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("agent-"))
        .collect();
    shots.sort_by_key(|e| e.file_name());
    while shots.len() > KEEP_CAPTURES {
        let _ = std::fs::remove_file(shots.remove(0).path());
    }
}

const PROFILE: &str = "H.264 High profile level 4.1, yuv420p, silent, 1920x1080 at 30 or 60 fps, a keyframe every two seconds, a seamless loop. tools/render-kit/bake-shader.mjs and tools/render-kit/tv-encode.mjs produce exactly this.";

/// `list_media`: what is staged on the TV, and where an agent writes files to stage.
pub(crate) fn list(device: &str) -> Result<Value, String> {
    let dir = staging_dir();
    let _ = std::fs::create_dir_all(&dir);
    let files = media_on_tv(device);
    let total: u64 = files.iter().map(|(_, b)| b).sum();
    let space = storage(device).map(|(t, f)| json!({
        "total_bytes": t, "free_bytes": f, "reserve_bytes": media::reserve(t),
        "room_for_media_bytes": f.saturating_sub(media::reserve(t)),
        "note": "stage_media refuses to leave less than reserve_bytes free: Android refuses updates and slows down below that",
    }));
    Ok(json!({
        "storage": space,
        "staging_dir": dir.display().to_string(),
        "media": files.iter().map(|(name, bytes)| json!({
            "id": name.trim_end_matches(".mp4"),
            "file": name,
            "kind": if is_sound(name) { "sound" } else { "video" },
            "bytes": bytes,
        })).collect::<Vec<_>>(),
        "total_bytes": total,
        "limits": {"file_bytes": MAX_FILE, "total_bytes": MAX_TOTAL, "sound_bytes": MAX_SOUND_FILE, "sound_seconds": MAX_SOUND_SECONDS, "also": "the TV must keep its reserve of free space (see storage)"},
        "sounds": "Short UI sounds: .wav (PCM or float, mono/stereo, 8-48 kHz), .ogg or .mp3, at most 512 KiB and 3 s. Stage them the same way, audition with preview_sound {sound:{file}}, and name them in a design's sounds.events.<event>.file (reference.sounds).",
        "profile": PROFILE,
        "use": "Write the rendered .mp4 into staging_dir, call stage_media with its file name, then reference it from a design as shader {\"name\":\"video\",\"video\":\"<id>\"}, or add \"video\":\"<id>\" to a custom shader to sample it as videoAt(uv). Verify with read_shader_diagnostics and capture_screen.",
    }))
}

struct Probe {
    value: Value,
    warnings: Vec<String>,
}

fn probe(path: &Path) -> Option<Probe> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_streams", "-show_format", "-of", "json"])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let streams = v["streams"].as_array()?;
    let video = streams.iter().find(|s| s["codec_type"] == "video")?;
    let audio = streams.iter().any(|s| s["codec_type"] == "audio");
    let (w, h) = (video["width"].as_u64().unwrap_or(0), video["height"].as_u64().unwrap_or(0));
    let fps = {
        let r = video["r_frame_rate"].as_str().unwrap_or("0/1");
        let (n, d) = r.split_once('/').unwrap_or((r, "1"));
        n.parse::<f64>().unwrap_or(0.0) / d.parse::<f64>().unwrap_or(1.0).max(1.0)
    };
    let seconds = v["format"]["duration"].as_str().and_then(|d| d.parse::<f64>().ok()).unwrap_or(0.0);
    let codec = video["codec_name"].as_str().unwrap_or("?");
    let mut warnings = Vec::new();
    if codec != "h264" {
        warnings.push(format!("{codec} is not H.264; only H.264 is verified on TVs. Check read_shader_diagnostics after applying."));
    }
    if w > 1920 || h > 1080 {
        warnings.push(format!("{w}x{h} exceeds 1080p; many TV decoders stop at 1080p. Re-encode with tv-encode.mjs if playback fails."));
    }
    if fps > 60.5 {
        warnings.push(format!("{fps:.0} fps exceeds 60."));
    }
    if audio {
        warnings.push("The file has an audio track; the layer is muted, so it only costs bytes.".into());
    }
    if video["pix_fmt"].as_str().is_some_and(|p| p != "yuv420p") {
        warnings.push("pix_fmt is not yuv420p; some decoders refuse it.".into());
    }
    if seconds < 1.0 {
        warnings.push("Shorter than one second; a loop this short may stutter at the seam.".into());
    }
    Some(Probe {
        value: json!({"codec": codec, "profile": video["profile"], "width": w, "height": h,
            "fps": (fps * 100.0).round() / 100.0, "seconds": (seconds * 100.0).round() / 100.0,
            "pix_fmt": video["pix_fmt"], "audio": audio}),
        warnings,
    })
}

/// Seconds of a PCM or float WAV, or why it is not one SoundPool plays.
fn wav_seconds(bytes: &[u8]) -> Result<f64, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a RIFF/WAVE file".into());
    }
    let (mut rate, mut channels, mut bits, mut format, mut data) = (0u32, 0u16, 0u16, 0u16, None);
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let body = at + 8;
        if id == b"fmt " && body + 16 <= bytes.len() {
            format = u16::from_le_bytes([bytes[body], bytes[body + 1]]);
            channels = u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]);
            rate = u32::from_le_bytes(bytes[body + 4..body + 8].try_into().unwrap());
            bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
        } else if id == b"data" {
            data = Some(size.min(bytes.len().saturating_sub(body)));
        }
        at = body + size + (size & 1);
    }
    let data = data.ok_or("no data chunk")?;
    if !(format == 1 || format == 3 || format == 0xFFFE) {
        return Err(format!("WAV format {format} is not PCM or float"));
    }
    if !(1..=2).contains(&channels) || !(8000..=48000).contains(&rate) || ![8, 16, 24, 32].contains(&bits) {
        return Err(format!("{channels} channels at {rate} Hz, {bits}-bit; use mono or stereo, 8-48 kHz, 16-bit"));
    }
    Ok(data as f64 / (rate as f64 * channels as f64 * (bits as f64 / 8.0)))
}

/// Checks a sound's container and length; returns (seconds if known, notes).
fn check_sound(name: &str, bytes: &[u8], probe_path: &Path) -> Result<(Option<f64>, Vec<String>), String> {
    let mut notes = Vec::new();
    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    let header_ok = match ext {
        "wav" => true,
        "ogg" => bytes.starts_with(b"OggS"),
        _ => bytes.starts_with(b"ID3") || (bytes.len() > 1 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0),
    };
    if !header_ok {
        return Err(format!("{name} is not a {} file (its header does not match).", ext.to_uppercase()));
    }
    let seconds = if ext == "wav" {
        Some(wav_seconds(bytes).map_err(|e| format!("{name}: {e}."))?)
    } else {
        let probed = Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1"])
            .arg(probe_path)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok());
        if probed.is_none() {
            notes.push("ffprobe is not installed on this computer, so the length was not checked; keep UI sounds under 3 s.".to_string());
        }
        probed
    };
    if let Some(sec) = seconds
        && sec > MAX_SOUND_SECONDS
    {
        return Err(format!("{name} is {sec:.2} s; UI sounds may be at most {MAX_SOUND_SECONDS} s."));
    }
    Ok((seconds, notes))
}

/// `stage_media`: copy one file from the staging folder into the launcher's media folder.
pub(crate) fn stage(device: &str, name: &str) -> Result<Value, String> {
    let id = media_id(name)?;
    let local = staging_dir().join(name);
    let meta = std::fs::metadata(&local).map_err(|_| {
        format!("{name} is not in {}. Write the rendered file there first (list_media shows the path).", staging_dir().display())
    })?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(format!("{name} is empty or not a regular file."));
    }
    let sound = is_sound(name);
    if sound && meta.len() > MAX_SOUND_FILE {
        return Err(format!("{name} is {} KiB; a UI sound may be at most {} KiB.", meta.len() >> 10, MAX_SOUND_FILE >> 10));
    }
    if meta.len() > MAX_FILE {
        return Err(format!("{name} is {} MiB; the limit is {} MiB per file.", meta.len() >> 20, MAX_FILE >> 20));
    }
    let mut sound_check = None;
    if sound {
        let bytes = std::fs::read(&local).map_err(|e| e.to_string())?;
        let seconds=sound_authoring::validate_import(name.rsplit_once('.').map(|(_,ext)|ext).unwrap_or(""),&bytes,&local)?;
        sound_check = Some((Some(seconds),Vec::<String>::new()));
    }
    let mut header = [0u8; 12];
    std::io::Read::read_exact(&mut std::fs::File::open(&local).map_err(|e| e.to_string())?, &mut header)
        .map_err(|_| "The file is too short to be an MP4.".to_string())?;
    if !sound && &header[4..8] != b"ftyp" {
        return Err(format!("{name} is not an MP4 (no ftyp box). Encode it with tools/render-kit/tv-encode.mjs."));
    }
    let existing = media_on_tv(device);
    let others: u64 = existing.iter().filter(|(n, _)| n != name).map(|(_, b)| b).sum();
    if others + meta.len() > MAX_TOTAL {
        return Err(format!("Staging this would pass the {} MiB media limit; delete_media something first.", MAX_TOTAL >> 20));
    }
    if let Some((tv_total, free)) = storage(device) {
        // Replacing a file frees its old bytes first.
        let replaced = existing.iter().find(|(n, _)| n == name).map_or(0, |(_, b)| *b);
        if let Some(error) = media::room_error(name, meta.len(), tv_total, free, replaced) {
            return Err(error);
        }
    }
    let probe = if sound { None } else { probe(&local) };
    adb(device, &["shell", "mkdir", "-p", &tv_media()])?;
    let remote = format!("{}/{name}", tv_media());
    let local_text = local.display().to_string();
    adb(device, &["push", &local_text, &remote])?;
    let stored = media_on_tv(device).into_iter().find(|(n, _)| n == name).map(|(_, b)| b);
    if stored != Some(meta.len()) {
        return Err(format!("The TV stored {stored:?} bytes for {name}, expected {}. Nothing is referenced yet; try again.", meta.len()));
    }
    if let Some((seconds, notes)) = sound_check {
        return Ok(json!({
            "file": name,
            "kind": "sound",
            "bytes": meta.len(),
            "seconds": seconds.map(|s| (s * 1000.0).round() / 1000.0),
            "on_tv": remote,
            "notes": notes,
            "next_step": format!("Hear it with preview_sound {{sound:{{file:\"{name}\"}}}}, then name it in a design with preview_edit_design {{path:\"/sounds/events/<event>\", set:{{file:\"{name}\", preset:\"<fallback>\"}}}} and apply_design."),
        }));
    }
    Ok(json!({
        "id": id,
        "file": name,
        "bytes": meta.len(),
        "on_tv": remote,
        "probe": probe.as_ref().map(|p| p.value.clone()),
        "probe_note": if probe.is_none() { Some("ffprobe is not installed on this computer, so the file was not inspected; check read_shader_diagnostics after applying.") } else { None },
        "warnings": probe.map(|p| p.warnings).unwrap_or_default(),
        "next_step": format!("Reference it with shader {{\"name\":\"video\",\"video\":\"{id}\"}} (or \"video\":\"{id}\" on a custom shader), preview_design, then apply_design."),
    }))
}

/// `delete_media`: remove one staged file from the TV (the local file is untouched).
pub(crate) fn delete(device: &str, name: &str) -> Result<Value, String> {
    media_id(name)?;
    let remote = format!("{}/{name}", tv_media());
    if !media_on_tv(device).iter().any(|(n, _)| n == name) {
        return Err(format!("{name} is not staged on the TV."));
    }
    adb(device, &["shell", "rm", &remote])?;
    let note = if is_sound(name) {
        "A design that still names this sound plays that event's synthesized fallback; preview_design warns about it."
    } else {
        "A design that still references this id shows its declared gradient instead; preview_design warns about it."
    };
    Ok(json!({"deleted": name, "note": note}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_ids_match_the_launcher_pattern() {
        assert_eq!(media_id("nebula-loop.mp4"), Ok("nebula-loop"));
        assert_eq!(media_id("a.b_c-1.mp4"), Ok("a.b_c-1"));
        for bad in ["Nebula.mp4", "x.mov", ".mp4", "-a.mp4", "a/b.mp4", "../x.mp4", "a b.mp4"] {
            assert!(media_id(bad).is_err(), "{bad}");
        }
        assert!(media_id(&format!("{}.mp4", "a".repeat(65))).is_err());
        assert_eq!(media_id("chime-1.wav"), Ok("chime-1"));
        assert!(media_id("chime.flac").is_err());
        assert!(is_sound("a.ogg") && !is_sound("a.mp4"));
    }

    #[test]
    fn checks_sound_files() {
        let wav = |rate: u32, channels: u16, frames: u32| {
            let data = frames * channels as u32 * 2;
            let mut b = Vec::new();
            b.extend(b"RIFF");
            b.extend((36 + data).to_le_bytes());
            b.extend(b"WAVEfmt ");
            b.extend(16u32.to_le_bytes());
            b.extend(1u16.to_le_bytes());
            b.extend(channels.to_le_bytes());
            b.extend(rate.to_le_bytes());
            b.extend((rate * channels as u32 * 2).to_le_bytes());
            b.extend((channels * 2).to_le_bytes());
            b.extend(16u16.to_le_bytes());
            b.extend(b"data");
            b.extend(data.to_le_bytes());
            b.resize(b.len() + data as usize, 0);
            b
        };
        assert!((wav_seconds(&wav(44100, 1, 22050)).unwrap() - 0.5).abs() < 1e-6);
        let p = Path::new("/nonexistent");
        assert!(check_sound("a.wav", &wav(44100, 1, 44100 * 4), p).unwrap_err().contains("at most 3 s"));
        assert!(check_sound("a.wav", &wav(96000, 1, 100), p).is_err());
        assert!(check_sound("a.wav", b"not a wav", p).is_err());
        assert!(check_sound("a.ogg", b"ID3....", p).is_err());
    }

    #[test]
    fn parses_ls_listings() {
        let text = "total 3980\n-rw-rw---- 1 u0_a248 sdcard_rw 4051462 2026-10-26 17:34 planet-loop.mp4\ndrwxrwx--x 2 u0_a248 sdcard_rw 4096 2026-10-26 17:34 sub\n";
        assert_eq!(media::parse_ls(text), vec![("planet-loop.mp4".to_string(), 4051462)]);
        assert!(media::parse_ls("ls: No such file or directory").is_empty());
    }
}
