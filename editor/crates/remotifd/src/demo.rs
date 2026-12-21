//! Offline demo TV. Every response built here is labelled `demo: true` in the
//! status document; nothing in this module touches a real device.

use std::collections::BTreeSet;

use image::{ImageEncoder, RgbImage};
use tvadb::Preset;
use tvadb::debloat::{App, AppState, BlockReason, Inventory};

use crate::state::TvInfo;

pub const DEMO_DEVICE: &str = "demo-tv";
pub const DEMO_IDENTITY: &str = "demo-identity-v1";
pub const DEMO_NAME: &str = "Studio display (demo)";

pub fn tv() -> TvInfo {
    TvInfo {
        id: DEMO_DEVICE.into(),
        name: DEMO_NAME.into(),
        state: "device".into(),
        connected: true,
        transport: "demo".into(),
    }
}

const ELIGIBLE: [&str; 5] = [
    "telemetry",
    "manufacturer_content",
    "background",
    "preloaded",
    "ask_first",
];

pub fn inventory(catalog: &Preset, disabled: &BTreeSet<String>) -> Inventory {
    let mut apps = Vec::new();
    for entry in catalog
        .entries
        .iter()
        .filter(|entry| ELIGIBLE.contains(&entry.category.as_str()))
        .take(14)
    {
        let name = entry
            .reason
            .split_once(": ")
            .map_or(entry.reason.as_str(), |(name, _)| name)
            .to_string();
        apps.push(App {
            package: entry.package.clone(),
            name,
            risk: format!("{} risk", entry.risk),
            category: entry.category.clone(),
            state: Some(AppState {
                installed: true,
                enabled: if disabled.contains(&entry.package) {
                    3
                } else {
                    0
                },
            }),
            blocked: None,
        });
    }
    for (package, name, category, risk, reason) in [
        (
            "com.android.settings",
            "System settings",
            "System",
            "Protected",
            BlockReason::Protected,
        ),
        (
            "com.google.android.apps.tv.launcherx",
            "Google TV Home",
            "Home",
            "Medium",
            BlockReason::NoVerifiedRule,
        ),
    ] {
        apps.push(App {
            package: package.into(),
            name: name.into(),
            risk: risk.into(),
            category: category.into(),
            state: None,
            blocked: Some(reason),
        });
    }
    Inventory {
        device: DEMO_DEVICE.into(),
        identity: DEMO_IDENTITY.into(),
        apps,
    }
}

pub const DEMO_APPS: [&str; 9] = [
    "com.netflix.ninja",
    "com.spotify.tv.android",
    "com.plexapp.android",
    "tv.twitch.android.app",
    "com.google.android.youtube.tv",
    "com.disney.disneyplus",
    "com.hulu.livingroomplus",
    "com.amazon.amazonvideo.livingroom",
    "com.apple.atve.androidtv.appletv",
];

pub fn preview_jpeg() -> Result<Vec<u8>, String> {
    let (width, height) = (960u32, 540u32);
    let mut image = RgbImage::new(width, height);
    let mut seed = 0x9E37_79B9u32;
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let fx = x as f32 / width as f32;
        let fy = y as f32 / height as f32;
        // Warm charcoal room.
        let mut r = 0.075 + 0.10 * fy;
        let mut g = 0.062 + 0.075 * fy;
        let mut b = 0.050 + 0.055 * fy;
        // Amber sun, slightly off centre.
        let dx = fx - 0.70;
        let dy = fy - 0.38;
        let glow = (-(dx * dx * 7.0 + dy * dy * 11.0) * 5.2).exp();
        r += 0.62 * glow;
        g += 0.34 * glow;
        b += 0.10 * glow;
        let disc = dx * dx + dy * dy;
        if disc < 0.018 {
            let edge = (0.018 - disc) / 0.018;
            let blend = edge.clamp(0.0, 1.0).powf(0.35);
            r = r * (1.0 - blend) + 0.97 * blend;
            g = g * (1.0 - blend) + 0.91 * blend;
            b = b * (1.0 - blend) + 0.78 * blend;
        }
        // Horizon and soft reflection.
        let horizon = 0.66;
        if (fy - horizon).abs() < 0.0015 {
            r += 0.18;
            g += 0.12;
            b += 0.07;
        }
        if fy > horizon && fy < horizon + 0.16 {
            let band = (fy - horizon) / 0.16;
            let shimmer = (fx * 46.0 + band * 9.0).sin() * 0.5 + 0.5;
            r += 0.10 * (1.0 - band) * shimmer;
            g += 0.07 * (1.0 - band) * shimmer;
            b += 0.04 * (1.0 - band) * shimmer;
        }
        // A shelf of app tiles along the bottom.
        if fy > 0.82 && fy < 0.92 {
            let slot = (fx * 7.0).floor();
            let within = fx * 7.0 - slot;
            if within > 0.12 && within < 0.88 {
                let index = slot as u32;
                let tone = (index as f32 * 0.37).sin() * 0.5 + 0.5;
                r = r * 0.55 + (0.22 + 0.35 * tone) * 0.45;
                g = g * 0.55 + (0.18 + 0.22 * tone) * 0.45;
                b = b * 0.55 + (0.13 + 0.10 * tone) * 0.45;
            }
        }
        // Very light grain so the frame reads as a captured screen.
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let grain = ((seed & 0xFF) as f32 / 255.0 - 0.5) * 0.025;
        pixel[0] = ((r + grain).clamp(0.0, 1.0) * 255.0) as u8;
        pixel[1] = ((g + grain).clamp(0.0, 1.0) * 255.0) as u8;
        pixel[2] = ((b + grain).clamp(0.0, 1.0) * 255.0) as u8;
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 86)
        .write_image(
            image.as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|error| error.to_string())?;
    Ok(out)
}

pub fn health() -> serde_json::Value {
    serde_json::json!({
        "metrics": [
            {"label": "Storage", "value": "1.6 GB free of 4.0 GB", "fraction": 0.60},
            {"label": "Memory", "value": "1,410 MB free of 2,898 MB", "fraction": 0.51},
            {"label": "Network", "value": "Wi-Fi · -54 dBm", "fraction": 0.60},
            {"label": "Temperature", "value": "Status 0", "fraction": null}
        ],
        "log": {"lines": 40, "anr": 0, "low_memory": 0},
        "captured_at_ms": crate::state::now_ms()
    })
}
