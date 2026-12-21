//! Ad cleanup is independent of launcher installation. Plans are exact, serial-bound backups.
use crate::{Engine, Storage, Transport};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const DNS_KEYS: [&str; 2] = ["private_dns_specifier", "private_dns_mode"];
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub package: String,
    pub title: String,
    pub description: String,
    pub original: u8,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    pub device: String,
    pub identity: String,
    pub manufacturer: String,
    pub sdk: u32,
    pub targets: Vec<Target>,
    // None is absent; Some("null") is a literal value, never a deletion sentinel.
    pub dns: BTreeMap<String, Option<String>>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub version: u32,
    pub id: String,
    pub original: Inventory,
    pub packages: Vec<String>,
    pub dns_host: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Unchanged,
    AdGuard,
    NextDns,
}
pub fn dns_host(provider: Provider, value: &str) -> Result<Option<String>, String> {
    let host = match provider {
        Provider::Unchanged => return Ok(None),
        Provider::AdGuard => {
            if value.trim().is_empty() {
                "dns.adguard-dns.com"
            } else {
                value.trim()
            }
        }
        Provider::NextDns => value.trim(),
    };
    let valid = host.len() <= 253
        && host.split('.').count() >= 3
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        });
    let provider_matches = match provider {
        Provider::AdGuard => host == "dns.adguard-dns.com" || host.ends_with(".d.adguard-dns.com"),
        Provider::NextDns => host.ends_with(".dns.nextdns.io") && host != "dns.nextdns.io",
        _ => false,
    };
    if !valid || !provider_matches {
        return Err(
            "Enter the DNS-over-TLS hostname from your provider, without a URL or port.".into(),
        );
    }
    Ok(Some(host.into()))
}
// Reuse only the existing verified catalog targets, gated by actual manufacturer and installation.
fn supported(manufacturer: &str) -> &'static [(&'static str, &'static str, &'static str)] {
    match manufacturer.to_ascii_lowercase().as_str() {
        "sony" => &[
            (
                "com.sony.dtv.promos",
                "Sony promotions",
                "Turns off Sony promotional recommendations. Some Home rows may disappear.",
            ),
            (
                "com.sony.dtv.sonyselect",
                "Sony Select",
                "Turns off Sony recommendations and store links. Sony Select will be unavailable.",
            ),
        ],
        "xiaomi" => &[
            (
                "com.miui.tv.analytics",
                "TV analytics",
                "Stops this Xiaomi analytics service. Other apps may still collect viewing data.",
            ),
            (
                "com.xiaomi.statistic",
                "TV statistics",
                "Stops this Xiaomi statistics service. Diagnostics that use it may be unavailable.",
            ),
        ],
        _ => &[],
    }
}
fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}
impl Plan {
    pub fn new(
        original: Inventory,
        packages: Vec<String>,
        dns_host: Option<String>,
    ) -> Result<Self, String> {
        let plan = Self {
            version: 1,
            id: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_nanos()
                .to_string(),
            original,
            packages,
            dns_host,
        };
        plan.validate()?;
        if plan.commands(false).is_empty() {
            return Err("Nothing to change. Choose an available service or a DNS provider.".into());
        }
        Ok(plan)
    }
    fn validate(&self) -> Result<(), String> {
        if self.version != 1
            || self.id.is_empty()
            || !self.id.bytes().all(|b| b.is_ascii_digit())
            || self.original.device.is_empty()
            || self.original.identity.is_empty()
            || self.original.dns.len() != 2
            || !DNS_KEYS.iter().all(|k| self.original.dns.contains_key(*k))
            || self
                .original
                .dns
                .values()
                .flatten()
                .any(|v| v.contains(['\n', '\r', '\0']))
            || self
                .packages
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != self.packages.len()
            || self.packages.iter().any(|p| {
                !self
                    .original
                    .targets
                    .iter()
                    .any(|t| &t.package == p && t.original <= 1)
                    || !supported(&self.original.manufacturer)
                        .iter()
                        .any(|t| t.0 == p)
            })
        {
            return Err("This cleanup backup is invalid. No changes were made.".into());
        }
        if let Some(host) = &self.dns_host {
            if self.original.sdk < 28 {
                return Err("Private DNS requires Android 9 or later.".into());
            }
            let provider = if host.ends_with(".dns.nextdns.io") {
                Provider::NextDns
            } else {
                Provider::AdGuard
            };
            dns_host(provider, host)?;
        }
        Ok(())
    }
    pub fn commands(&self, undo: bool) -> Vec<Vec<String>> {
        let mut commands = Vec::new();
        if self.dns_host.is_some() {
            for key in DNS_KEYS {
                let desired = if undo {
                    self.original.dns.get(key).cloned().flatten()
                } else {
                    Some(if key == "private_dns_mode" {
                        "hostname".into()
                    } else {
                        self.dns_host.clone().unwrap()
                    })
                };
                if !undo && self.original.dns.get(key) == Some(&desired) {
                    continue;
                }
                commands.push(match desired {
                    Some(value) => vec![
                        "settings".into(),
                        "put".into(),
                        "global".into(),
                        key.into(),
                        quote(&value),
                    ],
                    None => vec![
                        "settings".into(),
                        "delete".into(),
                        "global".into(),
                        key.into(),
                    ],
                });
            }
        }
        for package in &self.packages {
            let original = self
                .original
                .targets
                .iter()
                .find(|t| &t.package == package)
                .map(|t| t.original);
            let verb = if !undo {
                "disable-user"
            } else if original == Some(0) {
                "default-state"
            } else {
                "enable"
            };
            commands.push(vec![
                "pm".into(),
                verb.into(),
                "--user".into(),
                "0".into(),
                package.clone(),
            ]);
        }
        commands
    }
    pub fn preview(&self, undo: bool) -> Vec<String> {
        self.commands(undo)
            .into_iter()
            .map(|c| format!("adb -P 5038 -s <selected TV> shell {}", c.join(" ")))
            .collect()
    }
}
impl<T: Transport, S: Storage> Engine<T, S> {
    pub fn cleanup_inventory(&mut self) -> Result<Inventory, String> {
        let info = self.shell(&["getprop"])?;
        let prop = |name: &str| {
            info.lines()
                .find_map(|l| {
                    l.strip_prefix(&format!("[{name}]: ["))
                        .and_then(|s| s.strip_suffix(']'))
                })
                .unwrap_or("")
                .to_owned()
        };
        if !prop("ro.build.characteristics")
            .split(',')
            .any(|v| v == "tv" || v == "leanback")
        {
            return Err("This device does not identify itself as a TV.".into());
        }
        let serial = [prop("ro.serialno"), prop("ro.boot.serialno")].into_iter().find(|s| !s.is_empty() && s != "unknown")
            .ok_or("This TV has no readable stable identity. Cleanup is unavailable so undo cannot target the wrong TV.")?;
        let manufacturer = prop("ro.product.manufacturer");
        let identity = format!(
            "{serial}|{}|{}|{}",
            manufacturer,
            prop("ro.product.model"),
            prop("ro.build.fingerprint")
        );
        let sdk = prop("ro.build.version.sdk")
            .parse()
            .map_err(|_| "Could not read the Android version.")?;
        let enabled =
            crate::packages(&self.shell(&["pm", "list", "packages", "-e", "--user", "0"])?);
        let disabled =
            crate::packages(&self.shell(&["pm", "list", "packages", "-d", "--user", "0"])?);
        if enabled.is_empty() || !enabled.is_disjoint(&disabled) {
            return Err("Could not read the installed service states.".into());
        }
        let mut targets = Vec::new();
        for (package, title, description) in supported(&manufacturer) {
            if !enabled.contains(*package) && !disabled.contains(*package) {
                continue;
            }
            let dump = self.shell(&["dumpsys", "package", package])?;
            let state = dump
                .lines()
                .find(|l| l.trim_start().starts_with("User 0:"))
                .and_then(|l| {
                    l.split_whitespace()
                        .find_map(|s| s.strip_prefix("enabled="))
                })
                .and_then(|s| s.parse::<u8>().ok())
                .filter(|s| *s <= 4)
                .ok_or(
                    "Could not save the exact per-user service state. Cleanup is unavailable.",
                )?;
            if (state >= 2) != disabled.contains(*package) {
                return Err("The TV service state changed while reading it. Try again.".into());
            }
            targets.push(Target {
                package: (*package).into(),
                title: (*title).into(),
                description: (*description).into(),
                original: state,
            });
        }
        // Engine::text trims command output; that would lose a trailing space in an original value.
        let settings = String::from_utf8(self.raw(&["shell", "settings", "list", "global"], true)?)
            .map_err(|_| "Could not read the complete Private DNS settings.")?;
        if settings.is_empty()
            || settings
                .lines()
                .any(|l| !l.contains('=') || l.contains('\0'))
        {
            return Err(
                "Could not read the complete Private DNS settings. No changes were made.".into(),
            );
        }
        let mut dns = BTreeMap::new();
        for key in DNS_KEYS {
            let mut values = settings
                .lines()
                .filter_map(|l| l.strip_prefix(&format!("{key}=")));
            let value = values.next().map(str::to_owned);
            if values.next().is_some() || value.as_ref().is_some_and(|v| v.contains(['\r', '\0'])) {
                return Err("Could not save the exact Private DNS settings.".into());
            }
            dns.insert(key.into(), value);
        }
        Ok(Inventory {
            device: self.device.clone(),
            identity,
            manufacturer,
            sdk,
            targets,
            dns,
        })
    }
    fn cleanup_matches(&mut self, plan: &Plan, undo: bool) -> Result<(), String> {
        let current = self.cleanup_inventory()?;
        if current.device != plan.original.device || current.identity != plan.original.identity {
            return Err("This cleanup plan belongs to a different TV or software version. No changes were made.".into());
        }
        for package in &plan.packages {
            let wanted = if undo {
                3
            } else {
                plan.original
                    .targets
                    .iter()
                    .find(|t| &t.package == package)
                    .unwrap()
                    .original
            };
            if !current
                .targets
                .iter()
                .any(|t| &t.package == package && t.original == wanted)
            {
                return Err(
                    "A service changed after the preview. Read the TV again before changing it."
                        .into(),
                );
            }
        }
        if let Some(host) = &plan.dns_host {
            for key in DNS_KEYS {
                let wanted = if undo {
                    Some(if key == "private_dns_mode" {
                        "hostname".into()
                    } else {
                        host.clone()
                    })
                } else {
                    plan.original.dns[key].clone()
                };
                if current.dns[key] != wanted {
                    return Err("Private DNS changed after the preview. Read the TV again before changing it.".into());
                }
            }
        }
        Ok(())
    }
    fn cleanup_write(&mut self, plan: &Plan, undo: bool) -> Result<(), String> {
        for command in plan.commands(undo) {
            let args = command.iter().map(String::as_str).collect::<Vec<_>>();
            let output = self.shell(&args)?;
            if ["error", "exception", "permission denied", "failure"]
                .iter()
                .any(|s| output.to_ascii_lowercase().contains(s))
            {
                return Err(
                    "The TV refused a cleanup command. Use the saved backup to undo.".into(),
                );
            }
        }
        self.cleanup_matches(plan, !undo)
    }
    pub fn cleanup_apply(&mut self, plan: &Plan, confirmation: &str) -> Result<String, String> {
        plan.validate()?;
        if confirmation != plan.id {
            return Err("Confirm the current cleanup preview first.".into());
        }
        self.cleanup_matches(plan, false)?;
        let backup = self.storage.save_cleanup(plan)?;
        // No TV write occurs until the durable full backup and its index have succeeded.
        if let Err(error) = self.cleanup_write(plan, false) {
            let rollback = self.cleanup_undo(plan);
            return Err(match rollback {
                Ok(()) => format!("{error} Original settings were restored."),
                Err(_) => format!(
                    "{error} Automatic undo could not finish. Keep the saved backup and retry Undo cleanup."
                ),
            });
        }
        Ok(backup)
    }
    pub fn cleanup_undo(&mut self, plan: &Plan) -> Result<(), String> {
        plan.validate()?;
        // Allow retry after a partial failure, but reject unrelated later changes.
        let current = self.cleanup_inventory()?;
        if current.device != plan.original.device || current.identity != plan.original.identity {
            return Err("This backup belongs to a different TV or software version.".into());
        }
        for package in &plan.packages {
            let before = plan
                .original
                .targets
                .iter()
                .find(|t| &t.package == package)
                .unwrap()
                .original;
            if !current
                .targets
                .iter()
                .any(|t| &t.package == package && (t.original == 3 || t.original == before))
            {
                return Err("A service has changed since cleanup. Undo is blocked to preserve that later change.".into());
            }
        }
        if let Some(host) = &plan.dns_host {
            for key in DNS_KEYS {
                let after = Some(if key == "private_dns_mode" {
                    "hostname".into()
                } else {
                    host.clone()
                });
                if current.dns[key] != after && current.dns[key] != plan.original.dns[key] {
                    return Err("Private DNS has changed since cleanup. Undo is blocked to preserve that later change.".into());
                }
            }
        }
        self.cleanup_write(plan, true)
    }
}
