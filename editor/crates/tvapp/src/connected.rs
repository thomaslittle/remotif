//! Device-scoped background reads. Reads never reserve the mutation lock.
use crate::{
    runtime::{DeviceAccess, Runtime},
    *,
};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Connected {
    target: Option<String>,
    metadata_attempts: [u8; 3],
    retry_at: [Option<Instant>; 3],
    home_started: bool,
    cleanup_started: bool,
    debloat_started: bool,
    pub home: Arc<Mutex<Option<Result<Value, String>>>>,
}
impl Connected {
    fn poll_metadata_read(&mut self, runtime: &Runtime, target: &str, index: usize, now: Instant) {
        let status = match index {
            0 => runtime.health_read.lock().unwrap().clone(),
            1 => runtime.apps_read.lock().unwrap().clone(),
            _ => runtime.animation_read.lock().unwrap().clone(),
        };
        if self.metadata_attempts[index] == 0 {
            self.metadata_attempts[index] = 1;
            if status.device.as_deref() == Some(target) && status.reading {
                return;
            }
            Self::start_metadata_read(runtime, index);
            return;
        }
        if self.metadata_attempts[index] >= 2
            || status.device.as_deref() != Some(target)
            || status.reading
            || status.error.is_none()
        {
            return;
        }
        let retry_at = self.retry_at[index].get_or_insert(now + Duration::from_secs(5));
        if now >= *retry_at {
            self.metadata_attempts[index] = 2;
            self.retry_at[index] = None;
            Self::start_metadata_read(runtime, index);
        }
    }

    fn start_metadata_read(runtime: &Runtime, index: usize) {
        match index {
            0 => runtime.read_health(),
            1 => runtime.read_apps(),
            _ => runtime.read_animations(),
        }
    }

    pub fn poll(&mut self, runtime: &Runtime) {
        let state = runtime.state();
        let target = state
            .selected_device
            .and_then(|i| state.devices.get(i))
            .filter(|tv| tv.state == "device")
            .map(|tv| tv.id.clone());
        if self.target != target {
            *self = Self {
                target: target.clone(),
                ..Default::default()
            };
            if target.is_none() {
                runtime.reset_live_reads();
            }
        }
        if state.demo || runtime.access != DeviceAccess::Full || state.busy {
            return;
        }
        let Some(target) = target else {
            return;
        };
        let now = Instant::now();
        for index in 0..3 {
            self.poll_metadata_read(runtime, &target, index, now);
        }
        if !self.home_started {
            self.home_started = true;
            let result = self.home.clone();
            std::thread::spawn(move || {
                *result.lock().unwrap() = Some(crate::live_home::read(&target));
            });
        }
        if !state.inventory_ready() {
            return;
        }
        if !self.debloat_started
            || (state.debloat.inventory.is_none() && !state.debloat.reading && !state.debloat.error)
        {
            self.debloat_started = true;
            if state.debloat.inventory.is_none() {
                runtime.debloat_refresh();
            }
        }
        if !self.cleanup_started
            || (state.cleanup.inventory.is_none() && !state.cleanup.reading && !state.cleanup.error)
        {
            self.cleanup_started = true;
            if state.cleanup.inventory.is_none() {
                runtime.cleanup_read();
            }
        }
    }
    pub fn refresh_home(&mut self) {
        if let Some(target) = self.target.clone() {
            let result = self.home.clone();
            std::thread::spawn(move || {
                *result.lock().unwrap() = Some(crate::live_home::read(&target));
            });
        }
    }
}
impl TvApp {
    pub(super) fn installed_widgets_panel(&self) -> AnyElement {
        let home = self.connected_data.home.lock().unwrap();
        let mut panel = ui::card()
            .p(px(14.))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .id("installed-widget-list")
            .overflow_y_scroll()
            .gap(px(8.));
        match home.as_ref() {
            Some(Ok(value)) => {
                let layout = &value["layout"];
                if layout["showClock"] == true {
                    panel = panel.child(ui::row(
                        "widget-clock",
                        Some(bezel::icons::glyph::Clock),
                        "Clock",
                        "Time and date",
                    ));
                }
                if layout["weather"]["enabled"] == true {
                    panel = panel.child(ui::row(
                        "widget-weather",
                        None,
                        "Weather",
                        layout["weather"]["place"]
                            .as_str()
                            .unwrap_or("Configured location")
                            .to_string(),
                    ));
                }
                if layout["showQuote"] == true {
                    panel = panel.child(ui::row(
                        "widget-quote",
                        None,
                        "Quote",
                        layout["quote"].as_str().unwrap_or("").to_string(),
                    ));
                }
                panel = panel.child(ui::meta(
                    "Clock, weather and quote come from this TV's live Home settings. Motif cards are edited above.",
                ));
            }
            Some(Err(error)) => {
                panel = panel.child(ui::meta(self.private_text(error)));
            }
            None => {
                panel = panel.child(ui::meta("Loading widgets from your TV…"));
            }
        }
        panel.into_any_element()
    }
}
