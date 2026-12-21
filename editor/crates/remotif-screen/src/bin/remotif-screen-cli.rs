//! Measurement and demo CLI.
//!
//! ```text
//! remotif-screen-cli list-monitors
//! remotif-screen-cli capture --monitor 0 --seconds 5 --out capture.h264
//! remotif-screen-cli mirror --monitor 0 --seconds 60 --adb
//! remotif-screen-cli fake-receiver --port 5379 --token <token> --seconds 10
//! ```

use std::process::ExitCode;
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use std::hash::{BuildHasher, Hash, Hasher};
#[cfg(target_os = "windows")]
use std::sync::Arc;

#[cfg(target_os = "windows")]
use remotif_screen::config::{MirrorConfig, MonitorSelector, ScreenCodec};
use remotif_screen::protocol::DEFAULT_PORT;
#[cfg(target_os = "windows")]
use remotif_screen::sender::LinkSnapshot;
#[cfg(target_os = "windows")]
use remotif_screen::sink::FileSink;

#[cfg(target_os = "windows")]
const TV_ACTIVITY: &str = "dev.remotif.launcher/com.gathin.tvhome.stream.StreamActivity";

fn main() -> ExitCode {
    #[cfg(target_os = "windows")]
    // DXGI desktop coordinates must be physical pixels when validating modes.
    unsafe {
        use windows::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
        };
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("remotif-screen-cli: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("list-monitors") => list_monitors(),
        Some("capture") => capture(&args[1..]),
        Some("mirror") => mirror(&args[1..]),
        Some("replay") => replay(&args[1..]),
        Some("fake-receiver") => fake_receiver(&args[1..]),
        Some("probe-capture") => probe_capture(&args[1..]),
        Some("help" | "--help" | "-h") | None => {
            print_help();
            Ok(())
        }
        Some(command) => Err(format!("unknown command '{command}'; try --help")),
    }
}

fn print_help() {
    println!(
        "remotif-screen-cli\n\
         \n\
         Commands:\n\
           list-monitors                 list active Windows monitors\n\
           capture                       capture and encode to an Annex B file\n\
           mirror                        capture and serve to a Remotif TV\n\
           replay                        pace a framed fixture through the TV sender\n\
           fake-receiver                 act as a TV on this PC (protocol test)\n\
         \n\
         Run a command with --help for its arguments."
    );
}

#[cfg(target_os = "windows")]
#[derive(Default)]
struct CommonArgs {
    monitor: Option<String>,
    stable_id: Option<String>,
    seconds: u64,
    fps: u32,
    bitrate: u32,
    keyframe_seconds: u32,
    no_cursor: bool,
    codec: ScreenCodec,
}

#[cfg(target_os = "windows")]
impl CommonArgs {
    fn config(&self) -> Result<MirrorConfig, String> {
        let monitor = match (&self.stable_id, &self.monitor) {
            (Some(id), _) => MonitorSelector::StableId(id.clone()),
            (None, Some(index)) => MonitorSelector::Index(
                index
                    .parse()
                    .map_err(|_| "--monitor must be a monitor index".to_string())?,
            ),
            (None, None) => MonitorSelector::Index(0),
        };
        Ok(MirrorConfig {
            monitor,
            frame_rate: self.fps.max(1),
            bitrate: self.bitrate.max(1_000_000),
            keyframe_seconds: self.keyframe_seconds.max(1),
            show_cursor: !self.no_cursor,
            codec: self.codec,
        })
    }
}

#[cfg(target_os = "windows")]
fn parse_common(
    args: &[String],
    accept: impl Fn(&str) -> bool,
    mut handle: impl FnMut(&mut CommonArgs, &str, &[String], &mut usize) -> Result<bool, String>,
) -> Result<CommonArgs, String> {
    let mut common = CommonArgs {
        seconds: 10,
        fps: 60,
        bitrate: 12_000_000,
        keyframe_seconds: 2,
        codec: ScreenCodec::H264,
        ..CommonArgs::default()
    };
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        if accept(arg) {
            index += 1;
            match arg {
                "--monitor" => common.monitor = Some(take_value(args, &mut index, arg)?),
                "--stable-id" => common.stable_id = Some(take_value(args, &mut index, arg)?),
                "--seconds" => {
                    common.seconds = take_value(args, &mut index, arg)?
                        .parse()
                        .map_err(|_| "--seconds must be a number".to_string())?
                }
                "--fps" => {
                    common.fps = take_value(args, &mut index, arg)?
                        .parse()
                        .map_err(|_| "--fps must be a number".to_string())?
                }
                "--bitrate" => {
                    common.bitrate = take_value(args, &mut index, arg)?
                        .parse()
                        .map_err(|_| "--bitrate must be bits per second".to_string())?
                }
                "--keyframe-seconds" => {
                    common.keyframe_seconds = take_value(args, &mut index, arg)?
                        .parse()
                        .map_err(|_| "--keyframe-seconds must be a number".to_string())?
                }
                "--no-cursor" => common.no_cursor = true,
                "--codec" => {
                    let value = take_value(args, &mut index, arg)?;
                    common.codec = match value.as_str() {
                        "h264" | "avc" => ScreenCodec::H264,
                        "hevc" | "h265" => ScreenCodec::Hevc,
                        other => return Err(format!("--codec must be h264 or hevc, got {other}")),
                    };
                }
                other => {
                    if !handle(&mut common, other, args, &mut index)? {
                        return Err(format!("unknown argument '{other}'"));
                    }
                }
            }
            continue;
        }
        return Err(format!("unknown argument '{arg}'"));
    }
    Ok(common)
}

fn take_value(args: &[String], index: &mut usize, name: &str) -> Result<String, String> {
    let value = args
        .get(*index)
        .cloned()
        .ok_or_else(|| format!("{name} needs a value"))?;
    *index += 1;
    Ok(value)
}

#[cfg(target_os = "windows")]
fn print_media_summary(report: &remotif_screen::pipeline::MediaReport) {
    let stats = &report.stats;
    println!(
        "WGC arrivals {}; captured {}; submitted {}; encoded {} live + {} drained; loops {}",
        stats.wgc_arrivals,
        stats.captured,
        stats.submitted,
        stats.encoded,
        stats.drain_encoded,
        stats.loops
    );
    println!(
        "pump p50/p95 {} / {} us; newest_frame p50/p95 {} / {} us",
        stats.pump_p50_us, stats.pump_p95_us, stats.newest_p50_us, stats.newest_p95_us
    );
    println!(
        "dropped {} for pacing / {} while the encoder was busy / {} at the sink; {} keyframes",
        stats.dropped_for_pacing,
        stats.dropped_encoder_busy,
        stats.dropped_by_sink,
        stats.keyframes
    );
    println!(
        "capture+submit p50/p95: {} / {} us; encode p50/p95: {} / {} us",
        stats.capture_to_encode_p50_us,
        stats.capture_to_encode_p95_us,
        stats.encode_latency_p50_us,
        stats.encode_latency_p95_us
    );
    println!(
        "monitor '{}' {}x{}, encoder {}",
        report.monitor.friendly_name, report.width, report.height, report.encoder
    );
}

#[cfg(target_os = "windows")]
fn list_monitors() -> Result<(), String> {
    let monitors = remotif_screen::monitor_identity::list_monitors()?;
    if monitors.is_empty() {
        println!("no active monitors were found");
        return Ok(());
    }
    for monitor in monitors {
        println!(
            "[{}] {}x{} @ {} Hz at ({}, {})  {}  {}\n    {}",
            monitor.index,
            monitor.width,
            monitor.height,
            monitor.refresh_hz,
            monitor.left,
            monitor.top,
            if monitor.friendly_name.is_empty() {
                "<unnamed monitor>"
            } else {
                &monitor.friendly_name
            },
            monitor.gdi_device_name,
            monitor.stable_id
        );
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn list_monitors() -> Result<(), String> {
    Err("monitor capture is Windows only".into())
}

#[cfg(target_os = "windows")]
fn capture(args: &[String]) -> Result<(), String> {
    let mut out = None;
    let common = parse_common(
        args,
        |arg| {
            matches!(
                arg,
                "--monitor"
                    | "--stable-id"
                    | "--seconds"
                    | "--fps"
                    | "--bitrate"
                    | "--keyframe-seconds"
                    | "--no-cursor"
                    | "--codec"
                    | "--out"
            )
        },
        |_, arg, args, index| {
            if arg == "--out" {
                out = Some(take_value(args, index, arg)?);
                Ok(true)
            } else {
                Ok(false)
            }
        },
    )?;
    let config = common.config()?;
    let out = out.unwrap_or_else(|| format!("capture-{}.h264", std::process::id()));
    let sink = Arc::new(FileSink::create(&out).map_err(|error| error.to_string())?);
    let handle = remotif_screen::pipeline::spawn_media(config, sink.clone())?;
    let started = Instant::now();
    let seconds = common.seconds.max(1);
    while started.elapsed() < Duration::from_secs(seconds) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let report = handle.stop()?;
    print_media_summary(&report);
    if let Some(error) = sink.last_error() {
        return Err(format!("writing {out}: {error}"));
    }
    println!("wrote {} bytes to {}", sink.bytes(), out);
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn capture(_args: &[String]) -> Result<(), String> {
    Err("capture is Windows only".into())
}

#[cfg(target_os = "windows")]
fn mirror(args: &[String]) -> Result<(), String> {
    let mut port = DEFAULT_PORT;
    let mut token = None;
    let mut host = None;
    let mut adb = true;
    let mut serial = None;
    let mut game_mode = false;
    let mut tv = None;
    let mut tv_psk = std::env::var("REMOTIF_TV_PSK").ok();
    let mut virtual_monitor: Option<(u32, u32, u32)> = None;
    let mut common = parse_common(
        args,
        |arg| {
            matches!(
                arg,
                "--monitor"
                    | "--stable-id"
                    | "--seconds"
                    | "--fps"
                    | "--bitrate"
                    | "--keyframe-seconds"
                    | "--no-cursor"
                    | "--codec"
                    | "--port"
                    | "--token"
                    | "--host"
                    | "--adb"
                    | "--no-adb"
                    | "--serial"
                    | "--game-mode"
                    | "--tv"
                    | "--tv-psk"
                    | "--virtual-monitor"
            )
        },
        |_, arg, args, index| match arg {
            "--port" => {
                port = take_value(args, index, arg)?
                    .parse()
                    .map_err(|_| "--port must be a number".to_string())?;
                Ok(true)
            }
            "--token" => {
                token = Some(take_value(args, index, arg)?);
                Ok(true)
            }
            "--host" => {
                host = Some(take_value(args, index, arg)?);
                Ok(true)
            }
            "--serial" => {
                serial = Some(take_value(args, index, arg)?);
                Ok(true)
            }
            "--adb" => {
                adb = true;
                Ok(true)
            }
            "--no-adb" => {
                adb = false;
                Ok(true)
            }
            "--game-mode" => {
                game_mode = true;
                Ok(true)
            }
            "--tv" => {
                tv = Some(take_value(args, index, arg)?);
                Ok(true)
            }
            "--tv-psk" => {
                tv_psk = Some(take_value(args, index, arg)?);
                Ok(true)
            }
            "--virtual-monitor" => {
                let mut mode = (
                    remotif_screen::virtual_display::DEFAULT_SIZE.0,
                    remotif_screen::virtual_display::DEFAULT_SIZE.1,
                    remotif_screen::virtual_display::DEFAULT_HZ,
                );
                if let Some(next) = args.get(*index)
                    && let Some(parsed) = parse_mode(next)
                {
                    mode = parsed;
                    *index += 1;
                }
                virtual_monitor = Some(mode);
                Ok(true)
            }
            _ => Ok(false),
        },
    )?;
    let mut _attached_display = None;
    if let Some((width, height, hz)) = virtual_monitor {
        let display = remotif_screen::virtual_display::AttachedDisplay::new((width, height), hz)
            .map_err(|error| format!("could not use the virtual display: {error}"))?;
        let monitor = &display.monitor;
        println!(
            "display  {} {}x{} @ {} Hz right of the primary",
            monitor.friendly_name, monitor.width, monitor.height, monitor.refresh_hz
        );
        // Capture the display that Windows actually configured, not an index.
        common.stable_id = Some(monitor.stable_id.clone());
        _attached_display = Some(display);
    }
    let config = common.config()?;
    let token = token.unwrap_or_else(generate_token);
    let host = host.unwrap_or_else(local_ipv4);
    let tv_address = tv
        .clone()
        .or_else(|| serial.as_deref().and_then(tv_address_from_serial));
    // The TV's picture pipeline costs 30-50 ms of decode while it runs motion
    // processing. Game mode is what turns a ~53 fps mirror into 60.
    let mut session = remotif_screen::session::Session::start(remotif_screen::session::Options {
        mirror: config,
        port,
        token: token.clone(),
        host: host.clone(),
        serial: serial.clone(),
        launch: adb,
        tv: tv_address,
        psk: tv_psk.clone(),
        game_mode,
    })?;
    println!("token    {token}");
    println!("host     {host}");
    println!("port     {}", session.port());
    println!(
        "TV       adb shell am start -n {TV_ACTIVITY} --es host {host} --ei port {} --es token {token}",
        session.port()
    );
    if let Some(from) = session.picture_from() {
        println!("picture  game mode for this session (was {from})");
    }
    match session.launch_error() {
        Some(error) => {
            eprintln!("could not launch the TV over adb: {error}");
            eprintln!("the sender is still listening; run the command under 'TV' above");
        }
        None if session.launched() => println!("launched the TV receiver over adb"),
        None => {}
    }

    let started = Instant::now();
    let mut last = LinkSnapshot::default();
    while common.seconds == 0 || started.elapsed() < Duration::from_secs(common.seconds) {
        std::thread::sleep(Duration::from_secs(1));
        let snapshot = session.stats();
        print_link_line(&snapshot, &last);
        last = snapshot;
        if session.stop_requested() {
            break;
        }
    }

    let picture_from = session.picture_from().map(str::to_owned);
    let stopped = session.stop()?;
    if let Some(report) = &stopped.report {
        print_media_summary(report);
    }
    let snapshot = session.stats();
    println!(
        "link: {} connects, {} frames ({} keyframes), {} KB sent, {} dropped",
        snapshot.connects,
        snapshot.frames_sent,
        snapshot.keyframes_sent,
        snapshot.bytes_sent / 1024,
        snapshot.frames_dropped
    );
    if let Some(error) = &snapshot.last_error {
        println!("last link error: {error}");
    }
    if stopped.picture_restored {
        println!(
            "picture  back to {} for normal viewing",
            picture_from.as_deref().unwrap_or("the saved mode")
        );
    } else if let Some(error) = &stopped.picture_error {
        println!("picture  could not restore: {error}");
    }
    Ok(())
}

/// Paces a saved framed fixture through the production sender/receiver.
#[cfg(target_os = "windows")]
fn replay(args: &[String]) -> Result<(), String> {
    use remotif_screen::protocol::{HelloReply, Message, read_message};
    use remotif_screen::sender::{NetworkSink, StreamServer};
    use remotif_screen::sink::{EncodedFrame, EncodedSink};
    use std::io::{Cursor, Read};
    let mut fixture = None;
    let mut port = DEFAULT_PORT;
    let mut token = generate_token();
    let mut seconds = 180u64;
    let mut serial = None;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        index += 1;
        match arg.as_str() {
            "--fixture" => fixture = Some(take_value(args, &mut index, arg)?),
            "--port" => {
                port = take_value(args, &mut index, arg)?
                    .parse()
                    .map_err(|_| "invalid port")?
            }
            "--token" => token = take_value(args, &mut index, arg)?,
            "--seconds" => {
                seconds = take_value(args, &mut index, arg)?
                    .parse()
                    .map_err(|_| "invalid duration")?
            }
            "--serial" => serial = Some(take_value(args, &mut index, arg)?),
            _ => return Err(format!("unknown replay argument {arg}")),
        }
    }
    let file = std::fs::File::open(fixture.ok_or("replay requires --fixture")?)
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(128 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 128 * 1024 * 1024 {
        return Err("fixture exceeds 128 MiB".into());
    }
    let mut input = Cursor::new(bytes);
    let format = HelloReply::read(&mut input).map_err(|e| e.to_string())?;
    if format.fps == 0 {
        return Err("fixture needs a nonzero rate".into());
    }
    let mut frames = Vec::new();
    while let Some(message) = read_message(&mut input).map_err(|e| e.to_string())? {
        if let Message::Video {
            keyframe, payload, ..
        } = message
        {
            frames.push(EncodedFrame {
                pts_us: 0,
                keyframe,
                payload,
            });
        }
    }
    if !frames.first().is_some_and(|frame| frame.keyframe) {
        return Err("fixture must start with a keyframe".into());
    }
    let server = Arc::new(
        StreamServer::bind_with_format(
            port,
            token.clone(),
            format.codec,
            (format.width, format.height),
            format.fps,
        )
        .map_err(|e| e.to_string())?,
    );
    let sink = NetworkSink::new(server.clone());
    if let Some(serial) = serial {
        remotif_screen::session::launch_on_tv(
            Some(&serial),
            &local_ipv4(),
            server.local_addr().port(),
            &token,
        )?;
    }
    let started = Instant::now();
    let interval = Duration::from_secs_f64(1.0 / f64::from(format.fps));
    let mut due = Instant::now();
    let mut report_at = Instant::now();
    let mut frame_index = 0;
    let mut last = LinkSnapshot::default();
    while started.elapsed() < Duration::from_secs(seconds) {
        if report_at.elapsed() >= Duration::from_secs(1) {
            let now = server.snapshot();
            print_link_line(&now, &last);
            last = now;
            report_at = Instant::now();
        }
        if !sink.ready_to_encode() {
            std::thread::sleep(Duration::from_millis(1));
            continue;
        }
        if sink.wants_keyframe() {
            frame_index = 0;
        }
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        let mut frame = frames[frame_index].clone();
        frame.pts_us = started.elapsed().as_micros() as u64;
        sink.submit(frame);
        frame_index = (frame_index + 1) % frames.len();
        due = (due + interval).max(Instant::now());
    }
    let final_stats = server.snapshot();
    println!(
        "replay: {} connects, {} sent, {} encoded drops",
        final_stats.connects, final_stats.frames_sent, final_stats.frames_dropped
    );
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn replay(_args: &[String]) -> Result<(), String> {
    Err("fixture replay requires Windows".into())
}

/// `1920x1080@60` as (width, height, Hz).
#[cfg(target_os = "windows")]
fn parse_mode(text: &str) -> Option<(u32, u32, u32)> {
    let (size, hz) = text.split_once('@')?;
    let (width, height) = size.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?, hz.parse().ok()?))
}

/// An adb network serial is `host:port`; the picture API wants the host.
#[cfg(target_os = "windows")]
fn tv_address_from_serial(serial: &str) -> Option<String> {
    if serial.starts_with("emulator-") || serial.contains('/') {
        return None;
    }
    let host = serial
        .rsplit_once(':')
        .map(|(host, _)| host)
        .unwrap_or(serial);
    (!host.is_empty()).then(|| host.to_owned())
}

#[cfg(not(target_os = "windows"))]
fn mirror(_args: &[String]) -> Result<(), String> {
    Err("mirror is Windows only".into())
}

#[cfg(target_os = "windows")]
fn print_link_line(snapshot: &LinkSnapshot, previous: &LinkSnapshot) {
    let fps = snapshot
        .last_stats
        .map(|stats| stats.fps)
        .unwrap_or_default();
    let decode_ms = snapshot
        .last_stats
        .map(|stats| stats.decode_ms_p50)
        .unwrap_or_default();
    let queue = snapshot
        .last_stats
        .map(|stats| stats.queue_depth)
        .unwrap_or_default();
    let sent_this_second = snapshot.frames_sent.saturating_sub(previous.frames_sent);
    println!(
        "{}  sent/s {}  total {}  dropped {}  idr {}  TV fps {}  decode {} ms  queue {}",
        if snapshot.connected {
            "connected"
        } else {
            "waiting  "
        },
        sent_this_second,
        snapshot.frames_sent,
        snapshot.frames_dropped,
        snapshot.idr_requests,
        fps,
        decode_ms,
        queue
    );
}

/// The PC's LAN address the TV can dial. A connected UDP socket asks the
/// routing table without sending a packet.
#[cfg(target_os = "windows")]
fn local_ipv4() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| {
            socket.connect("8.8.8.8:80")?;
            socket.local_addr()
        })
        .map(|address| address.ip().to_string())
        .unwrap_or_else(|_| {
            eprintln!("remotif-screen-cli: could not determine a LAN address; pass --host");
            "127.0.0.1".into()
        })
}

#[cfg(target_os = "windows")]
fn generate_token() -> String {
    let state = std::collections::hash_map::RandomState::new();
    let mut hasher = state.build_hasher();
    std::process::id().hash(&mut hasher);
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        .hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

#[cfg(target_os = "windows")]
fn probe_capture(args: &[String]) -> Result<(), String> {
    let common = parse_common(
        args,
        |arg| {
            matches!(
                arg,
                "--monitor"
                    | "--stable-id"
                    | "--seconds"
                    | "--fps"
                    | "--bitrate"
                    | "--keyframe-seconds"
                    | "--no-cursor"
                    | "--codec"
            )
        },
        |_, _, _, _| Ok(false),
    )?;
    let config = common.config()?;
    let target = remotif_screen::monitor_identity::resolve_selector(&config.monitor)?;
    let device = remotif_screen::capture::CaptureDevice::create()?;
    let mut source =
        remotif_screen::capture::CaptureSource::start(&device, &target, config.show_cursor)?;
    let seconds = common.seconds.max(1);
    let started = Instant::now();
    let mut frames = 0u64;
    while started.elapsed() < Duration::from_secs(seconds) {
        if source.newest_frame(&device)?.is_some() {
            frames += 1;
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    let arrivals = source.arrivals();
    let (gap_p50, gap_p95) = remotif_screen::sink::percentiles(&source.arrival_gaps());
    println!(
        "capture-only: {} arrivals, {} consumed in {seconds}s = {:.1} fps; callback gaps p50/p95 {} / {} us",
        arrivals,
        frames,
        arrivals as f64 / seconds as f64,
        gap_p50,
        gap_p95
    );
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn probe_capture(_args: &[String]) -> Result<(), String> {
    Err("capture probing is Windows only".into())
}

#[cfg(target_os = "windows")]
fn fake_receiver(args: &[String]) -> Result<(), String> {
    let mut host = "127.0.0.1".to_string();
    let mut port = DEFAULT_PORT;
    let mut token = None;
    let mut seconds = 10u64;
    let mut out = None;
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        index += 1;
        match arg {
            "--host" => host = take_value(args, &mut index, "--host")?,
            "--port" => {
                port = take_value(args, &mut index, "--port")?
                    .parse()
                    .map_err(|_| "--port must be a number".to_string())?
            }
            "--token" => token = Some(take_value(args, &mut index, "--token")?),
            "--seconds" => {
                seconds = take_value(args, &mut index, "--seconds")?
                    .parse()
                    .map_err(|_| "--seconds must be a number".to_string())?
            }
            "--out" => out = Some(take_value(args, &mut index, "--out")?),
            other => return Err(format!("unknown fake-receiver argument '{other}'")),
        }
    }
    let token = token.ok_or("fake-receiver needs --token")?;
    let address = format!("{host}:{port}");
    let address = address
        .parse()
        .map_err(|_| format!("invalid address '{address}'"))?;

    let mut receiver = remotif_screen::fake_receiver::FakeReceiver::connect(address, token)?;
    receiver.set_read_timeout(Duration::from_millis(250))?;
    let started = Instant::now();
    let mut file = out
        .as_deref()
        .map(std::fs::File::create)
        .transpose()
        .map_err(|error| error.to_string())?;
    let mut frames = 0u64;
    let mut keyframes = 0u64;
    let mut bytes = 0u64;
    let mut last = started;
    let mut frames_at_last = 0u64;
    while started.elapsed() < Duration::from_secs(seconds) {
        match receiver.read() {
            Ok(Some(remotif_screen::protocol::Message::Video {
                keyframe, payload, ..
            })) => {
                frames += 1;
                if keyframe {
                    keyframes += 1;
                }
                bytes += payload.len() as u64;
                if let Some(file) = file.as_mut() {
                    use std::io::Write;
                    file.write_all(&payload)
                        .map_err(|error| error.to_string())?;
                }
            }
            Ok(Some(_)) => {}
            Ok(None) => break,
            Err(_) => {}
        }
        if last.elapsed() >= Duration::from_secs(1) {
            let fps = frames.saturating_sub(frames_at_last) as u32;
            frames_at_last = frames;
            // A real TV reports its decoder pacing once a second; the fake
            // receiver reports the rate it is receiving.
            let _ = receiver.send_stats(remotif_screen::protocol::ReceiverStats {
                fps,
                decode_ms_p50: 0,
                queue_depth: 0,
            });
            println!(
                "fake receiver: {frames} frames ({keyframes} keyframes), {} KB",
                bytes / 1024
            );
            last = Instant::now();
        }
    }
    println!(
        "fake receiver: {frames} frames ({keyframes} keyframes), {bytes} bytes in {:.1}s",
        started.elapsed().as_secs_f32()
    );
    Ok(())
}
