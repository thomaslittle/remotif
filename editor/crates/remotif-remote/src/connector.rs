use crate::{
    contract::{self as c, Result},
    relay::{self, Shared},
    store::Record,
};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};
pub trait Backend: Send + 'static {
    fn call(&mut self, name: &str, args: Value) -> Result<Value>;
}
pub struct Home<B: Backend> {
    backend: Mutex<B>,
    state: Shared,
    device: String,
    workers: AtomicUsize,
}
impl<B: Backend> Home<B> {
    pub fn open(backend: B, device: String, path: &Path, binding: &str) -> Result<Arc<Self>> {
        let state = relay::open(path)?;
        {
            let mut db = state.lock().map_err(|_| "Operation journal unavailable")?;
            if let Some(r) = db.records.get("connection") {
                if r.args != json!(binding) {
                    return Err("Operation journal belongs to different pinned connection".into());
                }
            } else {
                db.put(Record {
                    id: "connection".into(),
                    kind: "binding".into(),
                    args: json!(binding),
                    state: "bound".into(),
                    result: Value::Null,
                })?;
            }
        }
        Ok(Arc::new(Self {
            backend: Mutex::new(backend),
            state,
            device,
            workers: AtomicUsize::new(0),
        }))
    }
    pub fn quiesce(&self) {
        while self.workers.load(Ordering::Acquire)>0 { thread::sleep(Duration::from_millis(25)); }
    }
    fn save(&self, id: &str, state: &str, result: Value) -> Result<()> {
        let mut db = self
            .state
            .lock()
            .map_err(|_| "Operation journal unavailable")?;
        let mut r = db.records.get(id).cloned().ok_or("Unknown operation")?;
        r.state = state.into();
        r.result = result;
        db.put(r)
    }
    fn prepare(b: &mut B, proposal: Value) -> Result<Value> {
        let pid = proposal["proposal_id"].clone();
        b.call("validate_scene", json!({"proposal_id":pid}))?;
        let preview = b.call("preview_scene", json!({"proposal_id":pid}))?;
        Ok(json!({"proposal":proposal,"preview":preview,"applied":false}))
    }
    pub fn invoke(self: &Arc<Self>, name: &str, args: &Value) -> Result<Value> {
        c::guard(name, args)?;
        match name {
            "read_current_scene" => self
                .backend
                .try_lock()
                .map_err(|_| "Native operation busy; inspect status")?
                .call("read_capabilities", json!({"device_id":self.device})),
            "prepare_field_patch" => {
                let mut b = self
                    .backend
                    .try_lock()
                    .map_err(|_| "Native operation busy")?;
                let current = b.call("read_capabilities", json!({"device_id":self.device}))?;
                if current["revision"] != args["base_revision"] {
                    return Err("Scene revision changed; read again".into());
                }
                let document = c::patch(&current["document"], &args["changes"])?;
                let p=b.call("propose_scene",json!({"device_id":self.device,"base_revision":args["base_revision"],"document":document}))?;
                Self::prepare(&mut b, p)
            }
            "request_scene_apply" => {
                let id = c::key_id(c::text(&args["idempotency_key"])?);
                let mut db = self
                    .state
                    .lock()
                    .map_err(|_| "Operation journal unavailable")?;
                if let Some(r) = db.records.get(&id) {
                    if r.args != *args {
                        return Err("Idempotency conflict".into());
                    }
                } else {
                    if db.records.values().any(|r| {
                        r.kind == "apply"
                            && ![
                                "verified",
                                "not_applied",
                                "superseded",
                                "conflict",
                                "no_recorded_delivery",
                            ]
                            .contains(&r.state.as_str())
                    }) {
                        return Err("Reconcile outstanding native operation first".into());
                    }
                    db.put(Record {
                        id: id.clone(),
                        kind: "apply".into(),
                        args: args.clone(),
                        state: "delivering".into(),
                        result: Value::Null,
                    })?;
                    let home = self.clone();
                    let id2 = id.clone();
                    let a = args.clone();
                    self.workers.fetch_add(1,Ordering::AcqRel);
                    thread::spawn(move || {
                        struct Active<'a>(&'a AtomicUsize);
                        impl Drop for Active<'_>{fn drop(&mut self){self.0.fetch_sub(1,Ordering::AcqRel);}}
                        let _active=Active(&home.workers);
                        let result = home
                            .backend
                            .lock()
                            .map_err(|_| "Native coordinator unavailable".into())
                            .and_then(|mut b| b.call("request_native_review", a));
                        match result {
                            Ok(v) => {
                                let state = v["state"].as_str().unwrap_or("uncertain").to_owned();
                                let _ = home.save(&id2, &state, v);
                            }
                            Err(_) => {
                                let _=home.save(&id2,"uncertain",json!({"reason":"Delivery response unavailable; review may already be visible. Never replay."}));
                            }
                        }
                    });
                }
                Ok(
                    json!({"operation_id":id,"delivery_state":"accepted_once","applied":false,"next":"operation_status"}),
                )
            }
            "operation_status" => {
                let id = c::text(&args["operation_id"])?;
                let r = self
                    .state
                    .lock()
                    .map_err(|_| "Operation journal unavailable")?
                    .records
                    .get(id)
                    .filter(|r| r.kind == "apply")
                    .cloned()
                    .ok_or("Unknown owned operation")?;
                if !["delivering", "reconciling"].contains(&r.state.as_str()) {
                    // Never hold the HTTP response open for native receipt I/O.
                    let mut db = self
                        .state
                        .lock()
                        .map_err(|_| "Operation journal unavailable")?;
                    if !["delivering", "reconciling"].contains(&db.records[id].state.as_str()) {
                        let mut next = r.clone();
                        next.state = "reconciling".into();
                        db.put(next)?;
                        let home = self.clone();
                        let id2 = id.to_owned();
                        let a = r.args.clone();
                        self.workers.fetch_add(1,Ordering::AcqRel);
                        thread::spawn(move || {
                            struct Active<'a>(&'a AtomicUsize);
                            impl Drop for Active<'_>{fn drop(&mut self){self.0.fetch_sub(1,Ordering::AcqRel);}}
                            let _active=Active(&home.workers);
                            let result=home.backend.try_lock().map_err(|_|"Native coordinator busy".into()).and_then(|mut b|b.call("native_review_status",json!({"proposal_id":a["proposal_id"],"idempotency_key":a["idempotency_key"]})));
                            match result {
                                Ok(v) => {
                                    let state =
                                        v["state"].as_str().unwrap_or("uncertain").to_owned();
                                    let _ = home.save(&id2, &state, v);
                                }
                                Err(_) => {
                                    let _ = home.save(&id2, "uncertain", r.result);
                                }
                            }
                        });
                    }
                }
                let current = self
                    .state
                    .lock()
                    .map_err(|_| "Operation journal unavailable")?
                    .records[id]
                    .clone();
                Ok(
                    json!({"operation_id":id,"delivery_state":current.state,"coordinator":current.result,"note":"Only verified native receipt proves commit. Screen pixels are separate evidence."}),
                )
            }
            "prepare_scene_undo" => {
                let id = c::text(&args["operation_id"])?;
                let r = self
                    .state
                    .lock()
                    .map_err(|_| "Operation journal unavailable")?
                    .records
                    .get(id)
                    .filter(|r| r.kind == "apply")
                    .cloned()
                    .ok_or("Unknown owned operation")?;
                let tx = r
                    .result
                    .get("transaction_id")
                    .ok_or("Reconcile to native transaction first")?;
                let mut b = self
                    .backend
                    .try_lock()
                    .map_err(|_| "Native coordinator busy")?;
                let p = b.call(
                    "propose_undo",
                    json!({"transaction_id":tx,"base_revision":args["base_revision"]}),
                )?;
                Self::prepare(&mut b, p)
            }
            _ => Err("Tool outside scope".into()),
        }
    }
}
pub fn run<B: Backend>(home: Arc<Home<B>>, token: &str, stop: &AtomicBool) -> Result<()> {
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| "Cannot initialize verified HTTPS client")?;
    let post = |path: &str, value: &Value| -> Result<Value> {
        let response = client
            .post(format!(
                "https://livestreaming.tools/remotif/connector/{path}"
            ))
            .bearer_auth(token)
            .json(value)
            .send()
            .map_err(|_| "Connector unavailable")?
            .error_for_status()
            .map_err(|_| "Connector authorization/route rejected")?;
        use std::io::Read;
        let mut raw = Vec::new();
        response
            .take(256 * 1024 + 1)
            .read_to_end(&mut raw)
            .map_err(|_| "Connector response unavailable")?;
        if raw.len() > 256 * 1024 {
            return Err("Connector response exceeds bound".into());
        }
        serde_json::from_slice(&raw).map_err(|_| "Invalid connector response".into())
    };
    let mut failures = 0;
    while !stop.load(Ordering::Acquire) {
        let job = match post("poll", &json!({})) {
            Ok(v) => {
                failures = 0;
                v
            }
            Err(e) => {
                failures += 1;
                if failures >= 3 {
                    return Err(e);
                }
                thread::sleep(Duration::from_secs(2));
                continue;
            }
        };
        if job["idle"] == true {
            continue;
        }
        let result = match home.invoke(job["name"].as_str().unwrap_or(""), &job["arguments"]) {
            Ok(v) => json!({"value":v}),
            Err(_) => json!({"error":"native_adapter_rejected_or_unavailable"}),
        };
        // A lost result response never causes action re-execution.
        if post("result", &json!({"job_id":job["job_id"],"result":result})).is_err() {
            return Err("Connector result acknowledgement uncertain; no replay".into());
        }
    }
    Ok(())
}
