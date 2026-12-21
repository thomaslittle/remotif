//! Shared bridge state: the selected TV, jobs, caches and the exact cleanup
//! plans waiting for confirmation.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use image::ImageEncoder;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::broadcast;
use tvadb::debloat::{Inventory, Plan};
use tvadb::health::{format_health, summarize_log};
use tvadb::{Engine, Preset, keys};

use crate::adb::{self, AdbTransport};
use crate::config::Config;
use crate::demo;
use crate::store::{BackupStore, DiskStorage, NoStorage};

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

pub fn catalog() -> Preset {
    serde_json::from_str(include_str!("../../../../schema/presets/catalog.json"))
        .expect("bundled cleanup catalog")
}

#[derive(Clone, Debug)]
pub struct BridgeError {
    pub code: &'static str,
    pub message: String,
    pub status: u16,
}

impl BridgeError {
    pub fn new(code: &'static str, message: impl Into<String>, status: u16) -> Self {
        Self {
            code,
            message: message.into(),
            status,
        }
    }

    pub fn no_tv() -> Self {
        Self::new(
            "no_tv",
            "No TV is selected. Connect and inspect your TV in Remotif, then refresh here.",
            409,
        )
    }

    pub fn tv_not_ready() -> Self {
        Self::new(
            "tv_not_ready",
            "The TV is not ready. Look at its screen, allow debugging, then refresh.",
            409,
        )
    }

    pub fn busy() -> Self {
        Self::new(
            "busy",
            "Remotif is finishing a TV task. Try again in a moment.",
            409,
        )
    }

    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new("unavailable", message, 503)
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new("bad_request", message, 400)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new("not_found", message, 404)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new("conflict", message, 409)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("internal", message, 500)
    }
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct TvInfo {
    pub id: String,
    pub name: String,
    pub state: String,
    pub connected: bool,
    pub transport: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ServerInfo {
    pub version: String,
    pub demo: bool,
    pub lan: bool,
    pub started_at: u64,
    pub uptime_s: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Capabilities {
    pub preview: bool,
    pub remote: bool,
    pub cleanup: bool,
    pub backups: bool,
    pub power: bool,
    pub mirroring: bool,
    pub preview_stream: bool,
    /// True when the verified scrcpy server is present, so live H.264 video is
    /// available; otherwise the phone gets stills or the slower JPEG stream.
    pub preview_h264: bool,
    pub designs: bool,
    pub home: bool,
    pub routines: bool,
    pub motif: bool,
    pub apps_install: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct PendingPlanInfo {
    pub id: String,
    pub changes: usize,
    pub expires_in_s: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct UndoInfo {
    pub backup_id: String,
    pub device: String,
    pub changes: usize,
    pub created_at_ms: u64,
    pub packages: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Status {
    pub api_version: u32,
    pub app: AppInfo,
    pub server: ServerInfo,
    pub tv: Option<TvInfo>,
    pub tv_error: Option<String>,
    pub capabilities: Capabilities,
    pub pending_plan: Option<PendingPlanInfo>,
    pub undo: Option<UndoInfo>,
    pub busy: bool,
    pub last_scan_ms: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Job {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub state: String,
    pub message: String,
    pub started_at: u64,
    pub finished_at: Option<u64>,
    pub result: Option<Value>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RemoteResult {
    pub ok: bool,
    pub key: String,
    pub code: String,
    pub simulated: bool,
    pub sent_at_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct PreviewFrame {
    #[serde(skip)]
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub captured_at_ms: u64,
    pub width: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct AppsResponse {
    pub apps: Vec<String>,
    pub count: usize,
    pub captured_at_ms: u64,
}

#[derive(Clone, Debug, Serialize, serde::Deserialize)]
pub struct HealthMetric {
    pub label: String,
    pub value: String,
    pub fraction: Option<f32>,
}

#[derive(Clone, Debug, Serialize, serde::Deserialize)]
pub struct LogSummary {
    pub lines: u64,
    pub anr: u64,
    pub low_memory: u64,
}

#[derive(Clone, Debug, Serialize, serde::Deserialize)]
pub struct HealthResponse {
    pub metrics: Vec<HealthMetric>,
    pub log: Option<LogSummary>,
    pub captured_at_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct CleanupApp {
    pub package: String,
    pub name: String,
    pub risk: String,
    pub category: String,
    pub state: Option<String>,
    pub enabled: Option<u8>,
    pub eligible: bool,
    pub blocked: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CleanupResponse {
    pub apps: Vec<CleanupApp>,
    pub eligible: usize,
    pub installed: usize,
    pub scanned_at_ms: u64,
    pub demo: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlanChange {
    pub package: String,
    pub name: String,
    pub risk: String,
    pub category: String,
    pub before: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct CleanupPlanResponse {
    pub plan_id: String,
    pub changes: Vec<PlanChange>,
    pub count: usize,
    pub expires_in_s: u64,
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct BackupItem {
    pub id: String,
    pub created_at_ms: u64,
    pub changes: usize,
    pub packages: Vec<String>,
    pub device: String,
    pub available: bool,
    pub demo: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct BackupsResponse {
    pub items: Vec<BackupItem>,
    pub latest_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PairInfo {
    pub base_url: String,
    pub pair_url: String,
    pub token: String,
    pub lan: bool,
    pub expires: &'static str,
}

pub struct PendingPlan {
    pub id: String,
    pub plan: Plan,
    pub created_at_ms: u64,
    pub expires_at: Instant,
}

/// One reviewed live change waiting for the phone's explicit confirmation.
pub struct PendingChange<T> {
    pub id: String,
    pub plan: T,
    pub created_at_ms: u64,
    pub expires_at: Instant,
}

#[derive(Clone)]
pub struct Cache<T> {
    pub at: Instant,
    pub value: T,
}

pub struct Core {
    pub tv: Option<TvInfo>,
    pub tv_error: Option<String>,
    pub last_scan: Option<Instant>,
    pub last_scan_ms: Option<u64>,
    pub jobs: BTreeMap<String, Job>,
    pub pending: Option<PendingPlan>,
    pub inventory: Option<Cache<Inventory>>,
    pub apps: Option<Cache<Vec<String>>>,
    pub health: Option<Cache<HealthResponse>>,
    pub preview: Option<Cache<PreviewFrame>>,
    pub undo: Option<UndoInfo>,
    pub designs: Option<Cache<Value>>,
    pub home: Option<Cache<Value>>,
    pub routines: Option<Cache<Value>>,
    pub pending_design: Option<PendingChange<remotif_live::design::Plan>>,
    pub pending_home: Option<PendingChange<remotif_live::home::Plan>>,
    pub pending_routine: Option<PendingChange<remotif_live::routines::Plan>>,
    pub demo_disabled: BTreeSet<String>,
}

impl Default for Core {
    fn default() -> Self {
        Self {
            tv: None,
            tv_error: None,
            last_scan: None,
            last_scan_ms: None,
            jobs: BTreeMap::new(),
            pending: None,
            inventory: None,
            apps: None,
            health: None,
            preview: None,
            undo: None,
            designs: None,
            home: None,
            routines: None,
            pending_design: None,
            pending_home: None,
            pending_routine: None,
            demo_disabled: BTreeSet::new(),
        }
    }
}

pub struct AppState {
    pub config: Config,
    pub catalog: Preset,
    pub core: Mutex<Core>,
    /// Serializes platform-tools work so a preview cannot fight a cleanup.
    pub adb_lock: Mutex<()>,
    pub events: broadcast::Sender<Value>,
    /// Helper process and Motif thread state. Never held while rendering a response.
    pub kit: Mutex<Option<crate::motif::KitWorker>>,
    pub motif: Mutex<crate::motif::MotifState>,
    /// One shared H.264-to-JPEG capture for every live preview socket (fallback path).
    pub stream: crate::stream::Hub,
    /// One shared scrcpy H.264 capture for every live preview socket (primary path).
    pub preview: crate::h264::Hub,
    pub started: Instant,
    pub started_at_ms: u64,
    pub bound_port: AtomicU16,
}

impl AppState {
    pub fn new(config: Config) -> Arc<Self> {
        let (events, _) = broadcast::channel(96);
        let data_dir = config.data_dir.clone();
        let core = Core {
            undo: BackupStore::new(&config.data_dir).latest().map(undo_info),
            ..Core::default()
        };
        let bound_port = config.port;
        Arc::new(Self {
            config,
            catalog: catalog(),
            core: Mutex::new(core),
            adb_lock: Mutex::new(()),
            events,
            kit: Mutex::new(None),
            motif: Mutex::new(crate::motif::MotifState::new(&data_dir)),
            stream: crate::stream::Hub::default(),
            preview: crate::h264::Hub::default(),
            started: Instant::now(),
            started_at_ms: now_ms(),
            bound_port: AtomicU16::new(bound_port),
        })
    }

    pub fn store(&self) -> BackupStore {
        BackupStore::new(&self.config.data_dir)
    }

    pub fn set_bound_port(&self, port: u16) {
        self.bound_port.store(port, Ordering::Relaxed);
    }

    pub fn bound_port(&self) -> u16 {
        self.bound_port.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> Status {
        let core = self.core.lock().unwrap();
        let now = Instant::now();
        let pending = core
            .pending
            .as_ref()
            .filter(|pending| pending.expires_at > now)
            .map(|pending| PendingPlanInfo {
                id: pending.id.clone(),
                changes: pending.plan.changes.len(),
                expires_in_s: pending.expires_at.saturating_duration_since(now).as_secs(),
            });
        let undo = core.undo.clone().filter(|undo| {
            core.tv
                .as_ref()
                .is_some_and(|tv| tv.connected && undo.device == tv.id)
        });
        let busy = core.jobs.values().any(|job| job.state == "running");
        Status {
            api_version: 1,
            app: AppInfo {
                name: "Remotif".into(),
                version: env!("CARGO_PKG_VERSION").into(),
            },
            server: ServerInfo {
                version: env!("CARGO_PKG_VERSION").into(),
                demo: self.config.demo,
                lan: true,
                started_at: self.started_at_ms,
                uptime_s: self.started.elapsed().as_secs(),
            },
            tv: core.tv.clone(),
            tv_error: core.tv_error.clone(),
            capabilities: Capabilities {
                preview: true,
                remote: true,
                cleanup: true,
                backups: true,
                power: true,
                mirroring: false,
                preview_stream: true,
                preview_h264: self.h264_availability().is_none(),
                designs: !self.config.demo,
                home: !self.config.demo,
                routines: !self.config.demo,
                motif: true,
                apps_install: false,
            },
            pending_plan: pending,
            undo,
            busy,
            last_scan_ms: core.last_scan_ms,
        }
    }

    pub fn require_tv(&self) -> Result<TvInfo, BridgeError> {
        let core = self.core.lock().unwrap();
        match core.tv.clone() {
            Some(tv) if tv.connected => Ok(tv),
            Some(_) => Err(BridgeError::tv_not_ready()),
            None => Err(BridgeError::no_tv()),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.core
            .lock()
            .unwrap()
            .jobs
            .values()
            .any(|job| job.state == "running")
    }

    pub fn broadcast_status(&self) {
        let _ = self
            .events
            .send(json!({"type": "status", "status": self.status()}));
    }

    pub fn broadcast_job(&self, id: &str) {
        let job = self.core.lock().unwrap().jobs.get(id).cloned();
        if let Some(job) = job {
            let _ = self.events.send(json!({"type": "job", "job": job}));
        }
    }

    pub fn broadcast_remote(&self, key: &str) {
        let _ = self
            .events
            .send(json!({"type": "remote", "key": key, "at_ms": now_ms()}));
    }

    pub fn start_job<F>(self: &Arc<Self>, kind: &str, label: &str, work: F) -> Job
    where
        F: FnOnce() -> Result<Value, BridgeError> + Send + 'static,
    {
        let id = format!("job_{}", now_ms());
        let job = Job {
            id: id.clone(),
            kind: kind.into(),
            label: label.into(),
            state: "running".into(),
            message: label.into(),
            started_at: now_ms(),
            finished_at: None,
            result: None,
            error: None,
        };
        {
            let mut core = self.core.lock().unwrap();
            core.jobs.insert(id.clone(), job.clone());
            // Keep only the most recent finished jobs.
            if core.jobs.len() > 24 {
                let mut drop = core
                    .jobs
                    .values()
                    .filter(|job| job.state != "running")
                    .count()
                    .saturating_sub(20);
                let ids = core
                    .jobs
                    .iter()
                    .filter(|(_, job)| job.state != "running")
                    .map(|(id, job)| (job.started_at, id.clone()))
                    .collect::<Vec<_>>();
                for (_, id) in ids {
                    if drop == 0 {
                        break;
                    }
                    core.jobs.remove(&id);
                    drop -= 1;
                }
            }
        }
        self.broadcast_job(&id);
        self.broadcast_status();

        let state = self.clone();
        let job_id = id.clone();
        tokio::spawn(async move {
            let outcome = tokio::task::spawn_blocking(work).await;
            let (result, error) = match outcome {
                Ok(Ok(value)) => (Some(value), None),
                Ok(Err(error)) => (None, Some(error.message)),
                Err(error) => (
                    None,
                    Some(format!("The TV task stopped unexpectedly: {error}")),
                ),
            };
            {
                let mut core = state.core.lock().unwrap();
                if let Some(job) = core.jobs.get_mut(&job_id) {
                    job.state = if error.is_some() { "error" } else { "done" }.into();
                    job.finished_at = Some(now_ms());
                    job.result = result;
                    job.error = error.clone();
                    job.message = match (&job.result, &job.error) {
                        (_, Some(error)) => error.clone(),
                        (Some(_), None) => "Done".into(),
                        _ => job.message.clone(),
                    };
                }
            }
            state.broadcast_job(&job_id);
            state.broadcast_status();
        });
        job
    }

    /// Discover the TV without blocking the async runtime. Scans are rate
    /// limited; a manual refresh ignores the cache.
    pub async fn refresh(self: &Arc<Self>, force: bool) {
        let due = {
            let core = self.core.lock().unwrap();
            match core.last_scan {
                None => true,
                Some(at) => {
                    let ttl = if core.tv.is_some() { 12 } else { 6 };
                    at.elapsed() > Duration::from_secs(ttl)
                }
            }
        };
        if !force && !due {
            return;
        }
        let state = self.clone();
        let _ = tokio::task::spawn_blocking(move || state.scan(force)).await;
    }

    fn scan(&self, force: bool) {
        if !force {
            let core = self.core.lock().unwrap();
            if let Some(at) = core.last_scan
                && at.elapsed() < Duration::from_secs(3)
            {
                return;
            }
        }
        let _guard = match self.adb_lock.try_lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        let (tv, error) = if let Some(tv) = self.demo_tv() {
            (Some(tv), None)
        } else {
            self.scan_real()
        };
        let changed = {
            let mut core = self.core.lock().unwrap();
            let changed = core.tv != tv || core.tv_error != error;
            core.tv = tv;
            core.tv_error = error;
            core.last_scan = Some(Instant::now());
            core.last_scan_ms = Some(now_ms());
            changed
        };
        if changed {
            self.broadcast_status();
        }
    }

    fn demo_tv(&self) -> Option<TvInfo> {
        self.config.demo.then(demo::tv)
    }

    fn scan_real(&self) -> (Option<TvInfo>, Option<String>) {
        let executable = self.config.adb_executable();
        if !executable.is_file() {
            return (
                None,
                Some(
                    "TV connection tools are missing. Restore the complete app package. For a source or standalone bridge build, stage platform-tools or pass --adb."
                        .into(),
                ),
            );
        }
        let mut engine = Engine::new(AdbTransport::new(executable), NoStorage, String::new());
        let devices = match engine.discover() {
            Ok(devices) => devices,
            Err(error) => return (None, Some(error)),
        };
        let chosen = match &self.config.device {
            Some(wanted) => match devices.iter().find(|device| &device.id == wanted) {
                Some(device) => Some(device),
                None => {
                    return (
                        None,
                        Some(format!(
                            "The selected TV ({wanted}) is not connected. Reconnect it in Remotif, then refresh here."
                        )),
                    );
                }
            },
            None => {
                let ready = devices
                    .iter()
                    .filter(|device| device.state == "device")
                    .collect::<Vec<_>>();
                match (ready.len(), devices.len()) {
                    // Exactly one usable TV: the normal case.
                    (1, _) => Some(ready[0]),
                    // One device in any state, such as waiting for Allow.
                    (0, 1) => Some(&devices[0]),
                    (0, 0) => None,
                    _ => {
                        return (
                            None,
                            Some(
                                "More than one TV is connected. Start the bridge with --device <id> to choose one."
                                    .into(),
                            ),
                        );
                    }
                }
            }
        };
        match chosen {
            Some(device) => {
                let connected = device.state == "device";
                (
                    Some(TvInfo {
                        id: device.id.clone(),
                        name: if device.name.is_empty() || device.name == "Your TV" {
                            format!("TV at {}", device.id)
                        } else {
                            device.name.clone()
                        },
                        state: device.state.clone(),
                        connected,
                        transport: "adb".into(),
                    }),
                    (!connected).then(|| {
                        "The TV is connected but not ready. Look at its screen, allow debugging, then refresh."
                            .into()
                    }),
                )
            }
            None => (None, None),
        }
    }

    fn lock_adb_short(&self) -> Result<std::sync::MutexGuard<'_, ()>, BridgeError> {
        let start = Instant::now();
        loop {
            match self.adb_lock.try_lock() {
                Ok(guard) => return Ok(guard),
                Err(_) if start.elapsed() < Duration::from_millis(1600) => {
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(_) => return Err(BridgeError::busy()),
            }
        }
    }

    pub fn send_key_blocking(&self, key: &str) -> Result<RemoteResult, BridgeError> {
        let code = keys::bridge_keycode(key).map_err(BridgeError::bad_request)?;
        let tv = self.require_tv()?;
        let simulated = tv.transport == "demo";
        if !simulated {
            if self.is_busy() {
                return Err(BridgeError::busy());
            }
            let _guard = self.lock_adb_short()?;
            let mut transport = AdbTransport::new(self.config.adb_executable());
            adb::shell_bytes(
                &mut transport,
                &tv.id,
                &["shell", "input", "keyevent", code],
            )
            .map_err(BridgeError::unavailable)?;
        }
        self.broadcast_remote(key);
        Ok(RemoteResult {
            ok: true,
            key: key.into(),
            code: code.into(),
            simulated,
            sent_at_ms: now_ms(),
        })
    }

    pub fn preview_blocking(&self, width: u32) -> Result<PreviewFrame, BridgeError> {
        self.preview_frame_blocking(width, true)
    }

    /// A fresh frame for the stream endpoint: the short polling cache is skipped so the socket
    /// is not capped at roughly one frame per second.
    pub fn preview_stream_blocking(&self, width: u32) -> Result<PreviewFrame, BridgeError> {
        self.preview_frame_blocking(width, false)
    }

    fn preview_frame_blocking(
        &self,
        width: u32,
        use_cache: bool,
    ) -> Result<PreviewFrame, BridgeError> {
        let width = width.clamp(320, 1440);
        {
            let core = self.core.lock().unwrap();
            if use_cache
                && let Some(cache) = &core.preview
                && cache.at.elapsed() < Duration::from_millis(700)
                && cache.value.width >= width
            {
                return Ok(cache.value.clone());
            }
        }
        if self.config.demo {
            let cached = {
                let core = self.core.lock().unwrap();
                core.preview.as_ref().map(|cache| cache.value.clone())
            };
            if let Some(frame) = cached {
                return Ok(frame);
            }
            let bytes = demo::preview_jpeg().map_err(BridgeError::internal)?;
            let frame = PreviewFrame {
                bytes,
                content_type: "image/jpeg".into(),
                captured_at_ms: now_ms(),
                width: 960,
            };
            let mut core = self.core.lock().unwrap();
            core.preview = Some(Cache {
                at: Instant::now(),
                value: frame.clone(),
            });
            return Ok(frame);
        }
        let tv = self.require_tv()?;
        let guard = match self.adb_lock.try_lock() {
            Ok(guard) => Some(guard),
            Err(_) => None,
        };
        if guard.is_none() {
            let core = self.core.lock().unwrap();
            if let Some(cache) = &core.preview {
                return Ok(cache.value.clone());
            }
            return Err(BridgeError::busy());
        }
        let _guard = guard;
        let mut transport = AdbTransport::new(self.config.adb_executable());
        let decoded = if use_cache {
            let png = tvadb::preview::capture_png(&mut transport, &tv.id)
                .map_err(BridgeError::unavailable)?;
            image::load_from_memory(&png).map_err(|_| {
                BridgeError::unavailable("The TV returned an image Remotif could not decode.")
            })?
        } else {
            let (width, height, rgba) = tvadb::preview::capture_raw(&mut transport, &tv.id)
                .map_err(BridgeError::unavailable)?;
            let raw = image::RgbaImage::from_raw(width, height, rgba).ok_or_else(|| {
                BridgeError::unavailable("The TV returned an image Remotif could not decode.")
            })?;
            image::DynamicImage::ImageRgba8(raw)
        };
        let original_width = decoded.width().max(1);
        let target_width = width.min(original_width);
        let target_height =
            (decoded.height() as u64 * target_width as u64 / original_width as u64).max(1) as u32;
        let resized = if target_width < original_width {
            decoded.resize(
                target_width,
                target_height,
                image::imageops::FilterType::Triangle,
            )
        } else {
            decoded
        };
        let rgb = resized.to_rgb8();
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 82)
            .write_image(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|_| BridgeError::internal("The preview could not be encoded."))?;
        let frame = PreviewFrame {
            bytes,
            content_type: "image/jpeg".into(),
            captured_at_ms: now_ms(),
            width: rgb.width(),
        };
        let mut core = self.core.lock().unwrap();
        core.preview = Some(Cache {
            at: Instant::now(),
            value: frame.clone(),
        });
        Ok(frame)
    }

    pub fn apps_blocking(&self) -> Result<AppsResponse, BridgeError> {
        {
            let core = self.core.lock().unwrap();
            if let Some(cache) = &core.apps
                && cache.at.elapsed() < Duration::from_secs(45)
            {
                return Ok(AppsResponse {
                    apps: cache.value.clone(),
                    count: cache.value.len(),
                    captured_at_ms: now_ms(),
                });
            }
        }
        let tv = self.require_tv()?;
        let apps = if tv.transport == "demo" {
            demo::DEMO_APPS.iter().map(|id| (*id).to_string()).collect()
        } else {
            let _guard = self.adb_lock.lock().unwrap();
            let mut transport = AdbTransport::new(self.config.adb_executable());
            let output = adb::shell_text(
                &mut transport,
                &tv.id,
                &["shell", "pm", "list", "packages", "-3", "--user", "0"],
            )
            .map_err(BridgeError::unavailable)?;
            let mut apps = output
                .lines()
                .filter_map(|line| line.trim().strip_prefix("package:"))
                .filter(|package| {
                    !package.is_empty()
                        && package.len() <= 200
                        && package
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || b"._".contains(&byte))
                })
                .map(str::to_string)
                .collect::<Vec<_>>();
            apps.sort();
            apps
        };
        let mut core = self.core.lock().unwrap();
        core.apps = Some(Cache {
            at: Instant::now(),
            value: apps.clone(),
        });
        Ok(AppsResponse {
            count: apps.len(),
            apps,
            captured_at_ms: now_ms(),
        })
    }

    pub fn health_blocking(&self) -> Result<HealthResponse, BridgeError> {
        {
            let core = self.core.lock().unwrap();
            if let Some(cache) = &core.health
                && cache.at.elapsed() < Duration::from_secs(30)
            {
                return Ok(cache.value.clone());
            }
        }
        let tv = self.require_tv()?;
        let response = if tv.transport == "demo" {
            demo::health()
        } else {
            let _guard = self.adb_lock.lock().unwrap();
            let mut transport = AdbTransport::new(self.config.adb_executable());
            let script = "df /data; echo ---; cat /proc/meminfo; echo ---; ip route; echo ---; dumpsys thermalservice; echo done";
            let dump = adb::shell_text(&mut transport, &tv.id, &["shell", script])
                .map_err(BridgeError::unavailable)?;
            let formatted = format_health(&dump);
            let metrics = formatted
                .lines()
                .filter_map(|line| {
                    let mut parts = line.split('|');
                    let label = parts.next()?.to_string();
                    let value = parts.next()?.to_string();
                    let fraction = parts
                        .next()
                        .and_then(|value| value.trim().parse::<f32>().ok());
                    Some(HealthMetric {
                        label,
                        value,
                        fraction,
                    })
                })
                .collect::<Vec<_>>();
            let log = adb::shell_text(
                &mut transport,
                &tv.id,
                &["shell", "logcat", "-d", "-t", "40"],
            )
            .ok()
            .map(|text| {
                let (lines, anr, low_memory) = parse_log_summary(&summarize_log(&text));
                LogSummary {
                    lines,
                    anr,
                    low_memory,
                }
            });
            serde_json::to_value(HealthResponse {
                metrics,
                log,
                captured_at_ms: now_ms(),
            })
            .map_err(|error| BridgeError::internal(error.to_string()))?
        };
        let response: HealthResponse = serde_json::from_value(response)
            .map_err(|error| BridgeError::internal(error.to_string()))?;
        let mut core = self.core.lock().unwrap();
        core.health = Some(Cache {
            at: Instant::now(),
            value: response.clone(),
        });
        Ok(response)
    }

    pub fn inventory_blocking(&self, refresh: bool) -> Result<CleanupResponse, BridgeError> {
        let inventory = self.inventory_raw_blocking(refresh)?;
        let demo = self.config.demo;
        let apps = inventory
            .apps
            .iter()
            .map(|app| {
                let eligible = app.blocked.is_none()
                    && app
                        .state
                        .as_ref()
                        .is_some_and(|state| state.installed && state.enabled <= 1);
                CleanupApp {
                    package: app.package.clone(),
                    name: app.name.clone(),
                    risk: app.risk.clone(),
                    category: app.category.clone(),
                    state: app.state.as_ref().map(|state| state.label().to_string()),
                    enabled: app.state.as_ref().map(|state| state.enabled),
                    eligible,
                    blocked: app
                        .blocked
                        .as_ref()
                        .map(|reason| reason.explanation().to_string()),
                }
            })
            .collect::<Vec<_>>();
        Ok(CleanupResponse {
            eligible: apps.iter().filter(|app| app.eligible).count(),
            installed: inventory
                .apps
                .iter()
                .filter(|app| app.state.as_ref().is_some_and(|state| state.installed))
                .count(),
            apps,
            scanned_at_ms: now_ms(),
            demo,
        })
    }

    fn inventory_raw_blocking(&self, refresh: bool) -> Result<Inventory, BridgeError> {
        if !refresh {
            let core = self.core.lock().unwrap();
            if let Some(cache) = &core.inventory
                && cache.at.elapsed() < Duration::from_secs(120)
            {
                return Ok(cache.value.clone());
            }
        }
        let tv = self.require_tv()?;
        let inventory = if tv.transport == "demo" {
            let disabled = self.core.lock().unwrap().demo_disabled.clone();
            demo::inventory(&self.catalog, &disabled)
        } else {
            let _guard = self.adb_lock.lock().unwrap();
            Engine::new(
                AdbTransport::new(self.config.adb_executable()),
                NoStorage,
                tv.id.clone(),
            )
            .debloat_inventory(&self.catalog)
            .map_err(BridgeError::unavailable)?
        };
        let mut core = self.core.lock().unwrap();
        core.inventory = Some(Cache {
            at: Instant::now(),
            value: inventory.clone(),
        });
        Ok(inventory)
    }

    pub fn preview_plan_blocking(
        &self,
        packages: Vec<String>,
    ) -> Result<CleanupPlanResponse, BridgeError> {
        let mut unique = BTreeSet::new();
        for package in &packages {
            if !unique.insert(package.clone()) {
                return Err(BridgeError::bad_request(
                    "The same app was listed twice. Review the selection again.",
                ));
            }
        }
        if unique.is_empty() || unique.len() > 100 {
            return Err(BridgeError::bad_request(
                "Choose between 1 and 100 apps to turn off.",
            ));
        }
        let inventory = self.inventory_raw_blocking(false)?;
        let plan = inventory.plan(&unique).map_err(BridgeError::conflict)?;
        let plan_id = plan_id(&plan);
        let changes = plan
            .changes
            .iter()
            .map(|change| {
                let app = inventory
                    .apps
                    .iter()
                    .find(|app| app.package == change.package);
                PlanChange {
                    package: change.package.clone(),
                    name: app.map_or_else(|| change.package.clone(), |app| app.name.clone()),
                    risk: app.map_or_else(|| "Unknown".into(), |app| app.risk.clone()),
                    category: app.map_or_else(|| "Unknown".into(), |app| app.category.clone()),
                    before: change.before.label().into(),
                }
            })
            .collect::<Vec<_>>();
        let count = changes.len();
        {
            let mut core = self.core.lock().unwrap();
            core.pending = Some(PendingPlan {
                id: plan_id.clone(),
                plan: plan.clone(),
                created_at_ms: now_ms(),
                expires_at: Instant::now() + Duration::from_secs(300),
            });
        }
        Ok(CleanupPlanResponse {
            plan_id,
            changes,
            count,
            expires_in_s: 300,
            note: "A backup of the exact app states is saved before the first change. Undo stays available afterwards.".into(),
        })
    }

    pub fn take_plan(&self, plan_id: &str) -> Result<Plan, BridgeError> {
        let mut core = self.core.lock().unwrap();
        let pending = core.pending.take().ok_or_else(|| {
            BridgeError::conflict("That cleanup preview expired. Preview the selection again.")
        })?;
        if pending.id != plan_id {
            core.pending = Some(pending);
            return Err(BridgeError::conflict(
                "That cleanup preview does not match this TV. Preview again.",
            ));
        }
        if pending.expires_at <= Instant::now() {
            return Err(BridgeError::conflict(
                "That cleanup preview expired. Preview the selection again.",
            ));
        }
        Ok(pending.plan)
    }

    pub fn apply_plan_blocking(&self, plan: Plan, backup_id: &str) -> Result<Value, BridgeError> {
        let tv = self.require_tv()?;
        if tv.transport == "demo" {
            return self.demo_apply(plan, backup_id);
        }
        if plan.device != tv.id {
            return Err(BridgeError::conflict(
                "The TV changed since the preview. Preview the cleanup again.",
            ));
        }
        let store = self.store();
        let storage = DiskStorage::new(store.root(), backup_id);
        let mut engine = Engine::new(
            AdbTransport::new(self.config.adb_executable()),
            storage,
            tv.id.clone(),
        );
        let _guard = self.adb_lock.lock().unwrap();
        let path = engine
            .debloat_apply(&plan, &self.catalog, backup_id)
            .map_err(BridgeError::unavailable)?;
        let backup = tvadb::debloat::Backup {
            version: 1,
            id: backup_id.into(),
            plan: plan.clone(),
        };
        store.save_latest(&backup).map_err(BridgeError::internal)?;
        let info = undo_info(backup);
        self.core.lock().unwrap().undo = Some(info.clone());
        Ok(json!({
            "backup_id": info.backup_id,
            "changes": info.changes,
            "path": path,
            "packages": info.packages,
        }))
    }

    fn demo_apply(&self, plan: Plan, backup_id: &str) -> Result<Value, BridgeError> {
        let disabled_now = self.core.lock().unwrap().demo_disabled.clone();
        let inventory = demo::inventory(&self.catalog, &disabled_now);
        if inventory.identity != plan.identity || plan.device != demo::DEMO_DEVICE {
            return Err(BridgeError::conflict(
                "The demo app list changed. Preview the cleanup again.",
            ));
        }
        let backup = tvadb::debloat::Backup {
            version: 1,
            id: backup_id.into(),
            plan,
        };
        self.store()
            .save_latest(&backup)
            .map_err(BridgeError::internal)?;
        let root = self.store().root().join(backup_id);
        crate::store::durable_write(
            &root.join("debloat.json"),
            &serde_json::to_vec_pretty(&backup)
                .map_err(|error| BridgeError::internal(error.to_string()))?,
        )
        .map_err(BridgeError::internal)?;
        let mut core = self.core.lock().unwrap();
        for change in &backup.plan.changes {
            core.demo_disabled.insert(change.package.clone());
        }
        let info = undo_info(backup);
        core.undo = Some(info.clone());
        Ok(json!({
            "backup_id": info.backup_id,
            "changes": info.changes,
            "packages": info.packages,
        }))
    }

    pub fn undo_blocking(&self, backup: tvadb::debloat::Backup) -> Result<Value, BridgeError> {
        let tv = self.require_tv()?;
        if backup.plan.device != tv.id {
            return Err(BridgeError::conflict(
                "That backup belongs to a different TV. Nothing was changed.",
            ));
        }
        if tv.transport == "demo" {
            let mut core = self.core.lock().unwrap();
            for change in &backup.plan.changes {
                core.demo_disabled.remove(&change.package);
            }
            core.undo = None;
            core.inventory = None;
            self.store().clear_latest();
            return Ok(json!({"restored": backup.plan.changes.len()}));
        }
        let store = self.store();
        let storage = DiskStorage::new(store.root(), &backup.id);
        let mut engine = Engine::new(
            AdbTransport::new(self.config.adb_executable()),
            storage,
            tv.id.clone(),
        );
        let _guard = self.adb_lock.lock().unwrap();
        engine
            .debloat_restore(&backup, &self.catalog)
            .map_err(BridgeError::unavailable)?;
        store.clear_latest();
        {
            let mut core = self.core.lock().unwrap();
            core.undo = None;
            core.inventory = None;
        }
        Ok(json!({"restored": backup.plan.changes.len()}))
    }

    pub fn backups(&self) -> BackupsResponse {
        let core = self.core.lock().unwrap();
        let tv = core.tv.clone();
        drop(core);
        let store = self.store();
        let mut items = store
            .list()
            .into_iter()
            .filter(|stored| {
                tv.as_ref()
                    .map_or(true, |tv| stored.backup.plan.device == tv.id)
            })
            .map(|stored| {
                let device = stored.backup.plan.device.clone();
                let available = tv
                    .as_ref()
                    .is_some_and(|tv| tv.connected && device == tv.id);
                BackupItem {
                    id: stored.id,
                    created_at_ms: stored.created_at_ms,
                    changes: stored.backup.plan.changes.len(),
                    packages: stored
                        .backup
                        .plan
                        .changes
                        .iter()
                        .map(|change| change.package.clone())
                        .collect(),
                    demo: device == demo::DEMO_DEVICE,
                    device,
                    available,
                }
            })
            .collect::<Vec<_>>();
        items.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms));
        let latest_id = items.first().map(|item| item.id.clone());
        BackupsResponse { items, latest_id }
    }

    pub fn pair(&self, host: &str, port: u16) -> PairInfo {
        let base_url = format!("http://{host}:{port}");
        PairInfo {
            pair_url: format!("{base_url}/#token={}", self.config.token),
            base_url,
            token: self.config.token.clone(),
            lan: true,
            expires: "until this bridge stops",
        }
    }
}

pub fn undo_info(backup: tvadb::debloat::Backup) -> UndoInfo {
    UndoInfo {
        backup_id: backup.id,
        device: backup.plan.device.clone(),
        changes: backup.plan.changes.len(),
        created_at_ms: now_ms(),
        packages: backup
            .plan
            .changes
            .iter()
            .map(|change| change.package.clone())
            .collect(),
    }
}

fn plan_id(plan: &Plan) -> String {
    use sha2::{Digest, Sha256};
    let bytes = serde_json::to_vec(plan).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.update(now_ms().to_le_bytes());
    let digest = format!("{:x}", hasher.finalize());
    digest[..24].to_string()
}

pub fn parse_log_summary(text: &str) -> (u64, u64, u64) {
    let mut lines = 0;
    let mut anr = 0;
    let mut low = 0;
    let body = text.strip_prefix("Log|").unwrap_or(text);
    for part in body.split(',') {
        let number = part
            .split_whitespace()
            .find_map(|word| {
                word.trim_matches(|ch: char| !ch.is_ascii_digit())
                    .parse::<u64>()
                    .ok()
            })
            .unwrap_or(0);
        if part.contains("recent") {
            lines = number;
        } else if part.contains("ANR") {
            anr = number;
        } else if part.contains("low-memory") {
            low = number;
        }
    }
    (lines, anr, low)
}
