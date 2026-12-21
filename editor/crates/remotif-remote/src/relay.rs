use crate::{
    contract::{self as c, Result},
    http,
    store::{Record, Store},
};
use serde_json::{Value, json};
use std::{
    net::TcpListener,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
pub type Shared = Arc<Mutex<Store>>;
pub fn open(path: &Path) -> Result<Shared> {
    let mut s = Store::open(path)?;
    let pending = s
        .records
        .values()
        .filter(|r| ["queued", "claimed", "delivering", "reconciling"].contains(&r.state.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    for mut r in pending {
        r.state = "uncertain".into();
        s.put(r)?;
    }
    Ok(Arc::new(Mutex::new(s)))
}
fn enqueue(s: &Shared, name: &str, args: &Value) -> Result<String> {
    c::guard(name, args)?;
    let id = if name == "request_scene_apply" {
        format!("apply-{}", c::key_id(c::text(&args["idempotency_key"])?))
    } else {
        c::random_id()?
    };
    let mut db = s.lock().map_err(|_| "Relay journal unavailable")?;
    if let Some(old) = db.records.get(&id) {
        if old.kind != name || old.args != *args {
            return Err("Idempotency conflict".into());
        }
        return Ok(id);
    }
    if db
        .records
        .values()
        .filter(|r| ["queued", "claimed"].contains(&r.state.as_str()))
        .count()
        >= 8
    {
        return Err("Relay busy; inspect existing operation".into());
    }
    db.put(Record {
        id: id.clone(),
        kind: name.into(),
        args: args.clone(),
        state: "queued".into(),
        result: Value::Null,
    })?;
    Ok(id)
}
pub fn invoke(s: &Shared, name: &str, args: &Value) -> Result<Value> {
    let id = enqueue(s, name, args)?;
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let r = s.lock().map_err(|_| "Relay journal unavailable")?.records[&id].clone();
        if r.state == "complete" {
            if r.result.get("error").is_some() {
                return Err("Home adapter rejected/unavailable; never infer application".into());
            }
            return Ok(r.result["value"].clone());
        }
        if r.state == "uncertain" || Instant::now() >= deadline {
            if name == "request_scene_apply" {
                return Ok(
                    json!({"operation_id":c::key_id(c::text(&args["idempotency_key"])?),"delivery_state":format!("relay_{}",r.state),"applied":false,"next":"operation_status; no automatic redelivery"}),
                );
            }
            return Err("Home connector response unavailable; no automatic replay".into());
        }
        thread::sleep(Duration::from_millis(25));
    }
}
fn poll(s: &Shared) -> Result<Value> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        {
            let mut db = s.lock().map_err(|_| "Relay journal unavailable")?;
            if let Some(mut r) = db.records.values().find(|r| r.state == "queued").cloned() {
                r.state = "claimed".into();
                db.put(r.clone())?;
                return Ok(json!({"job_id":r.id,"name":r.kind,"arguments":r.args}));
            }
        }
        if Instant::now() >= deadline {
            return Ok(json!({"idle":true}));
        }
        thread::sleep(Duration::from_millis(25));
    }
}
fn result(s: &Shared, args: &Value) -> Result<Value> {
    c::fields(args, &["job_id", "result"])?;
    let id = c::text(&args["job_id"])?;
    if args["result"].to_string().len() > 200 * 1024 {
        return Err("Result exceeds bounds".into());
    }
    let mut db = s.lock().map_err(|_| "Relay journal unavailable")?;
    let mut r = db.records.get(id).cloned().ok_or("Unknown relay job")?;
    if r.state == "complete" && r.result != args["result"] {
        return Err("Conflicting result".into());
    }
    if !["claimed", "uncertain", "complete"].contains(&r.state.as_str()) {
        return Err("Job not claimed".into());
    }
    r.state = "complete".into();
    r.result = args["result"].clone();
    db.put(r)?;
    Ok(json!({"accepted":true}))
}
pub fn rpc<F: Fn(&str, &Value) -> Result<Value>>(rpc: &Value, call: F) -> http::Response {
    if !rpc.is_object() || rpc["jsonrpc"] != "2.0" || !rpc["method"].is_string() {
        return http::Response::error(400, "Invalid JSON-RPC");
    }
    let Some(id) = rpc.get("id") else {
        return http::Response::empty(202);
    };
    let method = rpc["method"].as_str().unwrap();
    let result = match method {
        "initialize" => c::initialize(),
        "ping" => json!({}),
        "tools/list" => json!({"tools":c::tools()}),
        "tools/call" => match call(
            rpc["params"]["name"].as_str().unwrap_or(""),
            &rpc["params"]["arguments"],
        ) {
            Ok(v) => {
                json!({"content":[{"type":"text","text":v.to_string()}],"structuredContent":v,"isError":false})
            }
            Err(e) => json!({"content":[{"type":"text","text":e}],"isError":true}),
        },
        _ => {
            return http::Response::json(
                200,
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not supported"}}),
            );
        }
    };
    http::Response::json(200, json!({"jsonrpc":"2.0","id":id,"result":result}))
}
pub fn serve(s: Shared, client: String, connector: String, bind: &str) -> Result<()> {
    serve_with_oauth(s, client, connector, bind, None)
}
pub fn serve_with_oauth(
    s: Shared,
    client: String,
    connector: String,
    bind: &str,
    oauth: Option<crate::oauth::OAuth>,
) -> Result<()> {
    {
        let mut db = s.lock().map_err(|_| "Relay journal unavailable")?;
        let binding = json!(c::digest(&json!([&client, &connector])));
        if let Some(r) = db.records.get("credential-binding") {
            if r.args != binding {
                return Err("Relay journal belongs to different credentials; preserve old recovery separately".into());
            }
        } else {
            db.put(Record {
                id: "credential-binding".into(),
                kind: "binding".into(),
                args: binding,
                state: "bound".into(),
                result: Value::Null,
            })?;
        }
    }
    let listener = TcpListener::bind(bind).map_err(|_| "Cannot bind isolated relay")?;
    serve_listener_mode(
        s,
        client,
        connector,
        listener,
        oauth.map(|a| Arc::new(Mutex::new(a))),
    )
}
pub fn serve_listener(
    s: Shared,
    client: String,
    connector: String,
    listener: TcpListener,
) -> Result<()> {
    serve_listener_mode(s, client, connector, listener, None)
}
pub fn serve_listener_mode(
    s: Shared,
    client: String,
    connector: String,
    listener: TcpListener,
    oauth: Option<Arc<Mutex<crate::oauth::OAuth>>>,
) -> Result<()> {
    let count = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        if count.fetch_add(1, Ordering::SeqCst) >= 16 {
            count.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let (s, client, connector, count) =
            (s.clone(), client.clone(), connector.clone(), count.clone());
        let oauth = oauth.clone();
        thread::spawn(move || {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
            let response =
                match http::read_request_limited(&mut stream, &AtomicBool::new(true), 256 * 1024) {
                    Err((status, message)) => http::Response::error(status, message),
                    Ok(r) => {
                        let is_connector =
                            ["/connector/poll", "/connector/result"].contains(&r.path.as_str());
                        let token = if is_connector { &connector } else { &client };
                        if r.headers.get("host").map(String::as_str) != Some("livestreaming.tools")
                        {
                            http::Response::error(403, "Host/Origin rejected")
                        } else if let Some(response) =
                            oauth.as_ref().and_then(|a| a.lock().ok()?.route(&r))
                        {
                            response
                        } else if r.headers.contains_key("origin") {
                            http::Response::error(403, "Origin rejected")
                        } else if !is_connector
                            && oauth.is_some()
                            && !oauth.as_ref().is_some_and(|a| {
                                a.lock()
                                    .is_ok_and(|mut a| a.authorized(r.headers.get("authorization")))
                            })
                        {
                            crate::oauth::OAuth::challenge()
                        } else if (is_connector || oauth.is_none())
                            && !http::authenticated(r.headers.get("authorization"), token)
                        {
                            http::Response::error(401, "Bearer required")
                        } else if r.method != "POST" {
                            http::Response::error(405, "JSON POST endpoint")
                        } else if r
                            .headers
                            .get("content-type")
                            .is_none_or(|v| v.split(';').next() != Some("application/json"))
                        {
                            http::Response::error(415, "JSON required")
                        } else if r
                            .headers
                            .get("mcp-protocol-version")
                            .is_some_and(|v| v != c::PROTOCOL)
                        {
                            http::Response::error(400, "Unsupported MCP version")
                        } else {
                            match serde_json::from_slice::<Value>(&r.body) {
                                Err(_) => http::Response::error(400, "Invalid JSON"),
                                Ok(v) => match r.path.as_str() {
                                    "/mcp" => rpc(&v, |name, args| invoke(&s, name, args)),
                                    "/connector/poll" => match c::fields(&v, &[])
                                        .and_then(|_| poll(&s))
                                    {
                                        Ok(v) => http::Response::json(200, v),
                                        Err(_) => {
                                            http::Response::error(400, "Invalid connector request")
                                        }
                                    },
                                    "/connector/result" => match result(&s, &v) {
                                        Ok(v) => http::Response::json(200, v),
                                        Err(_) => {
                                            http::Response::error(400, "Invalid connector result")
                                        }
                                    },
                                    _ => http::Response::error(404, "Endpoint not found"),
                                },
                            }
                        }
                    }
                };
            let _ = response.write(&mut stream);
            count.fetch_sub(1, Ordering::SeqCst);
        });
    }
    Ok(())
}
