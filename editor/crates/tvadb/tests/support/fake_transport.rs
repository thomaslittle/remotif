//! Shared recorded fake; included by the existing transcript suite and native headless journey.
use tvadb::*;
#[derive(Default)]
pub struct Fake {
    pub mirror_forward: bool,
    pub mirror_forward_ack_lost: bool,
    pub mirror_directory: bool,
    pub mirror_file: bool,
    pub mirror_mkdir_ack_lost: bool,
    pub mirror_remove_ack_lost: bool,
    pub mirror_list_failed: bool,
    pub mirror_journal: std::rc::Rc<std::cell::RefCell<mirror::Resources>>,
    pub foreign_forward: bool,
    pub mirror_property_drift: bool,
    pub mirror_wrong_serial: bool,
    pub raw_enabled: std::collections::BTreeMap<String, u8>,
    pub fail_package: Option<String>,
    pub wrong_default_restore: bool,
    pub cleanup: bool,
    pub manufacturer: Option<String>,
    pub serial: Option<String>,
    pub settings: std::collections::BTreeMap<String, String>,
    pub network_settings: bool,
    pub package_states: std::collections::BTreeMap<String, u8>,
    pub fail_command: Option<String>,
    pub calls: Vec<Vec<String>>,
    pub disabled: bool,
    pub verify_failure: bool,
    pub service_checks: usize,
    pub home_service: bool,
    pub usb: bool,
    pub launcher_installed: bool,
    pub default_home: Option<String>,
    pub deny_self_repair: bool,
    pub leftover_packages: Vec<String>,
    pub extra_enabled: Vec<String>,
    pub drop_gathin: bool,
}
impl Transport for Fake {
    fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
        self.calls.push(args.to_vec());
        let command = args.join(" ");
        // Existing recorded TV fixture runs as the owner profile.
        if command.ends_with("shell am get-current-user") {
            return Ok(b"0\n".to_vec());
        }
        if self.network_settings {
            let shell = args
                .iter()
                .position(|a| a == "shell")
                .map(|i| &args[i + 1..])
                .unwrap_or(&[]);
            if shell.first().map(String::as_str) == Some("settings")
                && shell.get(2).map(String::as_str) == Some("global")
            {
                let value = match shell.get(1).map(String::as_str) {
                    Some("list") => format!(
                        "airplane_mode_on=0\n{}",
                        self.settings
                            .iter()
                            .map(|(k, v)| format!("{k}={v}\n"))
                            .collect::<String>()
                    ),
                    Some("get") => self
                        .settings
                        .get(&shell[3])
                        .cloned()
                        .unwrap_or_else(|| "null".into()),
                    Some("put") => {
                        self.settings.insert(
                            shell[3].clone(),
                            shell[4].trim_matches('\'').replace("'\\''", "'"),
                        );
                        String::new()
                    }
                    Some("delete") => {
                        self.settings.remove(&shell[3]);
                        String::new()
                    }
                    _ => panic!("unexpected global setting command"),
                };
                return Ok(value.into_bytes());
            }
        }
        if self.cleanup {
            if self
                .fail_command
                .as_ref()
                .is_some_and(|v| command.contains(v))
            {
                self.fail_command = None;
                return Err("Fake TV refused command".into());
            }
            let shell = args
                .iter()
                .position(|a| a == "shell")
                .map(|i| &args[i + 1..])
                .unwrap_or(&[]);
            let response = match shell.first().map(String::as_str) {
                Some("getprop") => Some(format!(
                    "[ro.serialno]: [{}]\n[ro.product.manufacturer]: [{}]\n[ro.product.model]: [BRAVIA demo]\n[ro.build.fingerprint]: [demo-build]\n[ro.build.version.sdk]: [31]\n[ro.build.characteristics]: [tv]\n",
                    self.serial.as_deref().unwrap_or("DEMO-ONLY"),
                    self.manufacturer.as_deref().unwrap_or("Sony")
                )),
                Some("settings") if shell.get(1).map(String::as_str) == Some("list") => {
                    Some(format!(
                        "airplane_mode_on=0\n{}",
                        self.settings
                            .iter()
                            .map(|(k, v)| format!("{k}={v}\n"))
                            .collect::<String>()
                    ))
                }
                Some("settings") if shell.len() >= 4 => {
                    let key = shell[3].clone();
                    if shell[1] == "delete" {
                        self.settings.remove(&key);
                    }
                    if shell[1] == "put" {
                        self.settings
                            .insert(key, shell[4].trim_matches('\'').replace("'\\''", "'"));
                    }
                    Some(String::new())
                }
                Some("dumpsys") if shell.get(1).map(String::as_str) == Some("package") => {
                    Some(format!(
                        "  User 0: installed=true enabled={}\n",
                        self.package_states.get(&shell[2]).unwrap_or(&0)
                    ))
                }
                Some("pm") if shell.get(1).map(String::as_str) == Some("list") => {
                    let disabled = shell.iter().any(|a| a == "-d");
                    let mut packages = vec![
                        "com.android.settings",
                        "com.sony.dtv.promos",
                        "com.sony.dtv.sonyselect",
                    ];
                    packages.retain(|p| {
                        (self.package_states.get(*p).copied().unwrap_or(0) >= 2) == disabled
                    });
                    Some(packages.iter().map(|p| format!("package:{p}\n")).collect())
                }
                Some("pm") if shell.len() == 5 => {
                    let value = match shell[1].as_str() {
                        "disable-user" => 3,
                        "enable" => 1,
                        "default-state" => 0,
                        _ => panic!("unexpected fake mutation"),
                    };
                    self.package_states.insert(shell[4].clone(), value);
                    Some("Package new state updated".into())
                }
                _ => None,
            };
            if let Some(response) = response {
                return Ok(response.into_bytes());
            }
            panic!("Unexpected cleanup fake command: {command}");
        }
        let out = if command.contains("shell mkdir /data/local/tmp/remotif-mirror-") {
            assert_eq!(
                self.mirror_journal.borrow().directory,
                mirror::Directory::Uncertain,
                "directory intent must precede mkdir"
            );
            self.mirror_directory = true;
            if self.mirror_mkdir_ack_lost {
                return Err("fixture cancelled after mkdir side effect".into());
            }
            ""
        } else if command.contains("push verified-local-server.jar") {
            assert_eq!(
                self.mirror_journal.borrow().directory,
                mirror::Directory::Owned
            );
            self.mirror_file = true;
            ""
        } else if command.contains("shell rm -f /data/local/tmp/remotif-mirror-") {
            self.mirror_file = false;
            ""
        } else if command.contains("shell rmdir /data/local/tmp/remotif-mirror-") {
            assert!(!self.mirror_file);
            self.mirror_directory = false;
            ""
        } else if command.ends_with("forward --list") {
            if self.mirror_list_failed {
                return Err("fixture forward listing failed".into());
            }
            if self.foreign_forward {
                "someone-else tcp:43123 localabstract:user-server\n"
            } else if self.mirror_forward {
                "192.0.2.1:5555 tcp:43123 localabstract:scrcpy_01234567\n"
            } else {
                ""
            }
        } else if command.contains("forward tcp:0 localabstract:scrcpy_") {
            assert_eq!(
                self.mirror_journal.borrow().forward,
                mirror::Forward::Uncertain,
                "forward intent must precede allocation"
            );
            self.mirror_forward = true;
            if self.mirror_forward_ack_lost {
                return Err("fixture cancelled after forward side effect".into());
            }
            "43123\n"
        } else if command.ends_with("forward --remove tcp:43123") {
            self.mirror_forward = false;
            if self.mirror_remove_ack_lost {
                return Err("fixture cancelled after forward removal side effect".into());
            }
            ""
        } else if command.ends_with("devices -l") {
            if self.usb {
                "List of devices attached\nABC123 device product:bravia model:BRAVIA\n"
            } else {
                "List of devices attached\n192.0.2.1:5555 device product:bravia model:BRAVIA\n"
            }
        } else if command.contains(" pair ") {
            "Successfully paired"
        } else if let Some(pkg) = command.split("pm list packages --user 0 ").nth(1) {
            let pkg = pkg.trim();
            if pkg == LAUNCHER && self.launcher_installed {
                return Ok(format!("package:{LAUNCHER}\n").into_bytes());
            }
            if self.leftover_packages.iter().any(|id| id == pkg) {
                return Ok(format!("package:{pkg}\n").into_bytes());
            }
            ""
        } else if command.contains(&format!("dumpsys package {LAUNCHER}")) {
            if self.deny_self_repair {
                "android.permission.WRITE_SECURE_SETTINGS: granted=false\n"
            } else {
                "requested permissions:\n  android.permission.WRITE_SECURE_SETTINGS\ninstall permissions:\n  android.permission.WRITE_SECURE_SETTINGS: granted=true\n"
            }
        } else if let Some(package) = command.split("dumpsys package ").nth(1) {
            let raw = self.raw_enabled.get(package).copied().unwrap_or(0);
            return Ok(format!("Package [{package}]:\n  User 0: installed=true hidden=false enabled={raw}\n  User 10: installed=true enabled=1\n").into_bytes());
        } else if command.ends_with("getprop") {
            let drift = if self.mirror_property_drift {
                "[sys.fixture.unrelated]: [changed]\n"
            } else {
                ""
            };
            return Ok(format!("{drift}[ro.serialno]: [{}]\n[ro.product.manufacturer]: [Sony]\n[ro.product.model]: [BRAVIA]\n[ro.build.version.sdk]: [31]\n[ro.build.characteristics]: [tv]\n",if self.mirror_wrong_serial { "FAKE-OTHER-TV" } else { self.serial.as_deref().unwrap_or("DEMO-BRAVIA-001") }).into_bytes());
        } else if command.contains("pm list packages -e") {
            let mut list = String::from(
                "package:com.sony.dtv.promos\npackage:com.android.settings\npackage:com.google.android.inputmethod.latin\n",
            );
            if self.disabled {
                list = list.replace("package:com.sony.dtv.promos\n", "");
            }
            if !self.drop_gathin {
                list.push_str("package:com.gathin.tvhome\n");
            }
            for package in &self.extra_enabled {
                if self.raw_enabled.get(package) != Some(&3) {
                    list.push_str(&format!("package:{package}\n"));
                }
            }
            return Ok(list.into_bytes());
        } else if command.contains("pm list packages -d") {
            let mut list = String::from("package:com.google.android.videos\n");
            if self.disabled {
                list.push_str("package:com.sony.dtv.promos\n");
            }
            for package in &self.extra_enabled {
                if self.raw_enabled.get(package) == Some(&3) {
                    list.push_str(&format!("package:{package}\n"));
                }
            }
            return Ok(list.into_bytes());
        } else if command.contains("set-home-activity") {
            self.default_home = args.last().cloned();
            "Success"
        } else if command.contains("resolve-activity") {
            return Ok(self.default_home.as_deref().unwrap_or("com.google.android.apps.tv.launcherx/.MainActivity").as_bytes().to_vec());
        } else if command.contains("query-activities") {
            return Ok(format!("{}\ncom.google.android.apps.tv.launcherx/.MainActivity\n", activity()).into_bytes());
        } else if command.ends_with("dumpsys role") {
            "ROLE STATE (dumpsys role):\n{\nuser_states=[\n{\nuser_id=0\nroles=[\n{\nname=android.app.role.HOME\nholders=com.gathin.tvhome\n}\n]\n}\n]\n}"
        } else if command.ends_with("get secure enabled_accessibility_services") {
            if self.home_service {
                return Ok(format!("org.example.reader/.Service:{}\n", service()).into_bytes());
            } else {
                "com.gathin.tvhome/com.gathin.tvhome.HomeKeyService:org.example.reader/.Service\n"
            }
        } else if command.contains("settings put secure enabled_accessibility_services") {
            self.home_service = command.contains(LAUNCHER);
            ""
        } else if command.ends_with("get secure accessibility_enabled") {
            "1\n"
        } else if command.ends_with("get secure default_input_method") {
            "com.google.android.inputmethod.latin/.LatinIME\n"
        } else if command.ends_with("dumpsys accessibility") {
            self.service_checks += 1;
            if self.service_checks < 3 {
                return Ok(format!(
                    "Bound services:{{}}\nBinding services:{{{{{}}}}}",
                    service()
                )
                .into_bytes());
            } else {
                return Ok(format!(
                    "Bound services:{{Service[label={}, eventTypes=TYPE_WINDOW_STATE_CHANGED]}}\nEnabled services:{{{{{}}}}}",
                    brand::DISPLAY_NAME,
                    service()
                )
                .into_bytes());
            }
        } else if command.contains("disable-user") {
            let package = args.last().unwrap();
            if self.fail_package.as_ref() == Some(package) {
                return Err("fixture second-package failure".into());
            }
            self.raw_enabled.insert(package.clone(), 3);
            if package == "com.sony.dtv.promos" {
                self.disabled = true;
            }
            "Package new state: disabled-user"
        } else if command.contains("pm enable") {
            let package = args.last().unwrap();
            self.raw_enabled.insert(package.clone(), 1);
            if package == "com.sony.dtv.promos" {
                self.disabled = false;
            }
            "Package new state: enabled"
        } else if command.contains("pm default-state") {
            let package = args.last().unwrap();
            self.raw_enabled.insert(
                package.clone(),
                if self.wrong_default_restore { 1 } else { 0 },
            );
            if package == "com.sony.dtv.promos" {
                self.disabled = false;
            }
            "Package new state: default"
        } else if command.contains("dumpsys activity activities") {
            if self.verify_failure {
                "mResumedActivity=com.google.android.apps.tv.launcherx/.MainActivity"
            } else {
                return Ok(format!("mResumedActivity={}", activity()).into_bytes());
            }
        } else if command.contains("screencap") {
            return Ok(b"\x89PNG\r\n\x1a\nfake-image".to_vec());
        } else if command.contains("install") {
            "Success"
        } else {
            ""
        };
        Ok(out.as_bytes().to_vec())
    }
}
#[derive(Default)]
pub struct Memory {
    pub diagnostics: Vec<Vec<u8>>,
    pub fail: bool,
    pub saved: Vec<Snapshot>,
    pub cleanup_saved: Vec<tvadb::cleanup::Plan>,
}
impl Storage for Memory {
    fn save_diagnostic(&mut self, _: &str, bytes: &[u8]) -> Result<(), String> {
        if self.fail {
            return Err("disk full".into());
        }
        self.diagnostics.push(bytes.to_vec());
        Ok(())
    }

    fn save_cleanup(&mut self, plan: &tvadb::cleanup::Plan) -> Result<String, String> {
        if self.fail {
            return Err("disk full".into());
        }
        self.cleanup_saved.push(plan.clone());
        Ok("demo-cleanup.json".into())
    }
    fn save_snapshot(&mut self, snapshot: &Snapshot) -> Result<String, String> {
        if self.fail {
            Err("disk full".into())
        } else {
            self.saved.push(snapshot.clone());
            Ok("snapshot.json".into())
        }
    }
    fn save_image(&mut self, _: &str, _: &[u8]) -> Result<String, String> {
        Ok("before.png".into())
    }
}
