//! First-connection backup, owned by the desktop app: read the TV's current
//! setup, save it per TV on this computer, then read it back. It never moves
//! the latest-session pointer that Restore uses, so it cannot redirect one.
use crate::{native, runtime::BackupId};
use std::path::{Path, PathBuf};
use tvadb::{Engine, Preset, Snapshot, Storage, Transport};

/// Where first backups live on this computer.
pub fn root() -> PathBuf {
    native::data().join("first-backups")
}

fn path(root: &Path, device: &str) -> PathBuf {
    root.join(format!("{}.json", native::safe_name(device)))
}

/// The saved first backup for this TV, if one exists and belongs to it.
pub fn load(root: &Path, device: &str) -> Option<Snapshot> {
    let snapshot: Snapshot =
        serde_json::from_slice(&std::fs::read(path(root, device)).ok()?).ok()?;
    (snapshot.device == device).then_some(snapshot)
}

/// Read the TV through the engine's read-only snapshot, save it durably and
/// confirm the saved copy reads back with the same session.
pub fn record<T: Transport, S: Storage>(
    engine: &mut Engine<T, S>,
    root: &Path,
) -> Result<BackupId, String> {
    let device = engine.device.clone();
    let snapshot = engine.snapshot(&Preset {
        name: "First backup".into(),
        entries: Vec::new(),
    })?;
    native::durable_write(
        &path(root, &device),
        &serde_json::to_vec_pretty(&snapshot).map_err(|e| e.to_string())?,
    )?;
    let saved = load(root, &device).ok_or_else(|| {
        "The backup could not be read back from this computer. Try again.".to_string()
    })?;
    if saved.session_id != snapshot.session_id {
        return Err("The saved backup did not match. Try again.".into());
    }
    Ok(BackupId {
        device,
        session: snapshot.session_id,
    })
}
