//! Opt-in proof of authoritative Android rendering for the GPUI Designer.
//!
//! This talks only to the debug-only `DesignRenderReceiver` on the selected TV. It pushes a
//! draft, requests a private VirtualDisplay/Presentation render, and pulls a lossless PNG plus a
//! revision sidecar. It never writes `remotif_design`, changes HOME, opens another app, or takes
//! over the physical display. A frame is authoritative only when its desktop revision matches the
//! current document; shader composition is reported by the sidecar, never assumed.
use crate::native;
use serde_json::Value;
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tvadb::Transport;

pub const ACTION: &str = "com.gathin.tvhome.design.RENDER_PROBE";
const RECEIVER: &str =
    "dev.remotif.launcher/com.gathin.tvhome.design.DesignRenderReceiver";
const REMOTE_DIR: &str = "/sdcard/Android/data/dev.remotif.launcher/files/render-proof";
const MAX_PNG: usize = 32 * 1024 * 1024;
const MAX_SIDECAR: usize = 64 * 1024;

#[derive(Clone)]
pub struct Frame {
    pub image: Arc<gpui::Image>,
    pub revision: String,
    pub captured_at: u64,
    pub width: u32,
    pub height: u32,
    pub render_ms: u64,
    pub shader_ok: bool,
    pub limitations: String,
}

#[derive(Default)]
pub struct State {
    /// The proof is explicit; no render is requested until the person enables it.
    pub enabled: bool,
    pub pending: bool,
    pub frame: Option<Frame>,
    pub error: Option<String>,
    pub last_request: u64,
}

impl State {
    pub fn frame_for(&self, revision: &str) -> Option<&Frame> {
        self.frame
            .as_ref()
            .filter(|frame| frame.revision == revision)
    }
    pub fn status(&self, revision: &str) -> String {
        if self.pending {
            "Rendering on TV…".into()
        } else if let Some(error) = &self.error {
            format!("TV render failed · {error}")
        } else if let Some(frame) = &self.frame {
            if frame.revision != revision {
                "TV render is stale · showing local draft".into()
            } else if frame.shader_ok {
                format!("TV render · {} ms", frame.render_ms)
            } else {
                format!("TV render · {} ms · shader not verified", frame.render_ms)
            }
        } else {
            "Local approximation · TV render not requested".into()
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn request_id() -> String {
    format!("r{}-{}", now_ms(), std::process::id())
}

fn adb(device: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut argv = vec![
        "-P".into(),
        tvadb::SERVER_PORT.to_string(),
        "-s".into(),
        device.into(),
    ];
    argv.extend(args.iter().map(|arg| arg.to_string()));
    native::NativeTransport::new().run(&argv)
}

fn adb_text(device: &str, args: &[&str]) -> Result<String, String> {
    let bytes = adb(device, args)?;
    if bytes.len() > 32768 {
        return Err("TV render response exceeded its bound.".into());
    }
    String::from_utf8(bytes).map_err(|_| "Unreadable TV render response.".into())
}

fn local_dir() -> PathBuf {
    native::data().join("render-probe")
}

fn push_file(device: &str, local: &Path, remote: &str) -> Result<(), String> {
    adb(
        device,
        &["push", &local.to_string_lossy(), remote],
    )?;
    Ok(())
}

fn pull_file(device: &str, remote: &str, local: &Path) -> Result<(), String> {
    let _ = std::fs::remove_file(local);
    adb(
        device,
        &["pull", remote, &local.to_string_lossy()],
    )?;
    Ok(())
}

fn read_limited(path: &Path, max: usize) -> Result<Vec<u8>, String> {
    let mut file = std::fs::File::open(path).map_err(|_| "TV render output unavailable.".to_string())?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "TV render output unreadable.".to_string())?;
    if bytes.len() > max {
        return Err("TV render output exceeds its bound.".into());
    }
    Ok(bytes)
}

/// Request one isolated render. The caller runs this off the UI thread. The selected TV must be
/// connected; the installed APK must be the debug probe build.
pub fn request(
    device: &str,
    document: &Value,
    revision: &str,
    surface: &str,
    width: u32,
    height: u32,
) -> Result<Frame, String> {
    if revision.is_empty() {
        return Err("The draft has no revision tag.".into());
    }
    let request = request_id();
    let dir = local_dir();
    std::fs::create_dir_all(&dir).map_err(|_| "Could not prepare the local render request.".to_string())?;
    let local_request = dir.join(format!("request-{request}.json"));
    let compact = serde_json::to_vec(document).map_err(|_| "The draft could not be serialized.".to_string())?;
    if compact.len() > 128 * 1024 {
        return Err("The draft exceeds the render probe's request bound.".into());
    }
    std::fs::write(&local_request, &compact).map_err(|_| "Could not write the render request.".to_string())?;

    adb_text(device, &["shell", "mkdir", "-p", REMOTE_DIR])?;
    push_file(device, &local_request, &format!("{REMOTE_DIR}/request-{request}.json"))?;
    let width = width.clamp(320, 3840).to_string();
    let height = height.clamp(180, 2160).to_string();
    let output = adb_text(
        device,
        &[
            "shell",
            "am",
            "broadcast",
            "-n",
            RECEIVER,
            "-a",
            ACTION,
            "--es",
            "request",
            &request,
            "--es",
            "revision",
            revision,
            "--es",
            "surface",
            if surface == "screensaver" { "screensaver" } else { "home" },
            "--ei",
            "width",
            &width,
            "--ei",
            "height",
            &height,
        ],
    )?;
    if !output.contains("Broadcast completed") {
        return Err(format!(
            "The TV did not accept the isolated render request: {}",
            output.lines().next().unwrap_or("no reply")
        ));
    }

    let local_png = dir.join(format!("frame-{request}.png"));
    let local_sidecar = dir.join(format!("frame-{request}.json"));
    let remote_png = format!("{REMOTE_DIR}/frame-{request}.png");
    let remote_sidecar = format!("{REMOTE_DIR}/frame-{request}.json");
    let mut pulled = false;
    for _ in 0..48 {
        std::thread::sleep(Duration::from_millis(250));
        if pull_file(device, &remote_sidecar, &local_sidecar).is_ok()
            && pull_file(device, &remote_png, &local_png).is_ok()
        {
            pulled = true;
            break;
        }
    }
    if !pulled {
        return Err("The isolated render timed out. Nothing on the TV was changed.".into());
    }
    let sidecar: Value = serde_json::from_slice(&read_limited(&local_sidecar, MAX_SIDECAR)?)
        .map_err(|_| "The TV render sidecar is invalid.".to_string())?;
    if sidecar["desktopRevision"].as_str() != Some(revision) {
        return Err("The TV returned a frame for a different draft revision.".into());
    }
    if let Some(error) = sidecar["error"].as_str().filter(|error| !error.is_empty()) {
        return Err(format!("TV render failed: {error}"));
    }
    if sidecar["losslessPng"] != true {
        return Err("The TV did not confirm a lossless PNG.".into());
    }
    let png = read_limited(&local_png, MAX_PNG)?;
    if !png.starts_with(b"\x89PNG") {
        return Err("The TV render output is not a PNG.".into());
    }
    let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, png);
    let shader_ok = sidecar["shader"]["ok"].as_bool() == Some(true);
    Ok(Frame {
        image: Arc::new(image),
        revision: revision.into(),
        captured_at: sidecar["capturedAt"].as_u64().unwrap_or(0),
        width: sidecar["width"].as_u64().unwrap_or(0) as u32,
        height: sidecar["height"].as_u64().unwrap_or(0) as u32,
        render_ms: sidecar["renderMs"].as_u64().unwrap_or(0),
        shader_ok,
        limitations: sidecar["limitations"].as_str().unwrap_or("").into(),
    })
}
