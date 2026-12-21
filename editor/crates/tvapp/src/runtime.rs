//! Product state and asynchronous orchestration. The GPUI view consumes this API.
use crate::native;
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tvadb::{Engine, Entry, Options, Preset};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Setup,
    Searching,
    Found,
    Applying,
    Done,
    Restoring,
    Error,
}
/// Whether the selected TV has Remotif Home installed. Remotif Home is
/// optional; pages that only work through it say so instead of reporting a
/// foreign foreground app or a failed read. Read with the connection probe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HomePresence {
    /// Not read yet for this TV.
    #[default]
    Unknown,
    Missing,
    Installed,
}
impl HomePresence {
    pub fn missing(self) -> bool {
        matches!(self, Self::Missing)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepStatus {
    Pending,
    Running,
    Done,
    Error,
}
#[derive(Clone, Debug)]
pub struct Step {
    pub label: String,
    pub status: StepStatus,
}
#[derive(Clone, Debug)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub explanation: String,
    pub enabled: bool,
    pub installed: bool,
    pub unknown: bool,
    pub already_disabled: bool,
}
#[derive(Clone, Debug)]
pub struct Category {
    pub id: String,
    pub title: String,
    pub explanation: String,
    pub enabled: bool,
    pub entries: Vec<Choice>,
}
#[derive(Clone, Debug)]
pub struct Tv {
    pub name: String,
    pub state: String,
    pub id: String,
}
#[derive(Clone, Debug, Default)]
pub struct ReadStatus {
    pub device: Option<String>,
    pub reading: bool,
    pub error: Option<String>,
}
/// Exact identity of a saved backup: the TV it belongs to and its session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupId {
    pub device: String,
    pub session: String,
}
/// First-connection backup progress for the selected TV.
#[derive(Clone, Debug, PartialEq)]
pub enum FirstBackup {
    Idle,
    Saving,
    Saved(BackupId),
    Failed(String),
}
/// A restore may only use the exact backup the user confirmed, for the TV that
/// is selected now. Anything else is rejected before a TV is touched.
pub fn check_backup(
    saved: Option<&BackupId>,
    expected: &BackupId,
    selected: Option<&str>,
) -> Result<(), String> {
    match saved {
        None => Err("That backup is no longer on this computer. Nothing was changed.".into()),
        Some(saved) if saved != expected => {
            Err("A newer backup replaced that one. Nothing was changed.".into())
        }
        _ if selected != Some(expected.device.as_str()) => Err(
            "That backup belongs to a different TV. Switch to that TV to restore it. Nothing was changed."
                .into(),
        ),
        _ => Ok(()),
    }
}
#[derive(Clone, Debug)]
pub struct State {
    pub debloat: crate::debloat_runtime::DebloatState,
    pub cleanup: crate::cleanup_runtime::Session,
    pub phase: Phase,
    pub status: String,
    pub detail: String,
    pub devices: Vec<Tv>,
    pub selected_device: Option<usize>,
    pub categories: Vec<Category>,
    pub steps: Vec<Step>,
    pub before: Option<PathBuf>,
    pub after: Option<PathBuf>,
    pub composite: Option<PathBuf>,
    pub snapshot_available: bool,
    pub demo: bool,
    pub busy: bool,
    pub preset: usize,
    pub preview: Option<PathBuf>,
    pub changed_count: usize,
    pub elapsed_seconds: u64,
    pub video: Option<PathBuf>,
    pub inspected_device: Option<String>,
    pub verified_home: bool,
    /// Remotif Home presence on the selected TV, from its package list.
    pub home: HomePresence,
    pub interrupted_apply: bool,
    pub interrupted_restore: bool,
    /// The device whose last connection probe failed. Only a fresh successful
    /// probe of this same device may clear the Error; operation failures never
    /// set it, so they are never healed as if they were a disconnect.
    pub connection_error: Option<String>,
    pub first_backup: FirstBackup,
}
impl State {
    /// Connection readiness is independent of the last completed operation.
    pub fn idle_connected(&self) -> bool {
        !self.busy
            && matches!(self.phase, Phase::Found | Phase::Done)
            && self
                .selected_device
                .and_then(|i| self.devices.get(i))
                .is_some_and(|tv| tv.state == "device")
    }
    pub fn inventory_ready(&self) -> bool {
        self.selected_device
            .and_then(|i| self.devices.get(i))
            .is_some_and(|tv| {
                tv.state == "device" && self.inspected_device.as_deref() == Some(tv.id.as_str())
            })
    }
    /// A retry is allowed only for a connection-health error on the same
    /// selected device. Operation, security and approval failures return None.
    pub fn connection_retry(&self) -> Option<String> {
        if self.phase != Phase::Error
            || self.busy
            || self.interrupted_apply
            || self.interrupted_restore
        {
            return None;
        }
        let failed = self.connection_error.as_deref()?;
        let selected = self.selected_device.and_then(|i| self.devices.get(i))?;
        (selected.id == failed).then(|| selected.id.clone())
    }

    fn clear_inventory(&mut self) {
        self.debloat.clear_preview();
        self.cleanup = crate::cleanup_runtime::Session::default();
        self.inspected_device = None;
        self.preview = None;
        for category in &mut self.categories {
            for entry in &mut category.entries {
                entry.installed = false;
                entry.already_disabled = false;
            }
        }
        if let Some(unknown) = self.categories.iter_mut().find(|c| c.id == "unknown") {
            unknown.entries.clear();
        }
    }
}
pub use crate::native::{DeviceAccess, review_access};
#[derive(Clone)]
pub struct Runtime {
    pub shared: Arc<Mutex<State>>,
    scanning: Arc<AtomicBool>,
    pub access: DeviceAccess,
    pub note: Arc<Mutex<String>>,
    apk_preview_result: Arc<Mutex<Option<Result<crate::studio::ApkReview, String>>>>,
    /// Latest health lines loaded automatically from the connected TV.
    pub health_text: Arc<Mutex<String>>,
    pub health_read: Arc<Mutex<ReadStatus>>,
    /// Explicitly read Android animation settings, empty until requested.
    pub animation_text: Arc<Mutex<String>>,
    pub animation_read: Arc<Mutex<ReadStatus>>,
    /// Third-party package names read from the connected TV.
    pub apps_text: Arc<Mutex<String>>,
    pub apps_read: Arc<Mutex<ReadStatus>>,
    pub capture_state: Arc<Mutex<crate::captures::CaptureState>>,
    undo_session: Arc<Mutex<Option<(tvadb::Snapshot, PathBuf)>>>,
    restore_point: Arc<Mutex<Option<(tvadb::Snapshot, PathBuf)>>>,
    #[cfg(any(test, feature = "headless"))]
    pub inspection_fixture: Option<bool>,
}
pub(super) fn catalog() -> Preset {
    serde_json::from_str(include_str!("../../../../schema/presets/catalog.json"))
        .expect("bundled catalog")
}
fn categories() -> Vec<Category> {
    let definitions = [
        (
            "home",
            "Kill home-screen ads",
            "Replace Home. Stock Home is disabled only when your TV has a safe recovery screen.",
        ),
        (
            "telemetry",
            "Manufacturer telemetry",
            "Turn off verified manufacturer analytics.",
        ),
        (
            "manufacturer_content",
            "Manufacturer ads and content",
            "Remove optional promotion rows and showroom demos.",
        ),
        (
            "background",
            "Background junk",
            "Turn off verified cleaners and auto-install extras.",
        ),
        (
            "preloaded",
            "Preloaded extras",
            "Remove verified optional apps you did not choose.",
        ),
        (
            "ask_first",
            "Apps and services you use",
            "Optional media, games, voice, casting and updates. Always off in every preset.",
        ),
        (
            "dns",
            "Ad-blocking DNS",
            "Blocks many in-app ads; may break some apps. Always optional.",
        ),
        (
            "unknown",
            "Unknown, review",
            "Discovered software with no verified rule. Never selected automatically.",
        ),
    ];
    let all = catalog();
    definitions
        .into_iter()
        .map(|(id, title, explanation)| Category {
            id: id.into(),
            title: title.into(),
            explanation: explanation.into(),
            enabled: ["home", "telemetry", "manufacturer_content", "preloaded"].contains(&id),
            entries: all
                .entries
                .iter()
                .filter(|e| e.category == id)
                .map(|e| {
                    let (name, detail) = e
                        .reason
                        .split_once(": ")
                        .or_else(|| e.reason.split_once("; "))
                        .map(|(name, rest)| (name, Some(rest)))
                        .unwrap_or((e.reason.as_str(), None));
                    let explanation = detail.map_or_else(
                        || format!("{} · {} risk", e.vendor, e.risk),
                        |rest| {
                            let mut text = rest.to_string();
                            if let Some(first) = text.chars().next()
                                && first.is_ascii_lowercase()
                            {
                                text.replace_range(..1, &first.to_ascii_uppercase().to_string());
                            }
                            text
                        },
                    );
                    Choice {
                        id: e.package.clone(),
                        name: name.into(),
                        explanation,
                        enabled: id != "ask_first",
                        installed: false,
                        unknown: false,
                        already_disabled: false,
                    }
                })
                .collect(),
        })
        .collect()
}
// UI-only fixture. Counts describe a typical demonstration, never a real TV run.
const RESTORE_DEMO_STEPS: [&str; 5] = [
    "Read your saved settings",
    "Turn your old apps back on",
    "Bring back your old Home screen",
    "Restore your keyboard and settings",
    "Check your TV",
];
const DEMO_STEPS: [&str; 6] = [
    "Save original settings",
    "Turn off ads and extras",
    "Set up your new Home screen",
    "Check your new Home screen",
    "Check your apps and keyboard",
    "Verify your chosen changes",
];
fn demo_inventory(s: &mut State) {
    let mut remaining = 10;
    for c in &mut s.categories {
        for e in &mut c.entries {
            e.installed = c.enabled && remaining > 0;
            e.already_disabled = false;
            if e.installed {
                remaining -= 1;
            }
        }
    }
}
impl Runtime {
    pub fn new() -> Self {
        Self::with_access(DeviceAccess::Full)
    }
    pub fn with_access(access: DeviceAccess) -> Self {
        let undo_session = if access == DeviceAccess::Full {
            native::latest()
        } else {
            None
        };
        let snapshot_available = undo_session.is_some();
        Self {
            shared: Arc::new(Mutex::new(State {
                debloat: crate::debloat_runtime::DebloatState::default(),
                cleanup: crate::cleanup_runtime::Session::default(),
                phase: Phase::Setup,
                status: "Let's find your TV".into(),
                detail: "Connect your TV and this computer to the same Wi-Fi.".into(),
                devices: Vec::new(),
                selected_device: None,
                categories: categories(),
                steps: Vec::new(),
                before: None,
                after: None,
                composite: None,
                snapshot_available,
                demo: false,
                busy: false,
                preset: 1,
                preview: None,
                changed_count: 0,
                elapsed_seconds: 0,
                video: None,
                inspected_device: None,
                verified_home: false,
                home: HomePresence::Unknown,
                interrupted_apply: false,
                interrupted_restore: false,
                connection_error: None,
                first_backup: FirstBackup::Idle,
            })),
            undo_session: Arc::new(Mutex::new(undo_session)),
            restore_point: Arc::new(Mutex::new(if access == DeviceAccess::Full {
                native::latest_restore_point()
            } else {
                None
            })),
            scanning: Arc::new(AtomicBool::new(false)),
            note: Arc::new(Mutex::new(String::new())),
            apk_preview_result: Arc::new(Mutex::new(None)),
            health_text: Arc::new(Mutex::new(String::new())),
            health_read: Arc::new(Mutex::new(ReadStatus::default())),
            animation_text: Arc::new(Mutex::new(String::new())),
            animation_read: Arc::new(Mutex::new(ReadStatus::default())),
            apps_text: Arc::new(Mutex::new(String::new())),
            apps_read: Arc::new(Mutex::new(ReadStatus::default())),
            capture_state: Arc::new(Mutex::new(crate::captures::CaptureState::default())),
            access,
            #[cfg(any(test, feature = "headless"))]
            inspection_fixture: None,
        }
    }
    pub fn state(&self) -> State {
        self.shared.lock().unwrap().clone()
    }
    pub fn store_apk_preview(&self, result: Result<crate::studio::ApkReview, String>) {
        *self.apk_preview_result.lock().unwrap() = Some(result);
    }
    pub fn take_apk_preview(&self) -> Option<Result<crate::studio::ApkReview, String>> {
        self.apk_preview_result.lock().unwrap().take()
    }
    pub fn demo_stage(&self, phase: Phase) {
        self.set_demo(true);
        self.edit(|s| {
            s.phase = phase;
            s.devices = vec![Tv {
                name: "Living Room · BRAVIA".into(),
                state: "device".into(),
                id: "demo".into(),
            }];
            s.selected_device = Some(0);
            demo_inventory(s);
            s.changed_count = 10;
            s.elapsed_seconds = 12;
            s.verified_home = phase == Phase::Done;
            s.status = match phase {
                Phase::Searching => "Demo: looking for your TV",
                Phase::Found => "Demo TV found",
                Phase::Applying => "Demo: applying your choices",
                Phase::Restoring => "Demo: restoring original settings",
                Phase::Done => "Demo complete",
                _ => "Demo — no TV changes",
            }
            .into();
            s.detail = "Demo fixture only. No TV is connected or changed.".into();
            s.snapshot_available = matches!(phase, Phase::Done | Phase::Restoring);
            s.steps = if matches!(phase, Phase::Applying | Phase::Restoring) {
                (if phase == Phase::Restoring {
                    &RESTORE_DEMO_STEPS[..]
                } else {
                    &DEMO_STEPS[..]
                })
                .iter()
                .enumerate()
                .map(|(i, label)| Step {
                    label: (*label).into(),
                    status: if i < 2 {
                        StepStatus::Done
                    } else if i == 2 {
                        StepStatus::Running
                    } else {
                        StepStatus::Pending
                    },
                })
                .collect()
            } else {
                Vec::new()
            };
        });
    }
    fn edit(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.shared.lock().unwrap());
    }
    pub(crate) fn reset_live_reads(&self) {
        self.health_text.lock().unwrap().clear();
        self.health_read
            .lock()
            .unwrap()
            .clone_from(&ReadStatus::default());
        self.animation_text.lock().unwrap().clear();
        self.animation_read
            .lock()
            .unwrap()
            .clone_from(&ReadStatus::default());
        self.apps_text.lock().unwrap().clear();
        self.apps_read
            .lock()
            .unwrap()
            .clone_from(&ReadStatus::default());
    }
    /// A connection-health failure: unlike an operation failure this may be
    /// cleared later by a successful probe of the very same device.
    fn fail_connection(&self, address: String, error: String) {
        self.edit(|s| {
            s.interrupted_apply = false;
            s.interrupted_restore = false;
            s.phase = Phase::Error;
            s.status = "Your TV needs a little help".into();
            s.detail = error;
            s.busy = false;
            s.connection_error = Some(address);
            s.clear_inventory();
        });
    }
    fn fail(&self, error: String) {
        self.edit(|s| {
            s.interrupted_apply = s.phase == Phase::Applying;
            s.interrupted_restore = s.phase == Phase::Restoring;
            s.connection_error = None;
            s.phase = Phase::Error;
            s.status = "Your TV needs a little help".into();
            s.detail = error;
            s.busy = false;
            s.snapshot_available = self.undo_session.lock().unwrap().is_some();
            if let Some(step) = s.steps.iter_mut().find(|s| s.status == StepStatus::Running) {
                step.status = StepStatus::Error;
            }
        });
    }
    pub fn set_demo(&self, enabled: bool) {
        self.edit(|s| {
            if !s.busy {
                s.debloat = crate::debloat_runtime::DebloatState::default();
                s.demo = enabled;
                s.phase = Phase::Setup;
                s.status = if enabled {
                    "Demo — no TV changes"
                } else {
                    "Let's find your TV"
                }
                .into();
                s.detail = if enabled {
                    "A clearly simulated walkthrough. Real mode never falls back to demo."
                } else {
                    "Connect your TV and this computer to the same Wi-Fi."
                }
                .into();
                s.before = None;
                s.after = None;
                s.composite = None;
                s.preview = None;
                s.steps.clear();
                s.devices.clear();
                s.selected_device = None;
                s.clear_inventory();
                self.reset_live_reads();
                s.verified_home = false;
                s.home = HomePresence::Unknown;
                s.first_backup = FirstBackup::Idle;
                s.snapshot_available = !enabled && self.undo_session.lock().unwrap().is_some();
            }
        });
    }
    pub fn choose_preset(&self, index: usize) {
        self.edit(|s| {
            if s.busy {
                return;
            }
            s.preset = index.min(2);
            for c in &mut s.categories {
                c.enabled = match s.preset {
                    0 => ["home", "manufacturer_content"].contains(&c.id.as_str()),
                    1 => ["home", "telemetry", "manufacturer_content", "preloaded"]
                        .contains(&c.id.as_str()),
                    _ => [
                        "home",
                        "telemetry",
                        "manufacturer_content",
                        "preloaded",
                        "background",
                    ]
                    .contains(&c.id.as_str()),
                };
                for entry in &mut c.entries {
                    entry.enabled = !entry.unknown && c.id != "ask_first";
                }
            }
        });
    }
    pub fn set_category(&self, id: &str, enabled: bool) {
        self.edit(|s| {
            if !s.busy
                && let Some(c) = s.categories.iter_mut().find(|c| c.id == id)
            {
                c.enabled = enabled;
            }
        });
    }
    pub fn set_entry(&self, id: &str, enabled: bool) {
        self.edit(|s| {
            if !s.busy {
                for c in &mut s.categories {
                    if let Some(index) = c.entries.iter().position(|e| e.id == id) {
                        if c.entries[index].already_disabled {
                            continue;
                        }
                        if enabled && !c.enabled {
                            // A row switch selects this app, not the parent's latent siblings.
                            for entry in &mut c.entries {
                                entry.enabled = false;
                            }
                            c.enabled = true;
                        }
                        c.entries[index].enabled = enabled;
                    }
                }
            }
        });
    }
    /// Drop the selected TV from this session. Nothing is sent to the TV.
    pub fn disconnect(&self) {
        self.edit(|s| {
            if s.busy {
                return;
            }
            s.devices.clear();
            self.reset_live_reads();
            s.selected_device = None;
            s.home = HomePresence::Unknown;
            s.clear_inventory();
            s.phase = Phase::Setup;
            s.status = "Connect your TV".into();
            s.detail = "The TV was not changed. Connect again when you want to.".into();
        });
    }
    pub fn select_device(&self, index: usize) {
        self.edit(|s| {
            if index < s.devices.len() && !s.busy && s.selected_device != Some(index) {
                s.clear_inventory();
                self.reset_live_reads();
                s.selected_device = Some(index);
            }
        });
    }
    pub fn scan(&self) {
        if self.access == DeviceAccess::Offline {
            return;
        }
        if self.state().busy || self.scanning.swap(true, Ordering::SeqCst) {
            return;
        }
        let this = self.clone();
        self.edit(|s| {
            if matches!(s.phase, Phase::Setup | Phase::Error) {
                s.clear_inventory();
                s.devices.clear();
                s.selected_device = None;
                self.reset_live_reads();
                s.phase = Phase::Searching;
                s.status = "Looking for your TV".into();
                s.detail = "Keep your TV on. Allow this computer when your TV asks.".into();
            }
        });
        std::thread::spawn(move || {
            if this.state().demo {
                std::thread::sleep(Duration::from_millis(900));
                this.edit(|s| {
                    s.devices = vec![Tv {
                        name: "Living Room · BRAVIA".into(),
                        state: "device".into(),
                        id: "demo".into(),
                    }];
                    s.selected_device = Some(0);
                    s.phase = Phase::Found;
                    s.status = "Demo TV found".into();
                    s.detail = "Demo — no real TV is connected.".into();
                    demo_inventory(s);
                });
            } else {
                // A TV this computer already used drops its network ADB session
                // when it sleeps or the router renews it; reconnect it before
                // looking so it is found without manual steps.
                reconnect_known_tvs();
                // Both discovery channels run at the same time, through the dedicated server.
                let devices = std::thread::spawn(|| {
                    Engine::new(
                        native::NativeTransport::new(),
                        native::Disk::new("discovery"),
                        String::new(),
                    )
                    .discover()
                });
                let services = Engine::new(
                    native::NativeTransport::new(),
                    native::Disk::new("discovery"),
                    String::new(),
                )
                .services();
                let devices = devices
                    .join()
                    .unwrap_or_else(|_| Err("TV search stopped unexpectedly.".into()));
                let mut found = devices
                    .as_ref()
                    .map(|v| {
                        v.iter()
                            .map(|d| Tv {
                                name: d.name.clone(),
                                state: d.state.clone(),
                                id: d.id.clone(),
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                if let Ok(services) = services {
                    for line in services.lines() {
                        let parts = line.split_whitespace().collect::<Vec<_>>();
                        if let Some(address) = parts.last()
                            && address.contains(':')
                            && parts.iter().any(|p| p.contains("_adb"))
                            && !found.iter().any(|d| d.id == *address)
                        {
                            found.push(Tv {
                                name: "Your TV".into(),
                                state: if line.contains("pairing") {
                                    "pairing"
                                } else {
                                    "discovered"
                                }
                                .into(),
                                id: address.to_string(),
                            });
                        }
                    }
                }
                // Several ADB devices can be attached at once (for example a
                // phone used for other work). Probe each one's build
                // characteristics and list Android TVs first, so the automatic
                // first choice and "Choose your TV" land on the television.
                let mut televisions = std::collections::BTreeMap::new();
                for tv in &found {
                    if tv.state == "device" {
                        televisions.insert(tv.id.clone(), looks_like_tv(&tv.id));
                    }
                }
                found.sort_by_key(|tv| {
                    (
                        !televisions.get(&tv.id).copied().unwrap_or(false),
                        tv.state != "device",
                    )
                });
                remember_tvs(&found);
                if !this.state().busy {
                    this.edit(|s| {
                        // A discovery result must not replace a newer connection/inventory or its error.
                        if s.busy
                            || s.inventory_ready()
                            || !matches!(s.phase, Phase::Setup | Phase::Searching | Phase::Found)
                        {
                            return;
                        }
                        if !found.is_empty() {
                            s.clear_inventory();
                            s.devices = found;
                            s.selected_device = Some(0);
                            s.phase = Phase::Found;
                            s.status = "Your TV is nearby".into();
                            s.detail =
                                "Choose your TV to continue. If it asks, select Allow on the TV."
                                    .into();
                        } else if let Err(error) = devices {
                            s.phase = Phase::Error;
                            s.interrupted_apply = false;
                            s.interrupted_restore = false;
                            s.status = "Remotif could not look for your TV".into();
                            s.detail = error;
                        }
                    });
                }
            }
            this.scanning.store(false, Ordering::SeqCst);
        });
    }
    /// Manual input is a network address; discovered transport IDs stay opaque.
    pub fn connect(&self, address: String) {
        if self.access != DeviceAccess::Full {
            return;
        }
        let address = address.trim().to_owned();
        let address = if address.contains(':') {
            address
        } else {
            format!("{address}:5555")
        };
        self.start_connection(address);
    }
    pub fn inspect_selected(&self) {
        if self.access == DeviceAccess::Offline {
            return;
        }
        let state = self.state();
        if state.demo || state.inventory_ready() {
            return;
        }
        if let Some(tv) = state.selected_device.and_then(|i| state.devices.get(i)) {
            self.start_connection(tv.id.clone());
        }
    }
    fn begin_connection(&self, address: &str) -> bool {
        let mut state = self.shared.lock().unwrap();
        if state.busy {
            return false;
        }
        state.busy = true;
        state.clear_inventory();
        self.reset_live_reads();
        let index = if let Some(index) = state.devices.iter().position(|tv| tv.id == address) {
            state.devices[index].state = "inspecting".into();
            index
        } else {
            state.devices.push(Tv {
                name: "Your TV".into(),
                state: "inspecting".into(),
                id: address.into(),
            });
            state.devices.len() - 1
        };
        state.selected_device = Some(index);
        state.connection_error = None;
        if state.phase != Phase::Done {
            state.phase = Phase::Found;
        }
        state.status = "Checking your TV".into();
        state.detail = "Reading installed apps before you choose your changes…".into();
        true
    }
    fn start_connection(&self, address: String) {
        if !self.begin_connection(&address) {
            return;
        }
        let this = self.clone();
        std::thread::spawn(move || {
            #[cfg(any(test, feature = "headless"))]
            if let Some(disabled) = this.inspection_fixture {
                let mut engine = Engine::new(
                    crate::cleanup_fake::Fake {
                        disabled,
                        drop_gathin: true,
                        ..Default::default()
                    },
                    crate::cleanup_fake::Memory::default(),
                    address,
                );
                this.connect_and_inspect(&mut engine);
                return;
            }
            let mut engine = Engine::new(
                native::NativeTransport::new(),
                native::Disk::new(&address),
                address,
            );
            this.connect_and_inspect(&mut engine);
        });
    }
    fn connect_and_inspect<T: tvadb::Transport, S: tvadb::Storage>(
        &self,
        engine: &mut Engine<T, S>,
    ) {
        let address = engine.device.clone();
        if let Err(error) = engine.connect(&address).and_then(|_| self.inspect(engine)) {
            self.fail_connection(
                address,
                format!("Could not inspect your TV: {error} Reconnect and try again."),
            );
        }
    }
    pub fn pair(&self, address: String, code: String) {
        if self.access != DeviceAccess::Full {
            return;
        }
        if self.state().busy {
            return;
        }
        let this = self.clone();
        self.edit(|s| s.busy = true);
        std::thread::spawn(move || {
            let mut e = Engine::new(
                native::NativeTransport::new(),
                native::Disk::new("pairing"),
                String::new(),
            );
            match e.pair(&address, &code) {
                Ok(()) => {
                    this.edit(|s| {
                        s.busy = false;
                        s.status = "Paired with your TV".into();
                        s.detail =
                            "Enter the connection address shown on your TV, then Connect.".into();
                    });
                    this.scan();
                }
                Err(error) => this.fail(error),
            }
        });
    }
    fn inspect<T: tvadb::Transport, S: tvadb::Storage>(
        &self,
        engine: &mut Engine<T, S>,
    ) -> Result<(), String> {
        let snapshot = engine.snapshot(&Preset {
            name: "Discovery".into(),
            entries: Vec::new(),
        })?;
        let all = snapshot
            .enabled
            .union(&snapshot.disabled)
            .cloned()
            .collect::<Vec<_>>();
        let known = catalog();
        let model = snapshot
            .device_info
            .lines()
            .find(|l| l.starts_with("[ro.product.model]:"))
            .and_then(|l| l.split("]: [").nth(1))
            .unwrap_or("Your TV")
            .trim_end_matches(']')
            .to_owned();
        self.edit(|s| {
            if let Some(tv) = s.devices.get_mut(s.selected_device.unwrap_or(0)) {
                tv.name = model;
            }
            for c in &mut s.categories {
                for entry in &mut c.entries {
                    entry.installed = all.contains(&entry.id);
                    entry.already_disabled = snapshot.disabled.contains(&entry.id);
                }
            }
            if let Some(c) = s.categories.iter_mut().find(|c| c.id == "unknown") {
                c.entries = all
                    .iter()
                    .filter(|p| {
                        [
                            "com.sony.",
                            "com.xiaomi.",
                            "com.mitv.",
                            "com.tcl.",
                            "com.hisense.",
                        ]
                        .iter()
                        .any(|prefix| p.starts_with(prefix))
                            && !known.entries.iter().any(|e| &e.package == *p)
                            && !tvadb::protected(p, &snapshot.input_method)
                    })
                    .map(|p| Choice {
                        id: p.clone(),
                        name: "Unknown TV software".into(),
                        explanation: p.clone(),
                        enabled: false,
                        installed: true,
                        unknown: true,
                        already_disabled: snapshot.disabled.contains(p),
                    })
                    .collect();
            }
        });
        // Inspection is read-only. Any Home service change belongs to the
        // separately reviewed Apply workflow, even after reconnecting.
        // LivePreview owns the optional in-memory screen; inspection persists no image.
        self.edit(|s| {
            s.inspected_device = Some(snapshot.device.clone());
            s.home = if all.iter().any(|package| package == tvadb::LAUNCHER) {
                HomePresence::Installed
            } else {
                HomePresence::Missing
            };
            if let Some(tv) = s.devices.get_mut(s.selected_device.unwrap_or(0)) {
                tv.state = "device".into();
            }
            s.busy = false;
            s.status = "Your TV is connected".into();
            s.detail = "Choose what you want to change. Everything else stays as it is.".into();
        });
        Ok(())
    }
    fn progress(&self, label: &str) {
        self.edit(|s| {
            for step in &mut s.steps {
                if step.status == StepStatus::Running {
                    step.status = StepStatus::Done;
                }
            }
            s.steps.push(Step {
                label: label.into(),
                status: StepStatus::Running,
            });
            s.status = label.into();
            s.snapshot_available = !s.demo && self.undo_session.lock().unwrap().is_some();
        });
    }
    /// Includes raw transport identity and every choice; never display or export this token.
    pub fn review_identity(&self) -> String {
        Self::selection_identity(&self.state())
    }
    fn selection_identity(state: &State) -> String {
        format!(
            "{:?}",
            (
                state.demo,
                state
                    .selected_device
                    .and_then(|i| state.devices.get(i))
                    .map(|tv| (&tv.id, &tv.state)),
                &state.inspected_device,
                state
                    .categories
                    .iter()
                    .map(|c| (
                        &c.id,
                        c.enabled,
                        c.entries
                            .iter()
                            .map(|e| (&e.id, e.enabled, e.installed, e.already_disabled))
                            .collect::<Vec<_>>()
                    ))
                    .collect::<Vec<_>>()
            )
        )
    }
    pub fn apply_reviewed(&self, identity: &str) -> bool {
        self.start_apply(Some(identity))
    }
    #[cfg(test)]
    pub fn apply(&self) {
        self.start_apply(None);
    }
    fn start_apply(&self, identity: Option<&str>) -> bool {
        if self.access != DeviceAccess::Full {
            return false;
        }
        // Freeze the inspected selection under the same lock used by discovery and selection.
        let state = {
            let mut current = self.shared.lock().unwrap();
            if current.busy {
                return false;
            }
            if identity.is_some_and(|id| id != Self::selection_identity(&current)) {
                current.detail =
                    "Your TV or choices changed. Review the current plan before applying.".into();
                return false;
            }
            if !current.demo && current.inventory_ready() && current.snapshot_available {
                current.detail = "Undo the current session before applying a new setup. Its exact backup is still available.".into();
                return false;
            }
            let state = current.clone();
            if !state.demo && state.inventory_ready() {
                current.busy = true;
            }
            state
        };
        if state.demo {
            self.demo_apply();
            return true;
        }
        if !state.inventory_ready() {
            self.fail(
                "We need to inspect this TV's installed apps first. Reconnect and try again."
                    .into(),
            );
            return false;
        }
        let Some(tv) = state
            .selected_device
            .and_then(|i| state.devices.get(i))
            .cloned()
        else {
            self.scan();
            return false;
        };
        let mut entries = Vec::<Entry>::new();
        let known = catalog();
        for category in state.categories.iter().filter(|c| c.enabled) {
            if category.id == "dns" {
                continue;
            }
            for choice in category.entries.iter().filter(|c| c.enabled && c.installed) {
                if let Some(entry) = known.entries.iter().find(|e| e.package == choice.id) {
                    entries.push(entry.clone());
                } else if choice.unknown {
                    entries.push(Entry {
                        package: choice.id.clone(),
                        reason: "Explicit user selection after device discovery".into(),
                        risk: "high".into(),
                        source: "Actual connected TV package list; manually selected".into(),
                        category: "unknown".into(),
                        vendor: String::new(),
                    });
                }
            }
        }
        let home = state.categories.iter().any(|c| c.id == "home" && c.enabled);
        let dns = state.categories.iter().any(|c| c.id == "dns" && c.enabled);
        if dns {
            self.fail("Configure Private DNS in Ads and tracking so its exact settings have their own preview, confirmation and backup.".into());
            return false;
        }
        if !home && !dns && entries.is_empty() {
            self.fail("Choose at least one change before applying.".into());
            return false;
        }
        let apk = native::bundle().join(format!("{}-launcher.apk", tvadb::brand::SHORT_ID));
        if home && !apk.is_file() {
            self.fail("The Home screen installer is missing. Stage this build's launcher, then try again.".into());
            return false;
        }
        let this = self.clone();
        self.edit(|s| {
            s.busy = true;
            s.phase = Phase::Applying;
            s.steps.clear();
            s.status = "Starting your selected changes".into();
            s.detail = "Your original settings are saved before any changes.".into();
        });
        std::thread::spawn(move || {
            let start = Instant::now();
            let mut engine = Engine::new(
                native::NativeTransport::new(),
                native::Disk::new(&tv.id),
                tv.id.clone(),
            );
            if tv.state != "device"
                && let Err(error) = engine.connect(&tv.id)
            {
                this.fail(error);
                return;
            }
            let stock_home = state
                .categories
                .iter()
                .filter(|c| c.id == "home" && c.enabled)
                .flat_map(|c| c.entries.iter())
                .filter(|e| {
                    e.enabled
                        && e.installed
                        && [
                            "com.google.android.apps.tv.launcherx",
                            "com.google.android.tvlauncher",
                        ]
                        .contains(&e.id.as_str())
                })
                .map(|e| e.id.clone())
                .collect::<Vec<_>>();
            let options = Options {
                install_home: home,
                disable_stock_home: home && !stock_home.is_empty(),
                stock_home,
                dns_host: if dns {
                    Some("dns.adguard-dns.com".into())
                } else {
                    None
                },
            };
            let result = engine.apply_with_options(
                &Preset {
                    name: "Your choices".into(),
                    entries,
                },
                &apk.to_string_lossy(),
                &options,
                |label| this.progress(label),
            );
            let snapshot_path = engine.storage.directory.join("snapshot.json");
            if let Ok(bytes) = std::fs::read(&snapshot_path)
                && let Ok(snapshot) = serde_json::from_slice::<tvadb::Snapshot>(&bytes)
            {
                *this.undo_session.lock().unwrap() = Some((snapshot, snapshot_path));
            }
            match result {
                Ok(outcome) => {
                    let composite = engine.storage.directory.join("before-after.png");
                    let count = outcome.changed.len() + outcome.snapshot.stock_home_changed.len();
                    let elapsed = start.elapsed().as_secs();
                    let composed = native::compose(
                        &outcome.before,
                        &outcome.after,
                        &composite,
                        count,
                        elapsed,
                        outcome.snapshot.home_changed,
                    );
                    this.edit(|s| {
                        s.busy = false;
                        s.phase = Phase::Done;
                        s.status = "Your TV, your way".into();
                        s.detail = if outcome.notes.is_empty() {
                            "Your chosen changes passed their checks. Undo whenever you like."
                                .into()
                        } else {
                            outcome.notes.join(" ")
                        };
                        s.verified_home = outcome.snapshot.home_changed;
                        s.changed_count = count;
                        s.elapsed_seconds = elapsed;
                        s.before = Some(outcome.before.into());
                        s.after = Some(outcome.after.into());
                        s.composite = composed.ok().map(|_| composite);
                        s.snapshot_available = true;
                        if home {
                            s.home = HomePresence::Installed;
                        }
                        for step in &mut s.steps {
                            step.status = StepStatus::Done;
                        }
                    });
                }
                Err(error) => this.fail(error),
            }
        });
        true
    }
    pub fn restore(&self) {
        if self.access != DeviceAccess::Full {
            return;
        }
        let state = self.state();
        if state.busy {
            return;
        }
        if state.demo {
            self.edit(|s| {
                s.phase = Phase::Done;
                s.status = "Demo TV restored".into();
                s.detail = "Demo only — no real TV was changed.".into();
                s.snapshot_available = false;
            });
            return;
        }
        let undo_session = self.undo_session.lock().unwrap().clone();
        let Some((snapshot, path)) = undo_session else {
            self.fail("No saved TV session was found on this computer.".into());
            return;
        };
        self.restore_from(snapshot, path, false);
    }
    /// The saved backup, by exact identity. Demo runs report a labelled demo backup.
    pub fn saved_backup(&self) -> Option<BackupId> {
        let state = self.state();
        if state.demo {
            return state.snapshot_available.then(|| BackupId {
                device: "demo".into(),
                session: "demo".into(),
            });
        }
        if self.access != DeviceAccess::Full {
            return None;
        }
        self.undo_session
            .lock()
            .unwrap()
            .as_ref()
            .map(|(snapshot, _)| BackupId {
                device: snapshot.device.clone(),
                session: snapshot.session_id.clone(),
            })
    }
    /// A manual animation restore point never replaces setup Undo.
    pub fn saved_restore_point(&self) -> Option<BackupId> {
        if self.state().demo || self.access != DeviceAccess::Full {
            return None;
        }
        self.restore_point
            .lock()
            .unwrap()
            .as_ref()
            .map(|(snapshot, _)| BackupId {
                device: snapshot.device.clone(),
                session: snapshot.session_id.clone(),
            })
    }
    /// Test fixture: hold an undo snapshot as a finished run would.
    #[cfg(any(test, feature = "headless"))]
    pub(crate) fn hold_undo_session_for_test(&self, snapshot: tvadb::Snapshot) {
        *self.undo_session.lock().unwrap() = Some((snapshot, PathBuf::from("fixture-undo.json")));
    }
    pub fn backup_scope(&self, backup: &BackupId) -> String {
        for slot in [&self.undo_session, &self.restore_point] {
            let saved = slot.lock().unwrap();
            if let Some((snapshot, _)) = saved.as_ref()
                && snapshot.device == backup.device
                && snapshot.session_id == backup.session
            {
                let mut parts = vec!["saved animation speed".to_string()];
                if !snapshot.changed.is_empty() || !snapshot.stock_home_changed.is_empty() {
                    parts.push("the app states changed by that setup".into());
                }
                if snapshot.home_changed {
                    parts.push("the previous Home and accessibility settings".into());
                }
                if snapshot.dns_changed != Some(false) {
                    parts.push("the recorded Private DNS settings".into());
                }
                return format!(
                    "Restores {}. Other settings stay as they are.",
                    parts.join(", ")
                );
            }
        }
        "This backup is unavailable. Nothing can be restored.".into()
    }
    /// The first-connection backup saved for this TV, if any.
    pub fn first_backup_for(&self, device: &str) -> Option<BackupId> {
        let state = self.state();
        if let FirstBackup::Saved(id) = &state.first_backup
            && id.device == device
        {
            return Some(id.clone());
        }
        if state.demo || self.access != DeviceAccess::Full {
            return None;
        }
        crate::first_backup::load(&crate::first_backup::root(), device).map(|snapshot| BackupId {
            device: snapshot.device,
            session: snapshot.session_id,
        })
    }
    /// Read the selected TV's current setup and save it durably on this
    /// computer, then read it back. Only reads the TV; never changes it.
    /// Cheap launcher-presence probe. A TV can gain or lose Remotif Home
    /// outside this app (installed, uninstalled, restored), so the UI re-reads
    /// it while the connection is idle instead of trusting the last snapshot.
    pub fn probe_home(&self) {
        if self.access != DeviceAccess::Full {
            return;
        }
        let state = self.state();
        if state.demo || state.busy {
            return;
        }
        let Some(tv) = state
            .selected_device
            .and_then(|i| state.devices.get(i))
            .filter(|tv| tv.state == "device")
            .map(|tv| tv.id.clone())
        else {
            return;
        };
        let this = self.clone();
        std::thread::spawn(move || {
            let mut engine = Engine::new(
                native::NativeTransport::new(),
                native::Disk::new("home-presence"),
                tv.clone(),
            );
            let Ok(installed) = engine.package_present(tvadb::LAUNCHER) else {
                return;
            };
            this.edit(|s| {
                let still_selected = s
                    .selected_device
                    .and_then(|i| s.devices.get(i))
                    .is_some_and(|selected| selected.id == tv);
                if still_selected {
                    s.home = if installed {
                        HomePresence::Installed
                    } else {
                        HomePresence::Missing
                    };
                }
            });
        });
    }
    pub fn save_first_backup(&self) {
        let state = self.state();
        let Some(tv) = state
            .selected_device
            .and_then(|i| state.devices.get(i))
            .filter(|tv| tv.state == "device")
            .cloned()
        else {
            return;
        };
        if state.busy || state.first_backup == FirstBackup::Saving {
            return;
        }
        if state.demo {
            self.edit(|s| s.first_backup = FirstBackup::Saving);
            let this = self.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(900));
                this.edit(|s| {
                    s.first_backup = FirstBackup::Saved(BackupId {
                        device: tv.id,
                        session: "demo".into(),
                    })
                });
            });
            return;
        }
        if self.access != DeviceAccess::Full {
            self.edit(|s| {
                s.first_backup =
                    FirstBackup::Failed("Backups are off in this preview build.".into())
            });
            return;
        }
        self.edit(|s| {
            s.busy = true;
            s.first_backup = FirstBackup::Saving;
        });
        let this = self.clone();
        std::thread::spawn(move || {
            let mut engine = Engine::new(
                native::NativeTransport::new(),
                native::Disk::new(&tv.id),
                tv.id.clone(),
            );
            let result = crate::first_backup::record(&mut engine, &crate::first_backup::root());
            this.finish_first_backup(result);
        });
    }
    /// Read the TV and save a restorable point. This does not change the TV.
    /// The point does not claim DNS or Home, so Restore writes the saved
    /// animation scales and leaves DNS, the Home layout, and installed apps.
    pub fn save_restore_point(&self) {
        let state = self.state();
        let Some(tv) = state
            .selected_device
            .and_then(|i| state.devices.get(i))
            .filter(|tv| tv.state == "device")
            .cloned()
        else {
            *self.note.lock().unwrap() = "No TV is connected. Nothing was saved.".into();
            return;
        };
        if state.busy {
            *self.note.lock().unwrap() = "Wait for the current task to finish.".into();
            return;
        }
        if state.demo || self.access != DeviceAccess::Full {
            *self.note.lock().unwrap() = "Backups are off in this preview build.".into();
            return;
        }
        self.edit(|s| s.busy = true);
        *self.note.lock().unwrap() = "saving".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let mut engine = Engine::new(
                native::NativeTransport::new(),
                native::Disk::new(&tv.id),
                tv.id.clone(),
            );
            let result = (|| {
                engine.connect(&tv.id)?;
                let snapshot = engine.snapshot(&Preset {
                    name: "Restore point".into(),
                    entries: Vec::new(),
                })?;
                if snapshot.home_changed
                    || snapshot.dns_changed != Some(false)
                    || !snapshot.changed.is_empty()
                {
                    return Err(
                        "The restore point would own Home or DNS. Nothing was saved.".into(),
                    );
                }
                // Keep manual checkpoints separate from the setup Undo pointer.
                let path = engine.storage.directory.join("snapshot.json");
                native::durable_write(
                    &path,
                    &serde_json::to_vec_pretty(&snapshot).map_err(|e| e.to_string())?,
                )?;
                native::durable_write(
                    &native::data().join("latest-restore-point.txt"),
                    path.to_string_lossy().as_bytes(),
                )?;
                Ok((snapshot, path))
            })();
            match result {
                Ok((snapshot, path)) => {
                    let session = snapshot.session_id.clone();
                    *this.restore_point.lock().unwrap() = Some((snapshot, path));
                    this.edit(|s| {
                        s.busy = false;
                    });
                    *this.note.lock().unwrap() = session;
                }
                Err(error) => {
                    this.edit(|s| s.busy = false);
                    *this.note.lock().unwrap() = error;
                }
            }
        });
    }
    /// Record the outcome of a first-backup attempt for the onboarding step.
    pub fn finish_first_backup(&self, result: Result<BackupId, String>) {
        self.edit(|s| {
            s.busy = false;
            s.first_backup = match result {
                Ok(id) => FirstBackup::Saved(id),
                Err(error) => FirstBackup::Failed(error),
            };
        });
    }
    /// Restore exactly the confirmed backup, only for the TV it belongs to.
    pub fn restore_session(&self, expected: &BackupId) -> Result<(), String> {
        if self.access != DeviceAccess::Full {
            return Err("TV changes are off in this preview build. Nothing was changed.".into());
        }
        let state = self.state();
        if state.busy {
            return Err("Wait for the current task to finish. Nothing was changed.".into());
        }
        let selected = state
            .selected_device
            .and_then(|i| state.devices.get(i))
            .map(|tv| tv.id.clone());
        if state.demo {
            check_backup(self.saved_backup().as_ref(), expected, selected.as_deref())?;
            self.restore();
            return Ok(());
        }
        let latest = self
            .undo_session
            .lock()
            .unwrap()
            .clone()
            .filter(|(s, _)| s.device == expected.device && s.session_id == expected.session)
            .or_else(|| {
                self.restore_point.lock().unwrap().clone().filter(|(s, _)| {
                    s.device == expected.device && s.session_id == expected.session
                })
            });
        let saved = latest.as_ref().map(|(snapshot, _)| BackupId {
            device: snapshot.device.clone(),
            session: snapshot.session_id.clone(),
        });
        check_backup(saved.as_ref(), expected, selected.as_deref())?;
        let (snapshot, path) = latest.expect("identity checked above");
        let animation_only = self
            .restore_point
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|(s, _)| s.device == expected.device && s.session_id == expected.session);
        self.restore_from(snapshot, path, animation_only);
        Ok(())
    }
    fn restore_from(&self, snapshot: tvadb::Snapshot, path: PathBuf, animation_only: bool) {
        let state = self.state();
        if !state
            .selected_device
            .and_then(|i| state.devices.get(i))
            .is_some_and(|tv| tv.id == snapshot.device && tv.state == "device")
        {
            self.fail(
                "This backup belongs to a different TV. Select the original TV before undoing."
                    .into(),
            );
            return;
        }
        let scope = self.backup_scope(&BackupId {
            device: snapshot.device.clone(),
            session: snapshot.session_id.clone(),
        });
        let this = self.clone();
        self.edit(|s| {
            s.busy = true;
            s.phase = Phase::Restoring;
            s.status = "Getting your old TV ready…".into();
            s.steps.clear();
        });
        std::thread::spawn(move || {
            let mut engine = Engine::new(
                native::NativeTransport::new(),
                native::Disk {
                    directory: path.parent().unwrap().to_path_buf(),
                },
                snapshot.device.clone(),
            );
            if let Err(error) = engine.connect(&snapshot.device) {
                *this.note.lock().unwrap() = error.clone();
                this.fail(error);
                return;
            }
            let result = if animation_only {
                engine.restore_animation_checkpoint(&snapshot, |label| this.progress(label))
            } else {
                engine.restore(&snapshot, |label| this.progress(label))
            };
            match result {
                Ok(()) => {
                    // Only clear the pointer if it still names the exact restored session.
                    for pointer_name in ["latest-session.txt", "latest-restore-point.txt"] {
                        let pointer = native::data().join(pointer_name);
                        if std::fs::read_to_string(&pointer).ok().as_deref()
                            == Some(path.to_string_lossy().as_ref())
                        {
                            let _ = std::fs::remove_file(pointer);
                        }
                    }
                    for slot in [&this.undo_session, &this.restore_point] {
                        let mut saved = slot.lock().unwrap();
                        if saved.as_ref().is_some_and(|(s, _)| {
                            s.device == snapshot.device && s.session_id == snapshot.session_id
                        }) {
                            *saved = None;
                        }
                    }
                    let setup_available = this.undo_session.lock().unwrap().is_some();
                    *this.note.lock().unwrap() = "restored".into();
                    this.edit(|s| {
                        s.busy = false;
                        s.phase = Phase::Done;
                        s.status = "Backup restored".into();
                        s.detail = scope;
                        s.snapshot_available = setup_available;
                        // A restore can remove or bring back Remotif Home; the
                        // next idle probe records which.
                        s.home = HomePresence::Unknown;
                        for step in &mut s.steps {
                            step.status = StepStatus::Done;
                        }
                    });
                }
                Err(error) => {
                    *this.note.lock().unwrap() = error.clone();
                    this.fail(error);
                }
            }
        });
    }
    fn demo_apply(&self) {
        let this = self.clone();
        self.edit(|s| {
            s.busy = true;
            s.phase = Phase::Applying;
            s.steps.clear();
        });
        std::thread::spawn(move || {
            for label in DEMO_STEPS {
                this.progress(label);
                std::thread::sleep(Duration::from_millis(600));
            }
            this.edit(|s| {
                s.busy = false;
                s.phase = Phase::Done;
                s.status = "Demo complete".into();
                s.detail = "Simulated walkthrough — no TV was connected or changed.".into();
                s.snapshot_available = true;
                s.changed_count = 10;
                s.elapsed_seconds = 12;
                s.verified_home = true;
                for step in &mut s.steps {
                    step.status = StepStatus::Done;
                }
            });
        });
    }
    pub fn copy_for_x(&self) -> Result<String, String> {
        let state = self.state();
        let Some(path) = state.composite else {
            return Err("Finish a real TV run to copy its before-and-after card.".into());
        };
        native::copy_card(&path, &self.caption())?;
        Ok("Image and caption copied. Some apps accept only one format; use Copy caption if needed.".into())
    }
    fn caption(&self) -> String {
        let state = self.state();
        format!(
            "{}\n{} apps disabled · {} seconds · no root · undo anytime. {}",
            tvadb::brand::result_hook(state.verified_home),
            state.changed_count,
            state.elapsed_seconds,
            if state.demo {
                "DEMO — no real TV changes."
            } else {
                "Actual before and after from my TV."
            }
        )
    }
    pub fn copy_caption(&self) -> Result<String, String> {
        native::copy_text(&self.caption())?;
        Ok("Caption copied. Paste it beside your saved image or video.".into())
    }
    pub fn save_video(&self) -> Result<String, String> {
        let state = self.state();
        if state.busy {
            return Err("A TV task is still running.".into());
        }
        let (Some(before), Some(after)) = (state.before, state.after) else {
            return Err("Finish a real TV run before exporting its video.".into());
        };
        let this = self.clone();
        self.edit(|s| {
            s.busy = true;
            s.detail = "Saving your vertical video locally…".into();
        });
        std::thread::spawn(move || {
            match native::export_video(
                &before,
                &after,
                state.changed_count,
                state.elapsed_seconds,
                state.verified_home,
            ) {
                Ok(path) => this.edit(|s| {
                    s.busy = false;
                    s.video = Some(path.clone());
                    s.detail = format!("Video saved locally: {}", path.display());
                }),
                Err(error) => this.fail(error),
            }
        });
        Ok("Saving your video locally…".into())
    }
}

/// Recovery stays usable with a snapshot file even if the view cannot open.
pub fn handle_cli() -> bool {
    let args = std::env::args().collect::<Vec<_>>();
    if args.get(1).map(String::as_str) != Some("--restore-snapshot") {
        return false;
    }
    let result = (|| -> Result<(), String> {
        let path = args.get(2).ok_or("Pass the saved snapshot.json path.")?;
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let snapshot: tvadb::Snapshot =
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let mut engine = Engine::new(
            native::NativeTransport::new(),
            native::Disk {
                directory: PathBuf::from(path).parent().unwrap().to_path_buf(),
            },
            snapshot.device.clone(),
        );
        engine.connect(&snapshot.device)?;
        engine.restore(&snapshot, |label| println!("{label}"))
    })();
    match result {
        Ok(()) => println!("Original TV state verified."),
        Err(error) => {
            eprintln!("Restore needs attention: {error}");
            std::process::exit(1);
        }
    }
    true
}

#[cfg(test)]
mod review_tests {
    use super::*;
    struct InventoryTransport {
        runtime: Runtime,
        fail_inspection: bool,
    }
    impl tvadb::Transport for InventoryTransport {
        fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
            let command = args.join(" ");
            assert!(
                !args.iter().any(|a| a == "connect"),
                "reuse the exact connected transport"
            );
            let out = if command.ends_with("devices -l") {
                "List of devices attached\nABC123 device model:USB_TV\nOTHER device model:Other_TV\n"
            } else {
                let state = self.runtime.state();
                assert!(
                    state.busy && !state.inventory_ready(),
                    "inspection must remain non-ready through preview capture"
                );
                let id = state.devices[state.selected_device.unwrap()].id.clone();
                if let Some(position) = args.iter().position(|arg| arg == "-s") {
                    assert_eq!(
                        args.get(position + 1).map(String::as_str),
                        Some(id.as_str()),
                        "every device command uses the selected opaque transport ID"
                    );
                }
                self.runtime.apply();
                assert!(self.runtime.state().busy);
                assert!(
                    !self.runtime.begin_connection(&id),
                    "render cannot start a duplicate inspection"
                );
                if command.ends_with("getprop") {
                    if self.fail_inspection {
                        return Err("fixture inventory read failed".into());
                    }
                    "[ro.product.model]: [USB TV]\n[ro.build.characteristics]: [tv]"
                } else if command.contains("pm list packages -e") {
                    "package:com.sony.dtv.promos\npackage:com.android.settings"
                } else if command.contains("pm list packages -d") {
                    ""
                } else if command.contains("resolve-activity") {
                    "com.google.android.apps.tv.launcherx/.MainActivity"
                } else if command.ends_with("dumpsys role") {
                    // The same Android 12 dumpsys shape as the existing recorded fake.
                    "ROLE STATE (dumpsys role):\n{\nuser_states=[\n{\nuser_id=0\nroles=[\n{\nname=android.app.role.HOME\nholders=com.gathin.tvhome\n}\n]\n}\n]\n}"
                } else if command.ends_with("get secure accessibility_enabled") {
                    "1"
                } else if command.contains("screencap") {
                    return Ok(b"\x89PNG\r\n\x1a\nfake-image".to_vec());
                } else {
                    "null"
                }
            };
            Ok(out.as_bytes().to_vec())
        }
    }
    struct InventoryStorage;
    impl tvadb::Storage for InventoryStorage {
        fn save_snapshot(&mut self, _: &tvadb::Snapshot) -> Result<String, String> {
            panic!("inspection must not persist an apply snapshot");
        }
        fn save_image(&mut self, _: &str, _: &[u8]) -> Result<String, String> {
            panic!("inspection must not save a preview image")
        }
    }
    #[test]
    fn inspection_readiness_belongs_to_selected_transport() {
        let runtime = Runtime::new();
        runtime.edit(|s| {
            s.devices = vec![Tv {
                id: "ABC123".into(),
                name: "USB TV".into(),
                state: "device".into(),
            }];
            s.selected_device = Some(0);
            s.phase = Phase::Found;
            for c in &mut s.categories {
                c.enabled = false;
            }
        });
        runtime.apply();
        assert!(
            runtime.state().detail.contains("inspect"),
            "uninspected Apply must explain inventory readiness: {}",
            runtime.state().detail
        );
        assert!(runtime.begin_connection("ABC123"));
        let mut engine = Engine::new(
            InventoryTransport {
                runtime: runtime.clone(),
                fail_inspection: false,
            },
            InventoryStorage,
            "ABC123".into(),
        );
        runtime.connect_and_inspect(&mut engine);
        let state = runtime.state();
        assert!(!state.busy && state.inventory_ready());
        assert!(
            state
                .categories
                .iter()
                .flat_map(|c| &c.entries)
                .find(|e| e.id == "com.sony.dtv.promos")
                .unwrap()
                .installed
        );
        runtime.edit(|s| {
            s.devices.push(Tv {
                id: "OTHER".into(),
                name: "Other TV".into(),
                state: "device".into(),
            })
        });
        runtime.select_device(1);
        assert!(!runtime.state().inventory_ready());
        assert!(
            runtime
                .state()
                .categories
                .iter()
                .flat_map(|c| &c.entries)
                .all(|e| !e.installed)
        );
        // A stale inventory must never authorize a different TV, even if a flag survived.
        runtime.edit(|s| s.inspected_device = Some("ABC123".into()));
        runtime.apply();
        assert!(runtime.state().detail.contains("inspect"));
        assert!(runtime.begin_connection("OTHER"));
        let mut engine = Engine::new(
            InventoryTransport {
                runtime: runtime.clone(),
                fail_inspection: true,
            },
            InventoryStorage,
            "OTHER".into(),
        );
        runtime.connect_and_inspect(&mut engine);
        let state = runtime.state();
        assert!(!state.busy && !state.inventory_ready());
        assert_eq!(state.phase, Phase::Error);
        assert!(state.detail.contains("fixture inventory read failed"));
        assert!(state.inspected_device.is_none());
        let retry = Runtime::new();
        retry.edit(|s| {
            s.demo = true;
            s.phase = Phase::Error;
            s.devices = vec![Tv {
                id: "demo".into(),
                name: "TV".into(),
                state: "device".into(),
            }];
            s.selected_device = Some(0);
            s.inspected_device = Some("demo".into());
        });
        assert!(retry.state().inventory_ready());
        retry.scan();
        assert!(
            !retry.state().inventory_ready(),
            "retry must clear stale inventory before fresh discovery"
        );
        let choices = state
            .categories
            .iter()
            .flat_map(|c| &c.entries)
            .filter(|e| {
                [
                    "com.xiaomi.mitv.smartshare",
                    "com.mitv.milinkservice",
                    "com.xiaomi.mitv.updateservice",
                    "com.xiaomi.amazon.alexa",
                ]
                .contains(&e.id.as_str())
            })
            .collect::<Vec<_>>();
        assert_eq!(choices.len(), 4);
        assert_eq!(
            choices
                .iter()
                .map(|e| &e.name)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            4
        );
        assert!(
            choices
                .iter()
                .all(|e| !e.enabled && e.explanation.contains("Turns off"))
        );
        assert_eq!(tvadb::brand::result_headline(true), "No more ads on my TV");
        assert_eq!(
            tvadb::brand::result_headline(false),
            tvadb::brand::SELECTED_CHANGES_HEADLINE
        );
        assert!(!runtime.caption().contains("Remove the ads"));
    }
}

/// `ro.build.characteristics` names a television ("…,tv"); phones and tablets
/// do not. One bounded read per discovered device, on the scan thread.
fn looks_like_tv(address: &str) -> bool {
    use tvadb::Transport;
    let mut transport = native::NativeTransport::new();
    let argv = [
        "-P".to_string(),
        tvadb::SERVER_PORT.to_string(),
        "-s".to_string(),
        address.to_string(),
        "shell".to_string(),
        "getprop".to_string(),
        "ro.build.characteristics".to_string(),
    ];
    transport
        .run(&argv)
        .map(|bytes| {
            String::from_utf8_lossy(&bytes)
                .split(',')
                .any(|part| part.trim() == "tv")
        })
        .unwrap_or(false)
}

/// Network addresses of TVs this computer has connected to, newest first.
fn known_tvs_path() -> PathBuf {
    native::data().join("known-tvs.json")
}

/// `host:port` with a numeric port, no spaces or control characters.
fn network_address(id: &str) -> bool {
    id.len() <= 64
        && !id.chars().any(|c| c.is_whitespace() || c.is_control())
        && id
            .rsplit_once(':')
            .is_some_and(|(host, port)| !host.is_empty() && port.parse::<u16>().is_ok())
}

fn known_tvs() -> Vec<String> {
    std::fs::read(known_tvs_path())
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<String>>(&bytes).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|id| network_address(id))
        .take(8)
        .collect()
}

fn remember_tvs(found: &[Tv]) {
    let mut known = known_tvs();
    let before = known.clone();
    for tv in found
        .iter()
        .filter(|tv| tv.state == "device" && network_address(&tv.id))
    {
        known.retain(|id| id != &tv.id);
        known.insert(0, tv.id.clone());
    }
    known.truncate(8);
    if known != before {
        let _ = native::durable_write(
            &known_tvs_path(),
            &serde_json::to_vec(&known).unwrap_or_default(),
        );
    }
}

/// Bounded, parallel `adb connect` for remembered TVs; a sleeping TV costs at
/// most a few seconds and never blocks discovery of the others.
fn reconnect_known_tvs() {
    let known = known_tvs();
    if known.is_empty() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    for address in known {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let result = Engine::new(
                native::NativeTransport::new(),
                native::Disk::new("discovery"),
                String::new(),
            )
            .connect(&address);
            let _ = tx.send(result.is_ok());
        });
    }
    drop(tx);
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) {
        if rx.recv_timeout(remaining).is_err() {
            break;
        }
    }
}
