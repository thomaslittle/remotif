//! Cleanup lifecycle shares the existing runtime busy/identity lock.
use crate::{
    native,
    runtime::{DeviceAccess, Runtime, State},
};
use std::collections::BTreeSet;
use tvadb::{
    Engine,
    debloat::{Backup, Inventory, Plan},
};

#[derive(Clone, Debug, Default)]
pub struct DebloatState {
    pub reading: bool,
    pub inventory: Option<Inventory>,
    pub selected: BTreeSet<String>,
    pub plan: Option<Plan>,
    pub confirming: bool,
    pub backup: Option<Backup>,
    pub message: String,
    pub error: bool,
    pub demo_states: Option<std::collections::BTreeMap<String, u8>>,
}
impl DebloatState {
    pub fn clear_preview(&mut self) {
        self.reading = false;
        self.inventory = None;
        self.selected.clear();
        self.plan = None;
        self.confirming = false;
    }
}
fn catalog() -> tvadb::Preset {
    serde_json::from_str(include_str!("../../../../schema/presets/catalog.json"))
        .expect("bundled catalog")
}
/// Desktop-only recovery discovery; the shared native adapter is also built by tvctl.
pub fn latest_backup() -> Option<Backup> {
    let path = std::fs::read_to_string(native::data().join("latest-debloat.txt")).ok()?;
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > 1024 * 1024 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}
fn target(s: &State) -> Option<String> {
    s.selected_device
        .and_then(|i| s.devices.get(i))
        .filter(|t| t.state == "device")
        .map(|t| t.id.clone())
}
impl Runtime {
    pub fn debloat_refresh(&self) {
        let (id, demo, demo_states) = {
            let mut s = self.shared.lock().unwrap();
            if s.busy || s.debloat.reading {
                return;
            }
            s.debloat.clear_preview();
            let Some(id) = target(&s) else {
                s.debloat.message = "Connect your TV to read installed apps.".into();
                return;
            };
            if !s.demo && (self.access != DeviceAccess::Full || !s.inventory_ready()) {
                s.debloat.message = "Connect and inspect your TV before cleanup.".into();
                return;
            }
            s.debloat.reading = true;
            s.debloat.message = "Reading installed apps and exact user states…".into();
            s.debloat.error = false;
            (id, s.demo, s.debloat.demo_states.clone())
        };
        let this = self.clone();
        std::thread::spawn(move || {
            let result = if demo {
                let mut engine = crate::debloat_fake::engine(&id);
                if let Some(states) = demo_states {
                    engine.transport.states = states;
                }
                engine.debloat_inventory(&catalog())
            } else {
                Engine::new(
                    native::NativeTransport::new(),
                    native::Disk::new(&id),
                    id.clone(),
                )
                .debloat_inventory(&catalog())
            };
            let mut s = this.shared.lock().unwrap();
            if target(&s).as_deref() != Some(&id) || s.demo != demo {
                return;
            }
            s.debloat.reading = false;
            if s.busy {
                return;
            }
            if !demo {
                s.debloat.backup = latest_backup().filter(|b| b.plan.device == id);
            }
            match result {
                Ok(inventory) => {
                    s.debloat.inventory = Some(inventory);
                    s.debloat.message = "Select apps to turn off for the TV owner (user 0).".into();
                }
                Err(e) => {
                    s.debloat.error = true;
                    s.debloat.message = e;
                }
            }
        });
    }
    pub fn debloat_toggle(&self, id: &str) {
        let mut s = self.shared.lock().unwrap();
        if s.busy {
            return;
        }
        let eligible = s.debloat.inventory.as_ref().is_some_and(|i| {
            Some(i.device.clone()) == target(&s)
                && i.apps
                    .iter()
                    .any(|a| a.package == id && a.blocked.is_none())
        });
        if !eligible {
            return;
        }
        if !s.debloat.selected.remove(id) {
            s.debloat.selected.insert(id.into());
        }
        s.debloat.plan = None;
        s.debloat.confirming = false;
    }
    pub fn debloat_preview(&self) {
        let mut s = self.shared.lock().unwrap();
        if s.busy {
            return;
        }
        let result = s
            .debloat
            .inventory
            .as_ref()
            .ok_or("Read installed apps first.")
            .and_then(|i| {
                if Some(i.device.clone()) != target(&s) {
                    return Err("TV selection changed.");
                }
                Ok(i)
            })
            .map_err(str::to_owned)
            .and_then(|i| i.plan(&s.debloat.selected));
        match result {
            Ok(plan) => {
                s.debloat.message = format!(
                    "Review {} selected apps before continuing.",
                    plan.changes.len()
                );
                s.debloat.plan = Some(plan);
                s.debloat.confirming = false;
                s.debloat.error = false;
            }
            Err(e) => {
                s.debloat.message = e;
                s.debloat.error = true;
            }
        }
    }
    pub fn debloat_confirmation(&self) {
        let mut s = self.shared.lock().unwrap();
        if !s.busy
            && s.debloat
                .plan
                .as_ref()
                .is_some_and(|p| Some(p.device.clone()) == target(&s))
        {
            s.debloat.confirming = true;
            s.debloat.message = "Only the listed apps are part of this cleanup.".into();
        }
    }
    pub fn debloat_back(&self) {
        let mut s = self.shared.lock().unwrap();
        if s.busy {
            return;
        }
        if s.debloat.confirming {
            s.debloat.confirming = false;
            s.debloat.message = "Review the selected apps before continuing.".into();
        } else {
            s.debloat.plan = None;
            s.debloat.message = "Select apps to turn off for the TV owner (user 0).".into();
        }
    }
    pub fn debloat_execute(&self, undo: bool) {
        let (id, demo, plan, backup, initial_demo_states) = {
            let mut s = self.shared.lock().unwrap();
            if s.busy || (!s.demo && (self.access != DeviceAccess::Full || !s.inventory_ready())) {
                return;
            }
            let Some(id) = target(&s) else {
                return;
            };
            let plan = s.debloat.plan.clone();
            let backup = s.debloat.backup.clone();
            if undo {
                if !backup.as_ref().is_some_and(|b| b.plan.device == id) {
                    return;
                }
            } else if !s.debloat.confirming || !plan.as_ref().is_some_and(|p| p.device == id) {
                return;
            }
            s.busy = true;
            s.debloat.confirming = false;
            s.debloat.error = false;
            s.debloat.message = if undo {
                "Restoring exact original app states…"
            } else {
                "Saving your backup, then turning off selected apps…"
            }
            .into();
            (id, s.demo, plan, backup, s.debloat.demo_states.clone())
        };
        let this = self.clone();
        std::thread::spawn(move || {
            let backup_id = format!(
                "cleanup.{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            );
            let mut saved = backup.clone();
            let mut demo_states = None;
            let result = if demo {
                let mut engine = crate::debloat_fake::engine(&id);
                if let Some(states) = initial_demo_states {
                    engine.transport.states = states;
                } else if undo {
                    engine.transport.load_disabled(backup.as_ref().unwrap());
                }
                let result = if undo {
                    engine.debloat_restore(backup.as_ref().unwrap(), &catalog())
                } else {
                    engine
                        .debloat_apply(plan.as_ref().unwrap(), &catalog(), &backup_id)
                        .map(|_| ())
                };
                if let Some(b) = engine.storage.backup {
                    saved = Some(b);
                }
                demo_states = Some(engine.transport.states);
                result
            } else {
                let mut engine = Engine::new(
                    native::NativeTransport::new(),
                    native::Disk::new(&id),
                    id.clone(),
                );
                let result = if undo {
                    engine.debloat_restore(backup.as_ref().unwrap(), &catalog())
                } else {
                    engine
                        .debloat_apply(plan.as_ref().unwrap(), &catalog(), &backup_id)
                        .map(|_| ())
                };
                saved = latest_backup().filter(|b| b.plan.device == id);
                result
            };
            let mut s = this.shared.lock().unwrap();
            s.busy = false;
            s.debloat.backup = saved;
            s.debloat.demo_states = demo_states;
            s.debloat.plan = None;
            s.debloat.inventory = None;
            s.debloat.selected.clear();
            match result {
                Ok(()) => {
                    s.debloat.message = if undo { "Original install and enabled states verified. Backup kept on this computer." } else { "Selected apps are off. APKs and app data remain on your TV. Undo is ready." }.into();
                    if undo {
                        s.debloat.backup = None;
                    }
                }
                Err(e) => {
                    s.debloat.error = true;
                    s.debloat.message = e;
                }
            }
        });
    }
}
