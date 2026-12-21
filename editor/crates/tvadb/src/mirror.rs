//! scrcpy 3.3.4 video-only protocol. No platform I/O or implicit device actions.
use crate::{Engine, Preset, SERVER_PORT, Snapshot, Storage, Transport};
use std::io::{self, Read};

pub const SERVER_VERSION: &str = "3.3.4";
pub const SERVER_SHA256: &str = "8588238c9a5a00aa542906b6ec7e6d5541d9ffb9b5d0f6e1bc0e365e2303079e";
pub const MAX_WIDTH: u32 = 1920;
pub const MAX_HEIGHT: u32 = 1920; // Allow portrait rotation within the same pixel budget.
pub const MAX_PIXELS: usize = 1920 * 1080;
pub const MAX_PACKET: usize = 4 * 1024 * 1024;
pub const MAX_HEADER: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quality {
    pub size: u32,
    pub bitrate: u32,
    pub fps: u32,
}
pub const QUALITIES: [Quality; 3] = [
    Quality {
        size: 1920,
        bitrate: 8_000_000,
        fps: 60,
    },
    Quality {
        size: 1280,
        bitrate: 4_000_000,
        fps: 30,
    },
    Quality {
        size: 960,
        bitrate: 2_000_000,
        fps: 30,
    },
];

/// LAN preview ladder for the phone bridge: 60 fps first, then smaller and calmer.
/// Same server arguments, encoder options and adaptation as the desktop ladder.
/// Measured on the Sony BRAVIA 4K VH2 (Android 12, MTK encoder): 1280x720 tops out near
/// 22 fps, 960x544 near 36 fps and 720x408 near 38 fps, so the middle step is the default.
pub const PREVIEW_QUALITIES: [Quality; 3] = [
    Quality {
        size: 1280,
        bitrate: 6_000_000,
        fps: 60,
    },
    Quality {
        size: 960,
        bitrate: 4_000_000,
        fps: 60,
    },
    Quality {
        size: 720,
        bitrate: 2_000_000,
        fps: 30,
    },
];

/// scrcpy's encoder holds a key frame for ten seconds by default. A phone that
/// joins mid-stream would wait that long for a decodable frame, so both surfaces
/// ask for one every second instead.
const KEY_FRAME_INTERVAL: &str = "video_codec_options=i-frame-interval:int=1";

/// `adb -P <server-port> -s <target>` prefix shared by every mirroring command.
pub fn device_args(target: &str) -> Vec<String> {
    ["-P", &SERVER_PORT.to_string(), "-s", target]
        .into_iter()
        .map(str::to_owned)
        .collect()
}

pub fn remote_dir(session: &str) -> String {
    format!("/data/local/tmp/remotif-mirror-{session}")
}

pub fn remote_server(session: &str) -> String {
    format!("{}/server.jar", remote_dir(session))
}

/// Runs on the TV before a new session: stops any Remotif mirror server still running (found by
/// the `CLASSPATH` every session sets, so other scrcpy users are untouched) and removes every
/// `remotif-mirror-*` folder. A crashed desktop app or bridge leaves both behind.
const STALE_SWEEP: &str = "for p in $(pidof app_process app_process32 app_process64); do \
tr '\\0' '\\n' < /proc/$p/environ 2>/dev/null | grep -q '^CLASSPATH=/data/local/tmp/remotif-mirror-' && kill $p; \
done; rm -rf /data/local/tmp/remotif-mirror-*; true";

/// One mirror per TV: clears what an earlier session on any Remotif surface left behind (its
/// server, folder and this adb server's `scrcpy_*` forwards for `target`). Call it before
/// acquiring a new session; a concurrent session on the same TV is replaced.
pub fn sweep_stale(transport: &mut impl Transport, target: &str) -> Result<(), String> {
    let forwards = transport.run(&["-P".into(), SERVER_PORT.to_string(), "forward".into(), "--list".into()])?;
    for row in String::from_utf8_lossy(&forwards).lines() {
        let row: Vec<&str> = row.split_whitespace().collect();
        if let [serial, local, remote] = row.as_slice()
            && *serial == target
            && remote.starts_with("localabstract:scrcpy_")
        {
            transport.run(&device_args(target).into_iter().chain(["forward".into(), "--remove".into(), (*local).to_owned()]).collect::<Vec<_>>())?;
        }
    }
    transport.run(&device_args(target).into_iter().chain(["shell".into(), STALE_SWEEP.to_owned()]).collect::<Vec<_>>())?;
    Ok(())
}

/// The abstract socket the pushed server listens on for `scid=<session>`.
pub fn forward_remote(session: &str) -> String {
    format!("localabstract:scrcpy_{session}")
}

/// The exact `app_process` invocation for one quality level. `session` must be a
/// non-negative 31-bit hex id: the server parses `scid` as base-16 and rejects
/// anything above `0x7fffffff`.
pub fn server_args_for(target: &str, session: &str, quality: Quality) -> Vec<String> {
    device_args(target)
        .into_iter()
        .chain(
            [
                "shell".to_owned(),
                format!("CLASSPATH={}", remote_server(session)),
                "app_process".to_owned(),
                "/".to_owned(),
                "com.genymobile.scrcpy.Server".to_owned(),
                SERVER_VERSION.to_owned(),
                format!("scid={session}"),
                "tunnel_forward=true".to_owned(),
                "video_codec=h264".to_owned(),
                "audio=false".to_owned(),
                "control=false".to_owned(),
                "send_device_meta=false".to_owned(),
                "send_dummy_byte=true".to_owned(),
                "send_codec_meta=true".to_owned(),
                "send_frame_meta=true".to_owned(),
                "cleanup=false".to_owned(),
                "power_on=false".to_owned(),
                "power_off_on_close=false".to_owned(),
                "show_touches=false".to_owned(),
                "stay_awake=false".to_owned(),
                "clipboard_autosync=false".to_owned(),
                KEY_FRAME_INTERVAL.to_owned(),
                format!("max_size={}", quality.size),
                format!("video_bit_rate={}", quality.bitrate),
                format!("max_fps={}", quality.fps),
            ],
        )
        .collect()
}

/// Level-indexed variant used by the adaptive restart ladders.
pub fn server_args(target: &str, session: &str, level: usize, ladder: &[Quality]) -> Vec<String> {
    server_args_for(target, session, ladder[level.min(ladder.len() - 1)])
}

/// Startup seam shared by the owned video socket and the existing fake journey.
/// A forwarded channel may close before the Android listener exists; only a
/// closed channel is redialled, and a slow accepted socket stays owned.
pub fn connect_video<S: Read>(
    mut connect: impl FnMut() -> io::Result<S>,
    mut server_alive: impl FnMut() -> Result<(), String>,
    cancel: &std::sync::atomic::AtomicBool,
    deadline: std::time::Instant,
) -> Result<S, String> {
    use std::sync::atomic::Ordering;
    let mut accepted = None;
    loop {
        if cancel.load(Ordering::SeqCst) || std::time::Instant::now() >= deadline {
            return Err("Video startup cancelled or timed out.".into());
        }
        server_alive()?;
        if accepted.is_none() {
            match connect() {
                Ok(stream) => accepted = Some(stream),
                Err(_) => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    continue;
                }
            }
        }
        let mut dummy = [0];
        match accepted.as_mut().unwrap().read(&mut dummy) {
            Ok(1) if dummy[0] == 0 => return Ok(accepted.take().unwrap()),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut
                        | io::ErrorKind::WouldBlock
                        | io::ErrorKind::Interrupted
                ) => {}
            Ok(0) => accepted = None,
            _ => return Err("The TV sent an invalid video handshake.".into()),
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

pub fn dimensions(width: u32, height: u32) -> io::Result<usize> {
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(invalid)?;
    if width == 0 || height == 0 || width > MAX_WIDTH || height > MAX_HEIGHT || pixels > MAX_PIXELS
    {
        return Err(invalid());
    }
    Ok(pixels)
}
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid or oversized video frame",
    )
}

/// Forward tunnel dummy byte; device metadata disabled; H264 codec metadata enabled.
pub fn read_stream_header(reader: &mut impl Read) -> io::Result<(u32, u32)> {
    let mut header = [0; 13];
    reader.read_exact(&mut header)?;
    if header[0] != 0 || &header[1..5] != b"h264" {
        return Err(invalid());
    }
    let width = u32::from_be_bytes(header[5..9].try_into().unwrap());
    let height = u32::from_be_bytes(header[9..13].try_into().unwrap());
    dimensions(width, height)?;
    Ok((width, height))
}
pub struct Packet {
    pub pts: Option<u64>,
    pub bytes: Vec<u8>,
}
/// Big-endian config/key/PTS u64 + size u32, followed by Annex B H264.
pub fn read_packet(reader: &mut impl Read) -> io::Result<Option<Packet>> {
    let mut header = [0; 12];
    if reader.read(&mut header[..1])? == 0 {
        return Ok(None);
    }
    reader.read_exact(&mut header[1..])?;
    let flags = u64::from_be_bytes(header[..8].try_into().unwrap());
    let size = u32::from_be_bytes(header[8..].try_into().unwrap()) as usize;
    if size == 0 || size > MAX_PACKET {
        return Err(invalid());
    }
    let mut bytes = vec![0; size];
    reader.read_exact(&mut bytes)?;
    Ok(Some(Packet {
        pts: (flags >> 63 == 0).then_some(flags & ((1 << 62) - 1)),
        bytes,
    }))
}

/// FFmpeg's P6 image pipe. At most 128 ASCII header bytes, then one bounded RGB frame.
/// EOF between frames is clean; truncation anywhere inside a frame is an error.
pub fn read_ppm(reader: &mut impl Read) -> io::Result<Option<(u32, u32, Vec<u8>)>> {
    let mut header = Vec::with_capacity(MAX_HEADER);
    let mut tokens = Vec::with_capacity(4);
    let mut token = Vec::new();
    while tokens.len() < 4 {
        let mut byte = [0];
        if reader.read(&mut byte)? == 0 {
            return if header.is_empty() {
                Ok(None)
            } else {
                Err(io::ErrorKind::UnexpectedEof.into())
            };
        }
        header.push(byte[0]);
        if header.len() > MAX_HEADER || !byte[0].is_ascii() {
            return Err(invalid());
        }
        if byte[0].is_ascii_whitespace() {
            if !token.is_empty() {
                tokens.push(std::mem::take(&mut token));
            }
        } else {
            token.push(byte[0]);
        }
    }
    if tokens[0] != b"P6" || tokens[3] != b"255" {
        return Err(invalid());
    }
    let number = |v: &[u8]| -> io::Result<u32> {
        if !v.iter().all(u8::is_ascii_digit) {
            return Err(invalid());
        }
        std::str::from_utf8(v)
            .map_err(|_| invalid())?
            .parse()
            .map_err(|_| invalid())
    };
    let (width, height) = (number(&tokens[1])?, number(&tokens[2])?);
    let pixels = dimensions(width, height)?;
    let mut rgb = vec![0; pixels.checked_mul(3).ok_or_else(invalid)?];
    reader.read_exact(&mut rgb)?;
    let mut rgba = Vec::with_capacity(pixels * 4);
    for pixel in rgb.chunks_exact(3) {
        rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
    }
    Ok(Some((width, height, rgba)))
}

/// Adaptive restarts use relative packet delay, never unsynchronised TV/PC clocks.
pub struct Adaptation {
    level: usize,
    first: Option<(u64, std::time::Instant)>,
    slow: u32,
    stable: std::time::Instant,
}
impl Adaptation {
    pub fn new(level: usize, now: std::time::Instant) -> Self {
        Self {
            level,
            first: None,
            slow: 0,
            stable: now,
        }
    }
    pub fn observe(&mut self, pts: u64, now: std::time::Instant) -> Option<usize> {
        let (first_pts, first_time) = *self.first.get_or_insert((pts, now));
        let media = std::time::Duration::from_micros(pts.saturating_sub(first_pts));
        let lag = now
            .saturating_duration_since(first_time)
            .saturating_sub(media);
        if lag > std::time::Duration::from_millis(250) {
            self.slow += 1;
            self.stable = now;
        } else {
            self.slow = 0;
        }
        if self.slow >= 15 && self.level < 2 {
            return Some(self.level + 1);
        }
        if self.level > 0 && now.saturating_duration_since(self.stable).as_secs() >= 30 {
            return Some(self.level - 1);
        }
        None
    }
}

#[derive(Clone)]
pub struct Plan {
    pub target: String,
    pub snapshot: Snapshot,
    pub session: String,
    pub backup: String,
}
/// Intent is durable before a command can acquire a resource. An absent ACK is
/// uncertainty, never evidence that nothing happened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub enum Directory {
    #[default]
    Absent,
    Uncertain,
    Owned,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub enum Forward {
    #[default]
    Absent,
    Uncertain,
    Owned(u16),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Resources {
    pub directory: Directory,
    pub forward: Forward,
}
/// Hardware identity only: mutable runtime/USB/network properties remain diagnostics.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct DeviceIdentity {
    serial: String,
    manufacturer: String,
    model: String,
    device: Option<String>,
}
pub fn stable_identity(info: &str) -> Result<DeviceIdentity, String> {
    let mut values = std::collections::BTreeMap::new();
    for line in info.lines() {
        if let Some((key, value)) = line
            .trim()
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .and_then(|s| s.split_once("]: ["))
            && [
                "ro.serialno",
                "ro.boot.serialno",
                "ro.product.manufacturer",
                "ro.product.model",
                "ro.product.device",
            ]
            .contains(&key)
            && (value.trim().is_empty() || values.insert(key, value.trim()).is_some())
        {
            return Err("Could not verify a stable TV identity.".into());
        }
    }
    let required = |key| {
        values
            .get(key)
            .map(|v| (*v).to_owned())
            .ok_or_else(|| "Could not verify a stable TV identity.".to_owned())
    };
    let serial = values
        .get("ro.boot.serialno")
        .or_else(|| values.get("ro.serialno"))
        .ok_or("The TV did not provide a stable serial identity.")?;
    if ["unknown", "null", "0"].contains(&serial.to_ascii_lowercase().as_str()) {
        return Err("The TV did not provide a stable serial identity.".into());
    }
    Ok(DeviceIdentity {
        serial: (*serial).into(),
        manufacturer: required("ro.product.manufacturer")?,
        model: required("ro.product.model")?,
        device: values.get("ro.product.device").map(|v| (*v).into()),
    })
}
impl Plan {
    pub fn prepare<T: Transport, S: Storage>(
        engine: &mut Engine<T, S>,
        session: &str,
    ) -> Result<Self, String> {
        // ADB also invokes a remote shell: reject metacharacters even with structured host args.
        if engine.device.is_empty()
            || engine.device.len() > 256
            || !engine
                .device
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-:[]".contains(&b))
            || session.len() != 8
            || !session.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("Invalid mirroring identity.".into());
        }
        let snapshot = engine.snapshot(&Preset {
            name: "Mirroring safety snapshot".into(),
            entries: Vec::new(),
        })?;
        stable_identity(&snapshot.device_info)?;
        let backup = format!("mirror-{session}.json");
        // Deliberately does not replace the existing Apply/Undo latest-session pointer.
        engine.storage.save_diagnostic(
            &backup,
            &serde_json::to_vec_pretty(&snapshot).map_err(|e| e.to_string())?,
        )?;
        Ok(Self {
            target: engine.device.clone(),
            snapshot,
            session: session.into(),
            backup,
        })
    }
    pub fn remote_dir(&self) -> String {
        remote_dir(&self.session)
    }
    pub fn remote_server(&self) -> String {
        remote_server(&self.session)
    }
    pub fn args(&self, tail: &[&str]) -> Vec<String> {
        device_args(&self.target)
            .into_iter()
            .chain(tail.iter().copied().map(str::to_owned))
            .collect()
    }
    pub fn server_args(&self, level: usize) -> Vec<String> {
        server_args(&self.target, &self.session, level, &QUALITIES)
    }
    pub fn revalidate(&self, transport: &mut impl Transport) -> Result<(), String> {
        let info = transport.run(&self.args(&["shell", "getprop"]))?;
        if stable_identity(&String::from_utf8_lossy(&info))?
            != stable_identity(&self.snapshot.device_info)?
        {
            return Err("TV identity changed. Preview mirroring again.".into());
        }
        Ok(())
    }

    /// The callback must durably record intent BEFORE each acquisition side effect.
    pub fn upload_and_forward(
        &self,
        transport: &mut impl Transport,
        local_server: &str,
        mut record: impl FnMut(Resources) -> Result<(), String>,
    ) -> Result<u16, String> {
        self.revalidate(transport)?;
        let mut resources = Resources {
            directory: Directory::Uncertain,
            forward: Forward::Absent,
        };
        record(resources)?;
        transport.run(&self.args(&["shell", "mkdir", &self.remote_dir()]))?;
        resources.directory = Directory::Owned;
        record(resources)?;
        transport.run(&self.args(&["push", local_server, &self.remote_server()]))?;
        resources.forward = Forward::Uncertain;
        record(resources)?;
        let port = transport.run(&self.args(&[
            "forward",
            "tcp:0",
            &format!("localabstract:scrcpy_{}", self.session),
        ]))?;
        let port: u16 = String::from_utf8_lossy(&port)
            .trim()
            .parse()
            .map_err(|_| "Invalid mirroring forward port.")?;
        if port == 0 {
            return Err("Invalid mirroring forward port.".into());
        }
        resources.forward = Forward::Owned(port);
        record(resources)?;
        Ok(port)
    }
    pub fn cleanup_owned(
        &self,
        transport: &mut impl Transport,
        mut resources: Resources,
        mut record: impl FnMut(Resources) -> Result<(), String>,
    ) -> Result<(), String> {
        if resources == Resources::default() {
            return Ok(());
        }
        self.revalidate(transport)?;
        if resources.forward != Forward::Absent {
            let forwards = transport.run(&[
                "-P".into(),
                SERVER_PORT.to_string(),
                "forward".into(),
                "--list".into(),
            ])?;
            let remote = format!("localabstract:scrcpy_{}", self.session);
            if forwards.len() > 256 * 1024 {
                return Err("Mirroring forward listing exceeded its size limit.".into());
            }
            let lines = std::str::from_utf8(&forwards)
                .map_err(|_| "Invalid mirroring forward listing. Recovery journal retained.")?;
            let rows: Vec<Vec<&str>> = lines
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(|line| line.split_whitespace().collect())
                .collect();
            if rows.iter().any(|row| row.len() != 3) {
                return Err("Invalid mirroring forward listing. Recovery journal retained.".into());
            }
            let port = match resources.forward {
                Forward::Owned(port) => port,
                Forward::Uncertain => {
                    // A cancelled tcp:0 command may have allocated a port without
                    // returning it. Only one exact target/socket row can establish it.
                    let matches: Vec<_> = rows
                        .iter()
                        .filter(|row| row.get(2) == Some(&remote.as_str()))
                        .collect();
                    if matches.len() != 1 || matches[0].len() != 3 || matches[0][0] != self.target {
                        return Err("Mirroring forward acquisition is unresolved. Recovery journal retained.".into());
                    }
                    let port = matches[0][1]
                        .strip_prefix("tcp:")
                        .and_then(|v| v.parse::<u16>().ok())
                        .filter(|p| *p != 0)
                        .ok_or("Invalid mirroring forward ownership. Recovery journal retained.")?;
                    resources.forward = Forward::Owned(port);
                    record(resources)?;
                    port
                }
                Forward::Absent => unreachable!(),
            };
            let local = format!("tcp:{port}");
            let owners: Vec<_> = rows
                .iter()
                .filter(|row| row.get(1) == Some(&local.as_str()))
                .collect();
            if !owners.is_empty() {
                if owners.len() != 1
                    || owners[0].as_slice()
                        != [self.target.as_str(), local.as_str(), remote.as_str()]
                {
                    return Err(
                        "The mirroring forward changed ownership. It was left untouched.".into(),
                    );
                }
                transport.run(&self.args(&["forward", "--remove", &local]))?;
            }
            resources.forward = Forward::Absent;
            record(resources)?;
        }
        if resources.directory == Directory::Uncertain {
            // mkdir is exclusive, but without its success ACK we cannot distinguish
            // our new directory from a pre-existing one. Never remove that path.
            return Err("Mirroring directory acquisition is unresolved. Recovery journal retained; the directory was left untouched.".into());
        }
        if resources.directory == Directory::Owned {
            transport.run(&self.args(&["shell", "rm", "-f", &self.remote_server()]))?;
            transport.run(&self.args(&["shell", "rmdir", &self.remote_dir()]))?;
            resources.directory = Directory::Absent;
            record(resources)?;
        }
        Ok(())
    }
}
