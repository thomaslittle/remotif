//! Exact setting reads/writes, physical-TV identity and durable recovery records.
//!
//! Settings are read with `settings list` (not `settings get`) so an absent value, an empty
//! value and the literal text `null` stay distinguishable. Values travel as a single shell
//! argument, so they stay well inside the Windows command line; longer values (design
//! documents) are pushed as a file by their own module.

use std::fs;
use std::path::Path;

use serde_json::Value;

/// Runs one ADB command for an already selected device and returns trimmed text.
pub type Adb<'a> = dyn FnMut(&[&str]) -> Result<String, String> + 'a;

pub fn owner_with(device: &str, adb: &mut Adb) -> Result<Value, String> {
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

/// Read list output, not `get`, to preserve absent, empty and literal "null".
pub fn read_setting_with(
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

/// Read one setting with `settings get`. `null` is how the platform spells an absent key; a design
/// chunk, manifest or legacy value can never legitimately be the literal text `null`.
pub fn get_setting_with(
    adb: &mut Adb,
    namespace: &str,
    key: &str,
    max: usize,
) -> Result<Option<String>, String> {
    let value = adb(&["shell", "settings", "get", namespace, key])?;
    if value == "null" {
        return Ok(None);
    }
    if value.len() > max || value.contains(['\n', '\r']) {
        return Err(
            "The TV returned a setting that cannot be read safely. Nothing was changed.".into(),
        );
    }
    Ok(Some(value))
}

pub fn saved_setting(record: &Value, key: &str) -> Result<Option<String>, String> {
    match record.get(key) {
        Some(Value::Null) => Ok(None),
        Some(Value::String(value))
            if value.len() <= 32768 && !value.chars().any(char::is_control) =>
        {
            Ok(Some(value.clone()))
        }
        _ => Err("A setting in the backup is missing or invalid. Nothing was changed.".into()),
    }
}

/// Write a setting and read it back. `None` deletes the key so absence is restored exactly.
pub fn write_setting_with(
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

pub fn durable_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let parent = path
        .parent()
        .ok_or("Could not create a local backup folder.")?;
    fs::create_dir_all(parent)
        .map_err(|_| "Could not create a local backup folder.".to_string())?;
    let temporary = path.with_extension("tmp");
    let mut file =
        fs::File::create(&temporary).map_err(|_| "Could not save a local backup.".to_string())?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| "Could not finish saving a local backup.".to_string())?;
    drop(file);
    fs::rename(&temporary, path).map_err(|_| "Could not finish saving a local backup.".to_string())
}

pub fn save_record(path: &Path, record: &Value) -> Result<(), String> {
    durable_write(
        path,
        &serde_json::to_vec_pretty(record).map_err(|e| e.to_string())?,
    )?;
    let saved: Value = serde_json::from_slice(
        &fs::read(path).map_err(|_| "The saved recovery record could not be read.")?,
    )
    .map_err(|_| "The saved recovery record is invalid.")?;
    if &saved != record {
        return Err("The saved recovery record does not match. Nothing was changed.".into());
    }
    Ok(())
}

pub fn load_record(path: &Path, owner: &Value) -> Result<Value, String> {
    let bytes = fs::read(path).map_err(
        |_| "No verified backup exists for this TV. Older unbound backups cannot be used.",
    )?;
    let record: Value =
        serde_json::from_slice(&bytes).map_err(|_| "The recovery record is invalid.")?;
    if record["version"] != 1 || &record["owner"] != owner {
        return Err(
            "The saved backup does not match this physical TV. Nothing was changed.".into(),
        );
    }
    Ok(record)
}
