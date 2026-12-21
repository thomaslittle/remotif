//! `record_demo`: records the TV's real screen from its hardware encoder while a scripted remote
//! sequence plays, into Remotif's recordings folder. Protocol, script and muxer: `tvadb::recording`.
//! Every TV-side resource (server process, folder, reverse tunnel) is removed before returning.
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tvadb::recording::{self, Matroska, Options};

use crate::{mirror_decoder::hidden, native, tv_controls};

const KEEP_RECORDINGS: usize = 12;

pub(crate) fn recordings_dir() -> PathBuf {
    native::data().join("recordings")
}

fn adb_command(device: &str) -> Command {
    let mut command = Command::new(native::NativeTransport::new().executable);
    command.args(["-P", &tvadb::SERVER_PORT.to_string(), "-s", device]);
    hidden(&mut command);
    command
}

/// TV-side resources of one recording; dropping it releases all of them.
struct Session {
    device: String,
    id: String,
    reverse: bool,
    server: Option<Child>,
    sockets: Vec<TcpStream>,
}

impl Drop for Session {
    fn drop(&mut self) {
        for socket in &self.sockets {
            let _ = socket.shutdown(Shutdown::Both);
        }
        if let Some(mut child) = self.server.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = tv_controls::adb_raw(&self.device, &["shell", &recording::cleanup_command(&self.id)]);
        if self.reverse {
            let _ = tv_controls::adb_raw(&self.device, &["reverse", "--remove", &format!("localabstract:scrcpy_{}", self.id)]);
        }
    }
}

fn session_id() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("{:08x}", (nanos ^ (std::process::id() as u128) << 7) as u32 & 0x7fff_ffff)
}

fn accept(listener: &TcpListener, server: &mut Child, deadline: Instant) -> Result<TcpStream, String> {
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).map_err(|e| e.to_string())?;
                return Ok(stream);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(format!("Recording socket failed: {e}")),
        }
        if server.try_wait().ok().flatten().is_some() {
            let mut log = String::new();
            if let Some(mut err) = server.stderr.take() {
                let _ = err.read_to_string(&mut log);
            }
            let hint = if log.contains("CodecException") {
                " The TV's only hardware encoder is busy: close other screen recorders or casting and try again."
            } else {
                ""
            };
            return Err(format!("The TV's recording server stopped.{hint} {}", log.lines().filter(|l| l.contains("ERROR")).take(2).collect::<Vec<_>>().join(" ")));
        }
        if Instant::now() > deadline {
            return Err("The TV's encoder did not start in time.".into());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn read_exact(stream: &mut TcpStream, buf: &mut [u8]) -> Result<(), ()> {
    stream.read_exact(buf).map_err(|_| ())
}

/// Encoder output to a Matroska file; returns frame times (µs) and the video size.
struct Captured {
    times: Vec<u64>,
    width: u32,
    height: u32,
}

fn capture(mut video: TcpStream, mkv_path: &Path) -> Result<Captured, String> {
    let mut meta = [0u8; 12];
    read_exact(&mut video, &mut meta).map_err(|_| "The TV sent no video.")?;
    let width = u32::from_be_bytes(meta[4..8].try_into().unwrap());
    let height = u32::from_be_bytes(meta[8..12].try_into().unwrap());
    let mut mkv: Option<Matroska<std::io::BufWriter<std::fs::File>>> = None;
    let mut times = Vec::new();
    let mut header = [0u8; 12];
    while read_exact(&mut video, &mut header).is_ok() {
        let flags = u64::from_be_bytes(header[..8].try_into().unwrap());
        let size = u32::from_be_bytes(header[8..].try_into().unwrap()) as usize;
        if size > tvadb::mirror::MAX_PACKET {
            return Err("The TV sent an oversized video packet.".into());
        }
        let mut data = vec![0; size];
        if read_exact(&mut video, &mut data).is_err() {
            break;
        }
        if flags & recording::CONFIG_FLAG != 0 {
            if mkv.is_none() {
                let file = std::fs::File::create(mkv_path).map_err(|e| e.to_string())?;
                let avcc = recording::avcc(&data)?;
                mkv = Some(Matroska::new(std::io::BufWriter::new(file), width, height, &avcc).map_err(|e| e.to_string())?);
            }
            continue;
        }
        let Some(writer) = mkv.as_mut() else { continue };
        let pts = flags & recording::PTS_MASK;
        writer.frame(pts, flags & recording::KEY_FLAG != 0, &data).map_err(|e| e.to_string())?;
        times.push(pts);
    }
    mkv.ok_or("The TV sent no video.")?.finish().map_err(|e| e.to_string())?;
    Ok(Captured { times, width, height })
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted.get(((sorted.len() as f64 - 1.0) * p).round() as usize).copied().unwrap_or(0.0)
}

pub(crate) fn record(device: &str, options: &Options) -> Result<Value, String> {
    options.validate()?;
    let (ffmpeg, server) = crate::mirror_native::dependencies()?;
    let dir = recordings_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let name = options.name.clone().unwrap_or_else(|| format!("demo-{millis}"));
    let mp4 = dir.join(format!("{name}.mp4"));
    let mkv = dir.join(format!(".{name}.mkv"));

    let id = session_id();
    let mut session = Session { device: device.into(), id: id.clone(), reverse: false, server: None, sockets: Vec::new() };
    // One hardware encoder: pause Remotif live video (it reconnects by itself afterwards).
    tv_controls::adb_raw(device, &["shell", recording::STOP_LIVE_VIDEO])?;
    let remote = recording::remote_dir(&id);
    tv_controls::adb_raw(device, &["shell", "mkdir", "-p", &remote])?;
    let server_arg = server.to_str().ok_or("The scrcpy server path is not supported.")?;
    tv_controls::adb_raw(device, &["push", server_arg, &format!("{remote}/server.jar")])?;
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    tv_controls::adb_raw(device, &["reverse", &format!("localabstract:scrcpy_{id}"), &format!("tcp:{port}")])?;
    session.reverse = true;
    let mut child = adb_command(device)
        .args(recording::server_args(&id, options))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "The TV recording server could not start.")?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let accepted = accept(&listener, &mut child, deadline).and_then(|video| {
        accept(&listener, &mut child, deadline).map(|control| (video, control))
    });
    session.server = Some(child);
    let (video, mut control) = accepted?;
    session.sockets.push(video.try_clone().map_err(|e| e.to_string())?);
    session.sockets.push(control.try_clone().map_err(|e| e.to_string())?);

    let started = Instant::now();
    let duration = Duration::from_millis(options.duration_ms());
    let stopper = video.try_clone().map_err(|e| e.to_string())?;
    let actions = options.actions();
    let lead_in = Duration::from_millis(options.lead_in() as u64);
    let script = std::thread::spawn(move || {
        let mut log = Vec::new();
        let mut at = lead_in;
        std::thread::sleep(lead_in);
        for action in actions {
            if started.elapsed() >= duration {
                break;
            }
            if let Some(code) = action.keycode {
                let ok = control.write_all(&recording::key_message(code, true)).is_ok()
                    && control.write_all(&recording::key_message(code, false)).is_ok();
                log.push(json!({"keycode": code, "at_ms": started.elapsed().as_millis(), "sent": ok}));
            }
            at += Duration::from_millis(action.wait_ms as u64);
            std::thread::sleep(at.saturating_sub(started.elapsed()));
        }
        std::thread::sleep(duration.saturating_sub(started.elapsed()));
        let _ = stopper.shutdown(Shutdown::Both);
        log
    });
    let captured = capture(video, &mkv);
    let keys = script.join().unwrap_or_default();
    drop(session);
    let captured = captured?;

    let mut mux = Command::new(&ffmpeg);
    mux.args(["-v", "error", "-y", "-i"]).arg(&mkv).args(["-c", "copy", "-movflags", "+faststart"]).arg(&mp4);
    hidden(&mut mux);
    let status = mux.status().map_err(|_| "FFmpeg could not start.")?;
    let _ = std::fs::remove_file(&mkv);
    if !status.success() {
        return Err("FFmpeg could not write the .mp4.".into());
    }
    prune(&dir);

    let times = &captured.times;
    let span = times.last().zip(times.first()).map_or(0.0, |(l, f)| (l - f) as f64 / 1e6);
    let mut gaps: Vec<f64> = times.windows(2).map(|w| (w[1] - w[0]) as f64 / 1000.0).collect();
    gaps.sort_by(|a, b| a.total_cmp(b));
    let fps = if span > 0.0 { (times.len() - 1) as f64 / span } else { 0.0 };
    let bytes = std::fs::metadata(&mp4).map_or(0, |m| m.len());
    Ok(json!({
        "path": mp4.display().to_string(),
        "bytes": bytes,
        "width": captured.width,
        "height": captured.height,
        "frames": times.len(),
        "seconds": (span * 100.0).round() / 100.0,
        "measured_fps": (fps * 10.0).round() / 10.0,
        "frame_interval_ms": {"p50": percentile(&gaps, 0.5), "p90": percentile(&gaps, 0.9), "max": gaps.last().copied().unwrap_or(0.0)},
        "requested": {"max_size": options.size(), "max_fps": options.fps(), "bitrate_mbps": options.bitrate() as f64 / 1e6},
        "keys": keys,
        "note": "Encoder timestamps are kept (variable frame rate: the TV sends a frame only when the screen changes). measured_fps counts frames over the recording; if it is well under max_fps while the screen was moving, the TV's encoder hit its pixel rate: record again with a smaller max_size. Open the .mp4 to judge it. Remotif live video reconnects by itself.",
    }))
}

fn prune(dir: &Path) {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "mp4"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort();
    while files.len() > KEEP_RECORDINGS {
        let _ = std::fs::remove_file(files.remove(0).1);
    }
}
