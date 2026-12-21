//! One owned FFmpeg decoder, two bounded OS pipes, one replaceable output frame.
use crate::live_preview::{PreviewFrame, PreviewStatus};
use std::{
    io::{BufReader, Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tvadb::mirror;

#[derive(Debug)]
pub struct Decoded {
    pub frames: usize,
    pub retune: Option<usize>,
}
/// No console window on Windows. On Linux the helper (adb, ffmpeg) also dies with the app, so a
/// crashed or killed Remotif never leaves an `adb shell` holding the TV's mirror server open.
pub fn hidden(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: prctl is async-signal-safe and touches only the forked child.
        unsafe {
            command.pre_exec(|| {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    let _ = command;
}
pub fn decode(
    executable: &Path,
    mut stream: impl Read + Send + 'static,
    cancel: Arc<AtomicBool>,
    level: usize,
    interrupt_source: impl FnOnce(),
    publish: impl Fn(PreviewFrame) + Send + 'static,
) -> Result<Decoded, String> {
    // Validate the transport header before launching or allocating decoder buffers.
    mirror::read_stream_header(&mut stream).map_err(|e| format!("Video header: {e}"))?;
    if cancel.load(Ordering::SeqCst) {
        return Err("Mirroring cancelled.".into());
    }
    let mut command = Command::new(executable);
    command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-max_alloc",
            "16777216",
            "-threads",
            "1",
            "-flags",
            "low_delay",
            "-max_pixels",
            "2073600",
            "-probesize",
            "32",
            "-analyzeduration",
            "0",
            "-f",
            "h264",
            "-i",
            "pipe:0",
            "-an",
            "-sn",
            "-threads",
            "1",
            "-fps_mode",
            "passthrough",
            "-c:v",
            "ppm",
            "-f",
            "image2pipe",
            "-flush_packets",
            "1",
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hidden(&mut command);
    let mut child = command
        .spawn()
        .map_err(|_| "The local video decoder could not start.")?;
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let errors = child.stderr.take().unwrap();
    let errors = std::thread::spawn(move || {
        // Keep diagnostics bounded, but keep draining stderr so a noisy
        // decoder cannot block on a full pipe.
        let mut errors = errors;
        let mut bytes = Vec::new();
        let mut chunk = [0; 2048];
        while let Ok(count) = errors.read(&mut chunk) {
            if count == 0 { break; }
            let keep = count.min(8192usize.saturating_sub(bytes.len()));
            bytes.extend_from_slice(&chunk[..keep]);
        }
        bytes
    });
    let desired = Arc::new(AtomicUsize::new(level));
    let wanted = desired.clone();
    let input_cancel = cancel.clone();
    let writer = std::thread::spawn(move || -> Result<(), String> {
        // A successful lower quality is sticky for this desktop session.
        // Blindly probing upward every 30s oscillates on encoder-limited TVs
        // and eventually exhausts the restart budget.
        let mut adaptive = mirror::Adaptation::new(level, Instant::now());
        while !input_cancel.load(Ordering::SeqCst) {
            let packet =
                mirror::read_packet(&mut stream).map_err(|e| format!("Video packet: {e}"))?;
            let Some(packet) = packet else {
                break;
            };
            if let Some(pts) = packet.pts
                && let Some(next) = adaptive.observe(pts, Instant::now()).filter(|next| *next > level)
            {
                wanted.store(next, Ordering::SeqCst);
                break;
            }
            input
                .write_all(&packet.bytes)
                .map_err(|_| "Video decoder input closed.")?;
            input.flush().map_err(|_| "Video decoder input closed.")?;
        }
        Ok(())
    });
    let progress = Arc::new(Mutex::new(Instant::now()));
    let output_progress = progress.clone();
    let has_frame = Arc::new(AtomicBool::new(false));
    let output_has_frame = has_frame.clone();
    let output_cancel = cancel.clone();
    let reader = std::thread::spawn(move || -> Result<usize, String> {
        let mut output = BufReader::with_capacity(64 * 1024, output);
        let mut count = 0;
        while let Some((width, height, rgba)) =
            mirror::read_ppm(&mut output).map_err(|e| format!("Decoded frame: {e}"))?
        {
            if output_cancel.load(Ordering::SeqCst) {
                break;
            }
            count += 1;
            output_has_frame.store(true, Ordering::SeqCst);
            let now = Instant::now();
            let interval = now.saturating_duration_since(*output_progress.lock().unwrap());
            *output_progress.lock().unwrap() = now;
            let samples = rgba.chunks_exact(4).step_by(16);
            let mut black = 0;
            let mut sampled = 0;
            for pixel in samples {
                sampled += 1;
                if pixel[..3].iter().all(|v| *v < 12) {
                    black += 1;
                }
            }
            publish(PreviewFrame {
                id: count as u64,
                width,
                height,
                rgba: rgba.into(),
                status: if sampled > 0 && black * 100 > sampled * 98 {
                    PreviewStatus::MostlyBlack
                } else {
                    PreviewStatus::Live
                },
                latency: interval,
            }); // Local frame interval; never claimed as end-to-end latency.
        }
        Ok(count)
    });
    let mut failure = None;
    let status = loop {
        if cancel.load(Ordering::SeqCst)
            || desired.load(Ordering::SeqCst) != level
            // scrcpy may emit nothing while the TV picture is unchanged.
            // Bound startup, but do not restart a healthy static picture.
            || (!has_frame.load(Ordering::SeqCst)
                && progress.lock().unwrap().elapsed() > Duration::from_secs(5))
        {
            if !cancel.load(Ordering::SeqCst)
                && desired.load(Ordering::SeqCst) == level
                && !has_frame.load(Ordering::SeqCst)
                && progress.lock().unwrap().elapsed() > Duration::from_secs(5)
            {
                failure = Some("No decoded frames arrived for five seconds.");
            }
            let _ = child.kill();
            break child.wait();
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => {
                let _ = child.kill();
                failure = Some("Video decoder ended unexpectedly.");
                break child.wait();
            }
        }
    };
    interrupt_source(); // Wake a partial TCP packet read before joining its input worker.
    // Only this function's process handle is killed/reaped. Closing pipes unblocks both workers.
    let input_result = writer.join().map_err(|_| "Video input worker stopped.")?;
    let output_result = reader.join().map_err(|_| "Video output worker stopped.")?;
    let error = errors.join().unwrap_or_default();
    let next = desired.load(Ordering::SeqCst);
    if cancel.load(Ordering::SeqCst) {
        return Err("Mirroring cancelled.".into());
    }
    if next != level {
        return Ok(Decoded {
            // Killing for a retune can interrupt a PPM payload. It is an
            // expected teardown artifact, not a reason to reset quality.
            frames: output_result.unwrap_or_default(),
            retune: Some(next),
        });
    }
    if let Some(failure) = failure {
        return Err(failure.into());
    }
    input_result?;
    let frames = output_result?;
    if frames == 0 || !status.is_ok_and(|s| s.success()) {
        // Diagnostic is bounded and stays out of user-facing text (which must not leak addresses).
        eprintln!("Local FFmpeg decoder: {}", String::from_utf8_lossy(&error));
        return Err("The video decoder could not read this stream.".into());
    }
    Ok(Decoded {
        frames,
        retune: None,
    })
}

#[cfg(all(test, unix))]
mod recovery_tests {
    use super::*;
    use std::{io::Cursor, os::unix::fs::PermissionsExt};

    /// Writes an executable decoder stand-in and waits until it can be exec'd. Another test
    /// thread forking while this file is open for writing makes exec fail with ETXTBSY
    /// ("text file busy") until that child has exec'd, so the first spawn can race.
    fn script(name: &str, body: &[u8]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        for _ in 0..200 {
            match Command::new(&path).stdin(Stdio::null()).stdout(Stdio::null()).spawn() {
                Ok(mut child) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return path;
                }
                Err(e) if e.raw_os_error() == Some(26) => std::thread::sleep(Duration::from_millis(10)),
                Err(e) => panic!("decoder stand-in cannot start: {e}"),
            }
        }
        panic!("decoder stand-in stayed busy");
    }

    // A retune intentionally terminates output mid-PPM. That must remain a
    // quality change rather than being misreported as a broken decoder.
    #[test]
    fn retune_survives_partial_output_frame() {
        struct Delayed(Cursor<Vec<u8>>);
        impl Read for Delayed {
            fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
                if self.0.position() >= 13 { std::thread::sleep(Duration::from_millis(25)); }
                self.0.read(bytes)
            }
        }
        let script = script("remotif-partial-decoder", b"#!/usr/bin/python3\nimport os, time\nos.write(1, b'P6\\n1 1\\n255\\n'+bytes([0]))\nwhile os.read(0, 4096): pass\ntime.sleep(20)\n");
        let mut wire = vec![0];
        wire.extend_from_slice(b"h264");
        wire.extend_from_slice(&1u32.to_be_bytes());
        wire.extend_from_slice(&1u32.to_be_bytes());
        for _ in 0..40 {
            wire.extend_from_slice(&0u64.to_be_bytes());
            wire.extend_from_slice(&1u32.to_be_bytes());
            wire.push(0);
        }
        let result = decode(&script, Delayed(Cursor::new(wire)), Arc::new(AtomicBool::new(false)), 0, || {}, |_| {});
        let _ = std::fs::remove_file(script);
        assert_eq!(result.expect("retune must take precedence over interrupted output").retune, Some(1));
    }
    #[test]
    fn quiet_picture_does_not_kill_decoder_after_five_seconds() {
        struct Quiet { bytes: Cursor<Vec<u8>>, waited: bool }
        impl Read for Quiet {
            fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
                if self.bytes.position() == self.bytes.get_ref().len() as u64 && !self.waited {
                    self.waited = true;
                    std::thread::sleep(Duration::from_millis(5300));
                }
                self.bytes.read(bytes)
            }
        }
        let script = script("remotif-quiet-decoder", b"#!/usr/bin/python3\nimport os\nos.write(1, b'P6\\n1 1\\n255\\n'+bytes([1, 2, 3]))\nwhile os.read(0, 4096): pass\n");
        let mut wire = vec![0];
        wire.extend_from_slice(b"h264");
        wire.extend_from_slice(&1u32.to_be_bytes());
        wire.extend_from_slice(&1u32.to_be_bytes());
        let result = decode(&script, Quiet { bytes: Cursor::new(wire), waited: false }, Arc::new(AtomicBool::new(false)), 0, || {}, |_| {});
        let _ = std::fs::remove_file(script);
        assert_eq!(result.expect("a quiet picture must stay connected").frames, 1);
    }

}
