//! Shared stdio client for the local-ai-kit helper.
//!
//! The desktop Motif composer and the phone bridge use this one implementation: helper
//! discovery, startup-flag negotiation, stderr diagnostics, JSON-RPC calls, model discovery and
//! bounded text turns. Callers own their policy: the desktop can attach a host MCP server and
//! native coding tools, while the bridge runs read-only text turns.

pub mod shared_runtime;

use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const HANDSHAKE: Duration = Duration::from_secs(20);
pub const SCAN: Duration = Duration::from_secs(60);
pub const PROBE: Duration = Duration::from_secs(15);
pub const PROBE_BUDGET: Duration = Duration::from_secs(45);
pub const TURN: Duration = Duration::from_secs(600);
pub const CALL: Duration = Duration::from_secs(20);

/// Remotif's own data directory (same location the desktop and bridge use).
pub fn data_dir() -> PathBuf {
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
    root.join("Remotif")
}

/// Providers Remotif asks OriginLM to probe and may open sessions through.
/// Keep this in step with the adapters the installed OriginLM release supports.
pub const PROVIDERS: &[&str] = &[
    "ollama",
    "lmstudio",
    "codex",
    "codex_managed",
    "claude_code",
    "opencode",
    "muse",
    "gemini_cli",
    "antigravity",
    "grok",
    "cursor",
    "acp",
    "openai_api",
    "anthropic_api",
    "gemini_api",
    "xai_api",
    "compatible_api",
];

pub fn locate_helper() -> Result<PathBuf, String> {
    // REMOTIF_LOCAL_AI_KIT wins; LAI_HELPER_PATH is the kit's own documented override.
    for variable in ["REMOTIF_LOCAL_AI_KIT", "LAI_HELPER_PATH"] {
        if let Some(value) = std::env::var_os(variable) {
            let path = PathBuf::from(value);
            return if path.is_file() {
                Ok(path)
            } else {
                Err(format!(
                    "local-ai-kit is not running. {variable} is not an executable ({}).",
                    path.display()
                ))
            };
        }
    }
    locate_from(&default_candidates())
}

pub fn locate_from(candidates: &[PathBuf]) -> Result<PathBuf, String> {
    candidates
        .iter()
        .find(|path| path.is_file())
        .cloned()
        .ok_or_else(|| {
            "local-ai-kit is not running. The bundled helper was not found beside Remotif. Reinstall Remotif, or in development run scripts/bundle-local-ai-kit.sh.".into()
        })
}

fn default_candidates() -> Vec<PathBuf> {
    let name = format!("local-ai-kit{}", std::env::consts::EXE_SUFFIX);
    let mut paths = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        paths.push(dir.join(&name));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            paths.push(dir.join(&name));
        }
    }
    // A desktop-launched app often does not inherit the login shell's PATH, but
    // the documented user-local install exposes the helper here.
    #[cfg(unix)]
    if let Some(home) = std::env::var_os("HOME") {
        paths.push(PathBuf::from(home).join(".local/bin").join(&name));
    }
    paths
}

/// The application identity Remotif holds in a shared broker's grants manifest.
pub const SHARED_APP_ID: &str = "remotif";

/// The documented per-user shared runtime manifest (`docs/integration/fedora-local-runtime.md`
/// in local-ai-kit). Only its path and this app's `tokenFile` entry are read here.
fn default_grants_file() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
    Some(state.join("local-ai-kit/fedora-shared/grants.json"))
}

/// Read an owner-only JSON file without trusting its size, type or mode.
fn read_private_json(path: &Path, what: &str) -> Result<Value, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|_| format!("The shared local-ai-kit {what} is unavailable."))?;
    if !metadata.is_file() || metadata.len() > 64 * 1024 {
        return Err(format!("The shared local-ai-kit {what} is invalid."));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(format!("The shared local-ai-kit {what} is not owner-only."));
        }
    }
    let bytes = std::fs::read(path)
        .map_err(|_| format!("The shared local-ai-kit {what} is unreadable."))?;
    serde_json::from_slice(&bytes)
        .map_err(|_| format!("The shared local-ai-kit {what} is malformed."))
}

fn app_entry<'a>(manifest: &'a Value, app_id: &str) -> Option<&'a Value> {
    manifest["apps"]
        .as_array()?
        .iter()
        .find(|app| app["id"] == app_id)
}

/// The descriptor path the grants manifest assigns to `app_id`, if it lists that app.
pub fn token_file_from_grants(manifest: &Value, app_id: &str) -> Option<PathBuf> {
    app_entry(manifest, app_id)?["tokenFile"]
        .as_str()
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// A model and its exact connection-backed route from the helper's catalog.
#[derive(Clone, Debug)]
pub struct ModelChoice {
    pub name: String,
    pub provider: String,
    pub connection_id: String,
    pub connection_label: Option<String>,
    pub selection: Value,
    pub eligible: bool,
    pub reason: String,
    pub host_tools: bool,
    /// Billing the provider did not report; Motif declared it locally.
    pub declared: bool,
    pub paid: bool,
}

impl ModelChoice {
    pub fn label(&self) -> String {
        format!("{} · {}", self.name, provider_label(&self.provider))
    }
    pub fn same_model(&self, other: &Self) -> bool {
        self.provider == other.provider
            && self.connection_id == other.connection_id
            && self.selection["routeId"] == other.selection["routeId"]
            && self.selection["modelId"] == other.selection["modelId"]
    }
    /// Stable opaque identity for a client that should not send a full selection back.
    pub fn key(&self) -> String {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.provider.hash(&mut hasher);
        self.connection_id.hash(&mut hasher);
        serde_json::to_string(&self.selection)
            .unwrap_or_default()
            .hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    }
}

pub fn provider_label(provider: &str) -> &str {
    match provider {
        "codex" => "Codex",
        "codex_managed" => "ChatGPT plan (Codex)",
        "claude_code" => "Claude Code",
        "muse" => "Muse",
        "opencode" => "OpenCode",
        "opencode-go" => "OpenCode Go",
        "ollama" => "Ollama",
        "lmstudio" => "LM Studio",
        "gemini_cli" => "Gemini CLI",
        "antigravity" => "Antigravity",
        "grok" => "Grok",
        "cursor" => "Cursor",
        "acp" => "ACP",
        "openai_api" => "OpenAI API",
        "anthropic_api" => "Anthropic API",
        "gemini_api" => "Gemini API",
        "xai_api" => "xAI API",
        "compatible_api" => "Compatible API",
        _ => provider,
    }
}

#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub models: Vec<ModelChoice>,
    pub providers: Vec<String>,
    pub host_mcp: bool,
    pub native_tools: bool,
    pub notices: Vec<String>,
}

#[derive(Clone)]
pub enum Update {
    Text(String),
    Status(String),
    Tool(String),
    Approval(Approval),
    ApprovalResolved,
}

#[derive(Clone)]
pub struct Approval {
    pub id: String,
    pub action: String,
    pub detail: String,
    // 0: waiting, 1: allow once, 2: decline. Bound to this exact provider request.
    pub decision: Arc<AtomicU8>,
}

/// Reusable discovery state: the checked connections rotate so a later refresh probes others.
#[derive(Clone, Debug, Default)]
pub struct Discovery {
    pub host_mcp: bool,
    pub native_tools: bool,
    /// The catalog/sessions come from a shared broker, not a per-app scanner.
    pub shared: bool,
    /// The app's execution grant from the shared manifest, when known. Listing is not
    /// authorization: a model outside this scope is shown but never offered as runnable.
    pub execution: Option<ExecutionScope>,
    probe_offset: usize,
}

/// Connections/providers a shared broker grants this app for sessions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExecutionScope {
    pub connection_ids: Vec<String>,
    pub provider_ids: Vec<String>,
    /// TV tools need the provider's native policy plus native review; a read-only
    /// grant still allows chat and drafting sessions.
    pub tv_tools: bool,
}

impl ExecutionScope {
    /// An app entry without an `execution` block grants nothing.
    pub fn from_app(app: &Value) -> Self {
        let list = |key: &str| {
            app["execution"][key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        Self {
            connection_ids: list("connectionIds"),
            provider_ids: list("providerIds"),
            tv_tools: app["execution"]["allowNativePolicy"] == true
                && app["execution"]["reviewNative"] == true,
        }
    }
    pub fn allows(&self, connection_id: &str, provider: &str) -> bool {
        self.connection_ids.iter().any(|id| id == connection_id)
            || self.provider_ids.iter().any(|id| id == provider)
    }
}

impl Discovery {
    pub fn new(host_mcp: bool, native_tools: bool) -> Self {
        Self {
            host_mcp,
            native_tools,
            shared: false,
            execution: None,
            probe_offset: 0,
        }
    }

    /// Refresh connections, resolve text candidates and describe every eligible model,
    /// grouped later by the caller. `allow_paid` stays false unless the person explicitly
    /// chooses a paid route.
    pub fn discover(&mut self, kit: &mut impl Kit, allow_paid: bool) -> Result<Catalog, String> {
        kit.call("discovery.refresh", json!({"level":"passive"}), SCAN)?;
        let snapshot = kit.call("snapshot.get", json!({}), CALL)?;
        let mut connections = connections_of(&snapshot);
        // A catalog refresh checks each connection, including multiple accounts.
        // Tool-capable native agents are checked first for the desktop TV composer.
        connections.sort_by_key(|(_, provider)| !supports_host_tools(provider));
        let mut seen = std::collections::HashSet::new();
        let mut probes = Vec::new();
        let mut additional = Vec::new();
        for connection in &connections {
            if seen.insert(connection.1.as_str()) {
                probes.push(connection);
            } else {
                additional.push(connection);
            }
        }
        probes.extend(additional);
        if !probes.is_empty() {
            let offset = self.probe_offset % probes.len();
            probes.rotate_left(offset);
        }
        let deadline = Instant::now() + PROBE_BUDGET;
        let mut notices = Vec::new();
        let mut attempted = 0;
        // Shared metadata is broker-owned. Connecting a consumer is not consent
        // to launch provider probes, even when the broker would reject them.
        let probe_limit = if self.shared { 0 } else { 24 };
        for (id, provider) in probes.iter().take(probe_limit).copied() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                notices.push(
                    "Some connections are still unchecked. Refresh to try them again.".into(),
                );
                break;
            }
            if let Err(error) = kit.call(
                "connections.probe",
                json!({"connectionId":id}),
                remaining.min(PROBE),
            ) {
                notices.push(format!("{provider}: {error}"));
            }
            attempted += 1;
        }
        if !probes.is_empty() {
            self.probe_offset = (self.probe_offset + attempted) % probes.len();
        }
        let snapshot = kit.call("snapshot.get", json!({}), CALL)?;
        if let Ok(health) = kit.call("health.get", json!({}), CALL) {
            for issue in health["issues"].as_array().into_iter().flatten() {
                let state = issue["state"].as_str().unwrap_or("open");
                if state == "resolved" {
                    continue;
                }
                let title = issue["title"].as_str().unwrap_or("Local AI issue");
                let summary = issue["summary"].as_str().unwrap_or("");
                let line = if summary.is_empty() {
                    title.to_owned()
                } else {
                    format!("{title}: {summary}")
                };
                if !notices.iter().any(|existing| existing == &line) {
                    notices.push(line);
                }
            }
        }
        if self.execution.as_ref().is_some_and(|scope| !scope.tv_tools) {
            notices.push(
                "Remotif's shared local-ai-kit grant is read-only: Motif can chat and draft, but TV tools stay off."
                    .into(),
            );
        }
        if self.shared {
            notices.push(
                "Shared local-ai-kit runtime: provider metadata, billing and grants are managed by its host. This app does not probe providers."
                    .into(),
            );
        }
        let candidates = kit.call(
            "selection.resolve",
            json!({
                "requiredCapabilities":["generation.text"],"eligibleOnly":false,
                "allowPaidFallback":allow_paid,"billingPreference":"prefer-included"
            }),
            CALL,
        )?;
        let providers_of = |connection_id: &str| {
            snapshot["connections"]
                .as_array()
                .and_then(|connections| {
                    connections
                        .iter()
                        .find(|connection| connection["id"] == connection_id)
                })
                .and_then(|connection| connection["providerId"].as_str())
        };
        let mut providers: Vec<String> = connections.iter().map(|(_, p)| p.clone()).collect();
        providers.sort();
        providers.dedup();
        if self.execution.as_ref().is_some_and(|scope| {
            !scope.connection_ids.is_empty() && scope.provider_ids.is_empty()
                && !connections.iter().any(|(id, provider)| scope.allows(id, provider))
        }) {
            notices.push("Remotif’s saved access targets a connection no longer in this catalog. Ask the broker owner to review access for the current connection, then refresh. No access was reassigned.".into());
        }
        let mut models = Vec::new();
        for model in snapshot["models"].as_array().into_iter().flatten() {
            let Some(route) = snapshot["routes"]
                .as_array()
                .and_then(|routes| routes.iter().find(|route| route["id"] == model["routeId"]))
            else {
                continue;
            };
            let provider = route["providerId"].as_str().unwrap_or("");
            let route_connection = route["connectionId"].as_str().unwrap_or("");
            // Gateway sub-routes run through their connection's executable
            // provider; the route's own id is not a helper execution grant.
            let runs_text = providers_of(route_connection)
                .is_some_and(|provider| PROVIDERS.contains(&provider));
            let candidate = candidates.as_array().and_then(|items| {
                items.iter().find(|candidate| {
                    candidate["selection"]["modelId"] == model["id"]
                        && candidate["selection"]["routeId"] == route["id"]
                })
            });
            let selection = candidate.map(|c| c["selection"].clone()).unwrap_or_else(|| json!({
                "routeId":route["id"],"modelId":model["id"],"revision":model["revision"],"options":{}
            }));
            let reason = if runs_text {
                candidate
                    .and_then(|c| c["reasons"].as_array())
                    .map(|reasons| {
                        reasons
                            .iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_else(|| "Model access has not been verified".into())
            } else {
                "local-ai-kit cannot start text sessions for this provider".into()
            };
            let billing = route["billing"]["value"].as_str().unwrap_or("unknown");
            let declared = route["billing"]["source"]["kind"] == "user_supplied";
            let connection = snapshot["connections"].as_array().and_then(|connections| {
                connections
                    .iter()
                    .find(|connection| connection["id"] == route_connection)
            });
            let account_label = connection.and_then(|connection| {
                let account_id = connection["accountId"].as_str()?;
                snapshot["accounts"]
                    .as_array()?
                    .iter()
                    .find(|account| account["id"] == account_id)?["displayLabel"]["value"]
                    .as_str()
                    .filter(|label| !label.trim().is_empty())
            });
            let connection_label = account_label
                .or_else(|| {
                    connection
                        .and_then(|connection| connection["displayName"].as_str())
                        .filter(|label| !label.trim().is_empty())
                })
                .map(str::to_owned);
            let granted = self
                .execution
                .as_ref()
                .is_none_or(|scope| scope.allows(route_connection, provider));
            // Keep the helper's own reason (sign-in, allowance) when it has one.
            let reason = if !granted && runs_text {
                if reason.is_empty() { "APP_GRANT_REQUIRED".into() }
                else { format!("APP_GRANT_REQUIRED, {reason}") }
            } else { reason };
            models.push(ModelChoice {
                name: model["name"]
                    .as_str()
                    .or_else(|| model["nativeId"].as_str())
                    .unwrap_or("Unnamed model")
                    .into(),
                provider: provider.into(),
                connection_id: route_connection.into(),
                connection_label,
                selection,
                eligible: runs_text
                    && granted
                    && candidate.is_some_and(|c| c["eligible"] == true),
                reason,
                host_tools: self.host_mcp
                    && self.native_tools
                    && supports_host_tools(provider)
                    && self.execution.as_ref().is_none_or(|scope| scope.tv_tools),
                declared,
                // Only a genuinely metered route needs per-send consent. A
                // route the helper classified as subscription (including Go)
                // is not made paid merely because its quota is missing, and a
                // user-declared subscription stays a subscription.
                paid: matches!(billing, "api_metered" | "prepaid_credits" | "mixed"),
            });
        }
        models.sort_by(|a, b| a.provider.cmp(&b.provider).then(a.name.cmp(&b.name)));
        models.dedup_by(|a, b| a.same_model(b));
        // OriginLM can expose one account through more than one connection (a
        // stale or signed-out profile beside the active one). Motif does not
        // offer account switching, so keep one row per provider/model on the
        // connection that can actually run.
        let mut unique: Vec<ModelChoice> = Vec::with_capacity(models.len());
        for model in models {
            let same = unique.iter_mut().find(|kept| {
                kept.provider == model.provider
                    && kept.selection["routeId"] == model.selection["routeId"]
                    && kept.selection["modelId"] == model.selection["modelId"]
            });
            match same {
                Some(kept) if !kept.eligible && model.eligible => *kept = model,
                Some(kept) if kept.eligible == model.eligible
                    && !kept.host_tools && model.host_tools => *kept = model,
                Some(_) => {}
                None => unique.push(model),
            }
        }
        models = unique;
        // One connection per provider. OriginLM lists additional signed-out or
        // stale profiles beside the active account, and Motif's picker has no
        // account switcher, so keep the connection that can run the most models
        // (an identified account wins a tie).
        let mut chosen: std::collections::BTreeMap<String, (usize, String)> =
            std::collections::BTreeMap::new();
        for model in &models {
            let score = usize::from(model.eligible) * 2
                + usize::from(model.host_tools)
                + usize::from(
                    model
                        .connection_label
                        .as_deref()
                        .is_some_and(|label| label.contains('@')),
                );
            chosen
                .entry(model.provider.clone())
                .and_modify(|(best, connection)| {
                    if score > *best {
                        *best = score;
                        *connection = model.connection_id.clone();
                    }
                })
                .or_insert_with(|| (score, model.connection_id.clone()));
        }
        models.retain(|model| {
            chosen
                .get(&model.provider)
                .is_none_or(|(_, connection)| connection == &model.connection_id)
        });
        if !self.native_tools {
            notices.insert(
                0,
                "This connection does not advertise Motif coding/TV execution. Catalog browsing is read-only.".into(),
            );
        }
        Ok(Catalog {
            models,
            providers,
            host_mcp: self.host_mcp,
            native_tools: self.native_tools,
            notices,
        })
    }
}

pub fn supports_host_tools(provider: &str) -> bool {
    // local-ai-kit attaches the host MCP server for native Codex/Claude sessions,
    // Muse sessions that grant `sessionMcp`, and ACP peers advertising HTTP MCP.
    matches!(
        provider,
        "codex" | "codex_managed" | "claude_code" | "muse" | "acp"
    )
}

fn connections_of(snapshot: &Value) -> Vec<(String, String)> {
    snapshot["connections"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|connection| {
            let id = connection["id"].as_str()?;
            let provider = connection["providerId"].as_str()?;
            PROVIDERS
                .contains(&provider)
                .then(|| (id.to_owned(), provider.to_owned()))
        })
        .collect()
}

/// Shared-runtime configuration. Explicit environment only: a missing or
/// unreachable shared broker is an error, never a silent second scanner.
#[derive(Clone, Debug)]
pub struct BrokerConfig {
    pub address: String,
    pub token: String,
    pub execution: Option<ExecutionScope>,
}

impl BrokerConfig {
    pub fn from_descriptor(value: &Value) -> Result<Self, String> {
        if value["appId"].as_str().is_some_and(|id| id != SHARED_APP_ID) {
            return Err("This broker descriptor belongs to another app. Select Remotif’s app-scoped descriptor.".into());
        }
        let address = value["address"]
            .as_str()
            .filter(|value| !value.is_empty() && value.len() <= 200 && !value.contains('\0'))
            .ok_or_else(|| "The shared local-ai-kit token file has no address.".to_string())?;
        let token = value["token"]
            .as_str()
            .filter(|value| value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .ok_or_else(|| "The shared local-ai-kit token file has no valid token.".to_string())?;
        Ok(Self {
            address: address.into(),
            token: token.into(),
            execution: None,
        })
    }

    /// `REMOTIF_AI_BROKER_TOKEN_FILE` points at the owner-only descriptor
    /// published by `local-ai-kit serve --ipc ... --independent`. The explicit
    /// address/token pair is also accepted for a parent-owned broker.
    pub fn from_env() -> Result<Option<Self>, String> {
        if let Some(path) = std::env::var_os("REMOTIF_AI_BROKER_TOKEN_FILE") {
            let value = read_private_json(Path::new(&path), "token file")?;
            let mut config = Self::from_descriptor(&value)?;
            if let Some(manifest_path) = default_grants_file().filter(|p| p.exists()) {
                let manifest = read_private_json(&manifest_path, "grants manifest")?;
                if token_file_from_grants(&manifest, SHARED_APP_ID).is_some_and(|registered| {
                    registered.canonicalize().ok() == Path::new(&path).canonicalize().ok()
                        && registered.canonicalize().is_ok()
                }) {
                    config.execution = app_entry(&manifest, SHARED_APP_ID).map(ExecutionScope::from_app);
                }
            }
            return Ok(Some(config));
        }
        match (
            std::env::var("REMOTIF_AI_BROKER_ADDRESS"),
            std::env::var("REMOTIF_AI_BROKER_TOKEN"),
        ) {
            (Ok(address), Ok(token)) if !address.is_empty() && token.len() == 64 => {
                Ok(Some(Self {
                address,
                token,
                execution: None,
            }))
            }
            (Ok(_), Ok(_)) => Err("The shared local-ai-kit broker settings are invalid.".into()),
            (Err(_), Err(_)) => Self::from_default_grants(),
            _ => Err(
                "Set both REMOTIF_AI_BROKER_ADDRESS and REMOTIF_AI_BROKER_TOKEN, or neither."
                    .into(),
            ),
        }
    }
}

impl BrokerConfig {
    /// Without explicit settings, a normal launch uses the per-user shared broker when its
    /// owner-only manifest grants this app. A granted app whose descriptor is gone means the
    /// broker is stopped (it removes descriptors on shutdown): report that, never fall back
    /// to a second standalone scanner beside the shared service.
    fn from_default_grants() -> Result<Option<Self>, String> {
        let Some(manifest_path) = default_grants_file().filter(|path| path.exists()) else {
            return Ok(None);
        };
        let manifest = read_private_json(&manifest_path, "grants manifest")?;
        let Some(token_file) = token_file_from_grants(&manifest, SHARED_APP_ID) else {
            return Ok(None);
        };
        if !token_file.exists() {
            return Err("The shared AI service isn't running. Start the shared broker.".into());
        }
        let value = read_private_json(&token_file, "token file")?;
        let mut config = Self::from_descriptor(&value)?;
        config.execution = app_entry(&manifest, SHARED_APP_ID).map(ExecutionScope::from_app);
        Ok(Some(config))
    }
}

/// One connected OriginLM runtime and its negotiated discovery state.
pub struct Connected {
    pub rpc: Rpc,
    pub discovery: Discovery,
}

/// The OriginLM runtime inside this process.
///
/// OriginLM owns provider discovery, metadata and execution adapters; Remotif
/// owns the policy above it (host MCP, native review, paid routes) and grants
/// execution explicitly through [`Rpc::authorize`].
pub struct Rpc {
    ai: originlm::LocalAi,
    workspace: PathBuf,
    granted: bool,
}

impl Rpc {
    fn start(workspace: &Path, state_dir: &Path, client_name: &str) -> Result<Self, String> {
        let ai = originlm::LocalAi::start_with(originlm::StartOptions {
            required_mode: Some(originlm::Mode::InProcess),
            execution: true,
            // Passive discovery of every installed client, provider-level probes
            // and the account label the person authorized. Identity is shown as
            // the account email OriginLM reports for that provider profile.
            policy: originlm::ClientPolicy {
                allow_passive_discovery: true,
                connection_ids: None,
                reveal_identity: true,
                probe_connection_ids: Default::default(),
                probe_provider_ids: PROVIDERS.iter().map(|name| (*name).to_owned()).collect(),
                admin: false,
            },
            state_dir: Some(state_dir.to_path_buf()),
            app_label: Some(client_name.to_owned()),
            request_timeout: PROBE_BUDGET,
            close_timeout: Duration::from_secs(5),
            ..Default::default()
        })
        .map_err(|error| format!("OriginLM could not start: {error}"))?;
        Ok(Self {
            ai,
            workspace: workspace.to_path_buf(),
            granted: false,
        })
    }

    /// OriginLM runs inside this process, so it stops with Remotif itself.
    pub fn exited(&mut self) -> bool {
        false
    }

    /// Grant execution for the catalog this app just discovered. One grant per
    /// connection covers the selected model and later model switches; paid use
    /// and TV tools stay separate consents recorded on the grant.
    pub fn authorize(
        &mut self,
        connections: &[String],
        providers: &[String],
        allow_paid: bool,
        native: bool,
    ) -> Result<(), String> {
        if self.granted {
            return Ok(());
        }
        self.ai
            .authorize_execution(originlm::ExecutionGrant {
                connection_ids: connections.iter().cloned().collect(),
                provider_ids: providers.iter().cloned().collect(),
                workspaces: std::collections::BTreeMap::from([(
                    "default".to_owned(),
                    self.workspace.clone(),
                )]),
                allow_paid,
                allow_writes: false,
                review_native: native,
                allow_native_policy: native,
            })
            .map_err(|error| format!("OriginLM refused the execution grant: {error}"))?;
        self.granted = true;
        Ok(())
    }
}

impl Kit for Rpc {
    fn call(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        // OriginLM owns one request deadline; honor the caller's bounded budget
        // by cancelling the call instead of changing the runtime's setting.
        let token = originlm::CancelToken::new();
        let stop = token.clone();
        let finished = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let waiter = finished.clone();
        let timer = std::thread::spawn(move || {
            let (lock, wake) = &*waiter;
            let guard = lock.lock().unwrap();
            let (guard, _) = wake.wait_timeout(guard, timeout).unwrap();
            if !*guard {
                stop.cancel();
            }
        });
        let result = self.ai.call_cancellable(method, params, &token);
        {
            let (lock, wake) = &*finished;
            *lock.lock().unwrap() = true;
            wake.notify_all();
        }
        let _ = timer.join();
        result.map_err(|error| format!("{error}"))
    }
}

pub fn connect_client(
    workspace: &Path,
    data_dir: &Path,
    client_name: &str,
) -> Result<Connected, String> {
    let mut rpc = Rpc::start(workspace, &data_dir.join("originlm"), client_name)?;
    let (host_mcp, native_tools) = handshake(&mut rpc, client_name)?;
    Ok(Connected {
        rpc,
        discovery: Discovery::new(host_mcp, native_tools),
    })
}

fn handshake(rpc: &mut impl Kit, client_name: &str) -> Result<(bool, bool), String> {
    let value = rpc.call(
        "runtime.handshake",
        json!({"protocolVersion":"1.0","clientName":client_name}),
        HANDSHAKE,
    )?;
    let host_mcp = value["capabilities"]
        .as_array()
        .is_some_and(|caps| caps.iter().any(|cap| cap == "session.host_mcp"));
    let native_tools = value["capabilities"].as_array().is_some_and(|caps| {
        caps.iter()
            .any(|cap| cap == "session.host_mcp.native_tools")
    });
    Ok((host_mcp, native_tools))
}

pub trait Kit {
    fn call(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, String>;
}

pub struct ProcessRpc {
    child: Child,
    stdin: ChildStdin,
    incoming: mpsc::Receiver<std::io::Result<String>>,
    diagnostics: Arc<Mutex<String>>,
    next_id: u64,
}

impl ProcessRpc {
    pub fn spawn(executable: &Path, workspace: &Path) -> Result<Self, String> {
        Self::spawn_with_billing(executable, workspace, None)
    }

    pub fn spawn_with_billing(
        executable: &Path,
        workspace: &Path,
        billing: Option<&Path>,
    ) -> Result<Self, String> {
        if !executable.is_file() {
            return Err(format!(
                "local-ai-kit is not running. The helper executable was not found ({}).",
                executable.display()
            ));
        }
        let flags = ServeFlags::detect(executable);
        let mut command = Command::new(executable);
        command
            .args(serve_args_for(workspace, flags))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if flags.billing_declarations
            && let Some(billing) = billing
        {
            command.arg("--billing-declarations").arg(billing);
            // A fresh 60-second metadata cache could otherwise answer the probe
            // without applying the declaration, leaving Go routes blocked.
            if flags.no_metadata_cache {
                command.arg("--no-metadata-cache");
            }
        }
        // The host grant only permits an explicit choice; Motif still asks the
        // helper for paid use per session, and never auto-selects a paid route.
        if flags.paid_options {
            command.arg("--allow-paid-options");
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        Self::spawn_command(command)
    }

    /// Connect through the Kit `connect` bridge to an already-running shared
    /// broker. The bridge is still an owned child, but the broker is not.
    pub fn spawn_broker(executable: &Path, address: &str) -> Result<Self, String> {
        if !executable.is_file() {
            return Err(format!(
                "local-ai-kit is not running. The helper executable was not found ({}).",
                executable.display()
            ));
        }
        if address.is_empty() || address.len() > 200 || address.contains('\0') {
            return Err("The shared local-ai-kit broker address is invalid.".into());
        }
        let mut command = Command::new(executable);
        command
            .args(["connect", "--ipc", address])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        Self::spawn_command(command)
    }

    fn spawn_command(mut command: Command) -> Result<Self, String> {
        let mut child = command.spawn().map_err(|error| {
            format!("local-ai-kit is not running. The helper could not be started ({error}).")
        })?;
        let stdin = child.stdin.take().ok_or_else(|| {
            "local-ai-kit is not running. The helper has no input pipe.".to_string()
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            "local-ai-kit is not running. The helper has no output pipe.".to_string()
        })?;
        let diagnostics = Arc::new(Mutex::new(String::new()));
        if let Some(stderr) = child.stderr.take() {
            let diagnostics = diagnostics.clone();
            std::thread::spawn(move || {
                let mut text = String::new();
                let _ = BufReader::new(stderr)
                    .take(16 * 1024)
                    .read_to_string(&mut text);
                if let Ok(mut slot) = diagnostics.lock() {
                    *slot = text;
                }
            });
        }
        let (tx, incoming) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) => {
                        let _ = tx.send(Err(std::io::Error::new(
                            std::io::ErrorKind::UnexpectedEof,
                            "closed",
                        )));
                        break;
                    }
                    Ok(_) => {
                        if tx.send(Ok(line)).is_err() {
                            break;
                        }
                    }
                    Err(error) => {
                        let _ = tx.send(Err(error));
                        break;
                    }
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            incoming,
            diagnostics,
            next_id: 0,
        })
    }

    /// True once the helper process has exited on its own.
    pub fn exited(&mut self) -> bool {
        self.child.try_wait().ok().flatten().is_some()
    }

    /// The helper's own explanation beats a generic "closed" message: older
    /// builds reject the command line and exit before the handshake.
    fn stopped(&self, method: &str) -> String {
        let details = self.diagnostics_text();
        if details.contains("Invalid command arguments") {
            return "This local-ai-kit build does not accept Motif's startup flags. Update local-ai-kit, then try again.".into();
        }
        let first = details
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("");
        if first.is_empty() {
            format!(
                "local-ai-kit stopped before answering {method}. Restart the app and try again."
            )
        } else {
            let first: String = first.chars().take(240).collect();
            format!("local-ai-kit stopped before answering {method}: {first}")
        }
    }

    /// A closed stdout can arrive just before the stderr reader stores its
    /// tail, so give that thread a bounded moment to finish.
    fn diagnostics_text(&self) -> String {
        let deadline = Instant::now() + Duration::from_millis(750);
        loop {
            let text = self
                .diagnostics
                .lock()
                .map(|text| text.trim().to_string())
                .unwrap_or_default();
            if !text.is_empty() || Instant::now() >= deadline {
                return text;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

impl Drop for ProcessRpc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Kit for ProcessRpc {
    fn call(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        let line = serde_json::to_string(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        }))
        .map_err(|_| "Could not encode a local-ai-kit request.".to_string())?;
        if writeln!(self.stdin, "{line}").is_err() || self.stdin.flush().is_err() {
            return Err(self.stopped(method));
        }
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(format!("local-ai-kit timed out during {method}."));
            }
            let line = match self.incoming.recv_timeout(remaining) {
                Ok(line) => line.map_err(|_| self.stopped(method))?,
                Err(_) => return Err(format!("local-ai-kit timed out during {method}.")),
            };
            let value: Value = match serde_json::from_str(line.trim()) {
                Ok(value) => value,
                Err(_) => continue,
            };
            if value.get("method").is_some() && value.get("id").is_none() {
                continue;
            }
            if value.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if value.get("error").is_some() {
                return Err(format_error(&value));
            }
            return Ok(value.get("result").cloned().unwrap_or(Value::Null));
        }
    }
}

/// Read-only catalog/status may reconnect after transport loss. Denials and
/// protocol mismatches are permanent for this attempt and must not spin.
pub fn recoverable_transport_error(error: &str) -> bool {
    let code = error.split(':').next().unwrap_or_default();
    matches!(
        code,
        "HELPER_EXITED" | "HELPER_TIMEOUT" | "PROVIDER_UNAVAILABLE" | "RUNTIME_MISSING" | "TIMEOUT"
    ) || error.contains("stopped before answering")
        || error.contains("timed out during")
}

pub fn format_error(value: &Value) -> String {
    let data = &value["error"]["data"];
    let message = data["message"]
        .as_str()
        .or_else(|| value["error"]["message"].as_str())
        .unwrap_or("local-ai-kit request failed");
    match data["code"].as_str() {
        Some(code) if !code.is_empty() => format!("{code}: {message}"),
        _ => message.to_string(),
    }
}

/// Startup switches the installed helper build advertises. A build that was
/// released before a switch existed rejects the whole command line, so Motif
/// must not send an option the helper cannot parse.
#[derive(Clone, Copy, Debug)]
pub struct ServeFlags {
    pub native_policy: bool,
    pub billing_declarations: bool,
    pub paid_options: bool,
    pub no_metadata_cache: bool,
}

impl ServeFlags {
    pub fn detect(executable: &Path) -> Self {
        Self {
            native_policy: advertise(executable, "--allow-native-policy"),
            billing_declarations: advertise(executable, "--billing-declarations"),
            paid_options: advertise(executable, "--allow-paid-options"),
            no_metadata_cache: advertise(executable, "--no-metadata-cache"),
        }
    }
}

fn advertise(executable: &Path, flag: &str) -> bool {
    let mut command = Command::new(executable);
    command
        .arg("--help")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return false;
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = BufReader::new(stdout)
            .take(64 * 1024)
            .read_to_string(&mut text);
        let _ = tx.send(text);
    });
    let text = rx.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
    let _ = child.kill();
    let _ = child.wait();
    text.contains(flag)
}

pub fn serve_args_for(workspace: &Path, flags: ServeFlags) -> Vec<String> {
    let mut args = vec![
        "serve".into(),
        "--stdio".into(),
        "--allow-passive-discovery".into(),
    ];
    if flags.native_policy {
        args.push("--allow-native-policy".into());
    }
    args.push("--review-native-requests".into());
    for provider in PROVIDERS {
        args.push("--allow-metadata".into());
        args.push((*provider).into());
        args.push("--allow-execution".into());
        args.push((*provider).into());
    }
    args.push("--workspace".into());
    args.push(workspace.display().to_string());
    args
}

/// Read a bounded text turn. Returns the final reply and reports deltas through `update`.
/// Approvals are surfaced only when `native_tools` is true; a read-only caller declines.
pub fn collect_text(
    kit: &mut impl Kit,
    session_id: &str,
    turn_id: &str,
    native_tools: bool,
    cancel: &AtomicBool,
    update: &mut impl FnMut(Update),
) -> Result<String, String> {
    let deadline = Instant::now() + TURN;
    let mut after: Option<String> = None;
    let mut reply = String::new();
    let mut after_tool = false;
    let mut last_sequence: Option<u64> = None;
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = kit.call("turns.cancel", json!({"turnId":turn_id}), CALL);
            return Err("Stopped.".into());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            let _ = kit.call("turns.cancel", json!({"turnId":turn_id}), CALL);
            return Err("The model took too long to finish. The turn was stopped.".into());
        }
        let mut params = json!({"sessionId":session_id});
        if let Some(cursor) = &after {
            params["after"] = json!(cursor);
        }
        let page = kit.call("events.read", params, remaining.min(CALL))?;
        if let Some(cursor) = page["cursor"].as_str() {
            after = Some(cursor.into());
        }
        for event in page["events"].as_array().into_iter().flatten() {
            if event["turnId"].as_str() != Some(turn_id) {
                continue;
            }
            if let Some(sequence) = event["sequence"].as_str().and_then(|s| s.parse::<u64>().ok()) {
                if last_sequence.is_some_and(|last| sequence <= last) { continue; }
                last_sequence = Some(sequence);
            }
            let payload = &event["payload"];
            match payload["type"].as_str() {
                Some("text_delta") => {
                    if let Some(delta) = payload["text"].as_str() {
                        if after_tool && !reply.is_empty() && !reply.ends_with("\n\n") {
                            reply.push_str("\n\n");
                            update(Update::Text("\n\n".into()));
                        }
                        after_tool = false;
                        reply.push_str(delta);
                        if reply.len() > 2 * 1024 * 1024 {
                            return Err("The reply exceeded the composer limit.".into());
                        }
                        update(Update::Text(delta.into()));
                    }
                }
                Some("tool") => {
                    after_tool = true;
                    update(Update::Tool(format!(
                        "{} · {}",
                        payload["name"]
                            .as_str()
                            .unwrap_or("TV tool")
                            .trim_start_matches("mcp__remotif__"),
                        payload["status"].as_str().unwrap_or("working")
                    )))
                }
                Some("warning") => update(Update::Status(
                    payload["message"]
                        .as_str()
                        .unwrap_or("Provider warning")
                        .into(),
                )),
                Some("approval_request") => {
                    let approval = payload["approvalId"]
                        .as_str()
                        .ok_or("The provider returned an invalid approval request.")?;
                    let decision = Arc::new(AtomicU8::new(if native_tools { 0 } else { 2 }));
                    if native_tools {
                        update(Update::Approval(Approval {
                            id: approval.to_owned(),
                            action: payload["action"]
                                .as_str()
                                .unwrap_or("Native tool request")
                                .chars()
                                .take(200)
                                .collect(),
                            detail: payload["detail"]
                                .as_str()
                                .unwrap_or("The coding client needs permission to continue.")
                                .chars()
                                .take(16000)
                                .collect(),
                            decision: decision.clone(),
                        }));
                    }
                    while decision.load(Ordering::Acquire) == 0 {
                        if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
                            decision.store(2, Ordering::Release);
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(75));
                    }
                    let response = kit.call(
                        "approvals.respond",
                        json!({"approvalId":approval,"allow":decision.load(Ordering::Acquire)==1}),
                        CALL,
                    );
                    update(Update::ApprovalResolved);
                    response?;
                }
                Some("error") => {
                    return Err(format!(
                        "{}: {}",
                        payload["code"].as_str().unwrap_or("ERROR"),
                        payload["message"]
                            .as_str()
                            .unwrap_or("The model could not finish.")
                    ));
                }
                Some("final") => {
                    return if payload["status"] == "completed" {
                        Ok(if reply.trim().is_empty() {
                            "The turn completed. Review the tool activity for its result.".into()
                        } else {
                            reply
                        })
                    } else {
                        Err(format!(
                            "The turn ended: {}.",
                            payload["status"].as_str().unwrap_or("unknown")
                        ))
                    };
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// A fresh request id for one turn.
pub fn request_id() -> String {
    format!(
        "motif-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_grants_manifest_names_this_apps_descriptor_and_execution_scope() {
        let manifest = json!({"schemaVersion":1,"apps":[
            {"id":"other","tokenFile":"/private/other.json"},
            {"id":"remotif","tokenFile":"/private/remotif.json",
             "execution":{"connectionIds":["c1"],"allowNativePolicy":false,"reviewNative":false}},
            {"id":"relative","tokenFile":"relative.json"}
        ]});
        assert_eq!(
            token_file_from_grants(&manifest, "remotif"),
            Some(PathBuf::from("/private/remotif.json"))
        );
        assert_eq!(token_file_from_grants(&manifest, "relative"), None);
        assert_eq!(token_file_from_grants(&manifest, "missing"), None);
        let scope = ExecutionScope::from_app(app_entry(&manifest, "remotif").unwrap());
        assert!(scope.allows("c1", "claude_code"));
        assert!(!scope.allows("c2", "codex"));
        assert!(!scope.tv_tools);
        let none = ExecutionScope::from_app(app_entry(&manifest, "other").unwrap());
        assert!(!none.allows("c1", "claude_code"));
    }

    #[test]
    fn a_shared_broker_descriptor_needs_an_address_and_exact_owner_token() {
        let token = "a".repeat(64);
        let config = BrokerConfig::from_descriptor(&json!({
            "protocolVersion":"1.0",
            "address":"remotif-test-broker",
            "token":token,
        }))
        .unwrap();
        assert_eq!(config.address, "remotif-test-broker");
        assert_eq!(config.token, token);
        assert!(BrokerConfig::from_descriptor(&json!({"address":"x"})).is_err());
        assert!(
            BrokerConfig::from_descriptor(&json!({
                "address":"x", "token":"not-a-token"
            }))
            .is_err()
        );
        assert!(
            BrokerConfig::from_descriptor(&json!({
                "address":"", "token":"a".repeat(64)
            }))
            .is_err()
        );
    }

    #[test]
    fn only_transport_loss_is_recoverable_for_read_only_catalog_refresh() {
        assert!(recoverable_transport_error(
            "local-ai-kit stopped before answering broker.authenticate: RuntimeMissing: Local broker operation failed"
        ));
        assert!(recoverable_transport_error("HELPER_EXITED: The AI helper stopped"));
        assert!(recoverable_transport_error("PROVIDER_UNAVAILABLE: unavailable"));
        assert!(!recoverable_transport_error(
            "LOCAL_ACCESS_DENIED: The shared AI runtime rejected this application"
        ));
        assert!(!recoverable_transport_error("CONSENT_REVOKED: revoked"));
        assert!(!recoverable_transport_error("PROTOCOL_INCOMPATIBLE: unsupported"));
    }

    #[test]
    fn a_shared_broker_spawn_never_executes_a_missing_or_shell_path() {
        assert!(
            ProcessRpc::spawn_broker(Path::new(r"C:\definitely\missing\local-ai-kit.exe"), "pipe")
                .is_err()
        );
    }
}

#[cfg(test)]
mod passive_consumer_test {
    use super::*;
    #[test]
    fn stale_grant_is_distinct_from_provider_readiness() {
        struct ReadyCatalog;
        impl Kit for ReadyCatalog {
            fn call(&mut self, method: &str, _: Value, _: Duration) -> Result<Value, String> {
                Ok(match method {
                    "discovery.refresh" => json!({}),
                    "snapshot.get" => json!({"connections":[{"id":"current","providerId":"codex"}],
                        "routes":[{"id":"r","connectionId":"current","providerId":"codex","billing":{"value":"subscription"}}],
                        "models":[{"id":"m","routeId":"r","name":"Sol"}]}),
                    "health.get" => json!({"issues":[]}),
                    "selection.resolve" => json!([{"selection":{"modelId":"m","routeId":"r"},"eligible":true,"reasons":[]}]),
                    other => panic!("unexpected {other}"),
                })
            }
        }
        let mut discovery = Discovery::new(true, true);
        discovery.shared = true;
        discovery.execution = Some(ExecutionScope { connection_ids: vec!["old".into()], tv_tools: true, ..Default::default() });
        let catalog = discovery.discover(&mut ReadyCatalog, false).unwrap();
        assert!(!catalog.models[0].eligible);
        assert_eq!(catalog.models[0].reason, "APP_GRANT_REQUIRED");
        assert!(catalog.notices.iter().any(|n| n.contains("no longer in this catalog")));
        discovery.execution.as_mut().unwrap().connection_ids = vec!["current".into()];
        let catalog = discovery.discover(&mut ReadyCatalog, false).unwrap();
        assert!(catalog.models[0].eligible);
        assert!(!catalog.notices.iter().any(|n| n.contains("no longer in this catalog")));
    }

    #[test]
    fn another_apps_descriptor_is_not_a_remotif_identity() {
        let descriptor = json!({"address":"/broker.sock","token":"a".repeat(64),"appId":"crntly","scope":"application"});
        assert!(BrokerConfig::from_descriptor(&descriptor).is_err());
    }

    #[test]
    fn shared_catalog_reads_do_not_probe_providers_or_require_execution() {
        struct CacheOnly;
        impl Kit for CacheOnly {
            fn call(&mut self, method: &str, _: Value, _: Duration) -> Result<Value,String> {
                Ok(match method {
                    "discovery.refresh" => json!({}),
                    "snapshot.get" => json!({"connections":[{"id":"codex-local","providerId":"codex"},{"id":"claude-unknown","providerId":"claude_code"}],"models":[],"routes":[]}),
                    "health.get" => json!({"issues":[]}),
                    "selection.resolve" => json!([]),
                    other => panic!("passive consumer attempted {other}"),
                })
            }
        }
        let mut discovery=Discovery::new(false,false);
        discovery.shared=true;
        let catalog=discovery.discover(&mut CacheOnly,false).unwrap();
        assert_eq!(catalog.providers.len(),2);
        assert!(catalog.models.is_empty());
        assert!(!catalog.native_tools && !catalog.host_mcp);
    }
}

pub mod community;
pub mod usage;
