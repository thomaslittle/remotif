//! One cancellable, read-only capture worker. Frames never touch the filesystem.
use std::{
    io::{Cursor, Read},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tvadb::Transport;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewStatus {
    Live,
    /// An image heuristic only: a legitimately dark scene looks the same as protected content.
    MostlyBlack,
}

pub struct PreviewFrame {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
    pub status: PreviewStatus,
    pub latency: Duration,
}

#[derive(Default)]
struct State {
    target: Option<String>,
    busy: bool,
    stopped: bool,
    latest: Option<Arc<PreviewFrame>>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    generation: AtomicU64,
}

pub struct LivePreview {
    shared: Arc<Shared>,
}

impl Default for LivePreview {
    fn default() -> Self {
        Self::new()
    }
}

impl LivePreview {
    pub fn new() -> Self {
        Self::with_enabled(true)
    }
    pub fn with_enabled(enabled: bool) -> Self {
        let shared = Arc::new(Shared::default());
        if !enabled {
            return Self { shared };
        }
        let worker_shared = shared.clone();
        // A spawn failure simply leaves the hero on its existing frame/mockup.
        let _ = std::thread::Builder::new()
            .name("tv-preview".into())
            .spawn(move || worker(worker_shared));
        Self { shared }
    }

    /// None always disables capture (including demo mode). Changing TVs discards old pixels.
    /// Latest frame, for surfaces that fall back to still screenshots.
    pub fn latest(&self) -> Option<Arc<PreviewFrame>> {
        self.shared.state.lock().unwrap().latest.clone()
    }
    pub fn set_target(&self, target: Option<String>, busy: bool) {
        let target = target.filter(|value| !value.trim().is_empty());
        let mut state = self.shared.state.lock().unwrap();
        let changed = state.target != target;
        let busy_changed = state.busy != busy;
        if changed {
            self.shared.generation.fetch_add(1, Ordering::SeqCst);
            state.latest = None;
            state.target = target;
        }
        state.busy = busy;
        if changed || busy_changed {
            self.shared.wake.notify_one();
        }
    }

}

impl Drop for LivePreview {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock().unwrap();
        state.stopped = true;
        state.latest = None;
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        self.shared.wake.notify_one();
        // Never join a capture worker on the UI thread. Cancellation kills its own adb child.
    }
}

struct CaptureTransport {
    executable: PathBuf,
    shared: Arc<Shared>,
    generation: u64,
}

impl Transport for CaptureTransport {
    fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
        const MAX_PNG_BYTES: u64 = 24 * 1024 * 1024;
        let mut command = Command::new(&self.executable);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        if self.shared.generation.load(Ordering::SeqCst) != self.generation {
            return Err("Preview target changed.".into());
        }
        let mut child = command.spawn().map_err(|_| "Preview unavailable.")?;
        let stdout = child.stdout.take().unwrap();
        let output = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            stdout
                .take(MAX_PNG_BYTES + 1)
                .read_to_end(&mut bytes)
                .map(|_| bytes)
        });
        let started = Instant::now();
        let status = loop {
            if self.shared.generation.load(Ordering::SeqCst) != self.generation
                || started.elapsed() >= Duration::from_secs(3)
            {
                let _ = child.kill();
                let _ = child.wait();
                let _ = output.join();
                return Err("Preview capture cancelled or timed out.".into());
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = output.join();
                    return Err("Preview unavailable.".into());
                }
            }
        };
        let bytes = output
            .join()
            .map_err(|_| "Preview unavailable.")?
            .map_err(|_| "Preview unavailable.")?;
        if !status.success() || bytes.len() as u64 > MAX_PNG_BYTES {
            return Err("Preview unavailable.".into());
        }
        Ok(bytes)
    }
}

fn decode(bytes: Vec<u8>, id: u64, started: Instant) -> Result<PreviewFrame, String> {
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|_| "Preview unavailable.")?;
    let rgba = image.thumbnail(960, 540).to_rgba8();
    let (width, height) = rgba.dimensions();
    let pixels = rgba.as_raw();
    let mut sampled = 0usize;
    let mut black = 0usize;
    for pixel in pixels.chunks_exact(4).step_by(16) {
        sampled += 1;
        if pixel[0] < 12 && pixel[1] < 12 && pixel[2] < 12 {
            black += 1;
        }
    }
    let status = if sampled > 0 && black * 100 > sampled * 98 {
        PreviewStatus::MostlyBlack
    } else {
        PreviewStatus::Live
    };
    Ok(PreviewFrame {
        id,
        width,
        height,
        rgba: rgba.into_raw().into(),
        status,
        latency: started.elapsed(),
    })
}

fn worker(shared: Arc<Shared>) {
    let executable = crate::native::NativeTransport::new().executable;
    let mut id = 0u64;
    loop {
        let (target, generation) = {
            let mut state = shared.state.lock().unwrap();
            while state.target.is_none() && !state.stopped {
                state = shared.wake.wait(state).unwrap();
            }
            if state.stopped {
                return;
            }
            (
                state.target.clone().unwrap(),
                shared.generation.load(Ordering::SeqCst),
            )
        };
        let started = Instant::now();
        let mut transport = CaptureTransport {
            executable: executable.clone(),
            shared: shared.clone(),
            generation,
        };
        let frame = tvadb::preview::capture_png(&mut transport, &target).and_then(|bytes| {
            if shared.generation.load(Ordering::SeqCst) != generation {
                return Err("Preview target changed.".into());
            }
            decode(bytes, id + 1, started)
        });
        let mut state = shared.state.lock().unwrap();
        if state.stopped {
            return;
        }
        if shared.generation.load(Ordering::SeqCst) != generation {
            continue;
        }
        let failed = frame.is_err();
        if let Ok(frame) = frame {
            id = frame.id;
            // Exactly one latest frame, never a channel/queue; UI may retain one previous frame.
            state.latest = Some(Arc::new(frame));
        }
        let period = if state.busy {
            Duration::from_secs(2)
        } else if failed {
            Duration::from_secs(1)
        } else {
            Duration::from_millis(333)
        };
        // Capture/decode time counts toward the period; this Bravia needs ~0.8s already.
        if let Some(delay) = period.checked_sub(started.elapsed()) {
            let _ = shared.wake.wait_timeout(state, delay).unwrap();
        }
    }
}
