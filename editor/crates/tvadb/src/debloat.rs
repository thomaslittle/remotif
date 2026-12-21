//! Per-user cleanup. No uninstall: APK and app-data retention cannot be guaranteed.
use crate::{protected, Engine, Preset, Storage, Transport};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const UNINSTALL_UNAVAILABLE: &str = "Uninstall is unavailable: the original APK and app data cannot be restored reliably. Turn apps off instead; APKs and data stay on your TV.";
fn package(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 255
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._".contains(&b))
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppState {
    pub installed: bool,
    /// Android COMPONENT_ENABLED_STATE, including Default (0) versus Enabled (1).
    pub enabled: u8,
}
impl AppState {
    pub fn label(&self) -> &'static str {
        match self.enabled {
            0 => "Default",
            1 => "Enabled",
            2 => "Disabled",
            3 => "Disabled for user",
            _ => "Disabled until used",
        }
    }
}
#[derive(Clone, Debug)]
pub enum BlockReason {
    Protected,
    NoVerifiedRule,
    Unreadable(String),
    NotInstalled,
    AlreadyOff,
}
impl BlockReason {
    pub fn explanation(&self) -> &str {
        match self {
            Self::Protected => "Protected: Home, keyboard, accessibility or essential TV software.",
            Self::NoVerifiedRule => "No verified cleanup rule. Kept on for TV safety.",
            Self::Unreadable(reason) => reason,
            Self::NotInstalled => "Not installed for user 0.",
            Self::AlreadyOff => "Already off. Its original state will be kept.",
        }
    }
}
#[derive(Clone, Debug)]
pub struct App {
    pub package: String,
    pub name: String,
    pub risk: String,
    pub category: String,
    pub state: Option<AppState>,
    pub blocked: Option<BlockReason>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub package: String,
    pub before: AppState,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub device: String,
    pub identity: String,
    pub user: u32,
    pub changes: Vec<Change>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Backup {
    pub version: u32,
    pub id: String,
    pub plan: Plan,
}
#[derive(Clone, Debug)]
pub struct Inventory {
    pub device: String,
    pub identity: String,
    pub apps: Vec<App>,
}
impl Inventory {
    pub fn plan(&self, selection: &BTreeSet<String>) -> Result<Plan, String> {
        if selection.is_empty() {
            return Err("Choose at least one installed app.".into());
        }
        let mut changes = Vec::new();
        for id in selection {
            let app = self
                .apps
                .iter()
                .find(|a| &a.package == id)
                .ok_or("The installed app list changed. Refresh and review again.")?;
            if let Some(reason) = &app.blocked {
                return Err(reason.explanation().to_owned());
            }
            changes.push(Change {
                package: id.clone(),
                before: app
                    .state
                    .clone()
                    .ok_or("Exact prior app state is unavailable.")?,
            });
        }
        Ok(Plan {
            device: self.device.clone(),
            identity: self.identity.clone(),
            user: 0,
            changes,
        })
    }
}
impl<T: Transport, S: Storage> Engine<T, S> {
    fn debloat_identity(&mut self) -> Result<String, String> {
        let serial = self.shell(&["getprop", "ro.serialno"])?;
        let serial = if serial.is_empty() || serial == "unknown" {
            self.shell(&["getprop", "ro.boot.serialno"])?
        } else {
            serial
        };
        let fingerprint = self.shell(&["getprop", "ro.build.fingerprint"])?;
        if serial.is_empty() || serial == "unknown" || fingerprint.is_empty() {
            return Err("A stable TV identity is unavailable. Cleanup is blocked.".into());
        }
        if self.shell(&["am", "get-current-user"])? != "0" {
            return Err(
                "Cleanup supports the TV owner (user 0) only. Switch to the owner and refresh."
                    .into(),
            );
        }
        Ok(format!("{serial}\n{fingerprint}"))
    }
    fn debloat_state(&mut self, id: &str) -> Result<AppState, String> {
        if !package(id) {
            return Err("Invalid package in saved cleanup.".into());
        }
        let dump = self.shell(&["dumpsys", "package", id])?;
        // BRAVIA repeats "User 0:" for hidden/system sections after the real
        // package record. The installed record carries a real ceDataInode;
        // hidden duplicates carry ceDataInode=0. Pick that one deterministically
        // instead of treating the vendor dump as ambiguous.
        let candidates = dump
            .lines()
            .map(str::trim)
            .filter(|l| {
                l.starts_with("User 0:") && (l.contains("installed=") || l.contains("enabled="))
            })
            .collect::<Vec<_>>();
        let real = candidates
            .iter()
            .copied()
            .filter(|line| {
                line.split_whitespace()
                    .any(|token| token.starts_with("ceDataInode=") && token != "ceDataInode=0")
            })
            .collect::<Vec<_>>();
        let line = match real.as_slice() {
            [line] => *line,
            [] if candidates.len() == 1 => candidates[0],
            _ => {
                return Err("Ambiguous per-user app state.".into());
            }
        };
        let field = |name: &str| line.split_whitespace().find_map(|w| w.strip_prefix(name));
        let installed = match field("installed=") {
            Some("true") => true,
            Some("false") => false,
            _ => return Err("Cannot verify app installation state.".into()),
        };
        let enabled = field("enabled=")
            .and_then(|v| v.parse::<u8>().ok())
            .filter(|v| *v <= 4)
            .ok_or("Cannot verify exact app enabled state.")?;
        if field("hidden=") != Some("false") || field("suspended=") != Some("false") {
            return Err("Hidden or suspended app state cannot be restored safely.".into());
        }
        Ok(AppState { installed, enabled })
    }
    pub fn debloat_inventory(&mut self, catalog: &Preset) -> Result<Inventory, String> {
        let properties = self.shell(&["getprop"])?;
        let capabilities = crate::PlatformCapabilities::from_properties(&properties, false);
        if !capabilities.television || capabilities.sdk.is_none() {
            return Err("This device does not report an Android SDK and TV profile. Android package cleanup is unavailable.".into());
        }
        let profile = crate::capabilities::profile_entries(&properties);
        let identity = self.debloat_identity()?;
        let help = self.shell(&["pm", "help"])?;
        if !["disable-user", "default-state", "enable"]
            .iter()
            .all(|operation| help.contains(operation))
        {
            return Err("Your TV does not advertise the commands needed for exact app-state undo. Cleanup is blocked.".into());
        }
        let ids = crate::packages(&self.shell(&["pm", "list", "packages", "--user", "0"])?);
        let ime = self.shell(&["settings", "get", "secure", "default_input_method"])?;
        let accessibility = self.shell(&[
            "settings",
            "get",
            "secure",
            "enabled_accessibility_services",
        ])?;
        let home = self.resolved_home()?;
        let role_dump = self.shell(&["dumpsys", "role"]).unwrap_or_default();
        let holders = if role_dump.contains("android.app.role.HOME") {
            crate::home_holders(&role_dump)?
        } else {
            Vec::new()
        };
        let mut apps = Vec::new();
        for id in ids {
            let known = catalog
                .entries
                .iter()
                .chain(&profile)
                .find(|e| e.package == id);
            let protected = protected(&id, &ime)
                || crate::capabilities::profile_protects(&properties, &id)
                || home.lines().any(|l| l.split('/').next() == Some(&id))
                || holders.contains(&id)
                || accessibility
                    .split(':')
                    .any(|s| s.split('/').next() == Some(&id));
            let eligible = known.is_some_and(|e| {
                [
                    "telemetry",
                    "manufacturer_content",
                    "background",
                    "preloaded",
                    "ask_first",
                ]
                .contains(&e.category.as_str())
            });
            // Exact state is only needed for apps that could enter a user plan.
            // Unknown and protected packages are already blocked, so querying each
            // one with dumpsys would add latency without improving undo safety.
            let state = if protected || !eligible {
                None
            } else {
                Some(self.debloat_state(&id))
            };
            let blocked = if protected {
                Some(BlockReason::Protected)
            } else if !eligible {
                Some(BlockReason::NoVerifiedRule)
            } else {
                match state
                    .as_ref()
                    .expect("eligible package state was inspected")
                {
                    Err(e) => Some(BlockReason::Unreadable(e.clone())),
                    Ok(s) if !s.installed => Some(BlockReason::NotInstalled),
                    Ok(s) if s.enabled > 1 => Some(BlockReason::AlreadyOff),
                    _ => None,
                }
            };
            apps.push(App {
                package: id.clone(),
                name: known.map_or(id.clone(), |e| e.reason.clone()),
                risk: known.map_or("Unknown".into(), |e| format!("{} risk", e.risk)),
                category: known.map_or("Protected".into(), |e| e.category.clone()),
                state: state.and_then(Result::ok),
                blocked,
            });
        }
        apps.sort_by_key(|a| a.blocked.is_some());
        Ok(Inventory {
            device: self.device.clone(),
            identity,
            apps,
        })
    }
    /// Confirmation passes the exact previewed plan; fresh inspection must still match it.
    pub fn debloat_apply(
        &mut self,
        plan: &Plan,
        catalog: &Preset,
        backup_id: &str,
    ) -> Result<String, String> {
        if plan.device != self.device || plan.user != 0 || !package(backup_id) {
            return Err("This cleanup confirmation does not match the selected TV.".into());
        }
        let selected = plan.changes.iter().map(|c| c.package.clone()).collect();
        if self.debloat_inventory(catalog)?.plan(&selected)? != *plan {
            return Err("TV or app state changed. Refresh and preview a new cleanup.".into());
        }
        let backup = Backup {
            version: 1,
            id: backup_id.into(),
            plan: plan.clone(),
        };
        // Storage must sync the complete backup and recovery pointer before returning.
        let path = self.storage.save_debloat(&backup)?;
        let result: Result<(), String> = (|| {
            if self.debloat_identity()? != plan.identity {
                return Err("TV identity changed before cleanup.".into());
            }
            for change in &plan.changes {
                if self.debloat_state(&change.package)? != change.before {
                    return Err("An app changed before cleanup. Review a fresh plan.".into());
                }
                self.shell(&["pm", "disable-user", "--user", "0", &change.package])?;
                if self.debloat_state(&change.package)?
                    != (AppState {
                        installed: true,
                        enabled: 3,
                    })
                {
                    return Err("Your TV did not accept the exact cleanup plan.".into());
                }
            }
            for change in &plan.changes {
                if self.debloat_state(&change.package)?
                    != (AppState {
                        installed: true,
                        enabled: 3,
                    })
                {
                    return Err("The final cleanup state did not match the saved plan.".into());
                }
            }
            Ok(())
        })();
        match result {
            Ok(()) => Ok(path),
            Err(error) => match self.debloat_restore(&backup, catalog) {
                Ok(()) => Err(format!(
                    "{error} Original app states were restored; the backup was kept."
                )),
                Err(_) => Err(format!(
                    "{error} Automatic undo needs attention. Use the saved cleanup backup to retry."
                )),
            },
        }
    }
    pub fn debloat_restore(&mut self, backup: &Backup, catalog: &Preset) -> Result<(), String> {
        let plan = &backup.plan;
        if backup.version != 1
            || !package(&backup.id)
            || plan.device != self.device
            || plan.user != 0
            || plan.changes.is_empty()
            || plan.changes.len() > 1000
        {
            return Err("This cleanup backup does not match the selected TV.".into());
        }
        let inventory = self.debloat_inventory(catalog)?;
        if inventory.identity != plan.identity {
            return Err("This backup belongs to a different TV or software version.".into());
        }
        let mut seen = BTreeSet::new();
        for c in &plan.changes {
            if !package(&c.package)
                || !seen.insert(&c.package)
                || !c.before.installed
                || c.before.enabled > 1
            {
                return Err("Invalid prior app state in cleanup backup.".into());
            }
            let app = inventory
                .apps
                .iter()
                .find(|a| a.package == c.package)
                .ok_or("An app is missing; exact undo is blocked.")?;
            // Protection prevents new disabling, not exact re-enabling of a
            // device-bound recorded before-state. Query protected rows directly:
            // inventory deliberately omits their state for new cleanup planning.
            if app
                .blocked
                .as_ref()
                .is_some_and(|reason| !matches!(reason, BlockReason::AlreadyOff | BlockReason::Protected))
            {
                return Err("An app is unreadable or unavailable. Exact Undo is blocked.".into());
            }
            let state=if matches!(app.blocked.as_ref(),Some(BlockReason::Protected)) {
                self.debloat_state(&c.package)?
            }else{app.state.clone().ok_or("An app state is unreadable; exact Undo is blocked.")?};
            if state != c.before
                && state != (AppState {
                        installed: true,
                        enabled: 3,
                    })
            {
                return Err(
                    "An app changed since cleanup. Undo is blocked to keep your newer settings."
                        .into(),
                );
            }
        }
        // Persist a fresh recovery copy before undo, too. Repeated undo is idempotent.
        self.storage.save_debloat(backup)?;
        if self.debloat_identity()? != plan.identity {
            return Err("TV identity changed before undo.".into());
        }
        for c in &plan.changes {
            let current = self.debloat_state(&c.package)?;
            if current == c.before {
                continue;
            }
            if current
                != (AppState {
                    installed: true,
                    enabled: 3,
                })
            {
                return Err(
                    "An app changed during undo. Keep the backup and review its newer state."
                        .into(),
                );
            }
            let operation = if c.before.enabled == 0 {
                "default-state"
            } else {
                "enable"
            };
            self.shell(&["pm", operation, "--user", "0", &c.package])?;
            if self.debloat_state(&c.package)? != c.before {
                return Err(
                    "An original app state could not be verified. Keep the backup and retry undo."
                        .into(),
                );
            }
        }
        for c in &plan.changes {
            if self.debloat_state(&c.package)? != c.before {
                return Err("The final restored app state did not match the backup. Keep it and retry undo.".into());
            }
        }
        Ok(())
    }
}
