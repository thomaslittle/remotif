//! Desktop shell appearance (Settings › Appearance).
//!
//! The desktop's own shell tokens live here, not in the shared
//! `schema/ui-theme.properties`: the launcher's warm values stay exactly where
//! they are, so switching the desktop look never changes a TV, a scene, a
//! design document, artwork or a preview image. Only app chrome reads [`pal`].
//!
//! The user picks a [`Choice`]: **System** (the default) follows the desktop's
//! light/dark setting, **Light** and **Dark** pin Remotif's own pair, and the
//! custom dark palettes (Warm, Graphite, Midnight, Espresso) pin one look.
//! Bezel's appearance state owns light/dark resolution and the OS
//! notification; its palette builder calls [`resolve`] with the appearance it
//! settled on, and the result is cached for [`pal`] until the next install.
//! Desktop accent and contrast (XDG Settings portal, see
//! `system_appearance.rs`) are folded in by [`resolve`]: high contrast applies
//! to every choice, and the accent only tints focus rings while following
//! System, and only when it keeps 3:1 against every surface.
//!
//! The choice is persisted as `theme.json` in the app data folder.
use crate::native;
use bezel::theme::{AppExt as _, Appearance, appearance::AppearanceMode};
use gpui::*;
use std::path::PathBuf;
use std::sync::RwLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Shell colors for one preset. Every value is `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// Workspace canvas inset inside the chrome.
    pub canvas: u32,
    /// Window, titlebar, sidebar and caption fill.
    pub surface_0: u32,
    /// Raised: panels, cards, inspector.
    pub surface_1: u32,
    /// Surface: hover rows, inputs, chips.
    pub surface_2: u32,
    /// Secondary control fill.
    pub surface_3: u32,
    /// Hairline: 1px borders and dividers.
    pub border: u32,
    /// Subtle: strong borders, disabled fills.
    pub border_strong: u32,
    /// Primary ink.
    pub text_1: u32,
    /// Muted text: secondary text and labels.
    pub text_2: u32,
    /// Faint meta text and placeholders.
    pub text_3: u32,
    /// Amber tint: selected row and active navigation background.
    pub amber_tint: u32,
    /// Control pressed fill.
    pub pressed: u32,
    /// Letterbox behind the mirrored TV image.
    pub preview: u32,
    /// Keyboard focus ring. At least 3:1 against every surface above.
    pub focus: u32,
    /// Failure ink: at least 4.5:1 as text on every surface of its palette.
    pub danger: u32,
    /// Success ink ("Connected", "Saved"), at least 4.5:1 as text.
    pub success: u32,
    /// Needs-attention ink for text and icons (amber text fails on light).
    pub warning_text: u32,
}

/// One selectable shell look. `id` is the stable value stored in `theme.json`.
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub blurb: &'static str,
    pub palette: Palette,
}

/// The shell palette from the brief's control-room system, warmed on 2026-10-21.
/// Shared tokens (`SURFACE_0`, `TEXT_1`, `PREVIEW`, `PRESSED`) come from
/// `schema/ui-theme.properties`; the desktop-only browns are pinned here.
const WARM: Palette = Palette {
    canvas: 0x0e0b08,
    surface_0: crate::theme::SURFACE_0,
    surface_1: 0x1c1712,
    surface_2: 0x251e17,
    surface_3: 0x30271d,
    border: 0x3a2f24,
    border_strong: 0x4a3c2d,
    text_1: crate::theme::TEXT_1,
    text_2: 0xa8a093,
    text_3: 0xa39b8e,
    amber_tint: 0x2d2414,
    pressed: crate::theme::PRESSED,
    preview: crate::theme::PREVIEW,
    focus: crate::theme::ACCENT,
    danger: 0xff6b63,
    success: 0x3fb950,
    warning_text: 0xe8a31a,
};

/// Remotif light: warm paper coordinated with Warm. The workspace is darker
/// than the chrome (`surface_0`), and cards are near-white. `text_1`/`text_2`/`text_3` keep
/// at least 4.5:1 on every surface, tint and pressed fill (lowest: `text_3` on
/// `pressed`, 4.7:1); the focus ring is a deeper amber that keeps 3.9:1 or
/// more against every surface, where the brand amber would fall to 2:1.
const LIGHT: Palette = Palette {
    canvas: 0xddd7cd,
    surface_0: 0xe9e3d9,
    surface_1: 0xfbf9f5,
    surface_2: 0xf2ece3,
    surface_3: 0xe5ddd0,
    border: 0xd6ccbd,
    border_strong: 0xa89a86,
    text_1: 0x1f1a14,
    text_2: 0x544a3f,
    text_3: 0x615648,
    amber_tint: 0xf5e2bb,
    pressed: 0xdcd2c3,
    // The mirrored TV picture keeps a dark surround in both appearances.
    preview: 0x221d18,
    focus: 0x9a5f00,
    danger: 0xa81f14,
    success: 0x17632a,
    warning_text: 0x7a4a00,
};

/// The neutral grey shell that preceded the warm palette: shared surface greys
/// with the old warm-grey hairlines, kept as the documented previous look.
const GRAPHITE: Palette = Palette {
    canvas: 0x0e0e0d,
    surface_0: 0x141414,
    surface_1: 0x191816,
    surface_2: 0x1c1c1c,
    surface_3: 0x27231e,
    border: 0x39342c,
    border_strong: 0x514737,
    text_1: 0xf4f1ea,
    text_2: 0xa8a093,
    text_3: 0x928b7f,
    amber_tint: 0x2d2414,
    pressed: 0x302a23,
    preview: 0x100f0d,
    focus: crate::theme::ACCENT,
    danger: 0xff6b63,
    success: 0x3fb950,
    warning_text: 0xe8a31a,
};

/// Cool blue-grey ink for a dark room, carrying the same amber accent.
const MIDNIGHT: Palette = Palette {
    canvas: 0x0a0d12,
    surface_0: 0x0e1116,
    surface_1: 0x151a21,
    surface_2: 0x1d232c,
    surface_3: 0x262d38,
    border: 0x2f3846,
    border_strong: 0x3f4b5c,
    text_1: 0xeef2f8,
    text_2: 0xa4afbe,
    text_3: 0x8b96a5,
    amber_tint: 0x2a2314,
    pressed: 0x2b333f,
    preview: 0x080a0e,
    focus: crate::theme::ACCENT,
    danger: 0xff6b63,
    success: 0x3fb950,
    warning_text: 0xe8a31a,
};

/// A deeper, richer brown than Warm, for a warmer room.
const ESPRESSO: Palette = Palette {
    canvas: 0x0c0906,
    surface_0: 0x100c09,
    surface_1: 0x191310,
    surface_2: 0x231a14,
    surface_3: 0x2e231a,
    border: 0x3b2e22,
    border_strong: 0x4f3e2c,
    text_1: 0xf5f0e8,
    text_2: 0xab9f8d,
    text_3: 0x978c7c,
    amber_tint: 0x2f2312,
    pressed: 0x2e2620,
    preview: 0x0a0705,
    focus: crate::theme::ACCENT,
    danger: 0xff6b63,
    success: 0x3fb950,
    warning_text: 0xe8a31a,
};

/// The custom (dark) palettes, in the order Settings shows them.
pub static PRESETS: [Preset; 4] = [
    Preset {
        id: "warm",
        name: "Warm",
        blurb: "The warm brown shell. Same as Remotif dark.",
        palette: WARM,
    },
    Preset {
        id: "graphite",
        name: "Graphite",
        blurb: "The original neutral grey shell: quieter, cooler chrome.",
        palette: GRAPHITE,
    },
    Preset {
        id: "midnight",
        name: "Midnight",
        blurb: "Deep blue-grey ink with the same amber accent.",
        palette: MIDNIGHT,
    },
    Preset {
        id: "espresso",
        name: "Espresso",
        blurb: "A darker, richer brown than Warm.",
        palette: ESPRESSO,
    },
];

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Follow the desktop's light/dark setting (the default).
    System,
    /// Remotif light, whatever the desktop says.
    Light,
    /// Remotif dark (the Warm palette), whatever the desktop says.
    Dark,
    /// One custom dark palette from [`PRESETS`].
    Custom(usize),
}

/// The three segments above the custom palettes.
pub const MODES: [Choice; 3] = [Choice::System, Choice::Light, Choice::Dark];

impl Choice {
    /// Stable action index: 0 System, 1 Light, 2 Dark, then 3 + custom index.
    /// `SetShellTheme { index }` and the capture harness's `theme-<id>` use it.
    pub fn index(self) -> usize {
        match self {
            Self::System => 0,
            Self::Light => 1,
            Self::Dark => 2,
            Self::Custom(i) => 3 + i.min(PRESETS.len() - 1),
        }
    }
    pub fn from_index(index: usize) -> Self {
        match index {
            0 => Self::System,
            1 => Self::Light,
            2 => Self::Dark,
            n => Self::Custom((n - 3).min(PRESETS.len() - 1)),
        }
    }
    /// The id stored in `theme.json` and accepted by `REMOTIF_THEME`.
    pub fn id(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Custom(i) => preset(i).id,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::Custom(i) => preset(i).name,
        }
    }
    /// What Bezel resolves light/dark from. Custom palettes are all dark.
    pub fn bezel_mode(self) -> AppearanceMode {
        match self {
            Self::System => AppearanceMode::System,
            Self::Light => AppearanceMode::Light,
            Self::Dark | Self::Custom(_) => AppearanceMode::Dark,
        }
    }
}

/// Every id [`index_of`] accepts, in action-index order.
pub fn ids() -> impl Iterator<Item = &'static str> {
    ["system", "light", "dark"]
        .into_iter()
        .chain(PRESETS.iter().map(|p| p.id))
}

/// What the desktop reported through the XDG Settings portal (Linux).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Portal {
    /// Not asked yet (startup) or not a portal platform.
    Pending,
    /// No portal, or it has no `org.freedesktop.appearance` namespace.
    Unavailable,
    /// The portal answered.
    Available,
}

/// Desktop color settings beyond light/dark, read-only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Desktop {
    pub portal: Portal,
    /// `color-scheme` 0: the desktop has no light/dark preference.
    pub no_preference: bool,
    /// `accent-color`, when set (`0xRRGGBB`).
    pub accent: Option<u32>,
    /// `contrast` 1: the user asked for higher contrast.
    pub high_contrast: bool,
}

const UNKNOWN_DESKTOP: Desktop = Desktop {
    portal: if cfg!(target_os = "linux") {
        Portal::Pending
    } else {
        Portal::Unavailable
    },
    no_preference: false,
    accent: None,
    high_contrast: false,
};

static CHOICE: AtomicUsize = AtomicUsize::new(0);
static DESKTOP: RwLock<Desktop> = RwLock::new(UNKNOWN_DESKTOP);
/// The palette last resolved for the installed appearance, read by [`pal`].
static RESOLVED: RwLock<(Palette, Appearance, bool)> = RwLock::new((WARM, Appearance::Dark, false));
/// Whether the last resolved palette came from COSMIC's theme files.
static FROM_COSMIC: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn choice() -> Choice {
    Choice::from_index(CHOICE.load(Ordering::Relaxed))
}

/// Make a choice active. Returns whether that changed anything.
pub fn set_choice(choice: Choice) -> bool {
    let index = choice.index();
    CHOICE.swap(index, Ordering::Relaxed) != index
}

/// Action-index form of [`set_choice`].
pub fn set_active(index: usize) -> bool {
    set_choice(Choice::from_index(index))
}

pub fn desktop() -> Desktop {
    *DESKTOP.read().unwrap_or_else(|e| e.into_inner())
}

/// Record what the portal said. Returns whether it changed.
pub fn set_desktop(desktop: Desktop) -> bool {
    let mut slot = DESKTOP.write().unwrap_or_else(|e| e.into_inner());
    let changed = *slot != desktop;
    *slot = desktop;
    changed
}

/// The palette every shell element paints from.
pub fn pal() -> Palette {
    RESOLVED.read().unwrap_or_else(|e| e.into_inner()).0
}

/// Whether the shell is currently painting a light palette.
pub fn is_light() -> bool {
    RESOLVED.read().unwrap_or_else(|e| e.into_inner()).1.is_light()
}

/// Whether the focus ring is currently the desktop accent.
pub fn uses_desktop_accent() -> bool {
    RESOLVED.read().unwrap_or_else(|e| e.into_inner()).2
}

pub fn preset(index: usize) -> &'static Preset {
    &PRESETS[index.min(PRESETS.len() - 1)]
}

/// The action index for `id` (`system`, `light`, `dark` or a custom palette).
pub fn index_of(id: &str) -> Option<usize> {
    let id = id.trim();
    ids().position(|known| known.eq_ignore_ascii_case(id))
}

/// Build the palette for `appearance` (what Bezel resolved from the choice and
/// the desktop) and cache it for [`pal`]. Called by the Bezel palette builder.
pub fn resolve(appearance: Appearance) -> Palette {
    let choice = choice();
    let desktop = desktop();
    let cosmic = (choice == Choice::System)
        .then(|| crate::system_appearance::cosmic(appearance.is_light()))
        .flatten();
    let mut palette = match choice {
        Choice::Custom(i) => preset(i).palette,
        _ if appearance.is_light() => LIGHT,
        _ => WARM,
    };
    let mut accented = false;
    if let Some(colors) = cosmic {
        palette = cosmic_palette(&colors, appearance.is_light());
        accented = colors.accent.is_some_and(|a| a == palette.focus);
    } else if choice == Choice::System {
        if let Some(focus) = desktop.accent.and_then(|accent| legible_accent(accent, &palette)) {
            palette.focus = focus;
            accented = true;
        }
    }
    FROM_COSMIC.store(cosmic.is_some(), Ordering::Relaxed);
    if desktop.high_contrast {
        palette = high_contrast(palette);
    }
    let appearance = if matches!(choice, Choice::Custom(_)) {
        Appearance::Dark
    } else {
        appearance
    };
    *RESOLVED.write().unwrap_or_else(|e| e.into_inner()) = (palette, appearance, accented);
    palette
}

/// Move `ink` toward `end` in small steps until it keeps `minimum` against
/// every surface. Returns the ink unchanged when it already does.
fn ensure(ink: u32, end: u32, surfaces: &[u32], minimum: f32) -> u32 {
    (0..=20)
        .map(|step| mix(ink, end, step as f32 * 0.05))
        .find(|candidate| surfaces.iter().all(|&s| contrast(*candidate, s) >= minimum))
        .unwrap_or(end)
}

/// Remotif's shell roles from COSMIC's theme: the window, container levels,
/// divider, text and status colors are the desktop's own. Text roles are held
/// to 4.5:1 on every surface and the focus ring to 3:1, moving a color toward
/// white (dark) or black (light) only as far as that needs. The mirrored TV
/// letterbox keeps Remotif's dark surround, and the amber primary stays amber.
fn cosmic_palette(c: &crate::system_appearance::CosmicColors, light: bool) -> Palette {
    let brand = if light { LIGHT } else { WARM };
    let toward = if light { 0x000000 } else { 0xffffff };
    let accent = c.accent.unwrap_or(c.component_on);
    let surface_0 = c.window;
    // Keep the workspace below the surrounding desktop chrome in both modes.
    let canvas = mix(c.window, 0x000000, if light { 0.08 } else { 0.35 });
    let surface_1 = if light { c.secondary } else { c.primary };
    let surface_2 = if light { c.secondary_component } else { c.secondary };
    let surface_3 = if light { c.primary_component } else { c.secondary_component };
    let pressed = if light { mix(surface_3, c.window_on, 0.1) } else { c.primary_hover };
    let amber_tint = mix(surface_1, accent, if light { 0.22 } else { 0.18 });
    let border = c.divider;
    let border_strong = mix(c.divider, c.component_on, 0.35);
    let all = [canvas, surface_0, surface_1, surface_2, surface_3, amber_tint, pressed];
    let text_1 = ensure(c.window_on, toward, &all, 4.5);
    let text_2 = ensure(c.component_on, text_1, &all, 4.5);
    let text_3 = ensure(mix(text_2, surface_1, 0.2), text_2, &all, 4.5);
    let status = |own: Option<u32>, fallback: u32| ensure(own.unwrap_or(fallback), toward, &all, 4.5);
    let mut palette = Palette {
        canvas,
        surface_0,
        surface_1,
        surface_2,
        surface_3,
        border,
        border_strong,
        text_1,
        text_2,
        text_3,
        amber_tint,
        pressed,
        preview: brand.preview,
        focus: brand.focus,
        danger: status(c.danger, brand.danger),
        success: status(c.success, brand.success),
        warning_text: status(c.warning, brand.warning_text),
    };
    if let Some(focus) = legible_accent(accent, &palette) {
        palette.focus = focus;
    } else {
        palette.focus = ensure(accent, toward, &surfaces(&palette), 3.0);
    }
    if text_1 != c.window_on || text_2 != c.component_on {
        eprintln!(
            "COSMIC palette contrast: text_1 #{:06x}->#{:06x}, text_2 #{:06x}->#{:06x}, text_3 #{text_3:06x}",
            c.window_on, text_1, c.component_on, text_2
        );
    }
    palette
}

/// Higher contrast: secondary inks move halfway to primary ink, hairlines take
/// the strong border, and strong borders move a third of the way to muted ink.
fn high_contrast(mut p: Palette) -> Palette {
    p.text_2 = mix(p.text_2, p.text_1, 0.5);
    p.text_3 = mix(p.text_3, p.text_1, 0.4);
    p.border = p.border_strong;
    p.border_strong = mix(p.border_strong, p.text_2, 0.35);
    p
}

/// Surfaces a focus ring can sit on.
fn surfaces(p: &Palette) -> [u32; 6] {
    [p.canvas, p.surface_0, p.surface_1, p.surface_2, p.surface_3, p.amber_tint]
}

/// The desktop accent as a focus color, moved toward primary ink in small steps
/// until it keeps 3:1 (WCAG non-text) against every surface. `None` keeps the
/// brand ring: a hue too close to the surfaces would only be a guess.
fn legible_accent(accent: u32, p: &Palette) -> Option<u32> {
    (0..=10)
        .map(|step| mix(accent, p.text_1, step as f32 * 0.06))
        .find(|candidate| surfaces(p).iter().all(|&s| contrast(*candidate, s) >= 3.0))
}

fn channels(c: u32) -> [f32; 3] {
    [(c >> 16) & 255, (c >> 8) & 255, c & 255].map(|v| v as f32 / 255.)
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let (a, b) = (channels(a), channels(b));
    let c = |i: usize| ((a[i] + (b[i] - a[i]) * t) * 255.).round().clamp(0., 255.) as u32;
    (c(0) << 16) | (c(1) << 8) | c(2)
}

fn luminance(c: u32) -> f32 {
    let f = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = channels(c);
    0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
}

/// WCAG 2 contrast ratio.
pub fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// One honest line for Settings: what the shell is following right now.
pub fn status() -> String {
    let desktop = desktop();
    let shade = if is_light() { "light" } else { "dark" };
    let mut line = match choice() {
        Choice::System => match desktop.portal {
            _ if !cfg!(target_os = "linux") => format!("Following your system: {shade}"),
            _ if FROM_COSMIC.load(Ordering::Relaxed) => {
                format!("Following COSMIC: {shade} (your desktop colors)")
            }
            Portal::Available if desktop.no_preference => {
                format!("Your desktop has no light/dark preference; using Remotif {shade}")
            }
            Portal::Available => format!("Following your desktop: {shade} (Remotif colors)"),
            Portal::Pending => format!("Reading your desktop appearance; showing {shade}"),
            Portal::Unavailable => {
                format!("Desktop colors aren't available; using Remotif {shade}")
            }
        },
        Choice::Light | Choice::Dark => {
            format!("Manual: Remotif {shade}. System follows your desktop")
        }
        Choice::Custom(i) => format!("Manual: {} (dark). System follows your desktop", preset(i).name),
    };
    if uses_desktop_accent() {
        line.push_str(" · focus uses your accent color");
    }
    if desktop.high_contrast {
        line.push_str(" · high contrast");
    }
    line
}

/// Where the choice is stored, next to the rest of the app's data.
pub fn path() -> PathBuf {
    native::data().join("theme.json")
}

/// Persist the choice. `preset` stays a custom palette id (Warm for System,
/// Light and Dark) so a build that predates `mode` still opens dark and warm.
/// Failures are silent: the look is already applied, and a read-only data
/// folder must not break the app.
pub fn save() {
    let choice = choice();
    let (mode, preset_id) = match choice {
        Choice::Custom(i) => ("custom", preset(i).id),
        other => (other.id(), PRESETS[0].id),
    };
    let value = serde_json::json!({
        "version": 2,
        "mode": mode,
        "preset": preset_id,
        "name": choice.label(),
        "font": crate::system_font::choice().id(),
    });
    let Ok(bytes) = serde_json::to_vec_pretty(&value) else {
        return;
    };
    let _ = native::durable_write(&path(), &bytes);
}

/// Read a stored `theme.json`. `mode` (version 2) wins; a file with only a
/// `preset` (version 1) was an explicit palette choice and stays one. Anything
/// unreadable is `None`, which means System.
pub fn parse(text: &str) -> Option<Choice> {
    let value = serde_json::from_str::<serde_json::Value>(text).ok()?;
    let preset_id = value.get("preset").and_then(|v| v.as_str());
    match value.get("mode").and_then(|v| v.as_str()) {
        Some("system") => Some(Choice::System),
        Some("light") => Some(Choice::Light),
        Some("dark") => Some(Choice::Dark),
        Some("custom") | None => {
            let id = preset_id?;
            PRESETS
                .iter()
                .position(|p| p.id.eq_ignore_ascii_case(id.trim()))
                .map(Choice::Custom)
        }
        Some(_) => None,
    }
}

/// Load the persisted choice at launch. `REMOTIF_THEME` wins, which is how the
/// capture harness renders one look at a time. No file means System.
pub fn load() {
    // Tests must not depend on the developer's own saved theme.
    if cfg!(test) {
        return;
    }
    // COSMIC's theme files, read before the first frame (watched later).
    crate::system_appearance::load_cosmic();
    if let Ok(requested) = std::env::var("REMOTIF_THEME") {
        if let Some(index) = index_of(&requested) {
            set_active(index);
            if let Some(text) = std::fs::read_to_string(path()).ok() {
                crate::system_font::load_from(&text);
            }
            return;
        }
    }
    let stored = std::fs::read_to_string(path()).ok();
    if let Some(text) = &stored {
        crate::system_font::load_from(text);
    }
    set_choice(stored.as_deref().and_then(parse).unwrap_or(Choice::System));
}

/// Apply the active choice now. Bezel re-resolves light/dark (re-reading the
/// desktop when returning to System); the reinstall then rebuilds the shell
/// palette and every framework widget, and repaints all windows.
pub fn apply(cx: &mut App) {
    // Framework widgets (inputs, menus) read their own font setting.
    let family = crate::system_font::resolved();
    gpui_component::Theme::update(cx, |theme| theme.font_family = family);
    cx.set_appearance_mode(choice().bezel_mode());
    bezel::theme::Theme::install(bezel::theme::Theme::of(cx).appearance, cx);
}

/// Back to the default (System), and persist that.
pub fn reset() {
    set_choice(Choice::System);
    save();
}

#[cfg(test)]
mod tests {
    use super::{Choice, LIGHT, PRESETS, WARM, contrast, index_of, legible_accent, parse, surfaces};

    #[test]
    fn workspace_canvas_is_darker_than_its_chrome() {
        for p in std::iter::once(LIGHT).chain(PRESETS.iter().map(|preset| preset.palette)) {
            assert!(super::luminance(p.canvas) < super::luminance(p.surface_0), "canvas #{:06x} chrome #{:06x}", p.canvas, p.surface_0);
        }
    }

    #[test]
    fn light_text_meets_aa_on_every_surface() {
        let p = LIGHT;
        for ink in [p.text_1, p.text_2, p.text_3] {
            for surface in [p.canvas, p.surface_0, p.surface_1, p.surface_2, p.surface_3, p.amber_tint, p.pressed] {
                assert!(contrast(ink, surface) >= 4.5, "{ink:06x} on {surface:06x}");
            }
        }
        for surface in surfaces(&p) {
            assert!(contrast(p.focus, surface) >= 3.0);
        }
    }

    #[test]
    fn status_inks_meet_aa_on_every_palette() {
        for p in std::iter::once(LIGHT).chain(PRESETS.iter().map(|preset| preset.palette)) {
            for ink in [p.danger, p.success, p.warning_text] {
                for surface in [p.canvas, p.surface_0, p.surface_1, p.surface_2, p.surface_3, p.amber_tint, p.pressed] {
                    assert!(contrast(ink, surface) >= 4.5, "{ink:06x} on {surface:06x}");
                }
            }
        }
    }

    #[test]
    fn cosmic_palettes_keep_text_contrast() {
        use crate::system_appearance::CosmicColors;
        // This desktop's COSMIC Dark and Light themes.
        let dark = CosmicColors {
            window: 0x1b1b1b, window_on: 0xe7e7e7, divider: 0x444444, primary: 0x272727,
            primary_component: 0x363636, primary_hover: 0x4a4a4a, secondary: 0x343434,
            secondary_component: 0x3b3b3b, component_on: 0xd0d0d0, accent: Some(0xcabab4),
            danger: Some(0xfda1a0), success: Some(0x92cf9c), warning: Some(0xf7e062),
        };
        let light = CosmicColors {
            window: 0xd7d7d7, window_on: 0x121212, divider: 0xb0b0b0, primary: 0xebebeb,
            primary_component: 0xdadada, primary_hover: 0xdedede, secondary: 0xfcfcfc,
            secondary_component: 0xf5f5f5, component_on: 0x272727, accent: Some(0x00525a),
            danger: Some(0x78292e), success: Some(0x185529), warning: Some(0x534800),
        };
        for (colors, is_light) in [(dark, false), (light, true)] {
            let p = super::cosmic_palette(&colors, is_light);
            assert!(super::luminance(p.canvas) < super::luminance(p.surface_0));
            for ink in [p.text_1, p.text_2, p.text_3, p.danger, p.success, p.warning_text] {
                for surface in [p.canvas, p.surface_0, p.surface_1, p.surface_2, p.surface_3, p.amber_tint, p.pressed] {
                    assert!(contrast(ink, surface) >= 4.5, "light={is_light} {ink:06x} on {surface:06x}");
                }
            }
            for surface in surfaces(&p) {
                assert!(contrast(p.focus, surface) >= 3.0, "light={is_light} focus on {surface:06x}");
            }
        }
    }

    #[test]
    fn stored_files_keep_their_meaning() {
        assert_eq!(parse(r#"{"preset":"midnight","name":"Midnight"}"#), Some(Choice::Custom(2)));
        assert_eq!(parse(r#"{"preset":"warm"}"#), Some(Choice::Custom(0)));
        assert_eq!(parse(r#"{"version":2,"mode":"light","preset":"warm"}"#), Some(Choice::Light));
        assert_eq!(parse(r#"{"version":2,"mode":"system","preset":"warm"}"#), Some(Choice::System));
        assert_eq!(parse("{}"), None);
        for index in 0..3 + PRESETS.len() {
            assert_eq!(Choice::from_index(index).index(), index);
            assert_eq!(index_of(Choice::from_index(index).id()), Some(index));
        }
    }

    #[test]
    fn pale_accent_is_darkened_or_refused_on_light() {
        // COSMIC's default accent on this desktop: a pale rose grey.
        let accent = 0xcabab4;
        if let Some(focus) = legible_accent(accent, &LIGHT) {
            assert!(surfaces(&LIGHT).iter().all(|&s| contrast(focus, s) >= 3.0));
        }
        assert_eq!(legible_accent(accent, &WARM), Some(accent));
    }
}
