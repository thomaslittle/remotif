#![recursion_limit = "512"] // the authoring reference is one large json! literal
//! Portable TV orchestration; platform I/O lives behind small traits.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
pub const SERVER_PORT: u16 = 5038;
pub mod agent;
pub mod capabilities;
pub use capabilities::PlatformCapabilities;
pub mod cleanup;
pub mod debloat;
pub mod canvas;
pub mod design;
pub mod sounds;
pub mod design_edit;
pub mod visual_policy;
pub mod health;
pub mod home;
pub mod home_safety;
pub mod keys;
pub mod knowledge;
pub mod mirror;
pub mod picture;
pub mod preview;
pub mod recording;
pub mod saved_designs;
pub mod tv_options;
pub mod brand {
    include!(concat!(env!("OUT_DIR"), "/brand.rs"));
    pub fn result_headline(verified_home: bool) -> &'static str {
        if verified_home {
            EXPORT_HEADLINE
        } else {
            SELECTED_CHANGES_HEADLINE
        }
    }
    pub fn result_hook(verified_home: bool) -> &'static str {
        if verified_home {
            HOOK
        } else {
            SELECTED_CHANGES_HOOK
        }
    }
}
pub const LAUNCHER: &str = brand::APPLICATION_ID;
pub fn activity() -> String {
    home_activity(LAUNCHER)
}
pub fn service() -> String {
    home_service(LAUNCHER)
}
fn home_activity(package: &str) -> String {
    format!("{package}/com.gathin.tvhome.MainActivity")
}
fn home_service(package: &str) -> String {
    format!("{package}/com.gathin.tvhome.HomeKeyService")
}
/// Lets the launcher switch its own Home button service back on when Android drops it.
pub const SELF_REPAIR_PERMISSION: &str = "android.permission.WRITE_SECURE_SETTINGS";
/// Earlier application IDs this project or its Gathin fork used. Restore can uninstall leftovers.
fn is_legacy_home_package(package: &str) -> bool {
    brand::LEGACY_APPLICATION_IDS.contains(&package)
}
/// Previous Remotif / TV Studio IDs. Gathin's original package can sit alongside and does not block Apply.
fn previous_product_ids() -> impl Iterator<Item = &'static str> {
    brand::LEGACY_APPLICATION_IDS
        .iter()
        .copied()
        .filter(|id| *id != "com.gathin.tvhome")
}
fn is_legacy_home_service(component: &str) -> bool {
    component
        .split_once('/')
        .is_some_and(|(package, _)| is_legacy_home_package(package))
}
/// Whether Remotif's Home button service is in an `enabled_accessibility_services` value.
pub fn home_service_enabled(setting: &str) -> bool {
    setting.split(':').any(|s| s == service())
}
/// `enabled_accessibility_services` with our service added and every other entry kept in order.
/// `replace_legacy` also drops earlier product and Gathin-fork entries (Apply does; a repair does not).
pub fn with_home_service(setting: &str, replace_legacy: bool) -> String {
    let ours = service();
    let mut services = setting
        .split(':')
        .filter(|s| {
            !s.is_empty()
                && *s != "null"
                && *s != ours
                && !(replace_legacy && is_legacy_home_service(s))
        })
        .collect::<Vec<_>>();
    services.push(&ours);
    services.join(":")
}
pub trait Transport {
    fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String>;
    fn settle(&mut self) {}
}
pub trait Storage {
    fn save_debloat(&mut self, _backup: &debloat::Backup) -> Result<String, String> {
        Err("This storage cannot save a durable debloat backup.".into())
    }
    /// Must durably persist the complete cleanup plan before any TV write.
    fn save_cleanup(&mut self, _plan: &cleanup::Plan) -> Result<String, String> {
        Err("This storage cannot safely save a cleanup backup.".into())
    }
    fn save_snapshot(&mut self, snapshot: &Snapshot) -> Result<String, String>;
    fn save_image(&mut self, name: &str, image: &[u8]) -> Result<String, String>;
    fn save_diagnostic(&mut self, _name: &str, _bytes: &[u8]) -> Result<(), String> {
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub entries: Vec<Entry>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub package: String,
    pub reason: String,
    pub risk: String,
    pub source: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub vendor: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub state: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u32,
    pub device: String,
    pub device_info: String,
    pub enabled: BTreeSet<String>,
    pub disabled: BTreeSet<String>,
    pub home: String,
    pub role_dump: String,
    pub home_holders: Vec<String>,
    pub accessibility: String,
    pub accessibility_enabled: String,
    pub input_method: String,
    pub changed: Vec<String>,
    /// Agent cleanup only: actual Android per-user enabled settings, never inferred from lists.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub agent_enabled_settings: std::collections::BTreeMap<String, u8>,
    pub launcher_existed: bool,
    #[serde(default)]
    pub global_settings: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub home_changed: bool,
    /// None is an older backup without recorded DNS ownership.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dns_changed: Option<bool>,
    /// Expected applied hostname, so later independent DNS changes fail closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dns_applied: Option<String>,
    #[serde(default)]
    pub stock_home_changed: Vec<String>,
    #[serde(default)]
    pub session_id: String,
    /// Apply granted the launcher `WRITE_SECURE_SETTINGS` so it can keep its Home button service
    /// on. Recorded before the grant; Restore revokes it.
    #[serde(default)]
    pub self_repair_granted: bool,
}
impl Snapshot {
    /// What actually owns Home on this TV, from facts this snapshot already read. On Google TV the
    /// three can disagree: the HOME role holder, the activity Android's resolver returns, and
    /// Remotif's accessibility service that catches the Home key. Report all three; never pick one.
    pub fn home_identity(&self) -> serde_json::Value {
        let service = self.accessibility_enabled.trim() == "1"
            && self
                .accessibility
                .split(':')
                .any(|s| s.trim().ends_with("/com.gathin.tvhome.HomeKeyService"));
        serde_json::json!({
            "resolved_home": self.home,
            "home_role_holders": self.home_holders,
            "remotif_home_key_service": service,
            "home_role_state": if self.role_dump.contains("android.app.role.HOME") { "known" } else { "unavailable" },
            "home_button_routing": {"basis": if service {"remotif_accessibility_enabled"} else {"android_resolver"}, "service_connection":"not_observed", "resolver":self.home},
            "note": "resolved_home is what Android's resolver returns for MAIN/HOME; home_role_holders is the Android HOME role; remotif_home_key_service means the service is configured and enabled, not that its runtime connection was observed. Saved selection, resolver and configured Home-key routing can differ; report them separately and never change them without review."
        })
    }

    /// Availability evidence only; execution still rechecks the live TV and exact plan.
    pub fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities::from_properties(
            &self.device_info,
            home_holders(&self.role_dump).is_ok(),
        )
        .with_resolved_home(&self.home)
    }
}
#[derive(Clone, Debug)]
pub struct Options {
    pub install_home: bool,
    pub disable_stock_home: bool,
    pub stock_home: Vec<String>,
    pub dns_host: Option<String>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            install_home: true,
            disable_stock_home: false,
            stock_home: Vec::new(),
            dns_host: None,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Outcome {
    pub changed: Vec<String>,
    pub snapshot: Snapshot,
    pub before: String,
    pub after: String,
    pub notes: Vec<String>,
}
pub struct Engine<T, S> {
    pub transport: T,
    pub storage: S,
    pub device: String,
}
fn tokens(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/:$-[]".contains(&b))
}
/// `host:port`, the only device ids Remotif connects to over the network.
fn network_address(id: &str) -> bool {
    id.rsplit_once(':')
        .is_some_and(|(host, port)| !host.is_empty() && port.parse::<u16>().is_ok())
}
fn parse_devices(out: &str) -> Vec<Device> {
    out.lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let id = f.next()?;
            let state = f.next()?;
            if !["device", "unauthorized", "offline"].contains(&state) {
                return None;
            }
            let name = f
                .find_map(|s| s.strip_prefix("model:"))
                .unwrap_or("Your TV")
                .replace('_', " ");
            Some(Device {
                id: id.into(),
                state: state.into(),
                name,
            })
        })
        .collect()
}
fn packages(s: &str) -> BTreeSet<String> {
    s.lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .filter(|s| tokens(s))
        .map(str::to_owned)
        .collect()
}
pub fn protected(p: &str, ime: &str) -> bool {
    [
        "android",
        "com.android.settings",
        "com.android.systemui",
        // Boot-critical dependencies from CleanYourTV 22dc48fe (MIT/Gathin).
        // Keep this additive: Remotif deliberately protects more than upstream.
        "com.android.shell",
        "com.android.phone",
        "com.android.ext.services",
        "com.google.android.ext.services",
        "com.android.ext.shared",
        "com.google.android.ext.shared",
        "com.android.modulemetadata",
        "com.google.android.modulemetadata",
        "com.android.vending",
        "com.android.packageinstaller",
        "com.google.android.packageinstaller",
        "com.google.android.gms",
        "com.google.android.gsf",
        "com.google.android.tungsten.setupwraith",
        "com.google.android.apps.tv.launcherx",
        "com.google.android.tvlauncher",
        "com.amazon.tv.launcher",
        "com.amazon.firehomestarter",
        LAUNCHER,
    ]
    .contains(&p)
        || p.starts_with("com.google.android.overlay.modules")
        || is_legacy_home_package(p)
        || ime.split('/').next() == Some(p)
        || [
            "settings",
            "inputmethod",
            "inputservice",
            "tvinput",
            "irblaster",
            "quickset",
            "remote",
            "bluetooth",
            "networkstack",
            "permissioncontroller",
            "setupwizard",
            "tungsten.setup",
            "providers.",
        ]
        .iter()
        .any(|s| p.to_ascii_lowercase().contains(s))
}
/// Android 12 TV role shell lacks get-role-holders; read user 0 HOME from dumpsys.
pub fn home_holders(dump: &str) -> Result<Vec<String>, String> {
    let (mut user0, mut home) = (false, false);
    for line in dump.lines() {
        let s = line.trim();
        if s.starts_with("User ") {
            user0 = s.starts_with("User 0:");
            home = false;
        }
        if s.starts_with("user_id=") {
            user0 = s == "user_id=0";
            home = false;
        }
        if user0 && (s.starts_with("android.app.role.") || s.starts_with("name=android.app.role."))
        {
            home = s == "android.app.role.HOME:" || s == "name=android.app.role.HOME";
        }
        if user0 && home && s.starts_with("holders=") {
            let holders = s
                .trim_start_matches("holders=")
                .trim_start_matches('[')
                .trim_end_matches(']')
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>();
            if holders.iter().all(|s| tokens(s)) {
                return Ok(holders.into_iter().map(str::to_owned).collect());
            }
            return Err("The TV Home preference could not be read safely.".into());
        }
        if user0 && home && (s == "}" || s == "holders=[]") {
            return Ok(Vec::new());
        }
    }
    Err("Could not read your original Home preference. No changes were made.".into())
}
impl<T: Transport, S: Storage> Engine<T, S> {
    /// Read-only diagnostics, not a role/default-home change or proof of a connected service.
    pub fn home_identity(&mut self, snapshot: &Snapshot) -> serde_json::Value {
        let mut value=snapshot.home_identity();
        value["saved_preferred_home"] = match self.shell(&["dumpsys","package","preferred"])
            .and_then(|s| home_safety::preferred_home(&s)) {
            Ok(Some(component)) => serde_json::json!({"state":"known","component":component}),
            Ok(None) => serde_json::json!({"state":"none","component":null}),
            Err(_) => serde_json::json!({"state":"unavailable","component":null}),
        };
        value
    }

    pub fn new(transport: T, storage: S, device: String) -> Self {
        Self {
            transport,
            storage,
            device,
        }
    }
    fn raw(&mut self, args: &[&str], target: bool) -> Result<Vec<u8>, String> {
        self.raw_on(Some(SERVER_PORT), args, target)
    }
    /// `port: None` asks the computer's own adb server instead of Remotif's.
    fn raw_on(&mut self, port: Option<u16>, args: &[&str], target: bool) -> Result<Vec<u8>, String> {
        if target && (self.device.is_empty() || self.device.contains('\0')) {
            return Err("The TV address is invalid.".into());
        }
        let mut argv = Vec::new();
        if let Some(port) = port {
            argv.extend(["-P".into(), port.to_string()]);
        }
        if target {
            argv.extend(["-s".into(), self.device.clone()]);
        }
        argv.extend(args.iter().map(|s| s.to_string()));
        self.transport.run(&argv)
    }
    /// Network TVs the computer's own adb server already has connected. Remotif
    /// keeps a private server so it never disturbs other tools, and takes these
    /// over so a TV connected elsewhere is not invisible here.
    fn shared_connections(&mut self) -> Vec<String> {
        let Ok(bytes) = self.raw_on(None, &["devices"], false) else {
            return Vec::new();
        };
        String::from_utf8_lossy(&bytes)
            .lines()
            .filter_map(|line| {
                let mut field = line.split_whitespace();
                let id = field.next()?;
                (field.next()? == "device" && network_address(id)).then(|| id.to_owned())
            })
            .collect()
    }
    fn text(&mut self, args: &[&str], target: bool) -> Result<String, String> {
        String::from_utf8(self.raw(args, target)?)
            .map(|s| s.trim().to_owned())
            .map_err(|_| "Your TV returned unreadable text.".into())
    }
    fn shell(&mut self, args: &[&str]) -> Result<String, String> {
        let mut a = vec!["shell"];
        a.extend(args);
        self.text(&a, true)
    }
    /// Reuse an exact adb transport ID before considering a network connection.
    /// Saved snapshots may identify USB or mDNS transports, not host:port addresses.
    pub fn connect(&mut self, address: &str) -> Result<String, String> {
        if let Some(device) = self.discover()?.into_iter().find(|d| d.id == address) {
            if device.state == "device" {
                self.device = address.to_owned();
                return Ok("Already connected".into());
            }
            return Err(
                "Your TV is not ready. Reconnect it and press Allow on your TV, then try again."
                    .into(),
            );
        }
        let network_port = address.rsplit_once(':').and_then(|(host, port)| {
            (!host.is_empty())
                .then(|| port.parse::<u16>().ok())
                .flatten()
        });
        if !tokens(address) || !matches!(network_port, Some(1..=65535)) {
            return Err("Enter your TV address and connection port.".into());
        }
        let out = self.text(&["connect", address], false)?;
        if !out.contains("connected to") {
            return Err(
                "Your TV could not connect. Check the address and allow the connection on your TV."
                    .into(),
            );
        }
        self.device = address.to_owned();
        Ok(out)
    }
    pub fn pair(&mut self, address: &str, code: &str) -> Result<(), String> {
        if !tokens(address)
            || !address.contains(':')
            || code.len() != 6
            || !code.bytes().all(|b| b.is_ascii_digit())
        {
            return Err("Enter the pairing address and six-digit code shown on your TV.".into());
        }
        if self
            .text(&["pair", address, code], false)?
            .contains("Successfully paired")
        {
            Ok(())
        } else {
            Err("Pairing did not finish. Open a new code on your TV and try again.".into())
        }
    }
    /// Cheap presence probe: is this package installed for user 0?
    pub fn package_present(&mut self, package: &str) -> Result<bool, String> {
        Ok(packages(&self.shell(&[
            "pm",
            "list",
            "packages",
            "--user",
            "0",
            package,
        ])?)
        .contains(package))
    }
    pub fn discover(&mut self) -> Result<Vec<Device>, String> {        let mut devices = parse_devices(&self.text(&["devices", "-l"], false)?);
        let shared = self
            .shared_connections()
            .into_iter()
            .filter(|id| !devices.iter().any(|device| &device.id == id))
            .collect::<Vec<_>>();
        if !shared.is_empty() {
            for address in shared {
                let _ = self.text(&["connect", address.as_str()], false);
            }
            devices = parse_devices(&self.text(&["devices", "-l"], false)?);
        }
        Ok(devices)
    }
    pub fn services(&mut self) -> Result<String, String> {
        self.text(&["mdns", "services"], false)
    }
    pub fn home_candidates(&mut self) -> Result<String, String> {
        self.shell(&[
            "cmd",
            "package",
            "query-activities",
            "--components",
            "--user",
            "0",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.HOME",
        ])
    }
    fn resolved_home(&mut self) -> Result<String, String> {
        for command in [
            vec![
                "cmd",
                "package",
                "resolve-activity",
                "--components",
                "--user",
                "0",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.HOME",
            ],
            vec![
                "pm",
                "resolve-activity",
                "--components",
                "--user",
                "0",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.HOME",
            ],
        ] {
            if let Ok(output) = self.shell(&command) {
                // Only a failed command may try the compatibility path. Invalid
                // successful output is uncertainty, not permission to guess.
                return home_safety::resolved(&output);
            }
        }
        Err("The TV's default Home could not be read.".into())
    }
    pub fn snapshot(&mut self, preset: &Preset) -> Result<Snapshot, String> {
        let device_info = self.shell(&["getprop"])?;
        if !device_info.lines().any(|line| {
            line.starts_with("[ro.build.characteristics]:")
                && (line.contains("tv") || line.contains("leanback"))
        }) {
            return Err(
                "This device does not identify itself as a TV. No changes were made.".into(),
            );
        }
        let enabled = packages(&self.shell(&["pm", "list", "packages", "-e", "--user", "0"])?);
        let disabled = packages(&self.shell(&["pm", "list", "packages", "-d", "--user", "0"])?);
        if enabled.is_empty() || !enabled.is_disjoint(&disabled) {
            return Err(
                "Could not read your TV's original software state. No changes were made.".into(),
            );
        }
        // Generic capture also serves Discovery and package-only recovery. Keep
        // exact valid resolver/fallback syntax; replacement setup checks genuine Home.
        let home = self.resolved_home()?;
        // Older Android and Fire OS may have no RoleManager. Read-only setup
        // and package cleanup do not change Home, so that service is optional.
        let role_dump = self.shell(&["dumpsys", "role"]).unwrap_or_default();
        let holders = if role_dump.contains("android.app.role.HOME") {
            home_holders(&role_dump)?
        } else {
            Vec::new()
        };
        let accessibility = self.shell(&[
            "settings",
            "get",
            "secure",
            "enabled_accessibility_services",
        ])?;
        let accessibility_enabled =
            self.shell(&["settings", "get", "secure", "accessibility_enabled"])?;
        let input_method = self.shell(&["settings", "get", "secure", "default_input_method"])?;
        if !tokens(&accessibility)
            || !tokens(&input_method)
            || !["0", "1", "null"].contains(&accessibility_enabled.as_str())
        {
            return Err("Could not safely save your original accessibility settings.".into());
        }
        let changed = preset
            .entries
            .iter()
            .filter(|p| {
                tokens(&p.package)
                    && enabled.contains(&p.package)
                    && !protected(&p.package, &input_method)
                    && !capabilities::profile_protects(&device_info, &p.package)
                    && home.split('/').next() != Some(p.package.as_str())
                    && !holders.contains(&p.package)
                    && !accessibility
                        .split(':')
                        .any(|service| service.split('/').next() == Some(p.package.as_str()))
            })
            .map(|p| p.package.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let launcher_existed = enabled.contains(LAUNCHER) || disabled.contains(LAUNCHER);
        let mut global_settings = std::collections::BTreeMap::new();
        for key in [
            "private_dns_mode",
            "private_dns_specifier",
            "window_animation_scale",
            "transition_animation_scale",
            "animator_duration_scale",
        ] {
            let value = self.shell(&["settings", "get", "global", key])?;
            let value = if value.is_empty() {
                "null".into()
            } else {
                value
            };
            if !tokens(&value) {
                return Err("Could not safely save the original network/display settings.".into());
            }
            global_settings.insert(key.into(), value);
        }
        let session_id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_millis()
            .to_string();
        Ok(Snapshot {
            agent_enabled_settings: Default::default(),
            version: 1,
            device: self.device.clone(),
            device_info,
            enabled,
            disabled,
            home,
            role_dump,
            home_holders: holders,
            accessibility,
            accessibility_enabled,
            input_method,
            changed,
            launcher_existed,
            global_settings,
            home_changed: false,
            dns_changed: Some(false),
            dns_applied: None,
            stock_home_changed: Vec::new(),
            session_id,
            self_repair_granted: false,
        })
    }
    pub fn capture(&mut self, name: &str) -> Result<String, String> {
        let bytes = self.raw(&["exec-out", "screencap", "-p"], true)?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("Could not capture your TV screen. No changes were started.".into());
        }
        self.storage.save_image(name, &bytes)
    }
    pub fn apply(
        &mut self,
        preset: &Preset,
        apk: &str,
        progress: impl FnMut(&str),
    ) -> Result<Outcome, String> {
        self.apply_with_options(preset, apk, &Options::default(), progress)
    }
    pub fn apply_with_options(
        &mut self,
        preset: &Preset,
        apk: &str,
        options: &Options,
        mut progress: impl FnMut(&str),
    ) -> Result<Outcome, String> {
        if let Some(host) = &options.dns_host
            && (!tokens(host) || host.contains('/') || host.contains(':') || !host.contains('.'))
        {
            return Err("Choose a valid ad-blocking DNS hostname.".into());
        }
        progress("Saving your original TV settings");
        let mut snapshot = self.snapshot(preset)?;
        if options.install_home || options.disable_stock_home {
            home_safety::genuine(&snapshot.home)?;
        }
        let capabilities = snapshot.capabilities();
        if (options.install_home || options.disable_stock_home)
            && !capabilities.home_install_supported
        {
            return Err(capabilities.home_unavailable_reason.unwrap_or_else(|| {
                "Home installation is unavailable on this platform. Nothing was changed.".into()
            }));
        }
        if options.dns_host.is_some() && !capabilities.private_dns_supported {
            return Err("Private DNS requires a verified Android 9 (API 28) or later TV. Nothing was changed.".into());
        }
        if !options.install_home {
            // Home-related preset entries run only in the Home installation
            // branch. Cleanup-only snapshots must record only executed changes.
            snapshot.changed.retain(|package| {
                !preset
                    .entries
                    .iter()
                    .any(|entry| entry.package == *package && entry.category == "home")
            });
        }
        let owner = agent::Identity::of(&snapshot).map_err(|_| {
            "This TV does not expose a verifiable physical identity, so recoverable setup changes are unavailable. Nothing was changed.".to_string()
        })?;
        if owner.manufacturer.is_empty()
            || owner.model.is_empty()
            || self.shell(&["am", "get-current-user"])? != "0"
        {
            return Err("Use the TV's owner (user 0) with a complete physical identity before applying setup. Nothing was changed.".into());
        }
        // An existing Remotif or previous-product install needs a Restore before another Apply.
        let previous_product_installed = previous_product_ids()
            .any(|id| snapshot.enabled.contains(id) || snapshot.disabled.contains(id));
        if options.install_home && (snapshot.launcher_existed || previous_product_installed) {
            return Err("The new Home screen is already installed. Restore your previous saved session before applying again.".into());
        }
        snapshot.home_changed = options.install_home;
        snapshot.dns_changed = Some(options.dns_host.is_some());
        snapshot.dns_applied = options.dns_host.clone();
        let path = self.storage.save_snapshot(&snapshot)?;
        let remote = format!("/sdcard/{}", brand::SHORT_ID);
        let remote_file = format!("{remote}/snapshot-{}.json", snapshot.session_id);
        self.shell(&["mkdir", "-p", &remote])?;
        self.text(&["push", &path, &remote_file], true)?;
        progress("Original settings saved on this computer and your TV");
        // Compare the same Home surface, not an asleep TV or screensaver against Home.
        self.shell(&["input", "keyevent", "KEYCODE_HOME"])?;
        self.transport.settle();
        let before = self.capture("before.png")?;
        let result: Result<Outcome, String> = (|| {
            let mut notes = Vec::new();
            for p in &snapshot.changed {
                if preset
                    .entries
                    .iter()
                    .any(|e| e.package == *p && e.category == "home")
                {
                    continue;
                }
                progress("Cleaning up optional TV software");
                if !self
                    .shell(&["pm", "disable-user", "--user", "0", p])?
                    .contains("disabled-user")
                {
                    return Err("Your TV did not accept a cleanup change.".into());
                }
            }
            if options.install_home {
                progress("Installing your new Home screen");
                if !self
                    .text(&["install", "-r", apk], true)?
                    .contains("Success")
                {
                    return Err("Your new Home screen could not be installed.".into());
                }
                self.shell(&["am", "start", "-n", &activity()])?;
                // Replace only the known previous fork's Home interception, preserving every unrelated entry.
                let services = with_home_service(&snapshot.accessibility, true);
                progress("Setting up the Home button");
                self.shell(&[
                    "settings",
                    "put",
                    "secure",
                    "enabled_accessibility_services",
                    &services,
                ])?;
                self.shell(&["settings", "put", "secure", "accessibility_enabled", "1"])?;
                let _ = self.shell(&[
                    "cmd",
                    "role",
                    "add-role-holder",
                    "--user",
                    "0",
                    "android.app.role.HOME",
                    LAUNCHER,
                ]);
                self.shell(&[
                    "cmd",
                    "package",
                    "set-home-activity",
                    "--user",
                    "0",
                    &activity(),
                ])?;
                progress("Waiting for your TV's Home button service");
                self.wait_home_service()?;
                progress("Checking your TV and Home button");
                self.shell(&["input", "keyevent", "KEYCODE_HOME"])?;
                self.transport.settle();
                self.verify_home()?;
                // Android can drop the service later on its own. With this permission the
                // launcher switches it back on itself. Recorded first so Restore always revokes it.
                progress("Letting your Home screen keep its Home button");
                snapshot.self_repair_granted = true;
                let updated = self.storage.save_snapshot(&snapshot)?;
                self.text(&["push", &updated, &remote_file], true)?;
                let _ = self.shell(&["pm", "grant", LAUNCHER, SELF_REPAIR_PERMISSION]);
                if !self.self_repair_allowed()? {
                    notes.push("Your TV didn't let the new Home screen maintain its Home button service. If Home opens Google TV again, check Remotif in your TV's Settings > Accessibility. Reconnecting Remotif only reads the TV.".into());
                }
                let has_home_cleanup = snapshot.changed.iter().any(|package| {
                    preset.entries.iter().any(|entry| entry.package == *package && entry.category == "home")
                });
                if options.disable_stock_home || has_home_cleanup {
                    // Foreground success is insufficient: re-read the actual
                    // default immediately before any dependent Home disables.
                    let candidates = self.home_candidates();
                    let default_home = self.verify_default_home()?;
                    let assessment = match candidates {
                        Ok(candidates) => home_safety::assess(&candidates, &default_home),
                        Err(_) => home_safety::Assessment::keep("The TV's Home candidates could not be read."),
                    };
                    if !assessment.allowed {
                        snapshot.changed.retain(|package| {
                            !preset.entries.iter().any(|entry| entry.package == *package && entry.category == "home")
                        });
                        let updated = self.storage.save_snapshot(&snapshot)?;
                        self.text(&["push", &updated, &remote_file], true)?;
                        notes.push(format!("{} Stock Home and optional Home services were kept enabled.", assessment.keep_reason.unwrap_or_default()));
                        progress("Stock Home and optional Home services kept enabled");
                    } else if options.disable_stock_home {
                        let stock = options
                            .stock_home
                            .iter()
                            .filter(|p| {
                                [
                                    "com.google.android.apps.tv.launcherx",
                                    "com.google.android.tvlauncher",
                                ]
                                .contains(&p.as_str())
                                    && snapshot.enabled.contains(*p)
                            })
                            .cloned()
                            .collect::<Vec<_>>();
                        snapshot.stock_home_changed = stock.clone();
                        let updated = self.storage.save_snapshot(&snapshot)?;
                        self.text(&["push", &updated, &remote_file], true)?;
                        for p in &stock {
                            if !self
                                .shell(&["pm", "disable-user", "--user", "0", p])?
                                .contains("disabled-user")
                            {
                                return Err(
                                    "Your TV could not safely finish replacing stock Home.".into(),
                                );
                            }
                        }
                    }
                }
                for p in &snapshot.changed {
                    if preset
                        .entries
                        .iter()
                        .any(|e| e.package == *p && e.category == "home")
                        && !self
                            .shell(&["pm", "disable-user", "--user", "0", p])?
                            .contains("disabled-user")
                    {
                        return Err(
                            "The optional recommendation service did not accept your change."
                                .into(),
                        );
                    }
                }
                let current_ime =
                    self.shell(&["settings", "get", "secure", "default_input_method"])?;
                let ime_package = current_ime.split('/').next().unwrap_or("");
                if !snapshot.enabled.contains(ime_package) {
                    let gboard = "com.google.android.inputmethod.latin";
                    if snapshot.enabled.contains(gboard) {
                        self.shell(&["ime","set","com.google.android.inputmethod.latin/com.android.inputmethod.latin.LatinIME"])?;
                    } else {
                        return Err("No working on-screen keyboard was found.".into());
                    }
                }
            }
            if let Some(host) = &options.dns_host {
                progress("Setting up optional ad-blocking DNS");
                self.shell(&["settings", "put", "global", "private_dns_specifier", host])?;
                self.shell(&["settings", "put", "global", "private_dns_mode", "hostname"])?;
                if self.shell(&["settings", "get", "global", "private_dns_mode"])? != "hostname"
                    || self.shell(&["settings", "get", "global", "private_dns_specifier"])? != *host
                {
                    return Err(
                        "Your TV did not accept the selected ad-blocking DNS settings.".into(),
                    );
                }
            }
            progress("Checking your selected changes");
            self.verify(&snapshot)?;
            if snapshot.home_changed && self.repair_home_service(&snapshot)? {
                notes.push("Your TV switched the Home button service off during setup, so it was turned back on.".into());
            }
            progress("Saving your after picture");
            let after = self.capture("after.png")?;
            Ok(Outcome {
                changed: snapshot.changed.clone(),
                snapshot: snapshot.clone(),
                before,
                after,
                notes,
            })
        })();
        match result {
            Ok(out) => {
                progress("Your selected TV changes are ready");
                Ok(out)
            }
            Err(error) => {
                self.failure_diagnostics();
                progress("Something failed — putting your TV back");
                match self.restore(&snapshot, &mut progress) {
                    Ok(()) => Err(format!("{error} Your original settings were restored.")),
                    Err(rollback) => Err(format!(
                        "{error} Automatic restore also failed: {rollback}. Keep the saved snapshot and try Restore again."
                    )),
                }
            }
        }
    }
    fn self_repair_allowed(&mut self) -> Result<bool, String> {
        let dump = self.shell(&["dumpsys", "package", LAUNCHER])?;
        Ok(dump.lines().any(|l| {
            let l = l.trim();
            l.starts_with(&format!("{SELF_REPAIR_PERMISSION}:")) && l.contains("granted=true")
        }))
    }
    /// Puts Remotif's Home button service back if Android switched it off.
    ///
    /// Only runs for a TV with a saved session in which Apply installed the Home screen, so the
    /// session's original accessibility value still restores it exactly. Only our own entry is
    /// added; every other service stays as it is. Returns whether anything changed.
    pub fn repair_home_service(&mut self, session: &Snapshot) -> Result<bool, String> {
        if !session.home_changed || session.device != self.device {
            return Ok(false);
        }
        let installed =
            packages(&self.shell(&["pm", "list", "packages", "--user", "0", LAUNCHER])?);
        if !installed.contains(LAUNCHER) {
            return Ok(false);
        }
        let current = self.shell(&[
            "settings",
            "get",
            "secure",
            "enabled_accessibility_services",
        ])?;
        let switch = self.shell(&["settings", "get", "secure", "accessibility_enabled"])?;
        if home_service_enabled(&current) && switch == "1" {
            return Ok(false);
        }
        let services = with_home_service(&current, false);
        if !tokens(&services) {
            return Err("Your TV's accessibility settings could not be read safely.".into());
        }
        self.shell(&[
            "settings",
            "put",
            "secure",
            "enabled_accessibility_services",
            &services,
        ])?;
        self.shell(&["settings", "put", "secure", "accessibility_enabled", "1"])?;
        self.wait_home_service()?;
        Ok(true)
    }
    fn wait_home_service(&mut self) -> Result<(), String> {
        for attempt in 0..8 {
            let services = self.shell(&["dumpsys", "accessibility"])?;
            let setting = self.shell(&[
                "settings",
                "get",
                "secure",
                "enabled_accessibility_services",
            ])?;
            let _ = self
                .storage
                .save_diagnostic("home-service-readiness.txt", services.as_bytes());
            if setting.split(':').any(|s| s == service())
                && services.lines().any(|line| {
                    line.contains("Bound services:")
                        && line.contains(&format!("label={}", brand::DISPLAY_NAME))
                        && line.contains("TYPE_WINDOW_STATE_CHANGED")
                })
            {
                return Ok(());
            }
            if attempt < 7 {
                self.transport.settle();
            }
        }
        Err("Your TV did not activate the new Home button service.".into())
    }
    fn failure_diagnostics(&mut self) {
        for (name, args) in [
            (
                "failure-activities.txt",
                vec!["dumpsys", "activity", "activities"],
            ),
            (
                "failure-accessibility.txt",
                vec!["dumpsys", "accessibility"],
            ),
            (
                "failure-service-setting.txt",
                vec![
                    "settings",
                    "get",
                    "secure",
                    "enabled_accessibility_services",
                ],
            ),
            ("failure-launcher.txt", vec!["dumpsys", "package", LAUNCHER]),
        ] {
            if let Ok(text) = self.shell(&args) {
                let _ = self.storage.save_diagnostic(name, text.as_bytes());
            }
        }
        let _ = self.capture("failure-before-restore.png");
    }
    fn verify_home(&mut self) -> Result<(), String> {
        self.verify_default_home()?;
        let activities = self.shell(&["dumpsys", "activity", "activities"])?;
        if !activities.lines().any(|l| {
            (l.contains("mResumedActivity") || l.contains("topResumedActivity"))
                && l.contains(&activity())
        }) {
            return Err("The Home button did not open the new Home screen.".into());
        }
        Ok(())
    }
    fn verify_default_home(&mut self) -> Result<String, String> {
        let home = self.resolved_home()?;
        if home_safety::same_home(&home, &activity()) {
            return Ok(home);
        }
        // Google TV can keep resolving MAIN/HOME to the stock launcher while the
        // TV's saved preferred activity is Remotif. Accept that saved choice;
        // verify_home still requires Remotif's Home activity to be resumed.
        let preferred = self
            .shell(&["dumpsys", "package", "preferred"])
            .ok()
            .and_then(|text| home_safety::preferred_home(&text).ok().flatten());
        match preferred {
            Some(preferred) if home_safety::same_home(&preferred, &activity()) => Ok(preferred),
            _ => Err("The TV's default Home is not Remotif. Setup cannot safely continue.".into()),
        }
    }
    fn verify(&mut self, snapshot: &Snapshot) -> Result<(), String> {
        if snapshot.home_changed {
            self.verify_home()?;
        }
        let disabled = packages(&self.shell(&["pm", "list", "packages", "-d", "--user", "0"])?);
        let mut expected = snapshot.disabled.clone();
        expected.extend(snapshot.changed.iter().cloned());
        expected.extend(snapshot.stock_home_changed.iter().cloned());
        if disabled != expected {
            return Err("The cleanup check did not match the saved plan.".into());
        }
        Ok(())
    }
    fn setting(&mut self, key: &str, value: &str) -> Result<(), String> {
        if value == "null" || value.is_empty() {
            self.shell(&["settings", "delete", "secure", key])?;
        } else {
            self.shell(&["settings", "put", "secure", key, value])?;
        }
        Ok(())
    }
    /// Manual checkpoints own only animation speed. They must remain usable
    /// after unrelated app, DNS, layout or Home changes.
    pub fn restore_animation_checkpoint(
        &mut self,
        snapshot: &Snapshot,
        mut progress: impl FnMut(&str),
    ) -> Result<(), String> {
        if snapshot.version != 1
            || snapshot.device != self.device
            || snapshot.home_changed
            || snapshot.dns_changed != Some(false)
            || !snapshot.changed.is_empty()
            || !snapshot.stock_home_changed.is_empty()
        {
            return Err(
                "This is not an animation-only restore point. Nothing was restored.".into(),
            );
        }
        let saved_owner = agent::Identity::of(snapshot)
            .map_err(|_| "The restore point has no verifiable TV identity.".to_string())?;
        let mut live = snapshot.clone();
        live.device_info = self.shell(&["getprop"])?;
        if saved_owner.manufacturer.is_empty()
            || saved_owner.model.is_empty()
            || agent::Identity::of(&live).ok().as_ref() != Some(&saved_owner)
            || self.shell(&["am", "get-current-user"])? != "0"
        {
            return Err("The restore point belongs to a different physical TV or user. Nothing was restored.".into());
        }
        let keys = [
            "window_animation_scale",
            "transition_animation_scale",
            "animator_duration_scale",
        ];
        for key in keys {
            let value = snapshot
                .global_settings
                .get(key)
                .ok_or("The restore point is missing an animation value. Nothing was restored.")?;
            if value != "null"
                && !value
                    .parse::<f32>()
                    .is_ok_and(|v| v.is_finite() && (0.0..=100.0).contains(&v))
            {
                return Err(
                    "The restore point contains an invalid animation value. Nothing was restored."
                        .into(),
                );
            }
        }
        progress("Restoring the saved animation speed");
        for key in keys {
            let value = &snapshot.global_settings[key];
            if value == "null" {
                self.shell(&["settings", "delete", "global", key])?;
            } else {
                self.shell(&["settings", "put", "global", key, value])?;
            }
            let actual = self.shell(&["settings", "get", "global", key])?;
            if actual != *value && !(value == "null" && actual.is_empty()) {
                return Err("The saved animation speed could not be verified. The restore point is retained.".into());
            }
        }
        progress("Saved animation speed restored and verified");
        Ok(())
    }
    pub fn restore(
        &mut self,
        snapshot: &Snapshot,
        mut progress: impl FnMut(&str),
    ) -> Result<(), String> {
        if snapshot.version != 1
            || snapshot.device != self.device
            || home_safety::resolved(&snapshot.home).is_err()
            || !tokens(&snapshot.accessibility)
            || !tokens(&snapshot.input_method)
            || !["0", "1", "null"].contains(&snapshot.accessibility_enabled.as_str())
            || !snapshot.home_holders.iter().all(|s| tokens(s))
        {
            return Err("This saved session does not match your TV or is invalid.".into());
        }
        // Transport addresses can be reused. Prove the physical owner before
        // any restore write, using the getprop already retained in snapshots.
        let saved_owner = agent::Identity::of(snapshot).map_err(|_| {
            "This backup has no verifiable physical TV identity. Nothing was restored.".to_string()
        })?;
        if saved_owner.manufacturer.is_empty() || saved_owner.model.is_empty() {
            return Err(
                "This backup has an incomplete physical TV identity. Nothing was restored.".into(),
            );
        }
        let mut live_identity = snapshot.clone();
        live_identity.device_info = self.shell(&["getprop"])?;
        if agent::Identity::of(&live_identity).ok().as_ref() != Some(&saved_owner)
            || self.shell(&["am", "get-current-user"])? != "0"
        {
            return Err(
                "This backup belongs to a different physical TV or user. Nothing was restored."
                    .into(),
            );
        }
        // Validate owned/legacy DNS before restoring even one app/Home setting.
        if let Some(host) = &snapshot.dns_applied
            && (snapshot.dns_changed != Some(true)
                || !tokens(host)
                || host.contains('/')
                || host.contains(':')
                || !host.contains('.'))
        {
            return Err("This backup's DNS ownership is invalid. No TV changes were made.".into());
        }
        if snapshot.dns_changed != Some(false) {
            for key in ["private_dns_mode", "private_dns_specifier"] {
                if let Some(saved) = snapshot.global_settings.get(key) {
                    let current = self.shell(&["settings", "get", "global", key])?;
                    let current = if current.is_empty() {
                        "null"
                    } else {
                        current.as_str()
                    };
                    let applied = snapshot.dns_applied.as_deref().map(|host| {
                        if key == "private_dns_mode" {
                            "hostname"
                        } else {
                            host
                        }
                    });
                    if current != saved && Some(current) != applied {
                        return Err(if applied.is_none() {
                            "This older backup cannot prove current DNS ownership. Restore the separate DNS plan or explicitly restore its recorded DNS values, then retry setup Undo. No TV changes were made."
                        } else {
                            "Private DNS changed outside this setup. Undo the separate DNS plan first, then retry setup Undo. No TV changes were made."
                        }.into());
                    }
                }
            }
        }
        progress("Restoring your original TV settings");
        let mut failures = Vec::new();
        for p in &snapshot.changed {
            if tokens(p)
                && snapshot.enabled.contains(p)
                && let Err(e) = self.shell(&["pm", "enable", "--user", "0", p])
            {
                failures.push(e);
            }
        }
        for p in &snapshot.stock_home_changed {
            if snapshot.enabled.contains(p)
                && [
                    "com.google.android.apps.tv.launcherx",
                    "com.google.android.tvlauncher",
                ]
                .contains(&p.as_str())
                && let Err(e) = self.shell(&["pm", "enable", "--user", "0", p])
            {
                failures.push(e);
            }
        }
        if snapshot.home_changed {
            for (key, value) in [
                (
                    "enabled_accessibility_services",
                    snapshot.accessibility.as_str(),
                ),
                (
                    "accessibility_enabled",
                    snapshot.accessibility_enabled.as_str(),
                ),
                ("default_input_method", snapshot.input_method.as_str()),
            ] {
                if let Err(e) = self.setting(key, value) {
                    failures.push(e);
                }
            }
            if let Err(e) = self.shell(&[
                "cmd",
                "package",
                "set-home-activity",
                "--user",
                "0",
                &snapshot.home,
            ]) {
                failures.push(e);
            }
            if let Err(e) = self.shell(&[
                "cmd",
                "role",
                "remove-role-holder",
                "--user",
                "0",
                "android.app.role.HOME",
                LAUNCHER,
            ]) {
                failures.push(e);
            }
            for holder in &snapshot.home_holders {
                if let Err(e) = self.shell(&[
                    "cmd",
                    "role",
                    "add-role-holder",
                    "--user",
                    "0",
                    "android.app.role.HOME",
                    holder,
                ]) {
                    failures.push(e);
                }
            }
            let installed =
                packages(&self.shell(&["pm", "list", "packages", "--user", "0", LAUNCHER])?)
                    .contains(LAUNCHER);
            if snapshot.self_repair_granted
                && installed
                && let Err(e) = self.shell(&["pm", "revoke", LAUNCHER, SELF_REPAIR_PERMISSION])
            {
                failures.push(e);
            }
            if !snapshot.launcher_existed
                && installed
                && let Err(e) = self.text(&["uninstall", LAUNCHER], true)
            {
                failures.push(e);
            }
            // Sessions from older application IDs, or a leftover previous install, still uninstall.
            for id in brand::LEGACY_APPLICATION_IDS {
                if snapshot.enabled.contains(*id) || snapshot.disabled.contains(*id) {
                    continue;
                }
                let leftover =
                    packages(&self.shell(&["pm", "list", "packages", "--user", "0", id])?)
                        .contains(*id);
                if !leftover {
                    continue;
                }
                let _ = self.shell(&["pm", "revoke", id, SELF_REPAIR_PERMISSION]);
                let _ = self.shell(&[
                    "cmd",
                    "role",
                    "remove-role-holder",
                    "--user",
                    "0",
                    "android.app.role.HOME",
                    id,
                ]);
                if let Err(e) = self.text(&["uninstall", id], true) {
                    failures.push(e);
                }
            }
        }
        for (key, value) in &snapshot.global_settings {
            if snapshot.dns_changed == Some(false)
                && ["private_dns_mode", "private_dns_specifier"].contains(&key.as_str())
            {
                continue;
            }
            if ![
                "private_dns_mode",
                "private_dns_specifier",
                "window_animation_scale",
                "transition_animation_scale",
                "animator_duration_scale",
            ]
            .contains(&key.as_str())
                || !tokens(value)
            {
                return Err("The saved network/display settings are invalid.".into());
            }
            let result = if value == "null" {
                self.shell(&["settings", "delete", "global", key])
            } else {
                self.shell(&["settings", "put", "global", key, value])
            };
            if let Err(e) = result {
                failures.push(e);
            }
        }
        let enabled = packages(&self.shell(&["pm", "list", "packages", "-e", "--user", "0"])?);
        let disabled = packages(&self.shell(&["pm", "list", "packages", "-d", "--user", "0"])?);
        if enabled != snapshot.enabled || disabled != snapshot.disabled {
            failures
                .push("The restored software state does not match the original snapshot.".into());
        }
        if self.shell(&[
            "settings",
            "get",
            "secure",
            "enabled_accessibility_services",
        ])? != snapshot.accessibility
        {
            failures.push("Your original accessibility settings could not be verified.".into());
        }
        if self.shell(&["settings", "get", "secure", "accessibility_enabled"])?
            != snapshot.accessibility_enabled
        {
            failures.push("Your original accessibility switch could not be verified.".into());
        }
        if self.shell(&["settings", "get", "secure", "default_input_method"])?
            != snapshot.input_method
        {
            failures.push("Your original keyboard could not be verified.".into());
        }
        if snapshot.role_dump.contains("android.app.role.HOME")
            && home_holders(&self.shell(&["dumpsys", "role"])?)? != snapshot.home_holders
        {
            failures.push("Your original Home preference could not be verified.".into());
        }
        let home = self.resolved_home()?;
        if !home_safety::same_home(&home, &snapshot.home) {
            failures.push("Your original Home screen could not be verified.".into());
        }
        for (key, value) in &snapshot.global_settings {
            if snapshot.dns_changed == Some(false)
                && ["private_dns_mode", "private_dns_specifier"].contains(&key.as_str())
            {
                continue;
            }
            let restored = self.shell(&["settings", "get", "global", key])?;
            let restored = if restored.is_empty() {
                "null"
            } else {
                restored.as_str()
            };
            if restored != value {
                failures.push("An original network/display setting could not be verified.".into());
            }
        }
        if failures.is_empty() {
            progress("Your original TV settings are restored");
            Ok(())
        } else {
            Err(failures.join(" "))
        }
    }
}

pub mod ai_usage;
pub mod calendar;
pub mod hardware;
mod card_decor;
