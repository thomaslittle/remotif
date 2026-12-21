//! Thin ADB process adapter.
//!
//! The bridge owns no TV business logic: keycodes, preview capture, cleanup
//! plans and health formatting all come from `tvadb`. This module only knows
//! how to find and run the platform-tools executable safely.

use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tvadb::{SERVER_PORT, Transport};

const COMMAND_TIMEOUT: Duration = Duration::from_secs(45);

/// Resolve `adb` the same way the desktop does: explicit override, then a
/// staged `platform-tools` folder, then `ANDROID_HOME`, then `PATH`.
pub fn executable(explicit: Option<&Path>) -> PathBuf {
    if let Some(path) = explicit {
        return path.to_path_buf();
    }
    if let Some(path) = std::env::var_os("REMOTIFD_ADB").map(PathBuf::from) {
        return path;
    }
    let bundle = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let staged = bundle.join("platform-tools");
    let sdk = std::env::var_os("ANDROID_HOME")
        .or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))
        .map(|home| PathBuf::from(home).join("platform-tools"));
    let path = std::env::var_os("PATH");
    resolve_executable(&staged, sdk.as_deref(), "adb", path.as_deref())
        .unwrap_or_else(|| staged.join(format!("adb{}", std::env::consts::EXE_SUFFIX)))
}

fn resolve_executable(
    staged_dir: &Path,
    sdk_dir: Option<&Path>,
    name: &str,
    path_env: Option<&OsStr>,
) -> Option<PathBuf> {
    let filename = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let staged = staged_dir.join(&filename);
    if staged.is_file() {
        return Some(staged);
    }
    if let Some(sdk) = sdk_dir {
        let candidate = sdk.join(&filename);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    path_env
        .into_iter()
        .flat_map(std::env::split_paths)
        .map(|directory| directory.join(&filename))
        .find(|candidate| candidate.is_file())
}

/// Runs one platform-tools command with a bounded lifetime and friendly
/// connection diagnostics. No shell is involved.
pub struct AdbTransport {
    pub executable: PathBuf,
}

impl AdbTransport {
    pub fn new(executable: PathBuf) -> Self {
        Self { executable }
    }
}

impl Transport for AdbTransport {
    fn settle(&mut self) {
        std::thread::sleep(Duration::from_millis(900));
    }

    fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
        if !self.executable.is_file() {
            return Err(
                "TV connection tools are missing. Restore the complete app package. For a source or standalone bridge build, stage platform-tools or pass --adb."
                    .into(),
            );
        }
        let mut command = Command::new(&self.executable);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command
            .spawn()
            .map_err(|_| "The TV connection helper could not start.".to_string())?;
        let mut stdout = child.stdout.take().expect("piped stdout");
        let mut stderr = child.stderr.take().expect("piped stderr");
        let output = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stdout.read_to_end(&mut bytes);
            bytes
        });
        let errors = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stderr.read_to_end(&mut bytes);
            bytes
        });
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(_) => {
                    let _ = child.kill();
                    return Err("The TV connection ended unexpectedly.".into());
                }
            }
            if start.elapsed() > COMMAND_TIMEOUT {
                let _ = child.kill();
                let _ = child.wait();
                return Err(
                    "Your TV took too long to respond. Check its connection and try again.".into(),
                );
            }
            std::thread::sleep(Duration::from_millis(25));
        };
        let bytes = output.join().unwrap_or_default();
        let error = errors.join().unwrap_or_default();
        if let Some(message) =
            connection_failure(args, &bytes).or_else(|| connection_failure(args, &error))
        {
            return Err(message);
        }
        // Sony prints the full package-manager manual and exits non-zero for
        // `pm help`; the capability probe only needs that text.
        let help_probe = args
            .windows(3)
            .any(|part| part[0] == "shell" && part[1] == "pm" && part[2] == "help");
        if status.success()
            || (help_probe && String::from_utf8_lossy(&bytes).contains("disable-user"))
        {
            Ok(bytes)
        } else {
            let detail = String::from_utf8_lossy(&error);
            if detail.contains("unauthorized") {
                Err("Look at your TV and choose Allow, then try again.".into())
            } else if detail.contains("offline") || detail.contains("not found") {
                Err("Your TV disconnected. Check its Wi-Fi and debugging switch.".into())
            } else {
                Err(
                    "Your TV could not complete that step. Check the connection and try again."
                        .into(),
                )
            }
        }
    }
}

fn connection_failure(args: &[String], bytes: &[u8]) -> Option<String> {
    if !args.iter().any(|a| a == "connect") {
        return None;
    }
    let message = String::from_utf8_lossy(bytes).to_lowercase();
    if message.contains("refused") || message.contains("10061") {
        Some("Connection refused. Your TV's debugging switch may be off.".into())
    } else if message.contains("unauthorized") || message.contains("authentication") {
        Some("Look at your TV and choose Allow, then try again.".into())
    } else if message.contains("timed out")
        || message.contains("timeout")
        || message.contains("10060")
        || message.contains("unreachable")
    {
        Some("The TV did not answer. Check that both devices are on the same network.".into())
    } else {
        None
    }
}

/// Run a shell command on exactly one transport target and return trimmed text.
pub fn shell_text(
    transport: &mut AdbTransport,
    target: &str,
    args: &[&str],
) -> Result<String, String> {
    let bytes = shell_bytes(transport, target, args)?;
    String::from_utf8(bytes)
        .map(|text| text.trim().to_string())
        .map_err(|_| "The TV returned unreadable text.".into())
}

pub fn shell_bytes(
    transport: &mut AdbTransport,
    target: &str,
    args: &[&str],
) -> Result<Vec<u8>, String> {
    if target.trim().is_empty() || target.contains('\0') || target.contains(['\n', '\r']) {
        return Err("No TV is selected.".into());
    }
    let mut argv = vec![
        "-P".to_string(),
        SERVER_PORT.to_string(),
        "-s".to_string(),
        target.to_string(),
    ];
    argv.extend(args.iter().map(|arg| (*arg).to_string()));
    transport.run(&argv)
}
