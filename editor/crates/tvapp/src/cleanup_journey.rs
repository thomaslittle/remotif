//! Extends the existing native headless action journey, using the shared recorded transport.
use crate::{cleanup_runtime::demo_engine, *};
use tvadb::cleanup::{Plan, Provider, dns_host};

pub fn portable() {
    for literal in [None, Some("null"), Some("off"), Some("opportunistic")] {
        for original in [0, 1] {
            let mut e = demo_engine("192.0.2.44:5555");
            if let Some(value) = literal {
                e.transport
                    .settings
                    .insert("private_dns_mode".into(), value.into());
            }
            e.transport
                .settings
                .insert("private_dns_specifier".into(), "old'host.example".into());
            e.transport
                .package_states
                .insert("com.sony.dtv.promos".into(), original);
            let inventory = e.cleanup_inventory().unwrap();
            let plan = Plan::new(
                inventory,
                vec!["com.sony.dtv.promos".into()],
                dns_host(Provider::NextDns, "abc123.dns.nextdns.io").unwrap(),
            )
            .unwrap();
            assert!(e.storage.cleanup_saved.is_empty());
            assert!(e.cleanup_apply(&plan, "stale-confirmation").is_err());
            e.storage.fail = true;
            assert!(e.cleanup_apply(&plan, &plan.id).is_err());
            assert_eq!(e.transport.package_states["com.sony.dtv.promos"], original);
            assert_eq!(
                e.transport
                    .settings
                    .get("private_dns_mode")
                    .map(String::as_str),
                literal
            );
            e.storage.fail = false;
            e.cleanup_apply(&plan, &plan.id).unwrap();
            assert_eq!(e.storage.cleanup_saved, vec![plan.clone()]);
            assert_eq!(e.transport.package_states["com.sony.dtv.promos"], 3);
            e.cleanup_undo(&plan).unwrap();
            assert_eq!(e.transport.package_states["com.sony.dtv.promos"], original);
            assert_eq!(
                e.transport
                    .settings
                    .get("private_dns_mode")
                    .map(String::as_str),
                literal
            );
            assert_eq!(
                e.transport.settings["private_dns_specifier"],
                "old'host.example"
            );
            println!(
                "CLEANUP exact restore: mode={literal:?}, package state={original}; backup={}\n{}",
                plan.id,
                e.transport
                    .calls
                    .iter()
                    .map(|a| a.join(" "))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        }
    }
    let mut e = demo_engine("192.0.2.44:5555");
    let plan = Plan::new(
        e.cleanup_inventory().unwrap(),
        vec!["com.sony.dtv.promos".into()],
        dns_host(Provider::AdGuard, "").unwrap(),
    )
    .unwrap();
    e.transport.serial = Some("DIFFERENT-TV".into());
    assert!(e.cleanup_apply(&plan, &plan.id).is_err());
    assert!(e.storage.cleanup_saved.is_empty());
    e.transport.serial = None;
    e.transport
        .settings
        .insert("private_dns_mode".into(), "off".into());
    assert!(e.cleanup_apply(&plan, &plan.id).is_err());
    e.transport.settings.clear();
    e.device = "198.51.100.12:5555".into();
    assert!(e.cleanup_apply(&plan, &plan.id).is_err());
    e.device = plan.original.device.clone();
    e.transport.fail_command = Some("pm disable-user".into());
    assert!(
        e.cleanup_apply(&plan, &plan.id)
            .unwrap_err()
            .contains("Original settings were restored")
    );
    assert!(e.transport.settings.is_empty());
    e.cleanup_apply(&plan, &plan.id).unwrap();
    e.transport
        .settings
        .insert("private_dns_mode".into(), "off".into());
    assert!(e.cleanup_undo(&plan).is_err());
    assert_eq!(e.transport.settings["private_dns_mode"], "off");
    let mut e = demo_engine("192.0.2.44:5555");
    e.transport.manufacturer = Some("Unsupported OEM".into());
    assert!(e.cleanup_inventory().unwrap().targets.is_empty());
    assert!(dns_host(Provider::NextDns, "https://abc123.dns.nextdns.io").is_err());
    assert!(dns_host(Provider::AdGuard, "untrusted.example").is_err());
    println!(
        "CLEANUP safety journey passed: exact absent/literal-null/custom DNS, default/explicit enabled, durable backup failure, stale confirmation/TV/plan/state, rollback, later-change protection, unsupported OEM, hostname validation. No TV I/O."
    );
}

pub fn native(cx: &mut gpui::VisualTestContext, view: &Entity<TvApp>) {
    fn wait(cx: &mut gpui::VisualTestContext, view: &Entity<TvApp>) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            cx.run_until_parked();
            if !cx.update(|_, cx| {
                let state = view.read(cx).runtime.state();
                state.busy || state.cleanup.reading
            }) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "cleanup fake operation timed out"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    cx.dispatch_action(DemoFound);
    // Real Settings disclosure must be discarded when opening and returning from cleanup.
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    // Settings remembers its section; the address and its eye are under Connection.
    let connection = cx.debug_bounds("settings-section-connection").unwrap();
    cx.simulate_click(connection.center(), Default::default());
    cx.run_until_parked();
    let eye = cx.debug_bounds("ip-toggle-settings").unwrap();
    cx.simulate_click(eye.center(), Default::default());
    assert!(cx.update(|_, cx| view.read(cx).ip_privacy.revealed));
    if !cx.update(|_, cx| view.read(cx).advanced) {
        cx.dispatch_action(AdvancedMode);
    }
    cx.run_until_parked();
    // Ads & tracking is a sidebar page: entering it from Settings must close
    // Settings and discard the address disclosure.
    let entry = cx.debug_bounds("nav-Ads & tracking").unwrap();
    cx.simulate_click(entry.center(), Default::default());
    cx.run_until_parked();
    assert!(cx.update(|_, cx| {
        let app = view.read(cx);
        app.cleanup.open && !app.settings && !app.ip_privacy.revealed
    }));
    cx.simulate_keystrokes("ctrl-k");
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("commands-pane").is_some(),
        "Commands must paint above cleanup"
    );
    // Same macOS caveat as the ui_check steps: drive the Commands action the
    // Ctrl+K handler dispatches while the palette's own field holds focus.
    cx.dispatch_action(Commands);
    cx.run_until_parked();
    assert!(cx.debug_bounds("commands-pane").is_none());
    assert!(cx.update(|_, cx| view.read(cx).cleanup.open));
    cx.simulate_keystrokes("ctrl-k");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| view.read(cx).cleanup.open && !view.read(cx).palette),
        "Escape must close Commands before cleanup"
    );
    cx.simulate_keystrokes("ctrl-,");
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("connection-address-blurred").is_some(),
        "Settings reopened after cleanup shows the address masked"
    );
    assert!(cx.update(|_, cx| view.read(cx).settings
        && !view.read(cx).cleanup.open
        && !view.read(cx).ip_privacy.revealed));
    cx.dispatch_action(CleanupOpen);
    cx.dispatch_action(CleanupRead);
    wait(cx, view);
    assert_eq!(
        cx.update(|_, cx| view
            .read(cx)
            .runtime
            .state()
            .cleanup
            .inventory
            .unwrap()
            .targets
            .len()),
        2
    );
    cx.dispatch_action(CleanupTarget {
        package: "com.sony.dtv.promos".into(),
    });
    cx.dispatch_action(CleanupProvider { index: 2 });
    cx.dispatch_action(CleanupPreview);
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().cleanup.error));
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.cleanup
                .hostname
                .update(cx, |f, cx| f.set_content("abc123.dns.nextdns.io", cx))
        })
    });
    cx.dispatch_action(CleanupPreview);
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().cleanup.preview.is_some()));
    cx.dispatch_action(CleanupApply);
    assert!(
        cx.update(|_, cx| view.read(cx).runtime.state().cleanup.undo.is_none()),
        "unconfirmed apply cannot run"
    );
    cx.dispatch_action(CleanupConfirm);
    cx.dispatch_action(CleanupApply);
    wait(cx, view);
    assert!(!cx.update(|_, cx| view.read(cx).runtime.state().cleanup.error));
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().cleanup.undo.is_some()));
    cx.dispatch_action(CleanupUndo);
    wait(cx, view);
    assert!(!cx.update(|_, cx| view.read(cx).runtime.state().cleanup.error));
    assert!(cx.update(|_, cx| view.read(cx).runtime.state().cleanup.undo.is_none()));
    cx.dispatch_action(CleanupOpen);
    println!(
        "CLEANUP native journey passed: actual actions read/select/configure/invalid input/preview/unconfirmed guard/confirm/apply/one-click undo. Demo only."
    );
}
