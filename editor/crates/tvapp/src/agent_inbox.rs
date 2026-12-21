//! Bounded per-user request/result files. No file contains approval authority.
use crate::native;
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use tvadb::agent::{self, Operation, Request};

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
pub fn root() -> PathBuf {
    native::data().join("agent-inbox-v1")
}
fn checked(directory: &Path) -> Result<(), String> {
    // Reject existing linked ancestors before creating any children through them.
    for ancestor in directory.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err("Linked inbox directories are not supported.".into());
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if metadata.file_attributes() & 0x400 != 0 {
                        return Err("Reparse-point inbox directories are not supported.".into());
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("Cannot inspect the agent data directory.".into()),
        }
    }
    fs::create_dir_all(directory).map_err(|_| "Cannot create the local agent inbox.")?;
    for ancestor in directory.ancestors() {
        let metadata =
            fs::symlink_metadata(ancestor).map_err(|_| "Cannot inspect the agent inbox.")?;
        if metadata.file_type().is_symlink() {
            return Err("Linked inbox directories are not supported.".into());
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err("Reparse-point inbox directories are not supported.".into());
            }
        }
    }
    Ok(())
}
/// OS-held ownership of this exact native agent data root. Never delete/replace the lock file.
/// The OS releases its lock when the last bridge/worker/storage handle closes, including crashes.
pub struct Owner {
    _file: fs::File,
    directory: PathBuf,
}
impl Owner {
    pub fn acquire() -> Result<std::sync::Arc<Self>, String> {
        let directory = native::data();
        checked(&directory)?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Open the final object without following reparse points, and forbid deletion/rename.
            options.custom_flags(0x00200000).share_mode(3);
        }
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(0x100);
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(0x20000);
        }
        let file=options.open(directory.join("agent-owner.lock")).map_err(|_|"Cannot acquire exclusive agent data ownership. Another Remotif instance may own it, or the data folder is unavailable. Use the owning app or close it normally and reopen this app. Agent requests and recovery are blocked.")?;
        let metadata = file
            .metadata()
            .map_err(|_| "Cannot inspect the exclusive agent ownership file.")?;
        if !metadata.is_file() {
            return Err(
                "Invalid exclusive agent ownership file. Agent requests and recovery are blocked."
                    .into(),
            );
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err("Linked agent ownership files are not supported.".into());
            }
        }
        file.try_lock().map_err(|_|"Cannot acquire exclusive agent data ownership. Another Remotif instance may own it, or file locking is unavailable. Use the owning app or close it normally and reopen this app. Agent requests and recovery are blocked.")?;
        Ok(std::sync::Arc::new(Self {
            _file: file,
            directory,
        }))
    }
    fn check(&self) -> Result<(), String> {
        if self.directory != native::data() {
            return Err(
                "Agent data root changed. Exclusive ownership is invalid; nothing was written."
                    .into(),
            );
        }
        Ok(())
    }
}
pub fn read(path: &Path) -> Result<Value, String> {
    checked(path.parent().ok_or("Missing inbox directory.")?)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x00200000);
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(0x100);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(0x20000);
    }
    let file = options
        .open(path)
        .map_err(|_| "Local agent file is unavailable.")?;
    let metadata = file
        .metadata()
        .map_err(|_| "Cannot inspect local agent file.")?;
    if !metadata.is_file() || metadata.len() > agent::MAX_MESSAGE as u64 {
        return Err("Invalid or oversized agent file.".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err("Linked agent files are not supported.".into());
        }
    }
    let mut bytes = Vec::new();
    file.take((agent::MAX_MESSAGE + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "Cannot read local agent file.")?;
    if bytes.len() > agent::MAX_MESSAGE {
        return Err("Oversized agent file.".into());
    }
    serde_json::from_slice(&bytes).map_err(|_| "Malformed local agent JSON.".into())
}
pub fn atomic(path: &Path, value: &Value) -> Result<(), String> {
    checked(path.parent().ok_or("Missing inbox directory.")?)?;
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    if bytes.len() > agent::MAX_MESSAGE {
        return Err("Agent result is too large.".into());
    }
    let temporary = path.with_extension(format!("{}.tmp", id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|_| "Cannot save local agent state.")?;
    let written = file.write_all(&bytes).and_then(|_| file.sync_all());
    drop(file);
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
        return Err("Cannot finish saving local agent state.".into());
    }
    #[cfg(windows)]
    let renamed = {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
        }
        let source = temporary
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>();
        let destination = path
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>();
        // Replace atomically and request write-through before any TV mutation.
        unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), 1 | 8) != 0 }
    };
    #[cfg(not(windows))]
    let renamed = fs::rename(&temporary, path)
        .and_then(|_| fs::File::open(path.parent().unwrap())?.sync_all())
        .is_ok();
    if !renamed {
        let _ = fs::remove_file(&temporary);
        return Err("Cannot publish durable local agent state.".into());
    }
    Ok(())
}

pub fn queue(operation: Operation) -> Result<String, String> {
    let directory = root().join("requests");
    checked(&directory)?;
    if fs::read_dir(&directory)
        .map_err(|_| "Cannot inspect inbox.")?
        .take(agent::MAX_PENDING + 1)
        .count()
        >= agent::MAX_PENDING
    {
        return Err(
            "Agent inbox is full. Open Remotif and resolve requests before retrying.".into(),
        );
    }
    let request = Request {
        version: 1,
        id: id(),
        created: now(),
        operation,
    };
    request.validate(now())?;
    atomic(
        &directory.join(format!("{}.json", request.id)),
        &serde_json::to_value(&request).map_err(|e| e.to_string())?,
    )?;
    Ok(request.id)
}
pub fn result(id: &str) -> Result<Value, String> {
    if !agent::valid_id(id) {
        return Err("Invalid request ID.".into());
    }
    if let Some(value) = read_result(id)? {
        return Ok(value);
    }
    let requests = root().join("requests").join(format!("{id}.json"));
    if request_state(&requests, id)?.as_deref() == Some("queued") {
        if let Some(value) = read_result(id)? {
            return Ok(value);
        }
        return Ok(json!({
            "status":"queued",
            "next_step":"Remotif has queued this request. Poll request_status for processing or a result."
        }));
    }
    let consumed = root().join("consumed").join(format!("{id}.json"));
    if request_state(&consumed, id)?.as_deref() == Some("processing") {
        if let Some(value) = read_result(id)? {
            return Ok(value);
        }
        return Ok(json!({
            "status":"processing",
            "next_step":"Remotif is processing this request. Poll request_status for its result."
        }));
    }
    if let Some(value) = read_result(id)? {
        return Ok(value);
    }
    Ok(json!({
        "status":"expired",
        "next_step":"This request expired or is no longer available. Queue a new request."
    }))
}

fn path_exists(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err("Cannot inspect local agent state.".into()),
    }
}

fn read_result(id: &str) -> Result<Option<Value>, String> {
    let path = root().join("results").join(format!("{id}.json"));
    if !path_exists(&path)? {
        return Ok(None);
    }
    let value = match read(&path) {
        Ok(value) => value,
        Err(_) if !path_exists(&path)? => return Ok(None),
        Err(error) => return Err(error),
    };
    if value.as_object().is_none_or(|map| {
        map.len() != 4
            || !["version", "request_id", "status", "result"]
                .iter()
                .all(|key| map.contains_key(*key))
    }) || value["version"].as_u64() != Some(1)
        || value["request_id"].as_str() != Some(id)
        || value["status"].as_str().is_none()
        || !value["result"].is_object()
    {
        return Err("Invalid local agent result.".into());
    }
    Ok(Some(value))
}

fn request_state(path: &Path, id: &str) -> Result<Option<String>, String> {
    if !path_exists(path)? {
        return Ok(None);
    }
    let value = match read(path) {
        Ok(value) => value,
        Err(_) if !path_exists(path)? => return Ok(None),
        Err(error) => return Err(error),
    };
    let request = match serde_json::from_value::<Request>(value) {
        Ok(request) if request.id == id => request,
        _ => return Ok(Some("expired".into())),
    };
    if request.validate(now()).is_err() {
        return Ok(Some("expired".into()));
    }
    Ok(Some(
        if path
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            == Some("requests")
        {
            "queued"
        } else {
            "processing"
        }
        .into(),
    ))
}

/// Preserve the operation outcome and opaque review/recovery IDs even if optional details
/// exceed the transport budget. Size errors are per-request delivery errors, not a disk fault
/// that permanently blocks the queue. Native plans/approval/backup authority are unchanged.
fn reply_envelope(id: &str, status: &str, value: Value) -> Value {
    let mut envelope=json!({"version":1,"request_id":id,"status":status,"result":value});
    let bytes=serde_json::to_vec(&envelope).map(|v|v.len()).unwrap_or(usize::MAX);
    if bytes<=agent::MAX_MESSAGE {return envelope;}
    let original=&envelope["result"];
    let mut bounded=json!({"error":"result_too_large","details_omitted":true,"original_result_bytes":bytes,
        "message":"Operation status is preserved, but response details exceeded the local MCP size limit. Inspect the native review/current TV state; do not repeat a TV action to retrieve its result.",
        "next_step":"Use a smaller read or preview. Native confirmation is still required for changes; no TV action was retried."});
    for key in ["plan_id","snapshot_id","identity","action"] {
        if let Some(text)=original[key].as_str().filter(|s|s.len()<=256) {bounded[key]=json!(text);}
    }
    for key in ["tv_writes","undo"] {
        if let Some(flag)=original[key].as_bool() {bounded[key]=json!(flag);}
    }
    envelope["result"]=bounded;
    envelope
}

pub fn reply(id: &str, status: &str, value: Value) -> Result<(), String> {
    if !agent::valid_id(id) {
        return Err("Invalid request ID.".into());
    }
    if let Some(existing) = read_result(id)? {
        let current = existing["status"].as_str().unwrap_or("");
        if matches!(
            current,
            "completed" | "rejected" | "cancelled" | "error_with_backup" | "expired"
        ) && current != status
        {
            return Ok(());
        }
    }
    atomic(
        &root().join("results").join(format!("{id}.json")),
        &reply_envelope(id,status,value),
    )
}
fn prune(directory: &Path) -> Result<(), String> {
    checked(directory)?;
    let files = fs::read_dir(directory)
        .map_err(|_| "Cannot inspect agent history.")?
        .take(257)
        .filter_map(Result::ok)
        .collect::<Vec<_>>();
    for file in &files {
        let name = file.file_name().to_string_lossy().into_owned();
        if !name.strip_suffix(".json").is_some_and(agent::valid_id) {
            continue;
        }
        let metadata =
            fs::symlink_metadata(file.path()).map_err(|_| "Cannot inspect history file.")?;
        let age = metadata
            .modified()
            .ok()
            .and_then(|time| time.elapsed().ok())
            .map(|age| age.as_secs())
            .unwrap_or(0);
        if age > agent::TTL + 10 {
            let _ = fs::remove_file(file.path());
        }
    }
    if fs::read_dir(directory)
        .map_err(|_| "Cannot inspect agent history.")?
        .take(257)
        .count()
        > 256
    {
        return Err(
            "Agent history limit reached. Wait two minutes and retry in a new session.".into(),
        );
    }
    Ok(())
}
pub fn claim(owner: &Owner) -> Result<Option<Request>, String> {
    owner.check()?;
    prune(&root().join("consumed"))?;
    prune(&root().join("results"))?;

    let directory = root().join("requests");
    checked(&directory)?;
    let mut files = fs::read_dir(&directory)
        .map_err(|_| "Cannot inspect agent requests.")?
        .take(agent::MAX_PENDING + 1)
        .filter_map(Result::ok)
        .collect::<Vec<_>>();
    if files.len() > agent::MAX_PENDING {
        return Err("Too many local agent files. Resolve the inbox before retrying.".into());
    }
    files.sort_by_key(|file| file.file_name());
    for file in files {
        let name = file.file_name().to_string_lossy().into_owned();
        let Some(id) = name.strip_suffix(".json").filter(|id| agent::valid_id(id)) else {
            continue;
        };
        let processing = root().join("consumed");
        checked(&processing)?;
        let destination = processing.join(&name);
        if destination.exists() {
            let _ = fs::remove_file(file.path());
            continue;
        }
        // A same-account file is data, never an authorization or snapshot record.
        let request = read(&file.path()).and_then(|value| {
            serde_json::from_value::<Request>(value)
                .map_err(|_| "Invalid request schema.".to_string())
        });
        fs::rename(file.path(), &destination).map_err(|_| "Cannot consume local agent request.")?;
        match request {
            Ok(request) if request.id == id => {
                request.validate(now()).map_err(|error| {
                    let _ = reply(id, "rejected", json!({"message":error}));
                    error
                })?;
                return Ok(Some(request));
            }
            _ => {
                reply(
                    id,
                    "rejected",
                    json!({"message":"Invalid request. No TV changes were made."}),
                )?;
            }
        }
    }
    Ok(None)
}
/// A restart cancels old requests/results, never revives their transient approval state.
pub fn restart_pending(owner: &Owner) -> Result<(), String> {
    owner.check()?;
    for folder in ["requests", "results"] {
        let directory = root().join(folder);
        checked(&directory)?;
        let bound = if folder == "requests" {
            agent::MAX_PENDING
        } else {
            256
        };
        let files = fs::read_dir(&directory)
            .map_err(|_| "Cannot inspect pending agent requests.")?
            .take(bound + 1)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "Cannot inspect pending agent requests.")?;
        if files.len() > bound {
            return Err("Agent inbox exceeds its limit. Pending requests remain blocked; close the agent connection and retry.".into());
        }
        for file in files {
            let name = file.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_suffix(".json").filter(|id| agent::valid_id(id)) else {
                continue;
            };
            if folder == "requests" {
                let consumed = root().join("consumed");
                checked(&consumed)?;
                let destination = consumed.join(&name);
                if destination.exists() {
                    fs::remove_file(file.path()).map_err(|_| "Cannot discard replayed request.")?;
                } else {
                    fs::rename(file.path(), destination)
                        .map_err(|_| "Cannot cancel old request.")?;
                }
                reply(
                    id,
                    "cancelled",
                    json!({"message":"Native app restarted. Request a new preview; previous plans and confirmations are invalid."}),
                )?;
            } else {
                let value = read(&file.path())?;
                if ["awaiting_user", "preview_ready"]
                    .contains(&value["status"].as_str().unwrap_or(""))
                {
                    reply(
                        id,
                        "cancelled",
                        json!({"message":"Native app restarted. Request a new preview."}),
                    )?;
                }
            }
        }
    }
    let directory = root().join("consumed");
    checked(&directory)?;
    let files = fs::read_dir(&directory)
        .map_err(|_| "Cannot inspect processing agent requests.")?
        .take(257)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Cannot inspect processing agent requests.")?;
    if files.len() > 256 {
        return Err("Processing inbox exceeds its limit. Requests remain blocked; close the agent connection and retry.".into());
    }
    for file in files {
        let name = file.file_name().to_string_lossy().into_owned();
        let Some(id) = name.strip_suffix(".json").filter(|id| agent::valid_id(id)) else {
            continue;
        };
        // A durable result wins over recovery of the consumed request. In particular,
        // never replace a completed result with a restart cancellation.
        if read_result(id)?.is_some() {
            continue;
        }
        let request = read(&file.path()).and_then(|value| {
            serde_json::from_value::<Request>(value)
                .map_err(|_| "Invalid consumed request schema.".to_string())
        });
        match request {
            Ok(request) if request.id == id && request.validate(now()).is_ok() => reply(
                id,
                "cancelled",
                json!({"message":"Native app restarted while this request was processing. It will not resume; inspect the current TV state before retrying a change."}),
            )?,
            Ok(request) if request.id == id => reply(
                id,
                "expired",
                json!({"message":"This processing request expired while Remotif was closed. Queue a new request."}),
            )?,
            _ => reply(
                id,
                "rejected",
                json!({"message":"Invalid consumed request. No request was resumed."}),
            )?,
        }
    }
    Ok(())
}
fn recovery_path() -> PathBuf {
    native::data().join("agent-recovery-v1").join("active.json")
}
pub fn snapshot_path(id: &str) -> Result<PathBuf, String> {
    if !agent::valid_id(id) {
        return Err("Invalid relative recovery ID.".into());
    }
    Ok(native::data()
        .join("agent-backups")
        .join(id)
        .join("snapshot.json"))
}
pub struct SavedRecovery {
    pub record: agent::Recovery,
    pub original: tvadb::Snapshot,
    pub path: PathBuf,
}
fn recovery_record() -> Result<Option<agent::Recovery>, String> {
    let path = recovery_path();
    match fs::symlink_metadata(&path) {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot inspect saved recovery metadata.".into()),
    }
    let value = read(&path)?;
    let record: agent::Recovery = serde_json::from_value(value.clone())
        .map_err(|_| "Saved recovery metadata has an invalid schema. Nothing was restored.")?;
    if serde_json::to_value(&record).map_err(|e| e.to_string())? != value
        || record.version != 2
        || record.producer != "remotif-agent-cleanup"
        || !agent::valid_id(&record.snapshot_id)
    {
        return Err("Saved recovery metadata is invalid or from an older incomplete backup. Exact raw package-state recovery is unavailable; nothing was restored.".into());
    }
    Ok(Some(record))
}
pub fn load_recovery(owner: &Owner) -> Result<Option<SavedRecovery>, String> {
    owner.check()?;
    let Some(record) = recovery_record()? else {
        return Ok(None);
    };
    if record.state == agent::RecoveryState::Restored {
        return Ok(None);
    }
    let path = snapshot_path(&record.snapshot_id)?;
    let value = read(&path)?;
    let original: tvadb::Snapshot = serde_json::from_value(value.clone())
        .map_err(|_| "Saved agent snapshot is invalid. Nothing was restored.")?;
    if serde_json::to_value(&original).map_err(|e| e.to_string())? != value {
        return Err("Saved snapshot has unknown or missing fields. Nothing was restored.".into());
    }
    record.validate(&original)?;
    Ok(Some(SavedRecovery {
        record,
        original,
        path,
    }))
}
pub fn mark_restored(owner: &Owner, id: &str) -> Result<(), String> {
    owner.check()?;
    let mut record =
        recovery_record()?.ok_or("Recovery metadata is unavailable; the backup is retained.")?;
    if record.snapshot_id != id {
        return Err("Recovery record changed. No different record was consumed.".into());
    }
    record.state = agent::RecoveryState::Restored;
    atomic(
        &recovery_path(),
        &serde_json::to_value(record).map_err(|e| e.to_string())?,
    )
}
/// Native-only backup storage. It does not overwrite the ordinary latest-session pointer.
pub struct Backup {
    owner: std::sync::Arc<Owner>,
    directory: PathBuf,
    recovery: Option<(String, agent::Selection)>,
}
impl Backup {
    pub fn for_apply(
        owner: std::sync::Arc<Owner>,
        name: String,
        selection: agent::Selection,
    ) -> Self {
        let mut backup = Self::new(owner);
        backup.recovery = Some((name, selection));
        backup
    }
    pub fn new(owner: std::sync::Arc<Owner>) -> Self {
        Self {
            owner,
            directory: native::data().join("agent-backups").join(id()),
            recovery: None,
        }
    }
}
impl tvadb::Storage for Backup {
    fn save_snapshot(&mut self, snapshot: &tvadb::Snapshot) -> Result<String, String> {
        self.owner.check()?;
        let path = self.directory.join("snapshot.json");
        let record = if let Some((name, selection)) = &self.recovery {
            if recovery_record()?.is_some_and(|record| record.state == agent::RecoveryState::Active)
            {
                return Err("An agent backup still needs Undo. Reopen the Agent page and restore it before another apply.".into());
            }
            let id = self
                .directory
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("Invalid generated backup ID.")?;
            Some(agent::Recovery::new(
                id.into(),
                name.clone(),
                selection.clone(),
                snapshot,
            )?)
        } else {
            None
        };
        atomic(
            &path,
            &serde_json::to_value(snapshot).map_err(|e| e.to_string())?,
        )?;
        // Both the exact snapshot and its bounded recovery pointer are durable before TV writes.
        if let Some(record) = record {
            atomic(
                &recovery_path(),
                &serde_json::to_value(record).map_err(|e| e.to_string())?,
            )?;
        }
        Ok(path.to_string_lossy().into_owned())
    }
    fn save_image(&mut self, _: &str, _: &[u8]) -> Result<String, String> {
        Err("Agent cleanup does not capture images.".into())
    }
}

#[cfg(test)]
mod bounded_reply_tests {
    use super::*;
    #[test]
    fn oversized_result_returns_bounded_explicit_delivery_error() {
        let out=reply_envelope("123-456-0","preview_ready",json!({"plan_id":"plan-123","summary":"x".repeat(agent::MAX_MESSAGE)}));
        assert!(serde_json::to_vec(&out).unwrap().len()<agent::MAX_MESSAGE);
        assert_eq!(out["result"]["error"],"result_too_large");
        assert_eq!(out["result"]["plan_id"],"plan-123");
        assert_eq!(out["status"],"preview_ready");
    }
    #[test]
    fn small_receipts_and_operation_outcomes_are_preserved() {
        let value=json!({"tv_writes":false,"message":"done"});
        let out=reply_envelope("123-456-0","completed",value.clone());
        assert_eq!(out["result"],value);
        let out=reply_envelope("123-456-0","completed",json!({"snapshot_id":"saved-123","details":"x".repeat(agent::MAX_MESSAGE)}));
        assert_eq!(out["status"],"completed");
        assert_eq!(out["result"]["snapshot_id"],"saved-123");
        assert_eq!(out["result"]["details_omitted"],true);
    }
}
