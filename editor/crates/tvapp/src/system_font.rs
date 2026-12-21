//! Interface font: System (default), the bundled Outfit, or an installed family.
//!
//! Scope is app chrome only. TV designs, scenes, templates, previews and the
//! designer canvas keep their own document fonts and never read this module.
//!
//! "System" is the desktop's interface font. On Linux the candidates are, in
//! order: COSMIC's `CosmicTk/v1/interface_font` (RON), the Settings portal's
//! `org.gnome.desktop.interface font-name`, then fontconfig's `system-ui` and
//! `sans-serif` aliases. Windows tries Segoe UI Variable Text then Segoe UI.
//! A candidate is used only when GPUI's text system can load that family; the
//! last resort is the bundled Outfit. A stored family that is no longer
//! installed falls back to System without changing the stored choice.
//!
//! Persistence: the `font` key of `theme.json` (see `shell_theme::save`).
//! Absent or `"system"` is System; `"Outfit"` is the bundled font; any other
//! string is an installed family name. Older builds ignore the key.
use gpui::{Action, App, SharedString};
use std::sync::{OnceLock, RwLock};

pub const SYSTEM_ID: &str = "system";
const BUNDLED: &str = crate::theme::FONT;

/// Change the interface font. Empty is System, `Outfit` is the bundled font,
/// anything else an installed family.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct SetInterfaceFont {
    pub family: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontChoice {
    System,
    Bundled,
    Family(String),
}

impl FontChoice {
    pub fn from_id(id: &str) -> Self {
        let id = id.trim();
        if id.is_empty() || id.eq_ignore_ascii_case(SYSTEM_ID) {
            Self::System
        } else if id.eq_ignore_ascii_case(BUNDLED) {
            Self::Bundled
        } else {
            Self::Family(id.to_owned())
        }
    }
    pub fn id(&self) -> String {
        match self {
            Self::System => SYSTEM_ID.into(),
            Self::Bundled => BUNDLED.into(),
            Self::Family(family) => family.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemFont {
    pub family: String,
    /// Where the family came from, for Settings and the log.
    pub source: &'static str,
}

static CHOICE: RwLock<FontChoice> = RwLock::new(FontChoice::System);
static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
static SYSTEM: RwLock<Option<SystemFont>> = RwLock::new(None);
static RESOLVED: RwLock<Option<SharedString>> = RwLock::new(None);

pub fn choice() -> FontChoice {
    CHOICE.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Read the stored choice out of a `theme.json` document (no key: System).
pub fn load_from(text: &str) {
    let choice = serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| v.get("font").and_then(|f| f.as_str()).map(FontChoice::from_id))
        .unwrap_or(FontChoice::System);
    *CHOICE.write().unwrap_or_else(|e| e.into_inner()) = choice;
}

/// Set the choice; true when it changed. Recomputes the resolved family.
pub fn set_choice(choice: FontChoice) -> bool {
    let changed = {
        let mut slot = CHOICE.write().unwrap_or_else(|e| e.into_inner());
        let changed = *slot != choice;
        *slot = choice;
        changed
    };
    recompute();
    changed
}

/// Every family GPUI can load, once the text system has been read.
pub fn init(cx: &App) {
    FAMILIES.get_or_init(|| {
        let mut names = cx.text_system().all_font_names();
        names.sort_by_key(|name| name.to_lowercase());
        names.dedup();
        names
    });
    refresh_system();
}

fn families() -> &'static [String] {
    FAMILIES.get().map_or(&[], Vec::as_slice)
}

fn available(family: &str) -> Option<&'static str> {
    families().iter().find(|name| name.eq_ignore_ascii_case(family)).map(String::as_str)
}

/// Installed text families for the picker (symbol and icon fonts removed).
pub fn installed() -> Vec<&'static str> {
    const SKIP: [&str; 9] =
        ["emoji", "symbol", "dingbat", "icons", "math", "awesome", "webdings", "wingdings", "marlett"];
    families()
        .iter()
        .filter(|name| !name.starts_with('.') && !name.is_empty())
        .filter(|name| !SKIP.iter().any(|skip| name.to_lowercase().contains(skip)))
        .map(String::as_str)
        .collect()
}

/// The resolved System family.
pub fn system() -> SystemFont {
    SYSTEM
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or(SystemFont { family: BUNDLED.into(), source: "bundled-fallback" })
}

/// Re-read the desktop's interface font. True when the System family changed.
pub fn refresh_system() -> bool {
    let found = candidates()
        .into_iter()
        .find_map(|(candidate, source)| {
            family_spellings(&candidate)
                .into_iter()
                .find_map(|spelling| available(&spelling))
                .map(|family| SystemFont { family: family.to_owned(), source })
        })
        .unwrap_or(SystemFont { family: BUNDLED.into(), source: "bundled-fallback" });
    let changed = {
        let mut slot = SYSTEM.write().unwrap_or_else(|e| e.into_inner());
        let changed = slot.as_ref() != Some(&found);
        if changed {
            eprintln!("Interface font System = {} ({})", found.family, found.source);
        }
        *slot = Some(found);
        changed
    };
    recompute();
    changed
}

fn recompute() {
    let family: SharedString = match choice() {
        FontChoice::System => system().family.into(),
        FontChoice::Bundled => BUNDLED.into(),
        FontChoice::Family(family) => match available(&family) {
            Some(found) => found.to_owned().into(),
            None => system().family.into(),
        },
    };
    *RESOLVED.write().unwrap_or_else(|e| e.into_inner()) = Some(family);
}

/// The family app chrome text uses right now.
pub fn resolved() -> SharedString {
    if let Some(family) = RESOLVED.read().unwrap_or_else(|e| e.into_inner()).clone() {
        return family;
    }
    BUNDLED.into()
}

/// Whether a stored family is currently installed (false: showing System).
pub fn honoured() -> bool {
    match choice() {
        FontChoice::Family(family) => available(&family).is_some(),
        _ => true,
    }
}

/// A Pango-style description ("Adwaita Sans Semibold 11") names the family
/// followed by style words and a size; try the longest prefix first.
fn family_spellings(description: &str) -> Vec<String> {
    let words: Vec<&str> =
        description.split_whitespace().filter(|word| word.parse::<f32>().is_err()).collect();
    (1..=words.len()).rev().map(|len| words[..len].join(" ")).collect()
}

#[cfg(target_os = "linux")]
fn candidates() -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    if let Some(family) = crate::system_appearance::cosmic_interface_font() {
        out.push((family, "COSMIC interface font"));
    }
    if let Some(family) = portal_font_name() {
        out.push((family, "desktop font setting"));
    }
    for (alias, source) in [("system-ui", "fontconfig system-ui"), ("sans-serif", "fontconfig sans-serif")] {
        if let Some(family) = run_helper("fc-match", &["-f", "%{family[0]}", alias]) {
            out.push((family, source));
        }
    }
    out
}

#[cfg(target_os = "windows")]
fn candidates() -> Vec<(String, &'static str)> {
    vec![
        ("Segoe UI Variable Text".to_owned(), "Windows Segoe UI Variable"),
        ("Segoe UI".to_owned(), "Windows Segoe UI"),
    ]
}

#[cfg(target_os = "macos")]
fn candidates() -> Vec<(String, &'static str)> {
    vec![(".SystemUIFont".to_owned(), "macOS system font")]
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn candidates() -> Vec<(String, &'static str)> {
    Vec::new()
}

/// The Settings portal's `org.gnome.desktop.interface font-name` (read-only).
#[cfg(target_os = "linux")]
fn portal_font_name() -> Option<String> {
    let reply = run_helper(
        "gdbus",
        &[
            "call", "--session", "--dest", "org.freedesktop.portal.Desktop",
            "--object-path", "/org/freedesktop/portal/desktop",
            "--method", "org.freedesktop.portal.Settings.ReadOne",
            "org.gnome.desktop.interface", "font-name",
        ],
    )?;
    // `(<'Adwaita Sans 11'>,)`
    let start = reply.find('\'')? + 1;
    let end = start + reply[start..].find('\'')?;
    Some(reply[start..end].to_owned()).filter(|name| !name.is_empty())
}

/// A short helper command with a hard deadline; any failure is `None`.
#[cfg(target_os = "linux")]
fn run_helper(program: &str, args: &[&str]) -> Option<String> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_millis(400);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) | Err(_) => return None,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    Some(out.trim().to_owned()).filter(|out| !out.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_ids_keep_their_meaning() {
        assert_eq!(FontChoice::from_id(""), FontChoice::System);
        assert_eq!(FontChoice::from_id("System"), FontChoice::System);
        assert_eq!(FontChoice::from_id("outfit"), FontChoice::Bundled);
        assert_eq!(FontChoice::from_id("Open Sans"), FontChoice::Family("Open Sans".into()));
        assert_eq!(family_spellings("Adwaita Sans Semibold 11")[0], "Adwaita Sans Semibold");
    }
}
