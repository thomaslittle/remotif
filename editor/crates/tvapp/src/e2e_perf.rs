//! Opt-in GPUI measurements of the real native window, never a synthetic draw.
//! Build with `--features tvapp/perf`, launch with `REMOTIF_E2E=1`, then bracket
//! normal loopback/window input with `perf-start` and `perf-report`.
use gpui::{
    App, Window,
    profiler::{
        self, FrameDurationSnapshot, InputLatencySnapshot,
        journal::{ForegroundEvent, ForegroundJournalCollector, ForegroundJournalEntry},
    },
};
use serde_json::{Value, json};
use std::cell::RefCell;

struct Capture {
    frames: FrameDurationSnapshot,
    input: InputLatencySnapshot,
    journal: ForegroundJournalCollector,
    tracing_was_enabled: bool,
}
thread_local! { static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) }; }

pub(super) fn start(window: &Window, cx: &App) -> String {
    CAPTURE.with_borrow_mut(|capture| {
        if let Some(previous) = capture.take() {
            profiler::set_trace_enabled(previous.tracing_was_enabled);
        }
        let tracing_was_enabled = profiler::trace_enabled();
        profiler::set_trace_enabled(true);
        *capture = Some(Capture {
            frames: window.frame_duration_snapshot(),
            input: window.input_latency_snapshot(),
            journal: cx.foreground_journal().collector(),
            tracing_was_enabled,
        });
    });
    "measuring".into()
}

pub(super) fn report(window: &Window) -> String {
    CAPTURE.with_borrow_mut(|capture| {
        let Some(mut capture) = capture.take() else { return "call perf-start first".into() };
        let frames = window.frame_duration_snapshot();
        let input = window.input_latency_snapshot();
        macro_rules! delta {
            ($now:expr, $before:expr) => {{
                let mut histogram = $now;
                histogram.subtract(&$before).expect("monotonic profiler histogram");
                json!({"count": histogram.len(), "mean_ms": histogram.mean()/1e6,
                    "p50_ms": histogram.value_at_quantile(0.5) as f64/1e6,
                    "p95_ms": histogram.value_at_quantile(0.95) as f64/1e6,
                    "max_ms": histogram.max() as f64/1e6})
            }};
        }
        let drained = capture.journal.collect_unseen();
        let ms = |d: std::time::Duration| d.as_secs_f64()*1000.;
        let events: Vec<Value> = drained.entries.into_iter().filter_map(|entry| {
            let ForegroundJournalEntry::Event(event) = entry else { return None };
            Some(match event {
                ForegroundEvent::Draw(f) => json!({"kind":"draw", "ms":ms(f.draw_duration()),
                    "layout_ms":ms(f.phases.request_layout), "prepaint_ms":ms(f.phases.prepaint), "paint_ms":ms(f.phases.paint)}),
                ForegroundEvent::View(v) => json!({"kind":"view", "name":v.name, "phase":v.phase.as_str(), "self_ms":ms(v.self_duration)}),
                ForegroundEvent::Present(p) => json!({"kind":"present", "ms":ms(p.present_duration())}),
                ForegroundEvent::Input(i) => json!({"kind":"input", "event":i.kind, "ms":ms(i.end-i.start)}),
                ForegroundEvent::TaskPoll(p) => json!({"kind":"task", "file":p.location.file(), "line":p.location.line(), "ms":ms(p.poll_duration())}),
                _ => return None,
            })
        }).collect();
        profiler::set_trace_enabled(capture.tracing_was_enabled);
        json!({
            "draw": delta!(frames.draw_duration_histogram, capture.frames.draw_duration_histogram),
            "dirty_to_present": delta!(frames.dirty_to_present_histogram, capture.frames.dirty_to_present_histogram),
            "input_to_present": delta!(input.latency_histogram, capture.input.latency_histogram),
            "lost_journal_entries": drained.lost,
            "events": events,
        }).to_string()
    })
}
