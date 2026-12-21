//! Saved designs: custom design documents kept by name on the TV so they stay in the template
//! list after another template is applied, and across launcher reinstalls.
//!
//! Storage (`Settings.Global`, readable and writable by the desktop over ADB and readable by the
//! launcher's on-TV picker): [`INDEX`] is a compact JSON array of entries
//! `{"id","name","savedAt","bytes"}` in save order. Each document uses the same chunked,
//! hash-verified store as `remotif_design`: `key(id).0`…`key(id).N` chunks, a `key(id).meta`
//! manifest, and a `key(id)` legacy mirror while the document fits 49 152 bytes. The desktop keeps
//! a copy of each saved design in its "Your designs" folder as `<id>.json`.
use serde_json::{Value, json};

pub const INDEX: &str = "remotif_saved_designs";
pub const PREFIX: &str = "remotif_saved_design_";
/// Settings.Global stays small enough to list in one read.
pub const MAX_SAVED: usize = 12;
pub const MAX_INDEX_BYTES: usize = 8192;

/// The settings key holding saved design `id`.
pub fn key(id: &str) -> String {
    format!("{PREFIX}{id}")
}

/// Lowercase letters, digits and dashes, starting with a letter or digit, at most 40 characters.
pub fn valid_id(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn valid_name(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty() && trimmed.chars().count() <= 60 && !trimmed.chars().any(char::is_control)
}

/// The index entries; an absent or unreadable index reads as empty.
pub fn parse_index(raw: Option<&str>) -> Vec<Value> {
    raw.and_then(|raw| serde_json::from_str::<Value>(raw).ok())
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| entry["id"].as_str().is_some_and(valid_id) && entry["name"].is_string())
        .collect()
}

/// The index with `id` replaced or appended (save) or removed (`entry` None).
pub fn with_entry(index: &[Value], id: &str, entry: Option<Value>) -> Result<Vec<Value>, String> {
    let mut next: Vec<Value> = index.iter().filter(|e| e["id"] != id).cloned().collect();
    if let Some(entry) = entry {
        let at = index.iter().position(|e| e["id"] == id).unwrap_or(next.len());
        next.insert(at.min(next.len()), entry);
    }
    if next.len() > MAX_SAVED {
        return Err(format!(
            "This TV already keeps {MAX_SAVED} saved designs. Delete one with delete_saved_design first."
        ));
    }
    Ok(next)
}

pub fn entry(id: &str, name: &str, saved_at: u64, bytes: usize) -> Value {
    json!({"id": id, "name": name.trim(), "savedAt": saved_at, "bytes": bytes})
}

/// What agents read about saved designs (read_design reference and tool results).
pub fn reference() -> Value {
    json!({
        "what": "Custom designs kept by name on this TV (Settings.Global remotif_saved_designs + chunked remotif_saved_design_<id> with a .meta manifest) and in the desktop's Your designs folder. They are listed with the built-ins in the TV's Templates picker and the desktop Designs page, and survive applying another template and reinstalling the launcher.",
        "tools": {
            "list_saved_designs": "read-only: every saved design on the TV and on this desktop",
            "save_design": "{id, name?, document?}: saves the TV's active design (or document) under id after the person's native Confirm save; the same id replaces it",
            "apply_saved_design": "{id}: validates the saved design and opens the native Confirm design review (as apply_design)",
            "delete_saved_design": "{id}: removes it from the TV and this desktop after the person's native Confirm delete",
        },
        "id": "lowercase letters, digits, dashes; at most 40",
        "max_saved": MAX_SAVED,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_replace_append_remove() {
        let index = parse_index(Some(r#"[{"id":"a","name":"A"},{"id":"bad id","name":"x"},{"id":"b","name":"B"}]"#));
        assert_eq!(index.len(), 2);
        let next = with_entry(&index, "a", Some(entry("a", "A2", 1, 10))).unwrap();
        assert_eq!(next[0]["name"], "A2");
        let next = with_entry(&next, "c", Some(entry("c", "C", 2, 10))).unwrap();
        assert_eq!(next.iter().map(|e| e["id"].as_str().unwrap()).collect::<Vec<_>>(), ["a", "b", "c"]);
        let next = with_entry(&next, "b", None).unwrap();
        assert_eq!(next.len(), 2);
        assert!(valid_id("meridian") && !valid_id("Meridian") && !valid_id("-x") && !valid_id(""));
        assert!(parse_index(Some("nope")).is_empty());
    }
}
