//! Shared, device-bound live TV operations used by both the Remotif desktop app and the
//! phone bridge.
//!
//! - [`design`] writes whole-Home launcher design documents (`Settings.Global remotif_design`).
//! - [`home`] patches the v4 live Home layout (`remotif_home`) underneath a design.
//! - [`routines`] changes animation scale and the screensaver switch.
//! - [`settings`] holds the exact setting/owner/recovery primitives.
//!
//! Home/design/settings operations keep an exact, physical-TV-bound backup of the previous values (or their
//! absence) before the first change, verifies each value after writing, and refuses to
//! proceed when another actor changed the TV in between. The desktop app and the bridge
//! therefore share one implementation and, when they are given the same recovery root, one
//! recovery record.

pub mod calendar;
pub mod design;
pub mod hardware;
pub mod media;
pub mod home;
pub mod routines;
pub mod settings;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use tvadb::Transport;

pub use settings::{Adb, load_record, owner_with, read_setting_with, save_record, saved_setting,
    write_setting_with};

/// Recovery records live in the computer's Remotif data folder, exactly where the desktop
/// keeps them. `safe_name` keeps a transport address usable as a folder name.
pub fn recovery_path(root: &Path, device: &str, kind: &str) -> PathBuf {
    root.join("live-recovery-v1")
        .join(safe_name(device))
        .join(format!("{kind}.json"))
}

pub fn safe_name(device: &str) -> String {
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

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

/// One selected TV behind any media transport (desktop ADB, bridge ADB, or a test fake).
pub struct Tv<T: Transport> {
    pub transport: T,
    pub device: String,
    /// Local folder for pushed long values.
    pub scratch: PathBuf,
}

impl<T: Transport> Tv<T> {
    pub fn new(transport: T, device: impl Into<String>, scratch: PathBuf) -> Self {
        Self {
            transport,
            device: device.into(),
            scratch,
        }
    }

    pub fn adb(&mut self, args: &[&str]) -> Result<String, String> {
        let mut argv = vec![
            "-P".to_string(),
            tvadb::SERVER_PORT.to_string(),
            "-s".into(),
            self.device.clone(),
        ];
        argv.extend(args.iter().map(|s| s.to_string()));
        String::from_utf8(self.transport.run(&argv)?)
            .map(|s| s.trim().to_string())
            .map_err(|_| "The TV returned unreadable text.".into())
    }

    pub fn owner(&mut self) -> Result<Value, String> {
        let device = self.device.clone();
        settings::owner_with(&device, &mut |args| self.adb(args))
    }

    pub fn installed(&mut self) -> Result<bool, String> {
        let listed = self.adb(&[
            "shell",
            "pm",
            "list",
            "packages",
            "--user",
            "0",
            tvadb::LAUNCHER,
        ])?;
        Ok(listed
            .lines()
            .any(|line| line.trim() == format!("package:{}", tvadb::LAUNCHER)))
    }

    pub fn launcher_version(&mut self) -> Result<u64, String> {
        let dump = self.adb(&["shell", "dumpsys", "package", tvadb::LAUNCHER])?;
        Ok(version_code(&dump))
    }

    pub fn read_setting(
        &mut self,
        namespace: &str,
        key: &str,
        max: usize,
    ) -> Result<Option<String>, String> {
        settings::read_setting_with(&mut |args| self.adb(args), namespace, key, max)
    }

    /// Read one setting with `settings get`; an absent key reads as `None`.
    pub fn get_setting(
        &mut self,
        namespace: &str,
        key: &str,
        max: usize,
    ) -> Result<Option<String>, String> {
        settings::get_setting_with(&mut |args| self.adb(args), namespace, key, max)
    }

    pub fn write_setting(
        &mut self,
        namespace: &str,
        key: &str,
        value: &Option<String>,
    ) -> Result<(), String> {
        settings::write_setting_with(&mut |args| self.adb(args), namespace, key, value)
    }

    pub fn wake(&mut self) {
        let _ = self.adb(&["shell", "input", "keyevent", "KEYCODE_WAKEUP"]);
    }

    pub fn open_home(&mut self) -> bool {
        self.adb(&["shell", "am", "start", "-n", &tvadb::activity()])
            .is_ok_and(|output| !output.to_ascii_lowercase().contains("error"))
    }

    pub fn installed_packages(&mut self) -> Result<Vec<String>, String> {
        let output = self.adb(&["shell", "pm", "list", "packages", "--user", "0"])?;
        Ok(output
            .lines()
            .filter_map(|line| line.trim().strip_prefix("package:"))
            .map(str::to_owned)
            .collect())
    }
}

/// Installed versionCode from `dumpsys package`, or 0 when none is reported.
pub fn version_code(dump: &str) -> u64 {
    dump.split_whitespace()
        .find_map(|part| {
            part.strip_prefix("versionCode=")
                .and_then(|v| v.parse().ok())
        })
        .unwrap_or(0)
}

/// Ephemeral sanitized usage cache delivery; never writes authored design/Home state.
pub mod ai_usage;
