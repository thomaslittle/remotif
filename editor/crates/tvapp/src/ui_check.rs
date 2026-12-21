//! One focused native action flow; no device access or changes.
use super::{TvApp, actions::*, runtime::Phase, theme};
use gpui::{Entity, Focusable, TestAppContext, VisualTestContext, px, size};
use std::time::{Duration, Instant};
// GPUI simulate_keystrokes dispatches keydown only. Buttons activate on release.
fn press(cx: &mut VisualTestContext, key: &str) {
    cx.simulate_keystrokes(key);
    let keystroke = cx.update(|_, app| {
        gpui::Keystroke::parse_with_os(key, app.platform_info().os).unwrap()
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
    cx.run_until_parked();
}
/// Open Motif and paint until its dock exists. The panel width eases in real
/// time, so sleeping without a paint can sample the tween at zero.
fn open_agent_dock(cx: &mut VisualTestContext) {
    cx.dispatch_action(AgentOpen);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
        if cx.debug_bounds("agent-dock").is_some() {
            return;
        }
        assert!(Instant::now() < deadline, "Motif dock did not paint");
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn wait_for(cx: &mut VisualTestContext, view: &Entity<TvApp>, phase: Phase) {
    let deadline = Instant::now() + Duration::from_secs(7);
    loop {
        cx.run_until_parked();
        if cx.update(|_, cx| view.read(cx).runtime.state().phase) == phase {
            return;
        }
        assert!(Instant::now() < deadline, "demo phase {phase:?} timed out");
        std::thread::sleep(Duration::from_millis(25));
    }
}
fn palette_run(cx: &mut VisualTestContext, query: &str) {
    cx.simulate_keystrokes("ctrl-k");
    cx.run_until_parked();
    // Bezel maps Select All to Cmd+A on macOS; Ctrl+A moves to line start there.
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    cx.simulate_input(query);
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}
/// Scroll a page's own container until the control is not under the titlebar
/// or footer. A short window must still reach every enabled control; if it
/// cannot, that is a real layout failure and the assertion below reports it.
pub(super) fn reveal(cx: &mut VisualTestContext, selector: &'static str) {
    let mut bounds = cx.debug_bounds(selector).expect(selector);
    let height = cx.update(|w, _| f32::from(w.viewport_size().height));
    for _ in 0..8 {
        if f32::from(bounds.top()) >= 40. && f32::from(bounds.bottom()) <= height - 64. {
            return;
        }
        cx.simulate_event(gpui::ScrollEvent {
            position: gpui::point(px(420.), px(height / 2.)),
            delta: gpui::ScrollDelta::Pixels(gpui::point(
                px(0.),
                px(if f32::from(bounds.top()) < 40. {
                    600.
                } else {
                    -600.
                }),
            )),
            modifiers: Default::default(),
            touch_phase: gpui::TouchPhase::Moved,
            source: Default::default(),
        });
        cx.run_until_parked();
        bounds = cx.debug_bounds(selector).expect(selector);
    }
    // Horizontal strips (the Presets design shelf) scroll sideways.
    let width = cx.update(|w, _| f32::from(w.viewport_size().width));
    for _ in 0..8 {
        if f32::from(bounds.left()) >= 220. && f32::from(bounds.right()) <= width - 16. {
            return;
        }
        cx.simulate_event(gpui::ScrollEvent {
            // Scroll over the visible part of the strip; an off-screen card's
            // center would deliver the wheel outside the window.
            position: gpui::point(
                px(f32::from(bounds.center().x).clamp(240., width - 80.)),
                px(f32::from(bounds.center().y).clamp(60., height - 80.)),
            ),
            delta: gpui::ScrollDelta::Pixels(gpui::point(
                px(if f32::from(bounds.left()) < 220. {
                    500.
                } else {
                    -500.
                }),
                px(0.),
            )),
            modifiers: Default::default(),
            touch_phase: gpui::TouchPhase::Moved,
            source: Default::default(),
        });
        cx.run_until_parked();
        bounds = cx.debug_bounds(selector).expect(selector);
    }
}
pub(super) fn click_control(cx: &mut VisualTestContext, selector: &'static str) {
    cx.run_until_parked();
    let mut bounds = cx.debug_bounds(selector).expect(selector);
    if !selector.starts_with("nav-") && !selector.starts_with("agent-") {
        reveal(cx, selector);
        bounds = cx.debug_bounds(selector).expect(selector);
    }
    if selector.starts_with("nav-") {
        let height = cx.update(|w, _| f32::from(w.viewport_size().height));
        if f32::from(bounds.bottom()) > height - 88. || f32::from(bounds.top()) < 40. {
            cx.simulate_event(gpui::ScrollEvent {
                position: gpui::point(px(32.), px(height - 140.)),
                delta: gpui::ScrollDelta::Pixels(gpui::point(
                    px(0.),
                    px(if f32::from(bounds.top()) < 40. {
                        2000.
                    } else {
                        -2000.
                    }),
                )),
                modifiers: Default::default(),
                touch_phase: gpui::TouchPhase::Moved,
            source: Default::default(),
            });
            cx.run_until_parked();
            bounds = cx.debug_bounds(selector).expect(selector);
        }
        // Settings is pinned above the 32px status bar and cannot scroll, so it
        // only has to stay inside the viewport; scrollable rows keep the wider
        // bottom margin used to reveal rows under the shell footer.
        let bottom_limit = if selector == "nav-Settings" {
            height - 32.
        } else {
            height - 64.
        };
        assert!(
            f32::from(bounds.top()) >= 40. && f32::from(bounds.bottom()) <= bottom_limit,
            "sidebar control must be visibly reachable: {selector}"
        );
    }
    if selector.starts_with("agent-") {
        let height = cx.update(|w, _| f32::from(w.viewport_size().height));
        if bounds.top() < px(40.) || bounds.bottom() > px(height - 64.) {
            let workspace = cx.debug_bounds("agent-dock").expect("Agent panel");
            // Use the panel padding so the nested conversation scroller
            // cannot consume the wheel intended for the external-agent footer.
            cx.simulate_event(gpui::ScrollEvent {
                position: gpui::point(workspace.left() + px(4.), px(height - 100.)),
                delta: gpui::ScrollDelta::Pixels(gpui::point(
                    px(0.),
                    px(if bounds.top() < px(40.) {
                        2000.
                    } else {
                        -2000.
                    }),
                )),
                modifiers: Default::default(),
                touch_phase: gpui::TouchPhase::Moved,
            source: Default::default(),
            });
            cx.run_until_parked();
            bounds = cx.debug_bounds(selector).expect(selector);
        }
        assert!(
            bounds.top() >= px(40.) && bounds.bottom() <= px(height - 60.),
            "Agent control must be visibly reachable: {selector}: {bounds:?} viewport={height}"
        );
    }
    cx.simulate_click(bounds.center(), Default::default());
    cx.run_until_parked();
}
fn scroll_inspector(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.simulate_event(gpui::ScrollEvent {
        position: gpui::point(px(1050.), px(560.)),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-1600.))),
        modifiers: Default::default(),
        touch_phase: gpui::TouchPhase::Moved,
            source: Default::default(),
    });
    cx.run_until_parked();
}
fn privacy_journey(cx: &mut VisualTestContext, view: &Entity<TvApp>) {
    fn shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
        cx.run_until_parked();
        cx.debug_bounds(selector).is_some()
    }
    #[track_caller]
    fn hidden(cx: &mut VisualTestContext) {
        for selector in [
            "ip-toggle-titlebar",
            "ip-toggle-found",
            "privacy-text:••••••••",
            "privacy-text:192.0.2.44:5555",
            "privacy-text:[2001:db8::44]:5555",
            "privacy-text:Connected 198.51.100.12:5555",
            "privacy-text:Log:198.51.100.12:5555 ready",
        ] {
            assert!(
                !shown(cx, selector),
                "address/control outside Connection: {selector}"
            );
        }
    }
    fn tooltip(cx: &mut VisualTestContext, expected: &'static str) {
        let eye = cx.debug_bounds("ip-toggle-settings").unwrap();
        cx.simulate_mouse_move(eye.center(), None, Default::default());
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert!(
            cx.debug_bounds(expected).is_some(),
            "actual eye tooltip: {expected}"
        );
        cx.simulate_mouse_move(gpui::point(px(700.), px(40.)), None, Default::default());
        cx.run_until_parked();
    }
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.address
                .update(cx, |field, cx| field.set_content("192.0.2.44:5555", cx));
            v.pair_address.update(cx, |field, cx| {
                field.set_content("[2001:db8::44]:37123", cx)
            });
            v.toast = Some(("Connected 198.51.100.12:5555".into(), Instant::now()));
            let mut state = v.runtime.shared.lock().unwrap();
            state.devices[0].name = "TV /backup/192.0.2.44:5555.json".into();
            cx.notify();
        })
    });
    hidden(cx);
    assert!(shown(cx, "privacy-text:Connected TV"));
    cx.simulate_keystrokes("ctrl-,");
    // Settings opens on Appearance; the TV address lives under Connection.
    click_control(cx, "settings-section-connection");
    assert!(shown(cx, "connection-address-blurred"));
    tooltip(cx, "tooltip:Show IP");
    let eye = cx
        .debug_bounds("ip-toggle-settings")
        .expect("Connection eye");
    assert_eq!(eye.size, size(px(28.), px(28.)));
    cx.simulate_click(eye.center(), Default::default());
    assert!(shown(cx, "privacy-text:192.0.2.44:5555"));
    assert!(
        shown(cx, "privacy-text:Connected TV"),
        "Settings reveal cannot reveal toast"
    );
    tooltip(cx, "tooltip:Hide IP");
    press(cx, "space");
    hidden(cx);
    assert!(shown(cx, "connection-address-blurred"));
    press(cx, "enter");
    assert!(shown(cx, "privacy-text:192.0.2.44:5555"));
    // Dismissing revealed Settings through Commands must require a fresh reveal.
    cx.dispatch_action(AdvancedMode);
    cx.simulate_keystrokes("ctrl-k");
    assert!(shown(cx, "commands-pane"));
    // macOS text fields bind ctrl-k to delete-to-line-end (emacs), and that
    // focused-field binding wins over the app's Commands chord, so drive the
    // same dismissal action the chord maps to instead of the raw chord. This is
    // the app path Windows and Linux already take through the chord.
    cx.dispatch_action(Commands);
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| {
            let app = view.read(cx);
            !app.settings && !app.palette && !app.ip_privacy.revealed
        }),
        "Commands dismissal must discard the Settings disclosure"
    );
    hidden(cx);
    // Reopen with the actual titlebar Settings button, located by its bounds so
    // a macOS traffic-light layout cannot shift the click off the target.
    click_control(cx, "nav-Settings");
    assert!(shown(cx, "connection-address-blurred"));
    hidden(cx);
    click_control(cx, "ip-toggle-settings");
    assert!(shown(cx, "privacy-text:192.0.2.44:5555"));
    cx.dispatch_action(AdvancedMode);
    cx.simulate_keystrokes("escape");
    hidden(cx);
    cx.dispatch_action(Customize);
    hidden(cx);
    cx.simulate_keystrokes("ctrl-,");
    hidden(cx);
    assert!(shown(cx, "connection-address-blurred"));
    click_control(cx, "settings-connect");
    // Manual connect step 1 types the address in the clear (masking applies to
    // display elsewhere); pairing appears only when the TV shows a code.
    assert!(shown(cx, "editable:ip-toggle-address"));
    assert!(!shown(cx, "editable:ip-toggle-pair-address"));
    assert_eq!(
        cx.update(|_, cx| view.read(cx).address.read(cx).content().to_string()),
        "192.0.2.44:5555"
    );
    assert_eq!(
        cx.update(|_, cx| view.read(cx).pair_address.read(cx).content().to_string()),
        "[2001:db8::44]:37123"
    );
    click_control(cx, "manual-back");
    hidden(cx);
    click_control(cx, "ip-toggle-settings");
    assert!(shown(cx, "privacy-text:192.0.2.44:5555"));
    // A new selected TV resets disclosure even at the same array index.
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            let mut state = v.runtime.shared.lock().unwrap();
            state.devices[0].id = "[2001:db8::44]:5555".into();
            state.devices[0].name = "IPv6 TV".into();
            state.inspected_device = Some("[2001:db8::44]:5555".into());
            state.phase = Phase::Done;
            state.status = "Saved /backup/[2001:db8::44]:5555.json".into();
            state.detail = "Log:198.51.100.12:5555 ready".into();
            v.advanced = true;
            cx.notify();
        })
    });
    hidden(cx);
    assert!(shown(cx, "connection-address-blurred"));
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().devices[0].id.clone()),
        "[2001:db8::44]:5555"
    );
    click_control(cx, "ip-toggle-settings");
    assert!(shown(cx, "privacy-text:[2001:db8::44]:5555"));
    cx.simulate_keystrokes("escape");
    cx.dispatch_action(CustomizeBack);
    hidden(cx);
    assert!(shown(cx, "privacy-text:Saved /backup/TV.json"));
    assert!(shown(cx, "privacy-text:Log:TV ready"));
    let fresh = cx.add_window(TvApp::new);
    let fresh_view = fresh.root(cx).unwrap();
    assert!(!cx.update(|_, cx| fresh_view.read(cx).ip_privacy.revealed));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.manual = false;
            v.settings = false;
            v.advanced = false;
            v.toast = None;
            v.address.update(cx, |f, cx| f.clear(cx));
            v.pair_address.update(cx, |f, cx| f.clear(cx));
            v.focus.focus(w, cx);
            cx.notify();
        })
    });
    cx.dispatch_action(DemoFound);
    cx.run_until_parked();
    assert!(!cx.update(|_, cx| view.read(cx).ip_privacy.revealed));
    println!(
        "Privacy journey passed: name-only main UI; actual glyph texture and 28px/16px Connection eye; pointer/Space/Enter/tooltips; Manual address/pairing preserved; Settings-only reveal, IPv6/device/window reset and status/detail/toast sanitization."
    );
}
/// Real sidebar, tray and run-sheet routes for the persistent shell. Preview
/// data only; nothing reaches a TV.
fn shell_journey(cx: &mut VisualTestContext, view: &Entity<TvApp>) {
    fn settle(cx: &mut VisualTestContext) {
        std::thread::sleep(Duration::from_millis(2700));
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
    let baseline = |cx: &mut VisualTestContext, key: &str| {
        cx.update(|_, cx| view.read(cx).studio.baseline(key))
    };
    let pending =
        |cx: &mut VisualTestContext| cx.update(|_, cx| view.read(cx).studio.pending.len());
    // The earlier journey left its cleanup plan queued; start from an empty tray.
    cx.dispatch_action(DiscardAll);
    cx.run_until_parked();
    assert!(cx.update(|_, cx| {
        view.read(cx)
            .queue(&view.read(cx).runtime.state())
            .is_empty()
    }));
    // Task18: edit the actual queued Customize plan, then retain exact mixed
    // Undo through another controller's genuine worker and wrong-TV refusals.
    let before_mixed = cx.update(|_, cx| view.read(cx).runtime.state());
    cx.dispatch_action(Navigate {
        page: super::studio::Page::Home,
    });
    cx.dispatch_action(Customize);
    click_control(cx, "queue-cleanup");
    cx.dispatch_action(Navigate {
        page: super::studio::Page::Routines,
    });
    click_control(cx, "tray-toggle");
    click_control(cx, "tray-edit-0");
    let pencil_correct = cx.update(|_, cx| {
        let v = view.read(cx);
        v.customize && !v.debloat_open && v.studio.cleanup_queued
    });
    println!("TASK18 cleanup pencil reaches Customize, not independent Debloat: {pencil_correct}");

    // Return through mounted navigation even on the unfixed RED route.
    cx.dispatch_action(Navigate {
        page: super::studio::Page::Routines,
    });
    click_control(cx, "row-routine.kids");
    let local_before = baseline(cx, "routine.kids");
    click_control(cx, "tray-apply");
    cx.dispatch_action(ConfirmApply);
    wait_for(cx, view, Phase::Done);
    settle(cx);
    click_control(cx, "run-close");
    let exact_undo = cx.update(|_, cx| view.read(cx).studio.undo.clone().expect("mixed run Undo"));
    let exact_backup = exact_undo.0.backup.clone().expect("exact run backup");
    assert!(exact_undo.0.real && exact_undo.0.items.iter().any(|item| !item.real));
    let local_applied = baseline(cx, "routine.kids");
    assert_ne!(local_applied, local_before);
    cx.update(|_, cx| {
        view.read(cx)
            .runtime
            .shared
            .lock()
            .unwrap()
            .debloat
            .inventory = None;
    });
    let gate = std::sync::Arc::new([
        std::sync::atomic::AtomicBool::new(false),
        std::sync::atomic::AtomicBool::new(false),
    ]);
    *super::debloat_fake::READ_GATE.lock().unwrap() = Some(gate.clone());
    cx.dispatch_action(Navigate {
        page: super::studio::Page::Cleanup,
    });
    cx.run_until_parked();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !gate[0].load(std::sync::atomic::Ordering::SeqCst) {
        assert!(
            Instant::now() < deadline,
            "actual Debloat worker reaches read gate"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().debloat.reading));
    assert!(
        !cx.update(|_, cx| view.read(cx).runtime.state().busy),
        "background reads keep other controls available"
    );
    // A genuine mutation still reserves the exact Undo while the read is held.
    cx.update(|_, cx| view.read(cx).runtime.shared.lock().unwrap().busy = true);
    assert!(cx.debug_bounds("debloat-refresh").is_some());
    click_control(cx, "toast-undo");
    cx.dispatch_action(UndoLast); // Handler must also refuse a stale/programmatic activation.
    cx.run_until_parked();
    let busy_preserved = cx.update(|_, cx| {
        let v = view.read(cx);
        v.studio
            .undo
            .as_ref()
            .is_some_and(|(undo, _)| undo.backup.as_ref() == Some(&exact_backup))
            && v.runtime.saved_backup().as_ref() == Some(&exact_backup)
            && v.studio.baseline("routine.kids") == local_applied
    });
    println!(
        "TASK18 actual Debloat busy refusal preserves exact Undo and mixed local baseline: {busy_preserved}"
    );

    cx.update(|_, cx| view.read(cx).runtime.shared.lock().unwrap().busy = false);
    gate[1].store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(
        pencil_correct && busy_preserved,
        "TASK18 RED: cleanup pencil correct={pencil_correct}; genuine busy Undo/baseline preserved={busy_preserved}"
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while cx.update(|_, cx| view.read(cx).runtime.state().debloat.reading) {
        assert!(Instant::now() < deadline, "Debloat read worker finishes");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().debloat.inventory.is_some()));
    cx.update(|_, cx| {
        view.update(cx, |v, _| {
            v.runtime
                .shared
                .lock()
                .unwrap()
                .devices
                .push(super::runtime::Tv {
                    name: "Other fixture TV".into(),
                    state: "device".into(),
                    id: "demo-2".into(),
                });
        })
    });
    cx.dispatch_action(ChooseDevice { index: 1 });
    click_control(cx, "toast-undo");
    cx.dispatch_action(UndoLast);
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| {
            let v = view.read(cx);
            v.studio
                .undo
                .as_ref()
                .is_some_and(|(undo, _)| undo.backup.as_ref() == Some(&exact_backup))
                && v.runtime.saved_backup().as_ref() == Some(&exact_backup)
                && v.studio.baseline("routine.kids") == local_applied
                && v.toast
                    .as_ref()
                    .is_some_and(|(text, _)| text.contains("different TV"))
        }),
        "wrong-TV Runtime refusal retains exact Undo and applied mixed baseline"
    );
    cx.dispatch_action(ChooseDevice { index: 0 });
    cx.run_until_parked();
    click_control(cx, "toast-undo");
    assert!(cx.update(|_, cx| view.read(cx).studio.undo.is_none()));
    assert_eq!(
        baseline(cx, "routine.kids"),
        local_before,
        "accepted retry reverts only the captured local baseline"
    );
    assert!(
        !cx.update(|_, cx| view.read(cx).runtime.state().snapshot_available),
        "accepted exact retry restores the demo backup"
    );
    println!(
        "TASK18 Undo retry accepted after busy/wrong-TV refusals; exact backup restored, mixed preview baseline reverted once; independent Debloat mounted. No TV I/O."
    );
    cx.update(|_, cx| {
        view.update(cx, |v, _| {
            *v.runtime.shared.lock().unwrap() = before_mixed;
            v.toast = None;
        })
    });
    cx.dispatch_action(Navigate {
        page: super::studio::Page::Home,
    });
    // A short window collapses the rail. Four sections stay on screen; nothing scrolls.
    cx.simulate_resize(size(px(1120.), px(680.)));
    open_agent_dock(cx);
    assert!(cx.debug_bounds("agent-dock").is_some());
    assert_eq!(
        cx.update(|_, cx| view.read(cx).studio.page),
        super::studio::Page::Home,
        "Agent panel preserves the current page"
    );
    press(cx, "escape");
    assert!(!cx.update(|_, cx| view.read(cx).agent_docked));
    click_control(cx, "nav-Live");
    // Live opens the TV view; streaming starts automatically.
    assert!(cx.update(|_, cx| view.read(cx).studio.page) == super::studio::Page::Mirror);
    assert!(cx.debug_bounds("mirror-stage-start").is_none());
    press(cx, "escape");
    cx.update(|w, cx| view.read(cx).focus.clone().focus(w, cx));
    for _ in 0..24 {
        press(cx, "tab");
        if cx.update(|window, cx| view.read(cx).nav_focus[3].is_focused(window)) {
            break;
        }
    }
    assert!(
        cx.update(|window, cx| view.read(cx).nav_focus[3].is_focused(window)),
        "Tab reaches the Live sidebar control"
    );
    cx.executor().advance_clock(Duration::from_millis(32));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    let keyboard_nav = cx.debug_bounds("nav-Live").expect("keyboard sidebar route");
    assert!(
        keyboard_nav.top() >= px(40.) && keyboard_nav.bottom() <= px(616.),
        "collapsed rail item stays fully visible: {keyboard_nav:?}"
    );
    press(cx, "enter");
    assert_eq!(
        cx.update(|_, cx| view.read(cx).studio.page),
        super::studio::Page::Mirror,
        "keyboard navigation reaches Live"
    );
    assert!(cx.debug_bounds("mirror-stage-start").is_none());
    press(cx, "escape");
    cx.simulate_resize(size(px(1280.), px(720.)));
    // Sidebar click, then queue and discard through the tray.
    cx.dispatch_action(Navigate {
        page: super::studio::Page::Routines,
    });
    cx.run_until_parked();
    click_control(cx, "row-routine.kids");
    assert_eq!(pending(cx), 1, "row click queues one preview change");
    click_control(cx, "tray-toggle");
    click_control(cx, "tray-x-0");
    assert_eq!(pending(cx), 0, "tray discard removes the change");
    // Hide a running preview apply; it must still complete and offer Undo.
    click_control(cx, "row-routine.kids");
    click_control(cx, "tray-apply");
    cx.dispatch_action(ConfirmApply);
    cx.run_until_parked();
    click_control(cx, "run-close");
    settle(cx);
    assert_eq!(
        baseline(cx, "routine.kids"),
        "On",
        "a hidden preview run must still complete"
    );
    assert!(
        cx.update(|_, cx| view.read(cx).studio.undo.is_some()),
        "completion offers Undo"
    );
    cx.dispatch_action(UndoLast);
    cx.run_until_parked();
    assert_eq!(
        baseline(cx, "routine.kids"),
        "Off",
        "Undo restores the exact preview value"
    );
    // Moving later apps is one pending order change that discard fully reverts.
    // The legacy demo row's arrows are gone; drive the same reorder they called.
    cx.dispatch_action(Navigate {
        page: super::studio::Page::HomeScreen,
    });
    cx.run_until_parked();
    // The order list sits below the preview; scroll the workspace with the wheel.
    cx.simulate_event(gpui::ScrollEvent {
        position: gpui::point(px(560.), px(400.)),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-2000.))),
        modifiers: Default::default(),
        touch_phase: gpui::TouchPhase::Moved,
            source: Default::default(),
    });
    cx.run_until_parked();
    let original = cx.update(|_, cx| view.read(cx).studio.app_order.clone());
    move_down(cx, view, 2);
    move_down(cx, view, 3);
    assert_eq!(pending(cx), 1, "reordering queues one change");
    click_control(cx, "tray-toggle");
    click_control(cx, "tray-x-0");
    assert_eq!(
        cx.update(|_, cx| view.read(cx).studio.app_order.clone()),
        original,
        "discard restores the full app order"
    );
    // A queued order applies and Undo restores the exact previous order.
    move_down(cx, view, 2);
    let target = cx.update(|_, cx| view.read(cx).studio.app_order.clone());
    click_control(cx, "tray-apply");
    cx.dispatch_action(ConfirmApply);
    settle(cx);
    assert_eq!(
        cx.update(|_, cx| view.read(cx).studio.app_order_baseline.clone()),
        target
    );
    cx.dispatch_action(UndoLast);
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| view.read(cx).studio.app_order.clone()),
        original,
        "order Undo"
    );
    // Edits made while an order apply runs hidden are kept, never lost or diverged.
    let order =
        |cx: &mut VisualTestContext| cx.update(|_, cx| view.read(cx).studio.app_order.clone());
    let committed = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).studio.app_order_baseline.clone())
    };
    let wheel = |cx: &mut VisualTestContext| {
        cx.simulate_event(gpui::ScrollEvent {
            position: gpui::point(px(560.), px(400.)),
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-2000.))),
            modifiers: Default::default(),
            touch_phase: gpui::TouchPhase::Moved,
            source: Default::default(),
        });
        cx.run_until_parked();
    };
    move_down(cx, view, 2);
    let in_flight = order(cx);
    click_control(cx, "tray-apply");
    cx.dispatch_action(ConfirmApply);
    cx.run_until_parked();
    click_control(cx, "run-close");
    assert_eq!(pending(cx), 0, "the running order change leaves the tray");
    assert_eq!(
        order(cx),
        in_flight,
        "the row shows the order being applied"
    );
    move_down(cx, view, 3);
    assert_eq!(
        pending(cx),
        1,
        "a reorder while hidden is a new pending change"
    );
    // Real tray Edit: from another page, the pencil returns to the change's page.
    cx.dispatch_action(Navigate {
        page: crate::studio::Page::Home,
    });
    cx.run_until_parked();
    click_control(cx, "tray-toggle");
    click_control(cx, "tray-edit-0");
    assert_eq!(
        cx.update(|_, cx| view.read(cx).studio.page),
        crate::studio::Page::Designer,
        "tray Edit opens where the change is edited (Designs › Cards & dock)"
    );
    wheel(cx);
    click_control(cx, "tray-toggle");
    click_control(cx, "tray-x-0");
    assert_eq!(
        order(cx),
        in_flight,
        "discarding the newer edit returns to the order being applied"
    );
    move_down(cx, view, 4);
    let newer = order(cx);
    settle(cx);
    assert_eq!(
        committed(cx),
        in_flight,
        "the hidden run commits exactly what it captured"
    );
    assert_eq!(order(cx), newer, "the newer edit survives completion");
    assert_eq!(pending(cx), 1, "the newer edit is still pending");
    assert_eq!(
        cx.update(|_, cx| view.read(cx).studio.pending[0].from.clone()),
        in_flight.join(", "),
        "the newer edit is rebased on the committed order"
    );
    // Undo is a root action; the tray popover held focus outside the root.
    cx.update(|w, cx| view.read(cx).focus.clone().focus(w, cx));
    cx.dispatch_action(UndoLast);
    cx.run_until_parked();
    assert_eq!(
        committed(cx),
        original,
        "Undo restores the exact previous order"
    );
    assert_eq!(order(cx), newer, "Undo keeps the newer pending edit");
    cx.dispatch_action(DiscardAll);
    cx.run_until_parked();
    assert_eq!(
        order(cx),
        original,
        "discarding everything shows the committed order"
    );
    // A dropped APK name is user data: it is sanitized before any tray or sheet sees it.
    cx.update(|_, cx| view.update(cx, |v, _| v.queue_apk("tv-192.0.2.44_5555.apk")));
    let title = cx.update(|_, cx| view.read(cx).studio.pending[0].title.clone());
    assert!(
        !title.contains("192.0.2.44"),
        "APK title leaked an address: {title}"
    );
    cx.dispatch_action(DiscardAll);
    // First backup gates landing: Open Remotif does nothing until it is saved.
    cx.dispatch_action(AddTv);
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("onboarding-backup").is_some(),
        "Add a TV shows the backup step"
    );
    cx.dispatch_action(FinishOnboarding);
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| view.read(cx).onboarding_forced),
        "no landing without a backup"
    );
    // Actual first-backup file I/O: a fake TV answers only read commands, and
    // every write goes to an isolated directory this journey owns.
    struct FakeTv(Vec<String>);
    impl tvadb::Transport for FakeTv {
        fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
            let command = args.join(" ");
            self.0.push(command.clone());
            let out = if command.ends_with("shell getprop") {
                "[ro.build.characteristics]: [tv]"
            } else if command.contains("pm list packages -e --user 0") {
                "package:com.google.android.youtube.tv\npackage:com.google.android.apps.tv.launcherx"
            } else if command.contains("pm list packages -d --user 0") {
                ""
            } else if command.contains("resolve-activity") {
                if args.iter().any(|arg| arg == "--components") {
                    "com.google.android.apps.tv.launcherx/.MainActivity"
                } else {
                    "priority=0\ncom.google.android.apps.tv.launcherx/.MainActivity"
                }
            } else if command.ends_with("dumpsys role") {
                "ROLE STATE (dumpsys role):\n{\nuser_states=[\n{\nuser_id=0\nroles=[\n{\nname=android.app.role.HOME\nholders=com.google.android.apps.tv.launcherx\n}\n]\n}\n]\n}"
            } else if command.contains("settings get secure enabled_accessibility_services") {
                "null"
            } else if command.contains("settings get secure accessibility_enabled") {
                "0"
            } else if command.contains("settings get secure default_input_method") {
                "com.google.android.inputmethod.latin/.LatinIME"
            } else if command.contains("settings get global") {
                "null"
            } else {
                return Err(format!("fake TV refused a non-read command: {command}"));
            };
            Ok(out.as_bytes().to_vec())
        }
    }
    let root = std::env::temp_dir().join(format!(
        "remotif-journey-first-backup-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let blocked = root.join("blocked");
    std::fs::write(&blocked, b"a file where the backup folder would go").unwrap();
    let engine = |device: &str| {
        tvadb::Engine::new(
            FakeTv(Vec::new()),
            super::native::Disk {
                directory: root.join("unused-session"),
            },
            device.to_owned(),
        )
    };
    let redraw = |cx: &mut VisualTestContext| {
        // A direct runtime mutation does not schedule the view's own repaint.
        // In the app the poll tick notifies; the visual harness marks the view
        // dirty explicitly, then paints the result.
        cx.update(|_, cx| view.update(cx, |_, cx| cx.notify()));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    };
    // 1. Save failure: the folder can't be created, so nothing enables Open Remotif.
    let failed = super::first_backup::record(&mut engine("demo"), &blocked.join("store"));
    assert!(
        failed.is_err(),
        "an unwritable backup folder fails the save"
    );
    cx.update(|_, cx| view.read(cx).runtime.finish_first_backup(failed));
    redraw(cx);
    assert!(
        cx.debug_bounds("first-backup-error").is_some(),
        "the save failure is shown"
    );
    assert!(cx.debug_bounds("first-backup-saved").is_none());
    cx.dispatch_action(FinishOnboarding);
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| view.read(cx).onboarding_forced),
        "a failed save cannot open the app"
    );
    // 2. A backup saved for a different TV does not count for the selected one.
    let other =
        super::first_backup::record(&mut engine("tv-other"), &root).expect("other TV backup");
    cx.update(|_, cx| view.read(cx).runtime.finish_first_backup(Ok(other)));
    redraw(cx);
    cx.dispatch_action(FinishOnboarding);
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| view.read(cx).onboarding_forced),
        "another TV's backup cannot open the app"
    );
    // The demo "Try again" button still saves (simulated) through the same state.
    click_control(cx, "save-first-backup");
    std::thread::sleep(Duration::from_millis(1200));
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("first-backup-saved").is_some(),
        "backup saved and read back"
    );
    // 3. Retry for the selected TV: written, read back, owned by that TV, read-only on the TV.
    let mut selected = engine("demo");
    let saved = super::first_backup::record(&mut selected, &root).expect("selected TV backup");
    let on_disk = super::first_backup::load(&root, "demo").expect("backup file reads back");
    assert_eq!(
        (on_disk.device.as_str(), on_disk.session_id.as_str()),
        ("demo", saved.session.as_str())
    );
    assert!(
        super::first_backup::load(&root, "tv-missing").is_none(),
        "no backup for an unknown TV"
    );
    assert!(
        selected
            .transport
            .0
            .iter()
            .all(|c| !["install", "disable", " put ", "uninstall", "push"]
                .iter()
                .any(|w| c.contains(w))),
        "first backup only reads the TV: {:?}",
        selected.transport.0
    );
    cx.update(|_, cx| view.read(cx).runtime.finish_first_backup(Ok(saved)));
    redraw(cx);
    assert!(
        cx.debug_bounds("first-backup-saved").is_some(),
        "a verified backup enables Open Remotif"
    );
    let _ = std::fs::remove_dir_all(&root);
    click_control(cx, "finish-onboarding");
    assert!(
        !cx.update(|_, cx| view.read(cx).onboarding_forced),
        "verified backup opens the app"
    );
    // Restore binds to one exact backup and its TV; stale or other-TV requests are rejected.
    let saved = super::runtime::BackupId {
        device: "tv-a".into(),
        session: "1".into(),
    };
    assert!(super::runtime::check_backup(Some(&saved), &saved, Some("tv-a")).is_ok());
    assert!(super::runtime::check_backup(Some(&saved), &saved, Some("tv-b")).is_err());
    let stale = super::runtime::BackupId {
        device: "tv-a".into(),
        session: "0".into(),
    };
    assert!(super::runtime::check_backup(Some(&saved), &stale, Some("tv-a")).is_err());
    assert!(super::runtime::check_backup(None, &saved, Some("tv-a")).is_err());
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            let mut state = v.runtime.shared.lock().unwrap();
            state.snapshot_available = true;
            state.devices.push(super::runtime::Tv {
                name: "Bedroom TV".into(),
                state: "device".into(),
                id: "demo-2".into(),
            });
            cx.notify();
        })
    });
    // The runtime restores only backups it holds: hold the listed latest one.
    cx.update(|_, cx| {
        view.read(cx).runtime.hold_undo_session_for_test(tvadb::Snapshot {
            agent_enabled_settings: Default::default(), version: 1, device: "demo".into(), device_info: String::new(),
            enabled: Default::default(), disabled: Default::default(), home: String::new(), role_dump: String::new(), home_holders: Vec::new(),
            accessibility: String::new(), accessibility_enabled: "0".into(), input_method: String::new(), changed: Vec::new(), launcher_existed: false,
            global_settings: Default::default(), home_changed: false, dns_changed: Some(false), dns_applied: None, stock_home_changed: Vec::new(), session_id: "demo".into(), self_repair_granted: false,
        })
    });
    cx.dispatch_action(Navigate {
        page: crate::studio::Page::Backups,
    });
    cx.run_until_parked();
    click_control(cx, "backup-saved");
    // The restore review is in the Inspector; Motif was docked earlier.
    if cx.debug_bounds("backup-restore").is_none() {
        cx.update(|w, cx| view.read(cx).focus.clone().focus(w, cx));
        cx.dispatch_action(ToggleInspector);
        cx.run_until_parked();
        // The panel width eases over PANEL_MS and is sampled only when the view
        // renders. gpui-fast reuses the previous layout until the view is
        // notified, and that notification is the next-frame callback tests
        // deliver with simulate_next_frame.
        std::thread::sleep(Duration::from_millis(theme::PANEL_MS + 20));
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
    }
    if cx.debug_bounds("backup-restore").is_none() {
        click_control(cx, "right-panel-inspector");
    }
    click_control(cx, "backup-restore");
    assert!(
        cx.debug_bounds("backup-confirm").is_some(),
        "restore asks to confirm the exact backup"
    );
    cx.update(|w, cx| view.read(cx).focus.clone().focus(w, cx));
    cx.dispatch_action(ChooseDevice { index: 1 });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("backup-other-tv").is_some(),
        "another TV's backup is marked and locked"
    );
    assert!(
        cx.debug_bounds("backup-confirm").is_none(),
        "a confirm for another TV is dropped"
    );
    cx.dispatch_action(RestoreBackup {
        device: "demo".into(),
        session: "demo".into(),
    });
    cx.run_until_parked();
    let state = cx.update(|_, cx| view.read(cx).runtime.state());
    assert!(
        state.phase == Phase::Found && state.snapshot_available,
        "cross-TV restore rejected before any work"
    );
    assert!(cx.update(|_, cx| {
        view.read(cx)
            .toast
            .as_ref()
            .is_some_and(|(t, _)| t.contains("different TV"))
    }));
    cx.dispatch_action(ChooseDevice { index: 0 });
    cx.dispatch_action(RestoreBackup {
        device: "demo".into(),
        session: "old".into(),
    });
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| view.read(cx).runtime.state().snapshot_available),
        "stale backup rejected"
    );
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            let mut state = v.runtime.shared.lock().unwrap();
            state.snapshot_available = false;
            state.devices.truncate(1);
            v.toast = None;
            cx.notify();
        })
    });
    println!(
        "Shell journey passed: sidebar click, tray queue/discard, hidden run completion, preview and order Undo, full app-order discard, APK name sanitizing, first-backup landing gate, exact/other-TV/stale backup identity. No TV I/O."
    );
    cx.dispatch_action(Navigate {
        page: crate::studio::Page::Home,
    });
    cx.run_until_parked();
}
/// The address field owns the keyboard when typing actually edits it. Kit text
/// fields forward focus from the app's handle to their inner input, so the
/// handle itself is not the observable target.
fn move_down(cx: &mut VisualTestContext, view: &Entity<TvApp>, index: usize) {
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            if index + 1 < v.studio.app_order.len() {
                v.move_app(index, index + 1);
            }
            cx.notify();
        })
    });
    cx.run_until_parked();
}
fn address_takes_typing(cx: &mut VisualTestContext, view: &Entity<TvApp>) -> bool {
    cx.run_until_parked();
    let before = cx.update(|_, cx| view.read(cx).address.read(cx).content().to_string());
    cx.simulate_input("7");
    cx.run_until_parked();
    let after = cx.update(|_, cx| view.read(cx).address.read(cx).content().to_string());
    let typed = after == format!("{before}7");
    if typed {
        cx.simulate_keystrokes("backspace");
        cx.run_until_parked();
    }
    typed
}
fn final_review_regressions(cx: &mut VisualTestContext, view: &Entity<TvApp>) {
    let mut failures = Vec::new();
    cx.dispatch_action(ChoosePreset { index: 1 });
    cx.dispatch_action(Customize);
    click_control(cx, "show-every-app");
    let background = cx.update(|_, cx| {
        view.read(cx)
            .runtime
            .state()
            .categories
            .iter()
            .position(|c| c.id == "background")
            .unwrap()
    });
    click_control(cx, "app-category-3");
    click_control(cx, "app-entry-0");
    let selected = cx.update(|_, cx| view.read(cx).runtime.state().categories[background].clone());
    if !selected.enabled
        || !selected.entries[0].enabled
        || selected.entries[1..].iter().any(|e| e.enabled)
    {
        failures.push("activating one app under disabled Background must select only that app");
    }
    press(cx, "space");
    if cx.update(|_, cx| {
        let state = view.read(cx).runtime.state();
        state.categories[background].enabled && state.categories[background].entries[0].enabled
    }) {
        failures.push("Space must turn the selected app off again");
    }
    // Open Manual from an existing Customize pane through actual Settings controls.
    cx.simulate_keystrokes("ctrl-,");
    click_control(cx, "settings-section-connection");
    if cx.debug_bounds("advanced-toggle").is_none() {
        click_control(cx, "settings-advanced-toggle");
    }
    scroll_inspector(cx);
    if !cx.update(|_, cx| view.read(cx).advanced) {
        click_control(cx, "advanced-toggle");
    }
    scroll_inspector(cx);
    click_control(cx, "advanced-connect");
    if cx.debug_bounds("manual-back").is_none() || !address_takes_typing(cx, view) {
        failures.push(if cx.debug_bounds("manual-back").is_none() {
            "Customize > Settings > Advanced > Manual must paint Manual"
        } else {
            "Customize > Settings > Advanced > Manual must focus the address"
        });
    } else {
        cx.update(|w, cx| {
            let app = view.read(cx);
            println!(
                "COMBINED before Commands saved={:?}; saved_mounted={}",
                app.manual_return_focus,
                app.manual_return_focus
                    .as_ref()
                    .is_some_and(|handle| app.focus.contains(handle, w))
            );
        });
        cx.simulate_keystrokes("ctrl-k");
        cx.run_until_parked();
        assert!(cx.debug_bounds("commands-pane").is_some());
        // Same macOS caveat as the Settings-dismissal step: bezel's ctrl-k
        // delete-to-line-end binding wins inside the focused palette field, so
        // drive the dismissal action the chord maps to instead of the raw
        // chord. Windows and Linux already take this path through the chord.
        cx.dispatch_action(Commands);
        cx.run_until_parked();
        cx.update(|_, cx| {
            let app = view.read(cx);
            println!(
                "COMBINED after Commands close: settings={} manual={} palette={} confirming={} revealed={}",
                app.settings, app.manual, app.palette, app.confirming, app.ip_privacy.revealed
            );
        });
        assert!(
            cx.update(|_, cx| {
                let app = view.read(cx);
                app.settings && app.manual && !app.palette
            }),
            "Ctrl+K close must retain Manual's active Settings state"
        );
        assert!(
            address_takes_typing(cx, view),
            "Ctrl+K close restores Manual address focus"
        );
        let revealed = cx.update(|_, cx| view.read(cx).ip_privacy.revealed);
        click_control(cx, "ip-toggle-settings");
        assert_eq!(
            cx.update(|_, cx| view.read(cx).ip_privacy.revealed),
            !revealed,
            "Manual Settings eye remains active after Ctrl+K close"
        );
        click_control(cx, "ip-toggle-settings");
        assert_eq!(
            cx.update(|_, cx| view.read(cx).ip_privacy.revealed),
            revealed
        );
        cx.update(|w, cx| {
            let app = view.read(cx);
            println!(
                "COMBINED after Commands saved={:?}; saved_mounted={}",
                app.manual_return_focus,
                app.manual_return_focus
                    .as_ref()
                    .is_some_and(|handle| app.focus.contains(handle, w))
            );
        });
        click_control(cx, "manual-back");
        cx.update(|w, cx| {
            let app = view.read(cx);
            println!(
                "COMBINED after Back focused={:?}; root_contains_focus={}; sheet_focused={}",
                w.focused(cx),
                app.focus.contains_focused(w, cx),
                app.sheet_focus.is_focused(w)
            );
        });
        assert!(
            cx.update(|w, cx| {
                let app = view.read(cx);
                app.settings
                    && !app.manual
                    && app.sheet_focus.is_focused(w)
                    && app.focus.contains_focused(w, cx)
            }),
            "Manual Back must focus a mounted Settings control"
        );
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        if cx.debug_bounds("app-entry-0").is_none() {
            failures.push("Settings Escape must return to the original app choices");
        }
    }
    // Reset only navigation after recording the reproduction, so other findings run.
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.manual = false;
            v.settings = false;
            cx.notify();
        })
    });
    cx.update(|w, cx| view.read(cx).focus.clone().focus(w, cx));
    click_control(cx, "customize-review");
    cx.run_until_parked();
    assert!(cx.debug_bounds("confirmation-pane").is_some());
    cx.simulate_keystrokes("ctrl-k");
    cx.run_until_parked();
    if cx.debug_bounds("commands-pane").is_none() || cx.debug_bounds("confirmation-pane").is_some()
    {
        failures.push("Ctrl+K from Review changes must paint Commands above confirmation");
    } else {
        cx.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        });
        cx.simulate_input("Apply selected changes");
        cx.run_until_parked();
        assert_eq!(
            cx.update(|_, cx| view.read(cx).command.read(cx).query_text(cx).to_string()),
            "Apply selected changes"
        );
    }
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    if cx.debug_bounds("commands-pane").is_some() || cx.debug_bounds("confirmation-pane").is_none()
    {
        failures.push("Escape from Commands must return to Review changes");
    }
    assert!(
        cx.update(|w, cx| view.read(cx).sheet_focus.is_focused(w)),
        "Commands Escape restores focus to confirmation"
    );
    // Even selecting Apply from Commands must still require explicit confirmation.
    cx.update(|w, cx| view.read(cx).focus.clone().focus(w, cx));
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.palette = false;
            cx.notify();
        })
    });
    palette_run(cx, "Apply selected changes");
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().phase),
        Phase::Found
    );
    assert!(cx.update(|_, cx| view.read(cx).confirming));
    cx.simulate_keystrokes("escape escape");
    // A real dynamic inventory can contain more than 64 unknown entries.
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            let mut state = v.runtime.shared.lock().unwrap();
            let category = state
                .categories
                .iter_mut()
                .find(|c| c.id == "unknown")
                .unwrap();
            category.entries = (0..70)
                .map(|i| super::runtime::Choice {
                    id: format!("com.sony.review{i}"),
                    name: format!("Review app {i}"),
                    explanation: "Unrecognized app; review before selecting.".into(),
                    installed: true,
                    enabled: false,
                    unknown: true,
                    already_disabled: i == 1,
                })
                .collect();
            drop(state);
            v.customize = true;
            cx.notify();
        })
    });
    cx.dispatch_action(ExpandCategory {
        id: "unknown".into(),
    });
    cx.run_until_parked();
    click_control(cx, "app-entry-1");
    assert!(
        cx.update(|_, cx| {
            let state = view.read(cx).runtime.state();
            let category = state.categories.iter().find(|c| c.id == "unknown").unwrap();
            !category.enabled && category.entries.iter().all(|e| !e.enabled)
        }),
        "Already off rows must not enable themselves or their category"
    );
    for _ in 0..68 {
        // one Already off row is excluded from keyboard traversal
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
    }
    if cx.update(|_, cx| view.read(cx).last_choice_focus) != Some(69) {
        failures.push("70 app rows need independent keyboard focus through row 69");
    } else {
        cx.update(|w, cx| {
            let v = view.read(cx);
            assert!(v.row_focus[69].is_focused(w) && !v.row_focus[63].is_focused(w));
            let item = v.custom_scroll.bounds_for_item(69).unwrap();
            let viewport = v.custom_scroll.bounds();
            let offset = v.custom_scroll.offset();
            assert!(
                item.top() + offset.y >= viewport.top()
                    && item.bottom() + offset.y <= viewport.bottom()
            );
        });
        press(cx, "enter");
        let state = cx.update(|_, cx| view.read(cx).runtime.state());
        let category = state.categories.iter().find(|c| c.id == "unknown").unwrap();
        assert!(category.enabled && category.entries[69].enabled);
        assert!(category.entries[..69].iter().all(|e| !e.enabled));
        cx.simulate_keystrokes("up down");
        cx.run_until_parked();
        assert!(cx.update(|w, cx| view.read(cx).row_focus[69].is_focused(w)));
    }
    assert!(
        failures.is_empty(),
        "Final review regressions: {failures:?}"
    );
    println!(
        "Final review journey: single-app effective selection, Manual/Commands painted routing and return, confirmation guard, 70 independent app rows and scrolling passed. No TV I/O."
    );
    // Leave the existing journey's fixture and navigation intact.
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.customize = false;
            v.manual = false;
            v.settings = false;
            v.palette = false;
            v.confirming = false;
            v.advanced = false;
            v.selected_category = None;
            v.app_categories = false;
            v.runtime
                .shared
                .lock()
                .unwrap()
                .categories
                .iter_mut()
                .find(|c| c.id == "unknown")
                .unwrap()
                .entries
                .clear();
            v.runtime.choose_preset(1);
            cx.notify();
        })
    });
    cx.update(|w, cx| view.read(cx).focus.clone().focus(w, cx));
}
pub fn run(cx: &mut TestAppContext) {
    super::debloat_fake::verify();
    // Same existing journey, invoked in an independent headless child for OS ownership.
    if let Ok(expect) = std::env::var("REMOTIF_AGENT_OWNER_PROBE") {
        assert!(super::agent_inbox::root().starts_with(std::env::current_dir().unwrap()));
        let bridge = super::agent_bridge::Bridge::reopen();
        if expect == "blocked" {
            assert!(
                bridge.undo.is_none() && bridge.message.contains("exclusive"),
                "competing process must fail exclusive ownership before recovery/cancellation: {}",
                bridge.message
            );
            println!("Child: competing native bridge blocked before recovery/cancellation.");
        } else {
            assert_eq!(expect, "released");
            assert!(
                bridge.undo.is_some(),
                "released ownership must permit native recovery reopen"
            );
            println!("Child: released ownership reopened exact saved recovery without approval.");
        }
        return;
    }
    assert!(
        super::native::connection_failure(
            &["connect".into(), "tv:5555".into()],
            b"failed to connect: connection refused"
        )
        .is_some(),
        "Refused connections must retain a useful cause"
    );
    cx.update(theme::install);
    let window = cx.add_window(TvApp::new);
    let view = window.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(1280.), px(720.)));
    cx.update(|window, cx| view.read(cx).focus.clone().focus(window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("tab");
    assert!(
        theme::keyboard_mode(),
        "Tab action must retain keyboard focus mode"
    );
    // Agent is now a keyboard-accessible titlebar control before Settings.
    for _ in 0..3 {
        if cx.update(|window, cx| view.read(cx).settings_focus.is_focused(window)) {
            break;
        }
        press(&mut cx, "tab");
    }
    assert!(
        cx.update(|window, cx| view.read(cx).settings_focus.is_focused(window)),
        "Tab must reach Settings after the Agent titlebar control"
    );
    cx.simulate_keystrokes("ctrl-,");
    assert!(cx.update(|_, cx| view.read(cx).settings));
    cx.simulate_keystrokes("escape");
    assert!(!cx.update(|_, cx| view.read(cx).settings));
    cx.update(|window, cx| view.read(cx).focus.clone().focus(window, cx));
    cx.dispatch_action(DemoSearching);
    palette_run(&mut cx, "Find my TV");
    wait_for(&mut cx, &view, Phase::Found);
    // A selected address must be shareable by default, through the actual UI.
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            let mut state = v.runtime.shared.lock().unwrap();
            state.devices[0].id = "192.0.2.44:5555".into();
            state.inspected_device = Some("192.0.2.44:5555".into());
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("ip-toggle-found").is_none(),
        "Found shows only the TV name, with no address or disclosure control"
    );
    privacy_journey(&mut cx, &view);
    debloat_journey(&mut cx, &view);
    // A shell confirmation must not invent a run when Runtime refuses access.
    cx.dispatch_action(DemoFound);
    cx.update(|_, cx| {
        view.update(cx, |v, _| {
            v.runtime.access = super::runtime::DeviceAccess::Offline
        })
    });
    cx.dispatch_action(Apply);
    cx.dispatch_action(ConfirmApply);
    assert!(
        cx.update(|_, cx| view.read(cx).studio.run.is_none()),
        "Runtime refusal must not create shell success or an in-flight run"
    );
    cx.update(|_, cx| {
        view.update(cx, |v, _| {
            v.runtime.access = super::runtime::DeviceAccess::Full
        })
    });
    // Regression: a captured cleanup cannot be queued again while its run is hidden.
    cx.dispatch_action(DemoFound);
    cx.dispatch_action(Customize);
    cx.dispatch_action(Apply);
    cx.dispatch_action(ConfirmApply);
    cx.run_until_parked();
    click_control(&mut cx, "run-close");
    cx.dispatch_action(Customize);
    cx.run_until_parked();
    click_control(&mut cx, "queue-cleanup");
    assert!(
        !cx.update(|_, cx| view.read(cx).studio.cleanup_queued),
        "captured cleanup requeue must stay disabled while run unsettled"
    );
    while cx.update(|_, cx| view.read(cx).runtime.state().busy) {
        std::thread::sleep(Duration::from_millis(20));
    }
    // Let the hidden run record its own Done outcome before changing fixture phase.
    // The shell settles a finished run on its poll/render path. A direct
    // runtime mutation does not schedule a repaint in the visual harness, so
    // mark the view dirty and paint until it settles (bounded).
    let settle_deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        cx.update(|_, cx| view.update(cx, |_, cx| cx.notify()));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
        if cx.update(|_, cx| view.read(cx).studio.run.is_none())
            || std::time::Instant::now() >= settle_deadline
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        cx.update(|_, cx| view.read(cx).studio.run.is_none()),
        "hidden cleanup settles once before another feature opens (hidden={}, settled={:?}, phase={:?}, queued={}, real={:?}, demo={:?})",
        cx.update(|_, cx| view.read(cx).studio.sheet_hidden),
        cx.update(|_, cx| view.read(cx).studio.run.as_ref().map(|r| r.settled)),
        cx.update(|_, cx| view.read(cx).runtime.state().phase),
        cx.update(|_, cx| view.read(cx).studio.cleanup_queued),
        cx.update(|_, cx| view.read(cx).studio.run.as_ref().map(|r| r.real)),
        cx.update(|_, cx| view.read(cx).studio.run.as_ref().map(|r| r.demo))
    );
    cx.dispatch_action(DemoFound);
    cx.dispatch_action(Navigate {
        page: super::studio::Page::Home,
    });
    // Extend this existing fake/native journey; no new test case or device access.
    open_agent_dock(&mut cx);
    assert!(cx.update(|_, cx| view.read(cx).agent.open));
    assert!(cx.debug_bounds("agent-dock").is_some());
    // "Use your own agent" lives in History › More thread options.
    click_control(&mut cx, "composer-history");
    click_control(&mut cx, "composer-history-more");
    click_control(&mut cx, "agent-external-toggle");
    assert!(
        cx.update(|_, cx| view.read(cx).agent.external_open),
        "External-agent disclosure must open from its visible control"
    );
    click_control(&mut cx, "agent-copy");
    assert!(cx.update(|_, cx| view.read(cx).agent.copied));
    assert!(
        !cx.update(|_, cx| view.read(cx).agent.connected),
        "Copying is not a connection"
    );
    click_control(&mut cx, "agent-copy-setup");
    assert!(cx.update(|_, cx| view.read(cx).agent.setup_copied));
    assert!(!super::agent_page::configuration().contains("192.0.2.44"));
    click_control(&mut cx, "agent-freeform");
    assert!(cx.update(|_, cx| view.read(cx).agent.freeform));
    assert!(!cx.update(|_, cx| view.read(cx).agent.copied));
    click_control(&mut cx, "agent-copy");
    assert!(!cx.update(|_, cx| view.read(cx).agent.connected));
    click_control(&mut cx, "agent-guided");
    assert!(!cx.update(|_, cx| view.read(cx).agent.freeform));
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            let s = v.runtime.state();
            let tv = &s.devices[s.selected_device.unwrap()];
            v.agent_bridge.pending = Some(super::agent_bridge::fixture(
                tv.id.clone(),
                tv.name.clone(),
                false,
            ));
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("agent-confirm").is_some());
    cx.dispatch_action(AgentConfirm {
        plan_id: "wrong-plan".into(),
    });
    assert!(cx.update(|_, cx| view.read(cx).agent_bridge.pending.is_some()));
    cx.dispatch_action(AgentConfirm {
        plan_id: "100-200-300".into(),
    });
    assert!(
        cx.update(|_, cx| view.read(cx).agent_bridge.pending.is_some()),
        "demo cannot execute even a matching action"
    );
    click_control(&mut cx, "agent-cancel");
    assert!(cx.update(|_, cx| view.read(cx).agent_bridge.pending.is_none()));
    cx.dispatch_action(AgentReset);
    assert!(
        cx.update(|w, cx| view.read(cx).focus.is_focused(w)),
        "cancel/reset must leave focus on the mounted root"
    );
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!cx.update(|_, cx| view.read(cx).agent.open));
    // Settings preserves the Agent review while mounting and focusing its page.
    cx.dispatch_action(AgentOpen);
    cx.run_until_parked();
    std::thread::sleep(Duration::from_millis(theme::PANEL_MS + 20));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let s = v.runtime.state();
            let tv = &s.devices[s.selected_device.unwrap()];
            v.agent_bridge.pending = Some(super::agent_bridge::fixture(
                tv.id.clone(),
                tv.name.clone(),
                false,
            ));
            v.present_pending_review(window, cx);
            cx.notify();
        })
    });
    cx.run_until_parked();
    // The footer's Recovery item (shown once a backup exists) opens Backups;
    // the recovery route must not discard a pending Motif review.
    cx.dispatch_action(Navigate {
        page: super::studio::Page::Backups,
    });
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| {
            let v = view.read(cx);
            v.studio.page == super::studio::Page::Backups
                && v.agent_bridge.pending.is_some()
                && !v.agent_bridge.busy
                && !v.runtime.state().busy
        }),
        "Recovery opens Backups without discarding the pending review"
    );
    // A standalone review is its own surface now, so the dock may close on a
    // route change. The review must stay reachable through the global banner.
    assert!(
        cx.debug_bounds("pending-review-banner").is_some(),
        "the pending review must remain reachable after navigation"
    );
    cx.dispatch_action(Navigate {
        page: super::studio::Page::Home,
    });
    cx.run_until_parked();
    assert!(cx.update(|_, cx| view.read(cx).agent_bridge.pending.is_some()));
    click_control(&mut cx, "agent-cancel");
    assert!(cx.update(|_, cx| view.read(cx).agent_bridge.pending.is_none()));
    let advanced_before_agent_commands = cx.update(|_, cx| view.read(cx).advanced);
    if !advanced_before_agent_commands {
        cx.dispatch_action(AdvancedMode);
    }
    cx.dispatch_action(AgentOpen);
    cx.run_until_parked();
    std::thread::sleep(Duration::from_millis(theme::PANEL_MS + 20));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let s = v.runtime.state();
            let tv = &s.devices[s.selected_device.unwrap()];
            v.agent_bridge.pending = Some(super::agent_bridge::fixture(
                tv.id.clone(),
                tv.name.clone(),
                false,
            ));
            // Reviews arrive through the poll transition, which opens the
            // review surface and moves focus off the removed composer.
            v.present_pending_review(window, cx);
            cx.notify();
        })
    });
    cx.run_until_parked();
    // Ctrl+K edits the focused input on macOS; use its native command shortcut.
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-k"
    } else {
        "ctrl-k"
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("commands-pane").is_some(),
        "Advanced Commands shortcut from Agent must paint the focused Commands surface"
    );
    assert!(
        cx.update(|w, cx| {
            let v = view.read(cx);
            v.palette
                && v.agent.open
                && v.agent_bridge.pending.is_some()
                && !v.agent_bridge.busy
                && !v.runtime.state().busy
                && v.command.focus_handle(cx).contains_focused(w, cx)
        }),
        "Agent Commands preserves review and focuses its mounted command input"
    );
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| {
            let v = view.read(cx);
            !v.palette && v.agent.open && v.agent_bridge.pending.is_some()
        }),
        "one Escape from Commands leaves the review surface open and preserved"
    );
    assert!(
        cx.debug_bounds("agent-cancel").is_some(),
        "the pending review must stay mounted after Commands closes"
    );
    // Focus must be on a mounted element: open Commands again from the review.
    cx.simulate_keystrokes("ctrl-k");
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("commands-pane").is_some(),
        "a shortcut after Escape must still reach a mounted root or review control"
    );
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    click_control(&mut cx, "agent-cancel");
    assert!(cx.update(|_, cx| view.read(cx).agent_bridge.pending.is_none()));
    press(&mut cx, "escape");
    assert!(cx.update(|w, cx| !view.read(cx).agent.open && view.read(cx).focus.is_focused(w)));
    // Restore this exercise's entry mode through the actual action; later journeys keep their original preconditions.
    if !advanced_before_agent_commands {
        cx.dispatch_action(AdvancedMode);
        cx.run_until_parked();
    }
    if std::env::var_os("REMOTIF_AGENT_IO_CHECK").is_some() {
        use super::agent_inbox as inbox;
        use tvadb::agent::{Operation, Selection};
        assert!(
            inbox::root().starts_with(std::env::current_dir().unwrap()),
            "IO checks must stay inside this checkout"
        );
        let first_owner = super::agent_bridge::Bridge::reopen();
        let competing_before = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--headless")
            .env("REMOTIF_AGENT_OWNER_PROBE", "blocked")
            .output()
            .unwrap();
        println!(
            "Competing before-backup child: {}{}",
            String::from_utf8_lossy(&competing_before.stdout),
            String::from_utf8_lossy(&competing_before.stderr)
        );
        let id = inbox::queue(Operation::Preview {
            selection: Selection {
                preset: "clean".into(),
            },
        })
        .unwrap();
        let request = inbox::claim(&first_owner.owner().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(request.id, id);
        let replay = inbox::root().join("requests").join(format!("{id}.json"));
        inbox::atomic(&replay, &serde_json::to_value(request).unwrap()).unwrap();
        assert!(
            inbox::claim(&first_owner.owner().unwrap())
                .unwrap()
                .is_none(),
            "consumed request IDs cannot replay"
        );
        let forged = inbox::id();
        inbox::atomic(&inbox::root().join("requests").join(format!("{forged}.json")),&serde_json::json!({"version":1,"id":forged,"created":inbox::now(),"operation":{"kind":"Review","plan_id":"100-200","approved":true,"target":"invented"}})).unwrap();
        assert!(
            inbox::claim(&first_owner.owner().unwrap())
                .unwrap()
                .is_none()
        );
        assert_eq!(inbox::result(&forged).unwrap()["status"], "rejected");
        let original = super::agent_bridge::fixture(
            "192.0.2.44:5555".into(),
            "Living Room · BRAVIA".into(),
            false,
        )
        .plan
        .review
        .before;
        let mut disk = inbox::Backup::for_apply(
            first_owner.owner().unwrap(),
            "Living Room · BRAVIA".into(),
            Selection {
                preset: "clean".into(),
            },
        );
        let backup_path = tvadb::Storage::save_snapshot(&mut disk, &original).unwrap();
        let in_flight = inbox::id();
        inbox::reply(
            &in_flight,
            "awaiting_user",
            serde_json::json!({"plan_id":"100-200-300"}),
        )
        .unwrap();
        let record_before =
            inbox::read(&super::native::data().join("agent-recovery-v1/active.json")).unwrap();
        let competing_after = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--headless")
            .env("REMOTIF_AGENT_OWNER_PROBE", "blocked")
            .output()
            .unwrap();
        println!(
            "Competing in-flight child: {}{}",
            String::from_utf8_lossy(&competing_after.stdout),
            String::from_utf8_lossy(&competing_after.stderr)
        );
        assert!(
            competing_before.status.success() && competing_after.status.success(),
            "both competing native processes must be denied exclusive recovery ownership"
        );
        assert_eq!(
            inbox::result(&in_flight).unwrap()["status"],
            "awaiting_user",
            "competing startup cannot cancel first owner's review"
        );
        assert_eq!(
            inbox::read(&super::native::data().join("agent-recovery-v1/active.json")).unwrap(),
            record_before,
            "competing startup cannot consume or replace the in-flight exact recovery"
        );
        // Real bounded-file publication failures at each worker-result stage; no TV execution.
        let mut unpublished_stages = Vec::new();
        for stage in ["preview_ready", "awaiting_user", "completed"] {
            let request_id = inbox::id();
            let result_path = inbox::root()
                .join("results")
                .join(format!("{request_id}.json"));
            std::fs::create_dir(&result_path).unwrap(); // A directory obstructs this exact atomic result destination.
            let plan = super::agent_bridge::fixture(
                original.device.clone(),
                "Living Room · BRAVIA".into(),
                false,
            )
            .plan;
            let (send, receive) = std::sync::mpsc::channel();
            let work = if stage == "completed" {
                super::agent_bridge::Work::Applied(
                    request_id.clone(),
                    Box::new(plan),
                    Ok(tvadb::agent::Applied {
                        original: original.clone(),
                        backup_path: backup_path.clone(),
                        error: None,
                    }),
                )
            } else {
                super::agent_bridge::Work::Preview(
                    request_id.clone(),
                    Ok(Box::new(plan)),
                    stage == "awaiting_user",
                )
            };
            send.send(work).unwrap();
            cx.dispatch_action(AgentOpen);
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(theme::PANEL_MS + 20));
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.update(|_, cx| {
                view.update(cx, |v, cx| {
                    v.customize = false;
                    v.set_settings(false);
                    v.agent_bridge = Default::default();
                    v.agent_bridge.owner = Some(first_owner.owner().unwrap());
                    v.agent_bridge.receiver = Some(receive);
                    v.agent_bridge.poll(&v.runtime);
                    unpublished_stages.push((
                        stage,
                        v.agent_bridge.message.contains("Result publication failed"),
                    ));
                    if stage == "completed" {
                        assert!(
                            v.agent_bridge.undo.is_some(),
                            "publication failure retains exact Undo"
                        );
                    }
                    cx.notify();
                })
            });
            cx.run_until_parked();
            assert!(
                cx.debug_bounds("agent-retry-result").is_some(),
                "publication retry must be visibly actionable at {stage}"
            );
            // First retry still fails while the genuine destination obstruction remains.
            click_control(&mut cx, "agent-retry-result");
            assert!(cx.update(|_, cx| view.read(cx).agent_bridge.publication_error.is_some()));
            std::fs::remove_dir(&result_path).unwrap();
            click_control(&mut cx, "agent-retry-result");
            assert_eq!(
                inbox::result(&request_id).unwrap()["status"],
                stage,
                "retry only publishes the retained result"
            );
            assert!(
                cx.update(|_, cx| {
                    let v = view.read(cx);
                    v.agent_bridge.publication_error.is_none()
                        && !v.agent_bridge.busy
                        && !v.runtime.state().busy
                }),
                "retry cannot start TV execution"
            );
            if stage == "completed" {
                assert!(
                    cx.update(|_, cx| view.read(cx).agent_bridge.undo.is_some()),
                    "completion retry preserves exact Undo"
                );
            }
        }
        println!(
            "Publication journey passed: real atomic-write failures at preview_ready/awaiting_user/completed, visible retry, repeated failure and publication-only success; Undo retained. No TV I/O."
        );
        assert!(
            unpublished_stages.iter().all(|(_, visible)| *visible),
            "named result publication failures must be visible: {unpublished_stages:?}"
        );
        cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                v.agent.open = false;
                v.agent_bridge = Default::default();
                cx.notify();
            })
        });
        let active = inbox::load_recovery(&first_owner.owner().unwrap())
            .unwrap()
            .unwrap();
        let record_path = super::native::data().join("agent-recovery-v1/active.json");
        let saved_record = inbox::read(&record_path).unwrap();
        let mut old_record = saved_record.clone();
        old_record["version"] = serde_json::json!(1);
        inbox::atomic(&record_path, &old_record).unwrap();
        assert!(
            inbox::load_recovery(&first_owner.owner().unwrap())
                .err()
                .unwrap()
                .contains("older incomplete")
        );
        inbox::atomic(&record_path, &saved_record).unwrap();
        let mut incomplete = inbox::read(&active.path).unwrap();
        incomplete
            .as_object_mut()
            .unwrap()
            .remove("agent_enabled_settings");
        inbox::atomic(&active.path, &incomplete).unwrap();
        assert!(
            inbox::load_recovery(&first_owner.owner().unwrap())
                .err()
                .unwrap()
                .contains("raw user-0")
        );
        inbox::atomic(&active.path, &serde_json::to_value(&original).unwrap()).unwrap();
        let old_request = inbox::queue(Operation::Review {
            plan_id: "100-200-300".into(),
        })
        .unwrap();
        let old_review = inbox::id();
        inbox::reply(
            &old_review,
            "awaiting_user",
            serde_json::json!({"plan_id":"100-200-300"}),
        )
        .unwrap();
        drop(first_owner);
        // Storage is the same capability retained by actual Engine worker threads.
        let held_by_worker = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--headless")
            .env("REMOTIF_AGENT_OWNER_PROBE", "blocked")
            .output()
            .unwrap();
        println!(
            "Worker-held ownership child: {}{}",
            String::from_utf8_lossy(&held_by_worker.stdout),
            String::from_utf8_lossy(&held_by_worker.stderr)
        );
        assert!(
            held_by_worker.status.success(),
            "dropping bridge alone must not release an active worker/storage owner's lock"
        );
        drop(disk);
        let released = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--headless")
            .env("REMOTIF_AGENT_OWNER_PROBE", "released")
            .output()
            .unwrap();
        println!(
            "Released child: {}{}",
            String::from_utf8_lossy(&released.stdout),
            String::from_utf8_lossy(&released.stderr)
        );
        assert!(
            released.status.success(),
            "OS ownership must release normally and permit another native process to reopen"
        );
        let reopened = super::agent_bridge::Bridge::reopen();
        assert!(
            reopened.undo.is_some(),
            "RESTART: fresh native bridge must reopen its exact persisted undo without a filesystem recovery step"
        );
        let recovered_id = reopened.undo.as_ref().unwrap().id.clone();
        assert!(
            !reopened.undo.as_ref().unwrap().ready,
            "disk records are not approval or fresh TV verification"
        );
        assert!(
            reopened.plan.is_none() && reopened.pending.is_none(),
            "restart discards pending approval state"
        );
        assert_eq!(inbox::result(&old_request).unwrap()["status"], "cancelled");
        assert_eq!(inbox::result(&old_review).unwrap()["status"], "cancelled");
        cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                v.agent_bridge = reopened;
                cx.notify();
            })
        });
        cx.dispatch_action(AgentOpen);
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(theme::PANEL_MS + 20));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("agent-recovery-owner").is_none());
        assert!(
            cx.debug_bounds("agent-undo").is_none(),
            "Saved recovery must not occupy Motif chat"
        );
        cx.dispatch_action(Navigate {
            page: crate::studio::Page::Backups,
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("backup-motif-restore").is_some(),
            "Saved restore belongs in Backups"
        );
        assert_eq!(
            cx.update(|_, cx| view
                .read(cx)
                .agent_bridge
                .undo
                .as_ref()
                .unwrap()
                .original
                .changed
                .clone()),
            vec!["com.sony.dtv.promos"]
        );
        cx.dispatch_action(AgentUndo {
            snapshot_id: "wrong-id".into(),
        });
        cx.dispatch_action(AgentUndo {
            snapshot_id: recovered_id.clone(),
        });
        assert!(
            cx.update(|_, cx| view.read(cx).agent_bridge.undo.is_some()),
            "unverified/demo recovery never executes from disk or a forged action"
        );
        // Fixture-only completion mirrors the Engine fake's verified explicit restore below.
        inbox::mark_restored(
            &cx.update(|_, cx| view.read(cx).agent_bridge.owner().unwrap()),
            &recovered_id,
        )
        .unwrap();
        cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                v.agent_bridge = Default::default();
                cx.notify();
            })
        });
        let consumed = super::agent_bridge::Bridge::reopen();
        assert!(
            consumed.owner().is_ok() && consumed.undo.is_none(),
            "consumed persisted recovery cannot reopen as active after reacquiring ownership"
        );
        drop(consumed);
        cx.dispatch_action(AgentHome);
        println!(
            "Exclusive ownership journey passed: independent competing processes blocked before backup and while in-flight, no cancellation/replacement/consumption, worker-held lock survives bridge drop, release/reopen works. No TV I/O."
        );
        println!(
            "Restart native journey passed: durable backup -> fresh bridge/reopen -> owner/app-diff review, approval/TV verification absent on disk, old requests cancelled, demo/wrong-ID execution blocked, consumed record not reopened. No TV I/O."
        );
        println!(
            "Inbox journey passed: bounded typed request claim, consumed-ID replay rejection, untrusted approval/target fields rejected. No TV I/O."
        );
    }
    println!(
        "Agent page journey: Guided/Freeform, native prompt/config copy, no connection from copy, Escape return passed. No TV I/O."
    );

    let fixture = cx.update(|_, cx| view.read(cx).runtime.state());
    assert_eq!(
        fixture
            .categories
            .iter()
            .filter(|c| c.enabled)
            .flat_map(|c| &c.entries)
            .filter(|e| e.enabled && e.installed && !e.already_disabled)
            .count(),
        10,
        "Bravia demo fixture should have ten selected apps"
    );
    final_review_regressions(&mut cx, &view);
    shell_journey(&mut cx, &view);
    // The retired native-scene library is gone. Apply/Undo continue from a
    // cleanup preset with the same plan, confirmation and exact undo rules.
    let before_apply = cx.update(|_, cx| view.read(cx).runtime.state());
    cx.dispatch_action(ChoosePreset { index: 1 });
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().phase),
        Phase::Found
    );
    cx.dispatch_action(Apply);
    cx.dispatch_action(ToggleCategory {
        id: "telemetry".into(),
        enabled: false,
    });
    cx.dispatch_action(ConfirmApply);
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().phase),
        Phase::Found,
        "stale plan cannot apply"
    );
    cx.dispatch_action(ChoosePreset { index: 1 });
    cx.dispatch_action(Apply);
    cx.dispatch_action(ConfirmApply);
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().phase),
        Phase::Applying,
        "fresh scene confirmation must reach demo Engine flow"
    );
    wait_for(&mut cx, &view, Phase::Done);
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().snapshot_available));
    // The runtime finishes on its worker; request the view's next paint before reading copy.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("done-completion:Your changes are saved. You can undo them at any time.")
            .is_some()
    );
    assert!(cx.update(|_, cx| {
        view.read(cx)
            .studio
            .run
            .as_ref()
            .is_some_and(|run| run.settled)
    }));
    click_control(&mut cx, "run-close");
    click_control(&mut cx, "nav-Live");
    let after_apply_mirror = cx.update(|_, cx| {
        view.read(cx).mirror_panel && view.read(cx).studio.page == super::studio::Page::Mirror
    });
    println!("ASTRA completed Apply -> Live view reachable: {after_apply_mirror}");
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().phase),
        Phase::Done,
        "feature navigation must retain the completed result"
    );
    click_control(&mut cx, "nav-Overview");
    cx.dispatch_action(Restore);
    assert!(!cx.update(|_, cx| view.read(cx).runtime.state().snapshot_available));
    cx.run_until_parked();
    assert!(
        cx.debug_bounds(
            "done-completion:Your original setup is restored. You can choose another scene."
        )
        .is_some()
    );
    assert!(
        cx.debug_bounds("done-completion:Your changes are saved. You can undo them at any time.")
            .is_none()
    );
    assert!(
        cx.debug_bounds("privacy-text:Restore complete. No active changes remain.")
            .is_some()
    );
    assert!(
        cx.debug_bounds("privacy-text:You can undo these changes at any time.")
            .is_none()
    );
    click_control(&mut cx, "nav-Live");
    let after_undo_mirror = cx.update(|_, cx| {
        view.read(cx).mirror_panel && view.read(cx).studio.page == super::studio::Page::Mirror
    });
    println!("ASTRA completed Undo -> Live view reachable: {after_undo_mirror}");
    cx.dispatch_action(AgentOpen);
    cx.run_until_parked();
    std::thread::sleep(Duration::from_millis(theme::PANEL_MS + 20));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    // A real fake-Engine Agent mutation publishes through the actual native
    // completion channel. Automatic inspection uses the existing recorded TV.
    let mut agent_engine = tvadb::Engine::new(
        super::cleanup_fake::Fake {
            drop_gathin: true,
            ..Default::default()
        },
        super::cleanup_fake::Memory::default(),
        "192.0.2.1:5555".into(),
    );
    let selection = tvadb::agent::Selection {
        preset: "clean".into(),
    };
    let review = tvadb::agent::Review::preview(&mut agent_engine, selection).unwrap();
    let applied = review.execute(&mut agent_engine).unwrap();
    assert!(applied.error.is_none() && agent_engine.transport.disabled);
    let (send, receive) = std::sync::mpsc::channel();
    send.send(super::agent_bridge::Work::Applied(
        super::agent_inbox::id(),
        Box::new(super::agent_bridge::Plan {
            id: super::agent_inbox::id(),
            created: super::agent_inbox::now(),
            target: agent_engine.device.clone(),
            name: "Recorded fixture TV".into(),
            review,
        }),
        Ok(applied),
    ))
    .unwrap();
    cx.update(|_, cx| {
        view.update(cx, |v, _| {
            v.preview = super::live_preview::LivePreview::with_enabled(false);
            v.runtime.inspection_fixture = Some(true);
            {
                let mut state = v.runtime.shared.lock().unwrap();
                assert_eq!(state.phase, Phase::Done);
                state.demo = false;
                state.devices[0].id = agent_engine.device.clone();
                state.inspected_device = Some(agent_engine.device.clone());
            }
            v.agent_bridge = Default::default();
            v.agent_bridge.owner = Some(super::agent_inbox::Owner::acquire().unwrap());
            v.agent_bridge.receiver = Some(receive);
            v.agent_bridge.poll(&v.runtime);
            assert!(
                v.runtime.state().inspected_device.is_none(),
                "Agent completion invalidates inventory"
            );
        })
    });
    cx.dispatch_action(Navigate {
        page: super::studio::Page::Apps,
    });
    cx.run_until_parked();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !cx.update(|_, cx| view.read(cx).runtime.state().inventory_ready())
        && Instant::now() < deadline
    {
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
    let reinspected = cx.update(|_, cx| view.read(cx).runtime.state().inventory_ready());
    println!(
        "ASTRA post-setup Agent completion -> inventory feature automatically reinspected: {reinspected}"
    );
    assert!(
        after_apply_mirror && after_undo_mirror && reinspected,
        "ASTRA RED: Done Apply Mirror={after_apply_mirror}; Undo Mirror={after_undo_mirror}; Agent automatic inventory={reinspected}"
    );
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().phase),
        Phase::Done
    );
    assert!(
        cx.update(|_, cx| view
            .read(cx)
            .runtime
            .state()
            .categories
            .iter()
            .flat_map(|c| &c.entries)
            .any(|entry| entry.id == "com.sony.dtv.promos" && entry.already_disabled)),
        "reinspection reflects actual fake Agent mutation"
    );
    // This separate scene journey needs the full workspace, after the Agent
    // persistence checks above deliberately leave its side panel available.
    if cx.update(|_, cx| view.read(cx).agent_docked) {
        cx.dispatch_action(AgentToggle);
        std::thread::sleep(Duration::from_millis(theme::PANEL_MS + 20));
        cx.run_until_parked();
    }
    cx.dispatch_action(DiscardAll);
    cx.update(|_, cx| {
        view.update(cx, |v, _| {
            v.agent_bridge = Default::default();
            v.runtime.inspection_fixture = None;
        })
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            *v.runtime.shared.lock().unwrap() = before_apply;
            v.customize = false;
            v.confirming = false;
            v.inspector_scroll.set_offset(gpui::point(px(0.), px(0.)));
            v.focus.focus(window, cx);
        })
    });
    println!(
        "Apply journey passed: stale confirmation rejected, demo apply and undo. No TV I/O."
    );
    // Same native journey: a synthetic accepted socket is slow across two 200ms polls.
    {
        use std::{
            io::{self, Read},
            sync::{
                Arc,
                atomic::{AtomicBool, AtomicUsize, Ordering},
            },
        };
        struct SlowDummy {
            reads: Arc<AtomicUsize>,
            cancel_on_read: Option<Arc<AtomicBool>>,
            stall: bool,
        }
        impl Read for SlowDummy {
            fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
                let poll = self.reads.fetch_add(1, Ordering::SeqCst);
                if poll < 2 || self.stall {
                    std::thread::sleep(Duration::from_millis(210));
                    if let Some(cancel) = &self.cancel_on_read {
                        cancel.store(true, Ordering::SeqCst);
                    }
                    return Err(io::ErrorKind::TimedOut.into());
                }
                bytes[0] = 0;
                Ok(1)
            }
        }
        let reads = Arc::new(AtomicUsize::new(0));
        let mut connections = 0;
        let cancel = Arc::new(AtomicBool::new(false));
        let accepted = super::mirror_native::connect_video(
            || {
                connections += 1;
                Ok(SlowDummy {
                    reads: reads.clone(),
                    cancel_on_read: None,
                    stall: false,
                })
            },
            || Ok(()),
            &cancel,
            Instant::now() + Duration::from_secs(5),
        );
        assert!(accepted.is_ok());
        assert_eq!(
            connections, 1,
            "a delayed dummy must retain the sole accepted video socket"
        );
        assert_eq!(reads.load(Ordering::SeqCst), 3);
        for cancelled in [true, false] {
            let reads = Arc::new(AtomicUsize::new(0));
            let mut connections = 0;
            let cancel = Arc::new(AtomicBool::new(false));
            let started = Instant::now();
            let result = super::mirror_native::connect_video(
                || {
                    connections += 1;
                    Ok(SlowDummy {
                        reads: reads.clone(),
                        cancel_on_read: cancelled.then(|| cancel.clone()),
                        stall: true,
                    })
                },
                || Ok(()),
                &cancel,
                started
                    + if cancelled {
                        Duration::from_secs(5)
                    } else {
                        Duration::from_millis(30)
                    },
            );
            assert!(result.is_err());
            assert_eq!(connections, 1);
            assert!(started.elapsed() < Duration::from_millis(500));
        }
        println!(
            "MIRROR R1 dummy: two slow 210ms polls keep one accepted connection; cancellation and overall deadline stop without redial"
        );
    }
    // Ordinary shutdown uses the same coordinator as app Quit, OS Close and Drop.
    // This worker owns a real local decoder; its cleanup transport is deliberately fake/offline.
    if let Some(ffmpeg) = super::native::ffmpeg_executable() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc,
        };
        #[derive(Default)]
        struct OfflineCleanup {
            journal: Option<std::path::PathBuf>,
            identity: Vec<u8>,
            directory_effect: bool,
        }
        impl tvadb::Transport for OfflineCleanup {
            fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
                if let Some(path) = &self.journal {
                    if args.last().is_some_and(|a| a == "getprop") {
                        return Ok(self.identity.clone());
                    }
                    if args.iter().any(|a| a == "mkdir") {
                        let intent: serde_json::Value =
                            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
                        assert_eq!(
                            intent["resources"]["directory"], "Uncertain",
                            "durable intent must precede the simulated remote side effect"
                        );
                        assert_eq!(intent["cleanup_complete"], false);
                        self.directory_effect = true;
                        return Err("fixture cancelled after mkdir side effect".into());
                    }
                    panic!("uncertain directory must never be removed: {args:?}");
                }
                Err("fixture TV disconnected".into())
            }
        }
        let directory = std::env::current_dir()
            .unwrap()
            .join("target/task5/r1/shutdown-fixture");
        let snapshot = tvadb::Snapshot {
            agent_enabled_settings: Default::default(), version: 1, device: "fixture-tv".into(), device_info: "[ro.serialno]: [FAKE-SHUTDOWN-TV]\n[ro.product.manufacturer]: [Fixture]\n[ro.product.model]: [Headless]\n[sys.unrelated]: [diagnostic-only]\n".into(),
            enabled: Default::default(), disabled: Default::default(), home: "fixture/.Home".into(), role_dump: String::new(), home_holders: Vec::new(),
            accessibility: String::new(), accessibility_enabled: "0".into(), input_method: String::new(), changed: Vec::new(), launcher_existed: false,
            global_settings: Default::default(), home_changed: false, dns_changed: Some(false), dns_applied: None, stock_home_changed: Vec::new(), session_id: "fixture".into(), self_repair_granted: false,
        };
        let mut cleanup = super::mirror_native::Cleanup {
            plan: tvadb::mirror::Plan {
                target: "fixture-tv".into(),
                snapshot,
                session: "01234567".into(),
                backup: "mirror-fixture.json".into(),
            },
            resources: tvadb::mirror::Resources {
                directory: tvadb::mirror::Directory::Owned,
                forward: tvadb::mirror::Forward::Owned(43123),
            },
            journal: directory.join("resources.json"),
            complete: false,
        };
        cleanup.save().unwrap();
        // Same native journal flow, with a side effect followed by cancellation.
        let mut uncertain = cleanup.clone();
        uncertain.resources = tvadb::mirror::Resources::default();
        uncertain.journal = directory.join("uncertain-resources.json");
        let mut failed_acquisition = OfflineCleanup {
            journal: Some(uncertain.journal.clone()),
            identity: uncertain.plan.snapshot.device_info.as_bytes().to_vec(),
            directory_effect: false,
        };
        let plan = uncertain.plan.clone();
        assert!(
            plan.upload_and_forward(&mut failed_acquisition, "unused-fixture.jar", |resources| {
                uncertain.resources = resources;
                uncertain.save()
            })
            .unwrap_err()
            .contains("after mkdir side effect")
        );
        assert!(failed_acquisition.directory_effect);
        assert!(
            uncertain
                .run(&mut failed_acquisition)
                .unwrap_err()
                .contains("unresolved")
        );
        let intent: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&uncertain.journal).unwrap()).unwrap();
        assert_eq!(intent["resources"]["directory"], "Uncertain");
        assert_eq!(intent["cleanup_complete"], false);
        println!(
            "MIRROR final journal: durable Uncertain precedes mkdir effect; cancellation retains the incomplete journal"
        );
        let mirror = super::mirroring::Mirror::new(false);
        *mirror.active_recovery.lock().unwrap() = Some(cleanup.journal.clone());
        mirror.shared.lock().unwrap().worker = true;
        let shared = mirror.shared.clone();
        let cancel = mirror.cancel.clone();
        let decoder_cancel = cancel.clone();
        let children_reaped = Arc::new(AtomicBool::new(false));
        let reaped = children_reaped.clone();
        let (first_frame, ready) = mpsc::channel();
        let h264 = include_bytes!("../assets/fixtures/mirror.h264");
        let mut wire = vec![0];
        wire.extend_from_slice(b"h264");
        wire.extend_from_slice(&160u32.to_be_bytes());
        wire.extend_from_slice(&90u32.to_be_bytes());
        wire.extend_from_slice(&0u64.to_be_bytes());
        wire.extend_from_slice(&(h264.len() as u32).to_be_bytes());
        wire.extend_from_slice(h264);
        mirror.spawn_worker(move || {
            let result = super::mirror_decoder::decode(
                &ffmpeg,
                std::io::Cursor::new(wire),
                cancel.clone(),
                0,
                || {},
                move |_| {
                    first_frame.send(()).unwrap();
                    while !decoder_cancel.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                },
            );
            assert!(result.unwrap_err().contains("cancelled")); // Decoder returns only after its owned child/pipe workers are reaped.
            reaped.store(true, Ordering::SeqCst);
            assert!(cleanup.run(&mut OfflineCleanup::default()).is_err());
            let mut state = shared.lock().unwrap();
            state.pending = Some(cleanup);
            state.worker = false;
            state.status = super::mirroring::Status::CleanupNeeded;
        });
        ready.recv_timeout(Duration::from_secs(3)).unwrap();
        let started = Instant::now();
        let shutdown = mirror.shutdown();
        assert!(shutdown.workers_complete && children_reaped.load(Ordering::SeqCst));
        assert!(started.elapsed() < Duration::from_secs(5));
        let recovery = shutdown.recovery.unwrap();
        let index: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&recovery).unwrap()).unwrap();
        let journal: serde_json::Value =
            serde_json::from_slice(&std::fs::read(directory.join("resources.json")).unwrap())
                .unwrap();
        assert_eq!(index["cleanup_complete"], false);
        assert_eq!(journal["owned_forward"], 43123);
        assert_eq!(journal["owned_directory"], true);
        assert!(
            journal["identity"]
                .as_str()
                .unwrap()
                .contains("sys.unrelated")
        );
        assert_eq!(journal["stable_identity"]["serial"], "FAKE-SHUTDOWN-TV");
        println!(
            "MIRROR R1 normal quit: owned decoder reaped before barrier returns ({:?}); failed remote cleanup retains discoverable {}",
            started.elapsed(),
            recovery.display()
        );
        drop(mirror);
        let disposable = super::mirroring::Mirror::new(false);
        let cancel = disposable.cancel.clone();
        let released = Arc::new(AtomicBool::new(false));
        let released_worker = released.clone();
        disposable.spawn_worker(move || {
            while !cancel.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(40));
            released_worker.store(true, Ordering::SeqCst);
        });
        drop(disposable);
        assert!(
            released.load(Ordering::SeqCst),
            "normal last-window/view Drop must wait for owned work"
        );
        let bounded = super::mirroring::Mirror::new(false);
        *bounded.active_recovery.lock().unwrap() = Some(recovery.clone());
        let (done, finished) = mpsc::channel();
        bounded.spawn_worker(move || {
            std::thread::sleep(Duration::from_millis(150));
            done.send(()).unwrap();
        });
        let started = Instant::now();
        let timed_out = bounded.shutdown_with_timeout(Duration::from_millis(30));
        assert!(!timed_out.workers_complete && timed_out.recovery.as_ref() == Some(&recovery));
        assert!(started.elapsed() < Duration::from_millis(100));
        assert!(recovery.is_file());
        finished.recv_timeout(Duration::from_secs(1)).unwrap();
        drop(bounded);
        println!(
            "MIRROR R1 disposal barrier waits; bounded timeout retains the session journal; no TV or user Full process effects"
        );
    }
    // Extend this existing native journey: same local demo, real local decoder, no TV transport.
    if cx.update(|_, cx| view.read(cx).agent_docked) {
        cx.dispatch_action(AgentToggle);
        std::thread::sleep(Duration::from_millis(200));
        cx.run_until_parked();
    }
    cx.dispatch_action(DemoFound);
    cx.dispatch_action(MirrorOpen);
    cx.run_until_parked();
    // Let the inspector finish opening before checking automatic live status.
    std::thread::sleep(Duration::from_millis(theme::PANEL_MS + 20));
    cx.run_until_parked();
    assert!(cx.debug_bounds("mirror-stage-start").is_none());
    cx.dispatch_action(MirrorRequest); // Demo and Offline must not prepare/start a TV session.
    assert_eq!(
        cx.update(|_, cx| view.read(cx).mirror.status()),
        super::mirroring::Status::Idle
    );
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.mirror.fixture(super::mirroring::Status::Starting, None);
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.dispatch_action(MirrorStop);
    assert_eq!(
        cx.update(|_, cx| view.read(cx).mirror.status()),
        super::mirroring::Status::Idle
    );
    if super::native::ffmpeg_executable().is_some() {
        cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                cx.notify();
                v.mirror.fixture(super::mirroring::Status::Streaming, None);
                v.poll_preview();
                assert!(v.live_image.is_some() && v.previous_image.is_none() && v.mirror_frame);
                assert_eq!(v.mirror.latest().unwrap().id, 8);
            })
        });
        cx.run_until_parked();
        cx.dispatch_action(MirrorStop);
        assert!(cx.update(|_, cx| view.read(cx).mirror.latest().is_none()));
        // Cancel while a real local decoder is delivering the first frame.
        use std::sync::{
            Arc,
            atomic::{AtomicBool, AtomicUsize, Ordering},
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let delivered = Arc::new(AtomicUsize::new(0));
        let count = delivered.clone();
        let h264 = include_bytes!("../assets/fixtures/mirror.h264");
        let mut wire = vec![0];
        wire.extend_from_slice(b"h264");
        wire.extend_from_slice(&160u32.to_be_bytes());
        wire.extend_from_slice(&90u32.to_be_bytes());
        wire.extend_from_slice(&0u64.to_be_bytes());
        wire.extend_from_slice(&(h264.len() as u32).to_be_bytes());
        wire.extend_from_slice(h264);
        let started = Instant::now();
        let result = super::mirror_decoder::decode(
            &super::native::ffmpeg_executable().unwrap(),
            std::io::Cursor::new(wire),
            cancel,
            0,
            || {},
            move |_| {
                count.fetch_add(1, Ordering::SeqCst);
                stop.store(true, Ordering::SeqCst);
            },
        );
        assert!(result.unwrap_err().contains("cancelled"));
        assert_eq!(delivered.load(Ordering::SeqCst), 1);
        assert!(started.elapsed() < Duration::from_secs(3));
        println!(
            "MIRROR cancellation: one frame then cancel; owned decoder joined in {:?}",
            started.elapsed()
        );
    }
    let mut malformed = std::io::Cursor::new(b"P6\n999999999 999999999\n255\n".to_vec());
    assert!(tvadb::mirror::read_ppm(&mut malformed).is_err());
    assert!(
        tvadb::mirror::read_ppm(&mut std::io::Cursor::new(b"P6\n1 1\n255\n\0".to_vec())).is_err()
    );
    assert!(tvadb::mirror::read_ppm(&mut std::io::Cursor::new(vec![b'X'; 129])).is_err());
    assert!(
        tvadb::mirror::read_packet(&mut std::io::Cursor::new(
            [vec![0; 8], u32::MAX.to_be_bytes().to_vec()].concat()
        ))
        .is_err()
    );
    let now = Instant::now();
    let mut adaptive = tvadb::mirror::Adaptation::new(0, now);
    assert!(adaptive.observe(0, now).is_none());
    let mut next = None;
    for i in 1..=15 {
        next = adaptive.observe(
            i * 33_333,
            now + Duration::from_micros(i * 33_333 + 300_000),
        );
    }
    assert_eq!(next, Some(1));
    let mut stable = tvadb::mirror::Adaptation::new(1, now);
    assert!(stable.observe(0, now).is_none());
    assert_eq!(
        stable.observe(31_000_000, now + Duration::from_secs(31)),
        Some(0)
    );
    println!(
        "MIRROR bounded parser rejects oversized/truncated input; fake local backlog lowers resolution/bitrate and stable progress raises it; no hardware measurements"
    );
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            for (target, visible) in [
                (None, true),
                (Some("another-tv"), true),
                (Some("fixture-tv"), false),
            ] {
                v.mirror.fixture(super::mirroring::Status::Review, None);
                v.mirror.shared.lock().unwrap().target = Some("fixture-tv".into());
                v.mirror.follow(target, visible);
                assert_eq!(v.mirror.status(), super::mirroring::Status::Idle);
                assert!(v.mirror.latest().is_none());
            }
            v.mirror.fixture(super::mirroring::Status::Fallback, None);
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("mirror-stage-start").is_none());
    // Existing native journey: reachable mirror -> Settings -> Restore with a saved backup.
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.runtime.shared.lock().unwrap().snapshot_available = true;
            cx.notify();
        })
    });
    cx.update(|w, cx| view.read(cx).focus.clone().focus(w, cx));
    cx.dispatch_action(Settings);
    cx.run_until_parked();
    click_control(&mut cx, "settings-section-backups");
    click_control(&mut cx, "settings-restore");
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().phase),
        Phase::Done
    );
    assert!(
        cx.debug_bounds("mirror-stage-start").is_none(),
        "Restore result must replace the mirror inspector"
    );
    assert!(cx.debug_bounds("operation-result").is_some());
    assert!(!cx.update(|_, cx| view.read(cx).mirror_panel || view.read(cx).ip_privacy.revealed));
    cx.dispatch_action(DemoFound);
    cx.dispatch_action(MirrorOpen);
    cx.dispatch_action(Settings);
    cx.run_until_parked();
    press(&mut cx, "escape");
    assert!(
        cx.update(|w, cx| !view.read(cx).settings
            && !view.read(cx).mirror_panel
            && view.read(cx).focus.is_focused(w)),
        "Settings must return to mounted root focus after mirror dismissal"
    );
    cx.dispatch_action(MirrorOpen);
    cx.dispatch_action(Customize);
    cx.run_until_parked();
    assert!(cx.update(|_, cx| view.read(cx).customize));
    assert!(cx.debug_bounds("mirror-stage-start").is_none());
    press(&mut cx, "escape");
    assert!(!cx.update(|_, cx| view.read(cx).customize || view.read(cx).mirror_panel));
    assert!(cx.debug_bounds("nav-Live").is_some(), "Live stays one step away");
    cx.dispatch_action(MirrorOpen);
    cx.dispatch_action(Apply);
    cx.run_until_parked();
    assert!(cx.update(|_, cx| view.read(cx).confirming));
    assert!(cx.debug_bounds("mirror-stage-start").is_none());
    press(&mut cx, "escape");
    assert!(!cx.update(|_, cx| view.read(cx).confirming || view.read(cx).mirror_panel));
    assert!(cx.debug_bounds("nav-Live").is_some(), "Live stays one step away");
    cx.dispatch_action(MirrorOpen);
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            let mut state = v.runtime.shared.lock().unwrap();
            state.phase = Phase::Error;
            state.detail = "Fixture connection ended".into();
            cx.notify();
        })
    });
    cx.run_until_parked();
    // Live TV owns the error state now instead of snapping to Overview.
    assert_eq!(
        cx.update(|_, cx| view.read(cx).studio.page),
        super::studio::Page::Mirror,
        "an asynchronous connection error must not leave Live TV"
    );
    assert!(
        cx.debug_bounds("mirror-stage-message").is_some(),
        "Live TV must show its own honest connection status"
    );
    assert!(
        cx.debug_bounds("mirror-stage-start").is_none(),
        "asynchronous connection error must win the mirror route"
    );
    cx.dispatch_action(Navigate {
        page: super::studio::Page::Home,
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("operation-error").is_some(),
        "the operation failure must remain visible on Overview"
    );
    println!(
        "MIRROR final navigation: Settings Restore result and connection error are visible; Escape dismisses visible Customize and Apply confirmation"
    );
    cx.dispatch_action(MirrorClose);
    assert!(!cx.update(|_, cx| view.read(cx).mirror_panel || view.read(cx).ip_privacy.revealed));
    cx.dispatch_action(DemoFound);

    // Review regressions use rendered hit bounds and actual keyboard events.
    let mut failures = Vec::new();
    cx.dispatch_action(Customize);
    cx.run_until_parked();
    let disclosure = cx
        .debug_bounds("show-every-app")
        .expect("visible disclosure");
    cx.simulate_click(disclosure.center(), Default::default());
    cx.run_until_parked();
    if cx.update(|_, cx| view.read(cx).selected_category.is_some()) {
        failures.push("Show every app skips the category browser");
    }
    assert!(cx.update(|_, cx| view.read(cx).app_categories));
    let category_count = fixture.categories.len();
    for source_index in 0..category_count {
        for _ in 0..source_index {
            cx.simulate_keystrokes("down");
            cx.run_until_parked();
        }
        press(&mut cx, "enter");
        assert_eq!(
            cx.update(|_, cx| view.read(cx).selected_category),
            Some(source_index),
            "every category must open through the rendered keyboard path"
        );
        let category = cx.update(|_, cx| view.read(cx).selected_category);
        cx.simulate_keystrokes("ctrl-,");
        assert!(cx.update(|_, cx| view.read(cx).settings));
        cx.simulate_keystrokes("escape");
        if cx.update(|_, cx| view.read(cx).settings || view.read(cx).selected_category != category)
        {
            failures.push("Escape must dismiss Settings before the underlying category");
        }
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.update(
            |_, cx| view.read(cx).app_categories && view.read(cx).selected_category.is_none()
        ));
    }
    // A pointer category route uses the actual rendered row bounds too.
    let category = cx.debug_bounds("app-category-1").unwrap();
    cx.simulate_click(category.center(), Default::default());
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| view.read(cx).selected_category), Some(1));
    cx.simulate_keystrokes("escape escape escape");
    cx.dispatch_action(Customize);
    cx.simulate_resize(size(px(1120.), px(680.)));
    cx.run_until_parked();
    cx.update(|w, cx| view.read(cx).row_focus[0].clone().focus(w, cx));
    for _ in 0..5 {
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
    }
    if cx.update(|_, cx| view.read(cx).last_choice_focus) != Some(5) {
        failures.push("DNS focus must use visible row position 5 for scrolling");
    }
    cx.update(|_,cx| {
        let v=view.read(cx);
        let item=v.custom_scroll.bounds_for_item(5).unwrap();
        let viewport=v.custom_scroll.bounds();
        let offset=v.custom_scroll.offset();
        assert!(item.top()+offset.y>=viewport.top() && item.bottom()+offset.y<=viewport.bottom(),"focused DNS row must be fully visible at minimum size: item={item:?} viewport={viewport:?} offset={offset:?}");
    });
    cx.simulate_keystrokes("ctrl-,");
    cx.simulate_keystrokes("escape");
    assert!(
        cx.update(|w, cx| !view.read(cx).settings
            && view.read(cx).customize
            && view.read(cx).row_focus[5].is_focused(w)),
        "Settings must return focus to the underlying DNS row"
    );
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.customize = false;
            cx.notify();
        })
    });
    cx.update(|w, cx| view.read(cx).focus.clone().focus(w, cx));
    cx.dispatch_action(DemoDone);
    cx.dispatch_action(Settings);
    cx.run_until_parked();
    click_control(&mut cx, "settings-section-backups");
    assert!(
        cx.debug_bounds("settings-restore").is_some(),
        "visible restore control"
    );
    // The Settings grid is taller than a 720px window; its pane must scroll.
    reveal(&mut cx, "settings-restore");
    let restore = cx.debug_bounds("settings-restore").expect("restore control");
    let height = cx.update(|w, _| f32::from(w.viewport_size().height));
    assert!(
        f32::from(restore.bottom()) <= height - 64.,
        "Settings restore must be reachable above the footer: {restore:?}"
    );
    cx.simulate_click(restore.center(), Default::default());
    cx.run_until_parked();
    if cx.update(|_, cx| view.read(cx).settings) {
        failures.push("Restore result is concealed by Settings");
    }
    assert!(
        failures.is_empty(),
        "Review navigation regressions: {failures:?}"
    );
    assert!(cx.update(|_, cx| {
        let state = view.read(cx).runtime.state();
        state.phase == Phase::Done && !state.snapshot_available
    }));
    cx.dispatch_action(DemoRestoring);
    cx.dispatch_action(Settings);
    let restoring = cx.update(|_, cx| view.read(cx).runtime.state());
    assert_eq!(
        super::customize::backup_status(&restoring),
        "Restoring your original home and settings."
    );
    cx.simulate_keystrokes("escape");
    assert!(
        cx.update(|_, cx| !view.read(cx).settings
            && view.read(cx).runtime.state().phase == Phase::Restoring)
    );
    assert!((super::chrome::connecting_alpha(0.5, false) - 0.4).abs() < 0.001);
    assert_eq!(super::chrome::connecting_alpha(0.5, true), 1.);
    cx.dispatch_action(DemoFound);
    cx.simulate_resize(size(px(1280.), px(720.)));
    cx.update(|w, cx| view.read(cx).focus.clone().focus(w, cx));
    // Real Ctrl+K query + Enter must dispatch the selected command.
    palette_run(&mut cx, "Choose Light cleanup");
    assert_eq!(cx.update(|_, cx| view.read(cx).runtime.state().preset), 0);
    cx.dispatch_action(ChoosePreset { index: 2 });
    cx.dispatch_action(Settings);
    assert!(
        !cx.update(|_, cx| view.read(cx).advanced),
        "Advanced starts off"
    );
    cx.simulate_keystrokes("enter");
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().phase),
        Phase::Found,
        "Enter on Settings must not Apply"
    );
    assert!(
        cx.update(|_, cx| view.read(cx).settings),
        "unfocused Enter cannot bypass Settings"
    );
    cx.dispatch_action(Settings);
    cx.dispatch_action(AdvancedMode);
    cx.dispatch_action(Customize);
    let state = cx.update(|_, cx| view.read(cx).runtime.state());
    assert!(
        state
            .categories
            .iter()
            .filter(|c| c.id == "ask_first" || c.id == "dns" || c.id == "unknown")
            .all(|c| !c.enabled)
    );
    let entry = state
        .categories
        .iter()
        .flat_map(|c| &c.entries)
        .next()
        .unwrap()
        .id
        .clone();
    cx.dispatch_action(ToggleCategory {
        id: "telemetry".into(),
        enabled: false,
    });
    cx.dispatch_action(ToggleEntry {
        id: entry.clone(),
        enabled: false,
    });
    let state = cx.update(|_, cx| view.read(cx).runtime.state());
    assert!(
        !state
            .categories
            .iter()
            .find(|c| c.id == "telemetry")
            .unwrap()
            .enabled
    );
    assert!(
        !state
            .categories
            .iter()
            .flat_map(|c| &c.entries)
            .find(|e| e.id == entry)
            .unwrap()
            .enabled
    );
    let reduced_count = cx.update(|_, cx| super::selected_count(&view.read(cx).runtime.state()));
    assert!(
        reduced_count < 10,
        "Choices must update the displayed cleanup count"
    );
    cx.dispatch_action(ExpandCategory {
        id: "manufacturer_content".into(),
    });
    assert!(cx.update(|_, cx| view.read(cx).selected_category.is_some()));
    cx.dispatch_action(MirrorOpen);
    cx.run_until_parked();
    assert!(cx.debug_bounds("mirror-stage-start").is_none());
    palette_run(&mut cx, "Apply selected changes");
    assert!(!cx.update(|_, cx| view.read(cx).mirror_panel));
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().phase),
        Phase::Found,
        "Apply must first open a local confirmation"
    );
    cx.dispatch_action(ConfirmApply);
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().phase),
        Phase::Applying
    );
    cx.run_until_parked();
    assert!(cx.debug_bounds("operation-progress").is_some());
    assert!(cx.debug_bounds("mirror-stage-start").is_none());
    wait_for(&mut cx, &view, Phase::Done);
    // wait_for observes the worker's shared phase; explicitly paint that state
    // before reading native bounds, even if it changed after the final pump.
    cx.update(|_, cx| view.update(cx, |_, cx| cx.notify()));
    cx.run_until_parked();
    assert!(cx.debug_bounds("operation-result").is_some());
    assert!(cx.debug_bounds("mirror-stage-start").is_none());
    println!(
        "MIRROR final Commands Apply: visible confirmation -> operation progress -> Done result; no stale mirror inspector"
    );
    cx.dispatch_action(Compare { fraction: 0.23 });
    assert!((cx.update(|_, cx| view.read(cx).slider) - 0.23).abs() < 0.001);
    cx.dispatch_action(MainAction);
    assert!(
        cx.update(|_, cx| view.read(cx).acknowledged),
        "Done must acknowledge locally without exporting"
    );
    cx.update(|_, cx| {
        view.update(cx, |this, cx| {
            this.dragging = true;
            this.comparison.velocity = 2.;
            this.release_comparison(cx);
            assert_eq!(this.comparison.target, 0.5);
            assert!(this.comparison.active());
        })
    });
    assert!(super::rubber_band(-0.5) > -0.5 && super::rubber_band(-0.5) < 0.);
    assert!(super::rubber_band(1.5) > 1. && super::rubber_band(1.5) < 1.5);
    palette_run(&mut cx, "Undo all changes");
    let state = cx.update(|_, cx| view.read(cx).runtime.state());
    assert!(!state.snapshot_available);
    assert!(state.status.contains("restored"));
    cx.simulate_keystrokes("ctrl-k");
    assert!(cx.update(|_, cx| view.read(cx).palette));
    cx.dispatch_action(CloseCommands);
    assert!(!cx.update(|_, cx| view.read(cx).palette));
    cx.dispatch_action(PreviewState {
        name: "need-help".into(),
    });
    assert!(cx.update(|_, cx| view.read(cx).phase_started.elapsed().as_secs() >= 45));
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().devices.is_empty()));
    cx.dispatch_action(PreviewState {
        name: "allow".into(),
    });
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().devices[0].state.clone()),
        "unauthorized"
    );
    cx.dispatch_action(PreviewState {
        name: "tv-asleep".into(),
    });
    let interrupted = cx.update(|_, cx| view.read(cx).runtime.state());
    assert!(interrupted.demo && interrupted.interrupted_apply && interrupted.snapshot_available);
    assert!(
        cx.update(|_, cx| view.read(cx).preview_target.is_none()),
        "fixtures cancel real preview before rendering"
    );
    cx.dispatch_action(Restore);
    assert!(
        !cx.update(|_, cx| view.read(cx).runtime.state().snapshot_available),
        "one Restore action must complete the safe demo restore"
    );
    cx.dispatch_action(PreviewState {
        name: "already-clean".into(),
    });
    let clean = cx.update(|_, cx| view.read(cx).runtime.state());
    assert!(clean.demo && clean.verified_home && clean.changed_count == 0);
    let quads = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.painted_quads().len()
    });
    // Text and icons are glyph runs, not quads; a blank window paints only its
    // background and frame.
    assert!(quads >= 10, "native render must paint the actual view");
    super::cleanup_journey::portable();
    super::cleanup_journey::native(&mut cx, &view);
    println!(
        "GPUI action flow passed: Ctrl+K query/Enter Detect, Light preset, Apply and Restore; inline Customize/live count; local Done; comparison inertia/snaps/rubber band. No TV I/O."
    );
}
#[cfg(test)]
#[gpui::test]
#[ignore = "timing-sensitive mega-journey; run with --ignored after a UI change"]
fn focused_native_action_flow(cx: &mut TestAppContext) {
    run(cx);
}

#[cfg(test)]
#[gpui::test]
fn live_keyboard_hint_is_static_across_stream_states(cx: &mut TestAppContext) {
    cx.update(theme::install);
    let window = cx.add_window(TvApp::new);
    let view = window.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.dispatch_action(DemoFound);
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.onboarded = true;
            v.onboarding_forced = false;
            v.studio.page = super::studio::Page::Mirror;
            v.mirror_panel = true;
            cx.notify();
        })
    });
    cx.run_until_parked();
    let mut expected = None;
    for status in [
        super::mirroring::Status::Streaming,
        super::mirroring::Status::Fallback,
        super::mirroring::Status::Idle,
        super::mirroring::Status::Starting,
        super::mirroring::Status::Streaming,
    ] {
        cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                v.mirror.fixture(status, None);
                cx.notify();
            })
        });
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
        let bounds = cx.debug_bounds("live-keyboard").expect("stable overlay");
        match expected {
            None => expected = Some(bounds),
            Some(first) => assert_eq!(first, bounds, "overlay moved or resized for {status:?}"),
        }
        assert!(
            cx.debug_bounds("live-keyboard-label").is_some(),
            "fixed label must render for {status:?}"
        );
        assert!(
            cx.debug_bounds("live-keyboard:paused").is_none(),
            "no stream-state selector may exist"
        );
    }
}

#[cfg(test)]
#[gpui::test]
fn error_phase_keeps_live_tv_reachable(cx: &mut TestAppContext) {
    cx.update(theme::install);
    let window = cx.add_window(TvApp::new);
    let view = window.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.dispatch_action(DemoFound);
    cx.run_until_parked();
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.runtime.shared.lock().unwrap().phase = Phase::Error;
            v.runtime.shared.lock().unwrap().detail = "Your TV needs a little help".into();
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.dispatch_action(Navigate {
        page: super::studio::Page::Mirror,
    });
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| view.read(cx).studio.page),
        super::studio::Page::Mirror,
        "Live TV must stay open in the connection-error state"
    );
    assert!(
        cx.debug_bounds("live-stage-page").is_some(),
        "the Live TV surface must render its own reconnection state"
    );
    // An operation/security failure has no connection_error marker and must
    // never be rewritten as a successful connection.
    cx.update(|_, cx| view.update(cx, |v, _| v.poll_preview()));
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().phase),
        Phase::Error,
        "a non-connection failure must keep its error state"
    );
    // A connection-health error retries the same device, but only a real probe
    // may restore Found; demo mode must not fabricate success.
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.runtime.shared.lock().unwrap().connection_error =
                Some("demo".into());
            cx.notify();
        })
    });
    cx.update(|_, cx| view.update(cx, |v, _| v.poll_preview()));
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().phase),
        Phase::Error,
        "only a successful probe may clear a connection error"
    );
    assert_eq!(
        cx.update(|_, cx| view.read(cx).studio.page),
        super::studio::Page::Mirror,
        "Live TV must stay open while reconnecting"
    );
}

#[cfg(test)]
#[gpui::test]
fn real_shell_capture_navigation_stays_offline(cx: &mut TestAppContext) {
    let read_only = super::runtime::Runtime::with_access(super::runtime::DeviceAccess::ReadOnly);
    read_only.apply();
    read_only.restore();
    read_only.pair("unused:5555".into(), "123456".into());
    assert_eq!(read_only.state().phase, Phase::Setup);
    assert!(!read_only.state().busy && !read_only.state().demo);
    cx.update(theme::install);
    let window = cx.add_window(|window, cx| {
        TvApp::with_access(window, cx, super::runtime::DeviceAccess::Offline)
    });
    let view = window.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(1280.), px(720.)));
    cx.run_until_parked();
    let brand = cx.debug_bounds("brand-2").expect("brand control");
    cx.simulate_click(brand.center(), Default::default());
    assert_eq!(cx.update(|_, cx| view.read(cx).brand), 2);
    for expected_step in 1..=3 {
        cx.run_until_parked();
        let next = cx.debug_bounds("setup-next").expect("setup next control");
        if expected_step == 1 {
            cx.simulate_click(next.center(), Default::default());
        } else {
            press(&mut cx, if expected_step == 2 { "space" } else { "enter" });
        }
        assert_eq!(cx.update(|_, cx| view.read(cx).setup_step), expected_step);
    }
    cx.run_until_parked();
    cx.simulate_event(gpui::ScrollEvent {
        position: gpui::point(px(1050.), px(560.)),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-600.))),
        modifiers: Default::default(),
        touch_phase: gpui::TouchPhase::Moved,
            source: Default::default(),
    });
    cx.run_until_parked();
    let guide = cx.debug_bounds("setup-source").expect("guide control");
    cx.simulate_click(guide.center(), Default::default());
    assert_eq!(
        cx.opened_url().as_deref(),
        Some(super::setup::guide(2).source)
    );
    // Tab from the clicked guide wraps to chrome, then through the local setup
    // controls. Clicking address opens Settings; Escape returns to setup.
    let manual = cx.debug_bounds("manual-toggle").unwrap();
    cx.simulate_click(manual.center(), Default::default());
    cx.run_until_parked();
    assert!(cx.update(|_, cx| view.read(cx).settings));
    assert!(address_takes_typing(&mut cx, &view), "Manual focuses the address");
    {
        let address = cx.debug_bounds("tv-address").unwrap();
        let page = cx.debug_bounds("settings-page");
        let viewport = cx.update(|w, _| w.viewport_size());
        assert!(
            address.bottom() < px(620.),
            "tv-address bottom {} bounds {address:?} settings-page {page:?} viewport {viewport:?}",
            f32::from(address.bottom())
        );
    }
    cx.simulate_keystrokes("escape");
    press(&mut cx, "space");
    assert!(
        cx.update(|_, cx| view.read(cx).settings),
        "Space on address disclosure must reopen Settings"
    );
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let look = cx.debug_bounds("setup-next").unwrap();
    cx.simulate_click(look.center(), Default::default());
    assert!(cx.update(
        |_, cx| view.read(cx).toast.as_ref().is_some_and(|(message, _)| {
            message.starts_with("TV connections and changes are off in this preview.")
        })
    ));
    // Keyboard activation uses the real control focus reached by pointer.
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.toast = None;
            cx.notify();
        })
    });
    press(&mut cx, "space");
    assert!(
        cx.update(|_, cx| view.read(cx).toast.is_some()),
        "Keyboard Detect must explain preview restrictions too"
    );
    assert_eq!(cx.update(|_, cx| view.read(cx).setup_step), 3);
    // The same disclosure opens and focuses the actual Advanced address form.
    cx.update(|w, cx| view.read(cx).focus.clone().focus(w, cx));
    cx.dispatch_action(AdvancedMode);
    cx.run_until_parked();
    let manual = cx.debug_bounds("manual-toggle").unwrap();
    cx.simulate_click(manual.center(), Default::default());
    cx.run_until_parked();
    assert!(cx.update(|_, cx| view.read(cx).manual));
    assert!(address_takes_typing(&mut cx, &view), "Advanced focuses the address");
    assert!(cx.debug_bounds("tv-address").unwrap().bottom() < px(620.));
    cx.simulate_keystrokes("escape");
    // These genuine actions must be inert in a review shell, even if clicked.
    cx.dispatch_action(Detect);
    cx.dispatch_action(Apply);
    cx.dispatch_action(Restore);
    cx.run_until_parked();
    cx.update(|window, cx| {
        let app = view.read(cx);
        let state = app.runtime.state();
        assert_eq!(app.setup_step, 3);
        assert_eq!(state.phase, Phase::Setup);
        assert!(!state.demo && !state.busy && !state.verified_home);
        assert!(state.devices.is_empty() && state.preview.is_none());
        assert_eq!(state.changed_count, 0);
        window.draw(cx).clear(cx);
        assert!(window.painted_quads().len() > 20);
    });
}

// Task 2 extends this existing fake/native harness; no separate test suite.
fn debloat_journey(cx: &mut VisualTestContext, view: &Entity<TvApp>) {
    fn idle(cx: &mut VisualTestContext, view: &Entity<TvApp>) {
        let deadline = Instant::now() + Duration::from_secs(7);
        while cx.update(|_, cx| view.read(cx).runtime.state().busy) {
            assert!(Instant::now() < deadline, "cleanup demo timed out");
            std::thread::sleep(Duration::from_millis(10));
            cx.run_until_parked();
        }
        cx.update(|_, cx| view.update(cx, |_, cx| cx.notify()));
        cx.run_until_parked();
    }
    cx.simulate_keystrokes("ctrl-,");
    click_control(cx, "ip-toggle-settings");
    assert!(cx.update(|_, cx| view.read(cx).settings && view.read(cx).ip_privacy.revealed));
    // Debloat lives in the sidebar; Settings no longer carries its own entry.
    click_control(cx, "nav-Clean up");
    idle(cx, view);
    assert!(
        cx.update(|_, cx| {
            let app = view.read(cx);
            app.debloat_open && !app.settings && !app.ip_privacy.revealed
        }),
        "Entering Debloat must dismiss Settings and clear address disclosure"
    );
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("connection-address-blurred").is_some(),
        "Settings reopened from Debloat must show the actual address blurred"
    );
    assert!(cx.update(|_, cx| view.read(cx).settings && !view.read(cx).ip_privacy.revealed));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().debloat.inventory.is_some()));
    // Protected, unknown and already-off rows cannot be selected, even via actions.
    cx.dispatch_action(DebloatToggle {
        id: "com.android.settings".into(),
    });
    cx.dispatch_action(DebloatToggle {
        id: "com.example.unknown".into(),
    });
    cx.dispatch_action(DebloatToggle {
        id: "com.sony.dtv.livingfit".into(),
    });
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().debloat.selected.is_empty()));
    cx.dispatch_action(DebloatConfirm);
    assert!(!cx.update(|_, cx| view.read(cx).runtime.state().busy));
    cx.run_until_parked();
    let row = cx
        .debug_bounds("debloat-app-0")
        .expect("installed optional app row");
    cx.simulate_click(row.center(), Default::default());
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().debloat.selected.len()),
        1
    );
    // Space activates the focused installed-app row through the actual control.
    press(cx, "space");
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().debloat.selected.is_empty()));
    press(cx, "enter");
    cx.simulate_keystrokes("down");
    press(cx, "space");
    assert_eq!(
        cx.update(|_, cx| view.read(cx).runtime.state().debloat.selected.len()),
        2,
        "arrow navigation must reach the second installed app and scroll it into view"
    );
    click_control(cx, "debloat-preview");
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().debloat.plan.is_some()));
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().debloat.backup.is_none()));
    click_control(cx, "debloat-review");
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().debloat.confirming));
    click_control(cx, "debloat-confirm");
    idle(cx, view);
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().debloat.backup.is_some()));
    click_control(cx, "debloat-undo");
    idle(cx, view);
    assert!(cx.update(|_, cx| {
        view.read(cx)
            .runtime
            .state()
            .debloat
            .message
            .starts_with("Original install")
    }));
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().debloat.backup.is_none()));
    cx.dispatch_action(Debloat);
    cx.run_until_parked();
    println!(
        "Debloat native journey passed: installed row pointer/Space/Enter, protected actions inert, no mutation on selection/preview, confirm bound to plan, fake disable and one-click exact undo. No TV I/O."
    );
}

#[cfg(test)]
#[gpui::test]
fn pending_review_overrides_drafting_and_is_reachable(cx:&mut TestAppContext) {
 cx.update(theme::install);
 let window=cx.add_window(|w,cx|TvApp::with_access(w,cx,super::runtime::DeviceAccess::Offline));
 let view=window.root(cx).unwrap();let mut cx=VisualTestContext::from_window(window.into(),cx);
 cx.simulate_resize(size(px(1440.),px(900.)));
 cx.update(|window,cx|view.update(cx,|v,cx|{
  v.runtime.demo_stage(Phase::Found);v.onboarded=true;v.onboarding_forced=false;
  v.studio.page=super::studio::Page::Designer;v.designs.library=false;v.designs.motif_design_context=true;
  v.designs.selected=Some(super::design_workspace::Selection{identity:"fixture".into(),name:"Fixture".into(),baseline:serde_json::json!({"schemaVersion":1,"meta":{"id":"fixture"},"surfaces":{"home":{"widgets":[]}}})});
  v.agent.discovery_checked=true;
  let state=v.runtime.state();let tv=&state.devices[state.selected_device.unwrap()];
  v.agent_bridge.pending=Some(super::agent_bridge::fixture(tv.id.clone(),tv.name.clone(),false));
  v.present_pending_review(window,cx);
  assert!(v.agent_docked);assert!(!v.motif_drafting(),"draft mode must not hide a pending native review");
 }));
 cx.run_until_parked();
 assert!(cx.debug_bounds("pending-review-banner").is_some(),"review needs a global entry point");
 assert!(cx.debug_bounds("agent-confirm").is_some(),"actual native confirmation control must be rendered");
}

#[cfg(test)]
#[gpui::test]
fn visual_owner_setting_opens_without_granting_permission(cx:&mut TestAppContext) {
 cx.update(theme::install);
 let window=cx.add_window(|w,cx|TvApp::with_access(w,cx,super::runtime::DeviceAccess::Offline));
 let view=window.root(cx).unwrap();let mut cx=VisualTestContext::from_window(window.into(),cx);
 cx.simulate_resize(size(px(1440.),px(900.)));
 cx.update(|_,cx|view.update(cx,|v,cx|{
  v.runtime.demo_stage(Phase::Found);v.onboarded=true;v.onboarding_forced=false;
  v.settings_section=1;v.set_settings(true);cx.notify();
 }));
 cx.run_until_parked();
 assert!(cx.debug_bounds("visual-mode-review").is_some());
 assert!(cx.debug_bounds("visual-mode-allow").is_none(),"Allow needs a separate verified native owner review");
 assert!(!cx.update(|_,cx|view.read(cx).visual_edit_control.has_prompt()));
}

#[gpui::test]
fn chrome_history_and_tv_switcher_share_real_shell_routes(cx: &mut TestAppContext) {
    cx.update(theme::install);
    let window = cx.add_window(|window, cx| TvApp::with_access(window, cx, super::runtime::DeviceAccess::Offline));
    let view = window.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(1280.), px(720.)));
    cx.update(|_, cx| view.update(cx, |v, cx| { v.onboarded = true; cx.notify(); }));
    cx.run_until_parked();
    assert!(cx.debug_bounds("tv-switcher").is_some());
    let switcher = cx.debug_bounds("tv-switcher").unwrap();
    cx.simulate_click(switcher.center(), Default::default());
    cx.run_until_parked();
    assert!(cx.update(|_, cx| view.read(cx).studio.switcher));
    cx.dispatch_action(ToggleSwitcher);
    cx.dispatch_action(Navigate { page: super::studio::Page::Designer });
    cx.dispatch_action(Navigate { page: super::studio::Page::Backups });
    cx.run_until_parked();
    let back = cx.debug_bounds("history-back").unwrap();
    cx.simulate_click(back.center(), Default::default());
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| view.read(cx).studio.page), super::studio::Page::Designer);
    cx.simulate_event(gpui::MouseDownEvent { button: gpui::MouseButton::Navigate(gpui::NavigationDirection::Forward), position: gpui::point(px(400.), px(300.)), modifiers: Default::default(), click_count: 1, first_mouse: false });
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| view.read(cx).studio.page), super::studio::Page::Backups);
    cx.dispatch_action(Settings);
    cx.run_until_parked();
    assert!(cx.update(|_, cx| view.read(cx).settings));
    cx.dispatch_action(HistoryBack);
    cx.run_until_parked();
    assert!(!cx.update(|_, cx| view.read(cx).settings));
    cx.dispatch_action(HistoryForward);
    cx.run_until_parked();
    assert!(cx.update(|_, cx| view.read(cx).settings));
}
