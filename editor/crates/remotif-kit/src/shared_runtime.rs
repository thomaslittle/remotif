//! Installs and keeps the per-user shared local-ai-kit service that Motif uses.
//!
//! Remotif has no separate installer, so the desktop does this on its first Motif
//! connection: it writes Remotif's metadata-only entry in the shared grants manifest (other
//! applications' entries are preserved untouched), installs a login-persistent user
//! service that runs the documented `serve --independent --grants-file` command, and
//! starts it. A broker that Remotif did not install is never stopped or replaced; when
//! Remotif's registration changed under such a broker, the caller is told to restart it.
//! Contract: local-ai-kit `docs/integration/fedora-local-runtime.md`.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The user service Remotif installs. A unit with this name that lacks
/// [`MANAGED_MARKER`] belongs to someone else and is left alone.
pub const SERVICE: &str = "local-ai-kit.service";
const MANAGED_MARKER: &str = "# Managed by Remotif";
/// Providers whose metadata and sessions the shared service may host. Each app's
/// grant still narrows what that app can run.
const METADATA_PROVIDERS: &[&str] = &["codex", "claude_code", "opencode"];
const EXECUTION_PROVIDERS: &[&str] = &["claude_code", "codex"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing needed changing and the service is reachable.
    Ready,
    /// Remotif installed, started or restarted its managed service.
    Started,
    /// A broker Remotif does not manage is running with an outdated Remotif grant.
    RestartNeeded,
    /// Not a platform where Remotif manages the service.
    Unsupported,
}

pub struct Layout {
    pub dir: PathBuf,
    pub grants: PathBuf,
    pub socket: PathBuf,
    pub token: PathBuf,
}

pub fn layout() -> Option<Layout> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
    let dir = state.join("local-ai-kit/fedora-shared");
    Some(Layout {
        grants: dir.join("grants.json"),
        socket: dir.join("broker.sock"),
        token: dir.join(format!("{}-token.json", crate::SHARED_APP_ID)),
        dir,
    })
}

/// Register a metadata-only app on first setup. Existing authorization is owner
/// state: never widen scopes, replace workspaces or enable writes during startup.
pub fn merge_remotif_grant(manifest: &mut Value, token: &Path, _workspace: &Path) -> bool {
    if !manifest["apps"].is_array() {
        *manifest = json!({"schemaVersion": 1, "apps": []});
    }
    let apps = manifest["apps"].as_array_mut().unwrap();
    let index = match apps.iter().position(|app| app["id"] == crate::SHARED_APP_ID) {
        Some(index) => index,
        None => {
            apps.push(json!({"id": crate::SHARED_APP_ID}));
            apps.len() - 1
        }
    };
    let before = apps[index].clone();
    let app = &mut apps[index];
    if app["tokenFile"].as_str().is_none() {
        app["tokenFile"] = json!(token);
    }
    if app.get("allowPassiveDiscovery").is_none() {
        app["allowPassiveDiscovery"] = json!(true);
    }
    if app.get("probeProviderIds").is_none() {
        app["probeProviderIds"] = json!(METADATA_PROVIDERS);
    }
    *app != before
}

/// The documented independent broker command for `helper` and `layout`.
pub fn service_unit(helper: &Path, layout: &Layout) -> String {
    let dir = &layout.dir;
    let mut exec = format!(
        "{} serve --ipc {} --independent --grants-file {} --allow-passive-discovery",
        quote(helper),
        quote(&layout.socket),
        quote(&layout.grants)
    );
    for provider in METADATA_PROVIDERS {
        exec.push_str(&format!(" --allow-metadata {provider}"));
    }
    for provider in EXECUTION_PROVIDERS {
        exec.push_str(&format!(" --allow-execution {provider}"));
    }
    exec.push_str(&format!(" --workspace {}", quote(&dir.join("workspaces/host-unused"))));
    format!(
        "{MANAGED_MARKER}: shared local-ai-kit service for Motif and other local apps.\n\
         [Unit]\nDescription=local-ai-kit shared service\n\n\
         [Service]\nEnvironment={}\nExecStart={exec}\nRestart=on-failure\nRestartSec=3\n\n\
         [Install]\nWantedBy=default.target\n",
        quote_env("LOCAL_AI_KIT_STATE_DIR", &dir.join("cache"))
    )
}

/// The helper executable named by a managed unit's `ExecStart=` line.
fn installed_helper(unit: &str) -> Option<PathBuf> {
    let exec = unit
        .lines()
        .find_map(|line| line.strip_prefix("ExecStart="))?;
    let path = if let Some(rest) = exec.strip_prefix('"') {
        let mut path = String::new();
        let mut chars = rest.chars();
        loop {
            match chars.next()? {
                '\\' => path.push(chars.next()?),
                '"' => break,
                other => path.push(other),
            }
        }
        path
    } else {
        exec.split(' ').next()?.to_string()
    };
    let path = PathBuf::from(path);
    path.is_absolute().then_some(path)
}

fn quote(path: &Path) -> String {
    let text = path.to_string_lossy();
    if text.contains([' ', '"', '\\', '\'']) {
        format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        text.into_owned()
    }
}

fn quote_env(key: &str, path: &Path) -> String {
    format!("\"{key}={}\"", path.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\""))
}

/// Install/refresh Remotif's grant and the managed service, then make sure it runs.
pub fn ensure(helper: &Path, workspace: &Path) -> Result<Outcome, String> {
    let Some(layout) = layout() else {
        return Ok(Outcome::Unsupported);
    };
    let workspace = workspace
        .canonicalize()
        .map_err(|_| "The Motif workspace is unavailable.".to_string())?;
    // A helper reached through ~/.local/bin is a symlink to the versioned
    // install; the service keeps that stable path so kit updates apply.
    create_private_dir(&layout.dir)?;
    create_private_dir(&layout.dir.join("cache"))?;
    create_private_dir(&layout.dir.join("workspaces/host-unused"))?;
    let mut manifest = if layout.grants.exists() {
        read_owner_only(&layout.grants)?
    } else {
        json!({"schemaVersion": 1, "apps": []})
    };
    let grant_changed = merge_remotif_grant(&mut manifest, &layout.token, &workspace);
    if grant_changed {
        write_owner_only(
            &layout.grants,
            serde_json::to_string_pretty(&manifest).unwrap().as_bytes(),
        )?;
    }
    let unit_path = user_unit_dir()?.join(SERVICE);
    let existing = std::fs::read_to_string(&unit_path).ok();
    let foreign_unit = existing.as_deref().is_some_and(|text| !text.starts_with(MANAGED_MARKER));
    let reachable = socket_reachable(&layout.socket);
    let managed_active = systemctl(&["is-active", "--quiet", SERVICE]).is_ok() && !foreign_unit;
    if reachable && !managed_active {
        // Someone else's broker (a manual launch or another installer) owns the socket.
        return Ok(if grant_changed { Outcome::RestartNeeded } else { Outcome::Ready });
    }
    if foreign_unit {
        return Ok(if reachable { Outcome::Ready } else { Outcome::RestartNeeded });
    }
    // The service keeps the helper it was installed with. A bundled helper beside a
    // dev build or a newer app must not silently repoint (and restart) the broker
    // that other apps share; re-pointing it is the owner's decision.
    let service_helper = existing
        .as_deref()
        .and_then(installed_helper)
        .filter(|installed| installed.is_file())
        .unwrap_or_else(|| helper.to_path_buf());
    let unit = service_unit(&service_helper, &layout);
    let unit_changed = existing.as_deref() != Some(unit.as_str());
    if unit_changed {
        std::fs::create_dir_all(unit_path.parent().unwrap())
            .map_err(|_| "Could not create the user service folder.".to_string())?;
        std::fs::write(&unit_path, &unit)
            .map_err(|_| "Could not install the local-ai-kit user service.".to_string())?;
        systemctl(&["daemon-reload"])?;
    }
    systemctl(&["enable", SERVICE])?;
    if managed_active && !grant_changed && !unit_changed && reachable {
        return Ok(Outcome::Ready);
    }
    // A restart re-reads the manifest and republishes app descriptors; connected
    // apps reconnect through their normal descriptor-rotation handling.
    systemctl(&[if managed_active { "restart" } else { "start" }, SERVICE])?;
    wait_until_ready(&layout);
    Ok(Outcome::Started)
}

fn wait_until_ready(layout: &Layout) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while std::time::Instant::now() < deadline {
        if layout.token.exists() && socket_reachable(&layout.socket) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

fn socket_reachable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::net::UnixStream::connect(path).is_ok()
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

fn user_unit_dir() -> Result<PathBuf, String> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|config| config.join("systemd/user"))
        .ok_or_else(|| "No home folder for the user service.".to_string())
}

fn systemctl(args: &[&str]) -> Result<(), String> {
    let status = std::process::Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|_| "systemd user services are unavailable.".to_string())?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("systemctl --user {} failed.", args.join(" ")))
}

fn create_private_dir(path: &Path) -> Result<(), String> {
    std::fs::create_dir_all(path).map_err(|_| "Could not create the shared AI folder.".to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

fn read_owner_only(path: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|_| "The shared grants manifest is unreadable.".to_string())?;
    if bytes.len() > 64 * 1024 {
        return Err("The shared grants manifest is too large.".into());
    }
    serde_json::from_slice(&bytes).map_err(|_| "The shared grants manifest is malformed.".to_string())
}

/// Atomic owner-only replace: the broker never reads a half-written manifest.
fn write_owner_only(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let temp = path.with_extension("json.remotif-tmp");
    {
        use std::io::Write;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&temp)
            .map_err(|_| "Could not write the shared grants manifest.".to_string())?;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|_| "Could not write the shared grants manifest.".to_string())?;
    }
    std::fs::rename(&temp, path).map_err(|_| "Could not replace the shared grants manifest.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_preserves_existing_authorization_and_other_apps() {
        let mut manifest = json!({"schemaVersion":1,"apps":[
            {"id":"crntly","tokenFile":"/s/crntly.json","execution":{"connectionIds":["c1"],"allowWrites":false}},
            {"id":"remotif","tokenFile":"/s/remotif.json","probeProviderIds":["claude_code"],
             "execution":{"connectionIds":["c1"],"workspaces":{"default":"/old"},"allowWrites":false}}
        ]});
        let crntly = manifest["apps"][0].clone();
        assert!(merge_remotif_grant(&mut manifest, Path::new("/s/x.json"), Path::new("/w")));
        assert_eq!(manifest["apps"][0], crntly);
        let app = &manifest["apps"][1];
        assert_eq!(app["tokenFile"], "/s/remotif.json");
        assert_eq!(app["probeProviderIds"], json!(["claude_code"]));
        let e = &app["execution"];
        assert_eq!(e["connectionIds"], json!(["c1"]));
        assert!(e.get("providerIds").is_none());
        assert_eq!(e["workspaces"]["default"], "/old");
        assert_eq!((e["allowWrites"].clone(), e["allowNativePolicy"].clone(), e["reviewNative"].clone(), e["allowPaid"].clone()),
            (json!(false), Value::Null, Value::Null, Value::Null));
        assert!(!merge_remotif_grant(&mut manifest, Path::new("/s/x.json"), Path::new("/w")));
    }

    #[test]
    fn new_setup_requires_explicit_execution_authorization() {
        let mut manifest = json!({});
        assert!(merge_remotif_grant(&mut manifest, Path::new("/s/remotif.json"), Path::new("/w")));
        let app = &manifest["apps"][0];
        assert_eq!(manifest["schemaVersion"], 1);
        assert_eq!(app["tokenFile"], "/s/remotif.json");
        assert!(app.get("execution").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn the_unit_runs_the_documented_independent_command() {
        let layout = Layout {
            dir: "/s".into(),
            grants: "/s/grants.json".into(),
            socket: "/s/broker.sock".into(),
            token: "/s/remotif-token.json".into(),
        };
        let unit = service_unit(Path::new("/home/u/.local/bin/local-ai-kit"), &layout);
        assert!(unit.starts_with(MANAGED_MARKER));
        assert!(unit.contains("ExecStart=/home/u/.local/bin/local-ai-kit serve --ipc /s/broker.sock --independent --grants-file /s/grants.json --allow-passive-discovery"));
        assert!(unit.contains("--allow-execution claude_code --allow-execution codex --workspace /s/workspaces/host-unused"));
        assert!(unit.contains("Environment=\"LOCAL_AI_KIT_STATE_DIR=/s/cache\""));
        assert!(unit.contains("WantedBy=default.target"));
    }

    #[cfg(unix)]
    #[test]
    fn an_installed_unit_keeps_its_helper() {
        let layout = Layout {
            dir: "/s".into(),
            grants: "/s/grants.json".into(),
            socket: "/s/broker.sock".into(),
            token: "/s/remotif-token.json".into(),
        };
        for helper in [
            "/home/u/.local/bin/local-ai-kit",
            "/home/u/My Apps/local-ai-kit",
            "/o\\dd/\"q\"/local-ai-kit",
        ] {
            let unit = service_unit(Path::new(helper), &layout);
            assert_eq!(installed_helper(&unit), Some(PathBuf::from(helper)));
        }
        assert_eq!(
            installed_helper("[Service]\nExecStart=relative serve\n"),
            None
        );
        assert_eq!(installed_helper("[Service]\n"), None);
    }
}
