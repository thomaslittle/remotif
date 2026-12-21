//! The selected TV's launchable apps, for the Designer's dock and app-list pickers.
//!
//! Android exposes launchable components over ADB but not package-manager labels or icons, so the
//! picker shows the package id, a friendly name for well-known TV apps and a monogram plate. The
//! TV still draws the real icon and banner. Nothing here is written to the design document.
use crate::native;
use std::collections::BTreeMap;
use tvadb::Transport;

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceApp {
    pub package: String,
    pub label: String,
}

#[derive(Clone, Default)]
pub struct DeviceApps {
    /// The TV the list belongs to, `demo`, or none when disconnected.
    pub device: Option<String>,
    pub loading: bool,
    pub loaded: bool,
    pub error: Option<String>,
    pub apps: Vec<DeviceApp>,
}

/// Friendly names for apps that are common on living-room TVs. Everything else is derived from
/// the package id; this is a display convenience, never a claim about installed data.
pub fn label(package: &str) -> String {
    let known = match package {
        "com.netflix.ninja" => "Netflix",
        "com.google.android.youtube.tv" => "YouTube",
        "com.google.android.youtube.tvunplugged" => "YouTube TV",
        "com.spotify.tv.android" => "Spotify",
        "com.plexapp.android" => "Plex",
        "tv.twitch.android.app" => "Twitch",
        "com.disney.disneyplus" => "Disney+",
        "com.amazon.amazonvideo.livingroom" => "Prime Video",
        "com.apple.atve.androidtv.appletv" => "Apple TV",
        "com.apple.atve.sony.appletv" => "Apple TV",
        "com.wbd.stream" => "Max",
        "com.hulu.livingroomplus" => "Hulu",
        "com.crunchyroll.crunchyroid" => "Crunchyroll",
        "org.xbmc.kodi" => "Kodi",
        "org.jellyfin.androidtv" => "Jellyfin",
        "org.smarttube.stable" => "SmartTube",
        "com.teamsmart.videomanager.tv" => "SmartTube",
        "org.videolan.vlc" => "VLC",
        "com.valvesoftware.steamlink" => "Steam Link",
        "com.nvidia.tegrazone3" => "GeForce NOW",
        "com.google.android.youtube.tvmusic" => "YouTube Music",
        "com.google.android.tvlauncher" => "Google TV",
        "com.android.vending" => "Play Store",
        "com.android.settings" => "Settings",
        "com.google.android.tv" => "Live TV",
        "com.google.android.apps.tv.launcherx" => "Google TV Home",
        "dev.remotif.launcher" => "Remotif Home",
        "com.sony.dtv.tvx" => "TV",
        "com.sony.dtv.timers" => "Timers",
        "com.sony.dtv.notificationcenter" => "Notifications",
        "com.sony.dtv.seeds.iot" => "IoT devices",
        "air.com.vudu.air.DownloaderTablet" => "Vudu",
        "com.esaba.downloader" => "Downloader",
        "com.pbs.video" => "PBS Video",
        _ => "",
    };
    if known.is_empty() {
        derived_label(package)
    } else {
        known.to_string()
    }
}

/// `com.example.my_app` → `My app`. Last-resort display name when no friendly name is known.
fn derived_label(package: &str) -> String {
    let last = package
        .rsplit('.')
        .find(|part| !part.is_empty() && !matches!(*part, "android" | "tv" | "app"))
        .or_else(|| package.rsplit('.').next())
        .unwrap_or(package)
        .replace(['_', '-'], " ");
    let mut chars = last.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => package.to_string(),
    }
}

fn adb(device: &str, args: &[&str]) -> Result<String, String> {
    let mut argv = vec![
        "-P".into(),
        tvadb::SERVER_PORT.to_string(),
        "-s".into(),
        device.into(),
    ];
    argv.extend(args.iter().map(|s| s.to_string()));
    String::from_utf8(native::NativeTransport::new().run(&argv)?)
        .map(|s| s.trim().to_string())
        .map_err(|_| "The TV returned unreadable text.".into())
}

/// Reads launchable leanback activities for user 0, with a MAIN/LAUNCHER fallback.
///
/// This mirrors the launcher's own app catalog, so the picker count matches `showAll` on the TV.
pub fn read(device: &str) -> Result<Vec<DeviceApp>, String> {
    let installed = adb(device, &["shell", "pm", "list", "packages", "--user", "0"])?;
    let mut packages: BTreeMap<String, DeviceApp> = BTreeMap::new();
    for category in [
        "android.intent.category.LEANBACK_LAUNCHER",
        "android.intent.category.LAUNCHER",
    ] {
        if !packages.is_empty() {
            break;
        }
        if let Ok(dump) = adb(
            device,
            &[
                "shell",
                "cmd",
                "package",
                "query-activities",
                "--brief",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                category,
            ],
        ) {
            for line in dump.lines() {
                let Some(component) = line.split_whitespace().find(|word| word.contains('/'))
                else {
                    continue;
                };
                let package = component.split('/').next().unwrap_or("").trim();
                if package.is_empty() || !installed.contains(&format!("package:{package}")) {
                    continue;
                }
                packages
                    .entry(package.to_string())
                    .or_insert_with(|| DeviceApp {
                        package: package.to_string(),
                        label: label(package),
                    });
            }
        }
    }
    if packages.is_empty() {
        return Err("No launchable apps were reported for this TV. Check that it is awake and connected.".into());
    }
    Ok(packages.into_values().collect())
}

/// Clearly-labelled stand-ins for the preview/demo mode, where there is no TV to read.
pub fn sample() -> Vec<DeviceApp> {
    [
        "com.netflix.ninja",
        "com.google.android.youtube.tv",
        "com.spotify.tv.android",
        "com.plexapp.android",
        "com.disney.disneyplus",
        "com.amazon.amazonvideo.livingroom",
        "tv.twitch.android.app",
        "com.apple.atve.androidtv.appletv",
        "com.wbd.stream",
        "com.hulu.livingroomplus",
        "com.crunchyroll.crunchyroid",
        "org.xbmc.kodi",
    ]
    .iter()
    .map(|package| DeviceApp {
        package: package.to_string(),
        label: label(package),
    })
    .collect()
}

/// Stable plate color for a monogram when no icon is available over ADB.
pub fn monogram_color(package: &str) -> u32 {
    let hash = package
        .bytes()
        .fold(0u32, |sum, b| sum.wrapping_mul(31).wrapping_add(b as u32));
    const PLATES: [u32; 6] = [0x2E3A4E, 0x3A2E4E, 0x2E4A3A, 0x4A3A2E, 0x3E2E2E, 0x2E444A];
    PLATES[(hash as usize) % PLATES.len()]
}
