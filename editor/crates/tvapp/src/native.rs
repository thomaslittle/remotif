use std::{
    ffi::OsStr,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tvadb::{Snapshot, Storage, Transport};

pub fn bundle() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}
pub fn data() -> PathBuf {
    #[cfg(windows)]
    let root = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(target_os = "macos")]
    let root = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(target_os = "linux")]
    let root = std::env::var_os("XDG_DATA_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    let root = std::env::temp_dir();
    root.join(tvadb::brand::DATA_FOLDER)
}

fn resolve_executable(
    staged_dir: &Path,
    sdk_dir: Option<&Path>,
    name: &str,
    path_env: Option<&OsStr>,
) -> Option<PathBuf> {
    let filename = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let staged = staged_dir.join(&filename);
    if staged.is_file() {
        return Some(staged);
    }
    if let Some(sdk) = sdk_dir {
        let candidate = sdk.join(&filename);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    path_env
        .into_iter()
        .flat_map(std::env::split_paths)
        .map(|directory| directory.join(&filename))
        .find(|candidate| candidate.is_file())
}

pub(crate) fn adb_executable() -> PathBuf {
    let staged = bundle().join("platform-tools");
    let sdk = std::env::var_os("ANDROID_HOME")
        .or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))
        .map(|home| PathBuf::from(home).join("platform-tools"));
    let path = std::env::var_os("PATH");
    resolve_executable(&staged, sdk.as_deref(), "adb", path.as_deref())
        .unwrap_or_else(|| staged.join(format!("adb{}", std::env::consts::EXE_SUFFIX)))
}

pub(crate) fn ffmpeg_executable() -> Option<PathBuf> {
    let path = std::env::var_os("PATH");
    resolve_executable(&bundle(), None, "ffmpeg", path.as_deref())
}

fn card_font_bytes() -> std::io::Result<Vec<u8>> {
    Ok(include_bytes!("../../../../launcher/app/src/main/res/font/outfit.ttf").to_vec())
}
fn video_font_path(directory: &Path) -> Result<PathBuf, String> {
    let path = directory.join("video-font.ttf");
    durable_write(
        &path,
        include_bytes!("../../../../launcher/app/src/main/res/font/outfit.ttf"),
    )?;
    Ok(path)
}
/// Strict allowlist: development review cannot repair, apply or restore.
fn review_command_allowed(args: &[String]) -> bool {
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    if args.starts_with(&["-P", "5038"]) {
        args.drain(..2);
    }
    if args.first() == Some(&"-s") && args.len() >= 2 {
        args.drain(..2);
    }
    matches!(
        args.as_slice(),
        ["devices", "-l"]
            | ["mdns", "services"]
            | ["shell", "getprop"]
            | [
                "shell",
                "pm",
                "list",
                "packages",
                "-e" | "-d",
                "--user",
                "0"
            ]
            | [
                "shell",
                "cmd",
                "package",
                "resolve-activity" | "query-activities",
                "--components",
                "--user",
                "0",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.HOME"
            ]
            | [
                "shell",
                "pm",
                "resolve-activity",
                "--components",
                "--user",
                "0",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.HOME"
            ]
            | [
                "shell",
                "cmd",
                "package",
                "resolve-activity",
                "--brief",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.HOME"
            ]
            | ["shell", "dumpsys", "role"]
            | [
                "shell",
                "settings",
                "get",
                "secure",
                "enabled_accessibility_services" | "accessibility_enabled" | "default_input_method"
            ]
            | [
                "shell",
                "settings",
                "get",
                "global",
                "private_dns_mode"
                    | "private_dns_specifier"
                    | "window_animation_scale"
                    | "transition_animation_scale"
                    | "animator_duration_scale"
            ]
            | ["exec-out", "screencap", "-p"]
    )
}
/// Development review modes restrict device access before the first draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceAccess {
    Full,
    ReadOnly,
    Offline,
}
pub fn review_access() -> DeviceAccess {
    {
        if std::env::args().any(|a| matches!(a.as_str(), "--capture-shell" | "--review-shell")) {
            return DeviceAccess::Offline;
        }
        if std::env::args()
            .any(|a| matches!(a.as_str(), "--capture-connected" | "--review-connected"))
        {
            return DeviceAccess::ReadOnly;
        }
    }
    DeviceAccess::Full
}
pub struct NativeTransport {
    pub executable: PathBuf,
}
impl NativeTransport {
    pub fn new() -> Self {
        Self {
            executable: adb_executable(),
        }
    }
}
impl Transport for NativeTransport {
    fn settle(&mut self) {
        std::thread::sleep(Duration::from_millis(1600));
    }
    fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
        let access = review_access();
        if access == DeviceAccess::Offline
            || (access == DeviceAccess::ReadOnly && !review_command_allowed(args))
        {
            return Err("Device command blocked in development review mode.".into());
        }
        if access == DeviceAccess::ReadOnly {
            println!("Read-only ADB: {args:?}");
        }
        if !self.executable.is_file() {
            return Err("TV connection tools are missing. Re-extract the complete portable package and reopen Remotif. Source builds need the documented dependency staging step.".into());
        }
        let mut command = Command::new(&self.executable);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command
            .spawn()
            .map_err(|_| "The TV connection helper could not start.".to_string())?;
        let mut stdout = child.stdout.take().unwrap();
        let mut stderr = child.stderr.take().unwrap();
        let output = std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = stdout.read_to_end(&mut b);
            b
        });
        let errors = std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = stderr.read_to_end(&mut b);
            b
        });
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(_) => {
                    let _ = child.kill();
                    return Err("The TV connection ended unexpectedly.".into());
                }
            }
            if start.elapsed() > Duration::from_secs(45) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Your TV took too long to respond. Check its connection and press Allow on your TV.".into());
            }
            std::thread::sleep(Duration::from_millis(30));
        };
        let bytes = output.join().unwrap_or_default();
        let error = errors.join().unwrap_or_default();
        if let Some(error) =
            connection_failure(args, &bytes).or_else(|| connection_failure(args, &error))
        {
            return Err(error);
        }
        // Bravia's package manager prints the full manual for `pm help` and
        // then exits 255. The capability probe only needs that text.
        let help_probe = args
            .windows(3)
            .any(|part| part[0] == "shell" && part[1] == "pm" && part[2] == "help");
        if status.success()
            || (help_probe && String::from_utf8_lossy(&bytes).contains("disable-user"))
        {
            Ok(bytes)
        } else {
            let detail = String::from_utf8_lossy(&error);
            if detail.contains("unauthorized") {
                Err("Look at your TV and choose Allow, then try again.".into())
            } else if detail.contains("offline") || detail.contains("not found") {
                Err("Your TV disconnected. Check its Wi-Fi and debugging switch.".into())
            } else {
                Err(
                    "Your TV could not complete that step. Check the connection and try again."
                        .into(),
                )
            }
        }
    }
}
pub struct Disk {
    pub directory: PathBuf,
}
pub(crate) fn safe_name(device: &str) -> String {
    device
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
impl Disk {
    pub fn new(device: &str) -> Self {
        let safe = safe_name(device);
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        Self {
            directory: data()
                .join("snapshots")
                .join(safe)
                .join(timestamp.to_string()),
        }
    }
}
pub(crate) fn durable_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::create_dir_all(path.parent().unwrap())
        .map_err(|_| "Could not create a local backup folder. No changes were made.".to_string())?;
    let temporary = path.with_extension("tmp");
    let mut f = fs::File::create(&temporary)
        .map_err(|_| "Could not save your local backup. No changes were made.".to_string())?;
    use std::io::Write;
    f.write_all(bytes).and_then(|_| f.sync_all()).map_err(|_| {
        "Could not finish saving your local backup. No changes were made.".to_string()
    })?;
    drop(f);
    fs::rename(&temporary, path)
        .map_err(|_| "Could not finish saving your local backup. No changes were made.".to_string())
}
impl Storage for Disk {
    fn save_debloat(&mut self, backup: &tvadb::debloat::Backup) -> Result<String, String> {
        let path = self.directory.join("debloat.json");
        durable_write(
            &path,
            &serde_json::to_vec_pretty(backup).map_err(|e| e.to_string())?,
        )?;
        durable_write(
            &data().join("latest-debloat.txt"),
            path.to_string_lossy().as_bytes(),
        )?;
        Ok(path.to_string_lossy().into())
    }
    fn save_cleanup(&mut self, plan: &tvadb::cleanup::Plan) -> Result<String, String> {
        let path = self.directory.join("cleanup.json");
        durable_write(
            &path,
            &serde_json::to_vec_pretty(plan).map_err(|e| e.to_string())?,
        )?;
        durable_write(
            &data().join("latest-cleanup.txt"),
            path.to_string_lossy().as_bytes(),
        )?;
        Ok(path.to_string_lossy().into_owned())
    }
    fn save_diagnostic(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        durable_write(&self.directory.join(name), bytes)
    }
    fn save_snapshot(&mut self, snapshot: &Snapshot) -> Result<String, String> {
        let path = self.directory.join("snapshot.json");
        durable_write(
            &path,
            &serde_json::to_vec_pretty(snapshot).map_err(|e| e.to_string())?,
        )?;
        durable_write(
            &data().join("latest-session.txt"),
            path.to_string_lossy().as_bytes(),
        )?;
        Ok(path.to_string_lossy().into_owned())
    }
    fn save_image(&mut self, name: &str, bytes: &[u8]) -> Result<String, String> {
        let path = self.directory.join(name);
        durable_write(&path, bytes)?;
        Ok(path.to_string_lossy().into_owned())
    }
}
pub fn latest() -> Option<(Snapshot, PathBuf)> {
    let path = PathBuf::from(fs::read_to_string(data().join("latest-session.txt")).ok()?);
    let snapshot = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
    Some((snapshot, path))
}
#[allow(dead_code)] // This shared module is also compiled by the CLI, which has no checkpoint UI.
pub fn latest_restore_point() -> Option<(Snapshot, PathBuf)> {
    let path = PathBuf::from(fs::read_to_string(data().join("latest-restore-point.txt")).ok()?);
    let snapshot: Snapshot = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
    // Only animation checkpoints may use this independent pointer.
    if snapshot.home_changed
        || snapshot.dns_changed != Some(false)
        || !snapshot.changed.is_empty()
        || !snapshot.stock_home_changed.is_empty()
    {
        return None;
    }
    Some((snapshot, path))
}
pub fn compose(
    before: &str,
    after: &str,
    destination: &Path,
    count: usize,
    elapsed: u64,
    verified_home: bool,
) -> Result<(), String> {
    let before = image::open(before)
        .map_err(|e| e.to_string())?
        .thumbnail(904, 509)
        .to_rgb8();
    let after = image::open(after)
        .map_err(|e| e.to_string())?
        .thumbnail(904, 509)
        .to_rgb8();
    let mut canvas = image::RgbImage::from_pixel(1920, 1080, image::Rgb([10, 10, 11]));
    for y in 0..5 {
        for x in 0..1920 {
            canvas.put_pixel(x, y, image::Rgb([0xE8, 0xA3, 0x1A]));
        }
    }
    image::imageops::overlay(&mut canvas, &before, 48, 265);
    image::imageops::overlay(&mut canvas, &after, 968, 265);
    if let Ok(bytes) = card_font_bytes()
        && let Ok(font) = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
    {
        fn text(
            canvas: &mut image::RgbImage,
            font: &fontdue::Font,
            label: &str,
            x: u32,
            y: u32,
            size: f32,
            color: [u8; 3],
        ) {
            let mut pen = x as f32;
            for ch in label.chars() {
                let (metrics, bitmap) = font.rasterize(ch, size);
                for row in 0..metrics.height {
                    for col in 0..metrics.width {
                        let px = pen as i32 + metrics.xmin + col as i32;
                        let py = y as i32 + size as i32 - metrics.height as i32 - metrics.ymin
                            + row as i32;
                        if px >= 0
                            && py >= 0
                            && px < canvas.width() as i32
                            && py < canvas.height() as i32
                        {
                            let alpha = bitmap[row * metrics.width + col] as f32 / 255.;
                            let original = canvas.get_pixel(px as u32, py as u32);
                            canvas.put_pixel(
                                px as u32,
                                py as u32,
                                image::Rgb(std::array::from_fn(|i| {
                                    (original[i] as f32 * (1. - alpha) + color[i] as f32 * alpha)
                                        as u8
                                })),
                            );
                        }
                    }
                }
                pen += metrics.advance_width;
            }
        }
        text(
            &mut canvas,
            &font,
            tvadb::brand::result_headline(verified_home),
            48,
            65,
            72.,
            [237, 237, 239],
        );
        text(
            &mut canvas,
            &font,
            tvadb::brand::result_hook(verified_home),
            48,
            155,
            26.,
            [161, 161, 170],
        );
        text(&mut canvas, &font, "BEFORE", 48, 205, 26., [161, 161, 170]);
        text(&mut canvas, &font, "AFTER", 968, 205, 26., [52, 211, 153]);
        text(
            &mut canvas,
            &font,
            &format!("{count} apps disabled  ·  {elapsed}s  ·  no root  ·  undo anytime"),
            48,
            830,
            36.,
            [237, 237, 239],
        );
        text(
            &mut canvas,
            &font,
            tvadb::brand::DISPLAY_NAME,
            48,
            955,
            28.,
            [124, 92, 255],
        );
        text(
            &mut canvas,
            &font,
            "Actual TV captures. Already-disabled apps are kept as they were.",
            460,
            955,
            24.,
            [113, 113, 122],
        );
    }
    canvas.save(destination).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn clipboard(image: Option<&Path>, caption: &str) -> Result<(), String> {
    use windows_sys::Win32::{
        Foundation::{GlobalFree, HANDLE},
        System::{
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        },
    };
    unsafe fn place(format: u32, bytes: &[u8]) -> Result<(), String> {
        unsafe {
            let allocation = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if allocation.is_null() {
                return Err("Windows could not allocate clipboard memory.".into());
            }
            let pointer = GlobalLock(allocation);
            if pointer.is_null() {
                GlobalFree(allocation);
                return Err("Windows could not prepare the clipboard.".into());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer.cast(), bytes.len());
            GlobalUnlock(allocation);
            if SetClipboardData(format, allocation as HANDLE).is_null() {
                GlobalFree(allocation);
                return Err("Windows could not copy that clipboard format.".into());
            }
            Ok(())
        }
    }
    let dib = if let Some(path) = image {
        let image = image::open(path)
            .map_err(|_| "Could not open your saved image.".to_string())?
            .to_rgba8();
        let (w, h) = image.dimensions();
        let mut bytes = vec![0u8; 40 + (w * h * 4) as usize];
        bytes[0..4].copy_from_slice(&40u32.to_le_bytes());
        bytes[4..8].copy_from_slice(&(w as i32).to_le_bytes());
        bytes[8..12].copy_from_slice(&(h as i32).to_le_bytes());
        bytes[12..14].copy_from_slice(&1u16.to_le_bytes());
        bytes[14..16].copy_from_slice(&32u16.to_le_bytes());
        for y in 0..h {
            for x in 0..w {
                let pixel = image.get_pixel(x, h - 1 - y);
                let offset = 40 + ((y * w + x) * 4) as usize;
                bytes[offset..offset + 4].copy_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
            }
        }
        Some(bytes)
    } else {
        None
    };
    let text = caption
        .encode_utf16()
        .chain(Some(0))
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    unsafe {
        let mut opened = false;
        for _ in 0..6 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        if !opened {
            return Err("Another app is using the clipboard. Try Copy again.".into());
        }
        struct Clipboard;
        impl Drop for Clipboard {
            fn drop(&mut self) {
                unsafe {
                    CloseClipboard();
                }
            }
        }
        let _guard = Clipboard;
        if EmptyClipboard() == 0 {
            return Err("Windows could not clear the clipboard.".into());
        }
        if let Some(bytes) = dib {
            place(8, &bytes)?;
        }
        place(13, &text)?;
    }
    Ok(())
}
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn clipboard(image: Option<&Path>, caption: &str) -> Result<(), String> {
    use clipboard_rs::{Clipboard, ClipboardContent, ClipboardContext};

    let mut contents = vec![ClipboardContent::Text(caption.to_owned())];
    if let Some(path) = image {
        use clipboard_rs::{RustImageData, common::RustImage};

        let bytes = fs::read(path).map_err(|_| "Could not open your saved image.".to_string())?;
        let image = RustImageData::from_bytes(&bytes)
            .map_err(|_| "Could not open your saved image.".to_string())?;
        contents.push(ClipboardContent::Image(image));
    }
    ClipboardContext::new()
        .and_then(|context| context.set(contents))
        .map_err(|error| format!("Could not copy to the system clipboard: {error}"))
}
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn clipboard(_: Option<&Path>, _: &str) -> Result<(), String> {
    Err("The system clipboard is unavailable on this platform.".into())
}
pub fn copy_card(path: &Path, caption: &str) -> Result<(), String> {
    clipboard(Some(path), caption)
}
pub fn copy_text(caption: &str) -> Result<(), String> {
    clipboard(None, caption)
}

pub fn export_video(
    before: &Path,
    after: &Path,
    count: usize,
    elapsed: u64,
    verified_home: bool,
) -> Result<PathBuf, String> {
    let executable = ffmpeg_executable().ok_or(
        "The local video exporter is missing. Install ffmpeg or stage it beside this build, then Save video again.",
    )?;
    let destination = after.parent().unwrap().join("before-after-vertical.mp4");
    let directory = after.parent().unwrap();
    let title = directory.join("video-title.txt");
    let footer = directory.join("video-footer.txt");
    let watermark = directory.join("video-watermark.txt");
    let hook = directory.join("video-hook.txt");
    let labels = directory.join("video-labels.txt");
    durable_write(
        &title,
        tvadb::brand::result_headline(verified_home).as_bytes(),
    )?;
    durable_write(
        &footer,
        format!("{count} apps disabled | {elapsed}s | no root | undo anytime").as_bytes(),
    )?;
    durable_write(&watermark, tvadb::brand::DISPLAY_NAME.as_bytes())?;
    durable_write(&hook, tvadb::brand::result_hook(verified_home).as_bytes())?;
    durable_write(&labels, "BEFORE  →  AFTER".as_bytes())?;
    fn filter_path(path: &Path) -> String {
        path.to_string_lossy()
            .replace('\\', "/")
            .replace(':', "\\:")
            .replace('\'', "\\'")
    }
    let font = video_font_path(directory)?;
    let filters = format!(
        "[0:v]scale=1000:563:force_original_aspect_ratio=decrease,pad=1000:563:(ow-iw)/2:(oh-ih)/2:color=0x111113,setsar=1[a];[1:v]scale=1000:563:force_original_aspect_ratio=decrease,pad=1000:563:(ow-iw)/2:(oh-ih)/2:color=0x111113,setsar=1[b];[a][b]xfade=transition=wipeleft:duration=2:offset=2,format=yuv420p,pad=1080:1920:40:620:color=0x0A0A0B,drawtext=fontfile='{}':textfile='{}':fontcolor=white:fontsize=72:x=(w-tw)/2:y=400,drawtext=fontfile='{}':textfile='{}':fontcolor=0xA1A1AA:fontsize=26:x=(w-tw)/2:y=1250,drawtext=fontfile='{}':textfile='{}':fontcolor=0xE8A31A:fontsize=28:x=(w-tw)/2:y=1770,drawtext=fontfile='{}':textfile='{}':fontcolor=0xA1A1AA:fontsize=22:x=(w-tw)/2:y=1400,drawtext=fontfile='{}':textfile='{}':fontcolor=0xA1A1AA:fontsize=24:x=(w-tw)/2:y=560[v]",
        filter_path(&font),
        filter_path(&title),
        filter_path(&font),
        filter_path(&footer),
        filter_path(&font),
        filter_path(&watermark),
        filter_path(&font),
        filter_path(&hook),
        filter_path(&font),
        filter_path(&labels)
    );
    let mut command = Command::new(executable);
    command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-loop",
            "1",
            "-framerate",
            "30",
            "-i",
        ])
        .arg(before)
        .args(["-loop", "1", "-framerate", "30", "-i"])
        .arg(after)
        .args([
            "-filter_complex",
            &filters,
            "-map",
            "[v]",
            "-t",
            "7",
            "-r",
            "30",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ])
        .arg(&destination)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let output = command
        .output()
        .map_err(|_| "The local video exporter could not start.".to_string())?;
    if !output.status.success() {
        return Err(format!(
            "Video export did not finish: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(destination)
}

pub fn connection_failure(args: &[String], bytes: &[u8]) -> Option<String> {
    if !args.iter().any(|a| a == "connect") {
        return None;
    }
    let message = String::from_utf8_lossy(bytes).to_lowercase();
    if message.contains("refused") || message.contains("10061") {
        Some("Connection refused. Your TV's debugging switch may be off, or its connection port may have changed.".into())
    } else if message.contains("unauthorized") || message.contains("authentication") {
        Some("Connection unauthorized. Look at your TV and choose Always allow from this computer in Allow USB debugging?.".into())
    } else if message.contains("timed out")
        || message.contains("timeout")
        || message.contains("10060")
        || message.contains("unreachable")
    {
        Some("Connection timed out. Check both devices are on the same Wi-Fi network and recheck the TV address.".into())
    } else {
        None
    }
}

#[cfg(test)]
mod platform_tests {
    use super::*;
    #[test]
    fn read_only_review_allows_inventory_and_blocks_device_writes() {
        let args = |tail: &[&str]| {
            [
                vec![
                    "-P".to_owned(),
                    "5038".to_owned(),
                    "-s".to_owned(),
                    "actual-tv".to_owned(),
                ],
                tail.iter().map(|s| s.to_string()).collect(),
            ]
            .concat()
        };
        assert!(review_command_allowed(&args(&["shell", "getprop"])));
        assert!(review_command_allowed(&args(&[
            "shell",
            "settings",
            "get",
            "secure",
            "enabled_accessibility_services"
        ])));
        assert!(review_command_allowed(&args(&[
            "exec-out",
            "screencap",
            "-p"
        ])));
        for tail in [
            vec![
                "shell",
                "settings",
                "put",
                "secure",
                "accessibility_enabled",
                "1",
            ],
            vec!["shell", "pm", "disable-user", "--user", "0", "an.app"],
            vec!["install", "-r", "launcher.apk"],
            vec!["shell", "am", "start", "a.component"],
        ] {
            assert!(
                !review_command_allowed(&args(&tail)),
                "write allowed: {tail:?}"
            );
        }
    }

    fn fixture() -> PathBuf {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "remotif-tool-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::File::create(path).unwrap();
    }

    #[test]
    fn staged_tool_takes_precedence_over_sdk_and_path() {
        let root = fixture();
        let filename = format!("adb{}", std::env::consts::EXE_SUFFIX);
        let staged = root.join("staged");
        let sdk = root.join("sdk");
        let path_dir = root.join("path");
        let staged_tool = staged.join(&filename);
        touch(&staged_tool);
        touch(&sdk.join(&filename));
        touch(&path_dir.join(&filename));
        let path = std::env::join_paths([&path_dir]).unwrap();

        assert_eq!(
            resolve_executable(&staged, Some(&sdk), "adb", Some(&path)),
            Some(staged_tool)
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn tool_uses_sdk_then_path_when_not_staged() {
        let root = fixture();
        let filename = format!("adb{}", std::env::consts::EXE_SUFFIX);
        let staged = root.join("staged");
        let sdk = root.join("sdk");
        let path_dir = root.join("path");
        let sdk_tool = sdk.join(&filename);
        let path_tool = path_dir.join(&filename);
        touch(&sdk_tool);
        touch(&path_tool);
        let path = std::env::join_paths([&path_dir]).unwrap();

        assert_eq!(
            resolve_executable(&staged, Some(&sdk), "adb", Some(&path)),
            Some(sdk_tool.clone())
        );
        fs::remove_file(sdk_tool).unwrap();
        assert_eq!(
            resolve_executable(&staged, Some(&sdk), "adb", Some(&path)),
            Some(path_tool)
        );
        fs::remove_dir_all(root).unwrap();
    }
}
