//! Recorded fake transport scenarios. No network, process or hardware access.
use tvadb::*;
#[path = "support/fake_transport.rs"]
mod fake_transport;
use fake_transport::{Fake, Memory};
fn preset() -> Preset {
    serde_json::from_str(include_str!("fixtures/preset.json")).unwrap()
}
fn engine() -> Engine<Fake, Memory> {
    Engine::new(Fake::default(), Memory::default(), "192.0.2.1:5555".into())
}
#[test]
fn fresh_device_snapshots_before_mutation_and_preserves_protected_services() {
    // Extend the existing fake journey through the shared native review boundary.
    use tvadb::agent::{Review, Selection};
    let mut agent = engine();
    let selection = Selection {
        preset: "clean".into(),
    };
    let plan = Review::preview(&mut agent, selection.clone()).unwrap();
    assert!(agent.storage.saved.is_empty());
    assert!(
        agent
            .transport
            .calls
            .iter()
            .all(|args| !args.iter().any(|arg| arg == "disable-user"))
    );
    assert!(
        tvadb::agent::operation(
            "confirmed_apply",
            serde_json::json!({"plan_id":"123-456","approved":true})
        )
        .is_err()
    );
    assert!(
        tvadb::agent::operation(
            "undo_changes",
            serde_json::json!({"snapshot_id":"../../backup"})
        )
        .is_err()
    );
    assert!(tvadb::agent::operation("shell", serde_json::json!({"command":"anything"})).is_err());
    agent.storage.fail = true;
    assert!(plan.execute(&mut agent).is_err());
    assert!(
        !agent.transport.disabled,
        "failed durable backup prevents the first write"
    );
    agent.storage.fail = false;
    let applied = plan.execute(&mut agent).unwrap();
    assert!(applied.error.is_none(), "{:?}", applied.error);
    assert_eq!(agent.storage.saved.len(), 1);
    assert_eq!(
        agent.storage.saved[0]
            .agent_enabled_settings
            .get("com.sony.dtv.promos"),
        Some(&0),
        "raw Default(0) is saved before mutation"
    );
    assert!(agent.transport.disabled);
    assert!(
        plan.execute(&mut agent).is_err(),
        "a consumed/stale baseline cannot reapply"
    );
    let record = tvadb::agent::Recovery::new(
        "100-200-300".into(),
        "Living Room BRAVIA".into(),
        selection,
        &applied.original,
    )
    .unwrap();
    let reopened: tvadb::agent::Recovery =
        serde_json::from_slice(&serde_json::to_vec(&record).unwrap()).unwrap();
    let writes = agent
        .transport
        .calls
        .iter()
        .filter(|args| {
            args.iter()
                .any(|arg| arg == "enable" || arg == "default-state")
        })
        .count();
    agent.transport.serial = Some("OTHER-TV-002".into());
    assert!(
        reopened.review(&mut agent, &applied.original).is_err(),
        "wrong stable owner must not restore"
    );
    agent.transport.serial = None;
    agent
        .transport
        .extra_enabled
        .push("com.example.laterchange".into());
    assert!(
        reopened.review(&mut agent, &applied.original).is_ok(),
        "an unrelated app does not block exact owned-package Undo"
    );
    agent.transport.extra_enabled.clear();
    assert_eq!(
        agent
            .transport
            .calls
            .iter()
            .filter(|args| args
                .iter()
                .any(|arg| arg == "enable" || arg == "default-state"))
            .count(),
        writes,
        "reopen/validation never executes Undo"
    );
    agent.device = "192.0.2.99:5555".into();
    let undo = reopened
        .review(&mut agent, &applied.original)
        .unwrap()
        .unwrap();
    let restored = undo.execute(&mut agent).unwrap();
    assert!(restored.error.is_none(), "{:?}", restored.error);
    assert!(!agent.transport.disabled);
    assert_eq!(
        agent.transport.raw_enabled.get("com.sony.dtv.promos"),
        Some(&0),
        "RAW Default(0) must survive exact Undo; effective-enabled lists cannot prove this"
    );
    assert_eq!(
        agent.storage.saved.len(),
        2,
        "undo backs up its own prior state first"
    );
    let writes = agent
        .transport
        .calls
        .iter()
        .filter(|args| {
            args.iter()
                .any(|arg| arg == "enable" || arg == "default-state")
        })
        .count();
    assert!(
        reopened
            .review(&mut agent, &applied.original)
            .unwrap()
            .is_none(),
        "restored-state replay has no mutation plan"
    );
    let mut consumed = reopened;
    consumed.state = tvadb::agent::RecoveryState::Restored;
    assert!(
        consumed.review(&mut agent, &applied.original).is_err(),
        "consumed recovery cannot be reused"
    );
    assert_eq!(
        agent
            .transport
            .calls
            .iter()
            .filter(|args| args
                .iter()
                .any(|arg| arg == "enable" || arg == "default-state"))
            .count(),
        writes
    );
    // Same journey: explicit Enabled(1), partial apply, and an untouched Default(0).
    let mut partial = engine();
    partial
        .transport
        .raw_enabled
        .insert("com.sony.dtv.promos".into(), 1);
    partial
        .transport
        .extra_enabled
        .push("com.sony.dtv.sonyselect".into());
    partial.transport.fail_package = Some("com.sony.dtv.sonyselect".into());
    let plan = Review::preview(
        &mut partial,
        Selection {
            preset: "clean".into(),
        },
    )
    .unwrap();
    let applied = plan.execute(&mut partial).unwrap();
    assert!(applied.error.is_some());
    assert_eq!(
        partial.transport.raw_enabled.get("com.sony.dtv.promos"),
        Some(&3)
    );
    assert!(
        !partial
            .transport
            .raw_enabled
            .contains_key("com.sony.dtv.sonyselect")
    );
    let restored = Review::restore(
        &mut partial,
        applied.original,
        Selection {
            preset: "clean".into(),
        },
    )
    .unwrap()
    .execute(&mut partial)
    .unwrap();
    assert!(restored.error.is_none(), "{:?}", restored.error);
    assert_eq!(
        partial.transport.raw_enabled.get("com.sony.dtv.promos"),
        Some(&1),
        "Explicit Enabled(1) must be restored"
    );
    assert!(
        !partial
            .transport
            .raw_enabled
            .contains_key("com.sony.dtv.sonyselect"),
        "partial apply must never change an untouched Default(0)"
    );
    assert!(
        !partial.transport.calls.iter().any(|args| args
            .last()
            .is_some_and(|p| p == "com.sony.dtv.sonyselect")
            && args
                .iter()
                .any(|arg| arg == "enable" || arg == "default-state")),
        "untouched apps receive no restoration command"
    );
    let mut wrong_raw = engine();
    let applied = Review::preview(
        &mut wrong_raw,
        Selection {
            preset: "clean".into(),
        },
    )
    .unwrap()
    .execute(&mut wrong_raw)
    .unwrap();
    wrong_raw.transport.wrong_default_restore = true;
    let restored = Review::restore(
        &mut wrong_raw,
        applied.original,
        Selection {
            preset: "clean".into(),
        },
    )
    .unwrap()
    .execute(&mut wrong_raw)
    .unwrap();
    assert!(
        !wrong_raw.transport.disabled,
        "effective list alone now appears restored"
    );
    assert!(
        restored
            .error
            .as_deref()
            .is_some_and(|error| error.contains("Verification failed")),
        "a successful shell reply and effective list cannot hide wrong raw state"
    );
    println!(
        "Raw setting journey passed: Default(0), Explicit Enabled(1), partial-apply untouched skip and raw verification. No TV I/O."
    );
    println!(
        "Recovery fake journey passed: serialized reopen, stable owner/new transport, fresh review, explicit exact Undo, wrong-TV/later-state/consumed/replayed-state rejection. No real TV I/O."
    );

    // Same fake transport journey now includes the production mirror resource flow.
    use mirror::{Directory, Forward, Resources};
    let mut lost = engine();
    let lost_plan = mirror::Plan::prepare(&mut lost, "01234567").unwrap();
    lost.transport.mirror_forward_ack_lost = true;
    let journal = lost.transport.mirror_journal.clone();
    assert!(
        lost_plan
            .upload_and_forward(&mut lost.transport, "verified-local-server.jar", |r| {
                *journal.borrow_mut() = r;
                Ok(())
            })
            .unwrap_err()
            .contains("after forward side effect")
    );
    assert_eq!(journal.borrow().forward, Forward::Uncertain);
    assert!(
        lost.transport.mirror_forward
            && lost.transport.mirror_directory
            && lost.transport.mirror_file
    );
    // Failed/absent/foreign listing never turns a missing ACK into cleanup success.
    lost.transport.mirror_list_failed = true;
    let resources = *journal.borrow();
    assert!(
        lost_plan
            .cleanup_owned(&mut lost.transport, resources, |r| {
                *journal.borrow_mut() = r;
                Ok(())
            })
            .is_err()
    );
    lost.transport.mirror_list_failed = false;
    lost.transport.foreign_forward = true;
    assert!(
        lost_plan
            .cleanup_owned(&mut lost.transport, resources, |_| Ok(()))
            .is_err()
    );
    lost.transport.foreign_forward = false;
    lost.transport.mirror_forward = false;
    assert!(
        lost_plan
            .cleanup_owned(&mut lost.transport, resources, |_| Ok(()))
            .is_err()
    );
    lost.transport.mirror_forward = true;
    lost.transport.mirror_remove_ack_lost = true;
    assert!(
        lost_plan
            .cleanup_owned(&mut lost.transport, resources, |r| {
                *journal.borrow_mut() = r;
                Ok(())
            })
            .is_err()
    );
    assert!(!lost.transport.mirror_forward);
    assert_eq!(
        journal.borrow().forward,
        Forward::Owned(43123),
        "missing removal ACK retains ownership and pending recovery"
    );
    // Successful exact listing now proves the known port absent; finish owned files.
    lost.transport.mirror_remove_ack_lost = false;
    let resources = *journal.borrow();
    lost_plan
        .cleanup_owned(&mut lost.transport, resources, |r| {
            *journal.borrow_mut() = r;
            Ok(())
        })
        .unwrap();
    assert!(
        !lost.transport.mirror_forward
            && !lost.transport.mirror_directory
            && !lost.transport.mirror_file
    );
    assert_eq!(*journal.borrow(), Resources::default());
    let mut uncertain = engine();
    let uncertain_plan = mirror::Plan::prepare(&mut uncertain, "01234567").unwrap();
    uncertain.transport.mirror_mkdir_ack_lost = true;
    let intent = uncertain.transport.mirror_journal.clone();
    assert!(
        uncertain_plan
            .upload_and_forward(&mut uncertain.transport, "verified-local-server.jar", |r| {
                *intent.borrow_mut() = r;
                Ok(())
            })
            .unwrap_err()
            .contains("after mkdir side effect")
    );
    let resources = *intent.borrow();
    assert_eq!(resources.directory, Directory::Uncertain);
    let before = uncertain.transport.calls.len();
    assert!(
        uncertain_plan
            .cleanup_owned(&mut uncertain.transport, resources, |_| Ok(()))
            .unwrap_err()
            .contains("unresolved")
    );
    assert!(uncertain.transport.mirror_directory);
    assert!(
        !uncertain.transport.calls[before..]
            .iter()
            .any(|a| a.iter().any(|s| s == "rm" || s == "rmdir"))
    );
    println!(
        "MIRROR final acquisition: pre-effect intent; allocated forward with lost ACK reconciled exactly; absent/foreign/failed listing and lost removal ACK stay pending; mkdir effect without ACK remains uncertain and untouched"
    );
    let mut video = engine();
    let plan = mirror::Plan::prepare(&mut video, "01234567").unwrap();
    assert_eq!(video.storage.diagnostics.len(), 1);
    assert!(
        video.storage.saved.is_empty(),
        "mirror backup never replaces Apply/Undo snapshot pointer"
    );
    assert!(!video.transport.calls.iter().any(|args| {
        args.iter()
            .any(|a| a == "push" || a == "forward" || a == "app_process")
    }));
    let mut recorded = Vec::new();
    let journal = video.transport.mirror_journal.clone();
    let port = plan
        .upload_and_forward(&mut video.transport, "verified-local-server.jar", |r| {
            *journal.borrow_mut() = r;
            recorded.push(r);
            Ok(())
        })
        .unwrap();
    assert_eq!(port, 43123);
    assert_eq!(
        recorded,
        [
            Resources {
                directory: Directory::Uncertain,
                forward: Forward::Absent
            },
            Resources {
                directory: Directory::Owned,
                forward: Forward::Absent
            },
            Resources {
                directory: Directory::Owned,
                forward: Forward::Uncertain
            },
            Resources {
                directory: Directory::Owned,
                forward: Forward::Owned(43123)
            }
        ]
    );
    video.transport.run(&plan.server_args(0)).unwrap();
    video.transport.mirror_property_drift = true; // Unrelated getprop drift must not strand owned resources.
    plan.cleanup_owned(
        &mut video.transport,
        Resources {
            directory: Directory::Owned,
            forward: Forward::Owned(port),
        },
        |r| {
            recorded.push(r);
            Ok(())
        },
    )
    .unwrap();
    assert!(!video.transport.mirror_forward);
    assert_eq!(recorded.last(), Some(&Resources::default()));
    let calls = video.transport.calls.clone();
    assert!(calls.iter().any(|a| a.ends_with(&[
        "forward".into(),
        "--remove".into(),
        "tcp:43123".into()
    ])));
    assert!(!calls.iter().any(|a| {
        a.iter()
            .any(|s| s == "kill-server" || s == "--remove-all" || s == "install")
    }));
    let before = video.transport.calls.len();
    video.transport.foreign_forward = true;
    assert!(
        plan.cleanup_owned(
            &mut video.transport,
            Resources {
                directory: Directory::Owned,
                forward: Forward::Owned(port)
            },
            |_| Ok(())
        )
        .is_err()
    );
    assert!(
        !video.transport.calls[before..]
            .iter()
            .any(|a| a.iter().any(|s| s == "--remove" || s == "rm"))
    );
    video.transport.foreign_forward = false;
    video.transport.mirror_wrong_serial = true;
    let before_identity = video.transport.calls.len();
    assert!(
        plan.cleanup_owned(
            &mut video.transport,
            Resources {
                directory: Directory::Owned,
                forward: Forward::Owned(port)
            },
            |_| Ok(())
        )
        .is_err()
    );
    assert!(!video.transport.calls[before_identity..].iter().any(|a| {
        a.iter()
            .any(|s| s == "--remove" || s == "rm" || s == "rmdir")
    }));
    println!(
        "MIRROR R1: unrelated property drift permits exact cleanup; changed stable serial refuses every removal"
    );
    let mut blocked = engine();
    blocked.storage.fail = true;
    assert!(mirror::Plan::prepare(&mut blocked, "01234567").is_err());
    assert!(
        !blocked
            .transport
            .calls
            .iter()
            .any(|a| a.iter().any(|s| s == "push" || s == "forward"))
    );
    println!(
        "MIRROR fake transcript: durable separate snapshot -> identity -> exclusive mkdir -> push -> unused forward -> runtime_start -> exact cleanup; foreign forward and failed backup fail closed. Calls: {calls:?}"
    );
    let mut e = engine();
    assert_eq!(e.discover().unwrap()[0].name, "BRAVIA");
    let outcome = e.apply(&preset(), "launcher.apk", |_| {}).unwrap();
    assert_eq!(outcome.changed, vec!["com.sony.dtv.promos"]);
    assert_eq!(
        e.transport.service_checks, 3,
        "waits for actual bound readiness rather than assuming installation means ready"
    );
    let calls = e
        .transport
        .calls
        .iter()
        .map(|v| v.join(" "))
        .collect::<Vec<_>>();
    assert!(
        calls
            .iter()
            .position(|s| s.contains("push snapshot.json"))
            .unwrap()
            < calls
                .iter()
                .position(|s| s.contains("disable-user"))
                .unwrap()
    );
    assert!(
        !calls
            .iter()
            .any(|s| s.contains("disable-user --user 0 com.android.settings"))
    );
    assert!(
        calls
            .iter()
            .any(|s| s.contains(&format!("org.example.reader/.Service:{}", service())))
    );
    let mut fail = engine();
    fail.storage.fail = true;
    assert!(fail.apply(&preset(), "launcher.apk", |_| {}).is_err());
    assert!(
        !fail
            .transport
            .calls
            .iter()
            .any(|v| v.iter().any(|s| s == "disable-user" || s == "install"))
    );
    let mut cleanup = engine();
    cleanup
        .apply_with_options(
            &preset(),
            "launcher.apk",
            &Options {
                install_home: false,
                disable_stock_home: false,
                stock_home: Vec::new(),
                dns_host: None,
            },
            |_| {},
        )
        .unwrap();
    assert!(
        !cleanup
            .transport
            .calls
            .iter()
            .any(|v| v.iter().any(|s| s == "install"))
    );
    // A completed setup does not own a later separately confirmed Ads DNS plan.
    let mut crossed = engine();
    crossed.transport.network_settings = true;
    let setup = crossed
        .apply_with_options(
            &preset(),
            "unused.apk",
            &Options {
                install_home: false,
                ..Options::default()
            },
            |_| {},
        )
        .unwrap();
    let inventory = crossed.cleanup_inventory().unwrap();
    let later_dns =
        cleanup::Plan::new(inventory, Vec::new(), Some("dns.adguard-dns.com".into())).unwrap();
    crossed.cleanup_apply(&later_dns, &later_dns.id).unwrap();
    let later_settings = crossed.transport.settings.clone();
    let before_restore = crossed.transport.calls.len();
    let result = crossed.restore(&setup.snapshot, |_| {});
    assert_eq!(
        crossed.transport.settings, later_settings,
        "ASTRA: setup Undo must preserve independent later DNS"
    );
    if result.is_err() {
        assert!(
            !crossed.transport.calls[before_restore..]
                .iter()
                .any(|args| args.iter().any(|s| [
                    "enable",
                    "put",
                    "delete",
                    "uninstall",
                    "revoke"
                ]
                .contains(&s.as_str()))),
            "conflicting setup restore must refuse before ANY write"
        );
    }
    println!(
        "ASTRA DNS: setup without DNS -> separately confirmed Ads DNS -> setup Undo preserves later DNS or refuses before writes"
    );
    assert!(
        result.is_ok(),
        "known no-DNS setup restores its own changes without touching independent DNS"
    );
    assert!(!crossed.transport.disabled);
    let mut older = serde_json::to_value(&setup.snapshot).unwrap();
    older.as_object_mut().unwrap().remove("dns_changed");
    let older: Snapshot = serde_json::from_value(older).unwrap();
    let before = crossed.transport.calls.len();
    assert!(
        crossed
            .restore(&older, |_| {})
            .unwrap_err()
            .contains("older backup")
    );
    assert_eq!(crossed.transport.settings, later_settings);
    assert!(
        !crossed.transport.calls[before..]
            .iter()
            .any(|args| args
                .iter()
                .any(|s| ["enable", "put", "delete", "uninstall", "revoke"].contains(&s.as_str()))),
        "unknown legacy DNS ownership refuses before ANY write"
    );
    crossed.cleanup_undo(&later_dns).unwrap();
    crossed.restore(&older, |_| {}).unwrap();
    println!(
        "ASTRA legacy DNS: missing ownership refuses drift before any write; separately undo DNS then retry succeeds"
    );
    // The CLI Engine can still own DNS; a newer independently owned value must
    // also block that older operation before any unrelated setup write.
    let mut owned = engine();
    owned.transport.network_settings = true;
    let setup_dns = owned
        .apply_with_options(
            &preset(),
            "unused.apk",
            &Options {
                install_home: false,
                dns_host: Some("setup.example".into()),
                ..Options::default()
            },
            |_| {},
        )
        .unwrap();
    let inventory = owned.cleanup_inventory().unwrap();
    let independent =
        cleanup::Plan::new(inventory, Vec::new(), Some("dns.adguard-dns.com".into())).unwrap();
    owned.cleanup_apply(&independent, &independent.id).unwrap();
    let before = owned.transport.calls.len();
    assert!(
        owned
            .restore(&setup_dns.snapshot, |_| {})
            .unwrap_err()
            .contains("outside this setup")
    );
    assert!(!owned.transport.calls[before..].iter().any(|args| {
        args.iter()
            .any(|s| ["enable", "put", "delete", "uninstall", "revoke"].contains(&s.as_str()))
    }));
    owned.cleanup_undo(&independent).unwrap();
    owned.restore(&setup_dns.snapshot, |_| {}).unwrap();
    assert!(owned.transport.settings.is_empty());
    println!(
        "ASTRA owned DNS: applied-host ownership detects later DNS, refuses all writes, accepts separate Undo then exact retry"
    );
    let mut dns = engine();
    assert!(
        dns.apply_with_options(
            &Preset {
                name: "DNS only".into(),
                entries: Vec::new()
            },
            "unused.apk",
            &Options {
                install_home: false,
                disable_stock_home: false,
                stock_home: Vec::new(),
                dns_host: Some("dns.adguard-dns.com".into())
            },
            |_| {}
        )
        .is_err(),
        "must not report success when a TV silently ignores DNS changes"
    );
}
#[test]
fn needs_pairing_keeps_pair_code_out_of_persisted_state() {
    let mut e = engine();
    e.pair("192.0.2.1:37111", "123456").unwrap();
    assert!(e.transport.calls[0].ends_with(&[
        "pair".into(),
        "192.0.2.1:37111".into(),
        "123456".into()
    ]));
    assert!(e.storage.saved.is_empty());
    assert!(e.pair("192.0.2.1;evil", "123456").is_err());
}
#[test]
fn missing_or_pre_disabled_preset_entries_are_never_touched() {
    let mut e = engine();
    let outcome = e.apply(&preset(), "launcher.apk", |_| {}).unwrap();
    assert_eq!(outcome.changed.len(), 1);
    assert!(!e.transport.calls.iter().any(|v| {
        v.join(" ")
            .contains("disable-user --user 0 com.google.android.videos")
    }));
    assert!(!e.transport.calls.iter().any(|v| {
        v.join(" ")
            .contains("disable-user --user 0 com.sony.dtv.sonyselect")
    }));
}
#[test]
fn failed_verification_rolls_back_original_home_accessibility_and_enabled_state() {
    let mut e = engine();
    e.transport.verify_failure = true;
    let error = e.apply(&preset(), "launcher.apk", |_| {}).unwrap_err();
    assert!(error.contains("restored"), "{error}");
    let commands = e
        .transport
        .calls
        .iter()
        .map(|v| v.join(" "))
        .collect::<Vec<_>>();
    assert!(
        commands
            .iter()
            .any(|s| s.contains("pm enable --user 0 com.sony.dtv.promos"))
    );
    assert!(commands.iter().any(|s|s.ends_with("enabled_accessibility_services com.gathin.tvhome/com.gathin.tvhome.HomeKeyService:org.example.reader/.Service")));
    assert!(
        !commands
            .iter()
            .any(|s| s.contains("pm enable --user 0 com.google.android.videos"))
    );
}
#[test]
fn restore_uses_snapshot_alone_after_serialization() {
    for usb in [false, true] {
        let target = if usb { "ABC123" } else { "192.0.2.1:5555" };
        let mut e = engine();
        e.device = target.into();
        e.transport.usb = usb;
        assert!(
            e.connect(target).is_ok(),
            "connected transport must be accepted without adb connect"
        );
        let outcome = e.apply(&preset(), "launcher.apk", |_| {}).unwrap();
        let bytes = serde_json::to_vec(&outcome.snapshot).unwrap();
        let mut other = engine();
        other.transport.disabled = true;
        other.transport.usb = usb;
        other.device = target.into();
        other.connect(target).unwrap();
        other
            .restore(&serde_json::from_slice(&bytes).unwrap(), |_| {})
            .unwrap();
        assert!(!other.transport.disabled);
        assert!(
            other
                .transport
                .calls
                .iter()
                .all(|args| !args.iter().any(|arg| arg == "connect"))
        );
        assert!(
            other
                .transport
                .calls
                .iter()
                .filter(|args| args.iter().any(|arg| arg == "-s"))
                .all(|args| args[3] == target)
        );
        assert!(other.transport.calls.iter().any(|v| {
            v.join(" ")
                .ends_with("add-role-holder --user 0 android.app.role.HOME com.gathin.tvhome")
        }));
    }
}
#[test]
fn apply_records_the_self_repair_grant_before_granting_and_restore_revokes_it() {
    let mut e = engine();
    let outcome = e.apply(&preset(), "launcher.apk", |_| {}).unwrap();
    assert!(outcome.snapshot.self_repair_granted);
    assert!(outcome.notes.is_empty(), "{:?}", outcome.notes);
    let calls = e
        .transport
        .calls
        .iter()
        .map(|v| v.join(" "))
        .collect::<Vec<_>>();
    let grant = calls
        .iter()
        .position(|s| {
            s.ends_with(&format!(
                "pm grant {LAUNCHER} android.permission.WRITE_SECURE_SETTINGS"
            ))
        })
        .expect("apply grants the self-repair permission");
    let recorded = e
        .storage
        .saved
        .iter()
        .position(|s| s.self_repair_granted)
        .expect("the grant is saved in the session");
    assert!(recorded > 0, "the first snapshot is the untouched original");
    let pushes = calls
        .iter()
        .filter(|s| s.contains("push snapshot.json"))
        .count();
    assert!(
        pushes >= 2
            && calls[..grant]
                .iter()
                .filter(|s| s.contains("push snapshot.json"))
                .count()
                == pushes
    );
    let mut other = engine();
    other.transport.launcher_installed = true;
    other.transport.disabled = true;
    other.restore(&outcome.snapshot, |_| {}).unwrap();
    let calls = other
        .transport
        .calls
        .iter()
        .map(|v| v.join(" "))
        .collect::<Vec<_>>();
    let revoke = calls
        .iter()
        .position(|s| {
            s.ends_with(&format!(
                "pm revoke {LAUNCHER} android.permission.WRITE_SECURE_SETTINGS"
            ))
        })
        .expect("restore revokes what apply granted");
    let uninstall = calls
        .iter()
        .position(|s| s.ends_with(&format!("uninstall {LAUNCHER}")))
        .unwrap();
    assert!(revoke < uninstall);
    assert!(
        calls.iter().any(|s| s.ends_with(
            "set-home-activity --user 0 com.google.android.apps.tv.launcherx/.MainActivity"
        )),
        "restore puts the original Home activity back"
    );
}
#[test]
fn apply_says_so_when_the_tv_refuses_the_self_repair_grant() {
    let mut e = engine();
    e.transport.deny_self_repair = true;
    let outcome = e.apply(&preset(), "launcher.apk", |_| {}).unwrap();
    assert!(
        outcome.snapshot.self_repair_granted,
        "still recorded, so Restore revokes it anyway"
    );
    assert!(
        outcome.notes.iter().any(|n| n.contains("Home button")),
        "{:?}",
        outcome.notes
    );
}
#[test]
fn reconnecting_switches_a_dropped_home_service_back_on_without_touching_others() {
    let mut e = engine();
    let mut session = e.apply(&preset(), "launcher.apk", |_| {}).unwrap().snapshot;
    // Android dropped our entry; another app's service is still there.
    let mut tv = engine();
    tv.transport.launcher_installed = true;
    tv.transport.home_service = false;
    assert!(tv.repair_home_service(&session).unwrap());
    let calls = tv
        .transport
        .calls
        .iter()
        .map(|v| v.join(" "))
        .collect::<Vec<_>>();
    assert!(calls.iter().any(|s| s.ends_with(&format!(
        "settings put secure enabled_accessibility_services com.gathin.tvhome/com.gathin.tvhome.HomeKeyService:org.example.reader/.Service:{}",
        service()
    ))), "{calls:?}");
    assert!(
        calls
            .iter()
            .any(|s| s.ends_with("settings put secure accessibility_enabled 1"))
    );
    // Already on: nothing is written.
    let mut fine = engine();
    fine.transport.launcher_installed = true;
    fine.transport.home_service = true;
    assert!(!fine.repair_home_service(&session).unwrap());
    assert!(
        !fine
            .transport
            .calls
            .iter()
            .any(|v| v.join(" ").contains("settings put"))
    );
    // Not a TV this app set up: never touched.
    session.home_changed = false;
    let mut other = engine();
    other.transport.launcher_installed = true;
    assert!(!other.repair_home_service(&session).unwrap());
    assert!(
        !other
            .transport
            .calls
            .iter()
            .any(|v| v.join(" ").contains("settings put"))
    );
}
#[test]
fn home_service_list_helpers_keep_unrelated_entries() {
    let ours = service();
    assert_eq!(with_home_service("null", false), ours);
    assert_eq!(with_home_service("", true), ours);
    assert_eq!(
        with_home_service(
            "a/.B:com.gathin.tvhome/com.gathin.tvhome.HomeKeyService",
            true
        ),
        format!("a/.B:{ours}")
    );
    assert_eq!(
        with_home_service(
            "a/.B:com.gathin.tvhome/com.gathin.tvhome.HomeKeyService",
            false
        ),
        format!("a/.B:com.gathin.tvhome/com.gathin.tvhome.HomeKeyService:{ours}")
    );
    assert_eq!(
        with_home_service(&format!("{ours}:a/.B"), false),
        format!("a/.B:{ours}")
    );
    assert_eq!(
        with_home_service(
            "a/.B:dev.tvstudio.launcher/com.gathin.tvhome.HomeKeyService",
            true
        ),
        format!("a/.B:{ours}")
    );
    assert!(home_service_enabled(&format!("a/.B:{ours}")));
    assert!(!home_service_enabled("null"));
}

#[test]
fn apply_refuses_when_the_previous_product_is_still_installed() {
    let mut e = engine();
    e.transport.extra_enabled = vec!["dev.tvstudio.launcher".into()];
    let error = e.apply(&preset(), "launcher.apk", |_| {}).unwrap_err();
    assert!(error.contains("already installed"), "{error}");
    assert!(
        !e.transport
            .calls
            .iter()
            .any(|args| args.iter().any(|arg| arg == "install"))
    );
}

#[test]
fn restore_uninstalls_leftover_previous_product_and_gathin_installs() {
    let mut e = engine();
    e.transport.drop_gathin = true;
    let snapshot = e.apply(&preset(), "launcher.apk", |_| {}).unwrap().snapshot;
    assert!(!snapshot.enabled.contains("dev.tvstudio.launcher"));
    assert!(!snapshot.enabled.contains("com.gathin.tvhome"));
    let mut other = engine();
    other.transport.disabled = true;
    other.transport.drop_gathin = true;
    other.transport.leftover_packages =
        vec!["dev.tvstudio.launcher".into(), "com.gathin.tvhome".into()];
    other.restore(&snapshot, |_| {}).unwrap();
    let calls = other
        .transport
        .calls
        .iter()
        .map(|args| args.join(" "))
        .collect::<Vec<_>>();
    assert!(
        calls
            .iter()
            .any(|s| s.ends_with("uninstall dev.tvstudio.launcher")),
        "{calls:?}"
    );
    assert!(
        calls
            .iter()
            .any(|s| s.ends_with("uninstall com.gathin.tvhome")),
        "{calls:?}"
    );
    assert!(calls.iter().any(|s| {
        s.ends_with("pm revoke dev.tvstudio.launcher android.permission.WRITE_SECURE_SETTINGS")
    }));
}
#[test]
fn restore_point_puts_animation_back_and_leaves_dns() {
    let mut e = engine();
    e.transport.network_settings = true;
    for (key, value) in [
        ("private_dns_mode", "hostname"),
        ("private_dns_specifier", "dns.adguard-dns.com"),
        ("window_animation_scale", "0.5"),
        ("transition_animation_scale", "0.5"),
        ("animator_duration_scale", "0.5"),
    ] {
        e.transport.settings.insert(key.into(), value.into());
    }
    let snapshot = e
        .snapshot(&Preset {
            name: "Restore point".into(),
            entries: Vec::new(),
        })
        .unwrap();
    assert_eq!(snapshot.dns_changed, Some(false));
    assert!(!snapshot.home_changed);
    assert!(snapshot.changed.is_empty());
    e.transport
        .settings
        .insert("window_animation_scale".into(), "1.0".into());
    e.restore(&snapshot, |_| {}).unwrap();
    assert_eq!(
        e.transport
            .settings
            .get("window_animation_scale")
            .map(String::as_str),
        Some("0.5")
    );
    assert_eq!(
        e.transport
            .settings
            .get("private_dns_mode")
            .map(String::as_str),
        Some("hostname")
    );
    assert_eq!(
        e.transport
            .settings
            .get("private_dns_specifier")
            .map(String::as_str),
        Some("dns.adguard-dns.com")
    );
}
