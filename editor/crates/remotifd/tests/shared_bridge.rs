use remotifd::{AppState, Config};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};

fn endpoint() -> String {
    if cfg!(windows) {
        format!(
            "remotif-bridge-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )
    } else {
        std::env::temp_dir()
            .join(format!(
                "remotif-bridge-{}-{}.sock",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ))
            .to_string_lossy()
            .into_owned()
    }
}

fn stop(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn wait_token(path: &Path, deadline: Instant, log: &Path) -> Value {
    loop {
        if let Ok(bytes) = std::fs::read(path)
            && let Ok(value) = serde_json::from_slice(&bytes)
        {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "token file {} was not published; broker log:\n{}",
            path.display(),
            std::fs::read_to_string(log).unwrap_or_default()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn scan(binary: &Path, home: &Path) -> Value {
    let output = Command::new(binary)
        .args([
            "scan",
            "--json",
            "--home",
            home.to_str().expect("home path is UTF-8"),
        ])
        .output()
        .expect("scan must run");
    assert!(
        output.status.success(),
        "scan failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("scan output must be JSON")
}

fn connection_for(snapshot: &Value, provider: &str) -> String {
    snapshot["connections"]
        .as_array()
        .and_then(|connections| {
            connections
                .iter()
                .find(|connection| connection["providerId"] == provider)
        })
        .and_then(|connection| connection["id"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| panic!("{provider} connection was not discovered: {snapshot}"))
}

fn state(root: &Path, name: &str) -> Arc<AppState> {
    let data = root.join(name);
    std::fs::create_dir_all(&data).unwrap();
    AppState::new(Config {
        bind: "127.0.0.1".parse().unwrap(),
        port: 0,
        token: format!("pair-{name}"),
        device: None,
        demo: true,
        web_dir: root.join("unused-web"),
        data_dir: data.clone(),
        recovery_dir: data,
        adb: None,
        scrcpy: None,
    })
}

fn bridge_call(
    state: &AppState,
    binary: &Path,
    token_file: &Path,
    allow_paid: bool,
    refresh: bool,
) -> Result<remotifd::motif::Models, remotifd::state::BridgeError> {
    // SAFETY: this is the only test in this integration test binary. It owns
    // the process environment for the duration of each blocking bridge call.
    unsafe {
        std::env::set_var("REMOTIF_LOCAL_AI_KIT", binary);
        std::env::set_var("REMOTIF_AI_BROKER_TOKEN_FILE", token_file);
    }
    state.motif_models_blocking(allow_paid, refresh)
}

/// A peer application's view, read directly through the kit's `connect` bridge.
fn peer_providers(binary: &Path, address: &str, token: &Value) -> Vec<String> {
    use remotif_kit::Kit;
    let mut peer = remotif_kit::ProcessRpc::spawn_broker(binary, address).unwrap();
    peer.call(
        "broker.authenticate",
        json!({"token": token["token"]}),
        Duration::from_secs(5),
    )
    .unwrap();
    peer.call(
        "runtime.handshake",
        json!({"protocolVersion":"1.0","clientName":"bridge-integration-peer"}),
        Duration::from_secs(5),
    )
    .unwrap();
    let snapshot = peer
        .call("snapshot.get", json!({}), Duration::from_secs(10))
        .unwrap();
    let mut providers: Vec<String> = snapshot["connections"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|connection| connection["providerId"].as_str().map(str::to_owned))
        .collect();
    providers.sort();
    providers.dedup();
    providers
}

fn provider_names(models: &remotifd::motif::Models) -> Vec<String> {
    models.catalog.providers.clone()
}

/// Opt-in cross-process bridge test. It needs a built local-ai-kit binary:
/// `REMOTIF_AI_KIT_TEST_BINARY=/abs/path/local-ai-kit cargo test -p remotifd --test shared_bridge`.
///
/// The broker and both bridge states are test-owned. No live provider account,
/// inference, TV, LAN listener, or desktop notification is used.
#[test]
fn shared_bridge_enforces_app_scope_revocation_and_recovers_after_broker_restart() {
    let Some(binary) = std::env::var_os("REMOTIF_AI_KIT_TEST_BINARY").map(PathBuf::from) else {
        eprintln!("skipped: set REMOTIF_AI_KIT_TEST_BINARY");
        return;
    };
    assert!(binary.is_file(), "test binary must exist");
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let home = root.join("home");
    std::fs::create_dir_all(home.join(".codex")).unwrap();
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    let snapshot = scan(&binary, &home);
    let codex = connection_for(&snapshot, "codex");
    let claude = connection_for(&snapshot, "claude_code");

    let address = endpoint();
    let grants = root.join("grants.json");
    let codex_token_file = root.join("bridge-codex-token.json");
    let claude_token_file = root.join("bridge-claude-token.json");
    let admin_token_file = root.join("bridge-admin-token.json");
    let broker_log = root.join("broker.log");
    std::fs::write(
        &grants,
        serde_json::to_vec_pretty(&json!({
            "schemaVersion": 1,
            "apps": [
                {
                    "id": "remotif",
                    "tokenFile": codex_token_file,
                    "allowPassiveDiscovery": true,
                    "connectionIds": [codex]
                },
                {
                    "id": "bridge-claude",
                    "tokenFile": claude_token_file,
                    "allowPassiveDiscovery": true,
                    "connectionIds": [claude]
                }
            ]
        }))
        .unwrap(),
    )
    .unwrap();

    let start_broker = || {
        let log = std::fs::File::create(&broker_log).unwrap();
        let child = Command::new(&binary)
            .args([
                "serve",
                "--ipc",
                &address,
                "--independent",
                "--grants-file",
                grants.to_str().unwrap(),
                "--admin-token-file",
                admin_token_file.to_str().unwrap(),
                "--allow-passive-discovery",
                "--idle-timeout",
                "120",
                "--home",
                home.to_str().unwrap(),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn()
            .expect("broker must start");
        let deadline = Instant::now() + Duration::from_secs(25);
        let codex_token = wait_token(&codex_token_file, deadline, &broker_log);
        let claude_token = wait_token(&claude_token_file, deadline, &broker_log);
        let admin_token = wait_token(&admin_token_file, deadline, &broker_log);
        (child, codex_token, claude_token, admin_token)
    };

    let (broker, _codex_token, claude_token, _admin_token) = start_broker();
    let codex_state = state(root, "bridge-codex-state");
    let claude_state = state(root, "bridge-claude-state");

    let first = bridge_call(&codex_state, &binary, &codex_token_file, false, true)
        .expect("the codex-scoped Remotif grant must load its allowed catalog");
    assert_eq!(provider_names(&first), vec!["codex"]);
    assert!(
        first
            .catalog
            .notices
            .iter()
            .any(|notice| notice.contains("Shared local-ai-kit runtime"))
    );

    // Remotif never adopts another application's descriptor.
    let foreign = bridge_call(&claude_state, &binary, &claude_token_file, false, true);
    assert!(
        foreign.is_err_and(|error| error.message.contains("belongs to another app")),
        "Remotif must refuse a peer application's descriptor"
    );
    // The peer still sees only its own scope through the same broker.
    assert_eq!(
        peer_providers(&binary, &address, &claude_token),
        vec!["claude_code"]
    );

    // Kill the broker without a graceful shutdown. The bridge must report an
    // explicit failure, not keep returning a stale pre-disconnect catalog.
    stop(broker);
    std::thread::sleep(Duration::from_millis(500));
    let disconnected = bridge_call(&codex_state, &binary, &codex_token_file, false, true);
    assert!(
        disconnected.is_err(),
        "a disconnected broker must not report a current catalog"
    );
    let stale = bridge_call(&codex_state, &binary, &codex_token_file, false, false);
    assert!(
        stale.is_err(),
        "a disconnected broker must not serve stale cache as current"
    );

    // Restart the same grants/broker shape. Fresh app credentials are minted;
    // the bridge must reconnect and recover on its next explicit refresh.
    let old_claude = claude_token["token"].as_str().unwrap().to_owned();
    for token_file in [&codex_token_file, &claude_token_file, &admin_token_file] {
        let _ = std::fs::remove_file(token_file);
    }
    let (restarted, _new_codex, new_claude, admin_token) = start_broker();
    assert_ne!(
        new_claude["token"].as_str().unwrap(),
        old_claude,
        "restart must mint a fresh app credential"
    );
    let recovered = bridge_call(&codex_state, &binary, &codex_token_file, false, true)
        .expect("the bridge must recover after the broker restarts");
    assert_eq!(provider_names(&recovered), vec!["codex"]);

    let mut admin = remotif_kit::ProcessRpc::spawn_broker(&binary, &address).unwrap();
    use remotif_kit::Kit;
    admin
        .call(
            "broker.authenticate",
            json!({"token": admin_token["token"]}),
            Duration::from_secs(5),
        )
        .unwrap();
    admin
        .call(
            "runtime.handshake",
            json!({"protocolVersion":"1.0","clientName":"bridge-integration-admin"}),
            Duration::from_secs(5),
        )
        .unwrap();
    let apps = admin
        .call("apps.list", json!({}), Duration::from_secs(5))
        .unwrap();
    let remotif_id = apps
        .as_array()
        .and_then(|apps| apps.iter().find(|app| app["app"] == "remotif"))
        .and_then(|app| app["id"].as_str())
        .expect("the Remotif app must be registered")
        .to_owned();
    let revoked = admin
        .call(
            "apps.revoke",
            json!({"targetClientId": remotif_id}),
            Duration::from_secs(10),
        )
        .unwrap();
    assert_eq!(revoked["grantsRevoked"], true);

    let after_revoke = bridge_call(&codex_state, &binary, &codex_token_file, false, true);
    assert!(
        after_revoke.is_err(),
        "a revoked app must not refresh or serve pre-revocation data"
    );
    let cached_after_revoke = bridge_call(&codex_state, &binary, &codex_token_file, false, false);
    assert!(
        cached_after_revoke.is_err(),
        "a revoked app must not receive its former cached catalog"
    );
    assert_eq!(
        peer_providers(&binary, &address, &new_claude),
        vec!["claude_code"],
        "revoking Remotif must not affect the peer application"
    );
    drop(admin);

    stop(restarted);
    unsafe {
        std::env::remove_var("REMOTIF_AI_BROKER_TOKEN_FILE");
        std::env::remove_var("REMOTIF_LOCAL_AI_KIT");
    }
}
