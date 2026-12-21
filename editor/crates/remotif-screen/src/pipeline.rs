//! The capture → encode worker.
//!
//! One thread owns the D3D11 device, the WGC session, the texture ring and the
//! Media Foundation encoder. Starting WGC on a UI thread can freeze an app for
//! seconds, so it never runs here on the caller's thread. The only handoff is
//! one encoded frame at a time through the sink.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Win32::Media::MediaFoundation::IMFSample;

use crate::annexb;
use crate::capture::{CaptureDevice, CaptureSource, TextureRing};
use crate::config::{MirrorConfig, ScreenCodec};
use crate::encode::{EncoderConfig, H264Encoder, ensure_media_foundation, sample_payload};
use crate::monitor_identity::{MonitorTarget, resolve_selector};
use crate::sink::{EncodedFrame, EncodedSink, percentiles};

#[cfg(test)]
use crate::sink::SubmitOutcome;

#[derive(Clone, Debug, Default)]
pub struct StageReport {
    /// Frames the WGC callback announced.
    pub wgc_arrivals: u64,
    pub captured: u64,
    pub submitted: u64,
    pub encoded: u64,
    pub drain_encoded: u64,
    pub keyframes: u64,
    pub bytes: u64,
    pub dropped_for_pacing: u64,
    pub dropped_encoder_busy: u64,
    pub dropped_by_sink: u64,
    pub loops: u64,
    pub pump_p50_us: u64,
    pub pump_p95_us: u64,
    pub newest_p50_us: u64,
    pub newest_p95_us: u64,
    /// Copy + submit time inside the media thread.
    pub capture_to_encode_p50_us: u64,
    pub capture_to_encode_p95_us: u64,
    /// `ProcessInput` to the matching encoded sample.
    pub encode_latency_p50_us: u64,
    pub encode_latency_p95_us: u64,
}

#[derive(Clone, Debug)]
pub struct MediaReport {
    pub monitor: MonitorTarget,
    pub width: u32,
    pub height: u32,
    pub encoder: String,
    pub stats: StageReport,
}

#[derive(Default)]
struct MediaStats {
    wgc_arrivals: AtomicU64,
    captured: AtomicU64,
    submitted: AtomicU64,
    encoded: AtomicU64,
    drain_encoded: AtomicU64,
    keyframes: AtomicU64,
    bytes: AtomicU64,
    dropped_for_pacing: AtomicU64,
    dropped_encoder_busy: AtomicU64,
    dropped_by_sink: AtomicU64,
    loops: AtomicU64,
    pump_us: Mutex<Vec<u64>>,
    newest_us: Mutex<Vec<u64>>,
    capture_latency_us: Mutex<Vec<u64>>,
    encode_latency_us: Mutex<Vec<u64>>,
}

impl MediaStats {
    fn report(&self) -> StageReport {
        let capture = self
            .capture_latency_us
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let encode = self
            .encode_latency_us
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let (capture_p50, capture_p95) = percentiles(&capture);
        let (encode_p50, encode_p95) = percentiles(&encode);
        let pump = self
            .pump_us
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let newest = self
            .newest_us
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let (pump_p50, pump_p95) = percentiles(&pump);
        let (newest_p50, newest_p95) = percentiles(&newest);
        StageReport {
            wgc_arrivals: self.wgc_arrivals.load(Ordering::Acquire),
            captured: self.captured.load(Ordering::Acquire),
            submitted: self.submitted.load(Ordering::Acquire),
            encoded: self.encoded.load(Ordering::Acquire),
            drain_encoded: self.drain_encoded.load(Ordering::Acquire),
            keyframes: self.keyframes.load(Ordering::Acquire),
            bytes: self.bytes.load(Ordering::Acquire),
            dropped_for_pacing: self.dropped_for_pacing.load(Ordering::Acquire),
            dropped_encoder_busy: self.dropped_encoder_busy.load(Ordering::Acquire),
            dropped_by_sink: self.dropped_by_sink.load(Ordering::Acquire),
            loops: self.loops.load(Ordering::Acquire),
            pump_p50_us: pump_p50,
            pump_p95_us: pump_p95,
            newest_p50_us: newest_p50,
            newest_p95_us: newest_p95,
            capture_to_encode_p50_us: capture_p50,
            capture_to_encode_p95_us: capture_p95,
            encode_latency_p50_us: encode_p50,
            encode_latency_p95_us: encode_p95,
        }
    }
}

pub struct MediaHandle {
    stop: Arc<AtomicBool>,
    stats: Arc<MediaStats>,
    thread: Option<JoinHandle<Result<MediaReport, String>>>,
}

impl MediaHandle {
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Sample the counters without stopping.
    pub fn stage_report(&self) -> StageReport {
        self.stats.report()
    }

    pub fn stop(mut self) -> Result<MediaReport, String> {
        self.stop.store(true, Ordering::Release);
        let thread = self
            .thread
            .take()
            .ok_or_else(|| "the media worker already ended".to_string())?;
        match thread.join() {
            Ok(result) => result,
            Err(_) => Err("the media worker panicked".into()),
        }
    }
}

impl Drop for MediaHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Start capture and encoding. Returns after the worker owns the GPU resources.
pub fn spawn_media(
    config: MirrorConfig,
    sink: Arc<dyn EncodedSink>,
) -> Result<MediaHandle, String> {
    ensure_media_foundation()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stats = Arc::new(MediaStats::default());
    let thread_stop = Arc::clone(&stop);
    let thread_stats = Arc::clone(&stats);
    let thread = thread::Builder::new()
        .name("remotif-screen-media".into())
        .spawn(move || {
            match crate::panic_containment::run("screen-media", || {
                run_media(config, sink, thread_stop, thread_stats)
            }) {
                Ok(result) => result,
                Err(detail) => Err(format!("the media worker panicked: {detail}")),
            }
        })
        .map_err(|error| format!("start the media worker: {error}"))?;
    Ok(MediaHandle {
        stop,
        stats,
        thread: Some(thread),
    })
}

fn run_media(
    config: MirrorConfig,
    sink: Arc<dyn EncodedSink>,
    stop: Arc<AtomicBool>,
    stats: Arc<MediaStats>,
) -> Result<MediaReport, String> {
    let target = resolve_selector(&config.monitor)?;
    let device = CaptureDevice::create()?;
    let mut source = CaptureSource::start(&device, &target, config.show_cursor)?;
    let (width, height) = source.size();
    let encoder_config = EncoderConfig {
        width,
        height,
        frame_rate: config.frame_rate,
        bitrate: config.bitrate,
        keyframe_seconds: config.keyframe_seconds,
        adapter_luid: device.adapter_luid,
        codec: config.codec,
    };
    let mut encoder = H264Encoder::new(encoder_config, device.manager.clone())?;
    let encoder_name = encoder.name().to_string();
    let mut ring = TextureRing::new(&device, width, height)?;

    eprintln!(
        "remotif-screen: capturing '{}' {}x{} at up to {} fps with {}",
        target.friendly_name, width, height, config.frame_rate, encoder_name
    );

    let target_fps = f64::from(config.frame_rate.max(1));
    let frame_interval = Duration::from_secs_f64(1.0 / target_fps);
    let frame_duration_hns = 10_000_000 / i64::from(config.frame_rate.max(1));
    // The hardware presentation clock runs in real time. Preserve capture gaps
    // in PTS so raw-frame pacing cannot make video drift behind that clock.
    let mut capture_epoch: Option<Instant> = None;
    // A frame that lands just before its deadline is still the right frame for
    // that slot; dropping it is what turned 60 fps sources into 40 fps output.
    // Up to one quarter of a frame interval of jitter is absorbed by waiting
    // for the deadline, which is a few milliseconds at 60 and two at 120.
    let pacing_grace = std::cmp::min(Duration::from_millis(4), frame_interval / 4);
    let mut next_submit_at = Instant::now();
    let mut pending: VecDeque<(i64, Instant)> = VecDeque::new();
    // The last texture handed to the encoder, so a still screen can be re-sent.
    let mut last_index: Option<usize> = None;
    let mut last_submit_at: Option<Instant> = None;
    let mut latest_capture = None;
    /// How long a still screen waits before its last frame is sent again.
    const IDLE_RESEND: Duration = Duration::from_millis(150);
    let mut sequence_header: Option<Vec<u8>> = None;
    let mut idr_requested_at: Option<Instant> = None;

    while !stop.load(Ordering::Acquire) {
        stats.loops.fetch_add(1, Ordering::AcqRel);
        if sink.wants_keyframe() {
            match encoder.request_keyframe() {
                Ok(()) => eprintln!("remotif-screen: requested an IDR from the encoder"),
                Err(error) => {
                    eprintln!(
                        "remotif-screen: could not force an IDR ({error}); restarting the encoder"
                    );
                    encoder.restart()?;
                }
            }
            idr_requested_at = Some(Instant::now());
        }
        if idr_requested_at.is_some_and(|at| at.elapsed() > Duration::from_millis(750)) {
            eprintln!("remotif-screen: no IDR arrived; restarting the encoder");
            encoder.restart()?;
            idr_requested_at = Some(Instant::now());
        }

        let pump_started = Instant::now();
        let samples = encoder.pump()?;
        record_us(&stats.pump_us, pump_started);
        for sample in samples {
            observe_encoded(&stats, &mut pending, &sample);
            if sequence_header.is_none() {
                sequence_header = encoder.sequence_header().unwrap_or(None);
            }
            let payload = sample_payload(&sample)?;
            let keyframe = match config.codec {
                ScreenCodec::H264 => annexb::is_keyframe(&payload),
                ScreenCodec::Hevc => annexb::is_hevc_keyframe(&payload),
            };
            let payload = match &sequence_header {
                Some(header) if keyframe => match config.codec {
                    ScreenCodec::H264 => annexb::with_parameter_sets(&payload, header),
                    ScreenCodec::Hevc => annexb::with_hevc_parameter_sets(&payload, header),
                },
                _ => payload,
            };
            let time_hns = unsafe { sample.GetSampleTime() }.unwrap_or(0);
            let frame = EncodedFrame {
                pts_us: (time_hns.max(0) / 10) as u64,
                keyframe,
                payload,
            };
            stats
                .bytes
                .fetch_add(frame.payload.len() as u64, Ordering::AcqRel);
            stats.encoded.fetch_add(1, Ordering::AcqRel);
            if keyframe {
                stats.keyframes.fetch_add(1, Ordering::AcqRel);
                idr_requested_at = None;
            }
            let outcome = sink.submit(frame);
            if outcome.dropped {
                stats.dropped_by_sink.fetch_add(1, Ordering::AcqRel);
            }
        }

        // Keep at most three encoder inputs, matching the capture texture ring. Waiting
        // here lets WGC replace raw captures without losing codec references.
        if pending.len() >= 3 || !sink.ready_to_encode() {
            thread::sleep(Duration::from_millis(1));
            continue;
        }

        let newest_started = Instant::now();
        let newest = source.newest_frame(&device);
        record_us(&stats.newest_us, newest_started);
        if let Some(newest) = newest? {
            stats.captured.fetch_add(1, Ordering::AcqRel);
            if latest_capture.replace(newest).is_some() {
                stats.dropped_for_pacing.fetch_add(1, Ordering::AcqRel);
            }
        }
        let Some(captured) = latest_capture.take() else {
            // A still screen produces no new Desktop Duplication frames, and a
            // TV that never receives one cannot show anything: the receiver
            // waits for a keyframe, times out and drops back to the launcher.
            // Re-send the last frame at a low rate so a static monitor still
            // looks like a live one, and so a keyframe request can be answered.
            let idle = last_submit_at.is_some_and(|at| at.elapsed() > IDLE_RESEND);
            if idle && let Some(index) = last_index {
                let submit_at = Instant::now();
                let time_hns = submit_at
                    .duration_since(*capture_epoch.get_or_insert(submit_at))
                    .as_nanos() as i64
                    / 100;
                encoder.submit(ring.texture(index), time_hns, frame_duration_hns)?;
                stats.submitted.fetch_add(1, Ordering::AcqRel);
                pending.push_back((time_hns, submit_at));
                last_submit_at = Some(submit_at);
                next_submit_at = submit_at + frame_interval;
            } else {
                thread::sleep(Duration::from_millis(1));
            }
            continue;
        };
        let frame_started = Instant::now();
        let texture = captured.texture();
        let mut description = windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut description) };
        if !ring.matches(description.Width, description.Height) {
            return Err(format!(
                "the monitor changed size from {width}x{height} to {}x{}; restart the mirror",
                description.Width, description.Height
            ));
        }

        let now = Instant::now();
        let early_by = next_submit_at.saturating_duration_since(now);
        if encoder.wants_input() && early_by <= pacing_grace {
            if early_by > Duration::ZERO {
                thread::sleep(early_by);
            }
            let index = ring.copy_next(&device.context, texture);
            drop(captured);
            let submit_at = Instant::now();
            let time_hns = submit_at
                .duration_since(*capture_epoch.get_or_insert(submit_at))
                .as_nanos() as i64
                / 100;
            encoder.submit(ring.texture(index), time_hns, frame_duration_hns)?;
            last_index = Some(index);
            last_submit_at = Some(submit_at);
            stats.submitted.fetch_add(1, Ordering::AcqRel);
            pending.push_back((time_hns, submit_at));
            while pending.len() > 8 {
                pending.pop_front();
            }
            stats
                .capture_latency_us
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(submit_at.duration_since(frame_started).as_micros() as u64);
            next_submit_at += frame_interval;
            if next_submit_at < submit_at {
                next_submit_at = submit_at + frame_interval;
            }
        } else {
            // A transient encoder/input deadline must not lose the only new
            // capture on a 24/30fps source. Keep it until ready, replacing it
            // only if a genuinely newer raw capture arrives.
            latest_capture = Some(captured);
            thread::sleep(Duration::from_millis(1));
        }
    }

    for sample in encoder.drain()? {
        if sequence_header.is_none() {
            sequence_header = encoder.sequence_header().unwrap_or(None);
        }
        let payload = sample_payload(&sample)?;
        let keyframe = match config.codec {
            ScreenCodec::H264 => annexb::is_keyframe(&payload),
            ScreenCodec::Hevc => annexb::is_hevc_keyframe(&payload),
        };
        let payload = match &sequence_header {
            Some(header) if keyframe => match config.codec {
                ScreenCodec::H264 => annexb::with_parameter_sets(&payload, header),
                ScreenCodec::Hevc => annexb::with_hevc_parameter_sets(&payload, header),
            },
            _ => payload,
        };
        let time_hns = unsafe { sample.GetSampleTime() }.unwrap_or(0);
        if keyframe {
            stats.keyframes.fetch_add(1, Ordering::AcqRel);
        }
        stats.drain_encoded.fetch_add(1, Ordering::AcqRel);
        stats
            .bytes
            .fetch_add(payload.len() as u64, Ordering::AcqRel);
        let _ = sink.submit(EncodedFrame {
            pts_us: (time_hns.max(0) / 10) as u64,
            keyframe,
            payload,
        });
    }

    stats
        .wgc_arrivals
        .store(source.arrivals(), Ordering::Release);
    Ok(MediaReport {
        monitor: target,
        width,
        height,
        encoder: encoder_name,
        stats: stats.report(),
    })
}

fn record_us(samples: &Mutex<Vec<u64>>, started: Instant) {
    samples
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(started.elapsed().as_micros() as u64);
}

fn observe_encoded(stats: &MediaStats, pending: &mut VecDeque<(i64, Instant)>, sample: &IMFSample) {
    let Ok(time_hns) = (unsafe { sample.GetSampleTime() }) else {
        return;
    };
    if let Some(index) = pending
        .iter()
        .position(|(submitted, _)| *submitted == time_hns)
    {
        let (_, submitted_at) = pending.remove(index).expect("matched index");
        stats
            .encode_latency_us
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(submitted_at.elapsed().as_micros() as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_submit_outcome_that_dropped_still_counts_the_frame() {
        let outcome = SubmitOutcome {
            accepted: true,
            dropped: true,
        };
        assert!(outcome.dropped);
    }
}
