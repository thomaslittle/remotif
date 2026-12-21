//! Bridge configuration. Everything is explicit; nothing is read from a
//! credential store, and the LAN token is generated per run unless passed in.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::PathBuf;

use crate::adb;

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: IpAddr,
    pub port: u16,
    pub token: String,
    pub device: Option<String>,
    pub demo: bool,
    pub web_dir: PathBuf,
    pub data_dir: PathBuf,
    /// Exact design/Home/routine recovery records. The desktop and a desktop-started
    /// bridge share this folder so Undo stays available from either surface.
    pub recovery_dir: PathBuf,
    pub adb: Option<PathBuf>,
    /// Explicit scrcpy server artifact for live video (`--scrcpy-server`).
    pub scrcpy: Option<PathBuf>,
}

impl Config {
    pub fn adb_executable(&self) -> PathBuf {
        adb::executable(self.adb.as_deref())
    }

    /// Short, copyable token. Not a secret in the credential sense: it is a
    /// per-run LAN pairing code that the desktop shows and the phone enters.
    pub fn new_token() -> String {
        use sha2::{Digest, Sha256};
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(nanos.to_le_bytes());
        hasher.update(std::process::id().to_le_bytes());
        hasher.update(std::env::consts::OS.as_bytes());
        hasher.update(
            std::env::current_dir()
                .unwrap_or_default()
                .to_string_lossy()
                .as_bytes(),
        );
        let digest = format!("{:x}", hasher.finalize());
        digest[..20]
            .as_bytes()
            .chunks(4)
            .map(|chunk| String::from_utf8_lossy(chunk).to_uppercase())
            .collect::<Vec<_>>()
            .join("-")
    }
}

pub fn default_web_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("REMOTIF_WEB_DIR") {
        return PathBuf::from(path);
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("web"));
        candidates.push(dir.join("web").join("dist"));
        candidates.push(dir.join("..").join("web").join("dist"));
    }
    // Running from the workspace: editor/crates/remotifd -> <repo>/web/dist.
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
        .iter()
        .find(|path| path.join("index.html").is_file())
        .cloned()
        .unwrap_or_else(|| candidates.first().cloned().unwrap_or_default())
}

pub fn default_data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("REMOTIFD_DATA") {
        return PathBuf::from(path);
    }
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
    root.join(tvadb::brand::DATA_FOLDER).join("bridge")
}

/// Best-effort LAN address for the printed pairing URL. No packets are sent:
/// an unconnected UDP socket only asks the OS to pick the outbound interface.
pub fn lan_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(8, 8, 8, 8), 80)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

pub fn host_for(bind: IpAddr) -> String {
    if bind.is_unspecified() {
        lan_ip()
            .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
            .to_string()
    } else if bind.is_loopback() {
        "127.0.0.1".to_string()
    } else {
        bind.to_string()
    }
}
