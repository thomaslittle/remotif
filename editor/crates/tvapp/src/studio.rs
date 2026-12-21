//! Window-local state for the persistent shell: navigation, the pending-changes
//! queue and preview data for features whose TV backends ship in their own PRs.
//! Nothing here talks to a TV. Real cleanup still runs through `Runtime`.
use crate::runtime::BackupId;
use std::{collections::HashMap, time::Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Home,
    Mirror,
    Remote,
    Capture,
    Health,
    Devices,
    HomeScreen,
    Presets,
    Designer,
    Launcher,
    Cleanup,
    Privacy,
    Performance,
    Apps,
    Backups,
    Routines,
    Agents,
}

/// Every page, in the order the command palette has always used.
pub const PAGE_COUNT: usize = 17;
const PAGES: [Page; PAGE_COUNT] = [
    Page::Home,
    Page::Mirror,
    Page::Remote,
    Page::Capture,
    Page::Health,
    Page::Devices,
    Page::HomeScreen,
    Page::Presets,
    Page::Launcher,
    Page::Cleanup,
    Page::Privacy,
    Page::Performance,
    Page::Apps,
    Page::Backups,
    Page::Routines,
    Page::Agents,
    Page::Designer,
];

/// Group anchors, in sidebar order. Each owns one keyboard focus handle.
pub const RAIL: [Page; 4] = [Page::Home, Page::Designer, Page::Cleanup, Page::Mirror];

/// The one sidebar: every route under its group (design.md). No tab strips.
pub const NAV: [(Section, &[Page]); 5] = [
    (Section::Home, &[Page::Home]),
    (
        Section::Customize,
        &[Page::Presets, Page::Designer, Page::Launcher],
    ),
    (
        Section::Cleanup,
        &[Page::Cleanup, Page::Privacy, Page::Performance],
    ),
    (
        Section::Live,
        &[Page::Mirror, Page::Capture, Page::Health],
    ),
    (
        Section::Library,
        &[Page::Apps, Page::Backups, Page::Routines, Page::Devices],
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Home,
    Customize,
    Cleanup,
    Live,
    Library,
}

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Section::Home => "Overview",
            Section::Customize => "Customize",
            Section::Cleanup => "Clean up",
            Section::Live => "Watch",
            Section::Library => "Library",
        }
    }
}

impl Page {
    pub fn label(self) -> &'static str {
        match self {
            Page::Home => "Overview",
            Page::Mirror => "Live TV",
            Page::Remote => "Remote",
            Page::Capture => "Screenshots",
            Page::Health => "Health",
            Page::Devices => "TVs",
            Page::HomeScreen => "Cards & dock",
            Page::Presets => "Home styles",
            Page::Designer => "Designs",
            Page::Launcher => "Home setup",
            Page::Cleanup => "Debloat",
            Page::Privacy => "Ads & tracking",
            Page::Performance => "Snappier TV",
            Page::Apps => "Apps",
            Page::Backups => "Backups",
            Page::Routines => "Routines",
            Page::Agents => "Motif",
        }
    }
    pub fn icon(self) -> &'static [u8] {
        use bezel::icons::glyph::*;
        match self {
            Page::Home => House,
            Page::Mirror => MonitorPlay,
            Page::Remote => Gamepad2,
            Page::Capture => Camera,
            Page::Health => HeartPulse,
            Page::Devices => MonitorSmartphone,
            Page::HomeScreen => LayoutDashboard,
            Page::Presets => Layers,
            Page::Designer => Palette,
            Page::Launcher => Rocket,
            Page::Cleanup => BrushCleaning,
            Page::Privacy => ShieldCheck,
            Page::Performance => Gauge,
            Page::Apps => LayoutGrid,
            Page::Backups => ArchiveRestore,
            Page::Routines => CalendarClock,
            Page::Agents => Bot,
        }
    }
    pub fn all() -> impl Iterator<Item = Page> {
        PAGES.into_iter()
    }
    /// Which sidebar group owns this page. Motif is a dock, not a group.
    pub fn section(self) -> Section {
        match self {
            Page::Home | Page::Agents => Section::Home,
            Page::HomeScreen | Page::Designer | Page::Presets | Page::Launcher => Section::Customize,
            Page::Cleanup | Page::Privacy | Page::Performance => Section::Cleanup,
            Page::Mirror | Page::Remote | Page::Capture | Page::Health => Section::Live,
            Page::Apps | Page::Backups | Page::Routines | Page::Devices => Section::Library,
        }
    }
    /// The word on the sidebar row. Subpages keep their own labels inside the page.
    pub fn rail_label(self) -> &'static str {
        match self {
            Page::Home => "Overview",
            Page::HomeScreen => "Customize",
            Page::Cleanup => "Clean up",
            Page::Mirror => "Live",
            _ => self.label(),
        }
    }
}

/// One queued change. `real` items run through the guarded Runtime path; the
/// rest are preview flows and never claim a TV result.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub key: &'static str,
    pub page: Page,
    pub title: String,
    pub from: String,
    pub to: String,
    pub seconds: u32,
    pub real: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RunOutcome {
    Running,
    Succeeded,
    Failed,
}

/// The Apply sheet after confirmation.
#[derive(Clone, Debug)]
pub struct ApplyRun {
    pub items: Vec<Pending>,
    pub started: Instant,
    pub fail: bool,
    pub real: bool,
    /// The Runtime cleanup is a simulated demo run: no TV and no backup.
    pub demo: bool,
    /// The TV the run was confirmed for, and the backup that existed before it.
    pub device: Option<String>,
    pub prior: Option<BackupId>,
    /// The run's result has been committed (preview) or recorded (real).
    pub settled: bool,
}

impl ApplyRun {
    /// Preview runs advance on a fixed local timeline; real runs follow Runtime.
    pub fn preview_progress(&self) -> f32 {
        (self.started.elapsed().as_secs_f32() / 2.4).min(1.)
    }
    pub fn preview_outcome(&self) -> RunOutcome {
        let progress = self.preview_progress();
        if self.fail && progress >= 0.6 {
            RunOutcome::Failed
        } else if progress >= 1. {
            RunOutcome::Succeeded
        } else {
            RunOutcome::Running
        }
    }
}

/// Undo for a finished preview run: the baseline values it replaced.
#[derive(Clone, Debug)]
pub struct Undo {
    pub items: Vec<Pending>,
    pub real: bool,
    pub demo: bool,
    /// The exact backup this run saved; real Undo restores only this one.
    pub backup: Option<BackupId>,
}

#[derive(Clone)]
pub struct ApkReview {
    pub path: String,
    pub device: String,
    pub tv_name: String,
    pub package: String,
    pub bytes: u64,
    pub sha256: String,
    pub owner: serde_json::Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route { Page(Page), Settings }

pub struct NavigationHistory { entries: Vec<Route>, index: usize }
impl NavigationHistory {
    pub fn new(initial: Route) -> Self { Self { entries: vec![initial], index: 0 } }
    pub fn visit(&mut self, route: Route) { if self.entries[self.index] != route { self.entries.truncate(self.index + 1); self.entries.push(route); self.index += 1; } }
    pub fn can_back(&self) -> bool { self.index > 0 }
    pub fn can_forward(&self) -> bool { self.index + 1 < self.entries.len() }
    pub fn back(&mut self) -> Option<Route> { if !self.can_back() { return None; } self.index -= 1; Some(self.entries[self.index]) }
    pub fn forward(&mut self) -> Option<Route> { if !self.can_forward() { return None; } self.index += 1; Some(self.entries[self.index]) }
}

pub struct Studio {
    pub page: Page,
    pub navigation: NavigationHistory,
    pub navigating_history: bool,
    pub sidebar_collapsed: bool,
    pub inspector_hidden: bool,
    pub mirror_diagnostics: bool,
    pub open_home_review: bool,
    pub switcher: bool,
    pub tray_open: bool,
    pub pending: Vec<Pending>,
    pub cleanup_queued: bool,
    pub run: Option<ApplyRun>,
    /// Hide keeps an unfinished run going; only the sheet is dismissed.
    pub sheet_hidden: bool,
    pub undo: Option<(Undo, Instant)>,
    values: HashMap<&'static str, String>,
    pub selected_widget: usize,
    pub selected_app: usize,
    pub apk_hover: bool,
    pub apk_review: Option<ApkReview>,
    pub apk_review_loading: bool,
    /// Stable key of the selected timeline entry: a session id or "preview-N".
    pub selected_backup: String,
    /// The exact backup the user asked to restore, checked again on confirm.
    pub restore_confirm: Option<BackupId>,
    pub remote_last: Option<(&'static str, Instant)>,
    pub selected_tv: usize,
    /// Queued app row order and the applied order it would replace.
    pub app_order: Vec<&'static str>,
    pub app_order_baseline: Vec<&'static str>,
}

pub const APPS: [(&str, &str, &str); 8] = [
    ("YouTube", "com.google.android.youtube.tv", "412 MB"),
    ("SmartTube", "com.liskovsoft.smarttubetv", "96 MB"),
    ("Plex", "com.plexapp.android", "238 MB"),
    ("Twitch", "tv.twitch.android.app", "181 MB"),
    ("Spotify", "com.spotify.tv.android", "164 MB"),
    ("Netflix", "com.netflix.ninja", "305 MB"),
    ("Sony Select", "com.sony.dtv.sonyselect", "58 MB"),
    ("Google Play Movies", "com.google.android.videos", "121 MB"),
];

impl Default for Studio {
    fn default() -> Self {
        let values = [
            ("widget.clock", "On"),
            ("widget.weather", "On"),
            ("widget.usage", "On"),
            ("widget.nowplaying", "Off"),
            ("widget.calendar", "Off"),
            ("home.wallpaper", "Galaxy"),
            ("home.layout", "Left"),
            ("preset.active", "Clean"),
            ("launcher.home", "Google TV"),
            ("privacy.adid", "On"),
            ("privacy.recommendations", "On"),
            ("privacy.sponsored", "On"),
            ("privacy.dns", "Off"),
            ("perf.animation", "1x"),
            ("perf.screensaver", "5 min"),
            ("perf.sleep", "Never"),
            ("perf.framerate", "Off"),
            ("routine.bedtime", "On"),
            ("routine.kids", "Off"),
            ("routine.reapply", "On"),
            ("mirror.quality", "Auto"),
            ("preset.imported", "No"),
            (
                "home.order",
                "YouTube, SmartTube, Plex, Twitch, Spotify, Netflix",
            ),
            ("apps.install", "Not installed"),
            ("devices.push", "This TV"),
        ]
        .into_iter()
        .map(|(key, value)| (key, value.to_owned()))
        .collect::<HashMap<_, _>>();
        let mut values = values;
        for key in [
            "app.cache.0",
            "app.cache.1",
            "app.cache.2",
            "app.cache.3",
            "app.cache.4",
            "app.cache.5",
            "app.cache.6",
            "app.cache.7",
            "app.off.0",
            "app.off.1",
            "app.off.2",
            "app.off.3",
            "app.off.4",
            "app.off.5",
            "app.off.6",
            "app.off.7",
        ] {
            values.insert(key, "Off".into());
        }
        Self {
            page: Page::Home,
            navigation: NavigationHistory::new(Route::Page(Page::Home)),
            navigating_history: false,
            sidebar_collapsed: false,
            inspector_hidden: false,
            mirror_diagnostics: false,
            open_home_review: false,
            switcher: false,
            tray_open: false,
            pending: Vec::new(),
            cleanup_queued: false,
            run: None,
            sheet_hidden: false,
            undo: None,
            values,
            selected_widget: 0,
            selected_app: 0,
            apk_hover: false,
            apk_review: None,
            apk_review_loading: false,
            selected_backup: String::new(),
            restore_confirm: None,
            remote_last: None,
            selected_tv: 0,
            app_order: APPS[..6].iter().map(|app| app.0).collect(),
            app_order_baseline: APPS[..6].iter().map(|app| app.0).collect(),
        }
    }
}

impl Studio {
    /// The value a control shows: a newer queued target, else the value an
    /// unfinished run is applying, else the applied baseline.
    pub fn value(&self, key: &str) -> String {
        self.pending
            .iter()
            .find(|item| item.key == key)
            .map(|item| item.to.clone())
            .unwrap_or_else(|| self.floor(key))
    }
    /// What a new edit is compared against: the in-flight target, else the baseline.
    fn floor(&self, key: &str) -> String {
        self.in_flight(key)
            .map(|item| item.to.clone())
            .unwrap_or_else(|| self.baseline(key))
    }
    /// The preview change an unfinished run captured for this key.
    fn in_flight(&self, key: &str) -> Option<&Pending> {
        self.run
            .as_ref()
            .filter(|run| !run.settled)
            .and_then(|run| run.items.iter().find(|item| !item.real && item.key == key))
    }
    /// The order shown when no newer order edit is queued.
    fn order_floor(&self) -> Vec<&'static str> {
        self.in_flight(ORDER)
            .map(|item| order(&item.to))
            .unwrap_or_else(|| self.app_order_baseline.clone())
    }
    pub fn baseline(&self, key: &str) -> String {
        self.values.get(key).cloned().unwrap_or_default()
    }
    pub fn is_pending(&self, key: &str) -> bool {
        self.pending.iter().any(|item| item.key == key)
    }
    /// Queue a preview change. Returning to the current value removes it.
    pub fn propose(&mut self, key: &'static str, page: Page, title: &str, to: &str, seconds: u32) {
        let from = self.floor(key);
        self.pending.retain(|item| item.key != key);
        if from != to {
            self.pending.push(Pending {
                key,
                page,
                title: title.into(),
                from,
                to: to.into(),
                seconds,
                real: false,
            });
        }
    }
    pub fn toggle(&mut self, key: &'static str, page: Page, title: &str) {
        let to = if self.value(key) == "On" { "Off" } else { "On" };
        self.propose(key, page, title, to, 4);
    }
    pub fn discard(&mut self, key: &str) {
        if key == "cleanup" {
            self.cleanup_queued = false;
        }
        if key == ORDER {
            self.app_order = self.order_floor();
        }
        self.pending.retain(|item| item.key != key);
    }
    pub fn discard_all(&mut self) {
        self.cleanup_queued = false;
        self.app_order = self.order_floor();
        self.pending.clear();
    }
    /// A run captures its preview items: they leave the tray, so later edits
    /// of the same keys become separate pending changes on top of them.
    pub fn begin(&mut self, items: &[Pending]) {
        for item in items.iter().filter(|item| !item.real) {
            self.pending.retain(|pending| pending.key != item.key);
        }
    }
    /// A failed preview run gives its captured items back to the tray, unless
    /// a newer edit of the same key replaced them; that edit is rebased.
    pub fn restore_failed(&mut self, items: &[Pending]) {
        for item in items.iter().filter(|item| !item.real) {
            if !self.is_pending(item.key) {
                let mut item = item.clone();
                item.from = self.baseline(item.key);
                if item.key == ORDER {
                    self.app_order = order(&item.to);
                }
                self.pending.push(item);
            }
            self.rebase(item.key);
        }
    }
    /// After a key's baseline changes, a newer pending edit is restated against
    /// it (and dropped if it now changes nothing); otherwise the row shows it.
    fn rebase(&mut self, key: &str) {
        let baseline = self.baseline(key);
        if let Some(item) = self.pending.iter_mut().find(|item| item.key == key) {
            item.from = baseline.clone();
        }
        self.pending
            .retain(|item| item.key != key || item.to != item.from);
        if key == ORDER && !self.is_pending(ORDER) {
            self.app_order = self.app_order_baseline.clone();
        }
    }
    /// Queue the full app row order. Returning to the applied order removes it.
    pub fn propose_order(&mut self) {
        let to = self.app_order.join(", ");
        self.propose(ORDER, Page::HomeScreen, "App row order", &to, 4);
    }
    /// Commit exactly what a finished preview run captured. Newer edits of
    /// the same keys stay pending, restated against the new baseline.
    pub fn commit(&mut self, items: &[Pending]) {
        for item in items.iter().filter(|item| !item.real) {
            self.values.insert(item.key, item.to.clone());
            if item.key == ORDER {
                self.app_order_baseline = order(&item.to);
            }
            self.rebase(item.key);
        }
    }
    /// Undo a finished preview run: put back exactly the values it replaced,
    /// keeping any newer pending edit on top of them.
    pub fn revert(&mut self, items: &[Pending]) {
        for item in items.iter().filter(|item| !item.real) {
            self.values.insert(item.key, item.from.clone());
            if item.key == ORDER {
                self.app_order_baseline = order(&item.from);
            }
            self.rebase(item.key);
        }
    }
}

const ORDER: &str = "home.order";

/// Parse a stored "A, B, C" order back into the known app names.
fn order(text: &str) -> Vec<&'static str> {
    text.split(", ")
        .filter_map(|name| APPS.iter().map(|app| app.0).find(|known| *known == name))
        .collect()
}

#[cfg(test)]
mod navigation_history_tests {
    use super::*;
    #[test]
    fn back_forward_and_new_destination_preserve_browser_semantics() {
        let mut h = NavigationHistory::new(Route::Page(Page::Home));
        assert_eq!(h.back(), None);
        h.visit(Route::Page(Page::Designer));
        h.visit(Route::Settings);
        assert_eq!(h.back(), Some(Route::Page(Page::Designer)));
        assert_eq!(h.back(), Some(Route::Page(Page::Home)));
        assert_eq!(h.back(), None);
        assert_eq!(h.forward(), Some(Route::Page(Page::Designer)));
        h.visit(Route::Page(Page::Cleanup));
        assert_eq!(h.forward(), None);
        h.visit(Route::Page(Page::Cleanup));
        assert_eq!(h.back(), Some(Route::Page(Page::Designer)));
    }
}
