//! App manager: installed apps with storage, per-app actions and a real
//! drag-and-drop APK target. Dropping a file queues it. Install runs only
//! after confirm, and the Home screen and streaming apps are refused.
use super::*;
use crate::studio::{APPS, Page};
use std::sync::{Mutex, atomic::{AtomicBool, Ordering}};

/// Apps filter: false = All, true = Launchable. UI-only state for this page.
static LAUNCHABLE: AtomicBool = AtomicBool::new(false);
/// An app action waiting for its inline confirm: (app index, true = turn off).
static CONFIRM: Mutex<Option<(usize, bool)>> = Mutex::new(None);

/// A readable name for a package id: a known TV app, else the last meaningful
/// segment, capitalised.
pub(super) fn app_label(package: &str) -> String {
    const KNOWN: [(&str, &str); 8] = [
        ("com.netflix.ninja", "Netflix"),
        ("com.google.android.youtube.tv", "YouTube"),
        ("com.google.android.youtube.tvunplugged", "YouTube TV"),
        ("com.spotify.tv.android", "Spotify"),
        ("com.amazon.amazonvideo.livingroom", "Prime Video"),
        ("com.disney.disneyplus", "Disney+"),
        ("org.videolan.vlc", "VLC"),
        ("com.plexapp.android", "Plex"),
    ];
    if let Some((_, name)) = KNOWN.iter().find(|(id, _)| *id == package) {
        return (*name).to_owned();
    }
    const GENERIC: [&str; 9] = ["android", "tv", "app", "apps", "mobile", "client", "ui", "androidtv", "leanback"];
    let parts: Vec<&str> = package.split('.').skip(1).filter(|p| !p.is_empty()).collect();
    let pick = parts
        .iter()
        .rev()
        .find(|part| !GENERIC.contains(&part.to_ascii_lowercase().as_str()))
        .or(parts.last())
        .copied()
        .unwrap_or(package);
    let mut name = pick.replace(['_', '-'], " ");
    if let Some(first) = name.get(..1) {
        name = first.to_uppercase() + &name[1..];
    }
    name
}

const CACHE: [&str; 8] = [
    "app.cache.0",
    "app.cache.1",
    "app.cache.2",
    "app.cache.3",
    "app.cache.4",
    "app.cache.5",
    "app.cache.6",
    "app.cache.7",
];
const DISABLE: [&str; 8] = [
    "app.off.0",
    "app.off.1",
    "app.off.2",
    "app.off.3",
    "app.off.4",
    "app.off.5",
    "app.off.6",
    "app.off.7",
];

impl TvApp {
    pub(super) fn apps_page(&mut self, frame: Frame, cx: &mut Context<Self>) -> AnyElement {
        let hover = self.studio.apk_hover;
        let state = self.runtime.state();
        let demo = state.demo;
        let apps_read = self.runtime.apps_read.lock().unwrap().clone();
        let connected = !demo
            && !state.busy
            && state
                .selected_device
                .and_then(|index| state.devices.get(index))
                .is_some_and(|tv| tv.state == "device");
        let queued =
            std::fs::read_to_string(crate::tv_controls::queue_apk_path()).unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(12.))
            .child(ui::page_header(
                "Library",
                "Apps",
                if demo { "Demo app library · changes stay in this preview." } else { "Read installed package IDs or review a new APK installation. Select a package to inspect it." },
                frame.display,
                Some(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(components::action("apps-trim", "Trim caches", components::ButtonKind::Secondary, connected, TrimCaches))
                        .child(components::action("apps-undo-apk", "Undo APK install", components::ButtonKind::Secondary, connected, UndoApk))
                        .child(components::action("apps-read", "Refresh", components::ButtonKind::Secondary, connected && !apps_read.reading, ReadApps))
                        .into_any_element(),
                ),
            ))
            .child(
                div()
                    .id("apk-drop")
                    .debug_selector(|| "apk-drop".into())
                    .flex_shrink_0()
                    .min_h(px(72.))
                    .w_full()
                    .min_w_0()
                    .px(px(16.))
                    .py(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .rounded(px(RADIUS))
                    .bg(rgb(if hover { pal().amber_tint } else { pal().surface_1 }))
                    .border(px(hairline()))
                    .border_color(rgb(if hover { ACCENT } else { pal().border_strong }))
                    .drag_over::<ExternalPaths>(|style, _, _, _| {
                        style.bg(rgb(pal().amber_tint)).border_color(rgb(ACCENT))
                    })
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                        let name = paths.paths().iter().find_map(|path| {
                            path.to_string_lossy()
                                .to_ascii_lowercase()
                                .ends_with(".apk")
                                .then(|| path.to_string_lossy().into_owned())
                        });
                        match name {
                            Some(path) => {
                                if this.runtime.state().demo {
                                    this.queue_apk(&path);
                                    cx.notify();
                                    return;
                                }
                                match std::fs::write(crate::tv_controls::queue_apk_path(), &path) {
                                    Ok(()) => {
                                        this.studio.apk_review = None;
                                        this.queue_apk(&path);
                                        this.notice("APK queued. Review the file and TV before confirming installation.".into(), cx);
                                    }
                                    Err(error) => this.notice(format!("Could not queue APK: {error}"), cx),
                                }
                            }
                            None => this.notice("Only .apk files can be installed on your TV.".into(), cx),
                        }
                        cx.notify();
                    }))
                    .child(ui::icon(glyph::FileUp).text_color(rgb(pal().focus)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(ui::title("Drop an APK to queue it for review"))
                            .child(ui::meta(
                                "Review the TV, package and file before installing a new app. Existing packages, Home and streaming apps are refused. Undo removes the new package.",
                            )),
                    )
                    .child(components::action(
                        "apps-install",
                        if self.studio.apk_review_loading { "Reading APK…" } else { "Review queued APK" },
                        components::ButtonKind::Secondary,
                        connected && !self.studio.apk_review_loading && !queued.trim().is_empty(),
                        InstallQueuedApk,
                    )),
            )
            .when(!queued.trim().is_empty(), |d| d.child(ui::meta(&self.private_text(format!("Queued file: {}", queued.trim())))))
            .when_some(self.studio.apk_review.as_ref(), |d, review| {
                d.child(ui::card().id("apk-install-review").w_full().min_w_0().overflow_x_scroll().p(px(16.)).flex().flex_col().gap(px(8.))
                    .debug_selector(|| "apk-install-review".into())
                    .child(ui::heading("Review APK installation"))
                    .child(ui::meta(&self.private_text(format!("TV: {}", review.tv_name))))
                    .child(ui::meta(&format!("Package: {}", review.package)))
                    .child(ui::meta(&self.private_text(format!("File: {}", review.path))))
                    .child(ui::meta(&format!("{} bytes · SHA-256 {}", review.bytes, review.sha256)))
                    .child(ui::meta("Only a new package can be installed. Undo removes that package; existing packages cannot be replaced."))
                    .child(div().flex().gap(px(8.))
                        .child(components::action("apk-install-cancel", "Cancel", components::ButtonKind::Secondary, true, CancelApkInstall))
                        .child(components::action("apk-install-confirm", "Confirm installation", components::ButtonKind::Primary, connected, ConfirmApkInstall))))
            })
            .when(!demo, |d| {
                let entity = cx.entity().downgrade();
                d.child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div().w(px(200.)).child(ui::segmented(
                                "apps-filter",
                                &["All", "Launchable"],
                                usize::from(LAUNCHABLE.load(Ordering::Relaxed)),
                                move |index, _, cx| {
                                    LAUNCHABLE.store(index == 1, Ordering::Relaxed);
                                    let _ = entity.update(cx, |_, cx| cx.notify());
                                },
                            )),
                        )
                        .child(ui::meta(if LAUNCHABLE.load(Ordering::Relaxed) {
                            "Apps that declare a TV launch target."
                        } else {
                            "Read-only inventory · up to 40 results. Select a package to review opening it."
                        })),
                )
            })
            .when(!demo && LAUNCHABLE.load(Ordering::Relaxed), |d| {
                d.child(self.app_launchers_panel(&state, cx))
            })
            .when(demo, |d| d.child(ui::provenance(ui::Provenance::DemoData, None)))
            .child({
                let packages = self.live_app_packages();
                if !demo && LAUNCHABLE.load(Ordering::Relaxed) {
                    div().into_any_element()
                } else if demo {
                    ui::card()
                        .border_dashed()
                        .flex_1()
                        .min_h_0()
                        .id("apps-inventory-scroll")
                        .overflow_y_scroll()
                        .p(px(8.))
                        .flex()
                        .flex_col()
                        .children(APPS.iter().enumerate().map(|(index, (name, package, size))| {
                            let selected = self.studio.selected_app == index;
                            let off = self.studio.value(DISABLE[index]) == "On";
                            ui::row(("app", index), Some(glyph::Package), *name, *package)
                                .debug_selector(move || format!("app-{index}"))
                                .cursor_pointer()
                                .when(selected, |d| d.bg(rgb(pal().amber_tint)))
                                .when(off, |d| d.child(ui::badge("Off", ui::Tone::Neutral)))
                                .child(ui::meta(*size).text_color(rgb(pal().text_1)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.studio.selected_app = index;
                                    cx.notify();
                                }))
                        }))
                        .into_any_element()
                } else if packages.is_empty() {
                    let (heading, detail) = if let Some(error) = apps_read.error.as_deref() {
                        ("Could not read installed apps", self.private_text(error))
                    } else if !apps_read.reading && apps_read.device.is_some() {
                        (
                            "No third-party apps found",
                            "Refresh to read the TV's installed apps again.".into(),
                        )
                    } else {
                        (
                            "Loading installed apps",
                            "Apps load automatically on connection. Your TV may have no third-party apps installed.".into(),
                        )
                    };
                    ui::card().p(px(24.)).flex().flex_col().gap(px(8.))
                        .debug_selector(|| "apps-empty".into())
                        .child(ui::heading(heading))
                        .child(ui::meta(detail))
                        .into_any_element()
                } else {
                    ui::card()
                        .flex_1()
                        .min_h_0()
                        .id("apps-inventory-scroll")
                        .overflow_y_scroll()
                        .p(px(8.))
                        .flex()
                        .flex_col()
                        .children(packages.iter().enumerate().map(|(index, package)| {
                            let selected = self.studio.selected_app == index;
                            ui::row(
                                ("live-app", index),
                                Some(glyph::Package),
                                app_label(package),
                                package.as_str(),
                            )
                            .debug_selector(move || format!("live-app-{index}"))
                            .cursor_pointer()
                            .when(selected, |d| d.bg(rgb(pal().amber_tint)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.studio.selected_app = index;
                                cx.notify();
                            }))
                        }))
                        .into_any_element()
                }
            })
            .into_any_element()
    }

    /// Queue a preview install. A filename is user data and may contain an
    /// address, so it passes the same sanitizer as every presentation string.
    pub(crate) fn queue_apk(&mut self, file: &str) {
        if !self.runtime.state().demo {
            return;
        }
        let title = self.private_text(format!("Install {file}"));
        self.studio
            .propose("apps.install", Page::Apps, &title, "Installed", 20);
    }

    pub(super) fn apps_inspector(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.runtime.state().demo {
            let packages = self.live_app_packages();
            let requested=self.agent_bridge.app_open_pending.as_ref().map(|p|p.plan.package.clone());
            let package = requested.as_ref().or_else(||packages.get(self.studio.selected_app));
            return div().flex().flex_col().gap(px(16.))
                .debug_selector(|| "apps-live-inspector".into())
                .child(ui::eyebrow("App inventory"))
                .child(ui::heading(package.map(|p| app_label(p)).unwrap_or_else(|| "Select an app".into())))
                .when_some(package, |d, package| d.child(ui::meta(package)))
                .child(ui::divider())
                .child(self.app_open_controls(package.cloned(),cx))
                .child(ui::meta("Storage and per-app cache sizes have not been read from this TV."))
                .child(ui::meta("Use Clean up to review supported optional app changes with a backup and exact Undo."))
                .child(components::action("apps-open-cleanup", "Review app cleanup", components::ButtonKind::Secondary, true, Navigate { page: Page::Cleanup }))
                .into_any_element();
        }
        let index = self.studio.selected_app.min(APPS.len() - 1);
        let (name, package, size) = APPS[index];
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(ui::eyebrow("App"))
            .child(ui::heading(name))
            .child(ui::meta(package))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(ui::meta("Storage"))
                            .child(ui::meta(size).text_color(rgb(pal().text_1))),
                    )
                    .child(ui::meter(0.3 + index as f32 * 0.07, pal().text_2)),
            )
            .child(ui::divider())
            .child(self.app_action(index, false, cx))
            .child(self.app_action(index, true, cx))
            .child(ui::divider())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        components::control("app-clear-data", "Clear data", components::ButtonKind::Secondary, false)
                            .self_start()
                            .tooltip(|_, cx| chrome::Tooltip::view("Off: Remotif can't back up app data yet", None, cx)),
                    )
                    .child(ui::meta(
                        "Clearing data can’t be undone because Remotif can’t back up app data yet, so it stays off.",
                    )),
            )
            .into_any_element()
    }

    /// A one-shot app action: a button that asks for a confirm before it
    /// queues the change.
    fn app_action(&self, index: usize, off: bool, cx: &mut Context<Self>) -> Div {
        let (key, label, detail, done) = if off {
            (DISABLE[index], "Turn off for this user", "Hides the app. Restore any time.", "Off")
        } else {
            (CACHE[index], "Clear cache", "Frees space. Sign-ins and settings stay.", "Cleared")
        };
        let name = APPS[index].0;
        let confirming = *CONFIRM.lock().unwrap() == Some((index, off));
        let queued = self.studio.value(key) == "On";
        let id = if off { "app-off" } else { "app-cache" };
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(ui::meta(detail))
            .child(if confirming {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        components::control(
                            SharedString::from(format!("{id}-confirm")),
                            format!("Confirm: {label}"),
                            components::ButtonKind::Primary,
                            true,
                        )
                        .debug_selector(move || format!("{id}-confirm"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            *CONFIRM.lock().unwrap() = None;
                            if this.studio.value(key) != "On" {
                                this.studio.toggle(key, Page::Apps, name);
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        components::control(
                            SharedString::from(format!("{id}-cancel")),
                            "Cancel",
                            components::ButtonKind::Secondary,
                            true,
                        )
                        .on_click(cx.listener(|_, _, _, cx| {
                            *CONFIRM.lock().unwrap() = None;
                            cx.notify();
                        })),
                    )
                    .into_any_element()
            } else {
                components::control(
                    SharedString::from(id),
                    if queued { format!("{done} · queued") } else { label.to_owned() },
                    components::ButtonKind::Secondary,
                    !queued,
                )
                .debug_selector(move || id.into())
                .self_start()
                .on_click(cx.listener(move |_, _, _, cx| {
                    *CONFIRM.lock().unwrap() = Some((index, off));
                    cx.notify();
                }))
                .into_any_element()
            })
    }

    fn live_app_packages(&self) -> Vec<String> {
        let mut packages: Vec<String> = self
            .runtime
            .apps_text
            .lock()
            .unwrap()
            .lines()
            .map(str::trim)
            .filter(|package| {
                package.contains('.')
                    && !package.starts_with('.')
                    && !package.ends_with('.')
                    && package.split('.').all(|part| !part.is_empty())
                    && package
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_'))
            })
            .map(str::to_owned)
            .collect();
        packages.sort();
        packages.dedup();
        packages
    }
}
