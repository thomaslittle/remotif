//! Allowlisted usage projection; no identity, credentials or raw provider responses leave Kit.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const MAX_AGE_SECONDS: i64 = 600;

/// The broker's exact Go pool id: `stable_id("pool", [connection, "opencode-go"])`.
/// Kept local so a broker that misattributes the pool's route list still exposes only the
/// genuine Go pool; a plain opencode/Zen pool has a different id and is never accepted.
fn go_pool_id(connection: &str) -> String {
    let mut hash = Sha256::new();
    for part in ["pool", connection, "opencode-go"] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    let mut id = String::from("pool_");
    for byte in hash.finalize() {
        use std::fmt::Write;
        let _ = write!(id, "{byte:02x}");
    }
    id
}

fn timestamp(value: &Value) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(value.as_str()?)
        .ok()
        .map(|time| time.timestamp())
}
fn unavailable() -> Value {
    json!({"state":"unavailable"})
}

fn connection<'a>(snapshot: &'a Value, provider: &str) -> Option<&'a Value> {
    snapshot["connections"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["providerId"] == provider)
}

/// Expose only a validated provider-reported plan label. Usage, price, account identity or a
/// local declaration never becomes a tier; any unknown, derived or unofficial observation does.
fn plan(connection: &Value, now: i64) -> Value {
    let observation = &connection["plan"];
    let label = observation["value"]["label"]
        .as_str()
        .map(str::trim)
        .filter(|label| {
            !label.is_empty()
                && label.chars().count() <= 40
                && !label.chars().any(char::is_control)
        });
    let observed = timestamp(&observation["observedAt"]);
    let official = matches!(
        observation["source"]["kind"].as_str(),
        Some("official_protocol" | "official_api")
    );
    let provider_reported = matches!(
        observation["verification"].as_str(),
        Some("reported" | "observed")
    );
    let (Some(label), Some(observed)) = (label, observed) else {
        return unavailable();
    };
    if observation["state"] != "known"
        || !official
        || !provider_reported
        || observed > now + 60
    {
        return unavailable();
    }
    let expires = timestamp(&observation["expiresAt"]);
    let stale = observation["freshness"] != "fresh"
        || now - observed > MAX_AGE_SECONDS
        || expires.is_some_and(|t| t <= now);
    json!({"state":"known","label":label,"source":observation["source"]["kind"],
        "observedAt":observed,"freshness":if stale {"stale"} else {"fresh"}})
}

fn pools<'a>(snapshot: &'a Value, connection: Option<&str>) -> Vec<&'a Value> {
    snapshot["quotaPools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|pool| {
            connection.is_some_and(|id| {
                pool["connectionIds"]
                    .as_array()
                    .is_some_and(|ids| ids.iter().any(|v| v == id))
            })
        })
        .collect()
}

/// Project one reported allowance window. Percentages come only from a reported fraction with
/// official evidence; nothing is derived from token counts and missing data stays unavailable.
fn allowance(window: &Value, now: i64) -> Option<Value> {
    let reading = &window["reading"];
    let fraction = reading["value"]["usedFraction"]
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0)?;
    let observed = timestamp(&reading["observedAt"])?;
    let official = matches!(
        reading["source"]["kind"].as_str(),
        Some("official_protocol" | "official_api")
    );
    if reading["state"] != "known" || !official || observed > now + 60 {
        return None;
    }
    let used = fraction * 100.0;
    let reset = timestamp(&window["resetsAt"]);
    let expires = timestamp(&reading["expiresAt"]);
    let stale = reading["freshness"] != "fresh"
        || now - observed > MAX_AGE_SECONDS
        || reset.is_some_and(|t| t <= now)
        || expires.is_some_and(|t| t <= now);
    Some(json!({"state":if stale {"stale"} else {"fresh"},"usedPercent":used,"remainingPercent":100.0-used,
        "observedAt":observed,"resetsAt":reset,"expiresAt":expires,"source":reading["source"]["kind"]}))
}

/// OpenCode Go reports its allowance pools under three named windows. Matching uses those labels
/// (weekly may also carry the seven-day duration); durations are never guessed for the others.
fn go_window<'a>(windows: &[&'a Value], key: &str) -> Option<&'a Value> {
    windows.iter().copied().find(|window| {
        let label = window["label"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match key {
            "rolling" => matches!(label.as_str(), "rolling" | "roll"),
            "weekly" => label == "weekly" || window["durationSeconds"] == 604800,
            "monthly" => label == "monthly",
            _ => false,
        }
    })
}

/// Select the first discovered connection for each provider, without combining accounts or pools.
/// Every output field is constructed here; raw names, errors, IDs and evidence references are dropped.
pub fn project(snapshot: &Value, now: i64) -> Value {
    let mut out = json!({"schemaVersion":1,"fetchedAt":now,"maxAgeSeconds":MAX_AGE_SECONDS});
    for provider in ["codex", "claude_code"] {
        let primary = connection(snapshot, provider);
        let connection = primary.and_then(|c| c["id"].as_str());
        let pools = pools(snapshot, connection);
        let mut entry = json!({"selection":"primary_connection","poolCount":pools.len(),"session":unavailable(),"weekly":unavailable()});
        // One primary allowance pool, never sum quotas or silently mix accounts/pools.
        if let Some(pool) = pools.first() {
            for (key, duration) in [("session", 18000), ("weekly", 604800)] {
                if let Some(window) = pool["windows"].as_array().into_iter().flatten().find(|w| {
                    let id = w["id"].as_str().unwrap_or_default();
                    let label = w["label"].as_str().unwrap_or_default();
                    w["durationSeconds"] == duration
                        || (provider == "claude_code"
                            && w["durationSeconds"].is_null()
                            && if key == "session" {
                                // OriginLM labels these "5-hour session" and keeps the
                                // stable id `five_hour`.
                                matches!(id, "five_hour" | "session")
                                    || matches!(label, "five_hour" | "session" | "5-hour session")
                            } else {
                                matches!(id, "seven_day" | "weekly_all")
                                    || matches!(
                                        label,
                                        "seven_day" | "weekly_all" | "7-day" | "weekly"
                                    )
                            })
                }) {
                    if let Some(value) = allowance(window, now) {
                        entry[key] = value;
                    }
                }
            }
        }
        entry["plan"] = primary.map(|c| plan(c, now)).unwrap_or_else(unavailable);
        if let Some(value) = generation(primary, pools.first().copied()) {
            entry["generation"] = json!(value);
        }
        out[provider] = entry;
    }
    // OpenCode Go is a separate route (`opencode-go`) on the same connection as the plain
    // `opencode` Console/Zen provider. Only that exact route may contribute a Go allowance pool.
    let go_connection = connection(snapshot, "opencode");
    let go_connection_id = go_connection.and_then(|c| c["id"].as_str());
    let go_pool_id = go_connection_id.map(go_pool_id);
    let go_routes: Vec<&str> = snapshot["routes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|route| {
            route["providerId"] == "opencode-go"
                && go_connection_id.is_some_and(|id| route["connectionId"] == id)
        })
        .filter_map(|route| route["id"].as_str())
        .collect();
    let go_pools: Vec<&Value> = pools(snapshot, go_connection_id)
        .into_iter()
        .filter(|pool| {
            let exact_route = pool["routeIds"].as_array().is_some_and(|ids| {
                ids.iter()
                    .any(|id| go_routes.iter().any(|route| id.as_str() == Some(route)))
            });
            // Compatibility for brokers that put the Go pool on the root opencode route:
            // the deterministic pool id is derived from opencode-go, not from a label or quota.
            exact_route || go_pool_id.as_deref() == pool["id"].as_str()
        })
        .collect();
    let mut entry = json!({"selection":"primary_connection","poolCount":go_pools.len(),"rolling":unavailable(),"weekly":unavailable(),"monthly":unavailable()});
    if let Some(pool) = go_pools.first() {
        let windows: Vec<&Value> = pool["windows"].as_array().into_iter().flatten().collect();
        for key in ["rolling", "weekly", "monthly"] {
            let Some(window) = go_window(&windows, key) else {
                continue;
            };
            // Go allowance is reported as a percentage of a plan; a token reading is not a quota.
            if window["reading"]["value"]["unit"] != "percent" {
                continue;
            }
            if let Some(value) = allowance(window, now) {
                entry[key] = value;
            }
        }
    }
    // A Go tier needs the exact Go route on this connection; the plain Console/Zen plan is not Go.
    entry["plan"] = if go_routes.is_empty() {
        unavailable()
    } else {
        go_connection
            .map(|c| plan(c, now))
            .unwrap_or_else(unavailable)
    };
    if let Some(value) = generation(go_connection, go_pools.first().copied()) {
        entry["generation"] = json!(value);
    }
    out["opencode_go"] = entry;
    out
}

/// Opaque account/pool continuity for alert adapters: hashes the existing connection and pool ids,
/// never emits either. Missing ids mean "unknown", which the TV treats as a fresh baseline.
fn generation(connection: Option<&Value>, pool: Option<&Value>) -> Option<String> {
    let connection = connection?.get("id")?.as_str()?;
    let pool = pool?.get("id")?.as_str()?;
    let mut hasher = Sha256::new();
    hasher.update(connection.as_bytes());
    hasher.update([0]);
    hasher.update(pool.as_bytes());
    Some(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Read only through the already-authorized shared Remotif broker. No installer, grant changes,
/// standalone scanner, credential-store reader or inference route is invoked.
fn snapshot() -> Result<Value, String> {
    use crate::Kit;
    // Read-only: no execution grant is made, so no provider turn can start.
    let data = crate::data_dir();
    let mut client = crate::connect_client(&data, &data, "Remotif usage widget")?;
    // Usage is derived from provider metadata, so refresh and probe before
    // reading. A cold OriginLM runtime reports every pool as unavailable.
    client.discovery.discover(&mut client.rpc, false)?;
    let mut snapshot = client.rpc.call("snapshot.get", json!({}), crate::CALL)?;
    snapshot["quotaPools"] = client.rpc.call("usage.read", json!({}), crate::CALL)?;
    Ok(snapshot)
}
pub fn read() -> Result<Value, String> {
    let snapshot = snapshot()?;
    let now = now();
    Ok(project(&snapshot, now))
}
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Value {
        json!({"connections":[{"id":"secret-connection","providerId":"codex"}],"quotaPools":[{
            "id":"secret-pool","connectionIds":["secret-connection"],"accountId":"private-account","token":"do-not-copy",
            "windows":[{"durationSeconds":18000,"resetsAt":"2026-10-28T15:00:00Z","reading":{
                "state":"known","freshness":"fresh","verification":"reported","observedAt":"2026-10-28T12:00:00Z",
                "source":{"kind":"official_protocol","reference":"private-debug"},"value":{"usedFraction":0.23,"unit":"percent","used":"23","limit":"100"}}}]}]})
    }
    #[test]
    #[ignore = "requires existing authenticated Remotif broker; sanitized metadata only"]
    fn live_usage_metadata() {
        let snapshot = super::snapshot().expect("Existing Remotif usage access unavailable");
        for provider in ["codex", "claude_code", "opencode"] {
            let id = snapshot["connections"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["providerId"] == provider)
                .and_then(|c| c["id"].as_str());
            let routes: Vec<&str> = snapshot["routes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|route| id.is_some_and(|id| route["connectionId"] == id))
                .filter_map(|route| route["providerId"].as_str())
                .collect();
            println!("{}", json!({"provider":provider,"routes":routes}));
            let plan = snapshot["connections"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|c| c["providerId"] == provider)
                .map(|c| &c["plan"]);
            println!("{}", json!({"provider":provider,"planState":plan.map(|p|&p["state"]),"planLabel":plan.map(|p|&p["value"]["label"]),"planSource":plan.map(|p|&p["source"]["kind"]),"planVerification":plan.map(|p|&p["verification"]),"planObservedAt":plan.map(|p|&p["observedAt"]),"planFreshness":plan.map(|p|&p["freshness"]),"planReason":plan.map(|p|&p["reason"])}));
            for pool in snapshot["quotaPools"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|p| {
                    id.is_some_and(|id| {
                        p["connectionIds"]
                            .as_array()
                            .is_some_and(|ids| ids.iter().any(|v| v == id))
                    })
                })
            {
                let route_providers: Vec<&str> = pool["routeIds"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|route_id| {
                        snapshot["routes"]
                            .as_array()?
                            .iter()
                            .find(|route| route["id"] == *route_id)
                            .and_then(|route| route["providerId"].as_str())
                    })
                    .collect();
                for w in pool["windows"].as_array().into_iter().flatten() {
                    println!(
                        "{}",
                        json!({"provider":provider,"routeProviders":route_providers,"label":w["label"],"duration":w["durationSeconds"],"state":w["reading"]["state"],"source":w["reading"]["source"]["kind"],"unit":w["reading"]["value"]["unit"],"usedFraction":w["reading"]["value"]["usedFraction"],"observedAt":w["reading"]["observedAt"],"resetsAt":w["resetsAt"],"freshness":w["reading"]["freshness"]})
                    );
                }
            }
        }
        println!("{}", project(&snapshot, super::now()));
    }
    #[test]
    fn claude_native_named_buckets_work_without_inventing_unknown_durations() {
        let mut s = fixture();
        s["connections"][0]["providerId"] = json!("claude_code");
        s["quotaPools"][0]["windows"][0]["durationSeconds"] = Value::Null;
        for (label, key) in [
            ("five_hour", "session"),
            ("seven_day", "weekly"),
            ("session", "session"),
            ("weekly_all", "weekly"),
        ] {
            s["quotaPools"][0]["windows"][0]["label"] = json!(label);
            assert_eq!(
                project(&s, 1793188800)["claude_code"][key]["usedPercent"],
                23.0
            );
        }
        s["quotaPools"][0]["windows"][0]["label"] = json!("iguana_necktie");
        assert_eq!(
            project(&s, 1793188800)["claude_code"]["session"]["state"],
            "unavailable"
        );
        assert_eq!(
            project(&s, 1793188800)["claude_code"]["weekly"]["state"],
            "unavailable"
        );
    }
    #[test]
    fn usage_keeps_allowance_semantics_and_only_safe_fields() {
        let result = project(&fixture(), 1793188800);
        let window = &result["codex"]["session"];
        assert_eq!(window["usedPercent"], 23.0);
        assert_eq!(window["remainingPercent"], 77.0);
        assert_eq!(window["resetsAt"], 1793199600i64);
        assert_eq!(window["observedAt"], 1793188800i64);
        assert_eq!(window["state"], "fresh");
        assert_eq!(result["codex"]["weekly"]["state"], "unavailable");
        assert_eq!(result["claude_code"]["session"]["state"], "unavailable");
        let text = result.to_string();
        for secret in [
            "secret-connection",
            "secret-pool",
            "private-account",
            "do-not-copy",
            "private-debug",
        ] {
            assert!(!text.contains(secret));
        }
    }
    #[test]
    fn usage_projection_carries_an_opaque_account_pool_generation() {
        let result = project(&fixture(), 1793188800);
        let generation = result["codex"]["generation"]
            .as_str()
            .expect("known connection and pool");
        assert_eq!(generation.len(), 64);
        assert!(generation.bytes().all(|byte| byte.is_ascii_hexdigit()));

        let mut other_pool = fixture();
        other_pool["quotaPools"][0]["id"] = json!("another-pool");
        assert_ne!(
            generation,
            project(&other_pool, 1793188800)["codex"]["generation"]
                .as_str()
                .unwrap()
        );

        let mut no_pool_id = fixture();
        no_pool_id["quotaPools"][0]
            .as_object_mut()
            .unwrap()
            .remove("id");
        assert!(project(&no_pool_id, 1793188800)["codex"]["generation"].is_null());
    }
    #[test]
    fn usage_never_turns_missing_token_counts_into_quota() {
        let mut s = fixture();
        s["quotaPools"][0]["windows"][0]["reading"]["value"] =
            json!({"unit":"tokens","used":"600"});
        assert_eq!(
            project(&s, 1793188800)["codex"]["session"]["state"],
            "unavailable"
        );
        s["quotaPools"][0]["windows"][0]["reading"]["value"]["usedFraction"] = json!(0.25);
        s["quotaPools"][0]["windows"][0]["reading"]["source"]["kind"] = json!("synthetic");
        assert_eq!(
            project(&s, 1793188800)["codex"]["session"]["state"],
            "unavailable"
        );
    }
    #[test]
    fn old_missing_and_reset_observations_are_stale_or_unavailable() {
        let mut s = fixture();
        assert_eq!(
            project(&s, 1793189800)["codex"]["session"]["state"],
            "stale"
        );
        s["quotaPools"][0]["windows"][0]["reading"]["observedAt"] = json!("bad");
        assert_eq!(
            project(&s, 1793188800)["codex"]["session"]["state"],
            "unavailable"
        );
        s["quotaPools"][0]["windows"][0]["reading"]["observedAt"] = json!("2026-10-28T12:00:00Z");
        s["quotaPools"][0]["windows"][0]["resetsAt"] = json!("2026-10-28T11:59:00Z");
        assert_eq!(
            project(&s, 1793188800)["codex"]["session"]["state"],
            "stale"
        );
    }

    fn go_reading(fraction: f64) -> Value {
        json!({"state":"known","freshness":"fresh","verification":"observed","observedAt":"2026-10-28T12:00:00Z",
            "source":{"kind":"official_api","reference":"private-debug"},
            "value":{"usedFraction":fraction,"unit":"percent","used":"x","limit":"100"}})
    }
    fn go_window(label: &str, duration: Option<i64>, fraction: f64) -> Value {
        json!({"id":"private-window","label":label,"durationSeconds":duration,"resetsAt":"2026-10-28T15:00:00Z","reading":go_reading(fraction)})
    }
    fn go_fixture() -> Value {
        json!({
            "connections":[{"id":"secret-connection","providerId":"opencode"}],
            "routes":[
                {"id":"route-go","connectionId":"secret-connection","providerId":"opencode-go"},
                {"id":"route-zen","connectionId":"secret-connection","providerId":"opencode"}
            ],
            "quotaPools":[{
                "id":"private-pool","connectionIds":["secret-connection"],"routeIds":["route-go"],"accountId":"private-account",
                "windows":[go_window("Rolling", None, 0.42), go_window("Weekly", Some(604800), 0.6), go_window("Monthly", None, 0.8)]
            }]
        })
    }
    #[test]
    fn opencode_go_windows_project_from_the_exact_official_route() {
        let result = project(&go_fixture(), 1793188800);
        let go = &result["opencode_go"];
        assert_eq!(go["selection"], "primary_connection");
        assert_eq!(go["poolCount"], 1);
        for (key, used) in [("rolling", 42.0), ("weekly", 60.0), ("monthly", 80.0)] {
            assert_eq!(go[key]["state"], "fresh");
            assert_eq!(go[key]["usedPercent"], used);
            assert_eq!(go[key]["remainingPercent"], 100.0 - used);
            assert_eq!(go[key]["observedAt"], 1793188800i64);
            assert_eq!(go[key]["resetsAt"], 1793199600i64);
            assert_eq!(go[key]["source"], "official_api");
        }
        assert_eq!(result["codex"]["session"]["state"], "unavailable");
        assert_eq!(result["claude_code"]["session"]["state"], "unavailable");
        let text = result.to_string();
        for secret in [
            "secret-connection",
            "private-account",
            "private-pool",
            "private-window",
            "route-go",
            "do-not-copy",
            "private-debug",
        ] {
            assert!(!text.contains(secret));
        }
    }
    #[test]
    fn plain_opencode_and_lookalike_routes_are_never_go() {
        let mut s = go_fixture();
        s["quotaPools"][0]["routeIds"] = json!(["route-zen"]);
        assert_eq!(project(&s, 1793188800)["opencode_go"]["poolCount"], 0);
        for key in ["rolling", "weekly", "monthly"] {
            assert_eq!(
                project(&s, 1793188800)["opencode_go"][key]["state"],
                "unavailable"
            );
        }
        s["routes"][0]["providerId"] = json!("opencode-go-extra");
        s["quotaPools"][0]["routeIds"] = json!(["route-go"]);
        assert_eq!(project(&s, 1793188800)["opencode_go"]["poolCount"], 0);
        // Only the first discovered opencode connection is considered.
        let mut s = go_fixture();
        s["connections"] = json!([
            {"id":"other-opencode","providerId":"opencode"},
            {"id":"secret-connection","providerId":"opencode"}
        ]);
        s["routes"][0]["connectionId"] = json!("secret-connection");
        s["quotaPools"][0]["connectionIds"] = json!(["secret-connection"]);
        assert_eq!(project(&s, 1793188800)["opencode_go"]["poolCount"], 0);
    }
    #[test]
    fn go_pool_id_matches_the_broker_stable_id_layout() {
        // Independently computed from stable_id("pool", ["secret-connection", "opencode-go"]).
        assert_eq!(
            go_pool_id("secret-connection"),
            "pool_5e93b9b7ba7a6aceef19a9194e657a04cfa7843591a465b32515c0438ac0bd31"
        );
    }
    #[test]
    fn broker_root_route_attribution_still_finds_the_exact_go_pool() {
        // Installed brokers have attributed the Go pool to the root opencode route. The exact
        // deterministic pool id is still Go-specific, unlike a label or quota-size guess.
        let mut s = go_fixture();
        s["quotaPools"][0]["id"] = json!(go_pool_id("secret-connection"));
        s["quotaPools"][0]["routeIds"] = json!(["route-zen"]);
        let go = &project(&s, 1793188800)["opencode_go"];
        assert_eq!(go["poolCount"], 1);
        assert_eq!(go["rolling"]["usedPercent"], 42.0);
        assert_eq!(go["weekly"]["usedPercent"], 60.0);
        assert_eq!(go["monthly"]["usedPercent"], 80.0);
        // A plain opencode pool with any other id remains unavailable.
        s["quotaPools"][0]["id"] = json!("private-pool");
        assert_eq!(project(&s, 1793188800)["opencode_go"]["poolCount"], 0);
    }
    #[test]
    fn missing_go_window_stays_unavailable() {
        let mut s = go_fixture();
        s["quotaPools"][0]["windows"] = json!([go_window("Rolling", None, 0.42)]);
        let go = &project(&s, 1793188800)["opencode_go"];
        assert_eq!(go["rolling"]["usedPercent"], 42.0);
        assert_eq!(go["weekly"]["state"], "unavailable");
        assert_eq!(go["monthly"]["state"], "unavailable");
        // Labels are matched case-insensitively; weekly also matches the seven-day duration.
        let mut s = go_fixture();
        s["quotaPools"][0]["windows"] = json!([
            go_window("ROLLING", None, 0.1),
            {"label":"plan","durationSeconds":604800,"reading":go_reading(0.2)},
            go_window("Monthly", None, 0.3)
        ]);
        let go = &project(&s, 1793188800)["opencode_go"];
        assert_eq!(go["rolling"]["usedPercent"], 10.0);
        assert_eq!(go["weekly"]["usedPercent"], 20.0);
        assert_eq!(go["monthly"]["usedPercent"], 30.0);
    }
    #[test]
    fn go_token_readings_are_not_quota() {
        let mut s = go_fixture();
        s["quotaPools"][0]["windows"][0]["reading"]["value"] =
            json!({"unit":"tokens","used":"600","usedFraction":0.42});
        assert_eq!(
            project(&s, 1793188800)["opencode_go"]["rolling"]["state"],
            "unavailable"
        );
    }
    #[test]
    fn go_readings_are_stale_when_old_reset_expired_or_unofficial() {
        let mut s = go_fixture();
        assert_eq!(
            project(&s, 1793189401)["opencode_go"]["rolling"]["state"],
            "stale"
        );
        s["quotaPools"][0]["windows"][0]["resetsAt"] = json!("2026-10-28T11:59:00Z");
        assert_eq!(
            project(&s, 1793188800)["opencode_go"]["rolling"]["state"],
            "stale"
        );
        let mut s = go_fixture();
        s["quotaPools"][0]["windows"][0]["reading"]["freshness"] = json!("stale");
        assert_eq!(
            project(&s, 1793188800)["opencode_go"]["rolling"]["state"],
            "stale"
        );
        let mut s = go_fixture();
        s["quotaPools"][0]["windows"][0]["reading"]["expiresAt"] = json!("2026-10-28T11:59:00Z");
        assert_eq!(
            project(&s, 1793188800)["opencode_go"]["rolling"]["state"],
            "stale"
        );
        let mut s = go_fixture();
        s["quotaPools"][0]["windows"][0]["reading"]["source"]["kind"] = json!("synthetic");
        assert_eq!(
            project(&s, 1793188800)["opencode_go"]["rolling"]["state"],
            "unavailable"
        );
        let mut s = go_fixture();
        s["quotaPools"][0]["windows"][0]["reading"]["observedAt"] = json!("2026-10-28T12:02:00Z");
        assert_eq!(
            project(&s, 1793188800)["opencode_go"]["rolling"]["state"],
            "unavailable"
        );
    }

    fn plan_observation(label: &str) -> Value {
        json!({"state":"known","value":{"nativeId":"private-plan-id","label":label},
            "source":{"kind":"official_protocol","reference":"private-debug"},
            "observedAt":"2026-10-28T12:00:00Z","freshness":"fresh","verification":"reported"})
    }
    #[test]
    fn official_plan_labels_project_without_changing_allowances() {
        let mut s = fixture();
        s["connections"][0]["plan"] = plan_observation("Pro");
        let before = project(&fixture(), 1793188800);
        let result = project(&s, 1793188800);
        assert_eq!(result["codex"]["plan"]["state"], "known");
        assert_eq!(result["codex"]["plan"]["label"], "Pro");
        assert_eq!(result["codex"]["plan"]["source"], "official_protocol");
        assert_eq!(result["codex"]["plan"]["observedAt"], 1793188800i64);
        assert_eq!(result["codex"]["plan"]["freshness"], "fresh");
        assert_eq!(result["codex"]["session"], before["codex"]["session"]);
        assert_eq!(result["codex"]["weekly"], before["codex"]["weekly"]);
        let text = result.to_string();
        for secret in ["private-plan-id", "private-debug", "secret-connection"] {
            assert!(!text.contains(secret));
        }
    }
    #[test]
    fn missing_unknown_invalid_and_unofficial_plans_are_unavailable() {
        let mut s = fixture();
        assert_eq!(project(&s, 1793188800)["codex"]["plan"]["state"], "unavailable");
        s["connections"][0]["plan"] = json!({"state":"unknown","reason":"PLAN_NOT_REPORTED"});
        assert_eq!(project(&s, 1793188800)["codex"]["plan"]["state"], "unavailable");
        for label in [json!(""), json!("   "), json!("bad\u{7}label"), json!("x".repeat(41))] {
            s["connections"][0]["plan"] = plan_observation("");
            s["connections"][0]["plan"]["value"]["label"] = label;
            assert_eq!(
                project(&s, 1793188800)["codex"]["plan"]["state"],
                "unavailable"
            );
        }
        for kind in ["user_supplied", "derived", "synthetic", "local_config"] {
            s["connections"][0]["plan"] = plan_observation("Pro");
            s["connections"][0]["plan"]["source"]["kind"] = json!(kind);
            assert_eq!(
                project(&s, 1793188800)["codex"]["plan"]["state"],
                "unavailable"
            );
        }
        s["connections"][0]["plan"] = plan_observation("Pro");
        s["connections"][0]["plan"]["verification"] = json!("inferred");
        assert_eq!(
            project(&s, 1793188800)["codex"]["plan"]["state"],
            "unavailable"
        );
    }
    #[test]
    fn plan_freshness_is_stale_only_after_official_sane_observation() {
        let mut s = fixture();
        s["connections"][0]["plan"] = plan_observation("Max");
        let plan = &project(&s, 1793189401)["codex"]["plan"];
        assert_eq!(plan["state"], "known");
        assert_eq!(plan["label"], "Max");
        assert_eq!(plan["freshness"], "stale");
        s["connections"][0]["plan"]["freshness"] = json!("stale");
        assert_eq!(
            project(&s, 1793188800)["codex"]["plan"]["freshness"],
            "stale"
        );
        s["connections"][0]["plan"]["freshness"] = json!("fresh");
        s["connections"][0]["plan"]["expiresAt"] = json!("2026-10-28T11:59:00Z");
        assert_eq!(
            project(&s, 1793188800)["codex"]["plan"]["freshness"],
            "stale"
        );
        s["connections"][0]["plan"]["observedAt"] = json!("2026-10-28T12:02:00Z");
        assert_eq!(
            project(&s, 1793188800)["codex"]["plan"]["state"],
            "unavailable"
        );
    }
    #[test]
    fn opencode_go_plan_requires_the_exact_go_route() {
        let mut s = go_fixture();
        s["connections"][0]["plan"] = plan_observation("Go");
        s["connections"][0]["plan"]["source"]["kind"] = json!("official_api");
        let plan = &project(&s, 1793188800)["opencode_go"]["plan"];
        assert_eq!(plan["state"], "known");
        assert_eq!(plan["label"], "Go");
        assert_eq!(plan["source"], "official_api");
        // A plain opencode/Zen connection has no Go route: its tier must not become the Go plan.
        s["routes"][0]["providerId"] = json!("opencode");
        assert_eq!(
            project(&s, 1793188800)["opencode_go"]["plan"]["state"],
            "unavailable"
        );
        s["routes"][0]["providerId"] = json!("opencode-go-extra");
        assert_eq!(
            project(&s, 1793188800)["opencode_go"]["plan"]["state"],
            "unavailable"
        );
        // A Go route on a later opencode connection is not the first connection's plan.
        let mut s = go_fixture();
        s["connections"] = json!([
            {"id":"other-opencode","providerId":"opencode","plan":plan_observation("Zen")},
            {"id":"secret-connection","providerId":"opencode","plan":plan_observation("Go")}
        ]);
        assert_eq!(
            project(&s, 1793188800)["opencode_go"]["plan"]["state"],
            "unavailable"
        );
    }
}
