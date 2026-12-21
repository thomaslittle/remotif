//! Explicit, local-only phone bridge lifecycle for the desktop app.
//!
//! The desktop never starts the bridge by itself. This module only launches
//! the standalone `remotifd` binary for the TV that is already selected in
//! Remotif, with a fresh pairing token for that run. It inherits the same adb
//! executable and adb server port as the desktop, so both see one device list.

use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_PORT: u16 = 8787;
const PORT_SEARCH_LIMIT: u16 = 20;

pub struct PhoneBridge {
    child: Option<Child>,
    token: String,
    port: u16,
    link: Option<String>,
    device: Option<String>,
    error: Option<String>,
    started: Option<Instant>,
    log: PathBuf,
}

impl Default for PhoneBridge {
    fn default() -> Self {
        Self {
            child: None,
            token: new_token(),
            port: DEFAULT_PORT,
            link: None,
            device: None,
            error: None,
            started: None,
            log: data_dir().join("bridge.log"),
        }
    }
}

impl PhoneBridge {
    pub fn running(&self) -> bool {
        self.child.is_some()
    }

    pub fn link(&self) -> Option<&str> {
        self.link.as_deref()
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The exact adb transport the running bridge was started for.
    pub fn device(&self) -> Option<&str> {
        self.device.as_deref()
    }

    pub fn uptime(&self) -> Option<Duration> {
        self.started.map(|at| at.elapsed())
    }

    /// Starts one bridge process for `device`. Any previous process is stopped
    /// first so a switched TV cannot keep answering with the old selection.
    pub fn start(&mut self, device: &str) -> Result<(), String> {
        self.stop();
        if device.trim().is_empty() || device.contains(['\0', '\n', '\r']) {
            return Err("Select the connected TV before starting the phone bridge.".into());
        }
        if let Some(reason) = self.access_error() {
            return Err(reason);
        }
        let executable = bridge_executable()
            .ok_or("The phone bridge component is missing. Rebuild Remotif, then try again.")?;
        let web =
            web_dir().ok_or("The phone web app is missing. Build the web app, then try again.")?;
        let adb = crate::native::adb_executable();
        if !adb.is_file() {
            return Err(
                "TV connection tools are missing. Re-extract the complete portable package and reopen Remotif. Source builds need the documented dependency staging step."
                    .into(),
            );
        }
        std::fs::create_dir_all(data_dir())
            .map_err(|_| "The phone bridge folder could not be created.".to_string())?;
        let log = std::fs::File::create(&self.log)
            .map_err(|_| "The phone bridge log could not be created.".to_string())?;
        let errors = log
            .try_clone()
            .map_err(|_| "The phone bridge log could not be created.".to_string())?;

        self.token = new_token();
        self.port = free_port(DEFAULT_PORT)?;
        let host = lan_ip()
            .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
            .to_string();
        let link = format!("http://{host}:{}/#token={}", self.port, self.token);

        let mut command = Command::new(&executable);
        command
            .arg("--bind")
            .arg("0.0.0.0")
            .arg("--port")
            .arg(self.port.to_string())
            .arg("--token")
            .arg(&self.token)
            .arg("--device")
            .arg(device)
            .arg("--adb")
            .arg(&adb)
            .arg("--web-dir")
            .arg(&web)
            .arg("--data-dir")
            .arg(data_dir())
            .arg("--recovery-dir")
            .arg(crate::native::data())
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(errors));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No console window: the bridge is an explicit child of the app.
            command.creation_flags(0x08000000);
        }
        let child = command.spawn().map_err(|error| {
            format!(
                "The phone bridge could not start: {error}. See {}.",
                self.log.display()
            )
        })?;

        let mut bridge_log = std::fs::OpenOptions::new()
            .append(true)
            .open(&self.log)
            .ok();
        if let Some(file) = bridge_log.as_mut() {
            let _ = writeln!(
                file,
                "Remotif desktop started the bridge for {device} on port {}",
                self.port
            );
        }

        self.child = Some(child);
        self.link = Some(link);
        self.device = Some(device.to_string());
        self.started = Some(Instant::now());
        self.error = None;
        Ok(())
    }

    /// Reaps a bridge that exited on its own, keeping the failure visible.
    pub fn poll(&mut self) {
        let Some(child) = self.child.as_mut() else {
            return;
        };
        match child.try_wait() {
            Ok(Some(status)) => {
                let code = status
                    .code()
                    .map(|code| format!("exit code {code}"))
                    .unwrap_or_else(|| "a signal".to_string());
                self.child = None;
                self.link = None;
                self.device = None;
                self.started = None;
                self.error = Some(format!(
                    "The phone bridge stopped unexpectedly ({code}). See {}.",
                    self.log.display()
                ));
            }
            Ok(None) => {}
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                self.child = None;
                self.link = None;
                self.device = None;
                self.started = None;
                self.error = Some("The phone bridge status could not be read.".into());
            }
        }
    }

    /// Stops the child and waits briefly so the port is released before a
    /// restart or quit. No TV state is touched by stopping the bridge.
    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.link = None;
        self.device = None;
        self.started = None;
    }

    fn access_error(&self) -> Option<String> {
        let access = crate::runtime::review_access();
        if access != crate::runtime::DeviceAccess::Full {
            return Some("The phone bridge is unavailable in development review mode.".into());
        }
        if crate::e2e::enabled() {
            return Some("The phone bridge is unavailable during scripted UI runs.".into());
        }
        None
    }
}

impl Drop for PhoneBridge {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn data_dir() -> PathBuf {
    crate::native::data().join("bridge")
}

fn bridge_executable() -> Option<PathBuf> {
    let filename = format!("remotifd{}", std::env::consts::EXE_SUFFIX);
    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os("REMOTIFD_BIN") {
        candidates.push(PathBuf::from(path));
    }
    let exe = std::env::current_exe().ok();
    if let Some(dir) = exe.as_deref().and_then(Path::parent) {
        candidates.push(dir.join(&filename));
        candidates.push(dir.join("platform-tools").join(&filename));
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for profile in ["debug", "release"] {
        candidates.push(
            manifest
                .join("..")
                .join("..")
                .join("target")
                .join(profile)
                .join(&filename),
        );
    }
    if let Ok(cwd) = std::env::current_dir() {
        for profile in ["debug", "release"] {
            candidates.push(cwd.join("target").join(profile).join(&filename));
            candidates.push(
                cwd.join("editor")
                    .join("target")
                    .join(profile)
                    .join(&filename),
            );
        }
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn web_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os("REMOTIF_WEB_DIR") {
        candidates.push(PathBuf::from(path));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("web"));
        candidates.push(dir.join("web").join("dist"));
        candidates.push(dir.join("..").join("web").join("dist"));
    }
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("web")
            .join("dist"),
    );
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("web").join("dist"));
        candidates.push(cwd.join("..").join("web").join("dist"));
    }
    candidates
        .into_iter()
        .find(|path| path.join("index.html").is_file())
}

fn free_port(preferred: u16) -> Result<u16, String> {
    for offset in 0..PORT_SEARCH_LIMIT {
        let port = preferred.saturating_add(offset);
        if port == 0 {
            continue;
        }
        if TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).is_ok() {
            return Ok(port);
        }
    }
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))
        .map_err(|_| "No local port was available for the phone bridge.".to_string())?;
    listener
        .local_addr()
        .map(|address| address.port())
        .map_err(|_| "No local port was available for the phone bridge.".to_string())
}

/// Best-effort LAN address. No packets are sent: an unconnected UDP socket
/// only asks the OS to pick the outbound interface.
fn lan_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(8, 8, 8, 8), 80)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

/// Short, copyable per-run pairing token, matching the bridge token shape.
fn new_token() -> String {
    use sha2::{Digest, Sha256};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(nanos.to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    hasher.update(b"remotif-desktop-bridge");
    let digest = format!("{:x}", hasher.finalize());
    digest[..20]
        .as_bytes()
        .chunks(4)
        .map(|chunk| String::from_utf8_lossy(chunk).to_uppercase())
        .collect::<Vec<_>>()
        .join("-")
}
