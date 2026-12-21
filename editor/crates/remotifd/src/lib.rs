//! `remotifd`: a local LAN bridge for the Remotif engine.
//!
//! It exposes a small, versioned, token-protected JSON API and the built web
//! app. It never accepts a shell command, an arbitrary ADB argument, a TV
//! address or a credential; every operation resolves to a fixed allowlisted
//! action in `tvadb`.

pub mod adb;
pub mod api;
pub mod config;
pub mod demo;
mod h264;
pub mod live;
pub mod motif;
pub mod state;
pub mod static_files;
pub mod store;
mod stream;

use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::json;

pub use config::Config;
pub use state::AppState;

pub async fn serve(config: Config) -> Result<(), String> {
    let state = AppState::new(config.clone());
    state.refresh(true).await;

    let listener = tokio::net::TcpListener::bind((config.bind, config.port))
        .await
        .map_err(|error| {
            format!(
                "The bridge could not listen on {}:{}: {error}",
                config.bind, config.port
            )
        })?;
    let address = listener
        .local_addr()
        .map_err(|error| format!("The bridge could not read its local address: {error}"))?;
    state.set_bound_port(address.port());

    let app = build_router(state.clone());

    let host = config::host_for(config.bind);
    println!("Remotif bridge {}", env!("CARGO_PKG_VERSION"));
    println!("  Web app    http://{host}:{}/", address.port());
    println!(
        "  API        http://{host}:{}/api/v1/status",
        address.port()
    );
    println!(
        "  Pair link  http://{host}:{}/#token={}",
        address.port(),
        config.token
    );
    println!("  Token      {}", config.token);
    if config.demo {
        println!("  Mode       demo - no TV is contacted");
    } else {
        println!("  ADB        {}", config.adb_executable().display());
    }
    println!("  Data       {}", config.data_dir.display());
    println!("  Press Ctrl+C to stop.");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|error| format!("The bridge stopped: {error}"))
}

fn build_router(state: Arc<AppState>) -> Router {
    let api = Router::new()
        .route("/status", get(api::status))
        .route("/version", get(api::version))
        .route("/pair", get(api::pair))
        .route("/tv/refresh", post(api::refresh))
        .route("/remote", post(api::remote))
        .route("/preview", get(api::preview))
        .route("/preview/stream", get(api::preview_stream))
        .route("/apps", get(api::apps))
        .route("/health", get(api::health))
        .route("/cleanup", get(api::cleanup))
        .route("/cleanup/preview", post(api::cleanup_preview))
        .route("/cleanup/apply", post(api::cleanup_apply))
        .route("/cleanup/undo", post(api::cleanup_undo))
        .route("/backups", get(api::backups))
        .route("/designs", get(api::designs))
        .route("/designs/preview", post(api::design_preview))
        .route("/designs/catalog/{id}", get(api::design_catalog_document))
        .route("/designs/apply", post(api::design_apply))
        .route("/designs/undo", post(api::design_undo))
        .route("/designs/clear", post(api::design_clear))
        .route("/home", get(api::home))
        .route("/home/preview", post(api::home_preview))
        .route("/home/apply", post(api::home_apply))
        .route("/home/undo", post(api::home_undo))
        .route("/routines", get(api::routines))
        .route("/routines/preview", post(api::routines_preview))
        .route("/routines/apply", post(api::routines_apply))
        .route("/routines/undo", post(api::routines_undo))
        .route("/motif/models", get(api::motif_models))
        .route("/motif/threads", get(api::motif_threads).post(api::motif_new_thread))
        .route("/motif/threads/{id}", get(api::motif_thread).patch(api::motif_update_thread))
        .route("/motif/threads/{id}/messages", post(api::motif_message))
        .route("/motif/threads/{id}/stop", post(api::motif_stop))
        .route("/motif/designs/edit", post(api::motif_design_edit))
        .route("/motif/designs/create", post(api::motif_design_create))
        .route("/jobs/{id}", get(api::job))
        .route("/events", get(api::events))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_token));

    Router::new()
        .nest("/api/v1", api)
        .fallback(static_files::handler)
        .with_state(state)
}

async fn require_token(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    let token = request
        .headers()
        .get("x-remotif-token")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
        .or_else(|| {
            request
                .headers()
                .get(header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.strip_prefix("Bearer "))
                .map(str::to_string)
        })
        .or_else(|| {
            request.uri().query().and_then(|query| {
                query
                    .split('&')
                    .find_map(|pair| pair.strip_prefix("token="))
                    .map(str::to_string)
            })
        });
    if token.as_deref() == Some(state.config.token.as_str()) {
        next.run(request).await
    } else {
        (
            StatusCode::UNAUTHORIZED,
            [(header::CACHE_CONTROL, "no-store")],
            axum::Json(json!({
                "error": {
                    "code": "unauthorized",
                    "message": "Pair this phone with the token shown by Remotif on the computer."
                }
            })),
        )
            .into_response()
    }
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    println!("\nRemotif bridge stopped. No TV was changed by stopping.");
}
