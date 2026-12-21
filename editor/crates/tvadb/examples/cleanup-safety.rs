//! Offline command-path acceptance: production Engine, simulated ADB transport.
//! This never opens a network connection and is not a hardware qualification.
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tvadb::{Engine, Entry, Preset, Snapshot, Storage, Transport, debloat::Backup};

const CORE: &[&str] = &[
    "com.android.shell",
    "com.android.phone",
    "com.android.ext.services",
    "com.google.android.ext.services",
    "com.android.ext.shared",
    "com.google.android.ext.shared",
    "com.android.modulemetadata",
    "com.google.android.modulemetadata",
    "com.google.android.overlay.modules.permissioncontroller.forframework",
    "com.google.android.overlay.modules.ext.services",
    "com.android.vending",
];
const EXISTING: &[&str] = &[
    "com.android.settings",
    "com.google.android.tungsten.setupwraith",
    "com.google.android.tv.remote.service",
    "com.vendor.tvinput",
    "com.vendor.bluetooth",
    "com.vendor.networkstack",
    "com.vendor.keyboard",
    "com.vendor.home",
    "com.vendor.assist",
];

struct Device {
    states: BTreeMap<String, u8>,
    calls: Vec<String>,
    saved: Arc<AtomicBool>,
}
impl Transport for Device {
    fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
        self.calls.push(args.join(" "));
        let offset = args
            .iter()
            .position(|v| v == "shell")
            .ok_or("Only shell reads/writes are expected")?;
        let args = args[offset + 1..]
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let answer = match args.as_slice() {
            ["getprop"] => "[ro.build.characteristics]: [tv]\n[ro.build.version.sdk]: [31]\n[ro.product.manufacturer]: [Fixture]\n[ro.product.model]: [Offline acceptance]\n[ro.product.device]: [fixture]\n[ro.serialno]: [SIMULATED]\n[ro.build.fingerprint]: [fixture/acceptance/31]".into(),
            ["getprop", "ro.serialno"] => "SIMULATED".into(),
            ["getprop", "ro.build.fingerprint"] => "fixture/acceptance/31".into(),
            ["am", "get-current-user"] => "0".into(),
            ["pm", "help"] => "set-home-activity disable-user default-state enable".into(),
            ["pm", "list", "packages", "--user", "0"] => self.states.keys().map(|p| format!("package:{p}\n")).collect(),
            ["pm", "list", "packages", filter @ ("-e" | "-d"), "--user", "0"] => self.states.iter().filter(|(_,s)| if *filter == "-e" { **s <= 1 } else { **s > 1 }).map(|(p,_)| format!("package:{p}\n")).collect(),
            ["cmd", "package", "resolve-activity", ..] => "com.vendor.home/.Main".into(),
            ["dumpsys", "role"] => "User 0:\nandroid.app.role.HOME:\nholders=[com.vendor.home]".into(),
            ["settings", "get", "secure", "default_input_method"] => "com.vendor.keyboard/.Ime".into(),
            ["settings", "get", "secure", "accessibility_enabled"] => "0".into(),
            ["settings", "get", "secure", "enabled_accessibility_services"] => "com.vendor.assist/.Service".into(),
            ["settings", "get", ..] => "null".into(),
            ["dumpsys", "package", id] => {
                let state = self.states.get(*id).ok_or("Missing simulated package")?;
                format!("Packages:\n  Package [{id}] (fixture):\n    requested permissions:\n      android.permission.INTERNET\n    install permissions:\n    User 0: ceDataInode=123 installed=true hidden=false suspended=false enabled={state}\n")
            }
            ["pm", operation @ ("disable-user" | "enable" | "default-state"), "--user", "0", id] => {
                if !self.saved.load(Ordering::SeqCst) { return Err("Mutation attempted before durable backup".into()); }
                *self.states.get_mut(*id).ok_or("Missing mutation package")? = match *operation { "disable-user" => 3, "enable" => 1, _ => 0 };
                "Package state updated".into()
            }
            _ => return Err(format!("Unexpected simulated command: {args:?}")),
        };
        Ok(answer.into_bytes())
    }
}
struct Journal {
    path: PathBuf,
    saved: Arc<AtomicBool>,
    backup: Option<Backup>,
}
impl Storage for Journal {
    fn save_snapshot(&mut self, _: &Snapshot) -> Result<String, String> {
        Err("This acceptance uses the dedicated cleanup journal".into())
    }
    fn save_image(&mut self, _: &str, _: &[u8]) -> Result<String, String> {
        Err("No screenshots in offline Engine acceptance".into())
    }
    fn save_debloat(&mut self, backup: &Backup) -> Result<String, String> {
        let mut file = fs::File::create(&self.path).map_err(|e| e.to_string())?;
        file.write_all(&serde_json::to_vec_pretty(backup).unwrap())
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        self.backup = Some(backup.clone());
        self.saved.store(true, Ordering::SeqCst);
        Ok(self.path.to_string_lossy().into())
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("Pass an evidence directory")?,
    );
    fs::create_dir_all(&directory)?;
    let mut cases = Vec::new();
    for (index, id) in CORE
        .iter()
        .chain(EXISTING)
        .chain(["com.example.telemetry"].iter())
        .enumerate()
    {
        let saved = Arc::new(AtomicBool::new(false));
        let states = [*id, "com.vendor.home", "com.vendor.keyboard"]
            .into_iter()
            .map(|id| (id.to_owned(), 0))
            .collect();
        let mut engine = Engine::new(
            Device {
                states,
                calls: Vec::new(),
                saved: saved.clone(),
            },
            Journal {
                path: directory.join(format!("journal-{index}.json")),
                saved,
                backup: None,
            },
            "offline-acceptance".into(),
        );
        let catalog = Preset {
            name: "Explicit offline custom-preset acceptance".into(),
            entries: vec![Entry {
                package: (*id).into(),
                reason: "Acceptance fixture".into(),
                risk: "medium".into(),
                category: "background".into(),
                source: "Offline acceptance, not a shipping recommendation".into(),
                vendor: "Fixture".into(),
            }],
        };
        let original = engine.transport.states.clone();
        let snapshot = engine.snapshot(&catalog)?;
        let inventory = engine.debloat_inventory(&catalog)?;
        let selected = BTreeSet::from([(*id).to_owned()]);
        let mut blocked = false;
        let mut refusal = None;
        match inventory.plan(&selected) {
            Ok(plan) => {
                engine.debloat_apply(&plan, &catalog, &format!("acceptance_{index}"))?;
                let backup = engine.storage.backup.clone().ok_or("No saved journal")?;
                engine.debloat_restore(&backup, &catalog)?;
            }
            Err(error) => {
                blocked = true;
                refusal = Some(error);
            }
        }
        let disable_calls = engine
            .transport
            .calls
            .iter()
            .filter(|line| line.contains("shell pm disable-user"))
            .collect::<Vec<_>>();
        let expected_block = *id != "com.example.telemetry";
        let passed = blocked == expected_block
            && snapshot.changed.contains(&(*id).to_owned()) != expected_block
            && engine.transport.states == original
            && (expected_block == disable_calls.is_empty());
        cases.push(json!({"package":id,"expected_protected":expected_block,"blocked":blocked,"refusal":refusal,"setup_candidate":snapshot.changed.contains(&(*id).to_owned()),"disable_calls":disable_calls,"exact_restore":engine.transport.states==original,"pass":passed}));
        fs::write(
            directory.join(format!("commands-{index}.json")),
            serde_json::to_vec_pretty(&engine.transport.calls)?,
        )?;
    }
    let passed = cases.iter().all(|case| case["pass"] == true);
    let result = json!({"status":if passed {"PASS"} else {"FAIL"},"transport":"Simulated ADB; production Engine snapshot/inventory/plan/apply/restore", "network_connections":false,"physical_tv_verified":false,"cases":cases});
    fs::write(
        directory.join("result.json"),
        serde_json::to_vec_pretty(&result)?,
    )?;
    println!(
        "{}: {} command-path cases; evidence {}",
        if passed { "PASS" } else { "FAIL" },
        result["cases"].as_array().unwrap().len(),
        directory.display()
    );
    if !passed {
        std::process::exit(1);
    }
    Ok(())
}
