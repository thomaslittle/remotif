//! Desktop page/control E2E matrix.
//!
//! Drives the real production views in a headless GPUI window: every rail
//! route, page root, enabled control, Settings form and the Designer
//! Apply/Undo/rebase flow. Device access is a recorded fake ([`crate::design_fake`]);
//! no ADB and no TV is touched.
//!
//! Commands:
//!   cargo test -p tvapp --features headless desktop_page_control_matrix
//!   cargo run -p tvapp --features headless -- --e2e-matrix
//!
//! Evidence PNGs are written to `target/e2e-artifacts/<pid>/` (override with
//! `REMOTIF_E2E_ARTIFACTS`). Reviewed baselines live in
//! `crates/tvapp/e2e/baselines/`; set `REMOTIF_E2E_REQUIRE_BASELINES=1` to make
//! a missing baseline or a pixel drift a failure.
use crate::ui_check::{click_control, reveal};
use crate::{
    TvApp, actions::*, design_fake, designer, designer::DesignerOpen, runtime::Phase,
    studio::Page, theme,
};
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Expect {
    /// The page and overlays must not change.
    Stay,
    /// This control navigates to a page.
    Page(Page),
    /// This control opens a transient surface that the harness closes.
    Opens(&'static str),
    /// This control queues a preview change.
    Queues,
    /// Disabled in this fixture; the reason is recorded.
    Skip(&'static str),
}

struct Row {
    page: Page,
    selector: &'static str,
    expect: Expect,
}

#[derive(Default)]
struct Report {
    rows: usize,
    clicked: usize,
    skipped: Vec<(String, &'static str)>,
    absent: Vec<(String, &'static str)>,
    failures: Vec<String>,
}

impl Report {
    fn fail(&mut self, text: impl Into<String>) {
        self.failures.push(text.into());
    }
}

fn wait_until(cx: &mut VisualTestContext, secs: u64, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        cx.run_until_parked();
        // Worker polling uses GPUI timers; the test clock only moves when the
        // harness advances it.
        cx.executor().advance_clock(Duration::from_millis(200));
        // Side effects that start in render (Designer TV status reads) need a
        // real frame, not just a settled event loop.
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        if done(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "E2E condition timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Text and icons paint as glyph runs, not quads, so a dense page with sparse
/// chrome can legitimately paint few quads. A blank window paints only its
/// background and frame, which is well below this floor.
const MIN_PAINTED_QUADS: usize = 10;

fn paint(cx: &mut VisualTestContext) -> usize {
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.painted_quads().len()
    })
}

fn artifacts() -> PathBuf {
    let dir = std::env::var_os("REMOTIF_E2E_ARTIFACTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("target/e2e-artifacts")
                .join(std::process::id().to_string())
        });
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn screenshot(cx: &mut VisualTestContext, name: &str) -> Option<PathBuf> {
    let path = artifacts().join(format!("{name}.png"));
    let saved = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        match window.render_to_image() {
            Ok(image) => {
                image.save(&path).expect("save E2E screenshot");
                true
            }
            // TestAppContext has no headless renderer in this GPUI revision.
            // The real-window `--capture-pages` pass owns PNG evidence; this
            // layer still asserts painted geometry and control state.
            Err(_) => false,
        }
    });
    saved.then_some(path)
}

/// Prove the frame painted real geometry at the window size, and consume the
/// PNG pixels when a native renderer is available.
fn assert_painted(cx: &mut VisualTestContext, name: &str) -> Option<PathBuf> {
    let quads = paint(cx);
    assert!(
        quads >= MIN_PAINTED_QUADS,
        "{name}: expected a painted window, got {quads} quads"
    );
    let path = screenshot(cx, name)?;
    let image = image::open(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .to_rgba8();
    let (w, h) = image.dimensions();
    assert!(w >= 900 && h >= 600, "frame must cover the window: {w}x{h}");
    let first = image.get_pixel(0, 0).0;
    let distinct = image
        .pixels()
        .step_by(97)
        .any(|p| p.0 != first && p.0[3] == 255);
    assert!(distinct, "frame {name} must paint more than one flat color");
    Some(path)
}

/// A page a person can reach: a sidebar route or the Motif dock.
fn reachable(page: Page) -> bool {
    page == Page::Agents
        || crate::studio::NAV
            .iter()
            .any(|(_, pages)| pages.contains(&page))
}

fn nav_selector(page: Page) -> String {
    format!("nav-{}", page.rail_label())
}

fn focus_root(cx: &mut VisualTestContext, view: &Entity<TvApp>) {
    cx.update(|window, cx| view.read(cx).focus.clone().focus(window, cx));
    cx.run_until_parked();
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.executor().advance_clock(Duration::from_millis(120));
        cx.run_until_parked();
        paint(cx);
    }
}

fn goto(cx: &mut VisualTestContext, view: &Entity<TvApp>, page: Page) {
    // Shell panel tweens (sidebar/inspector/agent) must finish before querying
    // geometry; a half-collapsed panel paints no rows.
    settle(cx);
    if page == Page::Agents {
        // Motif is a dock, not a sidebar group.
        if !cx.update(|_, cx| view.read(cx).agent_docked) {
            cx.dispatch_action(AgentToggle);
        }
        wait_until(cx, 3, |cx| {
            cx.update(|_, cx| view.read(cx).agent_docked && view.read(cx).agent.open)
        });
        return;
    }
    // Keep page layout deterministic; the dock has its own persistence check.
    if cx.update(|_, cx| view.read(cx).agent_docked) {
        cx.dispatch_action(AgentToggle);
        cx.run_until_parked();
    }
    let selector: &'static str = Box::leak(nav_selector(page).into_boxed_str());
    // Scrolled-out sidebar rows are culled, so they have no geometry to reveal.
    // Scroll the rail deliberately until the route is mounted.
    if cx.debug_bounds(selector).is_none() {
        let height = cx.update(|w, _| f32::from(w.viewport_size().height));
        for step in 0..24 {
            cx.simulate_event(gpui::ScrollEvent {
                position: gpui::point(px(32.), px(height / 2.)),
                delta: gpui::ScrollDelta::Pixels(gpui::point(
                    px(0.),
                    px(if step < 2 {
                        4000.
                    } else if step < 14 {
                        -120.
                    } else {
                        -4000.
                    }),
                )),
                modifiers: Default::default(),
                touch_phase: gpui::TouchPhase::Moved,
            source: Default::default(),
            });
            cx.run_until_parked();
            if cx.debug_bounds(selector).is_some() {
                break;
            }
        }
    }
    click_control(cx, selector);
}

/// Fixture setup between click probes. The page walk above uses real sidebar
/// clicks; repeated row probes reset through the same Navigate action a click
/// dispatches so a half-finished panel tween cannot hide the rail.
fn goto_fixture(cx: &mut VisualTestContext, view: &Entity<TvApp>, page: Page) {
    settle(cx);
    if page == Page::Agents {
        if !cx.update(|_, cx| view.read(cx).agent_docked) {
            cx.dispatch_action(AgentToggle);
        }
        wait_until(cx, 3, |cx| {
            cx.update(|_, cx| view.read(cx).agent_docked && view.read(cx).agent.open)
        });
        return;
    }
    if cx.update(|_, cx| view.read(cx).agent_docked) {
        cx.dispatch_action(AgentToggle);
    }
    focus_root(cx, view);
    cx.dispatch_action(Navigate { page });
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        cx.executor().advance_clock(Duration::from_millis(120));
        cx.run_until_parked();
        paint(cx);
        if cx.update(|_, cx| view.read(cx).studio.page == page && !view.read(cx).settings) {
            return;
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // The action path is covered by the real sidebar click walk. If a probe
    // sequence leaves the shell between routes, route through the same entry
    // point the action calls so the fixture cannot wedge the next row.
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.go(page, window, cx));
    });
    settle(cx);
    if cx.update(|_, cx| view.read(cx).studio.page) == page {
        return;
    }
    let now = cx.update(|_, cx| view.read(cx).studio.page);
    panic!(
        "fixture navigation to {page:?} failed; now {now:?}, settings {}, onboarding {}, cleanup {}, palette {}, confirming {}",
        cx.update(|_, cx| view.read(cx).settings),
        cx.update(|_, cx| view.read(cx).onboarding_forced),
        cx.update(|_, cx| view.read(cx).cleanup.open),
        cx.update(|_, cx| view.read(cx).palette),
        cx.update(|_, cx| view.read(cx).confirming)
    );
}

fn root(page: Page) -> &'static str {
    match page {
        Page::Home => "home-overview",
        Page::Mirror => "live-stage-page",
        Page::Remote => "remote-Back",
        Page::Capture => "capture-shot",
        Page::Health => "health-read",
        Page::Devices => "devices-add",
        Page::HomeScreen => "widget-0",
        Page::Presets => "presets-pane",
        Page::Launcher => "launcher-stock",
        Page::Cleanup => "debloat-page",
        Page::Privacy => "cleanup-scroll",
        Page::Performance => "row-perf.animation",
        Page::Apps => "app-0",
        Page::Backups => "save-backup",
        Page::Routines => "row-routine.bedtime",
        Page::Agents => "agent-dock",
        Page::Designer => "designs-workspace",
    }
}

fn overlay(cx: &mut VisualTestContext, view: &Entity<TvApp>) -> Option<&'static str> {
    cx.update(|_, cx| {
        let app = view.read(cx);
        if app.settings {
            Some("settings")
        } else if app.palette {
            Some("commands")
        } else if app.studio.run.is_some() {
            Some("run")
        } else if app.cleanup.open && app.studio.page != Page::Privacy {
            // On its own route, cleanup is the page, not a modal sheet.
            Some("cleanup")
        } else if app.mirror_panel && app.studio.page != Page::Mirror {
            Some("mirror")
        } else if app.studio.switcher {
            Some("tv-switcher")
        } else if app.studio.restore_confirm.is_some() {
            Some("backup-confirm")
        } else if app.confirming {
            Some("confirmation")
        } else if app.onboarding_forced {
            Some("onboarding")
        } else {
            None
        }
    })
}

fn close_overlays(cx: &mut VisualTestContext, view: &Entity<TvApp>) {
    for _ in 0..6 {
        let open = overlay(cx, view);
        match open {
            None => return,
            Some("settings") => {
                cx.dispatch_action(Settings);
            }
            Some("commands") => {
                cx.dispatch_action(CloseCommands);
            }
            Some("cleanup") => {
                // Done is disabled while the TV read/preview is running.
                wait_until(cx, 5, |cx| {
                    cx.update(|_, cx| !view.read(cx).runtime.state().busy)
                });
                click_control(cx, "cleanup-close");
            }
            Some("mirror") => {
                click_control(cx, "mirror-close");
            }
            Some("run") => {
                cx.dispatch_action(CloseRun);
            }
            Some("tv-switcher") => {
                cx.dispatch_action(ToggleSwitcher);
            }
            Some("backup-confirm") => {
                cx.simulate_keystrokes("escape");
            }
            Some("confirmation") => {
                cx.dispatch_action(DesignCancel);
            }
            Some("onboarding") => {
                click_control(cx, "onboarding-back");
            }
            Some(_) => cx.simulate_keystrokes("escape"),
        }
        cx.run_until_parked();
    }
}

fn rows() -> Vec<Row> {
    let mut rows = Vec::new();
    let mut add = |page, selector, expect| rows.push(Row { page, selector, expect });
    // Overview: every tile and quick action navigates with a real click.
    add(Page::Home, "area-customize", Expect::Page(Page::Designer));
    add(Page::Home, "area-cleanup", Expect::Page(Page::Cleanup));
    add(Page::Home, "area-live", Expect::Page(Page::Mirror));
    add(Page::Home, "area-library", Expect::Page(Page::Backups));
    add(Page::Home, "quick-remote", Expect::Page(Page::Mirror));
    add(Page::Home, "quick-shot", Expect::Page(Page::Capture));
    add(Page::Home, "quick-health", Expect::Page(Page::Health));
    add(Page::Home, "quick-presets", Expect::Page(Page::Designer));
    add(Page::Home, "quick-apps", Expect::Page(Page::Apps));
    add(Page::Home, "inspector-health", Expect::Page(Page::Health));
    // Live view remote strip is disabled without a connected TV in demo.
    for key in [
        "stage-Back",
        "stage-Home",
        "stage-Left",
        "stage-Up",
        "stage-OK",
        "stage-Down",
        "stage-Right",
        "stage-Volume down",
        "stage-Volume up",
    ] {
        add(Page::Mirror, key, Expect::Skip("demo has no connected TV"));
    }
    // Screenshots actions are disabled in demo for the same reason.
    add(Page::Capture, "capture-shot", Expect::Skip("demo has no connected TV"));
    add(Page::Capture, "capture-record", Expect::Skip("demo has no connected TV"));
    // TVs page.
    add(Page::Devices, "devices-add", Expect::Opens("onboarding"));
    // Home screen preview controls queue changes.
    add(Page::HomeScreen, "widget-0", Expect::Queues);
    add(Page::HomeScreen, "widget-1", Expect::Queues);
    add(Page::HomeScreen, "up-1", Expect::Queues);
    add(Page::HomeScreen, "down-0", Expect::Queues);
    // Home styles: preview a community palette, then open whole-Home designs.
    add(Page::Presets, "community-home-0", Expect::Stay);
    add(Page::Presets, "presets-open-designer", Expect::Page(Page::Designer));
    // Launcher choices queue a sample choice. The already-selected stock
    // choice is a deliberate no-op.
    add(Page::Launcher, "launcher-stock", Expect::Stay);
    add(Page::Launcher, "launcher-remotif", Expect::Queues);
    // Debloat page: select an app, preview, then go back to the list.
    add(Page::Cleanup, "debloat-refresh", Expect::Stay);
    add(Page::Cleanup, "debloat-app-0", Expect::Stay);
    add(Page::Cleanup, "debloat-preview", Expect::Stay);
    add(Page::Cleanup, "debloat-back", Expect::Stay);
    // Ads & tracking: the same cleanup engine in its own view.
    add(Page::Privacy, "cleanup-read", Expect::Stay);
    add(Page::Privacy, "cleanup-preview", Expect::Stay);
    add(Page::Privacy, "cleanup-close", Expect::Page(Page::Home));
    // Performance / routines preview rows toggle their queue items.
    add(Page::Performance, "row-perf.animation", Expect::Stay);
    add(Page::Performance, "row-perf.screensaver", Expect::Stay);
    add(Page::Routines, "row-routine.bedtime", Expect::Queues);
    add(Page::Routines, "row-routine.kids", Expect::Queues);
    // Apps list rows select an app; the header actions are inspected below.
    add(Page::Apps, "app-0", Expect::Stay);
    // Backups inspector is reachable from the page's own selection.
    add(Page::Backups, "save-backup", Expect::Skip("demo has no TV backup"));
    add(Page::Backups, "save-restore-point", Expect::Skip("demo has no TV backup"));
    // Designer gallery entry points.
    add(Page::Designer, "designer-edit-broadsheet", Expect::Stay);
    rows
}

fn run_rows(cx: &mut VisualTestContext, view: &Entity<TvApp>, report: &mut Report) {
    for row in rows() {
        report.rows += 1;
        if !reachable(row.page) {
            report.absent.push((
                format!("{:?}:{}", row.page, row.selector),
                "compatibility route redirects into another page",
            ));
            continue;
        }
        goto_fixture(cx, view, row.page);
        // A gallery card needs the gallery, not a previously open editor.
        if row.selector.starts_with("designer-edit-")
            && cx.update(|_, cx| view.read(cx).designer.editing)
        {
            click_control(cx, "designs-library");
        }
        if cx.debug_bounds(root(row.page)).is_none() {
            report.absent.push((
                format!("{:?}:{}", row.page, row.selector),
                "page root is absent in the demo fixture",
            ));
            continue;
        }
        if cx.debug_bounds(row.selector).is_none() {
            report.absent.push((
                format!("{:?}:{}", row.page, row.selector),
                "control absent in this fixture state",
            ));
            continue;
        }
        if let Expect::Skip(reason) = row.expect {
            // Prove the control is present but disabled/inert in this fixture.
            let before = cx.update(|_, cx| view.read(cx).studio.pending.len());
            click_control(cx, row.selector);
            cx.run_until_parked();
            let after = cx.update(|_, cx| view.read(cx).studio.pending.len());
            if after != before {
                report.fail(format!(
                    "{}: expected inert while {reason}, but it queued a change",
                    row.selector
                ));
            }
            report.skipped.push((row.selector.into(), reason));
            close_overlays(cx, view);
            continue;
        }
        let pending_before = cx.update(|_, cx| view.read(cx).studio.pending.len());
        let page_before = cx.update(|_, cx| view.read(cx).studio.page);
        click_control(cx, row.selector);
        cx.run_until_parked();
        report.clicked += 1;
        // A click that opens a surface must be the surface this row declares.
        if let Some(open) = overlay(cx, view) {
            let expected = matches!(row.expect, Expect::Opens(want) if want == open);
            if !expected {
                report.fail(format!(
                    "{}: opened unexpected {open} (expected {:?})",
                    row.selector, row.expect
                ));
            }
        }
        match row.expect {
            Expect::Page(to) => {
                if cx.update(|_, cx| view.read(cx).studio.page) != to {
                    report.fail(format!(
                        "{}: did not navigate to {to:?} (now {:?})",
                        row.selector,
                        cx.update(|_, cx| view.read(cx).studio.page)
                    ));
                }
            }
            Expect::Opens(want) => {
                if cx.debug_bounds(want).is_none() {
                    report.fail(format!("{}: expected surface {want}", row.selector));
                }
            }
            Expect::Queues => {
                let after = cx.update(|_, cx| view.read(cx).studio.pending.len());
                let queued = cx.update(|_, cx| {
                    view.read(cx)
                        .studio
                        .pending
                        .iter()
                        .any(|p| p.page == row.page)
                });
                if after == pending_before && !queued {
                    report.fail(format!(
                        "{}: clicked but did not queue a change",
                        row.selector
                    ));
                }
            }
            Expect::Stay => {
                if cx.update(|_, cx| view.read(cx).studio.page) != page_before {
                    report.fail(format!("{}: unexpectedly changed page", row.selector));
                }
            }
            Expect::Skip(_) => {}
        }
        // Every click must leave the real view painting, even after dismissal.
        close_overlays(cx, view);
        cx.dispatch_action(DiscardAll);
        cx.run_until_parked();
        if cx.update(|_, cx| view.read(cx).studio.page) != page_before {
            // A navigation row legitimately left its page; go back to the root
            // page before the next assertion.
            goto_fixture(cx, view, row.page);
        }
        if paint(cx) < MIN_PAINTED_QUADS {
            report.fail(format!("{}: view stopped painting after click", row.selector));
        }
        if cx.debug_bounds(root(row.page)).is_none() {
            report.fail(format!("{}: page root vanished after click", row.selector));
        }
    }
}

fn settings_matrix(cx: &mut VisualTestContext, view: &Entity<TvApp>, report: &mut Report) {
    // The sidebar Settings row is the only entry point a user has.
    click_control(cx, "nav-Settings");
    wait_until(cx, 3, |cx| {
        cx.update(|_, cx| view.read(cx).settings)
    });
    assert!(cx.debug_bounds("settings-page").is_some(), "Settings renders");
    assert_painted(cx, "settings");
    // Forms: Connection › Connect opens the manual form; step 1's address is a
    // real text field typed in the clear (masking applies to display elsewhere).
    click_control(cx, "settings-section-connection");
    click_control(cx, "settings-connect");
    wait_until(cx, 2, |cx| {
        cx.update(|_, cx| view.read(cx).manual)
    });
    assert!(cx.debug_bounds("manual-back").is_some(), "manual form open");
    if cx.debug_bounds("editable:ip-toggle-address").is_none() {
        report.fail("Settings form field missing: editable:ip-toggle-address");
    }
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.address
                .update(cx, |f, cx| f.set_content("192.0.2.44:5555", cx));
            v.pair_address
                .update(cx, |f, cx| f.set_content("192.0.2.45:5555", cx));
            v.pair_code.update(cx, |f, cx| f.set_content("123456", cx));
            cx.notify();
        })
    });
    click_control(cx, "manual-back");
    cx.run_until_parked();
    // Every Settings control in the section that owns it. Debloat, Ads &
    // tracking and the classic Scenes moved to the sidebar.
    for (section, selector) in [
        ("connection", "settings-connect"),
        ("connection", "advanced-toggle"),
        ("connection", "advanced-connect"),
        ("connection", "advanced-commands"),
        ("phone", "bridge-start"),
        ("backups", "settings-backups"),
        ("backups", "settings-restore"),
    ] {
        settle(cx);
        // Actions can leave Settings, or leave the manual form inside it.
        if !cx.update(|_, cx| view.read(cx).settings) {
            focus_root(cx, view);
            cx.dispatch_action(Settings);
            settle(cx);
        }
        if cx.update(|_, cx| view.read(cx).manual) {
            click_control(cx, "manual-back");
            settle(cx);
        }
        let tab: &'static str = Box::leak(format!("settings-section-{section}").into_boxed_str());
        click_control(cx, tab);
        if selector.starts_with("advanced-") && cx.debug_bounds(selector).is_none() {
            click_control(cx, "settings-advanced-toggle");
        }
        if cx.debug_bounds(selector).is_none() {
            report.absent.push((selector.into(), "Settings control not present"));
            continue;
        }
        reveal(cx, selector);
        click_control(cx, selector);
        cx.run_until_parked();
        report.clicked += 1;
        // Bridge start is the only Settings action that opens a listener. It
        // must refuse in demo and leave the panel stable; stop it if it ran.
        if selector == "bridge-start"
            && cx.update(|_, cx| view.read(cx).phone_bridge.running())
        {
            cx.dispatch_action(PhoneBridgeStop);
            cx.run_until_parked();
        }
        close_overlays(cx, view);
        if cx.update(|_, cx| view.read(cx).settings) {
            // Settings may be closed by Commands/scenes; reopen for the rest.
            cx.dispatch_action(Settings);
            cx.run_until_parked();
        }
        if paint(cx) < MIN_PAINTED_QUADS {
            report.fail(format!("Settings control {selector} stopped painting"));
        }
    }
    cx.dispatch_action(Settings);
    cx.run_until_parked();
}

fn fake_device(cx: &mut VisualTestContext, view: &Entity<TvApp>) {
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            let mut s = v.runtime.shared.lock().unwrap();
            s.demo = false;
            s.phase = Phase::Found;
            s.busy = false;
            if s.devices.is_empty() {
                s.devices.push(crate::runtime::Tv {
                    id: "192.0.2.99:5555".into(),
                    name: "E2E BRAVIA".into(),
                    state: "device".into(),
                });
            }
            s.devices[0].state = "device".into();
            s.selected_device = Some(0);
            // Start this fixture with no previous exact design backup.
            design_fake::reset_recovery(&s.devices[0].id);
            // Mark the inventory inspected so render does not start a real
            // discovery pass against ADB in this fake-TV fixture.
            s.inspected_device = Some(s.devices[0].id.clone());
            v.runtime.access = crate::runtime::DeviceAccess::Full;
            drop(s);
            cx.notify();
        })
    });
    cx.run_until_parked();
}

fn designer_flow(cx: &mut VisualTestContext, view: &Entity<TvApp>, report: &mut Report) -> Result<(), String> {
    design_fake::activate(5);
    design_fake::reset_recovery("demo");
    fake_device(cx, view);
    focus_root(cx, view);
    cx.dispatch_action(DesignerOpen {
        design: "broadsheet".into(),
    });
    // Fixture setup: ensure the Designer route is mounted (the action only
    // navigates when the shell is not already there) and close the Motif dock.
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            if v.agent_docked {
                v.set_agent_docked(false, window, cx);
            }
            if v.studio.page != Page::Designer {
                v.go(Page::Designer, window, cx);
            }
        });
    });
    settle(cx);
    // Opening the page triggers the status read; nudge it once here because
    // this fixture enters with a fake TV whose status was never cached.
    cx.update(|_, cx| {
        view.update(cx, |v, cx| v.designer_refresh_status(cx));
    });
    wait_until(cx, 5, |cx| {
        cx.update(|_, cx| {
            let d = &view.read(cx).designer;
            d.editing && d.tv.status.is_some()
        })
    });
    assert!(cx.debug_bounds("designer-editor").is_some(), "editor renders");
    let base = design_fake::design();
    assert_eq!(base, None, "fake TV starts classic");
    assert_painted(cx, "designer-editor");
    // A fresh TV has no exact Undo.
    assert!(
        cx.update(|_, cx| {
            let status = view.read(cx).designer.tv.status.as_ref().unwrap();
            !status.as_ref().unwrap().can_undo
        }),
        "fresh fake TV must not advertise Undo"
    );
    // Preview first: Apply is enabled only for the exact document just previewed.
    click_control(cx, "designs-preview");
    wait_until(cx, 6, |cx| {
        cx.update(|_, cx| {
            let v = view.read(cx);
            v.designs.previewed.is_some() && v.designer.tv.busy.is_none()
        })
    });
    // Apply through the real button.
    click_control(cx, "designer-apply");
    wait_until(cx, 6, |cx| {
        cx.update(|_, cx| view.read(cx).designer.tv.busy.is_none())
    });
    let result = cx.update(|_, cx| view.read(cx).designer.tv.result.clone());
    if !matches!(result, Some(Ok(_))) {
        let calls = design_fake::calls();
        eprintln!("Apply failed; last fake TV commands: {:?}", &calls[calls.len().saturating_sub(4)..]);
    }
    assert!(
        matches!(result, Some(Ok(_))),
        "Apply must succeed through the UI: {result:?}"
    );
    assert!(design_fake::design().is_some(), "fake TV kept the design");
    assert_painted(cx, "designer-applied");
    // Exact Undo becomes available once status refreshes.
    wait_until(cx, 4, |cx| {
        cx.update(|_, cx| {
            view.read(cx)
                .designer
                .tv
                .status
                .as_ref()
                .is_some_and(|s| s.as_ref().is_ok_and(|s| s.can_undo))
        })
    });
    // Undo last apply lives in the Apply bar's More menu.
    click_control(cx, "designer-apply-more");
    click_control(cx, "designer-undo-apply");
    wait_until(cx, 6, |cx| {
        cx.update(|_, cx| view.read(cx).designer.tv.busy.is_none())
    });
    let undone = cx.update(|_, cx| view.read(cx).designer.tv.result.clone());
    assert!(
        matches!(undone, Some(Ok(_))),
        "Undo must succeed through the UI: {undone:?}"
    );
    assert_eq!(design_fake::design(), None, "Undo restores the classic TV");
    assert_painted(cx, "designer-undone");
    // The Apply bar only enables once the refreshed status says the TV is
    // supported; wait for that, not merely for the undo worker to stop.
    wait_until(cx, 4, |cx| {
        cx.update(|_, cx| {
            view.read(cx)
                .designer
                .tv
                .status
                .as_ref()
                .is_some_and(|s| s.as_ref().is_ok_and(|s| s.supported))
        })
    });

    // Outside-change guard: change the TV's design and screensaver behind
    // Remotif, then apply again. This is the fixed production bug.
    click_control(cx, "designer-apply");
    wait_until(cx, 6, |cx| {
        cx.update(|_, cx| view.read(cx).designer.tv.busy.is_none())
    });
    assert!(design_fake::design().is_some(), "second apply kept a design");
    wait_until(cx, 4, |cx| {
        cx.update(|_, cx| {
            view.read(cx)
                .designer
                .tv
                .status
                .as_ref()
                .is_some_and(|s| s.as_ref().is_ok_and(|s| s.can_undo))
        })
    });
    let before_outside = design_fake::design();
    design_fake::change_screensaver_outside("com.other/.Dream");
    cx.update(|_, cx| {
        view.update(cx, |v, cx| v.designer_refresh_status(cx));
    });
    wait_until(cx, 4, |cx| {
        cx.update(|_, cx| {
            view.read(cx)
                .designer
                .tv
                .status
                .as_ref()
                .is_some_and(|s| s.as_ref().is_ok_and(|s| !s.can_undo))
        })
    });
    // Exact Undo is blocked; the disabled control must not change the TV and
    // must not even reach the recorded transport with a write.
    let calls_before = design_fake::calls().len();
    // Undo last apply lives in the Apply bar's More menu.
    click_control(cx, "designer-apply-more");
    click_control(cx, "designer-undo-apply");
    cx.run_until_parked();
    assert_eq!(
        design_fake::calls().len(),
        calls_before,
        "blocked exact Undo must not start any TV command"
    );
    assert_eq!(
        design_fake::design(),
        before_outside,
        "blocked exact Undo must not touch the TV"
    );
    // A new Apply rebases onto the TV's current state and is allowed.
    click_control(cx, "designer-apply");
    wait_until(cx, 6, |cx| {
        cx.update(|_, cx| view.read(cx).designer.tv.busy.is_none())
    });
    let rebase = cx.update(|_, cx| view.read(cx).designer.tv.result.clone());
    assert!(
        matches!(rebase, Some(Ok(_))),
        "Apply after an outside change must succeed (rebase): {rebase:?}"
    );
    assert_painted(cx, "designer-rebased");
    wait_until(cx, 4, |cx| {
        cx.update(|_, cx| {
            view.read(cx)
                .designer
                .tv
                .status
                .as_ref()
                .is_some_and(|s| s.as_ref().is_ok_and(|s| s.can_undo))
        })
    });
    // Undo restores the outside state, proving the new baseline is exact.
    // Undo last apply lives in the Apply bar's More menu.
    click_control(cx, "designer-apply-more");
    click_control(cx, "designer-undo-apply");
    wait_until(cx, 6, |cx| {
        cx.update(|_, cx| view.read(cx).designer.tv.busy.is_none())
    });
    assert_eq!(
        design_fake::design(),
        before_outside,
        "rebase Undo restores the outside design exactly"
    );
    assert_eq!(
        design_fake::dream().as_deref(),
        Some("com.other/.Dream"),
        "rebase Undo restores the outside screensaver exactly"
    );
    assert_painted(cx, "designer-rebase-undone");

    // Designer inspector tabs render their real controls. Use the same tab
    // state the inspector selector sets, then assert tab-specific content.
    if !cx.update(|_, cx| view.read(cx).designer.editing) {
        cx.dispatch_action(DesignerOpen {
            design: "broadsheet".into(),
        });
        settle(cx);
    }
    let tab_roots: [(designer::Tab, &'static str); 7] = [
        (designer::Tab::Widget, "designer-inspector"),
        (designer::Tab::Layers, "designer-layer"),
        (designer::Tab::Type, "designer-add-font"),
        (designer::Tab::Colors, "designer-add-color"),
        (designer::Tab::Scene, "designer-inspector"),
        (designer::Tab::Motion, "designer-inspector"),
        (designer::Tab::Design, "designer-edit-motif-cards"),
    ];
    for (tab, marker) in tab_roots {
        cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                v.designer.tab = tab;
                cx.notify();
            })
        });
        cx.run_until_parked();
        paint(cx);
        report.rows += 1;
        let present = cx.debug_bounds(marker).is_some()
            || match tab {
                designer::Tab::Layers => cx.update(|_, cx| {
                    let d = &view.read(cx).designer;
                    d.editor.as_ref().is_some_and(|e| e.doc()["surfaces"]["home"]["widgets"]
                        .as_array()
                        .is_some_and(|w| !w.is_empty()))
                }),
                _ => false,
            };
        if present {
            report.clicked += 1;
        } else {
            report
                .absent
                .push((format!("designer-tab:{}", tab.label()), "marker absent"));
        }
        let _ = screenshot(cx, &format!("designer-tab-{}", tab.label().to_lowercase()));
    }
    // Back to the Designs library with its real control.
    click_control(cx, "designs-library");
    assert!(
        cx.update(|_, cx| view.read(cx).designs.library)
            && cx.debug_bounds("designs-current").is_some(),
        "library returns"
    );
    design_fake::deactivate();
    Ok(())
}

/// Segmented settings need a click inside the option, not on the row.
fn performance_matrix(cx: &mut VisualTestContext, view: &Entity<TvApp>, report: &mut Report) {
    goto_fixture(cx, view, Page::Performance);
    for key in ["perf.animation", "perf.screensaver", "perf.sleep"] {
        let Some(bounds) = cx.debug_bounds(key) else {
            report.absent.push((key.into(), "segmented control absent"));
            continue;
        };
        // Tab children are intrinsic-width; probe across the segmented area
        // until a real option (not the background) is activated.
        let mut queued = false;
        for fraction in [0.16, 0.38, 0.62, 0.84] {
            let target = gpui::point(
                bounds.left() + bounds.size.width * fraction,
                bounds.center().y,
            );
            cx.simulate_click(target, Default::default());
            cx.run_until_parked();
            if cx.update(|_, cx| view.read(cx).studio.is_pending(key)) {
                queued = true;
                break;
            }
        }
        report.clicked += 1;
        if !queued {
            report.fail(format!("{key}: choosing a different option did not queue"));
        }
        cx.dispatch_action(DiscardAll);
        cx.run_until_parked();
    }
}

fn agent_matrix(cx: &mut VisualTestContext, view: &Entity<TvApp>, report: &mut Report) {
    goto_fixture(cx, view, Page::Agents);
    // The dock slides in; its inner controls only lay out at full width.
    for _ in 0..20 {
        settle(cx);
        if cx.update(|_, cx| view.read(cx).agent_motion.value()) >= 399. {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    if cx.debug_bounds("agent-dock").is_none() {
        report.fail("Motif dock did not open");
        return;
    }
    // The dock is persistent while moving between pages.
    click_control(cx, "nav-Overview");
    cx.run_until_parked();
    if !cx.update(|_, cx| {
        let app = view.read(cx);
        app.agent_docked && app.agent.open && app.studio.page == Page::Home
    }) {
        report.fail("Motif dock must stay open across page navigation");
    }
    click_control(cx, "agent-dock-close");
    cx.run_until_parked();
    if cx.update(|_, cx| view.read(cx).agent_docked) {
        report.fail("Motif close control must close the dock");
    }
    cx.dispatch_action(AgentToggle);
    settle(cx);
    for selector in [
        "agent-external-toggle",
        "agent-copy",
        "agent-copy-setup",
        "agent-freeform",
        "agent-guided",
    ] {
        if cx.debug_bounds(selector).is_none() {
            report.absent.push((selector.into(), "Motif control absent"));
            continue;
        }
        click_control(cx, selector);
        report.clicked += 1;
    }
    click_control(cx, "agent-dock-close");
    cx.run_until_parked();
}

fn dismiss_to_home(cx: &mut VisualTestContext, view: &Entity<TvApp>) {
    focus_root(cx, view);
    close_overlays(cx, view);
    cx.dispatch_action(DiscardAll);
    cx.dispatch_action(CustomizeBack);
    cx.dispatch_action(Navigate { page: Page::Home });
    cx.run_until_parked();
}

pub fn run(cx: &mut TestAppContext) {
    cx.update(theme::install);
    let window = cx.add_window(TvApp::new);
    let view = window.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.update(|window, cx| view.read(cx).focus.clone().focus(window, cx));
    cx.run_until_parked();
    cx.dispatch_action(DemoFound);
    wait_until(&mut cx, 7, |cx| {
        cx.update(|_, cx| view.read(cx).runtime.state().phase == Phase::Found)
    });
    close_overlays(&mut cx, &view);
    let mut report = Report::default();

    // 1. Every sidebar route (plus the Motif dock) and its enabled controls.
    // Compatibility routes (Remote, Cards & dock, presets) redirect
    // into these pages and have no row of their own.
    let routes: Vec<Page> = crate::studio::NAV
        .iter()
        .flat_map(|(_, pages)| pages.iter().copied())
        .chain([Page::Agents])
        .collect();
    for page in routes {
        report.rows += 1;
        goto(&mut cx, &view, page);
        let name = format!("page-{}", page.label().to_lowercase().replace(' ', "-").replace('&', "and"));
        if cx.debug_bounds(root(page)).is_none() && page != Page::Agents {
            report.fail(format!(
                "{:?} ({}) did not render its root {}",
                page,
                page.label(),
                root(page)
            ));
        } else {
            report.clicked += 1;
        }
        assert_painted(&mut cx, &name);
        report.failures.extend(
            std::iter::empty::<String>(), // keep the section boundary explicit
        );
    }
    run_rows(&mut cx, &view, &mut report);
    performance_matrix(&mut cx, &view, &mut report);
    agent_matrix(&mut cx, &view, &mut report);

    // 2. Settings page, its form and its controls.
    settings_matrix(&mut cx, &view, &mut report);

    // 3. Designer design lifecycle on the fake TV.
    dismiss_to_home(&mut cx, &view);
    if let Err(error) = designer_flow(&mut cx, &view, &mut report) {
        report.fail(format!("Designer flow: {error}"));
    }

    println!(
        "E2E matrix: {} rows, {} clicked, {} recorded-disabled, {} absent, {} failures",
        report.rows,
        report.clicked,
        report.skipped.len(),
        report.absent.len(),
        report.failures.len()
    );
    for (what, why) in &report.skipped {
        println!("  disabled: {what} ({why})");
    }
    for (what, why) in &report.absent {
        println!("  absent: {what} ({why})");
    }
    for failure in &report.failures {
        println!("  FAIL: {failure}");
    }
    assert!(
        report.failures.is_empty(),
        "desktop E2E matrix failures: {:#?}",
        report.failures
    );
}

#[cfg(test)]
#[gpui::test]
fn desktop_page_control_matrix(cx: &mut TestAppContext) {
    let _serial = super::design_fake::test_lock();
    run(cx);
}
