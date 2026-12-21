//! Read-only Google Calendar connection owned by the desktop.
//!
//! OAuth app configuration and tokens live in owner-only files under the Remotif data folder,
//! never in a design document, MCP argument, log, screenshot or TV setting. The TV only receives
//! a sanitized snapshot through its existing authorized ADB channel.
//!
//! Creating this capability does not run OAuth by itself. A person starts consent explicitly from
//! Settings; without an OAuth app config the app reports an honest setup-required state.
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use url::Url;

pub const SOURCE: &str = "google_calendar";
pub const SCOPE: &str = "https://www.googleapis.com/auth/calendar.readonly";
const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const CALENDARS: &str =
    "https://www.googleapis.com/calendar/v3/users/me/calendarList?minAccessRole=reader&maxResults=50";
const CONFIG_FILE: &str = "oauth.json";
const TOKEN_FILE: &str = "token.json";
const SNAPSHOT_FILE: &str = "snapshot.json";
const ERROR_FILE: &str = "last-error.txt";
const MAX_EVENTS: usize = 400;
const MAX_CALENDARS: usize = 8;
static CONNECTING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Deserialize, Serialize)]
struct Config {
    client_id: String,
    #[serde(default)]
    client_secret: String,
    redirect_uri: String,
    /// Optional calendar ids. Empty means every readable calendar returned by Google.
    #[serde(default)]
    calendars: Vec<String>,
}

#[derive(Default, Deserialize, Serialize)]
struct Token {
    #[serde(default)]
    refresh_token: String,
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    expires_at: u64,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn folder() -> PathBuf {
    crate::native::data().join("google-calendar")
}

fn path(name: &str) -> PathBuf {
    folder().join(name)
}

fn private_folder() -> Result<(), String> {
    let folder = folder();
    fs::create_dir_all(&folder).map_err(|_| "Could not create the calendar data folder.".to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&folder, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

fn write_private(name: &str, bytes: &[u8]) -> Result<(), String> {
    private_folder()?;
    let destination = path(name);
    let temporary = destination.with_extension("tmp");
    fs::write(&temporary, bytes)
        .map_err(|_| "Could not store the calendar configuration.".to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&temporary, &destination)
        .map_err(|_| "Could not store the calendar configuration.".to_string())
}

fn read_private(name: &str, limit: usize) -> Option<Vec<u8>> {
    let bytes = fs::read(path(name)).ok()?;
    (bytes.len() <= limit).then_some(bytes)
}

fn remove(name: &str) {
    let _ = fs::remove_file(path(name));
}

fn config() -> Result<Option<Config>, String> {
    let Some(bytes) = read_private(CONFIG_FILE, 8192) else {
        return Ok(None);
    };
    let config: Config = serde_json::from_slice(&bytes)
        .map_err(|_| "The Google Calendar OAuth config is not valid JSON.".to_string())?;
    if config.client_id.trim().is_empty()
        || config.client_id.len() > 256
        || config.client_id.chars().any(char::is_control)
        || config.client_secret.len() > 512
        || config.client_secret.chars().any(char::is_control)
        || config.calendars.len() > 50
        || config
            .calendars
            .iter()
            .any(|id| id.is_empty() || id.len() > 256 || id.chars().any(char::is_control))
    {
        return Err("The Google Calendar OAuth config has unsupported fields.".into());
    }
    let redirect = Url::parse(&config.redirect_uri)
        .map_err(|_| "The Google Calendar redirect URI is invalid.".to_string())?;
    if redirect.scheme() != "http"
        || !matches!(redirect.host_str(), Some("127.0.0.1") | Some("localhost"))
        || redirect.port().is_none()
        || redirect.query().is_some()
        || redirect.fragment().is_some()
    {
        return Err(
            "The Google Calendar redirect URI must be http://127.0.0.1:<port>/<path>.".into(),
        );
    }
    Ok(Some(config))
}

fn token() -> Option<Token> {
    read_private(TOKEN_FILE, 8192)
        .and_then(|bytes| serde_json::from_slice::<Token>(&bytes).ok())
        .filter(|token| !token.refresh_token.is_empty())
}

fn save_error(message: &str) {
    let _ = write_private(ERROR_FILE, message.as_bytes());
}

fn last_error() -> Option<String> {
    read_private(ERROR_FILE, 1024)
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .map(|text| text.chars().filter(|c| !c.is_control()).take(300).collect::<String>())
        .filter(|text: &String| !text.is_empty())
}

fn snapshot() -> Option<Value> {
    read_private(SNAPSHOT_FILE, tvadb::calendar::MAX_BYTES)
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .filter(tvadb::calendar::valid_snapshot)
}

fn save_snapshot(value: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|_| "Calendar snapshot unavailable.".to_string())?;
    if bytes.len() > tvadb::calendar::MAX_BYTES || !tvadb::calendar::valid_snapshot(value) {
        return Err("Calendar snapshot is outside the supported contract.".into());
    }
    write_private(SNAPSHOT_FILE, &bytes)
}

fn state_snapshot(state: &str) -> Value {
    tvadb::calendar::state_snapshot(state, now())
}

fn cached_or_state() -> Value {
    snapshot().unwrap_or_else(|| state_snapshot("disconnected"))
}

/// Status for native Settings, MCP discovery and `read_widget_data`. Contains no token, OAuth
/// code, verifier or calendar address.
pub fn status() -> Value {
    let config_state = config();
    let configured = matches!(config_state, Ok(Some(_)));
    let connected = configured && token().is_some();
    let state = if CONNECTING.load(Ordering::Acquire) {
        "connecting"
    } else if !configured {
        "setup_required"
    } else if !connected {
        "disconnected"
    } else {
        "connected"
    };
    let mut value = json!({
        "source": SOURCE,
        "state": state,
        "configured": configured,
        "connected": connected,
        "scope": SCOPE,
        "config_file": path(CONFIG_FILE).to_string_lossy(),
        "token_file": path(TOKEN_FILE).to_string_lossy(),
        "last_error": last_error(),
        "last_checked": cached_or_state()["checkedAt"],
    });
    if let Err(error) = config_state {
        value["setup_error"] = json!(error);
    }
    if !configured {
        value["setup"] = json!({
            "reason": "No Google OAuth application configuration is installed.",
            "config_file": path(CONFIG_FILE).to_string_lossy(),
            "fields": ["client_id", "client_secret", "redirect_uri", "calendars"],
            "redirect_example": "http://127.0.0.1:47821/oauth2callback",
            "scope": SCOPE,
            "note": "Use a Google Cloud OAuth client of type Desktop app. Remotif creates no credentials."
        });
    }
    value
}

/// Remove the local token and cached events. The OAuth app configuration stays.
pub fn disconnect() -> Result<(), String> {
    remove(TOKEN_FILE);
    remove(SNAPSHOT_FILE);
    remove(ERROR_FILE);
    Ok(())
}

/// Begin explicit OAuth consent. The caller must open the returned URL in the person's browser.
/// The loopback listener completes in the background and stores a refresh token only after the
/// person consents. No consent is ever inferred from MCP.
pub fn start_connect() -> Result<String, String> {
    let config = config()?.ok_or_else(|| {
        "Google Calendar setup is required before it can connect. No account was accessed."
            .to_string()
    })?;
    if CONNECTING.swap(true, Ordering::AcqRel) {
        return Err("Google Calendar consent is already waiting in the browser.".into());
    }
    let result = begin_connect(config);
    if result.is_err() {
        CONNECTING.store(false, Ordering::Release);
    }
    result
}

fn begin_connect(config: Config) -> Result<String, String> {
    let redirect = Url::parse(&config.redirect_uri)
        .map_err(|_| "The Google Calendar redirect URI is invalid.".to_string())?;
    let host = redirect.host_str().unwrap_or("127.0.0.1");
    let port = redirect
        .port()
        .ok_or_else(|| "The Google Calendar redirect URI needs a port.".to_string())?;
    let listener = TcpListener::bind((host, port))
        .map_err(|_| "Could not listen for the Google Calendar sign-in callback.".to_string())?;
    let verifier = random_text(48)?;
    let state = random_text(24)?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut auth = Url::parse(AUTH).map_err(|_| "Google sign-in unavailable.".to_string())?;
    auth.query_pairs_mut()
        .append_pair("client_id", &config.client_id)
        .append_pair("redirect_uri", &config.redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPE)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("include_granted_scopes", "true")
        .append_pair("state", &state)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    let callback = redirect.path().to_owned();
    let thread_config = config.clone();
    let thread_state = state.clone();
    let thread_verifier = verifier.clone();
    std::thread::spawn(move || {
        let result = accept_callback(listener, &callback, &thread_state, &thread_config, &thread_verifier);
        if let Err(error) = result {
            save_error(&error);
        }
        CONNECTING.store(false, Ordering::Release);
    });
    save_error("");
    Ok(auth.to_string())
}

fn random_text(bytes: usize) -> Result<String, String> {
    let mut value = vec![0u8; bytes];
    getrandom::fill(&mut value).map_err(|_| "Could not create a secure sign-in request.".to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(value))
}

fn accept_callback(
    listener: TcpListener,
    callback_path: &str,
    expected_state: &str,
    config: &Config,
    verifier: &str,
) -> Result<(), String> {
    listener
        .set_nonblocking(true)
        .map_err(|_| "Could not wait for Google sign-in.".to_string())?;
    let deadline = Instant::now() + Duration::from_secs(300);
    let mut stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err("Google Calendar sign-in was not completed. Nothing changed.".into());
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(_) => return Err("Could not wait for Google sign-in.".into()),
        }
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut request = [0u8; 8192];
    let read = stream.read(&mut request).unwrap_or(0);
    let text = String::from_utf8_lossy(&request[..read]);
    let target = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("/");
    let url = Url::parse(&format!("http://127.0.0.1{target}"))
        .map_err(|_| "The Google Calendar sign-in response was invalid.".to_string())?;
    let params: HashMap<String, String> = url.query_pairs().into_owned().collect();
    if url.path() != callback_path || params.get("state") != Some(&expected_state.to_string()) {
        respond(&mut stream, "Google Calendar sign-in was rejected. Return to Remotif and try again.");
        return Err("The Google Calendar sign-in response did not match this request.".into());
    }
    if params.contains_key("error") {
        respond(&mut stream, "Google Calendar was not connected. Return to Remotif.");
        return Err("Google Calendar consent was declined. Nothing changed.".into());
    }
    let code = params
        .get("code")
        .ok_or_else(|| "Google Calendar did not return an authorization code.".to_string())?;
    let client = http_client()?;
    let mut form = vec![
        ("code", code.as_str()),
        ("client_id", config.client_id.as_str()),
        ("redirect_uri", config.redirect_uri.as_str()),
        ("grant_type", "authorization_code"),
        ("code_verifier", verifier),
    ];
    if !config.client_secret.trim().is_empty() {
        form.push(("client_secret", config.client_secret.as_str()));
    }
    let response = client
        .post(TOKEN)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form_body(&form))
        .send()
        .map_err(|_| "Google Calendar could not be reached to finish sign-in.".to_string())?;
    if !response.status().is_success() {
        respond(&mut stream, "Google Calendar did not complete sign-in. Return to Remotif.");
        return Err(format!(
            "Google Calendar token exchange failed (HTTP {}). Nothing changed.",
            response.status().as_u16()
        ));
    }
    let value: Value = response
        .json()
        .map_err(|_| "Google Calendar returned an unexpected token response.".to_string())?;
    let refresh = value["refresh_token"]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| "Google Calendar did not grant offline read-only access.".to_string())?;
    let expires = value["expires_in"].as_u64().unwrap_or(3600).max(60);
    let token = Token {
        refresh_token: refresh.to_owned(),
        access_token: value["access_token"].as_str().unwrap_or("").to_owned(),
        expires_at: now() + expires.saturating_sub(30),
    };
    write_private(
        TOKEN_FILE,
        &serde_json::to_vec(&token).map_err(|_| "Could not store the calendar token.".to_string())?,
    )?;
    respond(
        &mut stream,
        "Google Calendar is connected for read-only events. You can close this tab and return to Remotif.",
    );
    // A first snapshot makes the TV useful immediately; a failure here does not undo consent.
    if let Err(error) = refresh_snapshot() {
        save_error(&error);
    }
    Ok(())
}

fn respond(stream: &mut TcpStream, message: &str) {
    let body = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Remotif</title><p style=\"font:16px system-ui;max-width:40rem;margin:4rem auto\">{}</p>",
        message
    );
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn form_body(pairs: &[(&str, &str)]) -> String {
    let mut form = url::form_urlencoded::Serializer::new(String::new());
    for (key, value) in pairs {
        form.append_pair(key, value);
    }
    form.finish()
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(25))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Could not prepare the Google Calendar connection.".to_string())
}

fn access_token() -> Result<String, String> {
    let config = config()?.ok_or_else(|| {
        "Google Calendar setup is required before it can connect. No account was accessed."
            .to_string()
    })?;
    let mut token = token().ok_or_else(|| {
        "Google Calendar is not connected. Connect it in Remotif Settings first.".to_string()
    })?;
    if !token.access_token.is_empty() && token.expires_at > now() + 60 {
        return Ok(token.access_token);
    }
    let client = http_client()?;
    let mut form = vec![
        ("client_id", config.client_id.as_str()),
        ("refresh_token", token.refresh_token.as_str()),
        ("grant_type", "refresh_token"),
    ];
    if !config.client_secret.trim().is_empty() {
        form.push(("client_secret", config.client_secret.as_str()));
    }
    let response = client
        .post(TOKEN)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form_body(&form))
        .send()
        .map_err(|_| "Google Calendar could not be reached.".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "Google Calendar authorization expired (HTTP {}). Reconnect in Remotif Settings.",
            response.status().as_u16()
        ));
    }
    let value: Value = response
        .json()
        .map_err(|_| "Google Calendar returned an unexpected token response.".to_string())?;
    let access = value["access_token"]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| "Google Calendar did not return an access token.".to_string())?;
    token.access_token = access.to_owned();
    token.expires_at = now() + value["expires_in"].as_u64().unwrap_or(3600).saturating_sub(30);
    write_private(
        TOKEN_FILE,
        &serde_json::to_vec(&token).map_err(|_| "Could not store the calendar token.".to_string())?,
    )?;
    Ok(token.access_token)
}

fn api_get(client: &reqwest::blocking::Client, token: &str, url: &str) -> Result<Value, String> {
    let response = client
        .get(url)
        .bearer_auth(token)
        .header("Accept", "application/json")
        .send()
        .map_err(|_| "Google Calendar could not be reached.".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "Google Calendar request failed (HTTP {}).",
            response.status().as_u16()
        ));
    }
    response
        .json()
        .map_err(|_| "Google Calendar returned an unexpected response.".to_string())
}

fn clean(value: Option<&Value>, limit: usize) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect::<String>()
}

fn color(value: Option<&Value>) -> Option<String> {
    let text = value.and_then(Value::as_str).unwrap_or("");
    (text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| text.to_owned())
}

fn calendars(client: &reqwest::blocking::Client, token: &str, config: &Config) -> Result<Vec<Value>, String> {
    let list = api_get(client, token, CALENDARS)?;
    let wanted: Vec<&str> = config.calendars.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    for item in list["items"].as_array().into_iter().flatten() {
        let Some(id) = item["id"].as_str().filter(|id| !id.is_empty() && id.len() <= 256) else {
            continue;
        };
        if !wanted.is_empty() && !wanted.contains(&id) {
            continue;
        }
        let name = item["summaryOverride"]
            .as_str()
            .or_else(|| item["summary"].as_str())
            .unwrap_or("Calendar");
        out.push(json!({
            "id": id,
            "name": name.chars().filter(|c| !c.is_control()).take(120).collect::<String>(),
            "color": color(item.get("backgroundColor")),
            "timeZone": item["timeZone"].as_str().unwrap_or(""),
            "primary": item["primary"].as_bool().unwrap_or(false),
        }));
        if out.len() >= MAX_CALENDARS {
            break;
        }
    }
    Ok(out)
}

fn refresh_snapshot() -> Result<Value, String> {
    let config = config()?.ok_or_else(|| {
        "Google Calendar setup is required before it can connect. No account was accessed."
            .to_string()
    })?;
    let token = access_token()?;
    let client = http_client()?;
    let calendars = calendars(&client, &token, &config)?;
    let from = (Utc::now() - chrono::Duration::days(1)).to_rfc3339_opts(SecondsFormat::Secs, true);
    let to = (Utc::now() + chrono::Duration::days(90)).to_rfc3339_opts(SecondsFormat::Secs, true);
    let mut events = Vec::new();
    let mut time_zone = String::new();
    for calendar in &calendars {
        let id = calendar["id"].as_str().unwrap_or_default();
        if time_zone.is_empty() {
            time_zone = calendar["timeZone"].as_str().unwrap_or("").to_owned();
        }
        let encoded: String = url::form_urlencoded::byte_serialize(id.as_bytes()).collect();
        let url = format!(
            "https://www.googleapis.com/calendar/v3/calendars/{encoded}/events?singleEvents=true&orderBy=startTime&maxResults=250&timeMin={from}&timeMax={to}"
        );
        let page = api_get(&client, &token, &url)?;
        for item in page["items"].as_array().into_iter().flatten() {
            if item["status"].as_str() == Some("cancelled") {
                continue;
            }
            let Some(start) = item["start"].as_object() else {
                continue;
            };
            let end = item["end"].as_object();
            let all_day = start.contains_key("date");
            let start_text = start
                .get(if all_day { "date" } else { "dateTime" })
                .and_then(Value::as_str)
                .unwrap_or("");
            let end_text = end
                .and_then(|end| end.get(if all_day { "date" } else { "dateTime" }))
                .and_then(Value::as_str)
                .unwrap_or("");
            if start_text.is_empty() {
                continue;
            }
            let title = item["summary"].as_str().unwrap_or("(No title)");
            events.push(json!({
                "id": clean(item.get("id"), 256),
                "calendarId": id,
                "calendar": calendar["name"],
                "calendarColor": calendar["color"],
                "title": title.chars().filter(|c| !c.is_control()).take(200).collect::<String>(),
                "location": clean(item.get("location"), 160),
                "start": start_text.chars().take(64).collect::<String>(),
                "end": if end_text.is_empty() { Value::Null } else { json!(end_text.chars().take(64).collect::<String>()) },
                "allDay": all_day,
            }));
            if events.len() >= MAX_EVENTS {
                break;
            }
        }
        if events.len() >= MAX_EVENTS {
            break;
        }
    }
    events.sort_by(|a, b| {
        a["start"]
            .as_str()
            .unwrap_or("")
            .cmp(b["start"].as_str().unwrap_or(""))
    });
    let value = json!({
        "schemaVersion": 1,
        "source": SOURCE,
        "state": if events.is_empty() { "empty" } else { "fresh" },
        "checkedAt": now(),
        "timeZone": time_zone,
        "calendars": calendars.into_iter().map(|calendar| json!({
            "id": calendar["id"],
            "name": calendar["name"],
            "color": calendar["color"],
        })).collect::<Vec<_>>(),
        "events": events,
    });
    if !tvadb::calendar::valid_snapshot(&value) {
        return Err("Google Calendar returned data outside the supported display contract.".into());
    }
    save_snapshot(&value)?;
    remove(ERROR_FILE);
    Ok(value)
}

/// A cached snapshot, or a stale/error snapshot that keeps the last useful events visible.
fn current_snapshot() -> Value {
    match refresh_snapshot() {
        Ok(value) => value,
        Err(error) => {
            save_error(&error);
            let mut value = snapshot().unwrap_or_else(|| state_snapshot("error"));
            value["state"] = json!("stale");
            value["error"] = json!(error.chars().take(300).collect::<String>());
            value
        }
    }
}

/// Deliver connection state or read-only events to the selected TV after the design opts in.
/// The caller owns the selected-TV mutation guard.
pub fn sync(device: &str, runtime: &crate::runtime::Runtime) -> Result<(), String> {
    let mut tv = crate::design_home::native_tv(device);
    if tv.launcher_version()? < tvadb::calendar::MIN_VERSION {
        return Ok(());
    }
    let owner = tv.owner()?;
    let before = tv.design_value()?;
    let document: Value = before
        .as_deref()
        .and_then(crate::design_home::decode)
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    if !tvadb::calendar::enabled(&document) {
        return Ok(());
    }
    let data = if status()["connected"] == true {
        current_snapshot()
    } else {
        state_snapshot(if status()["configured"] == true {
            "disconnected"
        } else {
            "setup_required"
        })
    };
    let (selected, _guard) = crate::tv_controls::begin_background(runtime)?;
    if selected != device {
        return Ok(());
    }
    remotif_live::calendar::deliver(&mut tv, &owner, &before, &data)
}

/// MCP discovery: connection state, last sanitized snapshot and a valid starting widget.
pub fn read() -> Value {
    json!({
        "source": SOURCE,
        "status": status(),
        "snapshot": cached_or_state(),
        "suggested_widget": widget(),
        "next_step": "Add suggested_widget to the requested surface with preview_edit_design, then apply_design and native Confirm. Google connection and consent happen only in Remotif Settings on the computer; never place a token or calendar address in a design.",
        "privacy": "Read-only Calendar API. The desktop stores OAuth config and tokens in owner-only files; the TV receives only this sanitized snapshot. No event descriptions, attendees, attachments or meeting links are delivered."
    })
}

/// A valid native Today widget. Its own `detail` opts into the calendar window; styling stays
/// editable through preview_edit_design like any other widget.
pub fn widget() -> Value {
    json!({
        "id": "today",
        "type": "calendar",
        "rect": {"x": 1080, "y": 620, "w": 680, "h": 360},
        "props": {"startOfWeek": "monday", "showWeekNumbers": false},
        "detail": {"kind": "calendar", "title": "Today", "sections": ["month", "agenda", "upcoming"]}
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_never_contains_a_secret() {
        let value = status().to_string();
        assert!(!value.contains("refresh_token"));
        assert!(!value.contains("access_token"));
        assert!(!value.contains("client_secret\":"));
    }

    #[test]
    fn widget_is_a_calendar_detail_card() {
        let value = widget();
        assert_eq!(value["type"], "calendar");
        assert_eq!(value["detail"]["kind"], "calendar");
        let warnings = tvadb::design::lint(&json!({
            "schemaVersion":1,
            "surfaces":{"home":{"widgets":[value]}}
        }));
        assert!(
            !warnings.iter().any(|warning| warning.contains("detail.kind")),
            "{warnings:?}"
        );
    }
}
