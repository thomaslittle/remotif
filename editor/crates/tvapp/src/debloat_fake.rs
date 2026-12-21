//! In-process demo transport, used only when the existing runtime demo guard is on.
use std::collections::BTreeMap;
use tvadb::{Engine, Snapshot, Storage, Transport, debloat::Backup};
// The existing native journey can hold a real demo worker at its first read.
#[cfg(any(test, feature = "headless"))]
pub static READ_GATE: std::sync::Mutex<Option<std::sync::Arc<[std::sync::atomic::AtomicBool; 2]>>> =
    std::sync::Mutex::new(None);
pub struct Fake {
    pub states: BTreeMap<String, u8>,
    pub calls: Vec<String>,
    pub serial: String,
    pub fail_disable: bool,
    pub fail_undo: bool,
}
pub struct Memory {
    pub backup: Option<Backup>,
    pub fail: bool,
}
pub fn engine(id: &str) -> Engine<Fake, Memory> {
    Engine::new(
        Fake {
            states: [
                ("com.sony.dtv.promos", 0),
                ("com.sony.dtv.sonyselect", 1),
                ("com.sony.dtv.livingfit", 3),
                ("com.android.settings", 0),
                ("com.example.unknown", 0),
            ]
            .into_iter()
            .map(|(p, s)| (p.into(), s))
            .collect(),
            calls: Vec::new(),
            serial: "DEMO-TV-ONLY".into(),
            fail_disable: false,
            fail_undo: false,
        },
        Memory {
            backup: None,
            fail: false,
        },
        id.into(),
    )
}
impl Fake {
    pub fn load_disabled(&mut self, backup: &Backup) {
        for c in &backup.plan.changes {
            self.states.insert(c.package.clone(), 3);
        }
    }
}
impl Transport for Fake {
    fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
        let command = args.join(" ");
        #[cfg(any(test, feature = "headless"))]
        if command.ends_with("shell getprop ro.serialno") {
            let gate = READ_GATE.lock().unwrap().take();
            if let Some(gate) = gate {
                use std::sync::atomic::Ordering;
                gate[0].store(true, Ordering::SeqCst);
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
                while !gate[1].load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }
        }
        self.calls.push(command.clone());
        println!("Demo transport: {command}");
        let shell = args
            .iter()
            .position(|a| a == "shell")
            .ok_or("Only shell commands supported by cleanup demo.")?;
        let a: Vec<&str> = args[shell + 1..].iter().map(String::as_str).collect();
        let text = match a.as_slice() {
            ["getprop"] => format!(
                "[ro.serialno]: [{}]\n[ro.product.manufacturer]: [Sony]\n[ro.product.model]: [Demo]\n[ro.product.device]: [Demo]\n[ro.build.characteristics]: [tv]\n[ro.build.version.sdk]: [31]\n",
                self.serial
            ),
            ["getprop", "ro.serialno"] => self.serial.clone(),
            ["getprop", "ro.build.fingerprint"] => "demo/tv/approved:31".into(),
            ["am", "get-current-user"] => "0".into(),
            ["pm", "help"] => "disable-user default-state enable".into(),
            ["pm", "list", "packages", "--user", "0"] => self
                .states
                .keys()
                .map(|p| format!("package:{p}\n"))
                .collect(),
            ["settings", "get", "secure", "default_input_method"] => {
                "com.google.android.inputmethod.latin/.Ime".into()
            }
            [
                "settings",
                "get",
                "secure",
                "enabled_accessibility_services",
            ] => "null".into(),
            ["cmd", "package", "resolve-activity", ..] => {
                "com.google.android.apps.tv.launcherx/.MainActivity".into()
            }
            ["dumpsys", "role"] => {
                "User 0:\nandroid.app.role.HOME:\nholders=[com.google.android.apps.tv.launcherx]"
                    .into()
            }
            ["dumpsys", "package", id] => {
                let value = self.states.get(*id).ok_or("Demo package missing")?;
                format!(
                    "Package [{id}]\n User 0: installed=true hidden=false suspended=false stopped=false enabled={value}"
                )
            }
            [
                "pm",
                operation @ ("disable-user" | "default-state" | "enable"),
                "--user",
                "0",
                id,
            ] => {
                if (*operation == "disable-user" && self.fail_disable)
                    || (*operation != "disable-user" && self.fail_undo)
                {
                    return Err("Demo transport rejected app change.".into());
                }
                *self.states.get_mut(*id).ok_or("Demo package missing")? = match *operation {
                    "disable-user" => 3,
                    "enable" => 1,
                    _ => 0,
                };
                "Package state updated".into()
            }
            _ => return Err(format!("Unexpected cleanup demo command: {a:?}")),
        };
        Ok(text.into_bytes())
    }
}
impl Storage for Memory {
    fn save_snapshot(&mut self, _: &Snapshot) -> Result<String, String> {
        Err("Cleanup must use a dedicated backup.".into())
    }
    fn save_image(&mut self, _: &str, _: &[u8]) -> Result<String, String> {
        Err("Cleanup does not write screenshots.".into())
    }
    fn save_debloat(&mut self, backup: &Backup) -> Result<String, String> {
        if self.fail {
            return Err("Demo backup disk is full.".into());
        }
        println!(
            "Demo storage: complete backup {} saved before mutation",
            backup.id
        );
        self.backup = Some(backup.clone());
        Ok("demo-only/debloat.json".into())
    }
}

/// Extends the existing headless action journey, without a new test framework.
#[cfg(any(test, feature = "headless"))]
pub fn verify() {
    let catalog =
        serde_json::from_str(include_str!("../../../../schema/presets/catalog.json")).unwrap();
    let mut e = engine("192.0.2.44:5555");
    let original = e.transport.states.clone();
    let inventory = e.debloat_inventory(&catalog).unwrap();
    assert!(
        inventory
            .apps
            .iter()
            .find(|a| a.package == "com.android.settings")
            .unwrap()
            .blocked
            .is_some()
    );
    assert!(
        inventory
            .apps
            .iter()
            .find(|a| a.package == "com.example.unknown")
            .unwrap()
            .blocked
            .is_some()
    );
    assert!(
        inventory
            .apps
            .iter()
            .find(|a| a.package == "com.sony.dtv.livingfit")
            .unwrap()
            .blocked
            .is_some()
    );
    let selected = [
        "com.sony.dtv.promos".into(),
        "com.sony.dtv.sonyselect".into(),
    ]
    .into_iter()
    .collect();
    let plan = inventory.plan(&selected).unwrap();
    assert_eq!(e.transport.states, original, "preview must never mutate");
    e.storage.fail = true;
    assert!(e.debloat_apply(&plan, &catalog, "blocked.backup").is_err());
    assert_eq!(
        e.transport.states, original,
        "backup failure must precede every mutation"
    );
    e.storage.fail = false;
    e.transport.serial = "OTHER-TV".into();
    assert!(e.debloat_apply(&plan, &catalog, "wrong.identity").is_err());
    assert_eq!(e.transport.states, original);
    e.transport.serial = "DEMO-TV-ONLY".into();
    e.transport.states.insert("com.sony.dtv.promos".into(), 1);
    assert!(e.debloat_apply(&plan, &catalog, "stale.plan").is_err());
    e.transport.states = original.clone();
    e.debloat_apply(&plan, &catalog, "happy.path").unwrap();
    assert!(selected.iter().all(|p| e.transport.states[p] == 3));
    let backup = e.storage.backup.clone().unwrap();
    e.debloat_restore(&backup, &catalog).unwrap();
    assert_eq!(
        e.transport.states, original,
        "Default and explicit Enabled must restore exactly"
    );
    e.debloat_restore(&backup, &catalog).unwrap();
    e.transport.fail_disable = true;
    assert!(e.debloat_apply(&plan, &catalog, "failed.apply").is_err());
    assert_eq!(e.transport.states, original);
    e.transport.fail_disable = false;
    e.debloat_apply(&plan, &catalog, "undo.failure").unwrap();
    e.transport.fail_undo = true;
    assert!(e.debloat_restore(&backup, &catalog).is_err());
    e.transport.fail_undo = false;
    e.debloat_restore(&backup, &catalog).unwrap();
    assert_eq!(e.transport.states, original);
    assert!(
        e.transport.calls.iter().all(|c| !c.contains("uninstall")
            && !c.contains(" clear ")
            && !c.contains(" install "))
    );
    let args: Vec<String> = std::env::args().collect();
    if let Some(value) = args.windows(2).find(|p| p[0] == "--debloat-evidence-dir") {
        let root = std::path::PathBuf::from(&value[1]);
        assert!(
            crate::native::data().starts_with(&root),
            "native backup evidence requires APPDATA/XDG_DATA_HOME inside the evidence directory"
        );
        let mut disk_engine = Engine::new(
            engine("192.0.2.44:5555").transport,
            crate::native::Disk {
                directory: root.join("native-backup"),
            },
            "192.0.2.44:5555".into(),
        );
        disk_engine
            .debloat_apply(&plan, &catalog, "durable.roundtrip")
            .unwrap();
        let reopened = crate::debloat_runtime::latest_backup()
            .expect("durable recovery pointer must reopen the saved JSON");
        assert_eq!(reopened.plan, plan);
        disk_engine.debloat_restore(&reopened, &catalog).unwrap();
        assert_eq!(disk_engine.transport.states, original);
        println!(
            "Debloat native Disk journey passed: synced JSON and recovery pointer, reopened backup, exact undo using fake TV transport. No TV I/O."
        );
    }
    println!(
        "Debloat Engine journey passed: read-only preview, protected/unknown/already-off apps, failed backup, wrong TV identity, stale plan, disable, exact default/enable undo, idempotent undo, rejected apply and retryable undo failure. No TV I/O."
    );
}
