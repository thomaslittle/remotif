//! Desktop accent and contrast for the shell, read-only.
//!
//! GPUI already forwards the XDG Settings portal's `color-scheme` to every
//! window (`gpui_linux/src/linux/xdg_desktop_portal.rs`), and Bezel's
//! `appearance::observe_window` turns that into a light/dark switch. GPUI does
//! not read the same namespace's `accent-color` or `contrast`, so this module
//! subscribes to `org.freedesktop.appearance` through `ashpd` (the portal
//! client GPUI itself uses, same version and features) and feeds
//! [`crate::shell_theme::set_desktop`]. It also records whether the portal
//! answered at all, which is what Settings reports.
//!
//! Event-driven only: one initial read, then `SettingChanged` signals. Nothing
//! polls, nothing writes desktop settings, and no other platform is touched.
use gpui::App;

/// Start listening once per process. No-op off Linux, where GPUI reports the
/// system appearance natively and accent/contrast are not exposed.
pub fn watch(cx: &mut App) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        linux::watch(cx);
        cosmic::watch(cx);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = cx;
}

/// The colors COSMIC's theme config names for one mode. Chrome only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CosmicColors {
    /// `background.base`: the window.
    pub window: u32,
    /// `background.on`.
    pub window_on: u32,
    /// `background.divider`.
    pub divider: u32,
    /// `primary.base`: the first container level.
    pub primary: u32,
    /// `primary.component.base` and `.hover`.
    pub primary_component: u32,
    pub primary_hover: u32,
    /// `secondary.base`: the second container level.
    pub secondary: u32,
    /// `secondary.component.base`.
    pub secondary_component: u32,
    /// `secondary.component.on`: text on controls.
    pub component_on: u32,
    pub accent: Option<u32>,
    pub danger: Option<u32>,
    pub success: Option<u32>,
    pub warning: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CosmicTheme {
    dark: Option<CosmicColors>,
    light: Option<CosmicColors>,
    /// `CosmicTheme.Mode is_dark`, for the log only: light/dark itself comes
    /// from the portal, so the two never disagree about which file to use.
    is_dark: Option<bool>,
}

static COSMIC: std::sync::RwLock<CosmicTheme> =
    std::sync::RwLock::new(CosmicTheme { dark: None, light: None, is_dark: None });

/// COSMIC's colors for `light`, only when the theme files exist and parse.
pub fn cosmic(light: bool) -> Option<CosmicColors> {
    let theme = *COSMIC.read().unwrap_or_else(|e| e.into_inner());
    if light { theme.light } else { theme.dark }
}

/// Read COSMIC's theme once, before the first frame. Set
/// `REMOTIF_NO_COSMIC=1` to ignore it (deterministic captures).
pub fn load_cosmic() {
    reload_cosmic();
}

/// Re-read theme and interface font. True when either changed.
fn reload_cosmic() -> bool {
    #[cfg(target_os = "linux")]
    {
        let read = cosmic::read();
        let mut slot = COSMIC.write().unwrap_or_else(|e| e.into_inner());
        let changed = *slot != read;
        if changed {
            eprintln!(
                "COSMIC theme: dark={} light={} is_dark={:?}",
                read.dark.map_or("-".into(), |c| format!("bg#{:06x}/on#{:06x}", c.window, c.window_on)),
                read.light.map_or("-".into(), |c| format!("bg#{:06x}/on#{:06x}", c.window, c.window_on)),
                read.is_dark
            );
        }
        *slot = read;
        changed
    }
    #[cfg(not(target_os = "linux"))]
    false
}

/// COSMIC's `interface_font` family (`CosmicTk/v1/interface_font`, RON).
pub fn cosmic_interface_font() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        let text = cosmic::file("com.system76.CosmicTk/v1/interface_font")?;
        match cosmic::ron::parse(&text)?.get("family")? {
            cosmic::ron::Node::Text(family) if !family.is_empty() => Some(family.clone()),
            _ => None,
        }
    }
    #[cfg(not(target_os = "linux"))]
    None
}

#[cfg(target_os = "linux")]
mod linux {
    use crate::shell_theme::{self, Desktop, Portal};
    use ashpd::desktop::settings::{ColorScheme, Contrast, Settings};
    use futures::StreamExt as _;
    use gpui::{App, AsyncApp};

    enum Change {
        Scheme(ColorScheme),
        Accent(Option<u32>),
        Contrast(Contrast),
    }

    /// The portal's accent is sRGB 0..1 per channel; out of range means unset.
    fn accent(color: ashpd::desktop::Color) -> Option<u32> {
        let channel = |v: f64| (0.0..=1.0).contains(&v).then(|| (v * 255.).round() as u32);
        Some((channel(color.red())? << 16) | (channel(color.green())? << 8) | channel(color.blue())?)
    }

    fn publish(desktop: Desktop, cx: &mut AsyncApp) {
        cx.update(|cx| {
            if shell_theme::set_desktop(desktop) {
                shell_theme::apply(cx);
            }
        });
    }

    pub fn watch(cx: &mut App) {
        cx.spawn(async move |cx: &mut AsyncApp| {
            if listen(cx).await.is_err() {
                let mut desktop = shell_theme::desktop();
                desktop.portal = Portal::Unavailable;
                publish(desktop, cx);
            }
        })
        .detach();
    }

    async fn listen(cx: &mut AsyncApp) -> ashpd::Result<()> {
        let settings = Settings::new().await?;
        // A portal without the appearance namespace answers every key with
        // NotFound; color-scheme is the one every implementation carries.
        let scheme = settings.color_scheme().await?;
        let mut desktop = Desktop {
            portal: Portal::Available,
            no_preference: scheme == ColorScheme::NoPreference,
            accent: settings.accent_color().await.ok().and_then(accent),
            high_contrast: settings.contrast().await.ok() == Some(Contrast::High),
        };
        publish(desktop, cx);

        let mut changes = Vec::new();
        if let Ok(stream) = settings.receive_color_scheme_changed().await {
            changes.push(stream.map(Change::Scheme).boxed());
        }
        if let Ok(stream) = settings.receive_accent_color_changed().await {
            changes.push(stream.map(|c| Change::Accent(accent(c))).boxed());
        }
        if let Ok(stream) = settings.receive_contrast_changed().await {
            changes.push(stream.map(Change::Contrast).boxed());
        }
        let mut changes = futures::stream::select_all(changes);
        while let Some(change) = changes.next().await {
            match change {
                Change::Scheme(scheme) => desktop.no_preference = scheme == ColorScheme::NoPreference,
                Change::Accent(accent) => desktop.accent = accent,
                Change::Contrast(contrast) => desktop.high_contrast = contrast == Contrast::High,
            }
            publish(desktop, cx);
        }
        Ok(())
    }
}

/// COSMIC's cosmic-config files: plain RON read with the small parser below
/// (no libcosmic), watched with inotify. Event-driven; nothing polls.
#[cfg(target_os = "linux")]
mod cosmic {
    use super::{CosmicColors, CosmicTheme};
    use crate::shell_theme;
    use futures::StreamExt as _;
    use gpui::{App, AsyncApp};
    use std::path::PathBuf;

    /// The COSMIC config root, only inside a COSMIC session. Honors
    /// `XDG_CONFIG_HOME`, so a copied config can stand in for a test.
    fn root() -> Option<PathBuf> {
        if std::env::var_os("REMOTIF_NO_COSMIC").is_some() {
            return None;
        }
        let cosmic = std::env::var("XDG_CURRENT_DESKTOP")
            .is_ok_and(|d| d.split(':').any(|name| name.eq_ignore_ascii_case("cosmic")));
        if !cosmic {
            return None;
        }
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(config.join("cosmic"))
    }

    /// The user's file, then the system default COSMIC ships in /usr/share.
    pub(super) fn file(relative: &str) -> Option<String> {
        let root = root()?;
        std::fs::read_to_string(root.join(relative))
            .or_else(|_| std::fs::read_to_string(PathBuf::from("/usr/share/cosmic").join(relative)))
            .ok()
    }

    fn color(node: &ron::Node, path: &[&str], over: Option<u32>) -> Option<u32> {
        let node = path.iter().try_fold(node, |node, name| node.get(name))?;
        let channel = |name: &str| match node.get(name)? {
            ron::Node::Num(v) if (0. ..=1.).contains(v) => Some(*v),
            _ => None,
        };
        let (r, g, b) = (channel("red")?, channel("green")?, channel("blue")?);
        let alpha = channel("alpha").unwrap_or(1.);
        let pack = |c: [f64; 3]| {
            let byte = |v: f64| (v * 255.).round().clamp(0., 255.) as u32;
            byte(c[0]) << 16 | byte(c[1]) << 8 | byte(c[2])
        };
        let ink = [r, g, b];
        match over {
            Some(under) if alpha < 0.999 => {
                let under = [(under >> 16) & 255, (under >> 8) & 255, under & 255].map(|v| f64::from(v) / 255.);
                Some(pack([0, 1, 2].map(|i| under[i] + (ink[i] - under[i]) * alpha)))
            }
            _ => Some(pack(ink)),
        }
    }

    fn colors(mode: &str) -> Option<CosmicColors> {
        let dir = format!("com.system76.CosmicTheme.{mode}/v1/");
        let tree = |name: &str| ron::parse(&file(&format!("{dir}{name}"))?);
        let (background, primary, secondary) = (tree("background")?, tree("primary")?, tree("secondary")?);
        let window = color(&background, &["base"], None)?;
        let status = |name: &str| tree(name).and_then(|t| color(&t, &["base"], None));
        Some(CosmicColors {
            window,
            window_on: color(&background, &["on"], None)?,
            divider: color(&background, &["divider"], Some(window))?,
            primary: color(&primary, &["base"], None)?,
            primary_component: color(&primary, &["component", "base"], None)?,
            primary_hover: color(&primary, &["component", "hover"], None)?,
            secondary: color(&secondary, &["base"], None)?,
            secondary_component: color(&secondary, &["component", "base"], None)?,
            component_on: color(&secondary, &["component", "on"], None)?,
            accent: status("accent"),
            danger: status("destructive"),
            success: status("success"),
            warning: status("warning"),
        })
    }

    pub(super) fn read() -> CosmicTheme {
        if root().is_none() {
            return CosmicTheme::default();
        }
        CosmicTheme {
            dark: colors("Dark"),
            light: colors("Light"),
            is_dark: file("com.system76.CosmicTheme.Mode/v1/is_dark").and_then(|t| match t.trim() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            }),
        }
    }

    /// Watch the theme, mode and toolkit config directories. Each burst of
    /// writes re-reads once and repaints the shell.
    pub(super) fn watch(cx: &mut App) {
        let Some(root) = root() else { return };
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
        std::thread::Builder::new()
            .name("remotif-cosmic-watch".into())
            .spawn(move || inotify_loop(&root, tx))
            .ok();
        cx.spawn(async move |cx: &mut AsyncApp| {
            while rx.next().await.is_some() {
                // A theme switch writes many files: coalesce the burst.
                cx.background_executor().timer(std::time::Duration::from_millis(150)).await;
                while rx.try_recv().is_ok() {}
                let theme = super::reload_cosmic();
                let font = crate::system_font::refresh_system();
                if theme || font {
                    cx.update(|cx| shell_theme::apply(cx));
                }
            }
        })
        .detach();
    }

    fn inotify_loop(root: &std::path::Path, tx: futures::channel::mpsc::UnboundedSender<()>) {
        use std::ffi::CString;
        // SAFETY: plain libc inotify calls on a descriptor this thread owns.
        unsafe {
            let fd = libc::inotify_init1(libc::IN_CLOEXEC);
            if fd < 0 {
                return;
            }
            let mask = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_CREATE | libc::IN_DELETE;
            let mut watched = 0;
            for dir in [
                "com.system76.CosmicTheme.Dark/v1",
                "com.system76.CosmicTheme.Light/v1",
                "com.system76.CosmicTheme.Mode/v1",
                "com.system76.CosmicTk/v1",
            ] {
                let Ok(path) = CString::new(root.join(dir).as_os_str().as_encoded_bytes()) else { continue };
                if libc::inotify_add_watch(fd, path.as_ptr(), mask) >= 0 {
                    watched += 1;
                }
            }
            if watched == 0 {
                libc::close(fd);
                return;
            }
            let mut buffer = [0u8; 4096];
            loop {
                let read = libc::read(fd, buffer.as_mut_ptr().cast(), buffer.len());
                if read <= 0 || tx.unbounded_send(()).is_err() {
                    break;
                }
            }
            libc::close(fd);
        }
    }

    /// A small reader for cosmic-config's RON: nested `name: (...)` tuples of
    /// numbers, identifiers and strings. Enough to look up color structs.
    pub(super) mod ron {
        #[derive(Debug)]
        pub enum Node {
            Fields(Vec<(String, Node)>),
            Num(f64),
            Text(String),
        }

        impl Node {
            pub fn get(&self, name: &str) -> Option<&Node> {
                match self {
                    Node::Fields(items) => items.iter().find(|(key, _)| key == name).map(|(_, n)| n),
                    _ => None,
                }
            }
        }

        enum Tok {
            Open,
            Close,
            Colon,
            Comma,
            Num(f64),
            Word(String),
        }

        fn lex(src: &str) -> Option<Vec<Tok>> {
            let chars: Vec<char> = src.chars().collect();
            let mut out = Vec::new();
            let mut i = 0;
            while i < chars.len() {
                let c = chars[i];
                match c {
                    '(' | '[' | '{' => out.push(Tok::Open),
                    ')' | ']' | '}' => out.push(Tok::Close),
                    ':' => out.push(Tok::Colon),
                    ',' => out.push(Tok::Comma),
                    '"' => {
                        let start = i + 1;
                        i = start;
                        while i < chars.len() && chars[i] != '"' {
                            i += 1;
                        }
                        if i >= chars.len() {
                            return None;
                        }
                        out.push(Tok::Word(chars[start..i].iter().collect()));
                    }
                    c if c.is_whitespace() => {}
                    c if c.is_ascii_digit() || c == '-' || c == '.' => {
                        let start = i;
                        while i + 1 < chars.len()
                            && (chars[i + 1].is_ascii_digit() || matches!(chars[i + 1], '.' | 'e' | 'E' | '-' | '+'))
                        {
                            i += 1;
                        }
                        let text: String = chars[start..=i].iter().collect();
                        out.push(Tok::Num(text.parse().ok()?));
                    }
                    c if c.is_alphanumeric() || c == '_' => {
                        let start = i;
                        while i + 1 < chars.len() && (chars[i + 1].is_alphanumeric() || chars[i + 1] == '_') {
                            i += 1;
                        }
                        out.push(Tok::Word(chars[start..=i].iter().collect()));
                    }
                    _ => return None,
                }
                i += 1;
            }
            Some(out)
        }

        fn value(toks: &[Tok], at: &mut usize) -> Option<Node> {
            match toks.get(*at)? {
                Tok::Open => {
                    *at += 1;
                    let mut fields = Vec::new();
                    loop {
                        if matches!(toks.get(*at)?, Tok::Close) {
                            *at += 1;
                            return Some(Node::Fields(fields));
                        }
                        let key = match (toks.get(*at)?, toks.get(*at + 1)) {
                            (Tok::Word(word), Some(Tok::Colon)) => {
                                *at += 2;
                                word.clone()
                            }
                            _ => String::new(),
                        };
                        fields.push((key, value(toks, at)?));
                        if matches!(toks.get(*at), Some(Tok::Comma)) {
                            *at += 1;
                        }
                    }
                }
                Tok::Num(n) => {
                    *at += 1;
                    Some(Node::Num(*n))
                }
                Tok::Word(word) => {
                    *at += 1;
                    // `Some(...)` and similar wrappers: read the payload.
                    if matches!(toks.get(*at), Some(Tok::Open)) {
                        value(toks, at)
                    } else {
                        Some(Node::Text(word.clone()))
                    }
                }
                _ => None,
            }
        }

        pub fn parse(src: &str) -> Option<Node> {
            let toks = lex(src)?;
            let mut at = 0;
            value(&toks, &mut at)
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::cosmic::ron;

    #[test]
    fn reads_cosmic_ron_colors_and_font() {
        let tree = ron::parse("(\n base: (red: 0.5, green: 1.0, blue: 0.0, alpha: 1.0),\n on: (red: 1, green: 1, blue: 1, alpha: 1),\n)").unwrap();
        assert!(matches!(tree.get("base").and_then(|b| b.get("green")), Some(ron::Node::Num(v)) if *v == 1.0));
        let font = ron::parse("(family: \"Open Sans\", weight: Normal, style: Normal)").unwrap();
        assert!(matches!(font.get("family"), Some(ron::Node::Text(f)) if f == "Open Sans"));
        assert!(ron::parse("(base: ").is_none());
    }
}
