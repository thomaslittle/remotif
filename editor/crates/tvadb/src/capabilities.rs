//! Device-reported Android TV capabilities, independent of the setup brand picker.
//! Cleanup still requires exact per-user state and advertised reversible commands.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    AndroidTv,
    FireOs,
    UnknownAndroid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformCapabilities {
    pub platform: Platform,
    pub manufacturer: String,
    pub model: String,
    pub device: String,
    pub sdk: Option<u32>,
    pub television: bool,
    pub home_role_supported: bool,
    pub home_install_supported: bool,
    pub home_unavailable_reason: Option<String>,
    pub private_dns_supported: bool,
    pub cleanup_profile: Option<String>,
}

pub(crate) fn property<'a>(properties: &'a str, key: &str) -> &'a str {
    let prefix = format!("[{key}]: [");
    let mut values = properties.lines().filter_map(|line| {
        line.strip_prefix(&prefix)
            .and_then(|value| value.strip_suffix(']'))
    });
    let value = values.next().unwrap_or("");
    if values.next().is_some() { "" } else { value }
}

impl PlatformCapabilities {
    /// A resolved Amazon Home identifies Fire OS only when Android SDK evidence exists.
    pub fn with_resolved_home(mut self, home: &str) -> Self {
        if self.sdk.is_some()
            && matches!(
                home.split('/').next(),
                Some("com.amazon.tv.launcher" | "com.amazon.firehomestarter")
            )
        {
            self.platform = Platform::FireOs;
            self.home_install_supported = false;
            self.home_unavailable_reason = Some("Fire OS keeps Amazon Home. Use supported cleanup only; Remotif Home installation is unavailable.".into());
        }
        self
    }

    pub fn from_properties(properties: &str, home_role_supported: bool) -> Self {
        let manufacturer = property(properties, "ro.product.manufacturer").to_owned();
        let model = property(properties, "ro.product.model").to_owned();
        let device = property(properties, "ro.product.device").to_owned();
        let sdk = property(properties, "ro.build.version.sdk")
            .parse::<u32>()
            .ok()
            .filter(|sdk| *sdk > 0);
        let television = property(properties, "ro.build.characteristics")
            .split(',')
            .any(|value| matches!(value.trim(), "tv" | "leanback"));
        // Amazon branding also appears on Vega devices. Android package operations
        // require Android SDK evidence; explicit Fire OS properties remain sufficient.
        let amazon = manufacturer.eq_ignore_ascii_case("amazon")
            || property(properties, "ro.product.brand").eq_ignore_ascii_case("amazon");
        let fire = !property(properties, "ro.build.version.fireos").is_empty()
            || (amazon && sdk.is_some());
        let platform = if fire {
            Platform::FireOs
        } else if television && sdk.is_some() {
            Platform::AndroidTv
        } else {
            Platform::UnknownAndroid
        };
        let reason = if !television {
            Some(
                "This device does not report Android TV capabilities. Home installation is unavailable.",
            )
        } else if fire {
            Some(
                "Fire OS keeps Amazon Home. Use supported cleanup only; Remotif Home installation is unavailable.",
            )
        } else if sdk.is_none() {
            Some("The Android API level could not be verified. Home installation is unavailable.")
        } else if sdk.is_some_and(|sdk| sdk < 26) {
            Some("Remotif Home requires Android 8 (API 26) or later. Use supported cleanup only.")
        } else if !home_role_supported {
            Some(
                "This TV cannot report an exact Android Home role. Home installation is unavailable; supported cleanup can still be reviewed.",
            )
        } else if property(properties, "ro.product.device") == "tcl_mt5879_cn" {
            Some(
                "This TCL platform is reported to block launcher sideloading. Keep its original Home and use supported cleanup only.",
            )
        } else {
            None
        };
        Self {
            platform,
            manufacturer,
            model,
            device,
            sdk,
            television,
            home_role_supported,
            home_install_supported: reason.is_none(),
            home_unavailable_reason: reason.map(str::to_owned),
            private_dns_supported: television && sdk.is_some_and(|sdk| sdk >= 28),
            cleanup_profile: matched_profile(properties).map(str::to_owned),
        }
    }
}

// Model/build evidence: Gathin23/cleanyourtv, MIT, copyright 2026 Gathin.
// Pinned commit f2a336a62965832daad607fa288e1d8f1de528d4; see profile source URLs.
fn matched_profile(properties: &str) -> Option<&'static str> {
    let sdk = property(properties, "ro.build.version.sdk");
    let maker = property(properties, "ro.product.manufacturer");
    let device = property(properties, "ro.product.device");
    if maker.eq_ignore_ascii_case("tcl")
        && sdk == "30"
        && device == "G05"
        && property(properties, "ro.product.name") == "G05_4K_GB"
        && [
            property(properties, "ro.build.display.id"),
            property(properties, "ro.build.version.incremental"),
        ]
        .contains(&"AR2101")
    {
        Some("tcl-g05-ar2101")
    } else if maker.eq_ignore_ascii_case("hisense")
        && sdk == "30"
        && device == "xiaoyushan"
        && property(properties, "ro.build.id") == "RTT2.221108.001"
        && property(properties, "ro.build.version.incremental") == "00.00.00.18"
    {
        Some("hisense-xiaoyushan-rtt2-00.00.00.18")
    } else {
        None
    }
}

/// Additional reviewable candidates only on the exact reported platform/build.
/// No stock Home, TV input, updater, casting, voice or account package is added.
pub fn profile_entries(properties: &str) -> Vec<crate::Entry> {
    let (example, vendor, rules): (&str, &str, &[(&str, &str)]) = match matched_profile(properties)
    {
        Some("tcl-g05-ar2101") => (
            "tcl-65c735",
            "TCL G05 / AR2101",
            &[
                (
                    "com.tcl.waterfall.overseas",
                    "TCL content recommendations; its recommendation rows will be unavailable.",
                ),
                (
                    "com.tcl.messagebox",
                    "TCL promotional messages; this message surface will be unavailable.",
                ),
                (
                    "com.tcl.esticker",
                    "TCL retail demonstration stickers; showroom stickers will be unavailable.",
                ),
            ],
        ),
        Some("hisense-xiaoyushan-rtt2-00.00.00.18") => (
            "hisense-hismarttv-a4-android11",
            "Hisense xiaoyushan / RTT2.221108.001",
            &[
                (
                    "com.hisense.evservice",
                    "Hisense automatic content recognition; viewing-recognition features will be unavailable.",
                ),
                (
                    "com.hisense.service.message",
                    "Hisense push messages; manufacturer push messages will be unavailable.",
                ),
            ],
        ),
        _ => return Vec::new(),
    };
    rules.iter().map(|(package, reason)| crate::Entry {
        package: (*package).into(), reason: (*reason).into(), risk: "medium".into(),
        category: if example == "hisense-hismarttv-a4-android11" { "telemetry" } else { "manufacturer_content" }.into(), vendor: vendor.into(),
        source: format!("https://github.com/Gathin23/cleanyourtv/blob/f2a336a62965832daad607fa288e1d8f1de528d4/examples/{example}/debloat.txt"),
    }).collect()
}

pub(crate) fn profile_protects(properties: &str, package: &str) -> bool {
    if property(properties, "ro.product.device") == "tcl_mt5879_cn"
        && [
            "com.tcl.guard",
            "com.tcl.ttvs",
            "com.tcl.appmarket2",
            "com.tcl.cyberui",
        ]
        .contains(&package)
    {
        return true;
    }
    match matched_profile(properties) {
        Some("tcl-g05-ar2101") => [
            "com.tcl.tv",
            "com.tcl.tvinput",
            "com.tcl.system.server",
            "com.tcl.initsetup",
            "com.tcl.factory.view",
            "com.tcl.autopair",
            "com.tcl.tcl_bt_rcu_service",
            "com.tcl.keyhelp",
            "com.tcl.eva",
            "com.tcl.suspension",
        ]
        .contains(&package),
        Some("hisense-xiaoyushan-rtt2-00.00.00.18") => {
            package.starts_with("com.mediatek.")
                || [
                    "com.hisense.tv.smartsense",
                    "com.vt.tv.smartsense.ui",
                    "com.hisense.kpad",
                    "com.hisense.favkey",
                    "com.mstar.netflixobserver",
                    "com.vidaa.persistent.service",
                    "com.hisense.tv.smartservice",
                    "com.hisense.tv.customerlauncher",
                    "com.hisense.uifac",
                    "com.hisense.audio_update_service",
                    "com.vt.eula",
                ]
                .contains(&package)
        }
        _ => false,
    }
}
