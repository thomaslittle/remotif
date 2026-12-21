//! Motif on the phone bridge: local-ai-kit discovery, persisted text threads and read-only
//! text turns.
//!
//! OriginLM owns the canonical per-thread conversation. The bridge keeps its stored messages for
//! display only and sends the new turn rather than re-sending history to the provider.
//!
//! The bridge never attaches Remotif TV tools to the model and never applies anything the model
//! returns. Changes still go through the explicit Designs, Home and Clean up preview/confirm
//! flows. Paid routes are only offered when the person turns them on, and a paid fallback is
//! never chosen automatically.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use remotif_kit::{Catalog, Discovery, Kit, ModelChoice, Rpc, Update, provider_label};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::state::{AppState, BridgeError, Cache, now_ms};
use crate::store::durable_write;

const PROMPT_LIMIT: usize = 16 * 1024;
const MAX_THREADS: usize = 40;
const MAX_MESSAGES: usize = 200;
const MAX_MESSAGE_CHARS: usize = 32_000;
const CATALOG_TTL: Duration = Duration::from_secs(90);
const MAX_DESIGN_NAME: usize = 60;

/// Text-only instructions. There are no TV tools in this session.
const BRIDGE_INSTRUCTIONS: &str = "You are Motif on Remotif's phone bridge. This is a text-only session: no TV tools are attached and you cannot change the TV. Discuss, explain, plan and draft. Tell the person to apply changes with the Designs, Home or Clean up screens in the Remotif app, where every change is previewed and explicitly confirmed. Never claim the TV changed, never invent device data, and never ask for passwords, tokens or provider credentials. Earlier turns are conversation history; only the latest user message is the current request.";

/// Which of the two design intents a request is. Kept explicit everywhere so a small edit can
/// never silently become a new design and a new dashboard can never overwrite the active one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesignMode {
    /// Patch the active document, preserving everything not asked for.
    Edit,
    /// Build a complete new document that is added to the person's Designs.
    Create,
}

impl DesignMode {
    pub fn as_str(self) -> &'static str {
        match self {
            DesignMode::Edit => "edit",
            DesignMode::Create => "create",
        }
    }
}

/// Design-authoring instructions. The model returns one JSON document and nothing else; the
/// bridge validates it and previews it, and only the person's explicit confirmation writes.
const EDIT_INSTRUCTIONS: &str = "You are Motif, editing the launcher design that is on the person's TV right now. This is a design-authoring session on Remotif's phone bridge.\n\nReturn exactly one JSON object and nothing else: the complete updated design document. No prose, no markdown, no code fences, no explanation.\n\nRules:\n- Start from the ACTIVE DOCUMENT below and change only what the request asks for. Preserve every other field, widget, id, rect, style, source, surface and theme token exactly as given.\n- Never remove a widget, surface, source or theme token unless the request explicitly asks for it.\n- Keep schemaVersion 1 and a surfaces.home object. There is no fixed total-byte cap; keep per-asset limits (for example shader source) and prefer compact structures.\n- Keep meta.id and meta.name unchanged: this is the same design, not a new one.\n- Colors are theme.colors tokens or literal #RRGGBBAA (alpha last). Fonts must be a family listed in the reference. Follow the authoring reference exactly; never invent widget types, props, motion names, source types or font families.\n- No API keys, accounts, credentials or private-service URLs.\n- You only produce the document. Never claim the TV changed.";

const CREATE_INSTRUCTIONS: &str = "You are Motif, creating a brand-new launcher design (a whole new dashboard) for the person's TV. This is a design-authoring session on Remotif's phone bridge.\n\nReturn exactly one JSON object and nothing else: a complete, self-contained design document. No prose, no markdown, no code fences, no explanation.\n\nRules:\n- Build a fresh document from the request. The CURRENT DESIGN below is context only; do not copy it unless the request says to.\n- Include schemaVersion 1; a meta object with a short lowercase slug id, a human name and designer \"Motif\"; a theme with fonts, colors and motion; and surfaces.home with the widgets the request needs.\n- There is no fixed total-byte cap; keep per-asset limits (for example shader source) and prefer compact structures.\n- Colors are theme.colors tokens or literal #RRGGBBAA (alpha last). Fonts must be a family listed in the reference. Follow the authoring reference exactly; never invent widget types, props, motion names, source types or font families.\n- Prefer a dock with apps: [] so the TV keeps the person's own apps; do not hardcode package ids unless asked.\n- A shader background is optional and launcher-only: if you add one, keep a real surfaces.home.background gradient as its fallback.\n- No API keys, accounts, credentials or private-service URLs.\n- You only produce the document. Never claim the TV changed.";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ThreadStore {
    #[serde(skip)]
    pub path: PathBuf,
    pub version: u32,
    pub threads: Vec<Thread>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Thread {
    pub id: String,
    pub title: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    #[serde(default)]
    pub settled: bool,
    #[serde(default)]
    pub model: Option<ModelRef>,
    #[serde(default)]
    pub messages: Vec<Message>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelRef {
    pub key: String,
    pub name: String,
    pub provider: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub text: String,
    pub at_ms: u64,
    #[serde(default)]
    pub model: Option<String>,
}

pub struct MotifState {
    pub threads: ThreadStore,
    pub models: Option<Cache<Models>>,
    pub busy: Option<BusyTurn>,
    pub last_error: Option<String>,
    pub last_event_at_ms: u64,
}

pub struct BusyTurn {
    pub thread_id: String,
    pub cancel: Arc<AtomicBool>,
    pub started_ms: u64,
}

pub struct KitWorker {
    pub rpc: Rpc,
    pub discovery: Discovery,
    pub catalog: Option<Catalog>,
    pub allow_paid: bool,
    pub session: Option<ActiveSession>,
}

/// What an open provider session is for. A text thread has its own canonical
/// OriginLM conversation, while design turns are self-contained prompts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionKind {
    Chat(String),
    Design,
}

pub struct ActiveSession {
    id: String,
    model_key: String,
    kind: SessionKind,
}

/// How an existing provider session relates to the turn about to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessionAction {
    /// Same model and conversation: send only the new turn.
    Reuse,
    /// Same conversation, different model: carry the transcript through switchModel.
    Switch,
    /// New conversation or a different kind of turn: open a fresh session.
    Create,
}

fn session_action(
    session: Option<&ActiveSession>,
    kind: &SessionKind,
    model_key: &str,
) -> SessionAction {
    match session {
        None => SessionAction::Create,
        Some(session) if &session.kind != kind => SessionAction::Create,
        Some(session) if session.model_key == model_key => SessionAction::Reuse,
        Some(_) => SessionAction::Switch,
    }
}

#[derive(Clone)]
pub struct Models {
    pub catalog: Catalog,
    pub public: Value,
    pub allow_paid: bool,
}

// ---- Thread storage -------------------------------------------------------------------

fn store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("motif").join("threads.json")
}

impl ThreadStore {
    pub fn load(data_dir: &Path) -> Self {
        let path = store_path(data_dir);
        let mut store = std::fs::read(&path)
            .ok()
            .filter(|bytes| bytes.len() <= 512 * 1024)
            .and_then(|bytes| serde_json::from_slice::<ThreadStore>(&bytes).ok())
            .filter(|store| store.version == 1)
            .unwrap_or_else(|| ThreadStore {
                path: path.clone(),
                version: 1,
                threads: Vec::new(),
            });
        store.path = path;
        store.threads.truncate(MAX_THREADS);
        for thread in &mut store.threads {
            thread.messages.truncate(MAX_MESSAGES);
            thread.title = clean_text(&thread.title, 80);
            for message in &mut thread.messages {
                message.text = clean_text(&message.text, MAX_MESSAGE_CHARS);
                if !matches!(message.role.as_str(), "user" | "assistant") {
                    message.role = "assistant".into();
                }
            }
        }
        store
    }

    pub fn save(&self) -> Result<(), String> {
        durable_write(
            &self.path,
            &serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?,
        )
    }

    pub fn list(&self) -> Value {
        let mut threads = self
            .threads
            .iter()
            .map(|thread| {
                json!({
                    "id": thread.id,
                    "title": thread.title,
                    "created_at_ms": thread.created_at_ms,
                    "updated_at_ms": thread.updated_at_ms,
                    "settled": thread.settled,
                    "messages": thread.messages.len(),
                    "model": thread.model,
                    "preview": thread.messages.iter().rev().find(|m| m.role == "assistant")
                        .map(|m| m.text.chars().take(120).collect::<String>()),
                })
            })
            .collect::<Vec<_>>();
        threads.sort_by(|a, b| {
            b["updated_at_ms"]
                .as_u64()
                .cmp(&a["updated_at_ms"].as_u64())
        });
        json!({"threads": threads})
    }

    pub fn get(&self, id: &str) -> Option<&Thread> {
        self.threads.iter().find(|thread| thread.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Thread> {
        self.threads.iter_mut().find(|thread| thread.id == id)
    }

    pub fn create(&mut self, title: Option<String>) -> Thread {
        let now = now_ms();
        let thread = Thread {
            id: format!("thread_{now}_{}", self.threads.len()),
            title: clean_text(title.as_deref().unwrap_or("New conversation"), 80),
            created_at_ms: now,
            updated_at_ms: now,
            settled: false,
            model: None,
            messages: Vec::new(),
        };
        self.threads.insert(0, thread.clone());
        self.threads.truncate(MAX_THREADS);
        thread
    }

    pub fn push(&mut self, id: &str, message: Message) -> Result<(), String> {
        let Some(thread) = self.get_mut(id) else {
            return Err("That conversation no longer exists.".into());
        };
        if message.role == "user" && thread.messages.is_empty() {
            thread.title = clean_text(&message.text, 60);
        }
        if thread.messages.is_empty() && message.role == "user" {
            thread.title = thread.title.trim().to_string();
        }
        thread.updated_at_ms = message.at_ms;
        thread.messages.push(message);
        let drop = thread.messages.len().saturating_sub(MAX_MESSAGES);
        if drop > 0 {
            thread.messages.drain(..drop);
        }
        self.save()
    }
}

// ---- State helpers --------------------------------------------------------------------

impl MotifState {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            threads: ThreadStore::load(data_dir),
            models: None,
            busy: None,
            last_error: None,
            last_event_at_ms: 0,
        }
    }
}

fn clean_text(value: &str, limit: usize) -> String {
    let mut text = redact(value);
    if text.chars().count() > limit {
        text = text.chars().take(limit).collect();
    }
    text.trim().to_string()
}

/// Keep common credential-shaped strings out of local conversation history.
fn redact(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for token in value.split_inclusive(char::is_whitespace) {
        let trimmed = token.trim_end();
        let suffix = &token[trimmed.len()..];
        let lower = trimmed.to_ascii_lowercase();
        let secret = ["sk-", "ghp_", "github_pat_", "xoxb-", "xoxp-", "aiza"]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
            || (lower.contains("bearer ") && trimmed.len() > 20);
        if secret {
            out.push_str("[redacted]");
        } else {
            out.push_str(trimmed);
        }
        out.push_str(suffix);
    }
    out
}

impl AppState {
    pub fn motif_worker(&self) -> std::sync::MutexGuard<'_, Option<KitWorker>> {
        self.kit.lock().unwrap()
    }

    fn workspace(&self) -> Result<PathBuf, String> {
        let dir = self.config.data_dir.join("motif-workspace");
        std::fs::create_dir_all(&dir)
            .map_err(|_| "Could not prepare the Motif workspace.".to_string())?;
        Ok(dir)
    }

    /// Discover models with the shared client. `allow_paid` is only true when the person
    /// explicitly turned paid routes on for this request.
    pub fn motif_models_blocking(
        &self,
        allow_paid: bool,
        refresh: bool,
    ) -> Result<Models, BridgeError> {
        // A cached catalog is only current while its broker connection is
        // alive. If the broker exited or revoked this application, fall
        // through to reconnect and surface the failure instead of presenting
        // pre-revocation data as a successful current view.
        let worker_alive = self
            .kit
            .lock()
            .unwrap()
            .as_mut()
            .is_some_and(|worker| !worker.rpc_exited());
        {
            let motif = self.motif.lock().unwrap();
            if !refresh
                && worker_alive
                && let Some(cache) = &motif.models
                && cache.value.allow_paid == allow_paid
                && cache.at.elapsed() < CATALOG_TTL
            {
                return Ok(cache.value.clone());
            }
        }
        let workspace = self.workspace().map_err(BridgeError::unavailable)?;
        let mut guard = self.kit.lock().unwrap();
        let needs_new = match guard.as_mut() {
            Some(worker) => worker.rpc_exited(),
            None => true,
        };
        if needs_new {
            if let Some(mut old) = guard.take() {
                old.close_session();
            }
            let connected = remotif_kit::connect_client(
                &workspace,
                &self.config.data_dir,
                "remotif-bridge",
            )
            .map_err(BridgeError::unavailable)?;
            *guard = Some(KitWorker {
                rpc: connected.rpc,
                discovery: connected.discovery,
                catalog: None,
                allow_paid,
                session: None,
            });
        }
        let worker = guard.as_mut().unwrap();
        let catalog = match worker.discovery.discover(&mut worker.rpc, allow_paid) {
            Ok(catalog) => catalog,
            Err(error) => {
                // A failed refresh cannot be treated as a current catalog. Drop
                // the cached view so a later no-refresh request cannot present
                // pre-revocation or pre-disconnect data as still valid.
                self.motif.lock().unwrap().models = None;
                return Err(BridgeError::unavailable(error));
            }
        };
        worker.catalog = Some(catalog.clone());
        worker.allow_paid = allow_paid;
        // The bridge runs read-only text turns: no TV tools, no native review.
        let mut connections: Vec<String> = catalog
            .models
            .iter()
            .map(|model| model.connection_id.clone())
            .collect();
        connections.sort();
        connections.dedup();
        let mut providers: Vec<String> =
            catalog.models.iter().map(|model| model.provider.clone()).collect();
        providers.sort();
        providers.dedup();
        worker
            .rpc
            .authorize(&connections, &providers, allow_paid, false)
            .map_err(BridgeError::unavailable)?;
        let public = public_catalog(&catalog, allow_paid);
        let models = Models {
            catalog,
            public,
            allow_paid,
        };
        self.motif.lock().unwrap().models = Some(Cache {
            at: Instant::now(),
            value: models.clone(),
        });
        Ok(models)
    }

    pub fn motif_public_models(
        &self,
        allow_paid: bool,
        refresh: bool,
    ) -> Result<Value, BridgeError> {
        self.motif_models_blocking(allow_paid, refresh)
            .map(|models| models.public)
    }

    pub fn motif_threads(&self) -> Value {
        self.motif.lock().unwrap().threads.list()
    }

    pub fn motif_thread(&self, id: &str) -> Result<Value, BridgeError> {
        self.motif
            .lock()
            .unwrap()
            .threads
            .get(id)
            .map(|thread| json!({"thread": thread}))
            .ok_or_else(|| BridgeError::not_found("That conversation no longer exists."))
    }

    pub fn motif_create_thread(&self, title: Option<String>) -> Result<Value, BridgeError> {
        let mut motif = self.motif.lock().unwrap();
        let thread = motif.threads.create(title);
        motif.threads.save().map_err(BridgeError::internal)?;
        Ok(json!({"thread": thread}))
    }

    pub fn motif_update_thread(
        &self,
        id: &str,
        title: Option<String>,
        settled: Option<bool>,
    ) -> Result<Value, BridgeError> {
        let mut motif = self.motif.lock().unwrap();
        let Some(thread) = motif.threads.get_mut(id) else {
            return Err(BridgeError::not_found(
                "That conversation no longer exists.",
            ));
        };
        if let Some(title) = title {
            thread.title = clean_text(&title, 80);
        }
        if let Some(settled) = settled {
            thread.settled = settled;
        }
        let thread = thread.clone();
        motif.threads.save().map_err(BridgeError::internal)?;
        Ok(json!({"thread": thread}))
    }

    pub fn motif_stop(&self, thread_id: &str) -> Result<Value, BridgeError> {
        let motif = self.motif.lock().unwrap();
        let Some(busy) = &motif.busy else {
            return Ok(json!({"stopping": false, "message": "No Motif turn is running."}));
        };
        if busy.thread_id != thread_id {
            return Err(BridgeError::conflict(
                "A different conversation is busy. Stop it first.",
            ));
        }
        busy.cancel.store(true, Ordering::Release);
        Ok(json!({"stopping": true}))
    }

    /// The turn body. Runs on a blocking worker while holding the helper lock.
    pub fn motif_turn_blocking(
        &self,
        thread_id: &str,
        prompt: String,
        model_key: String,
        allow_paid: bool,
        cancel: Arc<AtomicBool>,
    ) -> Result<Value, BridgeError> {
        let prompt = prompt.trim().to_string();
        if prompt.is_empty() {
            return Err(BridgeError::bad_request("Enter a prompt before sending."));
        }
        if prompt.chars().count() > PROMPT_LIMIT {
            return Err(BridgeError::bad_request(
                "That prompt is too long for the bridge. Keep it under 16,000 characters.",
            ));
        }
        {
            let motif = self.motif.lock().unwrap();
            let thread = motif
                .threads
                .get(thread_id)
                .ok_or_else(|| BridgeError::not_found("That conversation no longer exists."))?;
            if thread.settled {
                return Err(BridgeError::conflict(
                    "This conversation is settled. Reopen it before sending.",
                ));
            }
        }
        // Discover with the requested paid policy. Never fall back to a paid route silently.
        self.motif_models_blocking(allow_paid, false)?;
        let mut guard = self.kit.lock().unwrap();
        let worker = guard
            .as_mut()
            .ok_or_else(|| BridgeError::unavailable("Motif is not available right now."))?;
        let catalog = worker
            .catalog
            .clone()
            .ok_or_else(|| BridgeError::unavailable("Motif models were not discovered."))?;
        let model = catalog
            .models
            .iter()
            .find(|model| model.key() == model_key)
            .cloned()
            .ok_or_else(|| {
                BridgeError::conflict(
                    "That model is no longer available. Refresh the model list and choose again.",
                )
            })?;
        if model.paid && !allow_paid {
            return Err(BridgeError::conflict(
                "This route is paid. Turn on paid models explicitly before using it.",
            ));
        }
        let events = self.events.clone();
        let thread = thread_id.to_string();
        let emit = move |mut value: Value| {
            value["type"] = json!("motif");
            value["thread_id"] = json!(thread);
            value["at_ms"] = json!(now_ms());
            let _ = events.send(value);
        };
        let design_note = self.motif_design_note();
        let result = run_turn(
            worker,
            &model,
            allow_paid,
            &prompt,
            &design_note,
            thread_id,
            &cancel,
            &emit,
        );
        let reply = match result {
            Ok(reply) => reply,
            Err(error) => {
                // A failed provider session must not poison every later turn.
                worker.close_session();
                return Err(BridgeError::unavailable(error));
            }
        };
        let now = now_ms();
        {
            let mut motif = self.motif.lock().unwrap();
            let message = Message {
                role: "assistant".into(),
                text: clean_text(&reply, MAX_MESSAGE_CHARS),
                at_ms: now,
                model: Some(model.name.clone()),
            };
            let _ = motif.threads.push(thread_id, message);
            if let Some(thread) = motif.threads.get_mut(thread_id) {
                thread.model = Some(ModelRef {
                    key: model.key(),
                    name: model.name.clone(),
                    provider: model.provider.clone(),
                });
                thread.updated_at_ms = now;
            }
            let _ = motif.threads.save();
            motif.last_error = None;
        }
        self.broadcast_motif_done(thread_id, &reply);
        Ok(json!({
            "thread_id": thread_id,
            "reply": reply,
            "model": {"name": model.name, "provider": model.provider},
            "text_only": true,
        }))
    }

    /// Best-effort active-design note for the text chat, from the cached designs read only.
    /// It never touches the TV and returns an empty string when nothing is known yet.
    pub fn motif_design_note(&self) -> String {
        let core = self.core.lock().unwrap();
        let Some(cache) = &core.designs else {
            return String::new();
        };
        let design = &cache.value["design"];
        if design["active"].is_null() {
            if design["supported"].as_bool() == Some(true) {
                return " The TV currently shows the classic Home: no design document is active."
                    .to_string();
            }
            String::new()
        } else {
            let name = design["active"]["name"]
                .as_str()
                .or_else(|| design["active"]["id"].as_str())
                .unwrap_or("an unnamed design");
            format!(" The TV currently shows the design \"{name}\".")
        }
    }

    /// One design-authoring turn. Reads the active document and the authoring reference from the
    /// bridge's designs path, asks the model for a document, validates it with the shared design
    /// encoder and prepares a real preview plan. It never writes the TV: the phone still confirms
    /// the returned `plan_id` through the existing apply/undo endpoints.
    pub fn motif_design_turn_blocking(
        &self,
        mode: DesignMode,
        prompt: String,
        model_key: String,
        allow_paid: bool,
        cancel: Arc<AtomicBool>,
    ) -> Result<Value, BridgeError> {
        let prompt = prompt.trim().to_string();
        if prompt.is_empty() {
            return Err(BridgeError::bad_request(
                "Describe the design you want first.",
            ));
        }
        if prompt.chars().count() > PROMPT_LIMIT {
            return Err(BridgeError::bad_request(
                "That prompt is too long for the bridge. Keep it under 16,000 characters.",
            ));
        }
        // 1. Active design context from the bridge's designs API. This is authoritative and is
        //    never taken from the client.
        let context = self.designs_blocking(false)?;
        if context["design"]["supported"].as_bool() != Some(true) {
            return Err(BridgeError::conflict(tvadb::design::UPDATE_REQUIRED));
        }
        let active = context["document"].clone();
        if mode == DesignMode::Edit && !active.is_object() {
            return Err(BridgeError::conflict(
                "No design is active on this TV, so there is nothing to edit. Use Create a new dashboard instead, or apply a design first.",
            ));
        }
        let reference = context["reference"].clone();

        // 2. Resolve the model exactly like the text chat; never silently choose a paid route.
        self.motif_models_blocking(allow_paid, false)?;
        let mut guard = self.kit.lock().unwrap();
        let worker = guard
            .as_mut()
            .ok_or_else(|| BridgeError::unavailable("Motif is not available right now."))?;
        let catalog = worker
            .catalog
            .clone()
            .ok_or_else(|| BridgeError::unavailable("Motif models were not discovered."))?;
        let model = catalog
            .models
            .iter()
            .find(|model| model.key() == model_key)
            .cloned()
            .ok_or_else(|| {
                BridgeError::conflict(
                    "That model is no longer available. Refresh the model list and choose again.",
                )
            })?;
        if model.paid && !allow_paid {
            return Err(BridgeError::conflict(
                "This route is paid. Turn on paid models explicitly before using it.",
            ));
        }
        let first = build_design_prompt(mode, &prompt, &reference, &active);
        let events = self.events.clone();
        let emit = move |mut value: Value| {
            value["type"] = json!("motif-design");
            value["mode"] = json!(mode.as_str());
            value["at_ms"] = json!(now_ms());
            let _ = events.send(value);
        };
        let reply = match run_prompt(
            worker,
            &model,
            allow_paid,
            &first,
            &SessionKind::Design,
            None,
            &cancel,
            &emit,
        ) {
            Ok(reply) => reply,
            Err(error) => {
                worker.close_session();
                return Err(BridgeError::unavailable(error));
            }
        };
        // Release the helper lock before the ADB preview so a slow TV cannot stall the helper.
        drop(guard);

        // 3. Parse and normalise. A reply that is not one JSON document is a hard, honest error.
        let document = extract_document(&reply).ok_or_else(|| {
            BridgeError::bad_request(format!(
                "Motif's reply was not a JSON design document. Nothing was changed. It began: {}",
                snippet(&reply)
            ))
        })?;
        let (document, created) = match mode {
            DesignMode::Edit => (preserve_identity(document, &active), None),
            DesignMode::Create => {
                let (document, id, name) = new_identity(document, &prompt);
                (document, Some((id, name)))
            }
        };

        // 4. Validate with the shared encoder before touching the TV, for a clear message.
        let json = serde_json::to_string(&document)
            .map_err(|_| BridgeError::bad_request("That design is not valid JSON."))?;
        remotif_live::design::encode(&json).map_err(|error| {
            BridgeError::bad_request(format!(
                "Motif returned a design that is not valid: {error} Nothing was changed."
            ))
        })?;

        // 5. Real preview against the selected TV. This writes nothing and stores the plan.
        let mut preview = self.design_preview_blocking(None, Some(document.clone()))?;
        preview["mode"] = json!(mode.as_str());
        preview["document"] = document;
        if let Some((id, name)) = created {
            preview["created_id"] = json!(id);
            preview["created_name"] = json!(name);
        }
        preview["validated"] = json!(true);
        Ok(preview)
    }

    pub fn motif_store_user_message(
        &self,
        thread_id: &str,
        prompt: &str,
        model: Option<(String, String, String)>,
    ) -> Result<(), BridgeError> {
        let mut motif = self.motif.lock().unwrap();
        let message = Message {
            role: "user".into(),
            text: clean_text(prompt, MAX_MESSAGE_CHARS),
            at_ms: now_ms(),
            model: model.as_ref().map(|(_, name, _)| name.clone()),
        };
        motif
            .threads
            .push(thread_id, message)
            .map_err(BridgeError::bad_request)?;
        if let Some((key, name, provider)) = model
            && let Some(thread) = motif.threads.get_mut(thread_id)
        {
            thread.model = Some(ModelRef {
                key,
                name,
                provider,
            });
        }
        let _ = motif.threads.save();
        Ok(())
    }

    pub fn broadcast_motif_delta(&self, thread_id: &str, delta: &str) {
        let _ = self.events.send(json!({
            "type": "motif",
            "thread_id": thread_id,
            "delta": delta,
            "at_ms": now_ms(),
        }));
    }

    pub fn broadcast_motif_done(&self, thread_id: &str, reply: &str) {
        let _ = self.events.send(json!({
            "type": "motif",
            "thread_id": thread_id,
            "done": true,
            "reply": reply,
            "at_ms": now_ms(),
        }));
    }

    pub fn broadcast_motif_status(&self, thread_id: &str, status: &str, error: bool) {
        let _ = self.events.send(json!({
            "type": "motif",
            "thread_id": thread_id,
            "message": status,
            "error": error,
            "at_ms": now_ms(),
        }));
    }
}

impl KitWorker {
    fn rpc_exited(&mut self) -> bool {
        self.rpc.exited()
    }

    fn close_session(&mut self) {
        if let Some(session) = self.session.take() {
            let _ = self.rpc.call(
                "sessions.close",
                json!({"sessionId":session.id}),
                remotif_kit::CALL,
            );
        }
    }
}

fn public_catalog(catalog: &Catalog, allow_paid: bool) -> Value {
    let mut providers = std::collections::BTreeMap::<String, Vec<Value>>::new();
    for model in &catalog.models {
        providers
            .entry(model.provider.clone())
            .or_default()
            .push(json!({
                "key": model.key(),
                "name": model.name,
                "connection": model.connection_label,
                "eligible": model.eligible,
                "paid": model.paid,
                "declared": model.declared,
                "reason": model.reason,
                "host_tools": model.host_tools,
            }));
    }
    let providers = providers
        .into_iter()
        .map(|(id, mut models)| {
            models.sort_by(|a, b| {
                b["eligible"]
                    .as_bool()
                    .cmp(&a["eligible"].as_bool())
                    .then(a["name"].as_str().cmp(&b["name"].as_str()))
            });
            json!({
                "id": id,
                "label": provider_label(&id),
                "models": models,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "available": !catalog.models.is_empty(),
        "paid": allow_paid,
        "providers": providers,
        "notices": catalog.notices,
        "text_only": true,
        "checked_at_ms": now_ms(),
    })
}

fn run_turn(
    worker: &mut KitWorker,
    model: &ModelChoice,
    allow_paid: bool,
    prompt: &str,
    design_note: &str,
    thread_id: &str,
    cancel: &AtomicBool,
    emit: &impl Fn(Value),
) -> Result<String, String> {
    let first = chat_prompt(prompt, design_note);
    run_prompt(
        worker,
        model,
        allow_paid,
        &first,
        &SessionKind::Chat(thread_id.to_owned()),
        Some(BRIDGE_INSTRUCTIONS),
        cancel,
        emit,
    )
}

/// The turn text for a chat thread. OriginLM already keeps the conversation;
/// only current context and the new request are sent.
fn chat_prompt(prompt: &str, design_note: &str) -> String {
    let note = design_note.trim();
    if note.is_empty() {
        prompt.to_owned()
    } else {
        format!("Current context: {note}\n\n{prompt}")
    }
}

/// Resolve the target model's current revision and confirm the selection is usable.
fn current_selection(
    worker: &mut KitWorker,
    model: &ModelChoice,
    allow_paid: bool,
) -> Result<Value, String> {
    let snapshot = worker
        .rpc
        .call("snapshot.get", json!({}), remotif_kit::CALL)?;
    let current = snapshot["models"]
        .as_array()
        .and_then(|models| {
            models.iter().find(|item| {
                item["id"] == model.selection["modelId"]
                    && item["routeId"] == model.selection["routeId"]
            })
        })
        .ok_or("The selected model is no longer available. Refresh and choose a model.")?;
    let mut selection = model.selection.clone();
    selection["revision"] = current["revision"].clone();
    let validation = worker.rpc.call(
        "selection.validate",
        json!({"selection":selection,"allowPaid":allow_paid}),
        remotif_kit::CALL,
    )?;
    if validation["valid"] == false {
        return Err("The chosen model is unavailable. Refresh its connection.".into());
    }
    Ok(selection)
}

/// Shared session/turn machinery for any bounded text prompt on the helper.
///
/// The conversation lives in OriginLM. A same-model turn reuses the provider
/// session, a model switch carries the canonical transcript with
/// `sessions.switchModel`, and a fresh session is seeded once with its
/// `conversationId` and application instructions.
fn run_prompt(
    worker: &mut KitWorker,
    model: &ModelChoice,
    allow_paid: bool,
    first: &str,
    kind: &SessionKind,
    instructions: Option<&str>,
    cancel: &AtomicBool,
    emit: &impl Fn(Value),
) -> Result<String, String> {
    worker.rpc.call(
        "connections.probe",
        json!({"connectionId":model.connection_id}),
        remotif_kit::PROBE,
    )?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Stopped.".into());
    }
    match session_action(worker.session.as_ref(), kind, &model.key()) {
        SessionAction::Reuse => {}
        SessionAction::Switch => {
            let selection = current_selection(worker, model, allow_paid)?;
            let previous = worker
                .session
                .as_ref()
                .expect("switch requires an open session")
                .id
                .clone();
            emit(json!({"message": format!("Switching to {}…", model.name)}));
            let switched = worker.rpc.call(
                "sessions.switchModel",
                json!({
                    "sessionId": previous,
                    "selection": selection,
                    "allowPaid": allow_paid
                }),
                Duration::from_secs(60),
            )?;
            let id = switched["id"]
                .as_str()
                .ok_or("local-ai-kit did not return a session.")?
                .to_owned();
            worker.session = Some(ActiveSession {
                id,
                model_key: model.key(),
                kind: kind.clone(),
            });
        }
        SessionAction::Create => {
            worker.close_session();
            let selection = current_selection(worker, model, allow_paid)?;
            emit(json!({"message": format!("Starting {}…", model.name)}));
            let mut params = json!({
                "selection": selection,
                "workspaceId": "default",
                "permissionMode": "read_only",
                "reviewRequests": false,
                "allowPaid": allow_paid,
                "persistent": false
            });
            if let SessionKind::Chat(thread_id) = kind {
                params["conversationId"] = json!(thread_id);
            }
            if let Some(instructions) = instructions {
                params["instructions"] = json!(instructions);
            }
            let created = worker
                .rpc
                .call("sessions.create", params, Duration::from_secs(60))?;
            let id = created["id"]
                .as_str()
                .ok_or("local-ai-kit did not return a session.")?
                .to_owned();
            worker.session = Some(ActiveSession {
                id,
                model_key: model.key(),
                kind: kind.clone(),
            });
        }
    }
    let id = worker.session.as_ref().unwrap().id.clone();
    emit(json!({"message": "Thinking…"}));
    let started = worker.rpc.call(
        "turns.start",
        json!({"sessionId":id,"prompt":first,"requestId":remotif_kit::request_id()}),
        remotif_kit::CALL,
    )?;
    let turn_id = started["turnId"]
        .as_str()
        .ok_or("local-ai-kit did not start a turn.")?
        .to_owned();
    let reply = remotif_kit::collect_text(
        &mut worker.rpc,
        &id,
        &turn_id,
        false,
        cancel,
        &mut |update| match update {
            Update::Text(delta) => emit(json!({"delta": delta})),
            Update::Status(status) => emit(json!({"message": status})),
            Update::Tool(tool) => emit(json!({"message": tool})),
            Update::Approval(_) | Update::ApprovalResolved => {}
        },
    )?;
    Ok(reply)
}

// ---- Design authoring helpers ---------------------------------------------------------

fn build_design_prompt(
    mode: DesignMode,
    prompt: &str,
    reference: &Value,
    active: &Value,
) -> String {
    let instructions = match mode {
        DesignMode::Edit => EDIT_INSTRUCTIONS,
        DesignMode::Create => CREATE_INSTRUCTIONS,
    };
    let reference = serde_json::to_string(reference).unwrap_or_else(|_| "{}".into());
    let active_label = match mode {
        DesignMode::Edit => "active document",
        DesignMode::Create => "current design (context only; build a new one)",
    };
    let active = if active.is_object() {
        serde_json::to_string(active).unwrap_or_else(|_| "{}".into())
    } else {
        "null".into()
    };
    format!(
        "{instructions}\n\n<authoring reference>\n{reference}\n</authoring reference>\n\n<{active_label}>\n{active}\n</{active_label}>\n\nCurrent user request:\n{prompt}"
    )
}

/// First ~160 characters of a reply, for an honest parse-failure message.
fn snippet(reply: &str) -> String {
    let mut text = reply.trim().replace('\n', " ");
    if text.chars().count() > 160 {
        text = text.chars().take(160).collect::<String>() + "…";
    }
    text
}

/// The one JSON object in a model reply, tolerating a code fence or surrounding prose.
fn extract_document(reply: &str) -> Option<Value> {
    let cleaned = strip_fence(reply.trim());
    if let Ok(value) = serde_json::from_str::<Value>(cleaned)
        && value.is_object()
    {
        return Some(value);
    }
    let bytes = cleaned.as_bytes();
    let mut start: Option<usize> = None;
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escape = false;
    for (index, &byte) in bytes.iter().enumerate() {
        if in_string {
            if escape {
                escape = false;
            } else if byte == b'\\' {
                escape = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' => {
                if depth == 0 {
                    start = Some(index);
                }
                depth += 1;
            }
            b'}' if depth > 0 => {
                depth -= 1;
                if depth == 0
                    && let Some(begin) = start
                    && let Ok(value) = serde_json::from_str::<Value>(&cleaned[begin..=index])
                    && value.is_object()
                {
                    return Some(value);
                }
            }
            _ => {}
        }
    }
    None
}

fn strip_fence(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("```") else {
        return text;
    };
    let body = match rest.split_once('\n') {
        Some((_, body)) => body,
        None => return text,
    };
    match body.rfind("```") {
        Some(end) => body[..end].trim(),
        None => body.trim(),
    }
}

/// Keep an edit on the active design: identity fields come from the active document, never the
/// model, so a small change cannot silently become a new design.
fn preserve_identity(mut document: Value, active: &Value) -> Value {
    if !document["meta"].is_object() {
        document["meta"] = json!({});
    }
    let active_meta = &active["meta"];
    if let Some(id) = active_meta["id"].as_str() {
        document["meta"]["id"] = json!(id);
    }
    if let Some(name) = active_meta["name"].as_str() {
        document["meta"]["name"] = json!(name);
    }
    if let Some(version) = active_meta["version"].as_u64() {
        document["meta"]["version"] = json!(version.saturating_add(1));
    }
    document
}

/// A create always gets a fresh, phone-safe id and a human name, so it lands in Designs as its
/// own entry and never overwrites the active document.
fn new_identity(mut document: Value, prompt: &str) -> (Value, String, String) {
    let name = document["meta"]["name"]
        .as_str()
        .map(str::to_owned)
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| derive_name(prompt));
    let name = clean_text(&name, MAX_DESIGN_NAME);
    let name = if name.is_empty() {
        "Motif dashboard".to_string()
    } else {
        name
    };
    let id = format!("{}-{}", slug(&name), now_ms() % 1_000_000);
    if !document["meta"].is_object() {
        document["meta"] = json!({});
    }
    document["meta"]["id"] = json!(id);
    document["meta"]["name"] = json!(name);
    if !document["meta"]["designer"].is_string() {
        document["meta"]["designer"] = json!("Motif");
    }
    document["meta"]["version"] = json!(1);
    (document, id, name)
}

fn slug(name: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in name.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            last_dash = false;
        } else if !last_dash {
            slug.push('-');
            last_dash = true;
        }
        if slug.len() >= 28 {
            break;
        }
    }
    let trimmed = slug.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "motif-design".into()
    } else {
        trimmed
    }
}

fn derive_name(prompt: &str) -> String {
    let words = prompt
        .split_whitespace()
        .take(4)
        .collect::<Vec<_>>()
        .join(" ");
    let words = clean_text(&words, 40);
    if words.is_empty() {
        "Motif dashboard".into()
    } else {
        let mut chars = words.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            None => words,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn active(kind: SessionKind, model_key: &str) -> ActiveSession {
        ActiveSession {
            id: "session_1".into(),
            model_key: model_key.into(),
            kind,
        }
    }

    #[test]
    fn a_same_model_turn_reuses_the_provider_session() {
        let session = active(SessionKind::Chat("thread_1".into()), "model_a");
        assert_eq!(
            session_action(
                Some(&session),
                &SessionKind::Chat("thread_1".into()),
                "model_a"
            ),
            SessionAction::Reuse
        );
    }

    #[test]
    fn a_changed_model_switches_and_carries_the_conversation() {
        let session = active(SessionKind::Chat("thread_1".into()), "model_a");
        assert_eq!(
            session_action(
                Some(&session),
                &SessionKind::Chat("thread_1".into()),
                "model_b"
            ),
            SessionAction::Switch
        );
    }

    #[test]
    fn another_thread_or_design_turn_starts_a_new_session() {
        let session = active(SessionKind::Chat("thread_1".into()), "model_a");
        assert_eq!(
            session_action(
                Some(&session),
                &SessionKind::Chat("thread_2".into()),
                "model_a"
            ),
            SessionAction::Create
        );
        assert_eq!(
            session_action(Some(&session), &SessionKind::Design, "model_a"),
            SessionAction::Create
        );
        assert_eq!(
            session_action(None, &SessionKind::Design, "model_a"),
            SessionAction::Create
        );
    }

    #[test]
    fn a_chat_turn_carries_only_current_context_and_the_new_request() {
        let prompt = chat_prompt(
            "Turn the lights down.",
            " The TV currently shows \"Porch\".",
        );
        assert_eq!(
            prompt,
            "Current context: The TV currently shows \"Porch\".\n\nTurn the lights down."
        );
        assert_eq!(chat_prompt("Hello.", "  "), "Hello.");
    }
}
