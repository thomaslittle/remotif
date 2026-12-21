//! Real TV controls: remote keys, animation scales, health reads, captures.
//! Power and factory reset are not offered.
use super::native;
use crate::runtime::{DeviceAccess, ReadStatus, Runtime};
use crate::{
    mirror_input::{self, Point, Size},
    mirroring::State as MirrorState,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tvadb::Transport;

const ANIMATION_SCALES: &[&str] = &["0", "0.25", "0.5", "0.75", "1", "1.5", "2", "5", "10"];

fn adb(device: &str, args: &[&str]) -> Result<String, String> {
    let bytes = adb_raw(device, args)?;
    String::from_utf8(bytes)
        .map(|text| text.trim().to_string())
        .map_err(|_| "The TV returned unreadable text.".into())
}

pub(crate) fn adb_raw(device: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut argv = vec![
        "-P".into(),
        tvadb::SERVER_PORT.to_string(),
        "-s".into(),
        device.into(),
    ];
    argv.extend(args.iter().map(|arg| (*arg).to_string()));
    // Native ADB, or the activated recorded fake TV in tests/headless E2E.
    crate::design_home::design_transport().run(&argv)
}

fn device_of(runtime: &Runtime) -> Result<String, String> {
    let state = runtime.state();
    state
        .selected_device
        .and_then(|index| state.devices.get(index))
        .filter(|tv| tv.state == "device")
        .map(|tv| tv.id.clone())
        .ok_or_else(|| "Connect your TV first. Nothing was changed.".into())
}

pub(crate) fn captures_dir() -> PathBuf {
    native::data().join("captures")
}

fn set_read_status(
    status: &std::sync::Arc<std::sync::Mutex<ReadStatus>>,
    device: Option<String>,
    reading: bool,
    error: Option<String>,
) {
    *status.lock().unwrap() = ReadStatus {
        device,
        reading,
        error,
    };
}

fn selected_read_error(runtime: &Runtime, error: String) -> (Option<String>, String) {
    let state = runtime.state();
    let device = state
        .selected_device
        .and_then(|index| state.devices.get(index).map(|tv| tv.id.clone()));
    (device, error)
}

/// Held until a worker finishes, including early errors. Protects selection and
/// prevents a second live-control worker from overwriting its recovery record.
pub(super) struct MutationGuard {
    runtime: Runtime,
    _owner: std::fs::File,
}

impl Drop for MutationGuard {
    fn drop(&mut self) {
        self.runtime.shared.lock().unwrap().busy = false;
    }
}

/// Serializes background telemetry deliveries without taking the foreground
/// busy flag. The footer and controls must stay usable while hardware, usage or
/// calendar snapshots are delivered.
static BACKGROUND_SYNC: Mutex<()> = Mutex::new(());

pub(super) struct BackgroundGuard {
    _lock: std::sync::MutexGuard<'static, ()>,
}

/// Validates the selected TV and holds only the background telemetry lock. It
/// never sets `State::busy`, so it cannot show "Working" or disable controls.
pub(super) fn begin_background(runtime: &Runtime) -> Result<(String, BackgroundGuard), String> {
    let lock = BACKGROUND_SYNC
        .try_lock()
        .map_err(|_| "Background TV work is already running.".to_string())?;
    let state = runtime.shared.lock().unwrap();
    if runtime.access != DeviceAccess::Full || state.demo {
        return Err("Connect your TV first. Nothing was changed.".into());
    }
    if state.busy {
        return Err("Wait for the current task to finish. Nothing was changed.".into());
    }
    let device = state
        .selected_device
        .and_then(|index| state.devices.get(index))
        .filter(|tv| tv.state == "device")
        .map(|tv| tv.id.clone())
        .ok_or("Connect your TV first. Nothing was changed.".to_string())?;
    Ok((device, BackgroundGuard { _lock: lock }))
}

pub(super) fn begin_mutation(runtime: &Runtime) -> Result<(String, MutationGuard), String> {
    let mut state = runtime.shared.lock().unwrap();
    if runtime.access != DeviceAccess::Full || state.demo {
        return Err("Connect your TV first. Nothing was changed.".into());
    }
    if state.busy {
        return Err("Wait for the current task to finish. Nothing was changed.".into());
    }
    let device = state
        .selected_device
        .and_then(|index| state.devices.get(index))
        .filter(|tv| tv.state == "device")
        .map(|tv| tv.id.clone())
        .ok_or("Connect your TV first. Nothing was changed.")?;
    std::fs::create_dir_all(native::data())
        .map_err(|_| "Could not open local recovery storage.")?;
    let owner = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(native::data().join("live-controls.lock"))
        .map_err(|_| "Could not open the live controls lock. Nothing was changed.")?;
    owner.try_lock().map_err(
        |_| "Another Remotif window is changing a TV. Wait for it to finish. Nothing was changed.",
    )?;
    state.busy = true;
    drop(state);
    Ok((
        device,
        MutationGuard {
            runtime: runtime.clone(),
            _owner: owner,
        },
    ))
}

/// Runs one ADB command for an already selected device and returns trimmed text.
pub(super) type Adb<'a> = dyn FnMut(&[&str]) -> Result<String, String> + 'a;

pub(super) fn tv_owner(device: &str) -> Result<serde_json::Value, String> {
    tv_owner_with(device, &mut |args| adb(device, args))
}

/// [`tv_owner`] over any command runner (fake transports in tests).
pub(super) fn tv_owner_with(device: &str, adb: &mut Adb) -> Result<serde_json::Value, String> {
    if adb(&["shell", "am", "get-current-user"])? != "0" {
        return Err("Switch the TV to its owner (user 0) before changing it.".into());
    }
    let mut serial = adb(&["shell", "getprop", "ro.serialno"])?;
    if serial.is_empty() || ["unknown", "null"].contains(&serial.as_str()) {
        serial = adb(&["shell", "getprop", "ro.boot.serialno"])?;
    }
    let manufacturer = adb(&["shell", "getprop", "ro.product.manufacturer"])?;
    let model = adb(&["shell", "getprop", "ro.product.model"])?;
    if [&serial, &manufacturer, &model].iter().any(|value| {
        value.is_empty()
            || value.len() > 256
            || ["unknown", "null"].contains(&value.as_str())
            || value.chars().any(char::is_control)
    }) {
        return Err("The TV's stable identity could not be read. Nothing was changed.".into());
    }
    Ok(serde_json::json!({
        "device": device, "serial": serial, "manufacturer": manufacturer, "model": model, "user": 0
    }))
}

pub(super) fn recovery_path(device: &str, kind: &str) -> PathBuf {
    native::data()
        .join("live-recovery-v1")
        .join(native::safe_name(device))
        .join(format!("{kind}.json"))
}

pub(super) fn save_record(
    path: &std::path::Path,
    record: &serde_json::Value,
) -> Result<(), String> {
    native::durable_write(
        path,
        &serde_json::to_vec_pretty(record).map_err(|e| e.to_string())?,
    )?;
    let saved: serde_json::Value = serde_json::from_slice(
        &std::fs::read(path).map_err(|_| "The saved recovery record could not be read.")?,
    )
    .map_err(|_| "The saved recovery record is invalid.")?;
    if &saved != record {
        return Err("The saved recovery record does not match. Nothing was changed.".into());
    }
    Ok(())
}

pub(super) fn load_record(
    path: &std::path::Path,
    owner: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let bytes = std::fs::read(path).map_err(
        |_| "No verified backup exists for this TV. Older unbound backups cannot be used.",
    )?;
    if bytes.len() > 128 * 1024 {
        return Err("The recovery record is too large. Nothing was changed.".into());
    }
    let record: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| "The recovery record is invalid.")?;
    if record["version"] != 1 || &record["owner"] != owner {
        return Err(
            "The saved backup does not match this physical TV. Nothing was changed.".into(),
        );
    }
    Ok(record)
}

/// Read list output, not `get`, to preserve absent, empty and literal "null".
pub(super) fn read_setting(
    device: &str,
    namespace: &str,
    key: &str,
) -> Result<Option<String>, String> {
    read_setting_with(&mut |args| adb(device, args), namespace, key, 32768)
}

/// [`read_setting`] over any command runner, accepting values up to `max` bytes.
pub(super) fn read_setting_with(
    adb: &mut Adb,
    namespace: &str,
    key: &str,
    max: usize,
) -> Result<Option<String>, String> {
    let dump = adb(&["shell", "settings", "list", namespace])?;
    if dump.len() > 2 * 1024 * 1024 || !dump.lines().any(|line| line.contains('=')) {
        return Err("The TV settings could not be read safely.".into());
    }
    let prefix = format!("{key}=");
    let mut values = dump.lines().filter_map(|line| line.strip_prefix(&prefix));
    let value = values.next().map(str::to_string);
    if values.next().is_some() || value.as_ref().is_some_and(|value| value.len() > max) {
        return Err("The TV returned an ambiguous setting. Nothing was changed.".into());
    }
    Ok(value)
}

pub(super) fn saved_setting(
    record: &serde_json::Value,
    key: &str,
) -> Result<Option<String>, String> {
    match record.get(key) {
        Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(value))
            if value.len() <= 32768 && !value.chars().any(char::is_control) =>
        {
            Ok(Some(value.clone()))
        }
        _ => Err("A setting in the backup is missing or invalid. Nothing was changed.".into()),
    }
}

pub(super) fn write_setting(
    device: &str,
    namespace: &str,
    key: &str,
    value: &Option<String>,
) -> Result<(), String> {
    write_setting_with(&mut |args| adb(device, args), namespace, key, value)
}

/// [`write_setting`] over any command runner. Values travel as one shell argument, so
/// they stay within the 32 KiB Windows command line; larger values need a pushed file.
pub(super) fn write_setting_with(
    adb: &mut Adb,
    namespace: &str,
    key: &str,
    value: &Option<String>,
) -> Result<(), String> {
    match value {
        Some(value) => {
            if value.len() > 32768 || value.chars().any(char::is_control) {
                return Err("The saved setting cannot be restored safely.".into());
            }
            let quoted = format!("'{}'", value.replace('\'', "'\''"));
            adb(&["shell", "settings", "put", namespace, key, &quoted])?;
        }
        None => {
            adb(&["shell", "settings", "delete", namespace, key])?;
        }
    }
    if &read_setting_with(adb, namespace, key, 32768)? != value {
        return Err("The TV did not keep the requested setting. Its backup is retained.".into());
    }
    Ok(())
}

/// Map a remote-pad label to one Android key. The allowlist lives in
/// `tvadb::keys` so the LAN bridge resolves the same keys.
pub fn keycode(label: &str) -> Result<&'static str, String> {
    tvadb::keys::keycode_for(label)
}

/// Letters, digits and a few marks. Spaces become the adb `%s` token.
pub fn type_text(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.chars().count() > 40 {
        return Err("Type up to 40 characters.".into());
    }
    if !raw
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ' ' | '.' | ',' | '-' | '_'))
    {
        return Err("Only letters, numbers and simple punctuation can be typed.".into());
    }
    Ok(raw.replace(' ', "%s"))
}

pub use tvadb::health::{format_health, summarize_log};

/// Wake and start Remotif Home without changing the HOME role, accessibility routing or any
/// other setting. Caller holds the selected-TV mutation guard. Used after an APK install and by
/// the explicit Open Home action.
fn open_remotif_home_locked(device: &str) -> Result<(), String> {
    if !adb(device, &["shell", "pm", "path", tvadb::LAUNCHER])?.starts_with("package:") {
        return Err("Install Remotif Home on this TV first.".to_string());
    }
    let layout_before = read_setting(device, "global", "remotif_home")?;
    let dream_before = read_setting(device, "secure", "screensaver_components")?;
    adb(device, &["shell", "input", "keyevent", "KEYCODE_WAKEUP"])?;
    let output = adb(
        device,
        &["shell", "am", "start", "-W", "-n", &tvadb::activity()],
    )?;
    if !output.lines().any(|line| line.trim() == "Status: ok") {
        return Err(
            "Could not verify that Remotif Home opened. Try again after checking the TV.".into(),
        );
    }
    if read_setting(device, "global", "remotif_home")? != layout_before
        || read_setting(device, "secure", "screensaver_components")? != dream_before
    {
        return Err(
            "Home opened, but its settings changed while opening. Inspect Home before applying another change."
                .into(),
        );
    }
    Ok(())
}

impl Runtime {
    pub fn open_tv_home(&self) {
        let (device, guard) = match begin_mutation(self) {
            Ok(target) => target,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        *self.note.lock().unwrap() = "Opening Remotif Home…".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            let result = open_remotif_home_locked(&device);
            *this.note.lock().unwrap() = match result {
                Ok(()) => {
                    "Remotif Home opened. Your default Home and layout settings were preserved."
                        .into()
                }
                Err(error) => error,
            };
        });
    }
    fn ready(&self) -> Result<String, String> {
        if self.access != DeviceAccess::Full || self.state().demo {
            return Err("Connect your TV first. Nothing was changed.".into());
        }
        if self.state().busy {
            return Err("Wait for the current task to finish.".into());
        }
        device_of(self)
    }

    pub fn send_key(&self, label: &str) {
        let code = match keycode(label) {
            Ok(code) => code,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        let (device, guard) = match begin_mutation(self) {
            Ok(target) => target,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        *self.note.lock().unwrap() = format!("sending {label}");
        let label = label.to_string();
        let this = self.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            let message = match adb(&device, &["shell", "input", "keyevent", code]) {
                Ok(_) => format!("Sent {label} to your TV."),
                Err(error) => error,
            };
            *this.note.lock().unwrap() = message;
        });
    }

    /// Send a touch gesture only to the device that owns the active live mirror.
    /// The mirror is rechecked before each ADB input command so a stale frame
    /// cannot control a newly selected or disconnected TV.
    pub fn send_mirror_touch(
        &self,
        expected_device: String,
        mirror: Arc<Mutex<MirrorState>>,
        frame: Size,
        start: Point<u32>,
        end: Point<u32>,
        duration_ms: u32,
    ) {
        let stream_started_at = mirror.lock().unwrap().stream_started_at;
        let (device, guard) = match begin_mutation(self) {
            Ok(target) if target.0 == expected_device => target,
            Ok(_) => {
                *self.note.lock().unwrap() = "The mirrored TV changed. Touch was not sent.".into();
                return;
            }
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        *self.note.lock().unwrap() = "sending touch to the live TV".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            let result = (|| {
                let current = mirror.lock().unwrap();
                if !mirror_input::stream_target_valid(
                    current.is_fresh() && current.stream_started_at == stream_started_at,
                    current.target.as_deref(),
                    &device,
                    current.latest.as_ref().is_some_and(|f| f.width == frame.width && f.height == frame.height),
                ) {
                    return Err("Live video stopped. Touch was not sent.".to_string());
                }
                drop(current);

                let display_output = adb(&device, &["shell", "wm", "size"])?;
                let display = mirror_input::parse_display_size(&display_output)
                    .ok_or_else(|| "Could not read the TV's active display size.".to_string())?;
                let start = mirror_input::scale_to_display(start, frame, display)
                    .ok_or_else(|| "TV display orientation changed. Touch was not sent.".to_string())?;
                let end = mirror_input::scale_to_display(end, frame, display)
                    .ok_or_else(|| "TV display orientation changed. Touch was not sent.".to_string())?;

                let current = mirror.lock().unwrap();
                if !mirror_input::stream_target_valid(
                    current.is_fresh() && current.stream_started_at == stream_started_at,
                    current.target.as_deref(),
                    &device,
                    current.latest.as_ref().is_some_and(|f| f.width == frame.width && f.height == frame.height),
                ) {
                    return Err("Live video stopped. Touch was not sent.".to_string());
                }
                drop(current);

                if start == end {
                    adb(&device, &["shell", "input", "tap", &start.x.to_string(), &start.y.to_string()])?;
                } else {
                    adb(&device, &[
                        "shell", "input", "swipe",
                        &start.x.to_string(), &start.y.to_string(),
                        &end.x.to_string(), &end.y.to_string(),
                        &duration_ms.clamp(100, 1500).to_string(),
                    ])?;
                }
                Ok(())
            })();
            *this.note.lock().unwrap() = result
                .map(|_| "Touch sent to the live TV.".into())
                .unwrap_or_else(|error| error);
        });
    }

    pub fn send_text(&self, raw: &str) {
        let text = match type_text(raw) {
            Ok(text) => text,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        let (device, guard) = match begin_mutation(self) {
            Ok(target) => target,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        *self.note.lock().unwrap() = "typing".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            let message = match adb(&device, &["shell", "input", "text", &text]) {
                Ok(_) => "Typed into whatever is focused on your TV.".into(),
                Err(error) => error,
            };
            *this.note.lock().unwrap() = message;
        });
    }

    /// 0.5× scales with a durable, physical-TV-bound backup before any write.
    pub fn snappier(&self, undo: bool) {
        self.snappier_checked(undo, "0.5", None, None);
    }

    pub fn snappier_scale(&self, scale: &str) {
        if !ANIMATION_SCALES.contains(&scale) {
            *self.note.lock().unwrap() =
                "Choose a supported animation scale. Nothing was changed.".into();
            return;
        }
        self.snappier_checked(false, scale, None, None);
    }

    fn snappier_checked(
        &self,
        undo: bool,
        scale: &str,
        expected_owner: Option<serde_json::Value>,
        completed_clock: Option<RoutineClock>,
    ) {
        let (device, guard) = match begin_mutation(self) {
            Ok(target) => target,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        *self.note.lock().unwrap() = "working".into();
        self.animation_text.lock().unwrap().clear();
        let scale = scale.to_owned();
        let this = self.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            let result = (|| {
                let owner = tv_owner(&device)?;
                if expected_owner
                    .as_ref()
                    .is_some_and(|expected| expected != &owner)
                {
                    return Err(
                        "The routine belongs to a different TV. Nothing was changed.".into(),
                    );
                }
                let path = recovery_path(&device, "animations");
                let keys = [
                    "window_animation_scale",
                    "transition_animation_scale",
                    "animator_duration_scale",
                ];
                let applied = Some(scale.to_string());
                let record = if undo || path.exists() {
                    load_record(&path, &owner)?
                } else {
                    let mut before = serde_json::Map::new();
                    for key in keys {
                        before.insert(
                            key.into(),
                            serde_json::json!(read_setting(&device, "global", key)?),
                        );
                    }
                    let record = serde_json::json!({"version": 1, "owner": owner, "before": before, "applied": "0.5", "allowed": ["0.5"]});
                    save_record(&path, &record)?;
                    record
                };
                let saved_applied = record
                    .get("applied")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("0.5");
                if !ANIMATION_SCALES.contains(&saved_applied) {
                    return Err(
                        "The saved animation target is invalid. Nothing was changed.".into(),
                    );
                }
                let mut allowed: Vec<String> = record
                    .get("allowed")
                    .and_then(serde_json::Value::as_array)
                    .map(|values| {
                        values
                            .iter()
                            .filter_map(serde_json::Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_else(|| vec![saved_applied.to_owned()]);
                if allowed
                    .iter()
                    .any(|value| !ANIMATION_SCALES.contains(&value.as_str()))
                {
                    return Err(
                        "The saved animation transition is invalid. Nothing was changed.".into(),
                    );
                }
                if undo && !allowed.contains(&saved_applied.to_owned()) {
                    allowed.push(saved_applied.to_owned());
                }
                // Validate the entire restoration and reject unrelated drift before writes.
                let mut settings = Vec::new();
                for key in keys {
                    let before = saved_setting(&record["before"], key)?;
                    let current = read_setting(&device, "global", key)?;
                    let owned = current
                        .as_deref()
                        .is_some_and(|value| allowed.iter().any(|v| v == value));
                    if current != before && !owned {
                        return Err("Animation speed changed outside this action. The backup is retained; nothing was changed.".into());
                    }
                    settings.push((key, before));
                }
                if tv_owner(&device)? != owner {
                    return Err("The TV changed before the action. Nothing was changed.".into());
                }
                if !undo {
                    allowed.push(saved_applied.to_owned());
                    allowed.push(scale.to_owned());
                    allowed.sort();
                    allowed.dedup();
                    let mut transition = record.clone();
                    transition["applied"] = serde_json::json!(scale);
                    transition["allowed"] = serde_json::json!(allowed);
                    save_record(&path, &transition)?;
                }
                for (key, before) in settings {
                    write_setting(
                        &device,
                        "global",
                        key,
                        if undo { &before } else { &applied },
                    )?;
                }
                if !undo {
                    let mut completed = record.clone();
                    completed["applied"] = serde_json::json!(scale);
                    completed["allowed"] = serde_json::json!([scale]);
                    save_record(&path, &completed)?;
                }
                if undo {
                    std::fs::remove_file(path).map_err(|_| "Animation speed was restored, but its recovery record could not be cleared. Retry Undo to finish.")?;
                }
                if let Some(clock) = &completed_clock {
                    let _request = CLOCK_REQUEST.lock().unwrap();
                    let current = load_clock();
                    if current.armed && current.hour == clock.hour && current.minute == clock.minute
                    {
                        write_clock(clock).map_err(|_| "Animation speed was applied, but the clock result could not be saved. Undo is retained.")?;
                    }
                }
                Ok::<_, String>(())
            })();
            if result.is_ok() {
                let names = ["Window", "Transition", "Animator duration"];
                let keys = [
                    "window_animation_scale",
                    "transition_animation_scale",
                    "animator_duration_scale",
                ];
                let current = keys
                    .iter()
                    .zip(names)
                    .map(|(key, name)| {
                        read_setting(&device, "global", key).map(|value| {
                            format!(
                                "{name}: {}",
                                value.unwrap_or_else(|| "unset (Android default)".into())
                            )
                        })
                    })
                    .collect::<Result<Vec<_>, _>>();
                if let Ok(values) = current {
                    *this.animation_text.lock().unwrap() = values.join(" · ");
                }
            }
            *this.note.lock().unwrap() = match result {
                Ok(()) if undo => {
                    "All three animation scales restored to this TV's saved values.".into()
                }
                Ok(()) => {
                    format!(
                        "All three animation scales verified at {scale}×. Undo is saved for this TV."
                    )
                }
                Err(error) => error,
            };
        });
    }

    pub fn read_animations(&self) {
        self.animation_text.lock().unwrap().clear();
        let device = match self.ready() {
            Ok(device) => device,
            Err(error) => {
                let (device, error) = selected_read_error(self, error);
                set_read_status(&self.animation_read, device, false, Some(error.clone()));
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        set_read_status(&self.animation_read, Some(device.clone()), true, None);
        *self.note.lock().unwrap() = "reading-animations".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let keys = [
                "window_animation_scale",
                "transition_animation_scale",
                "animator_duration_scale",
            ];
            let result = (|| {
                let owner = tv_owner(&device)?;
                let mut values = Vec::new();
                for key in keys {
                    let value = read_setting(&device, "global", key)?;
                    values.push(format!(
                        "{}: {}",
                        match key {
                            "window_animation_scale" => "Window",
                            "transition_animation_scale" => "Transition",
                            _ => "Animator duration",
                        },
                        value.unwrap_or_else(|| "unset (Android default)".into())
                    ));
                }
                if tv_owner(&device)? != owner {
                    return Err("The TV changed while its animation scales were read.".into());
                }
                Ok(values.join(" · "))
            })();
            let state = this.shared.lock().unwrap();
            if !state
                .selected_device
                .and_then(|i| state.devices.get(i))
                .is_some_and(|tv| tv.id == device && tv.state == "device")
            {
                return;
            }
            let read_error = result.as_ref().err().cloned();
            let message = match result {
                Ok(text) => {
                    *this.animation_text.lock().unwrap() = text.clone();
                    format!("Current animation scales: {text}")
                }
                Err(error) => error,
            };
            set_read_status(&this.animation_read, Some(device), false, read_error);
            drop(state);
            *this.note.lock().unwrap() = message;
        });
    }

    pub fn read_health(&self) {
        self.health_text.lock().unwrap().clear();
        let device = match self.ready() {
            Ok(device) => device,
            Err(error) => {
                let (device, error) = selected_read_error(self, error);
                set_read_status(&self.health_read, device, false, Some(error.clone()));
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        set_read_status(&self.health_read, Some(device.clone()), true, None);
        *self.note.lock().unwrap() = "reading".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let script = "df /data; echo ---; cat /proc/meminfo; echo ---; ip route; echo ---; dumpsys thermalservice; echo done";
            let result = adb(&device, &["shell", script]).map(|dump| {
                let mut formatted = format_health(&dump);
                let log = adb(&device, &["shell", "logcat", "-d", "-t", "40"])
                    .map(|text| summarize_log(&text))
                    .unwrap_or_else(|_| "Log|unavailable".into());
                formatted.push('\n');
                formatted.push_str(&log);
                formatted
            });
            let state = this.shared.lock().unwrap();
            if !state
                .selected_device
                .and_then(|index| state.devices.get(index))
                .is_some_and(|tv| tv.id == device && tv.state == "device")
            {
                return;
            }
            let read_error = result.as_ref().err().cloned();
            let message = match result {
                Ok(formatted) => {
                    let message = formatted.replace('\n', " | ");
                    *this.health_text.lock().unwrap() = formatted;
                    message
                }
                Err(error) => {
                    this.health_text.lock().unwrap().clear();
                    error
                }
            };
            set_read_status(&this.health_read, Some(device), false, read_error);
            drop(state);
            *this.note.lock().unwrap() = message;
        });
    }

    pub fn read_apps(&self) {
        self.apps_text.lock().unwrap().clear();
        let device = match self.ready() {
            Ok(device) => device,
            Err(error) => {
                let (device, error) = selected_read_error(self, error);
                set_read_status(&self.apps_read, device, false, Some(error.clone()));
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        set_read_status(&self.apps_read, Some(device.clone()), true, None);
        *self.note.lock().unwrap() = "reading-apps".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let result = adb(
                &device,
                &["shell", "pm", "list", "packages", "-3", "--user", "0"],
            );
            let state = this.shared.lock().unwrap();
            if !state
                .selected_device
                .and_then(|index| state.devices.get(index))
                .is_some_and(|tv| tv.id == device && tv.state == "device")
            {
                return;
            }
            let read_error = result.as_ref().err().cloned();
            let message = match result {
                Ok(dump) => {
                    let lines: Vec<String> = dump
                        .lines()
                        .filter_map(|line| line.trim().strip_prefix("package:"))
                        .filter(|package| valid_package(package))
                        .map(str::to_string)
                        .collect();
                    let count = lines.len();
                    *this.apps_text.lock().unwrap() = lines.join("\n");
                    format!("{count} third-party apps on this TV")
                }
                Err(error) => {
                    this.apps_text.lock().unwrap().clear();
                    error
                }
            };
            set_read_status(&this.apps_read, Some(device), false, read_error);
            drop(state);
            *this.note.lock().unwrap() = message;
        });
    }

    /// Ask Android to drop caches. App data and sign-ins stay.
    pub fn trim_caches(&self) {
        let (device, guard) = match begin_mutation(self) {
            Ok(target) => target,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        *self.note.lock().unwrap() = "trimming".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            let result = (|| {
                let before = adb(&device, &["shell", "df", "/data"])?;
                adb(&device, &["shell", "pm", "trim-caches", "200M"])?;
                let after = adb(&device, &["shell", "df", "/data"])?;
                Ok(format!(
                    "Android cache trim request completed. Before: {} After: {}. Freed storage is not guaranteed; app data and sign-ins stay.",
                    before.replace(['\n', '\r'], " "),
                    after.replace(['\n', '\r'], " ")
                ))
            })();
            *this.note.lock().unwrap() = result.unwrap_or_else(|error| error);
        });
    }

    pub fn capture_still(&self) {
        let device = match if self.access == DeviceAccess::Full && !self.state().demo {
            device_of(self)
        } else {
            Err("Connect your TV first.".into())
        } {
            Ok(device) => device,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        {
            let mut capture = self.capture_state.lock().unwrap();
            if capture.loading {
                return;
            }
            capture.loading = true;
            capture.message = "Taking screenshot…".into();
        }
        *self.note.lock().unwrap() = "capturing".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let message = match adb_raw(&device, &["exec-out", "screencap", "-p"]) {
                Ok(bytes)
                    if bytes.starts_with(b"\x89PNG") && image::load_from_memory(&bytes).is_ok() =>
                {
                    let dir = captures_dir();
                    let path = dir.join(format!("shot-{}.png", millis()));
                    let saved = (|| {
                        std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
                        std::fs::write(&path, &bytes).map_err(|error| error.to_string())?;
                        // Export keeps the original PNG; the gallery decodes small thumbnails.
                        let thumbs = dir.join(".thumbs");
                        if std::fs::create_dir_all(&thumbs).is_ok() {
                            if let Ok(image) = image::load_from_memory(&bytes) {
                                let _ = image
                                    .thumbnail(440, 248)
                                    .save(thumbs.join(path.file_name().unwrap()));
                            }
                        }
                        Ok::<_, String>(path.display().to_string())
                    })();
                    match saved {
                        Ok(path) => format!("saved {path}"),
                        Err(error) => error,
                    }
                }
                Ok(_) => "The TV did not return a screenshot.".into(),
                Err(error) => error,
            };
            {
                let mut capture = this.capture_state.lock().unwrap();
                capture.loading = false;
                capture.message = if message.starts_with("saved ") {
                    "Screenshot saved".into()
                } else {
                    message.clone()
                };
            }
            *this.note.lock().unwrap() = message;
        });
    }

    pub fn capture_clip(&self) {
        let (device, guard) = match begin_mutation(self) {
            Ok(target) => target,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        *self.note.lock().unwrap() = "recording".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            let message = (|| {
                adb(
                    &device,
                    &[
                        "shell",
                        "screenrecord",
                        "--time-limit",
                        "3",
                        "/sdcard/remotif-clip.mp4",
                    ],
                )?;
                let dir = captures_dir();
                std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
                let path = dir.join("remotif-clip.mp4");
                adb(
                    &device,
                    &["pull", "/sdcard/remotif-clip.mp4", &path.to_string_lossy()],
                )?;
                Ok::<_, String>(format!("saved {}", path.display()))
            })();
            *this.note.lock().unwrap() = message.unwrap_or_else(|error| error);
        });
    }

    /// Arming binds the clock to this physical TV. A legacy unbound clock
    /// never chooses whichever TV happens to be selected later.
    pub fn set_clock(&self, spec: &str) {
        if self.access != DeviceAccess::Full || self.state().demo {
            *self.note.lock().unwrap() =
                "Scheduling is off in this preview. Nothing was changed.".into();
            return;
        }
        let clock = match clock_from_spec(spec) {
            Ok(clock) => clock,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        if !clock.armed {
            // Disarming is local and remains available during a pending TV read.
            let mut request = CLOCK_REQUEST.lock().unwrap();
            *request = request.wrapping_add(1);
            *self.note.lock().unwrap() = match write_clock(&clock) {
                Ok(()) => format_clock(&clock),
                Err(error) => error,
            };
            return;
        }
        let (device, guard) = match begin_mutation(self) {
            Ok(target) => target,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        let ticket = {
            let mut request = CLOCK_REQUEST.lock().unwrap();
            *request = request.wrapping_add(1);
            *request
        };
        *self.note.lock().unwrap() = "Reading this TV before arming its clock…".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            let owner = tv_owner(&device);
            let request = CLOCK_REQUEST.lock().unwrap();
            if *request != ticket {
                return; // A later local Disarm supersedes this pending read.
            }
            let result = (|| {
                let owner = owner?;
                write_clock(&clock_from_spec("off")?)?;
                save_record(
                    &native::data().join("routine-target.json"),
                    &serde_json::json!({"version": 1, "owner": owner}),
                )?;
                write_clock(&clock)?;
                Ok::<_, String>(format_clock(&clock))
            })();
            *this.note.lock().unwrap() = result.unwrap_or_else(|error| error);
        });
    }

    pub fn tick_clock(&self) {
        if !clock_tick_elapsed()
            || self.state().busy
            || self.access != DeviceAccess::Full
            || self.state().demo
        {
            return;
        }
        let (day, hour, minute) = local_day_hour_minute();
        let mut clock = load_clock();
        if !clock_is_due(&clock, &day, hour, minute) {
            return;
        }
        let record = std::fs::read(native::data().join("routine-target.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
        let Some(record) = record.filter(|record| record["version"] == 1) else {
            *self.note.lock().unwrap() =
                "This older clock has no verified TV target. Arm it again for the selected TV."
                    .into();
            return;
        };
        let Ok(device) = self.ready() else {
            return;
        };
        if record["owner"]["device"].as_str() != Some(device.as_str()) {
            return;
        }
        clock.last_day = day;
        self.snappier_checked(false, "0.5", Some(record["owner"].clone()), Some(clock));
    }

    /// Review and freeze the exact bytes before displaying native confirmation.
    pub fn preview_apk(&self, path: &str) -> Result<crate::studio::ApkReview, String> {
        use sha2::{Digest, Sha256};
        let device = self.ready()?;
        let path = path.trim();
        if !path.to_ascii_lowercase().ends_with(".apk") || path.contains(['\n', '\r']) {
            return Err("Choose one .apk file.".into());
        }
        let metadata = std::fs::metadata(path).map_err(|_| "That APK could not be read.")?;
        if !metadata.is_file() || metadata.len() >= 80_000_000 {
            return Err("Choose an APK smaller than 80 MB.".into());
        }
        let bytes = std::fs::read(path).map_err(|_| "That APK could not be read.")?;
        if bytes.len() >= 80_000_000 {
            return Err("Choose an APK smaller than 80 MB.".into());
        }
        let package = apk_package(&bytes)?;
        if refused_package(&package) || tvadb::protected(&package, "") {
            return Err("This package is protected. Nothing was installed.".into());
        }
        let owner = tv_owner(&device)?;
        if package_present(&device, &package)? {
            return Err("This package is already known to the TV. Reinstall is unavailable because its previous APK cannot be restored.".into());
        }
        if recovery_path(&device, "apk").exists() {
            return Err(
                "Undo the previous APK install on this TV before reviewing another.".into(),
            );
        }
        let sha256 = format!("{:x}", Sha256::digest(&bytes));
        let staged = native::data()
            .join("apk-reviews")
            .join(format!("{sha256}.apk"));
        native::durable_write(&staged, &bytes)?;
        let state = self.state();
        let tv = state
            .selected_device
            .and_then(|index| state.devices.get(index))
            .filter(|tv| tv.id == device && tv.state == "device")
            .ok_or("The selected TV changed. Review the APK again.")?;
        Ok(crate::studio::ApkReview {
            path: staged.to_string_lossy().into_owned(),
            device,
            tv_name: tv.name.clone(),
            package,
            bytes: bytes.len() as u64,
            sha256,
            owner,
        })
    }

    pub fn install_reviewed_apk(&self, review: &crate::studio::ApkReview) {
        self.install_apk_checked(&review.path, review.clone());
    }

    fn install_apk_checked(&self, path: &str, review: crate::studio::ApkReview) {
        let path = path.trim();
        if path.is_empty()
            || path.contains(['\n', '\r'])
            || !path.to_ascii_lowercase().ends_with(".apk")
        {
            *self.note.lock().unwrap() = "Choose one .apk file. Nothing was installed.".into();
            return;
        }
        let (device, guard) = match begin_mutation(self) {
            Ok(target) => target,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        let path = path.to_string();
        *self.note.lock().unwrap() = "installing".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            let result = (|| {
                use sha2::{Digest, Sha256};
                let metadata =
                    std::fs::metadata(&path).map_err(|_| "That APK could not be read.")?;
                if metadata.len() >= 80_000_000 {
                    return Err("That APK is too large. Nothing was installed.".into());
                }
                let bytes = std::fs::read(&path).map_err(|_| "That APK could not be read.")?;
                if bytes.len() >= 80_000_000 {
                    return Err("That APK is too large. Nothing was installed.".into());
                }
                let package = apk_package(&bytes)?;
                if refused_package(&package) || tvadb::protected(&package, "") {
                    return Err("This package is protected. Nothing was installed.".into());
                }
                let owner = tv_owner(&device)?;
                let digest = format!("{:x}", Sha256::digest(&bytes));
                if review.device != device
                    || review.owner != owner
                    || review.package != package
                    || review.bytes != bytes.len() as u64
                    || review.sha256 != digest
                {
                    return Err("The TV or APK changed after review. Review it again; nothing was installed.".into());
                }
                let record_path = recovery_path(&device, "apk");
                if record_path.exists() {
                    return Err("An earlier APK install still has an Undo record for this TV. Undo it before installing another.".into());
                }
                if package_present(&device, &package)? {
                    return Err("This package is already known to the TV. Reinstall is unavailable because the previous APK cannot be restored.".into());
                }
                let payload = record_path.with_file_name("apk-payload.apk");
                native::durable_write(&payload, &bytes)?;
                let record = serde_json::json!({"version": 1, "owner": owner, "package": package, "sha256": digest});
                save_record(&record_path, &record)?;
                if tv_owner(&device)? != owner || package_present(&device, &package)? {
                    return Err("The TV or installed apps changed before installation. Nothing was installed; its pending recovery record is retained.".into());
                }
                let output = adb(
                    &device,
                    &["install", "--user", "0", &payload.to_string_lossy()],
                )?;
                if !output.contains("Success") {
                    return Err("The TV did not confirm installation. The recovery record is retained; use Undo to inspect and recover.".into());
                }
                if installed_apk_hash(&device, &package)? != digest {
                    return Err(
                        "The installed APK could not be verified. The recovery record is retained."
                            .into(),
                    );
                }
                open_remotif_home_locked(&device).map_err(|error| {
                    format!(
                        "Installed {package} and verified its APK, but could not return to Remotif Home: {error} Undo remains available."
                    )
                })?;
                Ok(format!(
                    "Installed {package}, verified its APK and returned to Remotif Home. Undo removes this new package and its data from this TV."
                ))
            })();
            *this.note.lock().unwrap() = result.unwrap_or_else(|error| error);
        });
    }

    /// Refuse unbound legacy records and an APK changed outside this install.
    pub fn undo_apk(&self) {
        let (device, guard) = match begin_mutation(self) {
            Ok(target) => target,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        *self.note.lock().unwrap() = "removing".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            let result = (|| {
                let owner = tv_owner(&device)?;
                let path = recovery_path(&device, "apk");
                let record = load_record(&path, &owner)?;
                let package = record["package"]
                    .as_str()
                    .ok_or("The saved package is missing.")?;
                let digest = record["sha256"]
                    .as_str()
                    .ok_or("The saved APK identity is missing.")?;
                if !valid_package(package)
                    || refused_package(package)
                    || tvadb::protected(package, "")
                    || digest.len() != 64
                    || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
                {
                    return Err(
                        "The saved APK recovery record is invalid. Nothing was removed.".into(),
                    );
                }
                if package_present_for_owner(&device, package)? {
                    if installed_apk_hash(&device, package)? != digest {
                        return Err("This app changed since Remotif installed it. Undo is blocked to preserve the newer app.".into());
                    }
                    if tv_owner(&device)? != owner {
                        return Err("The TV changed before Undo. Nothing was removed.".into());
                    }
                    let output = adb(
                        &device,
                        &["shell", "pm", "uninstall", "--user", "0", package],
                    )?;
                    if !output.contains("Success") || package_present_for_owner(&device, package)? {
                        return Err(
                            "The TV did not confirm removal. The recovery record is retained."
                                .into(),
                        );
                    }
                }
                std::fs::remove_file(&path).map_err(|_| "The package is absent, but its recovery record could not be cleared. Retry Undo to finish.")?;
                let _ = std::fs::remove_file(path.with_file_name("apk-payload.apk"));
                Ok(format!(
                    "APK install undone for {package} for user 0 on its original TV. Other profiles were left unchanged."
                ))
            })();
            *this.note.lock().unwrap() = result.unwrap_or_else(|error| error);
        });
    }
}

// Serializes local clock changes and makes Disarm cancel a pending arm read.
static CLOCK_REQUEST: std::sync::Mutex<u64> = std::sync::Mutex::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoutineClock {
    pub armed: bool,
    pub hour: u8,
    pub minute: u8,
    pub last_day: String,
}

fn clock_path() -> PathBuf {
    captures_dir().join("..").join("routine-clock.txt")
}

pub fn clock_from_spec(spec: &str) -> Result<RoutineClock, String> {
    let spec = spec.trim();
    let spec = spec.strip_prefix("on ").unwrap_or(spec).trim();
    if spec.is_empty() || spec == "off" {
        return Ok(RoutineClock {
            armed: false,
            hour: 7,
            minute: 0,
            last_day: String::new(),
        });
    }
    let Some((hour, minute)) = parse_hm(spec) else {
        return Err("Use a time like 23:59, or off.".into());
    };
    Ok(RoutineClock {
        armed: true,
        hour,
        minute,
        last_day: String::new(),
    })
}

pub fn parse_clock(text: &str) -> RoutineClock {
    let mut clock = RoutineClock {
        armed: false,
        hour: 7,
        minute: 0,
        last_day: String::new(),
    };
    let parts: Vec<&str> = text.split_whitespace().collect();
    if parts.first().copied() != Some("on") {
        return clock;
    }
    let Some((hour, minute)) = parts.get(1).copied().and_then(parse_hm) else {
        return clock;
    };
    clock.armed = true;
    clock.hour = hour;
    clock.minute = minute;
    if let Some(day) = parts.get(2).copied().filter(|day| is_day(day)) {
        clock.last_day = day.into();
    }
    clock
}

fn parse_hm(text: &str) -> Option<(u8, u8)> {
    let (hour, minute) = text.split_once(':')?;
    let hour: u8 = hour.parse().ok()?;
    let minute: u8 = minute.parse().ok()?;
    (hour <= 23 && minute <= 59).then_some((hour, minute))
}

fn is_day(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && text.chars().all(|ch| ch.is_ascii_digit() || ch == '-')
}

pub fn format_clock(clock: &RoutineClock) -> String {
    if !clock.armed {
        return "off".into();
    }
    if clock.last_day.is_empty() {
        format!("on {:02}:{:02}", clock.hour, clock.minute)
    } else {
        format!(
            "on {:02}:{:02} {}",
            clock.hour, clock.minute, clock.last_day
        )
    }
}

/// True only for an armed clock, at its minute, once per day, at 8:00 AM or later.
pub fn clock_is_due(clock: &RoutineClock, day: &str, hour: u8, minute: u8) -> bool {
    clock.armed
        && hour >= 8
        && clock.hour == hour
        && clock.minute == minute
        && clock.last_day != day
}

pub fn load_clock() -> RoutineClock {
    parse_clock(&std::fs::read_to_string(clock_path()).unwrap_or_default())
}

fn write_clock(clock: &RoutineClock) -> Result<(), String> {
    let path = clock_path();
    native::durable_write(&path, format_clock(clock).as_bytes())
}

fn clock_tick_elapsed() -> bool {
    use std::sync::Mutex;
    use std::time::Instant;
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if last.is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(15)) {
        return false;
    }
    *last = Some(Instant::now());
    true
}

pub fn local_day_hour_minute() -> (String, u8, u8) {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLocalTime(time: *mut SystemTime);
        }
        let mut time = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        unsafe { GetLocalTime(&mut time) };
        (
            format!("{:04}-{:02}-{:02}", time.year, time.month, time.day),
            time.hour as u8,
            time.minute as u8,
        )
    }
    #[cfg(not(windows))]
    {
        let Ok(output) = std::process::Command::new("date")
            .args(["+%Y-%m-%d %H %M"])
            .output()
        else {
            return ("1970-01-01".into(), 0, 0);
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let mut parts = text.split_whitespace();
        let day = parts.next().unwrap_or("1970-01-01").to_string();
        let hour = parts.next().unwrap_or("0").parse().unwrap_or(0);
        let minute = parts.next().unwrap_or("0").parse().unwrap_or(0);
        (day, hour, minute)
    }
}

const REFUSED_PACKAGES: &[&str] = &[
    "com.android.vending",
    "com.google.android.youtube",
    "com.netflix.ninja",
    "com.spotify.tv.android",
    "tv.twitch.android.app",
    "com.plexapp.android",
    "dev.remotif.launcher",
    "com.gathin.tvhome",
    "com.google.android.apps.tv.launcherx",
    "com.google.android.tvlauncher",
];

fn package_present(device: &str, package: &str) -> Result<bool, String> {
    let packages = adb(device, &["shell", "pm", "list", "packages", "-u"])?;
    if !packages.lines().any(|line| line.starts_with("package:")) {
        return Err("The TV's package inventory could not be verified.".into());
    }
    Ok(packages
        .lines()
        .any(|line| line.trim() == format!("package:{package}")))
}

fn package_present_for_owner(device: &str, package: &str) -> Result<bool, String> {
    let packages = adb(device, &["shell", "pm", "list", "packages", "--user", "0"])?;
    if !packages.lines().any(|line| line.starts_with("package:")) {
        return Err("The TV owner's package inventory could not be verified.".into());
    }
    Ok(packages
        .lines()
        .any(|line| line.trim() == format!("package:{package}")))
}

fn installed_apk_hash(device: &str, package: &str) -> Result<String, String> {
    let paths = adb(device, &["shell", "pm", "path", "--user", "0", package])?;
    let mut paths = paths
        .lines()
        .filter_map(|line| line.strip_prefix("package:"));
    let path = paths
        .next()
        .ok_or("The installed APK location could not be read.")?;
    if paths.next().is_some()
        || !path.starts_with("/data/app/")
        || !path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/._-=+~".contains(&byte))
    {
        return Err("The installed APK layout cannot be verified for safe Undo.".into());
    }
    let digest = adb(device, &["shell", "sha256sum", path])?;
    let hash = digest.split_whitespace().next().unwrap_or("");
    if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(
            "The TV could not verify the installed APK. The recovery record is retained.".into(),
        );
    }
    Ok(hash.to_ascii_lowercase())
}

pub fn queue_apk_path() -> PathBuf {
    captures_dir().join("..").join("apk-queued.txt")
}

pub fn refused_package(package: &str) -> bool {
    REFUSED_PACKAGES.contains(&package)
}

fn valid_package(name: &str) -> bool {
    let mut parts = name.split('.');
    let Some(first) = parts.next() else {
        return false;
    };
    let mut count = 1;
    if !package_part(first) {
        return false;
    }
    for part in parts {
        count += 1;
        if !package_part(part) {
            return false;
        }
    }
    count >= 2
}

fn package_part(part: &str) -> bool {
    let mut chars = part.chars();
    matches!(chars.next(), Some(ch) if ch.is_ascii_alphabetic())
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

pub fn apk_package(bytes: &[u8]) -> Result<String, String> {
    let manifest = zip_entry(bytes, "AndroidManifest.xml")?;
    let package = manifest_package(&manifest)?;
    if !valid_package(&package) {
        return Err("The APK's package name is not usable. Nothing was installed.".into());
    }
    Ok(package)
}

fn zip_entry(bytes: &[u8], wanted: &str) -> Result<Vec<u8>, String> {
    let mut index = 0;
    while index + 30 <= bytes.len() && &bytes[index..index + 4] == b"PK\x03\x04" {
        let flags = u16::from_le_bytes(bytes[index + 6..index + 8].try_into().unwrap());
        let method = u16::from_le_bytes(bytes[index + 8..index + 10].try_into().unwrap());
        let compressed =
            u32::from_le_bytes(bytes[index + 18..index + 22].try_into().unwrap()) as usize;
        let name_len =
            u16::from_le_bytes(bytes[index + 26..index + 28].try_into().unwrap()) as usize;
        let extra_len =
            u16::from_le_bytes(bytes[index + 28..index + 30].try_into().unwrap()) as usize;
        let name_at = index + 30;
        let data_at = name_at + name_len + extra_len;
        if data_at + compressed > bytes.len() || flags & 0x08 != 0 {
            return Err("This APK layout is not supported. Nothing was installed.".into());
        }
        let name = std::str::from_utf8(&bytes[name_at..name_at + name_len]).unwrap_or("");
        let data = &bytes[data_at..data_at + compressed];
        if name == wanted {
            return match method {
                0 => Ok(data.to_vec()),
                8 => inflate_raw(data),
                _ => Err("This APK manifest is compressed in an unknown way.".into()),
            };
        }
        index = data_at + compressed;
    }
    Err("The APK has no manifest. Nothing was installed.".into())
}

fn inflate_raw(data: &[u8]) -> Result<Vec<u8>, String> {
    use flate2::read::DeflateDecoder;
    use std::io::Read;
    let decoder = DeflateDecoder::new(data);
    let mut out = Vec::new();
    decoder
        .take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut out)
        .map_err(|_| "Could not read the APK manifest. Nothing was installed.")?;
    if out.len() > 2 * 1024 * 1024 {
        return Err("The APK manifest is too large. Nothing was installed.".into());
    }
    Ok(out)
}

fn manifest_package(xml: &[u8]) -> Result<String, String> {
    if xml.len() < 8 {
        return Err("The APK manifest is empty. Nothing was installed.".into());
    }
    let pool_at = (0..xml.len().saturating_sub(8))
        .find(|at| u16::from_le_bytes(xml[*at..*at + 2].try_into().unwrap()) == 0x0001)
        .ok_or("The APK manifest has no names. Nothing was installed.")?;
    let pool_size = u32::from_le_bytes(xml[pool_at + 4..pool_at + 8].try_into().unwrap()) as usize;
    if pool_at + pool_size > xml.len() {
        return Err("The APK manifest is incomplete. Nothing was installed.".into());
    }
    let strings = read_pool(&xml[pool_at..pool_at + pool_size])?;
    let end = u32::from_le_bytes(xml[4..8].try_into().unwrap()) as usize;
    let end = end.min(xml.len());
    let mut cursor = pool_at + pool_size;
    while cursor + 8 <= end {
        let kind = u16::from_le_bytes(xml[cursor..cursor + 2].try_into().unwrap());
        let header = u16::from_le_bytes(xml[cursor + 2..cursor + 4].try_into().unwrap()) as usize;
        let size = u32::from_le_bytes(xml[cursor + 4..cursor + 8].try_into().unwrap()) as usize;
        if size < 8 || cursor + size > xml.len() {
            break;
        }
        if kind == 0x0102
            && let Some(package) = element_package(&xml[cursor..cursor + size], header, &strings)
        {
            return Ok(package);
        }
        cursor += size;
    }
    Err("The APK has no package name. Nothing was installed.".into())
}

fn read_pool(chunk: &[u8]) -> Result<Vec<String>, String> {
    if chunk.len() < 28 {
        return Err("The APK manifest names are truncated.".into());
    }
    let header_size = u16::from_le_bytes(chunk[2..4].try_into().unwrap()) as usize;
    let string_count = u32::from_le_bytes(chunk[8..12].try_into().unwrap()) as usize;
    let flags = u32::from_le_bytes(chunk[16..20].try_into().unwrap());
    let strings_start = u32::from_le_bytes(chunk[20..24].try_into().unwrap()) as usize;
    if string_count > 20_000 || header_size + string_count * 4 > chunk.len() {
        return Err("The APK manifest names are unusable.".into());
    }
    let utf8 = flags & 0x100 != 0;
    let mut strings = Vec::with_capacity(string_count);
    for index in 0..string_count {
        let offset_at = header_size + index * 4;
        let relative =
            u32::from_le_bytes(chunk[offset_at..offset_at + 4].try_into().unwrap()) as usize;
        let at = strings_start + relative;
        if at >= chunk.len() {
            return Err("An APK manifest name is out of range.".into());
        }
        strings.push(if utf8 {
            read_utf8(chunk, at)
        } else {
            read_utf16(chunk, at)
        });
    }
    Ok(strings)
}

fn read_utf8(chunk: &[u8], mut at: usize) -> String {
    if at >= chunk.len() {
        return String::new();
    }
    if chunk[at] & 0x80 != 0 {
        at += 2;
    } else {
        at += 1;
    }
    if at >= chunk.len() {
        return String::new();
    }
    let mut len = chunk[at] as usize;
    at += 1;
    if len & 0x80 != 0 {
        if at >= chunk.len() {
            return String::new();
        }
        len = ((len & 0x7f) << 8) | chunk[at] as usize;
        at += 1;
    }
    if at + len > chunk.len() {
        return String::new();
    }
    String::from_utf8_lossy(&chunk[at..at + len]).into_owned()
}

fn read_utf16(chunk: &[u8], mut at: usize) -> String {
    if at + 2 > chunk.len() {
        return String::new();
    }
    let mut count = u16::from_le_bytes(chunk[at..at + 2].try_into().unwrap()) as usize;
    at += 2;
    if count & 0x8000 != 0 {
        if at + 2 > chunk.len() {
            return String::new();
        }
        count = ((count & 0x7fff) << 16)
            | u16::from_le_bytes(chunk[at..at + 2].try_into().unwrap()) as usize;
        at += 2;
    }
    if count > chunk.len().saturating_sub(at) / 2 {
        return String::new();
    }
    let mut units = Vec::with_capacity(count);
    for _ in 0..count {
        if at + 2 > chunk.len() {
            break;
        }
        units.push(u16::from_le_bytes(chunk[at..at + 2].try_into().unwrap()));
        at += 2;
    }
    String::from_utf16_lossy(&units)
}

fn element_package(chunk: &[u8], header: usize, strings: &[String]) -> Option<String> {
    if header + 20 > chunk.len() {
        return None;
    }
    let name_index = u32::from_le_bytes(chunk[header + 4..header + 8].try_into().ok()?) as usize;
    if strings.get(name_index).map(String::as_str) != Some("manifest") {
        return None;
    }
    let attr_start = u16::from_le_bytes(chunk[header + 8..header + 10].try_into().ok()?) as usize;
    let attr_size = u16::from_le_bytes(chunk[header + 10..header + 12].try_into().ok()?) as usize;
    let attr_count = u16::from_le_bytes(chunk[header + 12..header + 14].try_into().ok()?) as usize;
    if attr_size < 20 {
        return None;
    }
    for index in 0..attr_count {
        let at = attr_start + index * attr_size;
        if at + 20 > chunk.len() {
            break;
        }
        let attr_name = u32::from_le_bytes(chunk[at..at + 4].try_into().ok()?) as usize;
        let raw = u32::from_le_bytes(chunk[at + 4..at + 8].try_into().ok()?) as usize;
        if strings.get(attr_name).map(String::as_str) != Some("package") {
            continue;
        }
        return strings
            .get(raw)
            .cloned()
            .filter(|value| valid_package(value));
    }
    None
}

fn millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_telemetry_never_takes_foreground_busy() {
        let runtime = Runtime::new();
        {
            let mut state = runtime.shared.lock().unwrap();
            state.devices = vec![crate::runtime::Tv {
                name: "Test TV".into(),
                state: "device".into(),
                id: "192.0.2.10:5555".into(),
            }];
            state.selected_device = Some(0);
        }
        let (device, guard) = begin_background(&runtime).expect("background target");
        assert_eq!(device, "192.0.2.10:5555");
        assert!(!runtime.state().busy, "telemetry must not set the footer busy flag");
        assert!(begin_background(&runtime).is_err(), "background work stays serialized");
        drop(guard);
        let (_device, guard) = begin_background(&runtime).expect("background target after drop");
        drop(guard);
        runtime.shared.lock().unwrap().busy = true;
        assert!(begin_background(&runtime).is_err(), "foreground work still wins");
    }

    #[test]
    fn remote_keys_are_allowlisted() {
        assert_eq!(keycode("Home").unwrap(), "KEYCODE_HOME");
        assert_eq!(keycode("Volume up").unwrap(), "KEYCODE_VOLUME_UP");
        assert!(keycode("Power").is_err());
        assert!(keycode("reboot").is_err());
    }

    #[test]
    fn typed_text_stays_plain() {
        assert_eq!(type_text("Hello TV").unwrap(), "Hello%sTV");
        assert_eq!(type_text("rm -rf").unwrap(), "rm%s-rf");
        assert!(type_text("hello;reboot").is_err());
        assert!(type_text("").is_err());
    }

    #[test]
    fn health_uses_the_tv_numbers() {
        let dump = "\
/dev/block/data 10000000 2500000 7500000 25% /data
MemTotal:        2048000 kB
MemAvailable:    1024000 kB
mWifiInfo RSSI: -60, Link speed: 144
192.0.2.0/24 dev eth0 proto kernel scope link src 192.0.2.118
Thermal Status: 0
";
        let formatted = format_health(dump);
        assert!(formatted.contains("Storage|"));
        assert!(formatted.contains("Memory|"));
        assert!(formatted.contains("Ethernet"));
        assert!(formatted.contains("Status 0"));
        assert!(!formatted.contains("11.2 GB"));
        assert!(!formatted.contains("°C"));
    }

    #[test]
    fn log_summary_counts_without_copying_the_text() {
        let summary = summarize_log(
            "ActivityManager: ANR in com.example\nlowmemorykiller: killing\nGPUAUX anb=1\n",
        );
        assert_eq!(summary, "Log|3 recent lines, 1 ANR, 1 low-memory");
        assert!(!summary.contains("com.example"));
    }

    #[test]
    fn clock_stays_quiet_overnight_and_runs_once() {
        let armed = parse_clock("on 23:59");
        assert!(clock_is_due(&armed, "2026-10-19", 23, 59));
        assert!(!clock_is_due(&armed, "2026-10-19", 3, 20));
        let morning = parse_clock("on 07:00");
        assert!(!clock_is_due(&morning, "2026-10-19", 7, 0));
        let done = parse_clock("on 23:59 2026-10-19");
        assert!(!clock_is_due(&done, "2026-10-19", 23, 59));
        assert!(clock_is_due(&done, "2026-10-20", 23, 59));
        assert!(!clock_is_due(&parse_clock("off"), "2026-10-19", 23, 59));
        assert!(!clock_is_due(&parse_clock(""), "2026-10-19", 23, 59));
        assert_eq!(format_clock(&parse_clock("nope")), "off");
        let armed = clock_from_spec("on 23:59").unwrap();
        assert!(armed.armed && armed.hour == 23 && armed.minute == 59);
        assert!(!clock_from_spec("off").unwrap().armed);
        assert!(clock_from_spec("on 25:00").is_err());
    }

    #[test]
    fn apk_reader_names_the_package_and_refuses_home() {
        assert!(refused_package("dev.remotif.launcher"));
        assert!(refused_package("com.spotify.tv.android"));
        assert!(!refused_package("dev.tvstudio.launcher"));
        let path = std::path::Path::new(
            r"C:\workspace\remotif\editor\target\debug\tvstudio-launcher.apk",
        );
        if path.is_file() {
            let bytes = std::fs::read(path).unwrap();
            assert_eq!(apk_package(&bytes).unwrap(), "dev.tvstudio.launcher");
        }
        let home = std::path::Path::new(
            r"C:\workspace\remotif\editor\target\debug\remotif-launcher.apk",
        );
        if home.is_file() {
            let bytes = std::fs::read(home).unwrap();
            assert_eq!(apk_package(&bytes).unwrap(), "dev.remotif.launcher");
        }
    }
}
