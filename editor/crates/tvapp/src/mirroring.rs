//! Explicit request → durable identity snapshot → review → bound confirmation → stream.
use crate::{
    live_preview::PreviewFrame,
    mirror_decoder,
    mirror_native::{self, Cleanup, Session, SessionTransport},
    native,
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tvadb::{Engine, mirror::Plan};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Preparing,
    Review,
    Starting,
    Streaming,
    Stopping,
    Fallback,
    CleanupNeeded,
}
#[derive(Clone)]
struct Prepared {
    plan: Plan,
    journal: std::path::PathBuf,
}
pub struct State {
    pub status: Status,
    pub message: String,
    pub target: Option<String>,
    pub latest: Option<Arc<PreviewFrame>>,
    pub level: usize,
    pub frames: u64,
    pub local_interval_ms: u128,
    retry_after: Option<Instant>,
    cleanup_failures: u8,
    pub(crate) last_frame_at: Option<Instant>,
    pub(crate) stream_started_at: Option<Instant>,
    prepared: Option<Prepared>,
    pub(crate) pending: Option<Cleanup>,
    pub(crate) worker: bool,
}
impl State {
    fn cleanup_failed(&mut self, error:&str) {
        self.cleanup_failures=self.cleanup_failures.saturating_add(1);
        let delay=5u64.saturating_mul(1u64<<self.cleanup_failures.saturating_sub(1).min(4)).min(60);
        self.retry_after=Some(Instant::now()+Duration::from_secs(delay));
        self.status=Status::CleanupNeeded;
        self.message=format!("Video paused. Retrying this session's connection cleanup automatically in {delay}s. {error}");
    }

    fn reset_for_target(&mut self, target: &str) {
        // A same-TV retry preserves pixels and IDs, never touch authority.
        let same_target = self.target.as_deref() == Some(target);
        let latest = same_target.then(|| self.latest.clone()).flatten();
        let last_frame_at = same_target.then_some(self.last_frame_at).flatten();
        let frames = self.frames;
        let level = if same_target { self.level } else { 0 };
        *self = Self::default();
        self.latest = latest;
        self.last_frame_at = last_frame_at;
        self.frames = frames;
        self.level = level;
        self.target = Some(target.to_owned());
    }
    /// A reviewed but never started session leaves only its local snapshot folder.
    fn discard_prepared(&mut self) {
        if let Some(folder) = self.prepared.take().as_ref().and_then(|p| p.journal.parent().map(|f| f.to_owned())) {
            mirror_native::discard_folder(&folder);
        }
    }
    pub(crate) fn is_fresh(&self) -> bool {
        self.status == Status::Streaming && self.latest.is_some()
            && self.last_frame_at.is_some_and(|at| at.elapsed() < Duration::from_secs(2))
    }
}
impl Default for State {
    fn default() -> Self {
        Self {
            status: Status::Idle,
            message: "Waiting for live video…".into(),
            target: None,
            latest: None,
            level: 0,
            frames: 0,
            local_interval_ms: 0,
            retry_after: None,
            cleanup_failures: 0,
            last_frame_at: None,
            stream_started_at: None,
            prepared: None,
            pending: None,
            worker: false,
        }
    }
}
pub struct Mirror {
    pub shared: Arc<Mutex<State>>,
    pub(crate) cancel: Arc<AtomicBool>,
    enabled: bool,
    workers: Mutex<Vec<std::thread::JoinHandle<()>>>,
    shutting_down: AtomicBool,
    shutdown_deadline: Mutex<Option<Instant>>,
    pub(crate) active_recovery: Arc<Mutex<Option<std::path::PathBuf>>>,
    swept: Mutex<std::collections::HashSet<String>>,
}
#[derive(Debug)]
pub struct ShutdownReport {
    pub workers_complete: bool,
    pub recovery: Option<std::path::PathBuf>,
}
impl Mirror {
    pub fn new(enabled: bool) -> Self {
        Self {
            shared: Arc::new(Mutex::new(State::default())),
            cancel: Arc::new(AtomicBool::new(false)),
            enabled,
            workers: Mutex::new(Vec::new()),
            shutting_down: AtomicBool::new(false),
            shutdown_deadline: Mutex::new(None),
            active_recovery: Arc::new(Mutex::new(None)),
            swept: Mutex::new(Default::default()),
        }
    }
    pub(crate) fn spawn_worker(&self, work: impl FnOnce() + Send + 'static) {
        let mut workers = self.workers.lock().unwrap();
        for previous in std::mem::take(&mut *workers) {
            if previous.is_finished() {
                let _ = previous.join();
            } else {
                workers.push(previous);
            }
        }
        workers.push(std::thread::spawn(work));
    }
    /// Synchronous on purpose: GPUI gives asynchronous quit futures only 200ms.
    /// Quit, last-window release and disposal share the same five-second deadline.
    pub fn shutdown(&self) -> ShutdownReport {
        self.shutdown_with_timeout(Duration::from_secs(5))
    }
    pub(crate) fn shutdown_with_timeout(&self, budget: Duration) -> ShutdownReport {
        self.shutting_down.store(true, Ordering::SeqCst);
        self.cancel.store(true, Ordering::SeqCst);
        let deadline = *self
            .shutdown_deadline
            .lock()
            .unwrap()
            .get_or_insert_with(|| Instant::now() + budget);
        {
            let mut state = self.shared.lock().unwrap();
            state.latest = None;
            state.discard_prepared();
        }
        let workers_complete = loop {
            let mut workers = self.workers.lock().unwrap();
            if workers.iter().all(|worker| worker.is_finished()) {
                let mut joined = true;
                for worker in workers.drain(..) {
                    joined &= worker.join().is_ok();
                }
                break joined;
            }
            drop(workers);
            if Instant::now() >= deadline {
                break false;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let pending = self.shared.lock().unwrap().pending.clone();
        let recovery = if let Some(pending) = pending {
            // Resource acquisition and each cleanup result were durably journalled.
            // Do not add another filesystem wait beyond the shutdown worker deadline.
            Some(pending.journal)
        } else {
            self.active_recovery.lock().unwrap().clone()
        };
        if let Some(path) = &recovery {
            eprintln!(
                "Mirroring shutdown retained recovery journal: {}",
                path.display()
            );
        }
        if !workers_complete {
            eprintln!(
                "Mirroring shutdown reached its bounded worker deadline; retained recovery information."
            );
        }
        ShutdownReport {
            workers_complete,
            recovery,
        }
    }
    /// Once per TV per run, before any session: clears what an earlier run left on the TV (a
    /// crash or kill skips normal cleanup) and then that run's local session folders.
    pub fn sweep_leftovers(&self, target: &str) {
        if !self.enabled || self.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        let mut state = self.shared.lock().unwrap();
        if state.worker || state.status != Status::Idle || self.swept.lock().unwrap().contains(target) {
            return;
        }
        self.swept.lock().unwrap().insert(target.to_owned());
        state.worker = true;
        let shared = self.shared.clone();
        let target = target.to_owned();
        self.spawn_worker(move || {
            let mut transport = SessionTransport::new(Arc::new(AtomicBool::new(false)));
            transport.timeout = Duration::from_secs(3);
            match tvadb::mirror::sweep_stale(&mut transport, &target) {
                Ok(()) => {
                    let removed = mirror_native::prune_device(&target);
                    if removed > 0 {
                        eprintln!("Mirroring: removed {removed} finished or abandoned session folders");
                    }
                }
                Err(error) => eprintln!("Mirroring could not clear an earlier run's leftovers: {error}"),
            }
            shared.lock().unwrap().worker = false;
        });
    }
    pub fn status(&self) -> Status {
        self.shared.lock().unwrap().status
    }
    /// The plain-language line for the current live-view state.
    pub fn message(&self) -> String {
        self.shared.lock().unwrap().message.clone()
    }
    pub fn is_fresh(&self) -> bool {
        self.shared.lock().unwrap().is_fresh()
    }
    /// Stream readiness is independent of ADB connectivity. A quiet scrcpy
    /// feed may be healthy, but its retained picture is not safe for touch.
    pub fn picture_status(&self) -> &'static str {
        let state = self.shared.lock().unwrap();
        match state.status {
            Status::Streaming if state.is_fresh() => "Live TV · video without audio",
            Status::Streaming => "Waiting for video · showing last picture",
            Status::Fallback if state.latest.is_some() => "Reconnecting · showing last picture",
            Status::Fallback => "Video unavailable · reconnecting",
            Status::CleanupNeeded => "Video paused · retrying connection cleanup",
            Status::Stopping => "Video paused · releasing connection",
            Status::Idle => "Video paused",
            _ if state.latest.is_some() => "Reconnecting · showing last picture",
            _ => "Connecting live video…",
        }
    }
    #[cfg(any(test, feature = "headless"))]
    pub fn latest(&self) -> Option<Arc<PreviewFrame>> {
        self.shared.lock().unwrap().latest.clone()
    }
    pub fn suspends_screenshots(&self) -> bool {
        matches!(
            self.status(),
            Status::Starting | Status::Streaming | Status::Stopping
        )
    }
    pub fn follow(&self, target: Option<&str>, visible: bool) {
        let state = self.shared.lock().unwrap();
        if state.target.is_some()
            && (state.target.as_deref() != target || !visible)
            && !matches!(
                state.status,
                Status::Idle | Status::Fallback | Status::CleanupNeeded | Status::Stopping
            )
        {
            drop(state);
            self.stop();
        }
    }
    pub fn ensure_running(&self, target: &str) {
        match self.status() {
            Status::Idle => self.request(target.to_owned()),
            Status::Review => self.confirm(target),
            Status::CleanupNeeded => self.retry_cleanup(),
            Status::Fallback => {
                let ready = self.shared.lock().unwrap().retry_after
                    .is_some_and(|deadline| Instant::now() >= deadline);
                if ready { self.request(target.to_owned()); }
            }
            _ => {}
        }
    }
    pub fn request(&self, target: String) {
        if !self.enabled || self.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        let mut state = self.shared.lock().unwrap();
        if state.worker
            || state.pending.is_some()
            || !matches!(state.status, Status::Idle | Status::Fallback)
        {
            return;
        }
        state.reset_for_target(&target);
        if let Err(message) = mirror_native::dependencies() {
            state.status = Status::Fallback;
            state.message = message;
            state.retry_after = Some(Instant::now() + Duration::from_secs(5));
            return;
        }
        state.status = Status::Preparing;
        state.message =
            "Saving a safety snapshot and checking this TV. No server has started.".into();
        state.worker = true;
        self.cancel.store(false, Ordering::SeqCst);
        let cancel = self.cancel.clone();
        let shared = self.shared.clone();
        self.spawn_worker(move || {
            let nonce = ((SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u32)
                ^ std::process::id())
                & 0x7fffffff;
            let disk = native::Disk::new(&target);
            let directory = disk.directory.clone();
            let mut engine = Engine::new(SessionTransport::new(cancel.clone()), disk, target);
            let prepared =
                Plan::prepare(&mut engine, &format!("{nonce:08x}")).map(|plan| Prepared {
                    journal: directory.join(format!("mirror-{}-resources.json", plan.session)),
                    plan,
                });
            let mut state = shared.lock().unwrap();
            state.worker = false;
            if cancel.load(Ordering::SeqCst) {
                state.status = Status::Idle;
                state.message = "Mirroring cancelled. No stream was started.".into();
                return;
            }
            match prepared {
                Ok(prepared) => {
                    state.status = Status::Review;
                    state.message =
                        "Safety snapshot saved. Starting the temporary TV capture session automatically; leaving TV views removes it."
                            .into();
                    state.prepared = Some(prepared);
                }
                Err(_) => {
                    state.status = Status::Fallback;
                    state.retry_after = Some(Instant::now() + Duration::from_secs(5));
                    state.message = "Could not save and verify this TV’s safety snapshot. Will retry live video automatically.".into();
                }
            }
        });
    }
    pub fn confirm(&self, target: &str) {
        if !self.enabled || self.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        let mut state = self.shared.lock().unwrap();
        if state.status != Status::Review || state.worker || state.target.as_deref() != Some(target)
        {
            return;
        }
        let Some(prepared) = state.prepared.take().filter(|p| p.plan.target == target) else {
            return;
        };
        state.status = Status::Starting;
        state.stream_started_at = Some(Instant::now());
        state.worker = true;
        state.message = "Starting the confirmed video session…".into();
        let shared = self.shared.clone();
        let cancel = self.cancel.clone();
        let ids = Arc::new(AtomicU64::new(state.frames));
        let initial_level = state.level;
        let active_recovery = self.active_recovery.clone();
        *active_recovery.lock().unwrap() = Some(prepared.journal.clone());
        cancel.store(false, Ordering::SeqCst);
        self.spawn_worker(move || {
            let result = mirror_native::dependencies();
            let mut pending = None;
            let result: Result<(), String> = result.and_then(|(ffmpeg, server)| {
                let mut level = initial_level;
                let mut restarts = 0;
                loop {
                    let mut session = Session::new(prepared.plan.clone(), prepared.journal.clone());
                    let mut transport = SessionTransport::new(cancel.clone());
                    let result = session
                        .open(&server, level, &mut transport, cancel.clone())
                        .and_then(|stream| {
                            use std::io::Read;
                            let interrupt = stream.interruptor()?;
                            let shared = shared.clone();
                            let publishing_cancel = cancel.clone();
                            let ids = ids.clone();
                            mirror_decoder::decode(
                                &ffmpeg,
                                std::io::Cursor::new(vec![0]).chain(stream),
                                cancel.clone(),
                                level,
                                move || {
                                    let _ = interrupt.shutdown(std::net::Shutdown::Both);
                                },
                                move |mut frame| {
                                    let mut state = shared.lock().unwrap();
                                    if publishing_cancel.load(Ordering::SeqCst) {
                                        return;
                                    }
                                    frame.id = ids.fetch_add(1, Ordering::SeqCst) + 1;
                                    state.frames = frame.id;
                                    state.local_interval_ms = frame.latency.as_millis();
                                    state.last_frame_at = Some(Instant::now());
                                    state.latest = Some(Arc::new(frame)); // Capacity exactly one; old frames drop here.
                                    state.level = level;
                                    state.status = Status::Streaming;
                                    state.message = "Live video · adaptive quality".into();
                                },
                            )
                        });
                    // Revoke input as soon as decoding ends, before bounded
                    // remote cleanup. Retained pixels are display-only now.
                    if !cancel.load(Ordering::SeqCst) {
                        let mut state = shared.lock().unwrap();
                        state.status = Status::Starting;
                        state.message = "Reconnecting live video · showing last picture…".into();
                    }
                    session.close_local();
                    let mut cleanup = session.cleanup.clone();
                    let mut cleanup_transport =
                        SessionTransport::new(Arc::new(AtomicBool::new(false)));
                    cleanup_transport.timeout = std::time::Duration::from_secs(3);
                    cleanup_transport.deadline = Some(Instant::now() + Duration::from_secs(3));
                    if let Err(error) = cleanup.run(&mut cleanup_transport) {
                        pending = Some(cleanup);
                        return Err(error);
                    }
                    match result {
                        Ok(decoded)
                            if decoded.retune.is_some()
                                && restarts < 4
                                && !cancel.load(Ordering::SeqCst) =>
                        {
                            level = decoded.retune.unwrap();
                            restarts += 1;
                            let mut state = shared.lock().unwrap();
                            state.status = Status::Starting;
                            state.message = "Adjusting video quality to the connection…".into();
                            state.level = level;
                            state.stream_started_at = Some(Instant::now());
                        }
                        Ok(decoded) => {
                            let _ = decoded.frames;
                            return Err(
                                "The video stream ended. Reconnecting automatically.".into()
                            );
                        }
                        Err(error) => return Err(error),
                    }
                }
            });
            let mut state = shared.lock().unwrap();
            state.worker = false;
            state.pending = pending;
            if state.pending.is_none() {
                *active_recovery.lock().unwrap() = None;
                // The TV side is clean: this session's journal, snapshot and server copy go too.
                if let Some(folder) = prepared.journal.parent() {
                    mirror_native::discard_folder(folder);
                }
            }
            if state.pending.is_some() {
                state.cleanup_failed(result.as_ref().err().map(String::as_str).unwrap_or("Cleanup incomplete."));
            } else if cancel.load(Ordering::SeqCst) {
                state.status = Status::Idle;
                state.message =
                    "Mirroring stopped. This session’s temporary files and forward were removed."
                        .into();
            } else {
                state.status = Status::Fallback;
                state.retry_after = Some(Instant::now() + Duration::from_secs(5));
                state.message = match result {
                    Err(_) => "Live video could not continue. Reconnecting automatically.",
                    Ok(_) => "Live video is reconnecting automatically.",
                }
                .into();
            }
            if let Err(error) = result {
                eprintln!("Mirroring session: {error}");
            }
        });
    }
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        if self.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        let mut state = self.shared.lock().unwrap();
        state.latest = None;
        state.last_frame_at = None;
        state.discard_prepared();
        if state.worker {
            state.status = Status::Stopping;
            state.message = "Stopping video and cleaning up this session…".into();
            return;
        }
        let pending=state.pending.is_some();
        if !pending {
            state.status=Status::Idle;
            state.message="Live video will reconnect when a TV view is visible.".into();
        }
        drop(state);
        if pending {self.retry_cleanup_with(true,run_owned_cleanup);}
    }
    /// Release only the retained session's owned resources, even if its view is now hidden.
    /// Every attempt is bounded; failures back off to once per minute. No overlapping workers.
    pub fn retry_cleanup(&self) {
        self.retry_cleanup_with(false,run_owned_cleanup);
    }
    fn retry_cleanup_with(&self, force:bool, run:impl FnOnce(&mut Cleanup)->Result<(),String>+Send+'static) {
        if !self.enabled || self.shutting_down.load(Ordering::SeqCst) {return;}
        let mut state=self.shared.lock().unwrap();
        if state.worker || state.pending.is_none() || (!force && (state.status!=Status::CleanupNeeded
            || state.retry_after.is_some_and(|at|Instant::now()<at))) {return;}
        let mut cleanup=state.pending.take().unwrap();
        state.worker=true;
        state.status=Status::Stopping;
        state.message="Releasing the previous video connection automatically…".into();
        let shared=self.shared.clone();let active_recovery=self.active_recovery.clone();
        self.spawn_worker(move || {
            let result=run(&mut cleanup);
            let mut state=shared.lock().unwrap();state.worker=false;
            match result {
                Err(error)=>{
                    state.pending=Some(cleanup);
                    state.cleanup_failed(&error);
                    eprintln!("Mirroring cleanup will retry: {error}");
                }
                Ok(())=>{
                    *active_recovery.lock().unwrap()=None;
                    cleanup.discard();
                    state.cleanup_failures=0;state.retry_after=None;
                    state.status=Status::Idle;
                    state.message="Connection cleanup complete. Live video can reconnect.".into();
                }
            }
        });
    }
    pub fn operations(&self) -> Vec<String> {
        let state = self.shared.lock().unwrap();
        let Some(prepared) = &state.prepared else {
            return Vec::new();
        };
        let plan = &prepared.plan;
        vec![format!("Backup: {} (saved locally for this TV)", plan.backup),
            format!("Create {} (must not exist)", plan.remote_dir()),
            format!("Push verified scrcpy {version} to {path}", version=tvadb::mirror::SERVER_VERSION, path=plan.remote_server()),
            format!("Allocate one unused forward → localabstract:scrcpy_{}", plan.session),
            format!("Runtime: {}", plan.server_args(0)[4..].join(" ")),
            "Adaptive restart: 1920px / 8 Mb/s / 60 fps → 1280px / 4 Mb/s / 30 fps → 960px / 2 Mb/s / 30 fps. At most four restarts.".into(),
            "Stop closes only this video socket and owned process handles, removes this forward and temporary directory. No permanent Undo is needed.".into()]
    }
    #[cfg(any(test, feature = "headless"))]
    pub fn fixture(&self, status: Status, frame: Option<PreviewFrame>) {
        assert!(!self.enabled, "fixture must never enable hardware");
        let mut state = self.shared.lock().unwrap();
        state.status = status;
        state.message = match status {
            Status::Starting => "Demo · waiting for the first decoded frame",
            Status::Streaming => "Demo · decoded local H.264 fixture",
            Status::Fallback => "Demo · live video unavailable; screenshots are still available",
            Status::Review => "Demo · no server will be pushed or started",
            _ => "Demo · stream error; screenshots are still available",
        }
        .into();
        state.latest = frame.map(Arc::new);
        state.last_frame_at = state.latest.as_ref().map(|_| Instant::now());
        state.stream_started_at = state.last_frame_at;
        drop(state);
        if status == Status::Streaming && self.latest().is_none() {
            let Some(ffmpeg) = native::ffmpeg_executable() else {
                let mut state = self.shared.lock().unwrap();
                state.status = Status::Fallback;
                state.message =
                    "Demo · local FFmpeg is missing; screenshots remain available".into();
                return;
            };
            let h264 = include_bytes!("../assets/fixtures/mirror.h264");
            let mut wire = vec![0];
            wire.extend_from_slice(b"h264");
            wire.extend_from_slice(&160u32.to_be_bytes());
            wire.extend_from_slice(&90u32.to_be_bytes());
            wire.extend_from_slice(&(1u64 << 62).to_be_bytes());
            wire.extend_from_slice(&(h264.len() as u32).to_be_bytes());
            wire.extend_from_slice(h264);
            let shared = self.shared.clone();
            let decoded = mirror_decoder::decode(
                &ffmpeg,
                std::io::Cursor::new(wire),
                Arc::new(AtomicBool::new(false)),
                0,
                || {},
                move |frame| {
                    let mut state = shared.lock().unwrap();
                    state.frames = frame.id;
                    state.last_frame_at = Some(Instant::now());
                    state.latest = Some(Arc::new(frame));
                },
            )
            .expect("local synthetic H264 packet must decode through real FFmpeg");
            assert_eq!(decoded.frames, 8);
            assert!(decoded.retune.is_none());
            println!(
                "MIRROR local fake packet -> real FFmpeg -> bounded PPM -> latest frame: {} frames, EOF clean; no TV I/O",
                decoded.frames
            );
        }
    }
}
fn run_owned_cleanup(cleanup:&mut Cleanup)->Result<(),String> {
    let mut transport=SessionTransport::new(Arc::new(AtomicBool::new(false)));
    transport.timeout=Duration::from_secs(3);
    transport.deadline=Some(Instant::now()+Duration::from_secs(3));
    cleanup.run(&mut transport)
}

impl Drop for Mirror {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use crate::live_preview::PreviewStatus;

    fn cleanup_ticket() -> Cleanup {
        let snapshot:tvadb::Snapshot=serde_json::from_value(serde_json::json!({
            "version":1,"device":"192.0.2.1:5555","device_info":"[ro.serialno]: [AUTO-CLEANUP-FAKE]\n[ro.product.manufacturer]: [Fake]\n[ro.product.model]: [TV]\n",
            "enabled":[],"disabled":[],"home":"fake/.Home","role_dump":"","home_holders":[],"accessibility":"","accessibility_enabled":"0","input_method":"","changed":[],"launcher_existed":true
        })).unwrap();
        Cleanup {plan:Plan {target:"192.0.2.1:5555".into(),snapshot,session:"12345678".into(),backup:"fixture".into()},resources:Default::default(),journal:std::env::temp_dir().join(format!("remotif-cleanup-test-{}-{}.json",std::process::id(),crate::agent_inbox::id())),complete:false}
    }
    fn wait_cleanup(mirror:&Mirror) {
        let until=Instant::now()+Duration::from_secs(2);
        while mirror.shared.lock().unwrap().worker {
            assert!(Instant::now()<until,"bounded cleanup worker did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    fn automatic_cleanup_retries_without_overlap_and_releases_the_ticket() {
        let mirror=Mirror::new(true);
        {
            let mut s=mirror.shared.lock().unwrap();s.status=Status::CleanupNeeded;s.target=Some("192.0.2.1:5555".into());s.pending=Some(cleanup_ticket());
        }
        let calls=Arc::new(std::sync::atomic::AtomicUsize::new(0));let c=calls.clone();
        mirror.retry_cleanup_with(false,move |_| {c.fetch_add(1,Ordering::SeqCst);Err("transient fake disconnect".into())});
        wait_cleanup(&mirror);
        assert_eq!(mirror.status(),Status::CleanupNeeded);
        assert!(mirror.shared.lock().unwrap().pending.is_some());
        let c=calls.clone();mirror.retry_cleanup_with(false,move |_| {c.fetch_add(1,Ordering::SeqCst);Ok(())});
        assert_eq!(calls.load(Ordering::SeqCst),1,"backoff must suppress every-frame retries");
        mirror.shared.lock().unwrap().retry_after=Some(Instant::now()-Duration::from_secs(1));
        let c=calls.clone();mirror.retry_cleanup_with(false,move |_| {std::thread::sleep(Duration::from_millis(20));c.fetch_add(1,Ordering::SeqCst);Ok(())});
        mirror.retry_cleanup_with(false,|_|panic!("overlapping cleanup worker"));
        wait_cleanup(&mirror);
        assert_eq!(mirror.status(),Status::Idle);assert!(mirror.shared.lock().unwrap().pending.is_none());
        assert_eq!(calls.load(Ordering::SeqCst),2);
        assert_eq!(mirror.shared.lock().unwrap().target.as_deref(),Some("192.0.2.1:5555"));
    }
    #[test]
    fn cleanup_backoff_is_capped_and_shutdown_never_starts_recovery() {
        let mut s=State::default();
        for _ in 0..12 {s.cleanup_failed("fixture failure");}
        assert!(s.retry_after.unwrap().duration_since(Instant::now())<=Duration::from_secs(60));
        let mirror=Mirror::new(true);mirror.shutting_down.store(true,Ordering::SeqCst);
        {let mut s=mirror.shared.lock().unwrap();s.status=Status::CleanupNeeded;s.pending=Some(cleanup_ticket());}
        mirror.retry_cleanup_with(true,|_|panic!("shutdown must not start cleanup"));
        assert!(!mirror.shared.lock().unwrap().worker);
    }

    fn streaming() -> State {
        State {
            status: Status::Streaming,
            target: Some("tv-a".into()),
            frames: 41,
            level: 1,
            latest: Some(Arc::new(PreviewFrame {
                id: 41, width: 1, height: 1, rgba: vec![1, 2, 3, 255].into(),
                status: PreviewStatus::Live, latency: Duration::ZERO,
            })),
            last_frame_at: Some(Instant::now()),
            ..State::default()
        }
    }
    #[test]
    fn retry_retains_picture_and_frame_sequence_without_touch_authority() {
        let mut state = streaming();
        assert!(state.is_fresh());
        state.reset_for_target("tv-a");
        assert_eq!(state.latest.as_ref().unwrap().id, 41);
        assert_eq!(state.frames, 41);
        assert_eq!(state.level, 1);
        assert!(!state.is_fresh());
        state.reset_for_target("tv-b");
        assert!(state.latest.is_none());
        assert_eq!(state.level, 0);
    }
    #[test]
    fn silent_stream_retains_picture_but_loses_touch_authority() {
        let mut state = streaming();
        state.last_frame_at = Some(Instant::now() - Duration::from_secs(3));
        assert!(!state.is_fresh());
        assert!(state.latest.is_some());
        state.status = Status::Fallback;
        state.last_frame_at = Some(Instant::now());
        assert!(!state.is_fresh());
    }
}
