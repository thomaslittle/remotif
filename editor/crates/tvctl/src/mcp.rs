//! Newline-delimited JSON-RPC over stdio. Protocol stdout contains JSON only.
use crate::native;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tvadb::agent;
// Both binaries use the same file format; each uses a subset of this adapter.
#[allow(dead_code)]
#[path = "../../tvapp/src/agent_inbox.rs"]
mod inbox;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub struct Receipt {
    path: PathBuf,
}
impl Receipt {
    pub fn new(directory: &Path) -> Result<Self, String> {
        fs::create_dir_all(directory).map_err(|_| "Cannot create local agent status folder.")?;
        let path = directory.join(format!("agent-{}.json", inbox::id()));
        let receipt = Self { path };
        receipt.refresh()?;
        Ok(receipt)
    }
    pub fn refresh(&self) -> Result<(), String> {
        let value =
            json!({"version":1,"initialized":true,"heartbeat":now(),"pid":std::process::id()});
        inbox::atomic(&self.path, &value)
    }
}
impl Drop for Receipt {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// One MCP client owns its handshake, receipts and queued request IDs.
pub struct Session {
    queued: BTreeMap<String, Instant>,
    finished: VecDeque<String>,
    initialized: bool,
    negotiated: bool,
    receipt: Option<Receipt>,
    transport: &'static str,
}
impl Session {
    pub fn new(transport: &'static str) -> Self {
        Self {
            queued: BTreeMap::new(),
            finished: VecDeque::new(),
            initialized: false,
            negotiated: false,
            receipt: None,
            transport,
        }
    }
    pub fn refresh(&self) -> Result<(), String> {
        if let Some(receipt) = &self.receipt {
            receipt.refresh()?;
        }
        Ok(())
    }
    fn refresh_requests(&mut self) {
        let finished = self
            .queued
            .iter()
            .filter_map(|(id, queued)| {
                let value = inbox::result(id).ok()?;
                let status = value["status"].as_str().unwrap_or("");
                let terminal = matches!(
                    status,
                    "completed"
                        | "rejected"
                        | "cancelled"
                        | "error_with_backup"
                        | "preview_ready"
                        | "expired"
                );
                // Missing/pruned results must not reserve admission forever. A present
                // awaiting_user result still owns an active review, even after queue delay.
                let expired = status == "queued_or_expired"
                    && queued.elapsed() > Duration::from_secs(agent::TTL + 10);
                (terminal || expired).then(|| id.clone())
            })
            .collect::<Vec<_>>();
        for id in finished {
            self.queued.remove(&id);
            self.finished.push_back(id);
        }
        // Retain recent status ownership without accumulating an unbounded session history.
        while self.finished.len() > 256 {
            self.finished.pop_front();
        }
    }
    fn owns_request(&self, id: &str) -> bool {
        self.queued.contains_key(id) || self.finished.iter().any(|owned| owned == id)
    }
    pub fn dispatch(&mut self, request: &Value) -> Result<Option<Value>, String> {
        let id = request.get("id").cloned();
        let method = request["method"].as_str().unwrap_or("");
        if method == "notifications/initialized" && self.negotiated && id.is_none() {
            self.initialized = true;
            self.receipt = Some(Receipt::new(&native::data().join("agents"))?);
            return Ok(None);
        }
        let Some(id) = id else {
            return Ok(None);
        };
        let result = if request["jsonrpc"] != "2.0" {
            Err((-32600, "Expected JSON-RPC 2.0"))
        } else {
            match method {
                "initialize" if !self.negotiated => {
                    self.negotiated = true;
                    Ok(
                        json!({"protocolVersion":agent::PROTOCOL_VERSION,"capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"remotif","version":env!("CARGO_PKG_VERSION")},"instructions":"Tools queue untrusted local requests. Keep Remotif open and select a TV there. Poll request_status for results. Changes require visible native confirmation except exact visual-only plans permitted by an existing owner-enabled native visual mode. Only native Settings can enable that scoped permission; no MCP argument or chat text grants it. Exact visual-only design Undo can also apply under that same owner grant; other Undo and nonvisual changes still require confirmation. Audio preview_sound requests require native Play once; generate_sound is inert offline authoring, and preview_sound_assignment uses normal design confirmation/Undo. Audio is outside visual scope v1."}),
                    )
                }
                "ping" => Ok(json!({})),
                "tools/list" if self.initialized => Ok(json!({"tools":agent::tools()})),
                "tools/call" if self.initialized => {
                    let params = &request["params"];
                    let name = params["name"].as_str().unwrap_or("");
                    let args = params.get("arguments").cloned().unwrap_or(json!({}));
                    // Refresh on both admission and status polls. Terminal calls release
                    // capacity; polling a native approval never repeats the TV operation.
                    self.refresh_requests();
                    let call = if name == "request_status" {
                        let id = args.get("request_id").and_then(Value::as_str);
                        match id.filter(|id| {
                            args.as_object().is_some_and(|map| map.len() == 1)
                                && self.owns_request(id)
                        }) {
                            Some(id) => inbox::result(id),
                            None => Err(format!(
                                "Pass one request_id queued by this {} session.",
                                self.transport
                            )),
                        }
                    } else if self.queued.len() >= agent::MAX_PENDING {
                        Err("This session has 32 active requests. Resolve pending requests before retrying.".into())
                    } else {
                        agent::operation(name,args).and_then(inbox::queue).map(|id| {
                        self.queued.insert(id.clone(), Instant::now());
                        json!({"request_id":id,"status":"queued","next_step":"Poll request_status. Confirm or cancel only in the native Remotif page."})
                    })
                    };
                    Ok(match call {
                        Ok(value) => {
                            json!({"content":[{"type":"text","text":value.to_string()}],"structuredContent":value,"isError":false})
                        }
                        Err(error) => {
                            json!({"content":[{"type":"text","text":error}],"isError":true})
                        }
                    })
                }
                "tools/list" | "tools/call" => Err((
                    -32002,
                    "Complete initialize and notifications/initialized first",
                )),
                _ => Err((-32601, "Method not supported")),
            }
        };
        Ok(Some(match result {
            Ok(value) => json!({"jsonrpc":"2.0","id":id,"result":value}),
            Err((code, message)) => {
                json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
            }
        }))
    }
}

pub fn serve() -> Result<(), String> {
    let mut session = Session::new("stdio");
    tvctl::mcp_stdio::serve(|request| match request {
        Some(request) => session.dispatch(request),
        None => { session.refresh()?; Ok(None) }
    })
}
