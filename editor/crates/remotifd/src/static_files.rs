//! Static app shell. The bridge serves the built Vite app from `web/dist` and
//! falls back to `index.html` for client-side screens.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use axum::extract::State;
use axum::http::{StatusCode, Uri, header};
use axum::response::{Html, IntoResponse, Response};

use crate::state::AppState;

const SECURITY: &str = "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; script-src 'self'; font-src 'self'; connect-src 'self' ws: wss:; media-src 'self' blob:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'";

pub async fn handler(State(state): State<Arc<AppState>>, uri: Uri) -> Response {
    let request_path = uri.path();
    if request_path.starts_with("/api/") {
        return (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({
                "error": {"code": "not_found", "message": "Unknown API endpoint."}
            })),
        )
            .into_response();
    }
    let root = &state.config.web_dir;
    if !root.join("index.html").is_file() {
        return Html(setup_page()).into_response();
    }
    let Some(relative) = safe_relative(request_path) else {
        return (StatusCode::BAD_REQUEST, "Invalid path").into_response();
    };
    let candidate = root.join(&relative);
    let (path, is_index) = if candidate.is_file() {
        (candidate, relative == Path::new("index.html"))
    } else if relative.extension().is_none() {
        (root.join("index.html"), true)
    } else {
        return (StatusCode::NOT_FOUND, "Not found").into_response();
    };
    let bytes = match tokio::fs::read(&path).await {
        Ok(bytes) => bytes,
        Err(_) => return (StatusCode::NOT_FOUND, "Not found").into_response(),
    };
    let content_type = content_type(&path);
    // The shell and the service worker must never be stale after an update.
    let cache = if is_index || request_path == "/sw.js" {
        "no-cache"
    } else if request_path.starts_with("/assets/")
        || request_path.starts_with("/fonts/")
        || request_path.starts_with("/icons/")
    {
        "public, max-age=31536000, immutable"
    } else {
        "public, max-age=3600"
    };
    let mut response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, cache)
        .header("x-content-type-options", "nosniff")
        .header("referrer-policy", "no-referrer")
        .header("content-security-policy", SECURITY);
    if is_index {
        response = response.header("x-frame-options", "DENY");
    }
    response
        .body(axum::body::Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn safe_relative(path: &str) -> Option<PathBuf> {
    let trimmed = path.trim_start_matches('/');
    if trimmed.is_empty() {
        return Some(PathBuf::from("index.html"));
    }
    if trimmed.contains('\0') || trimmed.contains('\\') {
        return None;
    }
    let mut out = PathBuf::new();
    for component in Path::new(trimmed).components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        return Some(PathBuf::from("index.html"));
    }
    Some(out)
}

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "webmanifest" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "txt" => "text/plain; charset=utf-8",
        "map" => "application/json; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn setup_page() -> String {
    r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>Remotif bridge</title>
<style>
  :root { color-scheme: dark; }
  body { margin: 0; min-height: 100vh; display: grid; place-items: center;
         background: #14110d; color: #f4ecdf;
         font: 16px/1.55 "Segoe UI", system-ui, sans-serif; }
  main { max-width: 34rem; padding: 2.5rem 1.5rem; }
  h1 { font-size: 1.6rem; letter-spacing: -0.02em; margin: 0 0 .5rem; }
  p { color: #b9ac9a; }
  code, pre { background: #211b15; border: 1px solid #3a2f24; border-radius: 12px; }
  code { padding: .15rem .4rem; }
  pre { padding: 1rem; overflow: auto; color: #f0b45c; }
  .dot { display: inline-block; width: .55rem; height: .55rem; border-radius: 999px;
         background: #f0b45c; margin-right: .5rem; }
</style>
</head>
<body><main>
  <p><span class="dot"></span>Remotif bridge is running</p>
  <h1>The web app has not been built yet.</h1>
  <p>Build it once, then reload this page. The bridge will serve the production files from <code>web/dist</code>.</p>
  <pre>cd web
npm install
npm run build</pre>
  <p>Or point the bridge at an existing build with <code>--web-dir &lt;path&gt;</code>.</p>
  <p>Pairing token and URL are shown in Remotif under <strong>Settings → Phone bridge</strong> when the desktop started the bridge.</p>
</main></body>
</html>"#
        .to_string()
}
