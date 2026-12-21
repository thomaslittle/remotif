//! One encoded access unit, and where it goes.

use std::fs::File;
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// One H.264 access unit in Annex B form, ready for the wire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedFrame {
    /// Microseconds since the capture session started.
    pub pts_us: u64,
    pub keyframe: bool,
    pub payload: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SubmitOutcome {
    /// The sink took the frame.
    pub accepted: bool,
    /// A newer frame replaced this one, or a delta frame was dropped while the
    /// receiver still needed a keyframe.
    pub dropped: bool,
}

/// The media pipeline's only output. Implemented by the network sender, the
/// file harness and the in-repo fake receiver tests.
pub trait EncodedSink: Send + Sync {
    fn submit(&self, frame: EncodedFrame) -> SubmitOutcome;

    /// Apply pacing before encoding, where dropping a raw frame is safe.
    fn ready_to_encode(&self) -> bool;

    /// The sink lost sync and needs an IDR before any more deltas are useful.
    /// Returns true once per request.
    fn wants_keyframe(&self) -> bool;
}

/// M0 measurement output: a raw Annex B elementary stream in `--out`.
pub struct FileSink {
    file: Mutex<File>,
    bytes: AtomicU64,
    frames: AtomicU64,
    last_error: Mutex<Option<String>>,
}

impl FileSink {
    pub fn create(path: impl AsRef<std::path::Path>) -> std::io::Result<Self> {
        Ok(Self {
            file: Mutex::new(File::create(path)?),
            bytes: AtomicU64::new(0),
            frames: AtomicU64::new(0),
            last_error: Mutex::new(None),
        })
    }

    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Acquire)
    }

    pub fn frames(&self) -> u64 {
        self.frames.load(Ordering::Acquire)
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl EncodedSink for FileSink {
    fn ready_to_encode(&self) -> bool {
        true
    }

    fn submit(&self, frame: EncodedFrame) -> SubmitOutcome {
        let mut file = self
            .file
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match file.write_all(&frame.payload) {
            Ok(()) => {
                self.bytes
                    .fetch_add(frame.payload.len() as u64, Ordering::AcqRel);
                self.frames.fetch_add(1, Ordering::AcqRel);
                SubmitOutcome {
                    accepted: true,
                    dropped: false,
                }
            }
            Err(error) => {
                *self
                    .last_error
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(error.to_string());
                SubmitOutcome::default()
            }
        }
    }

    fn wants_keyframe(&self) -> bool {
        false
    }
}

/// p50 and p95 of a sample set, in the sample's unit.
pub fn percentiles(samples: &[u64]) -> (u64, u64) {
    if samples.is_empty() {
        return (0, 0);
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let pick = |percent: usize| {
        let index = (percent * sorted.len()).div_ceil(100).saturating_sub(1);
        sorted[index.min(sorted.len() - 1)]
    };
    (pick(50), pick(95))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_are_order_independent() {
        assert_eq!(percentiles(&[5, 1, 4, 2, 3]), (3, 5));
        assert_eq!(percentiles(&[10]), (10, 10));
        assert_eq!(percentiles(&[]), (0, 0));
    }

    #[test]
    fn a_file_sink_writes_annex_b_without_extra_framing() {
        let path = std::env::temp_dir().join(format!(
            "remotif-screen-file-sink-{}-{}.h264",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let sink = FileSink::create(&path).expect("create");
        assert!(
            sink.submit(EncodedFrame {
                pts_us: 0,
                keyframe: true,
                payload: vec![0, 0, 0, 1, 0x67, 1],
            })
            .accepted
        );
        assert_eq!(sink.frames(), 1);
        assert_eq!(
            std::fs::read(&path).expect("read"),
            vec![0, 0, 0, 1, 0x67, 1]
        );
        let _ = std::fs::remove_file(path);
    }
}
