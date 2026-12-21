//! Durable cleanup backups for the bridge.
//!
//! Every TV write still goes through `tvadb`'s exact, identity-bound plan and
//! backup before the first change. This module only persists that backup so
//! the phone can offer Undo later, including after a restart.

use std::fs;
use std::path::{Path, PathBuf};

use tvadb::debloat::Backup;
use tvadb::{Snapshot, Storage};

pub struct BackupStore {
    root: PathBuf,
}

impl BackupStore {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            root: data_dir.join("backups"),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn latest_path(&self) -> PathBuf {
        self.root.join("latest.json")
    }

    pub fn save_latest(&self, backup: &Backup) -> Result<(), String> {
        durable_write(
            &self.latest_path(),
            &serde_json::to_vec_pretty(backup).map_err(|error| error.to_string())?,
        )
    }

    pub fn latest(&self) -> Option<Backup> {
        let bytes = fs::read(self.latest_path()).ok()?;
        if bytes.len() > 1024 * 1024 {
            return None;
        }
        serde_json::from_slice::<Backup>(&bytes).ok()
    }

    /// Clears the one-tap Undo pointer while keeping the backup visible in
    /// the library. Repeated Restore from the library remains idempotent.
    pub fn clear_latest(&self) {
        let _ = fs::remove_file(self.latest_path());
    }

    pub fn load(&self, id: &str) -> Option<Backup> {
        if !safe_id(id) {
            return None;
        }
        let bytes = fs::read(self.root.join(id).join("debloat.json")).ok()?;
        if bytes.len() > 1024 * 1024 {
            return None;
        }
        serde_json::from_slice::<Backup>(&bytes).ok()
    }

    pub fn list(&self) -> Vec<StoredBackup> {
        let Ok(entries) = fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut backups = entries
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| {
                let id = entry.file_name().to_string_lossy().to_string();
                if !safe_id(&id) {
                    return None;
                }
                let bytes = fs::read(entry.path().join("debloat.json")).ok()?;
                if bytes.len() > 1024 * 1024 {
                    return None;
                }
                let backup = serde_json::from_slice::<Backup>(&bytes).ok()?;
                let created_at_ms = created_at(&id).or_else(|| {
                    entry
                        .metadata()
                        .ok()
                        .and_then(|meta| meta.modified().ok())
                        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|duration| duration.as_millis() as u64)
                })?;
                Some(StoredBackup {
                    id,
                    backup,
                    created_at_ms,
                })
            })
            .collect::<Vec<_>>();
        backups.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms));
        backups
    }
}

pub struct StoredBackup {
    pub id: String,
    pub backup: Backup,
    pub created_at_ms: u64,
}

pub struct DiskStorage {
    pub directory: PathBuf,
    pub store_root: PathBuf,
    pub backup_id: String,
}

impl DiskStorage {
    pub fn new(store_root: &Path, backup_id: &str) -> Self {
        Self {
            directory: store_root.join(backup_id),
            store_root: store_root.to_path_buf(),
            backup_id: backup_id.to_string(),
        }
    }
}

impl Storage for DiskStorage {
    fn save_debloat(&mut self, backup: &tvadb::debloat::Backup) -> Result<String, String> {
        let path = self.directory.join("debloat.json");
        durable_write(
            &path,
            &serde_json::to_vec_pretty(backup).map_err(|error| error.to_string())?,
        )?;
        // A second, self-contained copy makes restart recovery independent of
        // the directory layout.
        durable_write(
            &self.store_root.join("latest.json"),
            &serde_json::to_vec_pretty(backup).map_err(|error| error.to_string())?,
        )?;
        Ok(path.to_string_lossy().into_owned())
    }

    fn save_cleanup(&mut self, plan: &tvadb::cleanup::Plan) -> Result<String, String> {
        let path = self.directory.join("cleanup.json");
        durable_write(
            &path,
            &serde_json::to_vec_pretty(plan).map_err(|error| error.to_string())?,
        )?;
        Ok(path.to_string_lossy().into_owned())
    }

    fn save_snapshot(&mut self, snapshot: &Snapshot) -> Result<String, String> {
        let path = self.directory.join("snapshot.json");
        durable_write(
            &path,
            &serde_json::to_vec_pretty(snapshot).map_err(|error| error.to_string())?,
        )?;
        Ok(path.to_string_lossy().into_owned())
    }

    fn save_image(&mut self, name: &str, bytes: &[u8]) -> Result<String, String> {
        if name.contains(['/', '\\']) || name.contains("..") {
            return Err("Invalid local capture name.".into());
        }
        let path = self.directory.join(name);
        durable_write(&path, bytes)?;
        Ok(path.to_string_lossy().into_owned())
    }

    fn save_diagnostic(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.save_image(name, bytes).map(|_| ())
    }
}

/// Read-only engines (inventory, preview) never persist.
pub struct NoStorage;

impl Storage for NoStorage {
    fn save_snapshot(&mut self, _: &Snapshot) -> Result<String, String> {
        Err("Read-only bridge operation cannot save a snapshot.".into())
    }

    fn save_image(&mut self, _: &str, _: &[u8]) -> Result<String, String> {
        Err("Read-only bridge operation cannot save an image.".into())
    }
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

/// Backup ids become directory names, so keep them conservative. `tvadb`
/// validates the same character set before any restore.
pub fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 96
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

fn created_at(id: &str) -> Option<u64> {
    id.rsplit_once('.')
        .and_then(|(_, nanos)| nanos.parse().ok())
}
