//! Bounded, local Motif conversation storage. This format deliberately has no
//! fields for helper sessions, approvals, MCP credentials, or pending plans.
use serde_json::{Value, json};
use std::{fs, io::Read, path::PathBuf};

const VERSION: u64 = 1;
const MAX_FILE: usize = 2 * 1024 * 1024;
const MAX_THREADS: usize = 24;
const MAX_TURNS: usize = 20;
const MAX_TITLE: usize = 160;
const MAX_PROMPT: usize = 32 * 1024;
const MAX_REPLY: usize = 64 * 1024;
const MAX_TRANSCRIPT: usize = 24 * 1024;
static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct Turn {
    pub prompt: String,
    pub reply: String,
    pub status: TurnStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnStatus {
    Pending,
    Complete,
    Interrupted,
}

impl TurnStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Complete => "complete",
            Self::Interrupted => "interrupted",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(Self::Pending),
            "complete" => Some(Self::Complete),
            "interrupted" => Some(Self::Interrupted),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Thread {
    pub id: String,
    pub title: String,
    pub created: u64,
    pub updated: u64,
    pub settled: bool,
    pub model: Option<ModelIdentity>,
    pub turns: Vec<Turn>,
}

#[derive(Clone, Debug)]
pub struct ModelIdentity {
    pub provider: String,
    pub connection_id: Option<String>,
    pub route_id: String,
    pub model_id: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Store {
    pub active: String,
    pub threads: Vec<Thread>,
}

impl Default for Store {
    fn default() -> Self {
        Self::new()
    }
}

impl Store {
    pub fn load() -> Self {
        load_file().unwrap_or_else(|| Self::new())
    }

    pub fn new() -> Self {
        let thread = Thread::new();
        Self {
            active: thread.id.clone(),
            threads: vec![thread],
        }
    }

    pub fn active(&self) -> &Thread {
        self.threads
            .iter()
            .find(|thread| thread.id == self.active)
            .expect("store always has active thread")
    }

    pub fn active_mut(&mut self) -> &mut Thread {
        self.threads
            .iter_mut()
            .find(|thread| thread.id == self.active)
            .expect("store always has active thread")
    }

    pub fn create(&mut self) {
        let thread = Thread::new();
        self.active = thread.id.clone();
        self.threads.insert(0, thread);
        self.threads.truncate(MAX_THREADS);
    }

    pub fn select(&mut self, id: &str) -> bool {
        if self.threads.iter().any(|thread| thread.id == id) {
            self.active = id.to_owned();
            true
        } else {
            false
        }
    }

    pub fn save(&mut self) -> Result<(), String> {
        let mut value = encode(self)?;
        let mut bytes = serde_json::to_vec(&value)
            .map_err(|_| "Could not save Motif conversations.".to_string())?;
        while bytes.len() > MAX_FILE {
            if let Some(index) = self
                .threads
                .iter()
                .rposition(|thread| thread.id != self.active)
            {
                self.threads.remove(index);
            } else if let Some(active) = self
                .threads
                .iter_mut()
                .find(|thread| thread.id == self.active)
            {
                if active.turns.is_empty() {
                    return Err("This Motif conversation is too large to store locally.".into());
                }
                active.turns.remove(0);
            } else {
                return Err("This Motif conversation is too large to store locally.".into());
            }
            value = encode(self)?;
            bytes = serde_json::to_vec(&value)
                .map_err(|_| "Could not save Motif conversations.".to_string())?;
        }
        fs::create_dir_all(path().parent().unwrap())
            .map_err(|_| "Could not create local Motif storage.".to_string())?;
        atomic_write(&path(), &bytes)
    }
}

impl Thread {
    fn new() -> Self {
        let now = now();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        Self {
            id: format!(
                "t-{unique:x}-{:x}",
                NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ),
            title: "New thread".into(),
            created: now,
            updated: now,
            settled: false,
            model: None,
            turns: Vec::new(),
        }
    }

    pub fn set_model(&mut self, model: &crate::composer::ModelChoice) {
        self.model = Some(ModelIdentity {
            provider: bounded(&model.provider, 64),
            connection_id: Some(bounded(&model.connection_id, 256)),
            route_id: bounded(model.selection["routeId"].as_str().unwrap_or(""), 256),
            model_id: bounded(model.selection["modelId"].as_str().unwrap_or(""), 256),
            name: bounded(&model.name, 160),
        });
        self.updated = now();
    }

    pub fn begin_turn(&mut self, prompt: &str) {
        let prompt = bounded(&redact_credentials(prompt), MAX_PROMPT);
        if self.turns.is_empty() {
            self.title = title_from_prompt(&prompt);
        }
        self.turns.push(Turn {
            prompt,
            reply: String::new(),
            status: TurnStatus::Pending,
        });
        if self.turns.len() > MAX_TURNS {
            self.turns.remove(0);
        }
        self.updated = now();
    }

    pub fn finish_pending(&mut self, reply: &str, completed: bool) {
        if let Some(turn) = self
            .turns
            .iter_mut()
            .rev()
            .find(|turn| turn.status == TurnStatus::Pending)
        {
            turn.reply = bounded(&redact_credentials(reply), MAX_REPLY);
            turn.status = if completed {
                TurnStatus::Complete
            } else {
                TurnStatus::Interrupted
            };
            self.updated = now();
        }
    }

    pub fn recover_pending(&mut self) -> bool {
        let mut recovered = false;
        for turn in &mut self.turns {
            if turn.status == TurnStatus::Pending {
                turn.status = TurnStatus::Interrupted;
                recovered = true;
            }
        }
        if recovered {
            self.updated = now();
        }
        recovered
    }

    pub fn discard_last_pending(&mut self) {
        if self
            .turns
            .last()
            .is_some_and(|turn| turn.status == TurnStatus::Pending)
        {
            self.turns.pop();
        }
    }

    pub fn transcript(&self) -> String {
        let mut recent = Vec::new();
        let mut used = 0;
        for (i, turn) in self.turns.iter().enumerate().rev() {
            if turn.status != TurnStatus::Complete {
                continue;
            }
            let pair = format!(
                "Conversation turn {}\nUser: {}\nMotif: {}\n\n",
                i + 1,
                turn.prompt,
                turn.reply
            );
            let remaining = MAX_TRANSCRIPT.saturating_sub(used);
            if pair.len() > remaining {
                if recent.is_empty() && remaining > 0 {
                    recent.push(truncated_turn(i + 1, turn, remaining));
                }
                break;
            }
            used += pair.len();
            recent.push(pair);
        }
        recent.reverse();
        let out = recent.concat();
        out
    }
}

fn path() -> PathBuf {
    crate::native::data().join("motif-conversations.json")
}

fn atomic_write(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::{fs::OpenOptions, io::Write};
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = path.with_extension(format!("{nonce:x}.tmp"));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|_| "Could not create temporary Motif storage.".to_string())?;
    if file.write_all(bytes).and_then(|_| file.sync_all()).is_err() {
        let _ = fs::remove_file(&temporary);
        return Err("Could not finish writing Motif conversations.".into());
    }
    drop(file);
    #[cfg(windows)]
    let published = {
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
        unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), 1 | 8) != 0 }
    };
    #[cfg(not(windows))]
    let published = fs::rename(&temporary, path)
        .and_then(|_| fs::File::open(path.parent().unwrap())?.sync_all())
        .is_ok();
    if !published {
        let _ = fs::remove_file(&temporary);
        return Err("Could not publish Motif conversations.".into());
    }
    Ok(())
}
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn bounded(value: &str, max: usize) -> String {
    value
        .chars()
        .filter(|ch| !ch.is_control() || matches!(ch, '\n' | '\r' | '\t'))
        .take(max)
        .collect()
}

fn title_from_prompt(prompt: &str) -> String {
    bounded(
        &prompt
            .lines()
            .next()
            .unwrap_or(prompt)
            .chars()
            .take(80)
            .collect::<String>(),
        MAX_TITLE,
    )
}

fn truncate_prefix(value: &str, max: usize) -> String {
    if value.len() <= max {
        return value.to_owned();
    }
    let marker = " [later text omitted]";
    let keep = max.saturating_sub(marker.len());
    let mut end = keep.min(value.len());
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{marker}", &value[..end])
}

fn truncate_suffix(value: &str, max: usize) -> String {
    if value.len() <= max {
        return value.to_owned();
    }
    let marker = "[earlier text omitted] ";
    let keep = max.saturating_sub(marker.len());
    let mut start = value.len().saturating_sub(keep);
    while !value.is_char_boundary(start) {
        start += 1;
    }
    format!("{marker}{}", &value[start..])
}

fn truncated_turn(number: usize, turn: &Turn, max: usize) -> String {
    let header = format!("Conversation turn {number}\nUser: ");
    let middle = "\nMotif: ";
    let ending = "\n\n";
    let content_budget = max.saturating_sub(header.len() + middle.len() + ending.len());
    if content_budget == 0 {
        return String::new();
    }
    let prompt_target = (content_budget / 3).min(turn.prompt.len());
    let prompt_budget = prompt_target.max(content_budget.saturating_sub(turn.reply.len()));
    let prompt = truncate_prefix(&turn.prompt, prompt_budget.min(content_budget));
    let reply_budget = content_budget.saturating_sub(prompt.len());
    let reply = truncate_suffix(&turn.reply, reply_budget);
    format!("{header}{prompt}{middle}{reply}{ending}")
}

fn redact_credentials(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut redact_next = false;
    for part in value.split_inclusive(char::is_whitespace) {
        let word = part.trim_end_matches(char::is_whitespace);
        let lower = word.to_ascii_lowercase();
        let credential = lower.trim_start_matches(['"', '\'', '`', '(', '[', '{', '<']);
        let secret_key = [
            "password",
            "passphrase",
            "secret",
            "api_key",
            "apikey",
            "access_token",
            "refresh_token",
            "authorization",
            "private_key",
        ]
        .iter()
        .any(|key| lower.contains(key));
        let marker = [
            "sk-",
            "ghp_",
            "gho_",
            "ghu_",
            "ghs_",
            "ghr_",
            "github_pat_",
            "xox",
            "aiza",
            "akia",
            "ya29.",
        ]
        .iter()
        .any(|prefix| credential.starts_with(prefix))
            || (credential.starts_with("eyj") && word.matches('.').count() == 2);
        let delimiter = word.find(['=', ':']);
        if redact_next {
            output.push_str("[redacted]");
            redact_next =
                credential.trim_matches(['"', '\'', '`', ')', ']', '}', ',', ':']) == "bearer";
        } else if marker {
            output.push_str("[redacted]");
        } else if secret_key && delimiter.is_some() {
            let split = delimiter.unwrap();
            output.push_str(&word[..=split]);
            if split + 1 < word.len() {
                output.push_str("[redacted]");
            } else {
                redact_next = true;
            }
        } else {
            output.push_str(word);
            if lower.trim_matches(['"', '\'', ':', ',', '(', ')', '[', ']']) == "bearer" {
                redact_next = true;
            }
        }
        output.push_str(&part[word.len()..]);
    }
    output
}

fn load_file() -> Option<Store> {
    let path = path();
    let meta = fs::symlink_metadata(&path).ok()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return None;
        }
    }
    if !meta.is_file() || meta.len() as usize > MAX_FILE {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take((MAX_FILE + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > MAX_FILE {
        return None;
    }
    decode(serde_json::from_slice(&bytes).ok()?)
}

fn decode(value: Value) -> Option<Store> {
    exact_keys(&value, &["version", "active", "threads"])?;
    if value["version"].as_u64()? != VERSION {
        return None;
    }
    let active = value["active"].as_str()?.to_owned();
    let rows = value["threads"].as_array()?;
    if rows.is_empty() || rows.len() > MAX_THREADS {
        return None;
    }
    let mut threads = Vec::new();
    for row in rows {
        exact_keys(
            row,
            &[
                "id", "title", "created", "updated", "settled", "model", "turns",
            ],
        )?;
        let id = checked_string(row, "id", 80)?;
        if threads.iter().any(|thread: &Thread| thread.id == id) {
            return None;
        }
        let title = bounded(
            &redact_credentials(&checked_string(row, "title", MAX_TITLE)?),
            MAX_TITLE,
        );
        let created = row["created"].as_u64()?;
        let updated = row["updated"].as_u64()?;
        let settled = row["settled"].as_bool()?;
        let model = if row["model"].is_null() {
            None
        } else {
            let m = &row["model"];
            let model_keys = m.as_object()?;
            if !((model_keys.len() == 4
                && model_keys.keys().all(|key| {
                    ["provider", "route_id", "model_id", "name"].contains(&key.as_str())
                }))
                || (model_keys.len() == 5
                    && model_keys.keys().all(|key| {
                        ["provider", "connection_id", "route_id", "model_id", "name"]
                            .contains(&key.as_str())
                    })))
            {
                return None;
            }
            Some(ModelIdentity {
                provider: checked_string(m, "provider", 64)?,
                connection_id: match m.get("connection_id") {
                    None | Some(Value::Null) => None,
                    Some(_) => Some(checked_string(m, "connection_id", 256)?),
                },
                route_id: checked_string(m, "route_id", 256)?,
                model_id: checked_string(m, "model_id", 256)?,
                name: checked_string(m, "name", 160)?,
            })
        };
        let turns_json = row["turns"].as_array()?;
        if turns_json.len() > MAX_TURNS {
            return None;
        }
        let mut turns = Vec::new();
        for t in turns_json {
            let turn_keys = t.as_object()?;
            if !((turn_keys.len() == 2
                && turn_keys
                    .keys()
                    .all(|key| ["prompt", "reply"].contains(&key.as_str())))
                || (turn_keys.len() == 3
                    && turn_keys
                        .keys()
                        .all(|key| ["prompt", "reply", "status"].contains(&key.as_str()))))
            {
                return None;
            }
            let status = match t.get("status") {
                None => TurnStatus::Complete,
                Some(value) => TurnStatus::parse(value.as_str()?)?,
            };
            turns.push(Turn {
                prompt: checked_string(t, "prompt", MAX_PROMPT)?,
                reply: checked_string(t, "reply", MAX_REPLY)?,
                status,
            });
        }
        threads.push(Thread {
            id,
            title,
            created,
            updated,
            settled,
            model,
            turns,
        });
    }
    if !threads.iter().any(|thread| thread.id == active) {
        return None;
    }
    Some(Store { active, threads })
}

fn exact_keys(value: &Value, keys: &[&str]) -> Option<()> {
    let map = value.as_object()?;
    if map.len() != keys.len() || map.keys().any(|key| !keys.contains(&key.as_str())) {
        None
    } else {
        Some(())
    }
}
fn checked_string(value: &Value, key: &str, max: usize) -> Option<String> {
    let text = value[key].as_str()?;
    if text.chars().count() > max
        || text
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        None
    } else {
        Some(text.to_owned())
    }
}
fn encode(store: &Store) -> Result<Value, String> {
    if store.threads.is_empty()
        || store.threads.len() > MAX_THREADS
        || !store.threads.iter().any(|t| t.id == store.active)
    {
        return Err("Invalid local Motif thread state.".into());
    }
    let rows: Vec<Value> = store.threads.iter().map(|t| {
        json!({"id":bounded(&t.id,80),"title":bounded(&redact_credentials(&t.title),MAX_TITLE),"created":t.created,"updated":t.updated,"settled":t.settled,
            "model":t.model.as_ref().map(|m| json!({"provider":bounded(&m.provider,64),"connection_id":m.connection_id.as_deref().map(|id|bounded(id,256)),"route_id":bounded(&m.route_id,256),"model_id":bounded(&m.model_id,256),"name":bounded(&m.name,160)})),
            "turns":t.turns.iter().take(MAX_TURNS).map(|turn| json!({"prompt":bounded(&redact_credentials(&turn.prompt),MAX_PROMPT),"reply":bounded(&redact_credentials(&turn.reply),MAX_REPLY),"status":turn.status.as_str()})).collect::<Vec<_>>()})
    }).collect();
    Ok(json!({"version":VERSION,"active":store.active,"threads":rows}))
}
