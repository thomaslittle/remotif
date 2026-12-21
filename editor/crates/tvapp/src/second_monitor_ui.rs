//! Second-monitor controls: a virtual screen next to this one, shown on the TV.
//!
//! The button is the whole consent flow: it says what will happen before it
//! happens (a virtual screen is added, Game picture mode is used, the TV's
//! picture settings are put back afterwards), and nothing runs until it is
//! pressed. The session itself lives on a worker thread so the window stays
//! interactive while the display is attached and the TV is launched.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use gpui::prelude::*;
use gpui::{AnyElement, Context, Div, IntoElement, div, px};
use remotif_screen::config::{MirrorConfig, MonitorSelector, ScreenCodec};
use remotif_screen::session::{Options, Session};

use crate::TvApp;

#[derive(Default)]
pub struct State {
    pub running: bool,
    pub four_k: bool,
    pub message: String,
    pub fps: u32,
    pub decode_ms: u32,
    pub queue: u32,
}

static STATE: Mutex<Option<Arc<Mutex<State>>>> = Mutex::new(None);
static WORKER: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
static STOP: AtomicBool = AtomicBool::new(false);

fn shared() -> Arc<Mutex<State>> {
    let mut slot = STATE.lock().unwrap_or_else(|error| error.into_inner());
    slot.get_or_insert_with(|| Arc::new(Mutex::new(State::default())))
        .clone()
}

fn update(apply: impl FnOnce(&mut State)) {
    let shared = shared();
    let mut state = shared.lock().unwrap_or_else(|error| error.into_inner());
    apply(&mut state);
}

pub fn running() -> bool {
    shared()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .running
}

fn stats_line(state: &State) -> String {
    if !state.running || state.fps == 0 {
        return state.message.clone();
    }
    format!(
        "{} fps · {} ms decode · queue {}",
        state.fps, state.decode_ms, state.queue
    )
}

/// Start a session on a worker thread. `device` is the TV's adb address.
pub fn start(device: Option<String>) {
    if running() {
        return;
    }
    let four_k = shared().lock().unwrap_or_else(|e| e.into_inner()).four_k;
    STOP.store(false, Ordering::Release);
    update(|state| {
        state.running = true;
        state.fps = 0;
        state.message = "Adding the virtual screen…".into();
    });
    let worker = std::thread::spawn(move || {
        let shared = shared();
        let display = match remotif_screen::virtual_display::AttachedDisplay::new(
            if four_k {
                (3840, 2160)
            } else {
                remotif_screen::virtual_display::DEFAULT_SIZE
            },
            remotif_screen::virtual_display::DEFAULT_HZ,
        ) {
            Ok(monitor) => monitor,
            Err(error) => {
                update(|state| {
                    state.running = false;
                    state.message = format!("The virtual screen is unavailable: {error}");
                });
                return;
            }
        };
        let monitor = &display.monitor;
        let config = MirrorConfig {
            monitor: MonitorSelector::StableId(monitor.stable_id.clone()),
            frame_rate: 60,
            // Dense motion at 40 Mb/s over a real link makes the sender drop
            // frames, and each drop corrupts the picture until the next
            // keyframe. 16 Mb/s at 1080p60 is 0.26 bits per pixel: still a
            // clean desktop, and it fits the link this TV actually has.
            bitrate: 16_000_000,
            keyframe_seconds: 2,
            show_cursor: true,
            codec: ScreenCodec::Hevc,
        };
        let options = Options {
            mirror: config,
            port: 5379,
            token: token(),
            host: local_ipv4(),
            serial: device.clone(),
            launch: device.is_some(),
            tv: device.as_deref().map(tv_address),
            psk: std::env::var("REMOTIF_TV_PSK").ok(),
            game_mode: true,
        };
        let mut session = match Session::start(options) {
            Ok(session) => session,
            Err(error) => {
                update(|state| {
                    state.running = false;
                    state.message = error;
                });
                return;
            }
        };
        update(|state| {
            state.message = if session.picture_from().is_some() {
                "Running · Game picture mode".into()
            } else {
                "Running · picture mode unchanged".into()
            };
        });
        while !STOP.load(Ordering::Acquire) && !session.stop_requested() {
            let snapshot = session.stats();
            let latest = snapshot.last_stats;
            let message = stats_line(&State {
                running: true,
                four_k,
                message: String::new(),
                fps: latest.map(|stats| stats.fps).unwrap_or_default(),
                decode_ms: latest.map(|stats| stats.decode_ms_p50).unwrap_or_default(),
                queue: latest.map(|stats| stats.queue_depth).unwrap_or_default(),
            });
            update(|state| {
                state.fps = latest.map(|stats| stats.fps).unwrap_or_default();
                state.decode_ms = latest.map(|stats| stats.decode_ms_p50).unwrap_or_default();
                state.queue = latest.map(|stats| stats.queue_depth).unwrap_or_default();
                state.message = message;
            });
            std::thread::sleep(Duration::from_millis(500));
        }
        let stopped = session.stop();
        drop(display);
        let detail = match stopped {
            Ok(stopped) => match stopped.picture_error {
                Some(error) => format!("Stopped, but the picture settings need a look: {error}"),
                None => "Stopped. Your picture settings are back.".into(),
            },
            Err(error) => format!("Stopped with an error: {error}"),
        };
        update(|state| {
            state.running = false;
            state.fps = 0;
            state.message = detail;
        });
        drop(shared);
    });
    *WORKER.lock().unwrap_or_else(|e| e.into_inner()) = Some(worker);
}

pub fn shutdown() {
    STOP.store(true, Ordering::Release);
    if let Some(worker) = WORKER.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = worker.join();
    }
}

pub fn stop() {
    STOP.store(true, Ordering::Release);
    update(|state| {
        state.message = "Stopping and restoring your picture settings…".into();
    });
}

fn tv_address(serial: &str) -> String {
    serial
        .rsplit_once(':')
        .map(|(host, _)| host)
        .unwrap_or(serial)
        .to_owned()
}

fn token() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    format!("{:016x}", nanos as u64)
}

fn local_ipv4() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| {
            socket.connect("8.8.8.8:80")?;
            socket.local_addr()
        })
        .map(|address| address.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".into())
}

impl TvApp {
    /// The second-monitor card on the TVs page.
    pub(super) fn second_monitor_card(
        &self,
        device: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // One guard, read once: taking several in one expression deadlocks a
        // non-reentrant mutex.
        let (running, four_k, message, fps, decode_ms, queue) = {
            let shared = shared();
            let state = shared.lock().unwrap_or_else(|error| error.into_inner());
            (
                state.running,
                state.four_k,
                state.message.clone(),
                state.fps,
                state.decode_ms,
                state.queue,
            )
        };
        let detail = stats_line(&State {
            running,
            four_k,
            message,
            fps,
            decode_ms,
            queue,
        });
        let has_tv = device.is_some();
        let start_target = device.clone();
        let mut card: Div = crate::ui::card()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(crate::ui::label("Second monitor"))
                    .when(running, |row| {
                        row.child(crate::ui::badge("Running", crate::ui::Tone::Success))
                    }),
            )
            .child(crate::ui::body(
                "Adds a virtual screen to your desktop and shows it on your TV. Windows places it \
                 next to your main screen; move it in Display settings like any other monitor. \
                 Game picture mode is used while it runs, and your picture settings are put back after.",
            ));
        card = card.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    crate::components::control(
                        "second-monitor-1080p",
                        "1080p / 60 fps",
                        if !four_k {
                            crate::components::ButtonKind::Primary
                        } else {
                            crate::components::ButtonKind::Secondary
                        },
                        !running,
                    )
                    .on_click(cx.listener(|_, _, _, cx| {
                        update(|state| state.four_k = false);
                        cx.notify();
                    })),
                )
                .child(
                    crate::components::control(
                        "second-monitor-4k",
                        "4K / 60 fps",
                        if four_k {
                            crate::components::ButtonKind::Primary
                        } else {
                            crate::components::ButtonKind::Secondary
                        },
                        !running,
                    )
                    .on_click(cx.listener(|_, _, _, cx| {
                        update(|state| state.four_k = true);
                        cx.notify();
                    })),
                ),
        );
        card = card.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    crate::components::control(
                        "second-monitor-toggle",
                        if running {
                            "Stop"
                        } else {
                            "Start second monitor"
                        },
                        if running {
                            crate::components::ButtonKind::Secondary
                        } else {
                            crate::components::ButtonKind::Primary
                        },
                        running || has_tv,
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if crate::second_monitor_ui::running() {
                            crate::second_monitor_ui::stop();
                        } else {
                            crate::second_monitor_ui::start(start_target.clone());
                        }
                        cx.notify();
                    })),
                )
                .when(!detail.is_empty(), |row| {
                    row.child(crate::ui::meta(detail).max_w(px(420.)))
                })
                .when(!has_tv && !running, |row| {
                    row.child(crate::ui::meta(
                        "Connect a TV first, or it has nowhere to show the screen.",
                    ))
                }),
        );
        card.into_any_element()
    }
}
