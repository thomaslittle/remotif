//! Offline production-Engine Home handover acceptance. No ADB process is constructed.
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::Write,
    path::PathBuf,
    rc::Rc,
};
use tvadb::{
    Engine, Entry, LAUNCHER, Options, Preset, Snapshot, Storage, Transport, activity, service,
};

const STOCK: &str = "com.google.android.apps.tv.launcherx";
const HOME: &str =
    "com.google.android.apps.tv.launcherx/com.google.android.apps.tv.launcherx.MainActivity";
const RECOMMEND: &str = "com.sony.dtv.sonyselect";
const ACCESS: &str = "org.example.reader/.Service:org.example.switch/.Assist";

type Log = Rc<RefCell<File>>;
fn append(log: &Log, value: Value) {
    let mut file = log.borrow_mut();
    serde_json::to_writer(&mut *file, &value).expect("write durable transcript");
    file.write_all(b"\n").expect("write transcript newline");
    file.sync_all().expect("sync transcript");
}
fn durable(path: &PathBuf, bytes: &[u8]) -> Result<(), String> {
    let mut file = File::create(path).map_err(|e| e.to_string())?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())
}
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
struct State {
    packages: BTreeMap<String, u8>,
    settings: BTreeMap<String, String>,
    home: String,
    holders: Vec<String>,
    grant: bool,
}
impl State {
    fn original() -> Self {
        Self {
            packages: [
                STOCK,
                RECOMMEND,
                "com.android.settings",
                "org.example.keyboard",
                "org.example.reader",
                "org.example.switch",
            ]
            .into_iter()
            .map(|p| (p.into(), 1))
            .collect(),
            settings: [
                ("secure/enabled_accessibility_services", ACCESS),
                ("secure/accessibility_enabled", "1"),
                ("secure/default_input_method", "org.example.keyboard/.Ime"),
                ("global/window_animation_scale", "1.0"),
                ("global/transition_animation_scale", "0.5"),
                ("global/animator_duration_scale", "1"),
            ]
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect(),
            home: HOME.into(),
            holders: vec![STOCK.into()],
            grant: false,
        }
    }
}
struct Sim {
    state: State,
    log: Log,
    saved: Rc<RefCell<bool>>,
    candidates: String,
    original_response: Option<Result<String, String>>,
    refuse_home: bool,
    resolver_failure: u8,
    mutations: Vec<Vec<String>>,
    disables: Vec<String>,
    unexpected: Vec<String>,
    candidate_reads: usize,
    set_home: usize,
    default_reads_after_set: usize,
}
impl Sim {
    fn execute(&mut self, all: &[String]) -> Result<Vec<u8>, String> {
        let all = all
            .strip_prefix(&["-P".into(), tvadb::SERVER_PORT.to_string()])
            .ok_or("Expected production Engine server-port arguments")?;
        let args = all
            .strip_prefix(&["-s".into(), "offline-home-acceptance".into()])
            .unwrap_or(all);
        let owned;
        let a: Vec<&str> = if args.first().map(String::as_str) == Some("shell") {
            args[1..].iter().map(String::as_str).collect()
        } else {
            args.iter().map(String::as_str).collect()
        };
        let mutation = matches!(
            a.as_slice(),
            ["install" | "uninstall" | "push", ..]
                | ["mkdir" | "input", ..]
                | ["settings", "put" | "delete", ..]
                | [
                    "pm",
                    "grant" | "revoke" | "disable-user" | "enable" | "default-state",
                    ..
                ]
                | ["cmd", "role", "add-role-holder" | "remove-role-holder", ..]
                | ["cmd" | "pm", "package", "set-home-activity", ..]
                | ["am", "start", ..]
        );
        if mutation {
            if !*self.saved.borrow() {
                return Err("Fixture rejected mutation before durable snapshot".into());
            }
            self.mutations
                .push(a.iter().map(|s| s.to_string()).collect());
        }
        let output = match a.as_slice() {
            ["getprop"] => "[ro.serialno]: [OFFLINE-HOME-001]\n[ro.build.fingerprint]: [fixture/home/31]\n[ro.product.manufacturer]: [Sony]\n[ro.product.model]: [Offline acceptance]\n[ro.product.device]: [fixture]\n[ro.build.version.sdk]: [31]\n[ro.build.characteristics]: [tv]\n".into(),
            ["am", "get-current-user"] => "0".into(),
            ["cmd" | "pm", "package", "resolve-activity", ..] | ["pm", "resolve-activity", ..] => {
                if self.set_home > 0 { self.default_reads_after_set += 1; }
                if self.set_home > 0 && (self.resolver_failure == 2 || (self.state.home == activity() && (self.resolver_failure == 1 || (self.resolver_failure == 3 && self.default_reads_after_set >= 2)))) {
                    return Err("Simulated post-mutation resolver failure".into());
                }
                let component = if self.set_home == 0 { self.original_response.clone().unwrap_or_else(|| Ok(self.state.home.clone()))? } else { self.state.home.clone() };
                if a.contains(&"--components") || !component.contains('/') { component } else { format!("priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=true\n{component}\n") }
            }
            ["cmd" | "pm", "package", "query-activities", ..] | ["pm", "query-activities", ..] => {
                self.candidate_reads += 1;
                if a.contains(&"--components") { self.candidates.clone() } else {
                    self.candidates.lines().map(|line| format!("priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=true\n{line}\n")).collect()
                }
            }
            ["pm", "help"] => "set-home-activity default-state enable disable-user".into(),
            ["pm", "list", "packages", rest @ ..] => self.state.packages.iter().filter(|(p,s)| {
                (!rest.contains(&"-e") || **s <= 1) && (!rest.contains(&"-d") || **s > 1) && (rest.last() == Some(&"0") || rest.last().is_some_and(|last| **p == *last))
            }).map(|(p,_)| format!("package:{p}\n")).collect(),
            ["dumpsys", "role"] => format!("user_id=0\nname=android.app.role.HOME\nholders={}\n", self.state.holders.join(",")),
            ["settings", "get", ns, key] => self.state.settings.get(&format!("{ns}/{key}")).cloned().unwrap_or("null".into()),
            ["settings", "put", ns, key, value] => { self.state.settings.insert(format!("{ns}/{key}"), value.trim_matches('\'').replace("'\\''", "'")); String::new() }
            ["settings", "delete", ns, key] => { self.state.settings.remove(&format!("{ns}/{key}")); String::new() }
            ["install", "-r", "offline-fixture.apk"] => { self.state.packages.insert(LAUNCHER.into(), 0); "Success".into() }
            ["uninstall", id] if *id == LAUNCHER => { self.state.packages.remove(LAUNCHER); "Success".into() }
            ["cmd", "package", "set-home-activity", "--user", "0", component] => {
                self.set_home += 1;
                if !self.refuse_home || *component != activity() { self.state.home = component.to_string(); }
                "Success".into()
            }
            ["cmd", "role", op, "--user", "0", "android.app.role.HOME", package] => {
                match *op {
                    "add-role-holder" => { self.state.holders = vec![package.to_string()]; }
                    "remove-role-holder" => self.state.holders.retain(|p| p != package),
                    _ => return Err("Unexpected role operation".into()),
                }
                String::new()
            }
            ["pm", op @ ("disable-user" | "enable" | "default-state"), "--user", "0", package] => {
                let raw = match *op { "disable-user" => { self.disables.push(package.to_string()); 3 }, "enable" => 1, _ => 0 };
                *self.state.packages.get_mut(*package).ok_or("Mutation of absent fixture package")? = raw;
                format!("Package new state: {}", if raw == 3 { "disabled-user" } else { "enabled" })
            }
            ["pm", op @ ("grant" | "revoke"), package, permission] if *package == LAUNCHER && *permission == tvadb::SELF_REPAIR_PERMISSION => { self.state.grant = *op == "grant"; String::new() }
            ["dumpsys", "package", package] => format!("Package [{package}]:\n  User 0: installed=true hidden=false suspended=false enabled={}\n  {}: granted={}\n", self.state.packages.get(*package).unwrap_or(&0), tvadb::SELF_REPAIR_PERMISSION, self.state.grant),
            ["dumpsys", "accessibility"] => format!("Bound services:{{Service[label={}, eventTypes=TYPE_WINDOW_STATE_CHANGED]}}\nEnabled services:{{{}}}", tvadb::brand::DISPLAY_NAME, service()),
            ["dumpsys", "activity", "activities"] => format!("mResumedActivity={}", activity()),
            ["exec-out", "screencap", "-p"] => return Ok(b"\x89PNG\r\n\x1a\nOFFLINE-SIMULATED-NOT-AN-IMAGE".to_vec()),
            ["mkdir", "-p", _] | ["push", _, _] | ["input", "keyevent", "KEYCODE_HOME"] => String::new(),
            ["am", "start", "-n", component] if *component == activity() => String::new(),
            _ => { owned = format!("Unexpected simulated command: {a:?}"); self.unexpected.push(owned.clone()); return Err(owned); }
        };
        Ok(output.into_bytes())
    }
}
impl Transport for Sim {
    fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
        append(&self.log, json!({"event":"command", "argv":args}));
        let result = self.execute(args);
        append(
            &self.log,
            json!({"event":"command_outcome", "argv":args, "result":result, "state":self.state}),
        );
        result
    }
    fn settle(&mut self) {
        append(&self.log, json!({"event":"settle", "simulated":true}));
    }
}
struct Journal {
    directory: PathBuf,
    log: Log,
    saved: Rc<RefCell<bool>>,
    snapshots: Vec<Snapshot>,
}
impl Storage for Journal {
    fn save_snapshot(&mut self, snapshot: &Snapshot) -> Result<String, String> {
        let path = self
            .directory
            .join(format!("snapshot-{}.json", self.snapshots.len()));
        durable(&path, &serde_json::to_vec_pretty(snapshot).unwrap())?;
        self.snapshots.push(snapshot.clone());
        *self.saved.borrow_mut() = true;
        append(&self.log, json!({"event":"durable_snapshot", "path":path}));
        Ok(path.to_string_lossy().into())
    }
    fn save_image(&mut self, name: &str, bytes: &[u8]) -> Result<String, String> {
        // Deliberately fake bytes, retained as .bin rather than a misleading hardware screenshot.
        let path = self.directory.join(format!("{name}.simulated.bin"));
        durable(&path, bytes)?;
        Ok(path.to_string_lossy().into())
    }
    fn save_diagnostic(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        durable(&self.directory.join(name), bytes)
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("Pass a NEW evidence directory")?,
    );
    fs::create_dir_all(&root)?;
    let mut cases: Vec<(String, String, Option<Result<String, String>>, bool, &str)> = vec![
        (
            "allowed-control".into(),
            format!("{HOME}\n{}", activity()),
            None,
            false,
            "allow",
        ),
        (
            "substring-package".into(),
            format!("{HOME}\n{}.spoof/{}.MainActivity", LAUNCHER, LAUNCHER),
            None,
            false,
            "keep",
        ),
        (
            "substring-activity".into(),
            format!("{HOME}\norg.example.spoof/{}.MainActivity", LAUNCHER),
            None,
            false,
            "keep",
        ),
        (
            "wrong-exact-package-activity".into(),
            format!("{HOME}\n{LAUNCHER}/{LAUNCHER}.OtherActivity"),
            None,
            false,
            "keep",
        ),
        (
            "duplicate-candidate".into(),
            format!("{HOME}\n{}\n{}", activity(), activity()),
            None,
            false,
            "keep",
        ),
        (
            "malformed-candidate".into(),
            format!("{HOME}\n{}\nbroken/component/extra", activity()),
            None,
            false,
            "keep",
        ),
        (
            "false-set-home-success".into(),
            format!("{HOME}\n{}", activity()),
            None,
            true,
            "rollback",
        ),
    ];
    for recovery in [
        "com.google.android.setupwizard/com.google.android.setupwizard.SetupWizardActivity",
        "com.google.android.tungsten.setupwraith/com.google.android.tungsten.setupwraith.MainActivity",
        "com.android.settings/com.android.settings.FallbackHome",
    ] {
        cases.push((
            format!("recovery-{}", recovery.split('/').next().unwrap()),
            format!("{HOME}\n{}\n{recovery}", activity()),
            None,
            false,
            "keep",
        ));
    }
    for (name, response) in [
        ("failed", Err("Simulated resolver failure".into())),
        ("malformed", Ok("not/a/component".into())),
        (
            "factory",
            Ok(
                "com.android.tv.settings/com.android.tv.settings.system.FactoryResetActivity"
                    .into(),
            ),
        ),
        (
            "resolver",
            Ok("android/com.android.internal.app.ResolverActivity".into()),
        ),
        (
            "factory-vendor",
            Ok("com.tcl.factory.view/com.tcl.factory.view.MainActivity".into()),
        ),
    ] {
        cases.push((
            format!("original-{name}"),
            format!("{HOME}\n{}", activity()),
            Some(response),
            false,
            "preflight",
        ));
    }
    let mut results = Vec::new();
    for name in [
        "readback-failure-restored",
        "readback-failure-unverified",
        "pre-disable-readback-failure",
    ] {
        cases.push((
            name.into(),
            format!("{HOME}\n{}", activity()),
            None,
            false,
            "readback",
        ));
    }
    for (name, candidates, original_response, refuse_home, expectation) in cases {
        let directory = root.join(&name);
        fs::create_dir_all(&directory)?;
        let log = Rc::new(RefCell::new(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(directory.join("transcript.jsonl"))?,
        ));
        let saved = Rc::new(RefCell::new(false));
        let original = State::original();
        let mut engine = Engine::new(
            Sim {
                state: original.clone(),
                log: log.clone(),
                saved: saved.clone(),
                candidates,
                original_response,
                refuse_home,
                resolver_failure: if name == "pre-disable-readback-failure" {
                    3
                } else if name == "readback-failure-unverified" {
                    2
                } else if name == "readback-failure-restored" {
                    1
                } else {
                    0
                },
                mutations: vec![],
                disables: vec![],
                unexpected: vec![],
                candidate_reads: 0,
                set_home: 0,
                default_reads_after_set: 0,
            },
            Journal {
                directory: directory.clone(),
                log: log.clone(),
                saved,
                snapshots: vec![],
            },
            "offline-home-acceptance".into(),
        );
        let preset = Preset {
            name: "Offline deferred Home recommendation acceptance".into(),
            entries: vec![Entry {
                package: RECOMMEND.into(),
                reason: "Exercise deferred home category".into(),
                risk: "medium".into(),
                source: "Simulated acceptance".into(),
                category: "home".into(),
                vendor: "Sony".into(),
            }],
        };
        let options = Options {
            install_home: true,
            disable_stock_home: true,
            stock_home: vec![STOCK.into()],
            dns_host: None,
        };
        let apply =
            engine.apply_with_options(&preset, "offline-fixture.apk", &options, |message| {
                append(&log, json!({"event":"progress", "message":message}))
            });
        let apply_ok = apply.is_ok();
        let apply_error = apply.as_ref().err().cloned();
        let applied_state = engine.transport.state.clone();
        let automatic_exact = applied_state == original;
        let disables = engine.transport.disables.clone();
        let mutations = engine.transport.mutations.len();
        let candidate_reads = engine.transport.candidate_reads;
        let set_home = engine.transport.set_home;
        let readback = engine.transport.default_reads_after_set;
        let unrelated_preserved = applied_state
            .settings
            .get("secure/enabled_accessibility_services")
            .is_some_and(|v| {
                v.split(':')
                    .filter(|s| *s != service())
                    .collect::<Vec<_>>()
                    .join(":")
                    == ACCESS
            });
        let mut restore = None;
        if apply_ok {
            if let Some(index) = engine.storage.snapshots.len().checked_sub(1) {
                let snapshot: Snapshot = serde_json::from_slice(&fs::read(
                    directory.join(format!("snapshot-{index}.json")),
                )?)?;
                restore = Some(engine.restore(&snapshot, |message| {
                    append(&log, json!({"event":"restore_progress", "message":message}))
                }));
            }
        }
        let exact = engine.transport.state == original;
        let reached = candidate_reads > 0 && set_home > 0;
        let expected_behavior = match expectation {
            "allow" => {
                apply_ok
                    && reached
                    && disables.contains(&STOCK.into())
                    && disables.contains(&RECOMMEND.into())
                    && applied_state.home == activity()
                    && unrelated_preserved
                    && restore == Some(Ok(()))
                    && exact
            }
            "keep" => {
                reached
                    && !disables.contains(&STOCK.into())
                    && !disables.contains(&RECOMMEND.into())
                    && unrelated_preserved
                    && exact
            }
            "rollback" => {
                !apply_ok && set_home > 0 && readback > 0 && disables.is_empty() && automatic_exact
            }
            "preflight" => {
                !apply_ok && mutations == 0 && engine.storage.snapshots.is_empty() && exact
            }
            "readback" => {
                !apply_ok
                    && set_home > 0
                    && readback > 0
                    && disables.is_empty()
                    && automatic_exact
                    && apply_error.as_ref().is_some_and(|error| {
                        !error.contains("No changes were made")
                            && if name == "readback-failure-unverified" {
                                error.contains("Automatic restore also failed")
                                    && !error.contains("Your original settings were restored")
                            } else {
                                error.contains("Your original settings were restored")
                            }
                    })
            }
            _ => unreachable!(),
        };
        let pass = expected_behavior && engine.transport.unexpected.is_empty();
        let result = json!({"case":name,"expectation":expectation,"pass":pass,"apply_ok":apply_ok,"apply_error":apply_error,"apply_notes":apply.as_ref().ok().map(|o| &o.notes),"apply_snapshot":apply.as_ref().ok().map(|o| &o.snapshot),"candidate_reads":candidate_reads,"set_home_commands":set_home,"resolved_reads_after_set":readback,"disable_commands":disables,"setup_mutations":mutations,"unrelated_accessibility_preserved":unrelated_preserved,"automatic_exact_restore":automatic_exact,"explicit_restore":restore,"exact_final_state":exact,"unexpected_commands":engine.transport.unexpected,"original":original,"after_apply":applied_state,"final":engine.transport.state});
        append(&log, json!({"event":"case_outcome","result":result}));
        durable(
            &directory.join("result.json"),
            &serde_json::to_vec_pretty(&result)?,
        )?;
        println!("{} {name}", if pass { "PASS" } else { "FAIL" });
        results.push(result);
    }
    // A prior-version cleanup-only backup can legitimately record a recovery
    // Home. Undo must validate its syntax/owner, not apply new install policy.
    for (name, saved_home, live_home) in [
        (
            "legacy-fallback-undo",
            "com.android.settings/.FallbackHome",
            "com.android.settings/com.android.settings.FallbackHome",
        ),
        (
            "legacy-resolver-undo",
            "android/com.android.internal.app.ResolverActivity",
            "android/com.android.internal.app.ResolverActivity",
        ),
    ] {
        let directory = root.join(name);
        fs::create_dir_all(&directory)?;
        let log = Rc::new(RefCell::new(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(directory.join("transcript.jsonl"))?,
        ));
        let saved = Rc::new(RefCell::new(false));
        let mut engine = Engine::new(
            Sim {
                state: State::original(),
                log: log.clone(),
                saved: saved.clone(),
                candidates: format!("{HOME}\n{}", activity()),
                original_response: None,
                refuse_home: false,
                resolver_failure: 0,
                mutations: vec![],
                disables: vec![],
                unexpected: vec![],
                candidate_reads: 0,
                set_home: 0,
                default_reads_after_set: 0,
            },
            Journal {
                directory: directory.clone(),
                log: log.clone(),
                saved,
                snapshots: vec![],
            },
            "offline-home-acceptance".into(),
        );
        let mut snapshot = engine.snapshot(&Preset {
            name: "Legacy cleanup-only".into(),
            entries: vec![],
        })?;
        snapshot.home = saved_home.into();
        snapshot.changed = vec![RECOMMEND.into()];
        snapshot.home_changed = false;
        engine.storage.save_snapshot(&snapshot)?;
        engine.transport.state.home = live_home.into();
        let original = engine.transport.state.clone();
        engine.transport.state.packages.insert(RECOMMEND.into(), 3);
        let outcome = engine.restore(&snapshot, |_| {});
        let pass = outcome.is_ok()
            && engine.transport.state == original
            && engine.transport.set_home == 0
            && engine.transport.unexpected.is_empty();
        let result = json!({"case":name,"pass":pass,"outcome":outcome,"saved_home":saved_home,"set_home_commands":engine.transport.set_home,"exact_restore":engine.transport.state == original,"unexpected_commands":engine.transport.unexpected});
        durable(
            &directory.join("result.json"),
            &serde_json::to_vec_pretty(&result)?,
        )?;
        println!("{} {name}", if pass { "PASS" } else { "FAIL" });
        results.push(result);
    }
    let pass = results.iter().all(|r| r["pass"] == true);
    durable(
        &root.join("summary.json"),
        &serde_json::to_vec_pretty(
            &json!({"pass":pass,"cases":results,"offline":true,"hardware_qualification":false}),
        )?,
    )?;
    if pass {
        Ok(())
    } else {
        Err(
            "Home handover acceptance failed; see durable summary.json and per-case transcripts"
                .into(),
        )
    }
}
