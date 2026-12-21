//! Desktop window transparency and compositor blur (Settings › Appearance).
//!
//! Transparency is per-pixel alpha on surface fills; text colors stay opaque. It uses GPUI's
//! `WindowBackgroundAppearance::Transparent`, which clears the Wayland opaque region / enables
//! the alpha visual on X11 when the compositor supports one. Blur uses GPUI's `Blurred` only on
//! backends that implement it; the pinned GPUI Linux backend binds only the old KWin blur
//! protocol, so blur is hidden on Linux rather than pretending alpha is blur.
use gpui::{Hsla, WindowBackgroundAppearance};
use serde::{Deserialize, Serialize};
use std::sync::{
    OnceLock, RwLock,
    atomic::{AtomicU32, Ordering},
};

pub const TRANSPARENCY_STEPS: [u8; 4] = [0, 15, 30, 50];
pub const STEP_LABELS: [&str; 4] = ["Opaque", "Subtle", "Medium", "Strong"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Percent of the surface alpha removed. 0 is the default opaque window.
    pub transparency: u8,
    pub blur: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            transparency: 0,
            blur: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Capabilities {
    pub transparency: bool,
    pub blur: bool,
    pub backend: &'static str,
    pub reason: &'static str,
}

static SETTINGS: RwLock<Settings> = RwLock::new(Settings {
    transparency: 0,
    blur: false,
});
static SURFACE_ALPHA: AtomicU32 = AtomicU32::new(1000);
static CAPABILITIES: OnceLock<Capabilities> = OnceLock::new();
static REDUCED: OnceLock<bool> = OnceLock::new();
static LOADED: OnceLock<()> = OnceLock::new();

fn path() -> std::path::PathBuf {
    crate::native::data().join("window-effects.json")
}

pub fn load() {
    LOADED.get_or_init(|| {
        let settings = std::fs::read(path())
            .ok()
            .filter(|bytes| bytes.len() <= 4096)
            .and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok())
            .map(normalize)
            .unwrap_or_default();
        *SETTINGS.write().unwrap_or_else(|e| e.into_inner()) = settings;
        refresh_surface_alpha();
    });
}

fn normalize(mut value: Settings) -> Settings {
    value.transparency = TRANSPARENCY_STEPS
        .iter()
        .copied()
        .min_by_key(|step| step.abs_diff(value.transparency))
        .unwrap_or(0);
    value
}

pub fn settings() -> Settings {
    load();
    *SETTINGS.read().unwrap_or_else(|e| e.into_inner())
}

fn refresh_surface_alpha() {
    let settings = *SETTINGS.read().unwrap_or_else(|e| e.into_inner());
    let caps = capabilities();
    let reduced = reduced_transparency();
    let effective = if reduced || !caps.transparency {
        0
    } else {
        settings
            .transparency
            .max(if settings.blur && caps.blur { 15 } else { 0 })
    };
    SURFACE_ALPHA.store(
        ((1000u32).saturating_sub(effective as u32 * 10)).max(300),
        Ordering::Relaxed,
    );
}

/// Background colours only. Text and icon colours never pass through this.
pub fn surface(color: u32) -> Hsla {
    let mut color: Hsla = gpui::rgb(color).into();
    color.a *= SURFACE_ALPHA.load(Ordering::Relaxed) as f32 / 1000.0;
    color
}

fn startup_appearance(settings: Settings, caps: Capabilities) -> WindowBackgroundAppearance {
    if reduced_transparency() || !caps.transparency || (settings.transparency == 0 && !settings.blur) {
        WindowBackgroundAppearance::Opaque
    } else if settings.blur && caps.blur {
        WindowBackgroundAppearance::Blurred
    } else {
        WindowBackgroundAppearance::Transparent
    }
}

pub fn startup_background() -> WindowBackgroundAppearance {
    load();
    startup_appearance(settings(), capabilities())
}

pub fn apply(window: &mut gpui::Window) {
    load();
    refresh_surface_alpha();
    window.set_background_appearance(startup_appearance(settings(), capabilities()));
}

pub fn set_transparency(index: usize) -> Result<(), String> {
    load();
    let value = TRANSPARENCY_STEPS
        .get(index)
        .copied()
        .ok_or("Choose a supported transparency level.")?;
    let mut settings = settings();
    settings.transparency = value;
    // Opaque means opaque: blur has nothing to show through an opaque surface.
    if value == 0 {
        settings.blur = false;
    }
    persist(settings)
}

pub fn set_blur(on: bool) -> Result<(), String> {
    load();
    if on && !capabilities().blur {
        return Err("Compositor blur is not available on this desktop.".into());
    }
    let mut settings = settings();
    settings.blur = on;
    // Blur is a compositor effect behind translucent surfaces. Keep a small alpha floor so the
    // control has a visible, honest effect instead of pretending opaque content is blurred.
    if on && settings.transparency == 0 {
        settings.transparency = 15;
    }
    persist(settings)
}

fn persist(settings: Settings) -> Result<(), String> {
    let settings = normalize(settings);
    *SETTINGS.write().unwrap_or_else(|e| e.into_inner()) = settings;
    refresh_surface_alpha();
    let bytes = serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?;
    let path = path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&temporary, &path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn capabilities() -> Capabilities {
    *CAPABILITIES.get_or_init(detect)
}

#[cfg(target_os = "linux")]
fn detect() -> Capabilities {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    if wayland {
        return match wayland_kwin_blur() {
            Some(true) => Capabilities {
                transparency: true,
                blur: true,
                backend: "Wayland",
                reason: "The compositor advertises org_kde_kwin_blur_manager, which this GPUI build binds.",
            },
            Some(false) => Capabilities {
                transparency: true,
                blur: false,
                backend: "Wayland",
                reason: "The compositor does not advertise org_kde_kwin_blur_manager. Newer ext-background-effect blur is not bound by this GPUI build, so blur is hidden.",
            },
            None => Capabilities {
                transparency: true,
                blur: false,
                backend: "Wayland",
                reason: "The compositor's blur protocol could not be queried; blur is hidden rather than assumed.",
            },
        };
    }
    let has_display = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
    if !has_display {
        return Capabilities {
            transparency: false,
            blur: false,
            backend: "Linux",
            reason: "No Wayland or X11 display is available.",
        };
    }
    match x11_transparency() {
        Ok(true) => Capabilities {
            transparency: true,
            blur: false,
            backend: "X11",
            reason: "Transparency needs the current X11 compositor; blur is unavailable in this GPUI build.",
        },
        Ok(false) => Capabilities {
            transparency: false,
            blur: false,
            backend: "X11",
            reason: "The X11 desktop has no compositor or no 32-bit alpha visual.",
        },
        Err(_) => Capabilities {
            transparency: false,
            blur: false,
            backend: "X11",
            reason: "The X11 compositor could not be queried.",
        },
    }
}

#[cfg(target_os = "linux")]
fn x11_transparency() -> Result<bool, ()> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::ConnectionExt;
    let (connection, screen_index) = x11rb::connect(None).map_err(|_| ())?;
    let screen = connection.setup().roots.get(screen_index).ok_or(())?;
    let alpha_visual = screen.allowed_depths.iter().any(|depth| {
        depth.visuals.iter().any(|visual| {
            let color = visual.red_mask | visual.green_mask | visual.blue_mask;
            let mask = if depth.depth >= 32 {
                u32::MAX
            } else {
                (1u32 << depth.depth) - 1
            };
            (!color & mask) != 0
        })
    });
    let atom = connection
        .intern_atom(false, b"_NET_WM_CM_S0")
        .map_err(|_| ())?
        .reply()
        .map_err(|_| ())?
        .atom;
    let owner = connection
        .get_selection_owner(atom)
        .map_err(|_| ())?
        .reply()
        .map_err(|_| ())?
        .owner;
    Ok(alpha_visual && owner != x11rb::NONE)
}

#[cfg(not(target_os = "linux"))]
fn detect() -> Capabilities {
    if cfg!(target_os = "windows") {
        Capabilities {
            transparency: true,
            blur: true,
            backend: "Windows",
            reason: "DWM composition provides window alpha and blur.",
        }
    } else if cfg!(target_os = "macos") {
        Capabilities {
            transparency: true,
            blur: true,
            backend: "macOS",
            reason: "AppKit provides window alpha and the GPUI blur view.",
        }
    } else {
        Capabilities {
            transparency: false,
            blur: false,
            backend: "Other",
            reason: "This window backend does not expose transparency or blur.",
        }
    }
}

pub fn reduced_transparency() -> bool {
    *REDUCED.get_or_init(|| {
        #[cfg(target_os = "linux")]
        {
            let value = std::process::Command::new("gsettings")
                .args(["get", "org.gnome.desktop.a11y.interface", "reduce-transparency"])
                .output();
            return value.is_ok_and(|output| {
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout).trim() == "true"
            });
        }
        #[cfg(target_os = "macos")]
        {
            let value = std::process::Command::new("defaults")
                .args(["read", "com.apple.universalaccess", "reduceTransparency"])
                .output();
            return value.is_ok_and(|output| {
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout).trim() == "1"
            });
        }
        #[allow(unreachable_code)]
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps(transparency: bool, blur: bool) -> Capabilities {
        Capabilities { transparency, blur, backend: "test", reason: "test" }
    }

    #[test]
    fn the_default_window_is_opaque() {
        assert_eq!(Settings::default(), Settings { transparency: 0, blur: false });
        assert_eq!(
            startup_appearance(Settings::default(), caps(true, true)),
            WindowBackgroundAppearance::Opaque
        );
    }

    #[test]
    fn alpha_and_blur_are_separate_capabilities() {
        assert_eq!(
            startup_appearance(Settings { transparency: 15, blur: false }, caps(true, false)),
            WindowBackgroundAppearance::Transparent
        );
        assert_eq!(
            startup_appearance(Settings { transparency: 15, blur: true }, caps(true, false)),
            WindowBackgroundAppearance::Transparent
        );
        assert_eq!(
            startup_appearance(Settings { transparency: 15, blur: true }, caps(true, true)),
            WindowBackgroundAppearance::Blurred
        );
        assert_eq!(
            startup_appearance(Settings { transparency: 15, blur: true }, caps(false, true)),
            WindowBackgroundAppearance::Opaque
        );
    }

    #[test]
    fn unsupported_transparency_steps_normalize_to_the_nearest_offered_value() {
        assert_eq!(normalize(Settings { transparency: 22, blur: false }).transparency, 15);
        assert_eq!(normalize(Settings { transparency: 2, blur: false }).transparency, 0);
        assert_eq!(normalize(Settings { transparency: 99, blur: false }).transparency, 50);
    }
}

/// Query the actual Wayland registry for the one blur protocol this GPUI pin binds.
#[cfg(target_os = "linux")]
fn wayland_kwin_blur() -> Option<bool> {
    use wayland_client::{
        Connection, Dispatch, QueueHandle,
        globals::{GlobalListContents, registry_queue_init},
        protocol::wl_registry,
    };
    struct Probe;
    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Probe {
        fn event(
            _state: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }
    let connection = Connection::connect_to_env().ok()?;
    let (globals, _queue) = registry_queue_init::<Probe>(&connection).ok()?;
    Some(globals.contents().with_list(|list| {
        list.iter()
            .any(|global| global.interface == "org_kde_kwin_blur_manager")
    }))
}
