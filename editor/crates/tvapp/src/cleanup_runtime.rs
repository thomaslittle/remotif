//! Desktop cleanup session. Shares runtime busy/selection guards with the existing app.
use crate::{
    native,
    runtime::{DeviceAccess, Runtime},
};
use tvadb::{
    Engine,
    cleanup::{Inventory, Plan},
};

fn latest_cleanup() -> Option<Plan> {
    let path = std::path::PathBuf::from(
        std::fs::read_to_string(native::data().join("latest-cleanup.txt")).ok()?,
    );
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

#[derive(Clone, Debug, Default)]
pub struct Session {
    pub reading: bool,
    pub inventory: Option<Inventory>,
    pub preview: Option<Plan>,
    pub undo: Option<Plan>,
    pub message: String,
    pub error: bool,
}
impl Runtime {
    pub fn cleanup_read(&self) {
        let (tv, demo) = {
            let mut state = self.shared.lock().unwrap();
            if state.busy || state.cleanup.reading {
                return;
            }
            let Some(tv) = state
                .selected_device
                .and_then(|i| state.devices.get(i))
                .cloned()
            else {
                return;
            };
            if tv.state != "device"
                || (!state.demo
                    && (self.access == DeviceAccess::Offline || !state.inventory_ready()))
            {
                return;
            }
            state.cleanup.reading = true;
            state.cleanup.inventory = None;
            state.cleanup.preview = None;
            state.cleanup.message = "Reading supported services and exact DNS settings…".into();
            state.cleanup.error = false;
            (tv, state.demo)
        };
        let this = self.clone();
        std::thread::spawn(move || {
            let result = if demo {
                #[cfg(any(test, feature = "headless"))]
                {
                    demo_engine(&tv.id).cleanup_inventory()
                }
                #[cfg(not(any(test, feature = "headless")))]
                {
                    Err("Demo cleanup is available in the offline review build.".into())
                }
            } else {
                Engine::new(
                    native::NativeTransport::new(),
                    native::Disk::new(&tv.id),
                    tv.id.clone(),
                )
                .cleanup_inventory()
            };
            let mut state = this.shared.lock().unwrap();
            if state
                .selected_device
                .and_then(|i| state.devices.get(i))
                .map(|t| &t.id)
                != Some(&tv.id)
            {
                return;
            }
            state.cleanup.reading = false;
            if state.busy {
                return;
            }
            match result {
                Ok(inventory) => {
                    state.cleanup.inventory = Some(inventory);
                    state.cleanup.message =
                        "Choose only the changes you want. Nothing has been changed.".into();
                    if !demo {
                        state.cleanup.undo =
                            latest_cleanup().filter(|p| p.original.device == tv.id);
                    }
                }
                Err(error) => {
                    state.cleanup.error = true;
                    state.cleanup.message = error;
                }
            }
        });
    }
    pub fn cleanup_preview(&self, packages: Vec<String>, host: Option<String>) {
        let mut state = self.shared.lock().unwrap();
        if state.busy {
            return;
        }
        let Some(inventory) = state.cleanup.inventory.clone() else {
            return;
        };
        let result = Plan::new(inventory, packages, host);
        state.cleanup.error = result.is_err();
        match result {
            Ok(plan) => {
                state.cleanup.preview = Some(plan);
                state.cleanup.message =
                    "Review every command, then confirm this TV and plan.".into();
            }
            Err(error) => {
                state.cleanup.preview = None;
                state.cleanup.message = error;
            }
        }
    }
    /// Ad-blocking DNS, plus any still-enabled Sony promo targets. Leaves a one-click undo.
    pub fn apply_adguard(&self) {
        self.adguard(false);
    }
    pub fn undo_adguard(&self) {
        self.adguard(true);
    }
    fn adguard(&self, undo: bool) {
        if self.access != DeviceAccess::Full || self.state().busy || self.state().demo {
            return;
        }
        let Some(tv) = ({
            let state = self.state();
            state
                .selected_device
                .and_then(|index| state.devices.get(index))
                .filter(|tv| tv.state == "device")
                .cloned()
        }) else {
            *self.note.lock().unwrap() = "Connect your TV first. DNS was not changed.".into();
            return;
        };
        let saved = if undo { latest_cleanup() } else { None };
        if undo && saved.is_none() {
            *self.note.lock().unwrap() = "No cleanup backup is on this computer.".into();
            return;
        }
        {
            let mut state = self.shared.lock().unwrap();
            state.busy = true;
            state.cleanup.error = false;
            state.cleanup.message = if undo {
                "Restoring DNS from the cleanup backup.".into()
            } else {
                "Saving a cleanup backup, then blocking ads.".into()
            };
        }
        let this = self.clone();
        std::thread::spawn(move || {
            let result: Result<(Option<Plan>, String), String> = (|| {
                let mut engine = Engine::new(
                    native::NativeTransport::new(),
                    native::Disk::new(&tv.id),
                    tv.id.clone(),
                );
                if undo {
                    let plan = saved.unwrap();
                    engine.cleanup_undo(&plan)?;
                    return Ok((
                        None::<Plan>,
                        "Ad blocking removed. DNS is back to the saved settings.".to_string(),
                    ));
                }
                let inventory = engine.cleanup_inventory()?;
                let packages = inventory
                    .targets
                    .iter()
                    .filter(|target| target.original <= 1)
                    .map(|target| target.package.clone())
                    .collect::<Vec<_>>();
                let plan = Plan::new(inventory, packages, Some("dns.adguard-dns.com".into()))?;
                engine.cleanup_apply(&plan, &plan.id)?;
                Ok((
                    Some(plan),
                    "Ad blocking is on. Private DNS is dns.adguard-dns.com.".to_string(),
                ))
            })();
            let mut state = this.shared.lock().unwrap();
            state.busy = false;
            match result {
                Ok((plan, message)) => {
                    state.cleanup.error = false;
                    state.cleanup.message = message.clone();
                    state.cleanup.undo = plan;
                    state.cleanup.preview = None;
                    *this.note.lock().unwrap() = message;
                }
                Err(error) => {
                    state.cleanup.error = true;
                    state.cleanup.message = error.clone();
                    *this.note.lock().unwrap() = error;
                }
            }
        });
    }
    pub fn cleanup_run(&self, confirmation: Option<String>) {
        let (plan, demo, undo) = {
            let mut state = self.shared.lock().unwrap();
            if state.busy || (!state.demo && self.access != DeviceAccess::Full) {
                return;
            }
            let undo = confirmation.is_none();
            let Some(plan) = (if undo {
                &state.cleanup.undo
            } else {
                &state.cleanup.preview
            })
            .clone() else {
                return;
            };
            let selected = state.selected_device.and_then(|i| state.devices.get(i));
            if !selected.is_some_and(|tv| tv.id == plan.original.device && tv.state == "device") {
                return;
            }
            if !undo && confirmation.as_deref() != Some(&plan.id) {
                return;
            }
            state.busy = true;
            state.cleanup.error = false;
            state.cleanup.message = if undo {
                "Restoring the exact cleanup backup…"
            } else {
                "Saving the cleanup backup before changing the TV…"
            }
            .into();
            (plan, state.demo, undo)
        };
        let this = self.clone();
        std::thread::spawn(move || {
            let result = if demo {
                #[cfg(any(test, feature = "headless"))]
                {
                    let mut engine = demo_engine(&plan.original.device);
                    if undo {
                        seed_applied(&mut engine.transport, &plan);
                        engine.cleanup_undo(&plan)
                    } else {
                        engine
                            .cleanup_apply(&plan, confirmation.as_deref().unwrap())
                            .map(|_| ())
                    }
                }
                #[cfg(not(any(test, feature = "headless")))]
                {
                    Err("Demo cleanup is available in the offline review build.".into())
                }
            } else {
                let mut engine = Engine::new(
                    native::NativeTransport::new(),
                    native::Disk::new(&plan.original.device),
                    plan.original.device.clone(),
                );
                if undo {
                    engine.cleanup_undo(&plan)
                } else {
                    engine
                        .cleanup_apply(&plan, confirmation.as_deref().unwrap())
                        .map(|_| ())
                }
            };
            let mut state = this.shared.lock().unwrap();
            state.busy = false;
            state.cleanup.error = result.is_err();
            match result {
                Ok(()) => {
                    state.cleanup.message = if undo {
                        "Original service states and DNS settings restored and verified."
                    } else {
                        "Selected service and DNS settings verified. Undo restores this exact backup."
                    }
                    .into();
                    state.cleanup.undo = if undo { None } else { Some(plan) };
                    state.cleanup.preview = None;
                    state.cleanup.inventory = None;
                }
                Err(error) => {
                    // A failed apply may have left a partial write. The durable backup remains usable.
                    if !demo {
                        state.cleanup.undo = latest_cleanup().filter(|p| p.id == plan.id);
                    }
                    state.cleanup.message = error;
                }
            }
        });
    }
}

#[cfg(any(test, feature = "headless"))]
pub fn demo_engine(device: &str) -> Engine<crate::cleanup_fake::Fake, crate::cleanup_fake::Memory> {
    let fake = crate::cleanup_fake::Fake {
        cleanup: true,
        ..Default::default()
    };
    Engine::new(fake, crate::cleanup_fake::Memory::default(), device.into())
}
#[cfg(any(test, feature = "headless"))]
pub fn seed_applied(fake: &mut crate::cleanup_fake::Fake, plan: &Plan) {
    for p in &plan.packages {
        fake.package_states.insert(p.clone(), 3);
    }
    if let Some(host) = &plan.dns_host {
        fake.settings
            .insert("private_dns_mode".into(), "hostname".into());
        fake.settings
            .insert("private_dns_specifier".into(), host.clone());
    }
}
