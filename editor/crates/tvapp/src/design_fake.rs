//! Recorded design-capable TV for the headless desktop E2E matrix.
//!
//! The shared design engine in `remotif_live::design` is transport-bound. This
//! module supplies one deterministic, in-memory TV so the real Designer Apply,
//! Undo, Classic-Home and rebase paths can run end to end without any ADB I/O.
//! It is only compiled for tests or the headless development binary, and it is
//! inert until [`activate`] is called, so normal `--headless`/`--capture` runs
//! keep using the native transport.
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use tvadb::Transport;

#[derive(Default)]
pub struct TvState {
    pub global: BTreeMap<String, String>,
    pub secure: BTreeMap<String, String>,
    pub files: BTreeMap<String, String>,
    pub version: u64,
    pub installed: bool,
    pub serial: String,
    pub calls: Vec<Vec<String>>,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static TV: Mutex<Option<TvState>> = Mutex::new(None);

/// The fake TV is process-global, so tests that activate it must not overlap.
#[cfg(test)]
static TEST_LOCK: Mutex<()> = Mutex::new(());
#[cfg(test)]
pub fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn lock() -> std::sync::MutexGuard<'static, Option<TvState>> {
    TV.lock().expect("design fake")
}

/// Start from a clean Remotif Home 5 TV with no active design.
pub fn activate(version: u64) {
    let mut tv = TvState {
        version,
        installed: true,
        serial: "E2E-SERIAL-1".into(),
        ..Default::default()
    };
    tv.global.insert("adb_enabled".into(), "1".into());
    tv.global.insert("remotif_home".into(), "7b7d".into());
    tv.secure.insert("android_id".into(), "e2e".into());
    *lock() = Some(tv);
    ACTIVE.store(true, Ordering::SeqCst);
}

/// Remove a previous run's exact design backup for this fake TV so the matrix
/// always starts from a known history.
pub fn reset_recovery(device: &str) {
    let path = crate::tv_controls::recovery_path(device, crate::design_home::RECOVERY_KIND);
    let _ = std::fs::remove_file(path);
    crate::designs_current::reset_workspace_recovery(device);
}

pub fn deactivate() {
    ACTIVE.store(false, Ordering::SeqCst);
    *lock() = None;
}

pub fn active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// Current raw design hex value, or None for the classic Home.
pub fn design() -> Option<String> {
    lock()
        .as_ref()
        .and_then(|tv| tv.global.get(tvadb::design::SETTING).cloned())
}

/// Current `secure screensaver_components` value.
pub fn dream() -> Option<String> {
    lock()
        .as_ref()
        .and_then(|tv| tv.secure.get("screensaver_components").cloned())
}

/// Simulate a person changing the screensaver outside Remotif, which is what
/// used to make every later Design Apply fail behind the outside-change guard.
pub fn change_screensaver_outside(value: &str) {
    if let Some(tv) = lock().as_mut() {
        tv.secure
            .insert("screensaver_components".into(), value.into());
    }
}

pub fn set_launcher_version(version: u64) {
    if let Some(tv) = lock().as_mut() {
        tv.version = version;
    }
}

pub fn set_serial(serial: &str) {
    if let Some(tv) = lock().as_mut() {
        tv.serial = serial.into();
    }
}

pub fn calls() -> Vec<Vec<String>> {
    lock().as_ref().map(|tv| tv.calls.clone()).unwrap_or_default()
}

fn table<'a>(tv: &'a mut TvState, namespace: &str) -> &'a mut BTreeMap<String, String> {
    if namespace == "global" {
        &mut tv.global
    } else {
        &mut tv.secure
    }
}

fn run_fake(args: &[String]) -> Result<Vec<u8>, String> {
    let mut guard = lock();
    let tv = guard.as_mut().ok_or("design fake is not active")?;
    let a = args
        .iter()
        .skip_while(|a| *a != "shell" && *a != "push")
        .map(String::as_str)
        .collect::<Vec<_>>();
    tv.calls.push(a.iter().map(|s| s.to_string()).collect());
    let out = match a.as_slice() {
        ["shell", "am", "get-current-user"] => "0".into(),
        ["shell", "getprop", "ro.serialno"] => tv.serial.clone(),
        ["shell", "getprop", "ro.product.manufacturer"] => "Sony".into(),
        ["shell", "getprop", "ro.product.model"] => "BRAVIA E2E".into(),
        ["shell", "pm", "list", "packages", "--user", "0", _] => {
            if tv.installed {
                format!("package:{}", tvadb::LAUNCHER)
            } else {
                String::new()
            }
        }
        ["shell", "dumpsys", "package", _] => {
            format!(
                "  versionCode={} minSdk=26 targetSdk=34",
                tv.version
            )
        }
        ["shell", "settings", "list", namespace] => {
            let namespace = namespace.to_string();
            table(tv, &namespace)
                .iter()
                .map(|(k, v)| format!("{k}={v}\n"))
                .collect()
        }
        ["shell", "settings", "get", namespace, key] => {
            let namespace = namespace.to_string();
            table(tv, &namespace)
                .get(*key)
                .cloned()
                .unwrap_or_else(|| "null".into())
        }
        ["shell", "settings", "put", namespace, key, value] => {
            let value = if let Some(file) = value
                .strip_prefix("\"$(cat ")
                .and_then(|v| v.strip_suffix(")\""))
            {
                tv.files.get(file).cloned().ok_or("no such file")?
            } else {
                value.trim_matches('\'').replace("'\\''", "'")
            };
            let (namespace, key) = (namespace.to_string(), key.to_string());
            table(tv, &namespace).insert(key, value);
            String::new()
        }
        ["shell", "settings", "delete", namespace, key] => {
            let (namespace, key) = (namespace.to_string(), key.to_string());
            table(tv, &namespace).remove(&key);
            String::new()
        }
        ["push", local, remote] => {
            let text = std::fs::read_to_string(local).map_err(|e| e.to_string())?;
            tv.files.insert(remote.to_string(), text);
            String::new()
        }
        ["shell", "rm", "-f", remote] => {
            tv.files.remove(*remote);
            String::new()
        }
        ["shell", "input", "keyevent", _] | ["shell", "am", "start", "-n", _] => String::new(),
        // The Remotif launcher is the resumed (owned) renderer on this fake TV.
        ["shell", "dumpsys", "activity", "activities"] => {
            "  mResumedActivity: ActivityRecord{1 u0 dev.remotif.launcher/com.gathin.tvhome.MainActivity t1}".into()
        }
        other => return Err(format!("design fake: unexpected command {other:?}")),
    };
    Ok(out.into_bytes())
}

/// A transport that delegates to the recorded TV while active, then to ADB.
/// Both the headless matrix and the normal binary use the same type so the
/// engine binding stays identical; only the activation flag selects the fake.
pub struct DesignTransport {
    native: crate::native::NativeTransport,
    fake: bool,
}

impl DesignTransport {
    pub fn new() -> Self {
        Self {
            native: crate::native::NativeTransport::new(),
            fake: active(),
        }
    }
}

impl Transport for DesignTransport {
    fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
        if self.fake {
            run_fake(args)
        } else {
            self.native.run(args)
        }
    }
}
