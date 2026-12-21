use serde_json::{Value, json};
use sha2::{Digest, Sha256};
pub const PROTOCOL: &str = "2025-06-18";
pub type Result<T> = std::result::Result<T, String>;
pub fn digest(value: &Value) -> String {
    format!("{:x}", Sha256::digest(value.to_string().as_bytes()))
}
pub fn key_id(key: &str) -> String {
    format!("{:x}", Sha256::digest(key.as_bytes()))
}
pub fn random_id() -> Result<String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|_| "Random source unavailable")?;
    Ok(b.iter().map(|b| format!("{b:02x}")).collect())
}
pub fn tools() -> Value {
    serde_json::from_str(include_str!("tools.json")).expect("checked tool schemas")
}
pub fn text(v: &Value) -> Result<&str> {
    v.as_str()
        .filter(|s| !s.is_empty() && s.len() <= 100)
        .ok_or("Invalid bounded identifier".into())
}
pub fn fields(v: &Value, names: &[&str]) -> Result<()> {
    let obj = v.as_object().ok_or("Expected object")?;
    if obj.len() != names.len() || names.iter().any(|n| !obj.contains_key(*n)) {
        return Err("Pass exactly documented fields".into());
    }
    Ok(())
}
pub fn guard(name: &str, args: &Value) -> Result<()> {
    let all = tools();
    let spec = all
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .ok_or("Tool outside remote scope")?;
    let required = spec["inputSchema"]["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect::<Vec<_>>();
    fields(args, &required)?;
    for k in ["operation_id", "proposal_id", "idempotency_key"] {
        if let Some(v) = args.get(k) {
            text(v)?;
        }
    }
    if let Some(v) = args.get("base_revision") {
        if v.as_u64().is_none() {
            return Err("Invalid revision".into());
        }
    }
    if let Some(v) = args.get("preview_hash") {
        let s = v.as_str().ok_or("Invalid preview hash")?;
        if s.len() != 64
            || !s
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("Invalid preview hash".into());
        }
    }
    if args.to_string().len() > 128 * 1024 {
        return Err("Arguments exceed bound".into());
    }
    Ok(())
}
pub fn patch(document: &Value, changes: &Value) -> Result<Value> {
    let edits = changes
        .as_array()
        .filter(|e| (1..=8).contains(&e.len()))
        .ok_or("Provide 1-8 exact replacements")?;
    let mut output = document.clone();
    let mut seen = std::collections::BTreeSet::new();
    for edit in edits {
        fields(edit, &["path", "expected", "value"])?;
        let path = edit["path"]
            .as_str()
            .filter(|p| p.starts_with('/') && p.len() <= 256)
            .ok_or("Invalid JSON pointer")?;
        if !seen.insert(path) {
            return Err("Duplicate patch path".into());
        }
        let parts = path[1..].split('/').collect::<Vec<_>>();
        if !["texts", "composition", "sections", "actions", "fallback"].contains(&parts[0])
            || parts.iter().any(|p| {
                [
                    "id",
                    "assetId",
                    "fallbackAssetId",
                    "package",
                    "uri",
                    "target",
                ]
                .contains(p)
            })
        {
            return Err("Field outside routine authoring scope".into());
        }
        let old = output.pointer_mut(path).ok_or("Existing field not found")?;
        let value = &edit["value"];
        if old != &edit["expected"] {
            return Err("Expected field value changed".into());
        }
        if !(old.is_string() && value.is_string()
            || old.is_boolean() && value.is_boolean()
            || old.is_number() && value.is_number())
            || value.to_string().len() > 4096
        {
            return Err("Replace same-type bounded scalar only".into());
        }
        *old = value.clone();
    }
    Ok(output)
}
pub fn initialize() -> Value {
    json!({"protocolVersion":PROTOCOL,"capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"remotif-native-remote","version":"0.1.0"},"instructions":"Pinned Sony only. Native Confirm required. Pending/timeout is never application proof. No T3 routine intermediary."})
}
