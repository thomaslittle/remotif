//! One second-monitor session, as the desktop app drives it.
//!
//! Everything a UI needs behind one value: the listening socket, the capture and
//! encode pipeline, the TV's picture mode, and the adb launch that puts the TV
//! on the stream. The CLI is a thin wrapper over this; the app will be too.
//!
//! Ordering matters and is encoded here:
//!
//! 1. bind and start listening before the TV is told to connect,
//! 2. settle the picture mode before the first frame is decoded,
//! 3. stop the stream before restoring the picture, so the TV is not reconfigured
//!    mid-frame,
//! 4. always attempt the restore, even when the session failed part way.

use std::sync::Arc;

use crate::config::MirrorConfig;
use crate::pipeline::{self, MediaHandle, MediaReport};
use crate::sender::{LinkSnapshot, NetworkSink, StreamServer};

/// The receiver activity inside the Remotif APK.
pub const TV_ACTIVITY: &str = "dev.remotif.launcher/com.gathin.tvhome.stream.StreamActivity";

/// What a session should do.
#[derive(Clone, Debug)]
pub struct Options {
    pub mirror: MirrorConfig,
    pub port: u16,
    pub token: String,
    /// The computer's LAN address the TV dials.
    pub host: String,
    /// adb serial for a TV already known to adb, when it should be launched.
    pub serial: Option<String>,
    /// Whether to start the receiver over adb.
    pub launch: bool,
    /// The TV's address for picture settings, and its Pre-Shared Key.
    pub tv: Option<String>,
    pub psk: Option<String>,
    /// Switch the TV to its low-latency picture mode for this session.
    pub game_mode: bool,
}

impl Options {
    pub fn new(mirror: MirrorConfig, token: impl Into<String>, host: impl Into<String>) -> Self {
        Self {
            mirror,
            port: 5379,
            token: token.into(),
            host: host.into(),
            serial: None,
            launch: false,
            tv: None,
            psk: None,
            game_mode: false,
        }
    }
}

/// A running session.
pub struct Session {
    server: Arc<StreamServer>,
    media: Option<MediaHandle>,
    picture: Option<(tvadb::picture::Client, tvadb::picture::Snapshot)>,
    launched: bool,
    launch_error: Option<String>,
}

/// What happened when a session stopped.
#[derive(Debug, Default)]
pub struct Stopped {
    pub report: Option<MediaReport>,
    pub picture_restored: bool,
    pub picture_error: Option<String>,
}

impl Session {
    /// Start listening, configure the TV, and stream.
    pub fn start(options: Options) -> Result<Self, String> {
        let source = crate::monitor_identity::resolve_selector(&options.mirror.monitor)?;
        let server = Arc::new(
            StreamServer::bind_with_format(
                options.port,
                options.token.clone(),
                options.mirror.codec.protocol_byte(),
                (source.width, source.height),
                options.mirror.frame_rate as u8,
            )
            .map_err(|error| format!("listen on port {}: {error}", options.port))?,
        );
        let address = server.local_addr();
        let sink = Arc::new(NetworkSink::new(Arc::clone(&server)));
        let media = pipeline::spawn_media(options.mirror, sink)?;

        let picture = match (options.game_mode, options.tv.as_ref()) {
            (true, Some(tv)) => {
                let client = tvadb::picture::Client::new(tv.clone(), options.psk.clone());
                match client.apply_low_latency() {
                    Ok(before) => Some((client, before)),
                    Err(_) => None,
                }
            }
            _ => None,
        };

        // A TV that is already on the receiver does not need the launch to work,
        // so a launch failure is reported rather than fatal.
        let mut launch_error = None;
        if options.launch
            && let Err(error) = launch_on_tv(
                options.serial.as_deref(),
                &options.host,
                address.port(),
                &options.token,
            )
        {
            launch_error = Some(error);
        }

        Ok(Self {
            server,
            media: Some(media),
            picture,
            launched: options.launch && launch_error.is_none(),
            launch_error,
        })
    }

    /// Why the TV could not be started, when adb launch was requested.
    pub fn launch_error(&self) -> Option<&str> {
        self.launch_error.as_deref()
    }

    /// The picture mode the TV was in before this session, when known.
    pub fn picture_from(&self) -> Option<&str> {
        self.picture
            .as_ref()
            .and_then(|(_, before)| before.value("pictureMode"))
    }

    /// Whether the TV asked the session to stop.
    pub fn stop_requested(&self) -> bool {
        self.media.as_ref().is_some_and(MediaHandle::is_finished)
            || self
                .server
                .stop_flag()
                .load(std::sync::atomic::Ordering::Acquire)
    }

    pub fn port(&self) -> u16 {
        self.server.local_addr().port()
    }

    pub fn launched(&self) -> bool {
        self.launched
    }

    pub fn stats(&self) -> LinkSnapshot {
        self.server.snapshot()
    }

    /// Stop streaming and put the TV back as it was.
    pub fn stop(&mut self) -> Result<Stopped, String> {
        let mut stopped = Stopped::default();
        if let Some(media) = self.media.take() {
            stopped.report = Some(media.stop()?);
        }
        if let Some((client, before)) = self.picture.take() {
            match client.restore(&before) {
                Ok(()) => stopped.picture_restored = true,
                Err(error) => stopped.picture_error = Some(error),
            }
        }
        Ok(stopped)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

/// Start the receiver on the TV over adb.
#[cfg(target_os = "windows")]
pub fn launch_on_tv(
    serial: Option<&str>,
    host: &str,
    port: u16,
    token: &str,
) -> Result<(), String> {
    // Wake a sleeping TV. Do not send KEYCODE_HOME: the launcher resumes a
    // moment later and knocks the receiver back to the home screen.
    let _ = adb(serial, &["input", "keyevent", "KEYCODE_WAKEUP"]);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let port = port.to_string();
    let output = adb(
        serial,
        &[
            "shell",
            "am",
            "start",
            "-n",
            TV_ACTIVITY,
            "--es",
            "host",
            host,
            "--ei",
            "port",
            &port,
            "--es",
            "token",
            token,
        ],
    )?;
    if output.contains("Error") || output.contains("does not exist") {
        return Err(format!("the TV refused to start the receiver: {output}"));
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn launch_on_tv(
    _serial: Option<&str>,
    _host: &str,
    _port: u16,
    _token: &str,
) -> Result<(), String> {
    Err("starting the TV receiver is Windows only".into())
}

#[cfg(target_os = "windows")]
fn adb(serial: Option<&str>, args: &[&str]) -> Result<String, String> {
    let mut command = std::process::Command::new("adb");
    if let Some(serial) = serial {
        command.args(["-s", serial]);
    }
    let output = command
        .args(args)
        .output()
        .map_err(|error| format!("run adb: {error}"))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
