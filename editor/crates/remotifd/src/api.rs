//! Versioned JSON API plus the event socket.

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;

use crate::state::{AppState, BridgeError, Status, now_ms};
use crate::live::{self, DesignPreviewRequest, HomePreviewRequest, RoutinePreviewRequest, RoutineUndoRequest};

pub struct ApiError(pub BridgeError);

impl From<BridgeError> for ApiError {
    fn from(error: BridgeError) -> Self {
        Self(error)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status =
            StatusCode::from_u16(self.0.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        (
            status,
            Json(json!({"error": {"code": self.0.code, "message": self.0.message}})),
        )
            .into_response()
    }
}

pub async fn status(State(state): State<Arc<AppState>>) -> Json<Status> {
    state.refresh(false).await;
    Json(state.status())
}

pub async fn refresh(State(state): State<Arc<AppState>>) -> Json<Status> {
    state.refresh(true).await;
    Json(state.status())
}

pub async fn version() -> Json<serde_json::Value> {
    Json(json!({
        "api_version": 1,
        "app": "Remotif",
        "app_version": env!("CARGO_PKG_VERSION"),
        "server": "remotifd",
        "server_version": env!("CARGO_PKG_VERSION"),
    }))
}

pub async fn pair(State(state): State<Arc<AppState>>) -> Json<crate::state::PairInfo> {
    let port = state.bound_port();
    let host = crate::config::host_for(state.config.bind);
    Json(state.pair(&host, port))
}

#[derive(Deserialize)]
pub struct RemoteRequest {
    pub key: String,
}

pub async fn remote(
    State(state): State<Arc<AppState>>,
    Json(body): Json<RemoteRequest>,
) -> Result<Json<crate::state::RemoteResult>, ApiError> {
    if body.key.len() > 32 {
        return Err(BridgeError::bad_request("Unknown remote key.").into());
    }
    let work = state.clone();
    let key = body.key;
    let result = tokio::task::spawn_blocking(move || work.send_key_blocking(&key))
        .await
        .map_err(|error| BridgeError::internal(error.to_string()))??;
    Ok(Json(result))
}

#[derive(Deserialize)]
pub struct PreviewQuery {
    pub w: Option<u32>,
}

pub async fn preview(
    State(state): State<Arc<AppState>>,
    Query(query): Query<PreviewQuery>,
) -> Result<Response, ApiError> {
    let width = query.w.unwrap_or(960);
    let work = state.clone();
    let frame = tokio::task::spawn_blocking(move || work.preview_blocking(width))
        .await
        .map_err(|error| BridgeError::internal(error.to_string()))??;
    let demo = state.config.demo;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, frame.content_type)
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-remotif-captured", frame.captured_at_ms.to_string())
        .header("x-remotif-demo", demo.to_string())
        .body(axum::body::Body::from(frame.bytes))
        .map_err(|error| BridgeError::internal(error.to_string()).into())
}

pub async fn apps(
    State(state): State<Arc<AppState>>,
) -> Result<Json<crate::state::AppsResponse>, ApiError> {
    let work = state.clone();
    let response = tokio::task::spawn_blocking(move || work.apps_blocking())
        .await
        .map_err(|error| BridgeError::internal(error.to_string()))??;
    Ok(Json(response))
}

pub async fn health(
    State(state): State<Arc<AppState>>,
) -> Result<Json<crate::state::HealthResponse>, ApiError> {
    let work = state.clone();
    let response = tokio::task::spawn_blocking(move || work.health_blocking())
        .await
        .map_err(|error| BridgeError::internal(error.to_string()))??;
    Ok(Json(response))
}

#[derive(Deserialize)]
pub struct CleanupQuery {
    #[serde(default)]
    pub refresh: bool,
}

pub async fn cleanup(
    State(state): State<Arc<AppState>>,
    Query(query): Query<CleanupQuery>,
) -> Result<Json<crate::state::CleanupResponse>, ApiError> {
    let work = state.clone();
    let response = tokio::task::spawn_blocking(move || work.inventory_blocking(query.refresh))
        .await
        .map_err(|error| BridgeError::internal(error.to_string()))??;
    Ok(Json(response))
}

#[derive(Deserialize)]
pub struct PreviewPlanRequest {
    pub packages: Vec<String>,
}

pub async fn cleanup_preview(
    State(state): State<Arc<AppState>>,
    Json(body): Json<PreviewPlanRequest>,
) -> Result<Json<crate::state::CleanupPlanResponse>, ApiError> {
    let work = state.clone();
    let response = tokio::task::spawn_blocking(move || work.preview_plan_blocking(body.packages))
        .await
        .map_err(|error| BridgeError::internal(error.to_string()))??;
    Ok(Json(response))
}

#[derive(Deserialize)]
pub struct ApplyPlanRequest {
    pub plan_id: String,
}

pub async fn cleanup_apply(
    State(state): State<Arc<AppState>>,
    Json(body): Json<ApplyPlanRequest>,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    if state.is_busy() {
        return Err(BridgeError::busy().into());
    }
    let plan = state.take_plan(&body.plan_id)?;
    let count = plan.changes.len();
    let backup_id = format!("cleanup.{}", now_ms());
    let work = state.clone();
    let job = state.start_job(
        "cleanup_apply",
        &format!("Turning off {count} selected apps"),
        move || work.apply_plan_blocking(plan, &backup_id),
    );
    Ok((StatusCode::ACCEPTED, Json(job)))
}

#[derive(Deserialize)]
pub struct UndoRequest {
    #[serde(default)]
    pub backup_id: Option<String>,
}

pub async fn cleanup_undo(
    State(state): State<Arc<AppState>>,
    Json(body): Json<UndoRequest>,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    if state.is_busy() {
        return Err(BridgeError::busy().into());
    }
    let tv = state.require_tv()?;
    let store = state.store();
    let backup = match &body.backup_id {
        Some(id) => store.load(id),
        None => store
            .list()
            .into_iter()
            .find(|stored| stored.backup.plan.device == tv.id)
            .map(|stored| stored.backup),
    }
    .ok_or_else(|| {
        BridgeError::not_found("No saved cleanup backup is available on this computer.")
    })?;
    if backup.plan.device != tv.id {
        return Err(BridgeError::conflict(
            "That backup belongs to a different TV. Nothing was changed.",
        )
        .into());
    }
    let count = backup.plan.changes.len();
    let work = state.clone();
    let job = state.start_job(
        "cleanup_undo",
        &format!("Restoring {count} original app states"),
        move || work.undo_blocking(backup),
    );
    Ok((StatusCode::ACCEPTED, Json(job)))
}

pub async fn backups(State(state): State<Arc<AppState>>) -> Json<crate::state::BackupsResponse> {
    Json(state.backups())
}

// ---- Designs -------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct RefreshQuery {
    #[serde(default)]
    pub refresh: bool,
}

pub async fn designs(
    State(state): State<Arc<AppState>>,
    Query(query): Query<RefreshQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let work = state.clone();
    let value = tokio::task::spawn_blocking(move || work.designs_blocking(query.refresh))
        .await
        .map_err(|error| BridgeError::internal(error.to_string()))??;
    Ok(Json(value))
}

pub async fn design_preview(
    State(state): State<Arc<AppState>>,
    Json(body): Json<DesignPreviewRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let work = state.clone();
    let value = tokio::task::spawn_blocking(move || {
        work.design_preview_blocking(body.design_id, body.document)
    })
    .await
    .map_err(|error| BridgeError::internal(error.to_string()))??;
    Ok(Json(value))
}

pub async fn design_catalog_document(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let work = state.clone();
    let value = tokio::task::spawn_blocking(move || work.design_document_blocking(&id))
        .await
        .map_err(|error| BridgeError::internal(error.to_string()))??;
    Ok(Json(value))
}

pub async fn design_apply(
    State(state): State<Arc<AppState>>,
    Json(body): Json<ApplyPlanRequest>,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    if state.is_busy() {
        return Err(BridgeError::busy().into());
    }
    let plan = state.take_design_plan(&body.plan_id)?;
    let name = plan.meta.as_ref().and_then(|meta| meta["name"].as_str())
        .unwrap_or("design")
        .to_string();
    let work = state.clone();
    let job = state.start_job(
        "design_apply",
        &format!("Applying {name}"),
        move || work.execute_design_blocking(plan),
    );
    Ok((StatusCode::ACCEPTED, Json(job)))
}

pub async fn design_undo(
    State(state): State<Arc<AppState>>,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    direct_design_job(state, "design_undo", "Restoring the previous design",
        remotif_live::design::Change::Undo)
}

pub async fn design_clear(
    State(state): State<Arc<AppState>>,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    direct_design_job(state, "design_clear", "Returning to the classic Home",
        remotif_live::design::Change::Clear)
}

fn direct_design_job(
    state: Arc<AppState>,
    kind: &str,
    label: &str,
    change: remotif_live::design::Change,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    if state.is_busy() {
        return Err(BridgeError::busy().into());
    }
    let work = state.clone();
    let job = state.start_job(kind, label, move || {
        work.design_direct_blocking(change)
    });
    Ok((StatusCode::ACCEPTED, Json(job)))
}

// ---- Live Home -----------------------------------------------------------------------

pub async fn home(
    State(state): State<Arc<AppState>>,
    Query(query): Query<RefreshQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let work = state.clone();
    let value = tokio::task::spawn_blocking(move || work.home_blocking(query.refresh))
        .await
        .map_err(|error| BridgeError::internal(error.to_string()))??;
    Ok(Json(value))
}

pub async fn home_preview(
    State(state): State<Arc<AppState>>,
    Json(body): Json<HomePreviewRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let work = state.clone();
    let value =
        tokio::task::spawn_blocking(move || work.home_preview_blocking(body.layout))
            .await
            .map_err(|error| BridgeError::internal(error.to_string()))??;
    Ok(Json(value))
}

pub async fn home_apply(
    State(state): State<Arc<AppState>>,
    Json(body): Json<ApplyPlanRequest>,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    if state.is_busy() {
        return Err(BridgeError::busy().into());
    }
    let plan = state.take_home_plan(&body.plan_id)?;
    let work = state.clone();
    let job = state.start_job("home_apply", "Applying the Home layout", move || {
        work.execute_home_blocking(plan)
    });
    Ok((StatusCode::ACCEPTED, Json(job)))
}

pub async fn home_undo(
    State(state): State<Arc<AppState>>,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    if state.is_busy() {
        return Err(BridgeError::busy().into());
    }
    let work = state.clone();
    let job = state.start_job("home_undo", "Restoring the saved Home layout", move || {
        work.home_undo_blocking()
    });
    Ok((StatusCode::ACCEPTED, Json(job)))
}

// ---- Routines ------------------------------------------------------------------------

pub async fn routines(
    State(state): State<Arc<AppState>>,
    Query(query): Query<RefreshQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let work = state.clone();
    let value = tokio::task::spawn_blocking(move || work.routines_blocking(query.refresh))
        .await
        .map_err(|error| BridgeError::internal(error.to_string()))??;
    Ok(Json(value))
}

pub async fn routines_preview(
    State(state): State<Arc<AppState>>,
    Json(body): Json<RoutinePreviewRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let work = state.clone();
    let value = tokio::task::spawn_blocking(move || {
        work.routine_preview_blocking(body.animation_scale, body.screensaver_enabled)
    })
    .await
    .map_err(|error| BridgeError::internal(error.to_string()))??;
    Ok(Json(value))
}

pub async fn routines_apply(
    State(state): State<Arc<AppState>>,
    Json(body): Json<ApplyPlanRequest>,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    if state.is_busy() {
        return Err(BridgeError::busy().into());
    }
    let plan = state.take_routine_plan(&body.plan_id)?;
    let work = state.clone();
    let job = state.start_job("routine_apply", "Applying the display routine", move || {
        work.execute_routine_blocking(plan)
    });
    Ok((StatusCode::ACCEPTED, Json(job)))
}

pub async fn routines_undo(
    State(state): State<Arc<AppState>>,
    Json(body): Json<RoutineUndoRequest>,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    if state.is_busy() {
        return Err(BridgeError::busy().into());
    }
    let kind = live::undo_kind(&body.kind)?;
    let work = state.clone();
    let job = state.start_job("routine_undo", "Restoring the saved display setting", move || {
        work.routine_undo_blocking(kind)
    });
    Ok((StatusCode::ACCEPTED, Json(job)))
}

// ---- Motif ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct MotifModelsQuery {
    #[serde(default)]
    pub paid: bool,
    #[serde(default)]
    pub refresh: bool,
}

pub async fn motif_models(
    State(state): State<Arc<AppState>>,
    Query(query): Query<MotifModelsQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let work = state.clone();
    let value = tokio::task::spawn_blocking(move || {
        work.motif_public_models(query.paid, query.refresh)
    })
    .await
    .map_err(|error| BridgeError::internal(error.to_string()))??;
    Ok(Json(value))
}

pub async fn motif_threads(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    Json(state.motif_threads())
}

#[derive(Deserialize)]
pub struct NewThreadRequest {
    #[serde(default)]
    pub title: Option<String>,
}

pub async fn motif_new_thread(
    State(state): State<Arc<AppState>>,
    Json(body): Json<NewThreadRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), ApiError> {
    let value = state.motif_create_thread(body.title)?;
    Ok((StatusCode::CREATED, Json(value)))
}

pub async fn motif_thread(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    Ok(Json(state.motif_thread(&id)?))
}

#[derive(Deserialize)]
pub struct UpdateThreadRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub settled: Option<bool>,
}

pub async fn motif_update_thread(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<UpdateThreadRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    Ok(Json(state.motif_update_thread(&id, body.title, body.settled)?))
}

#[derive(Deserialize)]
pub struct MessageRequest {
    pub text: String,
    pub model_key: String,
    #[serde(default)]
    pub allow_paid: bool,
}

pub async fn motif_message(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<MessageRequest>,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    if body.text.trim().is_empty() {
        return Err(BridgeError::bad_request("Enter a prompt before sending.").into());
    }
    if body.text.chars().count() > 16_000 {
        return Err(BridgeError::bad_request(
            "That prompt is too long. Keep it under 16,000 characters.",
        )
        .into());
    }
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    // Remember the model label for the stored user message when it is in the current catalog.
    let model_ref = {
        let mut motif = state.motif.lock().unwrap();
        if motif.busy.is_some() {
            return Err(BridgeError::busy().into());
        }
        if motif.threads.get(&id).is_none() {
            return Err(BridgeError::not_found("That conversation no longer exists.").into());
        }
        // Reserve the single turn slot before any further work so two fast taps cannot both run.
        motif.busy = Some(crate::motif::BusyTurn {
            thread_id: id.clone(),
            cancel: cancel.clone(),
            started_ms: now_ms(),
        });
        motif.last_error = None;
        motif.models.as_ref().and_then(|cache| {
            cache
                .value
                .catalog
                .models
                .iter()
                .find(|model| model.key() == body.model_key)
                .map(|model| (model.key(), model.name.clone(), model.provider.clone()))
        })
    };
    if let Err(error) = state.motif_store_user_message(&id, &body.text, model_ref) {
        state.motif.lock().unwrap().busy = None;
        return Err(error.into());
    }
    state.broadcast_motif_status(&id, "Thinking…", false);
    let work = state.clone();
    let thread = id.clone();
    let text = body.text.clone();
    let model_key = body.model_key.clone();
    let job = state.start_job("motif_turn", "Motif is replying", move || {
        let result = work.motif_turn_blocking(
            &thread,
            text,
            model_key,
            body.allow_paid,
            cancel,
        );
        {
            let mut motif = work.motif.lock().unwrap();
            motif.busy = None;
            if let Err(error) = &result {
                motif.last_error = Some(error.message.clone());
                drop(motif);
                work.broadcast_motif_status(&thread, &error.message, true);
            }
        }
        result
    });
    Ok((StatusCode::ACCEPTED, Json(job)))
}

pub async fn motif_stop(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    Ok(Json(state.motif_stop(&id)?))
}

#[derive(Deserialize)]
pub struct MotifDesignRequest {
    pub text: String,
    pub model_key: String,
    #[serde(default)]
    pub allow_paid: bool,
}

/// `POST /motif/designs/edit`: patch the active document, preserving everything not asked for.
pub async fn motif_design_edit(
    State(state): State<Arc<AppState>>,
    Json(body): Json<MotifDesignRequest>,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    motif_design_job(state, crate::motif::DesignMode::Edit, body)
}

/// `POST /motif/designs/create`: build a complete new document for the Designs list.
pub async fn motif_design_create(
    State(state): State<Arc<AppState>>,
    Json(body): Json<MotifDesignRequest>,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    motif_design_job(state, crate::motif::DesignMode::Create, body)
}

fn motif_design_job(
    state: Arc<AppState>,
    mode: crate::motif::DesignMode,
    body: MotifDesignRequest,
) -> Result<(StatusCode, Json<crate::state::Job>), ApiError> {
    if body.text.trim().is_empty() {
        return Err(BridgeError::bad_request("Describe the design you want first.").into());
    }
    if body.text.chars().count() > 16_000 {
        return Err(BridgeError::bad_request(
            "That prompt is too long. Keep it under 16,000 characters.",
        )
        .into());
    }
    if state.is_busy() {
        return Err(BridgeError::busy().into());
    }
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (kind, label) = match mode {
        crate::motif::DesignMode::Edit => (
            "motif_design_edit",
            "Motif is editing the active design",
        ),
        crate::motif::DesignMode::Create => (
            "motif_design_create",
            "Motif is building a new dashboard",
        ),
    };
    let work = state.clone();
    let job = state.start_job(kind, label, move || {
        work.motif_design_turn_blocking(
            mode,
            body.text,
            body.model_key,
            body.allow_paid,
            cancel,
        )
    });
    Ok((StatusCode::ACCEPTED, Json(job)))
}

// ---- Live preview stream -------------------------------------------------------------

#[derive(Deserialize)]
pub struct StreamQuery {
    pub w: Option<u32>,
    pub fps: Option<u32>,
    /// `h264` (default for the web app), `jpeg` (the original transcode path) or
    /// `auto`. Absent keeps the historical JPEG behaviour for older clients.
    pub codec: Option<String>,
}

pub async fn preview_stream(
    State(state): State<Arc<AppState>>,
    Query(query): Query<StreamQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let width = query.w.unwrap_or(720).clamp(320, 1440);
    // The JPEG transcode is capped by its own `fps=10` ffmpeg filter; the H.264 path uses
    // the ladder's frame cap instead.
    let fps = query.fps.unwrap_or(12).clamp(2, 15);
    let codec = query.codec.unwrap_or_else(|| "jpeg".into());
    if matches!(codec.as_str(), "h264" | "auto") {
        ws.on_upgrade(move |socket| h264_loop(socket, state, width))
    } else {
        ws.on_upgrade(move |socket| stream_loop(socket, state, width, fps))
    }
}

/// H.264 access units over one WebSocket.
///
/// Binary message layout (16-byte header, then Annex B):
/// `[kind u8][flags u8][reserved u16][pts u64 big-endian][length u32 big-endian][payload]`
/// with `kind` 0 = codec config (SPS/PPS), 1 = access unit, and `flags` bit 0 = key frame.
/// A decoder needs a config and a key frame before it can show anything.
///
/// If the verified scrcpy server is missing or the TV cannot start its encoder, the
/// socket says so and closes; the phone then asks for the JPEG path or stills. It is
/// never shown as live video when it is not.
async fn h264_loop(mut socket: WebSocket, state: Arc<AppState>, width: u32) {
    if let Some(reason) = state.h264_availability() {
        let message = json!({
            "type": "unavailable",
            "format": "h264",
            "reason": reason,
            "fallback": "jpeg",
        });
        let _ = socket.send(Message::Text(message.to_string().into())).await;
        return;
    }
    let level = state.h264_level();
    let quality = crate::h264::quality_of(level);
    let geometry = state.h264_geometry();
    let hello = json!({
        "type": "hello",
        "format": "h264",
        "codec": "avc1",
        "transport": "annexb",
        "media": "scrcpy-3.3.4",
        "width": geometry.map(|g| g.0).unwrap_or(quality.size),
        "height": geometry.map(|g| g.1).unwrap_or(0),
        "quality": { "size": quality.size, "bitrate": quality.bitrate, "fps": quality.fps, "level": level },
        "requested_width": width,
        "demo": state.config.demo,
        "note": "The TV encodes H.264 with the verified scrcpy server; this phone decodes it with WebCodecs. Frames are dropped, never queued, when the link is slow.",
    });
    if socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }
    let mut units = state.subscribe_h264(width);
    // A phone that joins mid-stream missed the config packet; give it the cached one
    // so it can configure its decoder before the next key frame arrives.
    if let Some(config) = state.h264_config()
        && socket
            .send(Message::Binary(encode_unit(&config).into()))
            .await
            .is_err()
    {
        state.unsubscribe_h264();
        return;
    }
    let mut ticker = tokio::time::interval(Duration::from_millis(1200));
    let mut rate = tokio::time::interval(Duration::from_secs(1));
    rate.tick().await;
    let mut sent = 0u32;
    let mut dropped = 0u32;
    let mut first = std::time::Instant::now();
    let mut warned = false;
    loop {
        tokio::select! {
            unit = units.recv() => {
                match unit {
                    Ok(unit) => {
                        let bytes = encode_unit(&unit);
                        if socket.send(Message::Binary(bytes.into())).await.is_err() {
                            break;
                        }
                        if !unit.config {
                            sent += 1;
                            first = std::time::Instant::now();
                        }
                        warned = false;
                    }
                    // A phone that cannot keep up skips ahead instead of lagging.
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(count)) => {
                        dropped += count as u32;
                        continue;
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            _ = ticker.tick() => {
                // No frames for a while: report why, without pretending it is live.
                if sent == 0 && first.elapsed() > Duration::from_secs(4) && !warned {
                    warned = true;
                    let note = state.h264_error().unwrap_or_else(|| {
                        "The TV has not sent a decodable frame yet. Its screen may be off or protected.".into()
                    });
                    let message = json!({"type": "warning", "message": note});
                    if socket.send(Message::Text(message.to_string().into())).await.is_err() {
                        break;
                    }
                }
            }
            _ = rate.tick() => {
                let message = json!({
                    "type": "rate",
                    "fps": sent as f64,
                    "dropped": dropped,
                    "level": state.h264_level(),
                });
                if socket.send(Message::Text(message.to_string().into())).await.is_err() {
                    break;
                }
                sent = 0;
                dropped = 0;
            }
            message = socket.recv() => {
                match message {
                    None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                    _ => {}
                }
            }
        }
    }
    state.unsubscribe_h264();
}

fn encode_unit(unit: &crate::h264::AccessUnit) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(16 + unit.bytes.len());
    // kind: 0 = codec config (SPS/PPS), 1 = access unit.
    bytes.push(u8::from(!unit.config));
    bytes.push(u8::from(unit.key));
    bytes.extend_from_slice(&[0, 0]);
    bytes.extend_from_slice(&unit.pts.to_be_bytes());
    bytes.extend_from_slice(&(unit.bytes.len() as u32).to_be_bytes());
    bytes.extend_from_slice(&unit.bytes);
    bytes
}


async fn stream_loop(mut socket: WebSocket, state: Arc<AppState>, width: u32, fps: u32) {
    let hello = json!({
        "type": "hello",
        "format": "jpeg",
        "width": width,
        "requested_fps": fps,
        "media": "h264-to-jpeg",
        "demo": state.config.demo,
        "note": "The bridge transcodes the TV's H.264 screenrecord stream to JPEG at up to 10 fps. If that path is unavailable it falls back to raw screencap frames.",
    });
    if socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }
    let mut frames = state.subscribe_preview();
    let mut ticker = tokio::time::interval(Duration::from_millis(1200));
    let mut rate = tokio::time::interval(Duration::from_secs(1));
    rate.tick().await;
    let mut sent = 0u32;
    let mut last_frame = std::time::Instant::now();
    let mut warned = false;
    let mut fallback_at = std::time::Instant::now();
    loop {
        tokio::select! {
            frame = frames.recv() => {
                match frame {
                    Ok(bytes) => {
                        if send_frame(&mut socket, bytes, 0).await.is_err() {
                            break;
                        }
                        sent += 1;
                        last_frame = std::time::Instant::now();
                        warned = false;
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            _ = ticker.tick() => {
                if last_frame.elapsed() > Duration::from_secs(4)
                    && fallback_at.elapsed() > Duration::from_millis(900)
                {
                    fallback_at = std::time::Instant::now();
                    let work = state.clone();
                    let frame = tokio::task::spawn_blocking(move || work.preview_stream_blocking(width)).await;
                    match frame {
                        Ok(Ok(frame)) => {
                            if send_frame(&mut socket, frame.bytes, 1).await.is_err() {
                                break;
                            }
                            sent += 1;
                            last_frame = std::time::Instant::now();
                        }
                        Ok(Err(error)) => {
                            if !warned {
                                warned = true;
                                let note = state.stream_error().unwrap_or(error.message);
                                let message = json!({"type": "warning", "message": note});
                                if socket.send(Message::Text(message.to_string().into())).await.is_err() {
                                    break;
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
            _ = rate.tick() => {
                let measured = sent as f64;
                let message = json!({"type": "rate", "fps": measured});
                if socket.send(Message::Text(message.to_string().into())).await.is_err() {
                    break;
                }
                sent = 0;
            }
            message = socket.recv() => {
                match message {
                    None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                    _ => {}
                }
            }
        }
    }
    state.unsubscribe_preview();
}

async fn send_frame(
    socket: &mut WebSocket,
    bytes: Vec<u8>,
    fallback: u8,
) -> Result<(), ()> {
    let meta = json!({
        "type": "frame",
        "at_ms": now_ms(),
        "bytes": bytes.len(),
        "fallback": fallback == 1,
    });
    socket
        .send(Message::Text(meta.to_string().into()))
        .await
        .map_err(|_| ())?;
    socket
        .send(Message::Binary(bytes.into()))
        .await
        .map_err(|_| ())
}

pub async fn job(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<crate::state::Job>, ApiError> {
    let job = state.core.lock().unwrap().jobs.get(&id).cloned();
    job.map(Json)
        .ok_or_else(|| BridgeError::not_found("That task is no longer available.").into())
}

pub async fn events(State(state): State<Arc<AppState>>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| events_loop(socket, state))
}

async fn events_loop(mut socket: WebSocket, state: Arc<AppState>) {
    let mut receiver = state.events.subscribe();
    let hello = json!({
        "type": "hello",
        "status": state.status(),
        "server_time_ms": now_ms(),
    });
    if socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }
    let mut heartbeat = tokio::time::interval(Duration::from_secs(20));
    loop {
        tokio::select! {
            event = receiver.recv() => {
                match event {
                    Ok(value) => {
                        if socket.send(Message::Text(value.to_string().into())).await.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            _ = heartbeat.tick() => {
                if socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
        }
    }
}
