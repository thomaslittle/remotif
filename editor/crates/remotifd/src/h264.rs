//! scrcpy 3.3.4 H.264 live preview for the phone bridge.
//!
//! The BRAVIA's `screencap` and `screenrecord` paths top out at a few frames per second,
//! so the phone gets the same protocol the desktop mirroring path uses: push the verified
//! scrcpy server, forward its abstract video socket over adb, and read the raw H.264 access
//! units it produces. `tvadb::mirror` owns the wire format (header, packets, server
//! arguments, adaptation); this module owns the process/socket lifecycle and the fan-out to
//! phone sockets.
//!
//! One capture session serves every phone. Each WebSocket receives the latest access units;
//! a slow client drops frames (bounded broadcast channel) instead of lagging behind. The
//! stream is stopped, the forward removed and the pushed server deleted as soon as the last
//! phone leaves, the tab hides, the TV changes or the bridge stops.

use std::io::Read;
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tokio::sync::broadcast;
use tvadb::Transport;
use tvadb::mirror::{
    self, Adaptation, PREVIEW_QUALITIES, Packet, Quality, SERVER_SHA256, SERVER_VERSION,
};

use crate::state::AppState;

/// How long a session is kept alive with no phones attached. Restarting this TV's
/// hardware encoder on every screen change wedges it, so a brief absence is free.
const IDLE_GRACE: Duration = Duration::from_secs(20);

/// One video access unit (or codec config) exactly as the TV encoder produced it.
#[derive(Clone)]
pub struct AccessUnit {
    /// SPS/PPS or the encoder's config packet.
    pub config: bool,
    /// Key frame (IDR): the first unit a decoder may start from.
    pub key: bool,
    /// Device presentation timestamp in microseconds; 0 for config.
    pub pts: u64,
    /// Annex B H.264.
    pub bytes: Vec<u8>,
}

pub struct Hub {
    subscribers: AtomicUsize,
    running: AtomicBool,
    stop: Arc<AtomicBool>,
    units: broadcast::Sender<AccessUnit>,
    /// When the last phone left. The session idles here instead of restarting the TV's
    /// encoder on every screen change; it is released once this grace expires.
    idle_since: Mutex<Instant>,
    /// Actual encoder output size, known once the handshake completes.
    geometry: Mutex<Option<(u32, u32)>>,
    /// Current ladder index, reported to phones.
    level: AtomicUsize,
    /// Largest width a phone asked for; picks the starting ladder step.
    requested: AtomicUsize,
    /// Last capture failure, for the first message on a socket.
    error: Mutex<Option<String>>,
    /// Cached SPS/PPS so a phone that joins mid-stream can configure its decoder.
    config: Mutex<Option<AccessUnit>>,
    /// Cached artifact check so `/status` does not hash the jar on every poll.
    artifact: Mutex<Option<(Instant, Option<String>)>>,
}

impl Default for Hub {
    fn default() -> Self {
        // Bounded: a phone that cannot keep up loses old frames instead of lagging.
        let (units, _) = broadcast::channel(8);
        Self {
            subscribers: AtomicUsize::new(0),
            running: AtomicBool::new(false),
            stop: Arc::new(AtomicBool::new(false)),
            units,
            geometry: Mutex::new(None),
            // The middle step (960x544) is the fastest the TV sustains near 36 fps.
            level: AtomicUsize::new(1),
            requested: AtomicUsize::new(0),
            idle_since: Mutex::new(Instant::now() - IDLE_GRACE),
            error: Mutex::new(None),
            config: Mutex::new(None),
            artifact: Mutex::new(None),
        }
    }
}

impl AppState {
    /// Join the shared capture. The first phone starts the session at the ladder step
    /// that matches the width it asked for.
    pub fn subscribe_h264(self: &Arc<Self>, requested_width: u32) -> broadcast::Receiver<AccessUnit> {
        let receiver = self.preview.units.subscribe();
        let previous = self.preview.subscribers.fetch_add(1, Ordering::SeqCst);
        if previous == 0 {
            self.preview.requested.store(requested_width as usize, Ordering::SeqCst);
            // Start at the largest ladder step that fits what the phone asked for; the
            // adaptation ladder owns the level after this.
            if requested_width > 0 {
                let level = PREVIEW_QUALITIES
                    .iter()
                    .position(|quality| quality.size <= requested_width)
                    .unwrap_or(PREVIEW_QUALITIES.len() - 1);
                self.preview.level.store(level, Ordering::SeqCst);
            }
            self.preview.stop.store(false, Ordering::SeqCst);
            self.start_capture();
        }
        receiver
    }

    pub fn unsubscribe_h264(&self) {
        let previous = self.preview.subscribers.fetch_sub(1, Ordering::SeqCst);
        if previous <= 1 {
            // Not an immediate stop: the session idles for a short grace so a screen
            // change does not restart (and eventually wedge) the TV's encoder.
            *self.preview.idle_since.lock().unwrap() = Instant::now();
        }
    }

    /// True when the capture must end: an explicit stop, or nobody watching for the
    /// whole idle grace.
    pub fn preview_should_stop(&self) -> bool {
        if self.preview.stop.load(Ordering::SeqCst) {
            return true;
        }
        self.preview.subscribers.load(Ordering::SeqCst) == 0
            && self.preview.idle_since.lock().unwrap().elapsed() >= IDLE_GRACE
    }

    pub fn h264_geometry(&self) -> Option<(u32, u32)> {
        *self.preview.geometry.lock().unwrap()
    }

    pub fn h264_level(&self) -> usize {
        self.preview.level.load(Ordering::SeqCst)
    }

    pub fn h264_error(&self) -> Option<String> {
        self.preview.error.lock().unwrap().clone()
    }

    /// The most recent codec config, so a late phone can start decoding immediately.
    pub fn h264_config(&self) -> Option<AccessUnit> {
        self.preview.config.lock().unwrap().clone()
    }

    /// `None` when the verified server artifact is present and usable; otherwise the
    /// honest reason still frames are being used.
    pub fn h264_availability(&self) -> Option<String> {
        if self.config.demo {
            return Some("Demo mode: no TV is contacted.".into());
        }
        let mut cached = self.preview.artifact.lock().unwrap();
        if let Some((at, value)) = cached.as_ref()
            && at.elapsed() < Duration::from_secs(10)
        {
            return value.clone();
        }
        let value = self.scrcpy_server().err();
        *cached = Some((Instant::now(), value.clone()));
        value
    }

    /// Verified scrcpy server: explicit flag or env var, then beside the bridge
    /// executable, then the bridge data folder. Same convention as the desktop.
    pub fn scrcpy_server(&self) -> Result<PathBuf, String> {
        let mut candidates = Vec::new();
        if let Some(path) = self.config.scrcpy.clone() {
            candidates.push(path);
        }
        if let Some(value) = std::env::var_os("REMOTIF_SCRCPY_SERVER") {
            candidates.push(PathBuf::from(value));
        }
        let name = format!("scrcpy-server-v{SERVER_VERSION}");
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            candidates.push(dir.join(&name));
            candidates.push(dir.join("bin").join(&name));
        }
        candidates.push(self.config.data_dir.join(&name));
        for candidate in candidates {
            if candidate.is_file() {
                return verify_server(&candidate).map(|_| candidate);
            }
        }
        Err(format!(
            "Live video needs the verified scrcpy {SERVER_VERSION} server on the bridge computer. Still frames are used instead."
        ))
    }

    fn start_capture(self: &Arc<Self>) {
        if self
            .preview
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        self.preview.stop.store(false, Ordering::SeqCst);
        let state = Arc::clone(self);
        std::thread::spawn(move || {
            capture_loop(&state);
            state.preview.running.store(false, Ordering::SeqCst);
            if state.preview.subscribers.load(Ordering::SeqCst) > 0
                && !state.preview.stop.load(Ordering::SeqCst)
            {
                std::thread::sleep(Duration::from_millis(600));
                state.start_capture();
            }
        });
    }
}

fn verify_server(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path)
        .map_err(|_| "The local scrcpy server could not be read.".to_string())?;
    let mut bytes = Vec::new();
    file.take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "The local scrcpy server could not be read.".to_string())?;
    if bytes.len() > 1024 * 1024 || format!("{:x}", Sha256::digest(&bytes)) != SERVER_SHA256 {
        return Err(format!(
            "The local scrcpy server does not match the official {SERVER_VERSION} checksum. Still frames are used instead."
        ));
    }
    Ok(bytes)
}

fn capture_loop(state: &Arc<AppState>) {
    let Ok(server) = state.scrcpy_server() else {
        eprintln!("[preview] scrcpy server missing; still frames are used");
        return;
    };
    let mut retunes: Vec<Instant> = Vec::new();
    while !state.preview_should_stop() {
        let level = state
            .preview
            .level
            .load(Ordering::SeqCst)
            .min(PREVIEW_QUALITIES.len() - 1);
        let result = state
            .require_tv()
            .map_err(|error| error.message)
            .and_then(|tv| run_session(state, &tv.id, &server, level));
        if state.preview_should_stop() {
            break;
        }
        match result {
            Ok(Some(next)) => {
                // Only ever step down. This TV's ceiling is encoder pixels, not the LAN, so
                // stepping back up to 1280x720 would trade 36 fps for 22 fps.
                if next <= level {
                    continue;
                }
                eprintln!("[preview] quality step {level} -> {next} (link fell behind)");
                // At most four quality changes a minute, then hold the calmer level.
                retunes.retain(|at: &Instant| at.elapsed() < Duration::from_secs(60));
                if retunes.len() < 4 {
                    retunes.push(Instant::now());
                    state.preview.level.store(next, Ordering::SeqCst);
                }
                *state.preview.geometry.lock().unwrap() = None;
            }
            Ok(None) => break,
            Err(error) => {
                eprintln!("[preview] {error}");
                *state.preview.error.lock().unwrap() = Some(error);
                *state.preview.geometry.lock().unwrap() = None;
            }
        }
        // The encoder can end a session on its own; keep the next one ready.
        std::thread::sleep(Duration::from_millis(400));
    }
    *state.preview.geometry.lock().unwrap() = None;
}

/// One capture session: push, forward, start, read until the phone leaves.
/// `Ok(Some(level))` asks the caller to restart at a calmer level.
fn run_session(
    state: &Arc<AppState>,
    device: &str,
    server: &std::path::Path,
    level: usize,
) -> Result<Option<usize>, String> {
    if device.is_empty()
        || device.len() > 256
        || !device
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-:[]".contains(&b))
    {
        return Err("No usable TV is selected for live video.".into());
    }
    let bytes = verify_server(server)?;
    let session = new_session_id();
    let mut transport = crate::adb::AdbTransport::new(state.config.adb_executable());
    let mut owned = Owned {
        transport: &mut transport,
        device,
        session,
        forward: None,
        directory: false,
    };
    let outcome = session_body(state, &mut owned, &bytes, level);
    // Cleanup runs on every exit path: no forward or pushed server survives a session.
    owned.release();
    outcome
}

/// Everything this session created, released in reverse order exactly once.
struct Owned<'a> {
    transport: &'a mut crate::adb::AdbTransport,
    device: &'a str,
    session: String,
    forward: Option<u16>,
    directory: bool,
}

impl Owned<'_> {
    fn run(&mut self, args: &[&str]) -> Result<Vec<u8>, String> {
        let mut argv = mirror::device_args(self.device);
        argv.extend(args.iter().map(|arg| (*arg).to_string()));
        self.transport.run(&argv)
    }

    fn release(&mut self) {
        if let Some(port) = self.forward.take() {
            // Only the exact port this session allocated is removed.
            let _ = self.run(&["forward", "--remove", &format!("tcp:{port}")]);
            eprintln!("[preview] session {} stopped; forward tcp:{port} removed", self.session);
        }
        if self.directory {
            let _ = self.run(&["shell", "rm", "-f", &mirror::remote_server(&self.session)]);
            let _ = self.run(&["shell", "rmdir", &mirror::remote_dir(&self.session)]);
            self.directory = false;
        }
    }
}

fn new_session_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u32;
    // The server parses `scid` as base-16 and rejects values above 0x7fffffff.
    format!("{:08x}", (nanos ^ std::process::id()) & 0x7fff_ffff)
}

fn session_body(
    state: &Arc<AppState>,
    owned: &mut Owned<'_>,
    server_bytes: &[u8],
    level: usize,
) -> Result<Option<usize>, String> {
    if let Err(error) = mirror::sweep_stale(owned.transport, owned.device) {
        eprintln!("[preview] could not clear an earlier session's leftovers: {error}");
    }
    owned.run(&["shell", "mkdir", &mirror::remote_dir(&owned.session)])?;
    owned.directory = true;
    let local = std::env::temp_dir().join(format!("remotif-scrcpy-{}.jar", owned.session));
    std::fs::write(&local, server_bytes)
        .map_err(|_| "The verified server could not be staged locally.".to_string())?;
    let local_arg = local
        .to_str()
        .ok_or("The staged server path is unsupported.")?
        .to_string();
    owned.run(&["push", &local_arg, &mirror::remote_server(&owned.session)])?;
    let port = owned.run(&[
        "forward",
        "tcp:0",
        &mirror::forward_remote(&owned.session),
    ])?;
    let port: u16 = String::from_utf8_lossy(&port)
        .trim()
        .parse()
        .map_err(|_| "The bridge could not allocate a video port.".to_string())?;
    if port == 0 {
        return Err("The bridge could not allocate a video port.".into());
    }
    owned.forward = Some(port);
    let _ = std::fs::remove_file(&local);
    eprintln!(
        "[preview] session {} started at step {level} ({}x{} cap, tcp:{port})",
        owned.session,
        PREVIEW_QUALITIES[level.min(PREVIEW_QUALITIES.len() - 1)].size,
        PREVIEW_QUALITIES[level.min(PREVIEW_QUALITIES.len() - 1)].size * 9 / 16,
    );

    let args = mirror::server_args(
        owned.device,
        &owned.session,
        level,
        &PREVIEW_QUALITIES,
    );
    let mut command = Command::new(state.config.adb_executable());
    command
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .spawn()
        .map_err(|_| "The TV video helper could not start.".to_string())?;
    // The pushed server explains encoder problems on its own stdout; keep the first
    // lines in the bridge log instead of hiding them.
    if let Some(pipe) = child.stdout.take() {
        log_server_output(pipe, owned.session.clone());
    }
    if let Some(pipe) = child.stderr.take() {
        log_server_output(pipe, owned.session.clone());
    }
    let mut server = ServerProcess(Some(child));

    let cancel = state.preview.stop.clone();
    let deadline = Instant::now() + Duration::from_secs(6);
    let stream = mirror::connect_video(
        || {
            let stream =
                TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(250))?;
            stream.set_read_timeout(Some(Duration::from_millis(250)))?;
            Ok(stream)
        },
        || match server.0.as_mut() {
            Some(child) => match child.try_wait() {
                Ok(Some(_)) => {
                    Err("The TV could not start its video encoder. Still frames are used instead.".into())
                }
                Ok(None) => Ok(()),
                Err(_) => Err("The TV video server stopped.".into()),
            },
            None => Err("The TV video server stopped.".into()),
        },
        &cancel,
        deadline,
    )?;

    read_stream(state, stream, level)
}

struct ServerProcess(Option<Child>);

fn log_server_output(pipe: impl Read + Send + 'static, session: String) {
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::BufReader::new(pipe).lines().take(20) {
            let Ok(line) = line else { break };
            if !line.trim().is_empty() {
                eprintln!("[preview {session}] {}", line.trim());
            }
        }
    });
}

impl Drop for ServerProcess {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            // The video socket is already closed, so the server sees EOF and can release
            // the TV's hardware encoder itself. Give it a moment before forcing it: an
            // abruptly killed MediaCodec client can leave the encoder unusable.
            let deadline = Instant::now() + Duration::from_millis(1500);
            while Instant::now() < deadline {
                match child.try_wait() {
                    Ok(Some(_)) => return,
                    Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                    Err(_) => break,
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Read Annex-B access units, publish them, and adapt when the link falls behind.
fn read_stream(
    state: &Arc<AppState>,
    stream: TcpStream,
    level: usize,
) -> Result<Option<usize>, String> {
    // The handshake consumed the dummy byte; `read_packet` expects it to still be there.
    let mut wire = DummyThenStream {
        prefix: Some(0),
        stream,
        state: Arc::clone(state),
        progress: Instant::now(),
    };
    // 13 bytes: dummy byte, "h264" fourcc, big-endian width and height.
    let (width, height) = mirror::read_stream_header(&mut wire)
        .map_err(|_| "The TV did not offer an H.264 stream.".to_string())?;
    eprintln!(
        "[preview] H.264 {width}x{height} at ladder step {level} (max {})",
        PREVIEW_QUALITIES[level.min(PREVIEW_QUALITIES.len() - 1)].fps
    );
    *state.preview.geometry.lock().unwrap() = Some((width, height));
    *state.preview.error.lock().unwrap() = None;

    let mut adaptation = Adaptation::new(level, Instant::now());
    let mut retune = None;
    loop {
        let packet = match mirror::read_packet(&mut wire) {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(_) => break,
        };
        let unit = access_unit(packet);
        if unit.config {
            *state.preview.config.lock().unwrap() = Some(unit.clone());
        }
        if !unit.config
            && let Some(next) = adaptation.observe(unit.pts, Instant::now())
            && next != level
        {
            retune = Some(next);
            break;
        }
        let _ = state.preview.units.send(unit);
    }
    if state.preview_should_stop() {
        return Ok(None);
    }
    match retune {
        Some(next) => Ok(Some(next)),
        None => Err("The TV video stream ended. Still frames are used instead.".into()),
    }
}

fn access_unit(packet: Packet) -> AccessUnit {
    let idr = first_nal_is_idr(&packet.bytes);
    AccessUnit {
        config: packet.pts.is_none(),
        key: idr,
        pts: packet.pts.unwrap_or(0),
        bytes: packet.bytes,
    }
}

/// Annex B: the first start code's NAL type. IDR slices (5) are key frames; SPS/PPS
/// arrive in the config packet, which `read_packet` already marks.
fn first_nal_is_idr(bytes: &[u8]) -> bool {
    let mut index = 0;
    while index + 3 < bytes.len() {
        if bytes[index] == 0 && bytes[index + 1] == 0 && bytes[index + 2] == 1 {
            return bytes[index + 3] & 0x1f == 5;
        }
        index += 1;
    }
    false
}

/// A timeout is never surfaced to the packet parser: it would lose framing. The
/// wrapper retries the same read, and only a terminal socket error, the capture
/// ending, or five seconds without progress ends it.
struct DummyThenStream {
    prefix: Option<u8>,
    stream: TcpStream,
    state: Arc<AppState>,
    progress: Instant,
}

impl Read for DummyThenStream {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if let Some(byte) = self.prefix.take() {
            if buffer.is_empty() {
                self.prefix = Some(byte);
                return Ok(0);
            }
            buffer[0] = byte;
            return Ok(1);
        }
        loop {
            if self.state.preview_should_stop() {
                return Err(std::io::ErrorKind::ConnectionAborted.into());
            }
            if self.progress.elapsed() > Duration::from_secs(5) {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            match self.stream.read(buffer) {
                Ok(count) => {
                    self.progress = Instant::now();
                    return Ok(count);
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::TimedOut
                            | std::io::ErrorKind::WouldBlock
                            | std::io::ErrorKind::Interrupted
                    ) => {}
                Err(error) => return Err(error),
            }
        }
    }
}

/// Quality reported in the socket hello, for honest UI labels.
pub fn quality_of(level: usize) -> Quality {
    PREVIEW_QUALITIES[level.min(PREVIEW_QUALITIES.len() - 1)]
}
