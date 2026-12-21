//! Live preview transport for the phone.
//!
//! The BRAVIA's `screencap -p` takes about 2.2 s per frame, and even raw `screencap` takes
//! about 1.1 s: repeated screenshots top out near 0.7 fps. The desktop already relies on
//! H.264 capture for smooth mirroring, so the bridge uses the TV's built-in `screenrecord`
//! encoder (`--output-format=h264`) and transcodes that stream to JPEG with the same ffmpeg
//! the desktop mirroring path uses. One capture process serves every phone; each WebSocket
//! receives the latest JPEG frames.
//!
//! If ffmpeg or `screenrecord` is unavailable, no frames arrive and the socket falls back to
//! the raw-screencap path (~0.7 fps on this TV), which is reported honestly in the UI.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::broadcast;

use crate::state::AppState;

pub const STREAM_FPS: u32 = 10;
pub const STREAM_WIDTH: u32 = 720;

pub struct Hub {
    subscribers: AtomicUsize,
    running: AtomicBool,
    stop: Arc<AtomicBool>,
    frames: broadcast::Sender<Vec<u8>>,
    /// Last encoder failure, for the first warning on a socket.
    error: Mutex<Option<String>>,
}

impl Default for Hub {
    fn default() -> Self {
        let (frames, _) = broadcast::channel(6);
        Self {
            subscribers: AtomicUsize::new(0),
            running: AtomicBool::new(false),
            stop: Arc::new(AtomicBool::new(false)),
            frames,
            error: Mutex::new(None),
        }
    }
}

impl AppState {
    pub fn subscribe_preview(self: &Arc<Self>) -> broadcast::Receiver<Vec<u8>> {
        let receiver = self.stream.frames.subscribe();
        let previous = self.stream.subscribers.fetch_add(1, Ordering::SeqCst);
        if previous == 0 {
            self.stream.stop.store(false, Ordering::SeqCst);
            self.start_encoder();
        }
        receiver
    }

    pub fn unsubscribe_preview(&self) {
        let previous = self.stream.subscribers.fetch_sub(1, Ordering::SeqCst);
        if previous <= 1 {
            self.stream.stop.store(true, Ordering::SeqCst);
        }
    }

    fn start_encoder(self: &Arc<Self>) {
        if self
            .stream
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        self.stream.stop.store(false, Ordering::SeqCst);
        let state = Arc::clone(self);
        std::thread::spawn(move || {
            let outcome = encode_loop(&state);
            if let Err(error) = outcome {
                *state.stream.error.lock().unwrap() = Some(error);
            }
            state.stream.running.store(false, Ordering::SeqCst);
            if state.stream.subscribers.load(Ordering::SeqCst) > 0 {
                std::thread::sleep(Duration::from_millis(600));
                state.start_encoder();
            }
        });
    }

    pub fn stream_error(&self) -> Option<String> {
        self.stream.error.lock().unwrap().clone()
    }
}

fn ffmpeg_executable() -> Option<PathBuf> {
    if let Some(value) = std::env::var_os("REMOTIF_FFMPEG") {
        let path = PathBuf::from(value);
        return path.is_file().then_some(path);
    }
    let name = format!("ffmpeg{}", std::env::consts::EXE_SUFFIX);
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for candidate in [dir.join(&name), dir.join("bin").join(&name)] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file())
}

fn encode_loop(state: &Arc<AppState>) -> Result<(), String> {
    let ffmpeg = ffmpeg_executable().ok_or(
        "ffmpeg is not available on the bridge computer, so the smooth H.264 preview is off.",
    )?;
    while !state.stream.stop.load(Ordering::SeqCst) {
        let device = state.require_tv().map_err(|error| error.message)?.id;
        let result = run_session(state, &device, &ffmpeg);
        if let Err(error) = &result {
            *state.stream.error.lock().unwrap() = Some(error.clone());
        }
        if state.stream.stop.load(Ordering::SeqCst) {
            break;
        }
        // screenrecord stops after its time limit, or the TV dropped the connection. Keep the
        // next session ready while a phone is still watching.
        std::thread::sleep(Duration::from_millis(400));
    }
    Ok(())
}

fn run_session(state: &Arc<AppState>, device: &str, ffmpeg: &std::path::Path) -> Result<(), String> {
    *state.stream.error.lock().unwrap() = None;
    let mut adb = Command::new(state.config.adb_executable());
    adb.args([
        "-P",
        &tvadb::SERVER_PORT.to_string(),
        "-s",
        device,
        "exec-out",
        "screenrecord",
        "--output-format=h264",
        "--time-limit",
        "120",
        "--bit-rate",
        "12000000",
        "--size",
        "1280x720",
        "-",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        adb.creation_flags(0x0800_0000);
    }
    let mut adb = adb
        .spawn()
        .map_err(|_| "The TV capture helper could not start.".to_string())?;
    let adb_out = adb
        .stdout
        .take()
        .ok_or("The TV capture helper has no output.")?;

    let mut ff = Command::new(ffmpeg);
    ff.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "h264",
        "-i",
        "-",
        "-an",
        "-vf",
        &format!("fps={STREAM_FPS},scale={STREAM_WIDTH}:-2"),
        "-f",
        "image2pipe",
        "-vcodec",
        "mjpeg",
        "-q:v",
        "2",
        "-",
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        ff.creation_flags(0x0800_0000);
    }
    let mut ff = ff
        .spawn()
        .map_err(|error| format!("ffmpeg could not start: {error}"))?;
    let mut ff_in = ff.stdin.take().ok_or("ffmpeg has no input pipe.")?;
    let mut ff_out = ff.stdout.take().ok_or("ffmpeg has no output pipe.")?;

    let stop = state.stream.stop.clone();
    // Feed the H.264 stream into ffmpeg.
    let pump = std::thread::spawn(move || {
        let mut source = adb_out;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            match source.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    if ff_in.write_all(&buffer[..count]).is_err() {
                        break;
                    }
                }
            }
        }
        let _ = ff_in.flush();
    });

    let frames = state.stream.frames.clone();
    let stop = state.stream.stop.clone();
    let mut pending = Vec::<u8>::with_capacity(256 * 1024);
    let mut buffer = [0u8; 64 * 1024];
    let mut last_frame = std::time::Instant::now();
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        match ff_out.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(count) => {
                pending.extend_from_slice(&buffer[..count]);
                // Split JPEGs on SOI/EOI. ffmpeg's image2pipe emits one complete JPEG per frame.
                loop {
                    let Some(start) = find(&pending, &[0xFF, 0xD8]) else {
                        if pending.len() > 4 * 1024 * 1024 {
                            pending.clear();
                        }
                        break;
                    };
                    if start > 0 {
                        pending.drain(..start);
                    }
                    let Some(end) = find(&pending[2..], &[0xFF, 0xD9]) else {
                        break;
                    };
                    let end = end + 4;
                    let frame = pending[..end].to_vec();
                    pending.drain(..end);
                    if frame.len() > 1024 {
                        let _ = frames.send(frame);
                        last_frame = std::time::Instant::now();
                    }
                }
            }
        }
        if last_frame.elapsed() > Duration::from_secs(6) {
            let _ = adb.kill();
            break;
        }
    }
    let _ = adb.kill();
    let _ = adb.wait();
    let _ = ff.kill();
    let _ = ff.wait();
    let _ = pump.join();
    // Killing the local adb client can leave `screenrecord` holding the TV's hardware
    // encoder; a stuck recorder makes the next live session fail with "start failed"
    // until the TV reboots. Stop it on the device too, bounded and best effort.
    let stop = Command::new(state.config.adb_executable())
        .args([
            "-P",
            &tvadb::SERVER_PORT.to_string(),
            "-s",
            device,
            "shell",
            "pkill",
            "-f",
            "screenrecord",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut stop) = stop {
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if stop.try_wait().map(|status| status.is_some()).unwrap_or(true) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = stop.kill();
        let _ = stop.wait();
    }
    Ok(())
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
