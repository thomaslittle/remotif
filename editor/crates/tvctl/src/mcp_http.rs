//! Authenticated, parent-owned loopback MCP. Stdout is one startup record only.
use crate::mcp::Session;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
use tvadb::agent;

const MAX_SESSIONS: usize = 32;

fn secret() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| "Cannot generate local MCP credentials.")?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub fn serve() -> Result<(), String> {
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .map_err(|_| "Cannot bind the local MCP endpoint.")?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "Cannot configure the local MCP endpoint.")?;
    let port = listener
        .local_addr()
        .map_err(|_| "Cannot inspect the local MCP endpoint.")?
        .port();
    let host = format!("127.0.0.1:{port}");
    let token = secret()?;
    let running = Arc::new(AtomicBool::new(true));
    let parent_running = Arc::clone(&running);
    std::thread::spawn(move || {
        // The launching native host owns this pipe. Its close always stops the server.
        let mut input = io::stdin().lock();
        let mut buffer = [0u8; 1024];
        loop {
            match input.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
        parent_running.store(false, Ordering::Release);
    });
    let allowed = agent::tools()
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
        .collect::<Vec<_>>();
    {
        let mut output = io::stdout().lock();
        writeln!(
            output,
            "{}",
            json!({"url":format!("http://{host}/mcp"),"token":token,"allowedTools":allowed})
        )
        .and_then(|_| output.flush())
        .map_err(|_| "Cannot publish the local MCP endpoint.")?;
    }
    let mut sessions = BTreeMap::<String, Session>::new();
    let mut heartbeat = Instant::now();
    while running.load(Ordering::Acquire) {
        if heartbeat.elapsed() >= Duration::from_secs(1) {
            for session in sessions.values() {
                session.refresh()?;
            }
            heartbeat = Instant::now();
        }
        match listener.accept() {
            Ok((mut stream, peer)) if peer.ip().is_loopback() => {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                // One request per connection avoids ambiguous pipelined framing and limits memory.
                let response = match read_request(&mut stream, &running) {
                    Ok(request) if running.load(Ordering::Acquire) => {
                        handle(request, &host, &token, &mut sessions)
                    }
                    Ok(_) => Response::error(503, "MCP host closed."),
                    Err((status, message)) => Response::error(status, message),
                };
                let _ = response.write(&mut stream);
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return Err("Cannot accept a local MCP connection.".into()),
        }
    }
    Ok(())
}

use remotif_remote::http::{Request, Response, read_request, authenticated};

fn handle(
    request: Request,
    host: &str,
    token: &str,
    sessions: &mut BTreeMap<String, Session>,
) -> Response {
    if request.headers.get("host").map(String::as_str) != Some(host) {
        return Response::error(403, "Only the bound loopback Host is accepted.");
    }
    if request
        .headers
        .get("origin")
        .is_some_and(|origin| origin != &format!("http://{host}"))
    {
        return Response::error(403, "Origin is not allowed.");
    }
    if !authenticated(request.headers.get("authorization"), token) {
        return Response::error(401, "Bearer authorization is required.");
    }
    if request.path != "/mcp" {
        return Response::error(404, "MCP endpoint not found.");
    }
    if request
        .headers
        .get("mcp-protocol-version")
        .is_some_and(|version| {
            !["2024-11-05", "2025-03-26", agent::PROTOCOL_VERSION].contains(&version.as_str())
        })
    {
        return Response::error(400, "Unsupported MCP protocol version.");
    }
    let session_id = request.headers.get("mcp-session-id");
    match request.method.as_str() {
        "GET" => {
            return Response::error(
                405,
                "This endpoint uses JSON responses; SSE is not supported.",
            );
        }
        "DELETE" => {
            if session_id.and_then(|id| sessions.remove(id)).is_some() {
                return Response::empty(204);
            }
            return Response::error(404, "MCP session not found.");
        }
        "POST" => {}
        _ => return Response::error(405, "HTTP method is not supported."),
    }
    if !request.headers.get("content-type").is_some_and(|value| {
        value
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .eq_ignore_ascii_case("application/json")
    }) {
        return Response::error(415, "Content-Type must be application/json.");
    }
    if request.headers.get("accept").is_some_and(|value| {
        !value.split(',').any(|part| {
            matches!(
                part.split(';').next().unwrap_or("").trim(),
                "application/json" | "*/*"
            )
        })
    }) {
        return Response::error(406, "Accept must allow application/json.");
    }
    let rpc: Value = match serde_json::from_slice(&request.body) {
        Ok(value) => value,
        Err(_) => {
            return Response::json(
                400,
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Invalid JSON"}}),
            );
        }
    };
    if !rpc.is_object()
        || rpc["jsonrpc"] != "2.0"
        || !rpc["method"].is_string()
        || rpc
            .get("id")
            .is_some_and(|id| !id.is_string() && !id.is_number() && !id.is_null())
    {
        return Response::json(
            400,
            json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Expected one JSON-RPC 2.0 request or notification"}}),
        );
    }
    if rpc["method"] == "initialize" {
        if session_id.is_some() || rpc.get("id").is_none() {
            return Response::error(400, "Initialize requires an ID and no existing session.");
        }
        if sessions.len() >= MAX_SESSIONS {
            return Response::error(429, "Local MCP session limit reached.");
        }
        let id = match secret() {
            Ok(id) => id,
            Err(_) => return Response::error(500, "Cannot create MCP session."),
        };
        let mut session = Session::new("HTTP");
        let result = session.dispatch(&rpc);
        match result {
            Ok(Some(value)) => {
                sessions.insert(id.clone(), session);
                return Response::json(200, value).session(id);
            }
            _ => return Response::error(500, "Cannot initialize MCP session."),
        }
    }
    let Some((id, session)) =
        session_id.and_then(|id| sessions.get_mut(id).map(|session| (id, session)))
    else {
        return Response::error(404, "MCP session not found. Initialize a new session.");
    };
    match session.dispatch(&rpc) {
        Ok(Some(value)) => Response::json(200, value).session(id.clone()),
        Ok(None) => Response::empty(202).session(id.clone()),
        Err(_) => Response::error(500, "Local MCP state is unavailable."),
    }
}
