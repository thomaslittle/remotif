use remotif_kit::{Discovery, Kit};
use serde_json::{Value, json};
use std::time::Duration;

struct Mock {
    snapshot: Value,
}

impl Kit for Mock {
    fn call(&mut self, method: &str, _params: Value, _timeout: Duration) -> Result<Value, String> {
        match method {
            "discovery.refresh" => Ok(json!({"accepted":true})),
            "snapshot.get" => Ok(self.snapshot.clone()),
            "connections.probe" => Ok(json!({"status":"ok"})),
            "health.get" => Ok(json!({"issues":[]})),
            "selection.resolve" => {
                let models = self.snapshot["models"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                Ok(Value::Array(
                    models
                        .iter()
                        .map(|model| {
                            json!({
                                "selection": {
                                    "routeId": model["routeId"],
                                    "modelId": model["id"],
                                    "revision": model["revision"],
                                    "options": {},
                                },
                                "connectionId": self.snapshot["connections"][0]["id"],
                                "eligible": true,
                                "reasons": [],
                            })
                        })
                        .collect(),
                ))
            }
            other => Err(format!("unexpected method {other}")),
        }
    }
}

fn snapshot(route_provider: &str, billing: Value, source_kind: Option<&str>) -> Value {
    let mut billing = billing;
    if let Some(kind) = source_kind {
        billing["source"]["kind"] = json!(kind);
    }
    json!({
        "protocolVersion": "1.0",
        "mode": "live",
        "connections": [{
            "id": "connection",
            "providerId": "opencode",
            "displayName": "OpenCode",
            "auth": {"state":"known","value":"authenticated"},
            "plan": {"state":"unknown","reason":"PLAN_NOT_REPORTED"},
            "status": "ok"
        }],
        "accounts": [],
        "routes": [{
            "id": "route",
            "connectionId": "connection",
            "providerId": route_provider,
            "displayName": "OpenCode / Go",
            "billing": billing,
            "capabilities": [],
            "catalogRevision": "r1"
        }],
        "models": [{
            "id": "model",
            "routeId": "route",
            "nativeId": "go-model",
            "name": "Go model",
            "revision": "m1",
            "isDefault": false,
            "capabilities": [],
            "options": [],
            "contextWindow": {"state":"unknown","reason":"NOT_REPORTED"}
        }],
        "quotaPools": []
    })
}

fn discover(snapshot: Value) -> remotif_kit::Catalog {
    let mut kit = Mock { snapshot };
    let mut discovery = Discovery::new(true, true);
    discovery.discover(&mut kit, false).unwrap()
}

#[test]
fn opencode_go_subscription_is_neither_declared_nor_treated_as_metered() {
    let catalog = discover(snapshot(
        "opencode-go",
        json!({
            "state":"known",
            "value":"subscription",
            "source":{"kind":"derived","adapterId":"opencode","adapterVersion":"test"},
            "verification":"inferred"
        }),
        None,
    ));
    assert_eq!(catalog.models.len(), 1);
    let model = &catalog.models[0];
    assert!(model.eligible, "Go subscription model must be selectable");
    assert!(!model.declared, "Go inference is not a billing declaration");
    assert!(!model.paid, "Go subscription is not a metered API route");
    assert!(
        catalog
            .notices
            .iter()
            .all(|notice| !notice.contains("declared")),
        "the redundant declaration notice must be gone: {:?}",
        catalog.notices
    );
}

#[test]
fn genuinely_metered_routes_keep_their_safeguard() {
    let catalog = discover(snapshot(
        "opencode",
        json!({
            "state":"known",
            "value":"api_metered",
            "source":{"kind":"official_protocol","adapterId":"opencode","adapterVersion":"test"},
            "verification":"reported"
        }),
        None,
    ));
    assert!(catalog.models[0].paid);
    assert!(!catalog.models[0].declared);
}

#[test]
fn a_user_declared_subscription_stays_a_subscription() {
    let catalog = discover(snapshot(
        "grok",
        json!({
            "state":"known",
            "value":"subscription",
            "source":{"kind":"user_supplied","adapterId":"grok","adapterVersion":"test"},
            "verification":"reported"
        }),
        None,
    ));
    let model = &catalog.models[0];
    assert!(model.declared);
    assert!(
        !model.paid,
        "a declared subscription must not gain a redundant per-send metered consent"
    );
}
