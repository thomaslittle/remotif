//! Launcher design documents on a TV (`Settings.Global remotif_design`, Remotif Home 5+).
//! Contract: docs/designs.md. Every write keeps an exact, device-bound backup of the previous
//! `remotif_design` value (or its absence) and `secure screensaver_components`.
//!
//! The desktop Designer's own Apply/Return buttons and the phone's explicit confirmation are
//! the person's native confirmation and call [`preview`] then [`execute`]. This module does
//! ADB I/O: call it off a UI/async thread.
//!
//! `remotif_home` (the v4 live layout) is never read for writing or changed here.
//!
//! Long values: a design is stored as generation-scoped hex chunks under
//! `remotif_design.<generation>.<n>` plus a final `remotif_design.meta` manifest (version,
//! generation, chunk count, byte length and SHA-256). A legacy single `remotif_design` value is
//! still written while the document fits 49 152 bytes, and is read when no valid manifest exists.
//! Every chunk is written through a pushed file, so each on-device `settings put` argument stays
//! small; the whole design is never one shell argument. The manifest is written last, the assembled
//! document is re-read and hash-verified, and the previous/abandoned generations are deleted.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tvadb::Transport;

use crate::settings;
use crate::Tv;

pub const SETTING: &str = tvadb::design::SETTING;
pub const MANIFEST_KEY: &str = tvadb::design::MANIFEST_KEY;
pub const PENDING_KEY: &str = tvadb::design::PENDING_KEY;
pub const LEGACY_MAX_JSON_BYTES: usize = tvadb::design::LEGACY_MAX_JSON_BYTES;
pub const CHUNK_HEX_CHARS: usize = tvadb::design::CHUNK_HEX_CHARS;
pub const CHUNK_BYTES: usize = tvadb::design::CHUNK_BYTES;
pub const MIN_LAUNCHER_VERSION: u64 = tvadb::design::MIN_LAUNCHER_VERSION;
/// `recovery_path(root, device, RECOVERY_KIND)` holds the exact design backup.
pub const RECOVERY_KIND: &str = "design-home";
pub const DREAM_NAMESPACE: &str = "secure";
pub const DREAM_KEY: &str = "screensaver_components";
pub const REMOTE_FILE: &str = "/data/local/tmp/remotif-design.hex";
pub const STORE_VERSION: u32 = 1;

/// Built-in designs, in gallery order: (id, document JSON).
pub const BUILT_IN: [(&str, &str); 21] = [
    (
        "remotif-signature",
        include_str!("../../../../schema/designs/remotif-signature.json"),
    ),
    (
        "almanac",
        include_str!("../../../../schema/designs/almanac.json"),
    ),
    (
        "night-drive",
        include_str!("../../../../schema/designs/night-drive.json"),
    ),
    (
        "window-seat",
        include_str!("../../../../schema/designs/window-seat.json"),
    ),
    (
        "northern",
        include_str!("../../../../schema/designs/northern.json"),
    ),
    (
        "hyperlane",
        include_str!("../../../../schema/designs/hyperlane.json"),
    ),
    (
        "midnight-run",
        include_str!("../../../../schema/designs/midnight-run.json"),
    ),
    (
        "mercury",
        include_str!("../../../../schema/designs/mercury.json"),
    ),
    (
        "orrery",
        include_str!("../../../../schema/designs/orrery.json"),
    ),
    (
        "overview",
        include_str!("../../../../schema/designs/overview.json"),
    ),
    (
        "helios",
        include_str!("../../../../schema/designs/helios.json"),
    ),
    (
        "shakedown",
        include_str!("../../../../schema/designs/shakedown.json"),
    ),
    (
        "canvas-lab",
        include_str!("../../../../schema/designs/canvas-lab.json"),
    ),
    (
        "broadsheet",
        include_str!("../../../../schema/designs/broadsheet.json"),
    ),
    (
        "departures",
        include_str!("../../../../schema/designs/departures.json"),
    ),
    (
        "bauhaus",
        include_str!("../../../../schema/designs/bauhaus.json"),
    ),
    ("ma", include_str!("../../../../schema/designs/ma.json")),
    (
        "terminal",
        include_str!("../../../../schema/designs/terminal.json"),
    ),
    (
        "sunroom",
        include_str!("../../../../schema/designs/sunroom.json"),
    ),
    (
        "marquee",
        include_str!("../../../../schema/designs/marquee.json"),
    ),
    (
        "neon-glass",
        include_str!("../../../../schema/designs/neon-glass.json"),
    ),
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Status {
    /// Installed Remotif Home versionCode, or None when it is not installed.
    pub launcher_version: Option<u64>,
    /// `launcher_version >= MIN_LAUNCHER_VERSION`.
    pub supported: bool,
    /// `meta` of the active design document, or None for the classic (v4) Home.
    pub active: Option<Value>,
    /// The full active document, when one is set and valid.
    pub document: Option<Value>,
    /// An exact backup exists that [`undo`](crate::design) can restore for this physical TV.
    pub can_undo: bool,
}

impl Status {
    /// Discovery object reported by `read_home`, `read_setup` and `read_design`.
    pub fn discovery(&self) -> Value {
        json!({
            "supported": self.supported,
            "installed": self.launcher_version.is_some(),
            "launcher_version": self.launcher_version.unwrap_or(0),
            "min_launcher_version": MIN_LAUNCHER_VERSION,
            "sound_widget_actions": self.launcher_version.is_some_and(|v|v>=tvadb::sounds::MIN_SCOPED_VERSION),
            "sound_widget_min_launcher_version": tvadb::sounds::MIN_SCOPED_VERSION,
            "canvas_artwork": self.launcher_version.is_some_and(|v|v>=tvadb::design::LUNAR_ARTWORK_VERSION),
            "canvas_artwork_min_launcher_version": tvadb::design::LUNAR_ARTWORK_VERSION,
            "nasa_hourly_moon": self.launcher_version.is_some_and(|v|v>=tvadb::design::NASA_HOURLY_VERSION),
            "nasa_hourly_moon_min_launcher_version": tvadb::design::NASA_HOURLY_VERSION,
            "weather_radar": self.launcher_version.is_some_and(|v|v>=tvadb::design::RADAR_VERSION),
            "weather_radar_min_launcher_version": tvadb::design::RADAR_VERSION,
            "active": self.active,
            "built_in": tvadb::design::BUILT_IN,
            "undo_available": self.can_undo,
        })
    }
}

/// Validated design ready to be written: compact JSON and its hex encoding.
#[derive(Clone, Debug, PartialEq)]
pub struct Encoded {
    pub json: String,
    pub hex: String,
}

/// The exact settings representation of one design: chunks, manifest and optional legacy mirror.
#[derive(Clone, Debug, PartialEq)]
pub struct Stored {
    pub generation: String,
    pub meta: String,
    pub chunks: Vec<String>,
    pub legacy: Option<String>,
}

/// A generation that should be deleted after the active manifest no longer depends on it.
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
struct Previous {
    /// `None` for chunks written before generations were introduced.
    #[serde(default)]
    generation: Option<String>,
    chunks: usize,
    /// `generation` or `numbered` (the pre-generation layout).
    layout: String,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
struct Manifest {
    version: u32,
    /// `None` only for manifests written before generations were introduced.
    #[serde(default)]
    generation: Option<String>,
    chunks: usize,
    bytes: usize,
    sha256: String,
    #[serde(default)]
    previous: Option<Previous>,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
struct Pending {
    generation: String,
    chunks: usize,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = Vec::new();
    bytes.try_reserve(text.len() / 2).ok()?;
    for i in (0..text.len()).step_by(2) {
        bytes.push(u8::from_str_radix(&text[i..i + 2], 16).ok()?);
    }
    Some(bytes)
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Split a compact document into settings values. The manifest is computed from the exact bytes.
/// There is no total-document cap; only each chunk's write argument is bounded.
pub fn stored(json: &str, generation: &str) -> Result<Stored, String> {
    stored_with(json, generation, None)
}

fn stored_with(
    json: &str,
    generation: &str,
    previous: Option<Previous>,
) -> Result<Stored, String> {
    let bytes = json.as_bytes();
    let chunks: Vec<String> = bytes.chunks(CHUNK_BYTES).map(hex).collect();
    let manifest = Manifest {
        version: STORE_VERSION,
        generation: Some(generation.to_owned()),
        chunks: chunks.len(),
        bytes: bytes.len(),
        sha256: sha256_hex(bytes),
        previous,
    };
    let meta = serde_json::to_string(&manifest).map_err(|e| e.to_string())?;
    let legacy = (bytes.len() <= LEGACY_MAX_JSON_BYTES).then(|| hex(bytes));
    Ok(Stored {
        generation: generation.to_owned(),
        meta,
        chunks,
        legacy,
    })
}

fn manifest(text: &str) -> Result<Manifest, String> {
    let value: Manifest = serde_json::from_str(text).map_err(|_| {
        "The TV's chunked design manifest is invalid. Nothing was changed.".to_string()
    })?;
    if value.version != STORE_VERSION {
        return Err(format!(
            "The TV's chunked design manifest uses unsupported version {}. Nothing was changed.",
            value.version
        ));
    }
    if value.chunks != value.bytes.div_ceil(CHUNK_BYTES) {
        return Err(
            "The TV's chunked design manifest does not match its byte length. Nothing was changed."
                .into(),
        );
    }
    if let Some(generation) = &value.generation
        && (generation.is_empty()
            || generation.len() > 96
            || !generation
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
    {
        return Err("The TV's chunked design generation is invalid. Nothing was changed.".into());
    }
    if value.sha256.len() != 64
        || !value
            .sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("The TV's chunked design manifest has an invalid hash. Nothing was changed.".into());
    }
    if let Some(previous) = &value.previous {
        if !matches!(previous.layout.as_str(), "generation" | "numbered") {
            return Err("The TV's previous design generation is invalid. Nothing was changed.".into());
        }
        if let Some(generation) = &previous.generation
            && (generation.is_empty()
                || generation.len() > 96
                || !generation
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
        {
            return Err(
                "The TV's previous design generation is invalid. Nothing was changed.".into(),
            );
        }
    }
    Ok(value)
}

/// Reassemble and hash-verify a document from its manifest and chunks. Any missing, malformed or
/// mismatched chunk is an explicit error; the result is never a prefix of the document. Memory is
/// reserved fallibly, so an actual allocation failure is reported instead of aborting.
pub fn assemble(meta: &str, chunks: &[String]) -> Result<String, String> {
    let manifest = manifest(meta)?;
    if chunks.len() != manifest.chunks {
        return Err(format!(
            "The TV's chunked design is incomplete: {} of {} chunks are present. Nothing was changed.",
            chunks.len(),
            manifest.chunks
        ));
    }
    let mut bytes = Vec::new();
    for (index, chunk) in chunks.iter().enumerate() {
        if chunk.len() > CHUNK_HEX_CHARS {
            return Err(format!(
                "The TV's chunked design chunk {index} is oversized. Nothing was changed."
            ));
        }
        let Some(part) = unhex(chunk) else {
            return Err(format!(
                "The TV's chunked design chunk {index} is malformed. Nothing was changed."
            ));
        };
        bytes
            .try_reserve(part.len())
            .map_err(|_| "Not enough memory to read the TV's design. Nothing was changed.".to_string())?;
        bytes.extend(part);
    }
    if bytes.len() != manifest.bytes {
        return Err(format!(
            "The TV's chunked design is {} bytes, not the {} in its manifest. Nothing was changed.",
            bytes.len(),
            manifest.bytes
        ));
    }
    if sha256_hex(&bytes) != manifest.sha256 {
        return Err(
            "The TV's chunked design failed its SHA-256 check. Nothing was changed.".into(),
        );
    }
    let json = String::from_utf8(bytes)
        .map_err(|_| "The TV's chunked design is not UTF-8. Nothing was changed.".to_string())?;
    validate(&json)?;
    Ok(json)
}

fn validate(json: &str) -> Result<(), String> {
    let document = tvcore::doc::load_document(json)
        .map_err(|e| format!("The design is not a valid theme document: {e}"))?;
    if document.schema_version != 1 {
        return Err("Design documents must use schemaVersion 1.".into());
    }
    if document.surface("home").is_none() {
        return Err("A design document needs a surfaces.home object.".into());
    }
    Ok(())
}

/// The JSON of a built-in design.
pub fn built_in(id: &str) -> Option<&'static str> {
    BUILT_IN
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, json)| *json)
}

/// Validate (tvcore loader, schemaVersion 1) and encode a document for transport.
pub fn encode(document_json: &str) -> Result<Encoded, String> {
    validate(document_json)?;
    let value: Value = serde_json::from_str(document_json).map_err(|e| e.to_string())?;
    let json = tvadb::design::check(&value)?;
    let hex = hex(json.as_bytes());
    Ok(Encoded { json, hex })
}

/// Decode a legacy `remotif_design` hex value back to JSON; None for an absent/empty/invalid value.
pub fn decode(hex: &str) -> Option<String> {
    if hex.is_empty() {
        return None;
    }
    let bytes = unhex(hex)?;
    let json = String::from_utf8(bytes).ok()?;
    encode(&json).ok().map(|_| json)
}

/// Meta of a document, `{}` when it has none (a design is still active).
fn meta_of(document: &Value) -> Value {
    match &document["meta"] {
        Value::Object(meta) => Value::Object(meta.clone()),
        _ => json!({}),
    }
}

/// Pure status from already-read TV facts. `value` is the raw `remotif_design` setting.
pub fn describe(installed: bool, version: u64, value: Option<String>, can_undo: bool) -> Status {
    let document = value
        .as_deref()
        .and_then(decode)
        .and_then(|json| serde_json::from_str::<Value>(&json).ok());
    Status {
        launcher_version: installed.then_some(version),
        supported: installed && version >= MIN_LAUNCHER_VERSION,
        active: document.as_ref().map(meta_of),
        document,
        can_undo,
    }
}

/// Built-in catalog with each design's meta, in gallery order.
pub fn catalog() -> Value {
    Value::Array(
        BUILT_IN
            .iter()
            .map(|(id, text)| {
                let document: Value = serde_json::from_str(text).unwrap_or_default();
                json!({"id": id, "meta": meta_of(&document)})
            })
            .collect(),
    )
}

/// Gallery entries with the palette and type information a phone needs to draw an honest
/// miniature (a composition of the document's own tokens, never a fake screenshot).
pub fn gallery() -> Value {
    Value::Array(
        BUILT_IN
            .iter()
            .map(|(id, text)| {
                let document: Value = serde_json::from_str(text).unwrap_or_default();
                json!({
                    "id": id,
                    "meta": meta_of(&document),
                    "visual": visual(&document),
                })
            })
            .collect(),
    )
}

fn token(document: &Value, name: &str) -> Option<String> {
    document["theme"]["colors"][name]
        .as_str()
        .or_else(|| {
            document["sources"]
                .as_array()?
                .first()?["colors"]
                .as_array()?
                .first()?
                .as_str()
        })
        .map(str::to_owned)
}

fn visual(document: &Value) -> Value {
    let fonts = document["theme"]["fonts"]
        .as_object()
        .map(|fonts| {
            let mut families = fonts
                .values()
                .filter_map(|font| font["family"].as_str())
                .collect::<Vec<_>>();
            families.dedup();
            families.into_iter().take(3).map(str::to_owned).collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let widgets = document["surfaces"]["home"]["widgets"]
        .as_array()
        .map(|widgets| {
            let mut types = widgets
                .iter()
                .filter_map(|widget| widget["type"].as_str())
                .map(str::to_owned)
                .collect::<Vec<_>>();
            types.sort();
            types.dedup();
            types
        })
        .unwrap_or_default();
    let background = document["surfaces"]["home"]["background"]["color"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| token(document, "bg"))
        .or_else(|| token(document, "background"))
        .or_else(|| {
            document["sources"]
                .as_array()
                .and_then(|sources| sources.first())
                .and_then(|source| source["colors"].as_array())
                .and_then(|colors| colors.first())
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "#12100E".into());
    json!({
        "background": background,
        "text": token(document, "text").unwrap_or_else(|| "#FFFFFFFF".into()),
        "muted": token(document, "muted").unwrap_or_else(|| "#FFFFFF8C".into()),
        "accent": token(document, "accent").unwrap_or_else(|| "#FFB86BFF".into()),
        "fonts": fonts,
        "widgets": widgets,
        "screensaver": document["surfaces"]["screensaver"].is_object(),
        "ambient": document["theme"]["motion"]["ambient"]["type"],
        "entrance": document["theme"]["motion"]["entrance"]["type"],
    })
}

/// Compact description of what a design shows, for reviews and MCP results.
pub fn summary(document: &Value) -> Value {
    let mut surfaces = serde_json::Map::new();
    if let Some(all) = document["surfaces"].as_object() {
        for (name, surface) in all {
            let widgets = surface["widgets"].as_array().cloned().unwrap_or_default();
            let mut types = widgets
                .iter()
                .filter_map(|w| w["type"].as_str().map(str::to_owned))
                .collect::<Vec<_>>();
            types.sort();
            types.dedup();
            surfaces.insert(
                name.clone(),
                json!({"widgets": widgets.len(), "types": types}),
            );
        }
    }
    let mut fonts = document["theme"]["fonts"]
        .as_object()
        .map(|fonts| {
            fonts
                .values()
                .filter_map(|f| f["family"].as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    fonts.sort();
    fonts.dedup();
    let motion = &document["theme"]["motion"];
    let sources = document["sources"]
        .as_array()
        .map(|s| {
            s.iter()
                .filter_map(|s| s["type"].as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    // The launcher renders `shader` in GL; other renderers show `surfaces.*.background`.
    let shader = &document["shader"];
    let shader = if shader.is_object() {
        let glitch = &shader["glitch"];
        json!({
            "name": shader["name"].as_str().unwrap_or("blob"),
            "source_chars": shader["source"].as_str().map(str::len),
            "video": shader["video"],
            "params": shader["params"].as_array().map(Vec::len),
            "size": shader["size"],
            "loop_seconds": shader["loopSeconds"],
            "adaptive": shader["adaptive"],
            "glitch": if glitch.is_object() {
                json!({
                    "enabled": glitch["enabled"].as_bool().unwrap_or(shader["name"] == "glitch"),
                    "intensity": glitch["intensity"],
                    "intervalMs": glitch["intervalMs"],
                    "burstMs": glitch["burstMs"],
                })
            } else {
                Value::Null
            },
            "renderer": "Android launcher GLES; other renderers show the declared background",
        })
    } else {
        Value::Null
    };
    json!({
        "meta": meta_of(document),
        "json_bytes": serde_json::to_string(document).map(|s| s.len()).unwrap_or(0),
        "visual": visual(document),
        "surfaces": surfaces,
        "local_ai_usage": tvadb::ai_usage::enabled(document),
        "fonts": fonts,
        "motion": {
            "entrance": motion["entrance"]["type"],
            "focus": motion["focus"]["type"],
            "ambient": motion["ambient"]["type"],
        },
        "sources": sources,
        "shader": shader,
        "warnings": tvadb::design::lint(document),
    })
}

// ---- TV access -------------------------------------------------------------------------

impl<T: Transport> Tv<T> {
    /// Canonical lowercase hex of the active document (chunked or legacy), or None for the classic
    /// Home. A corrupt or incomplete chunked store is an explicit error, never a partial document.
    pub fn design_value(&mut self) -> Result<Option<String>, String> {
        self.chunked_value(SETTING)
    }

    /// Canonical lowercase hex of a chunked or legacy design setting (the active design or a
    /// saved design). A corrupt or incomplete chunked store is an explicit error.
    pub fn chunked_value(&mut self, base: &str) -> Result<Option<String>, String> {
        let meta_key = format!("{base}.meta");
        if let Some(meta) = self.get_setting("global", &meta_key, 8192)? {
            let manifest = manifest(&meta)?;
            let json = self.read_generation(base, &manifest)?;
            return Ok(Some(hex(json.as_bytes())));
        }
        // No manifest: return the legacy value exactly, even when it is not a valid document so an
        // apply can replace it and Undo can restore it.
        self.get_setting("global", base, usize::MAX)
    }

    /// Raw JSON of a chunked or legacy setting, or None when absent or not a valid document. A
    /// corrupt or incomplete chunked store is an explicit error.
    pub fn read_chunked(&mut self, base: &str) -> Result<Option<String>, String> {
        let meta_key = format!("{base}.meta");
        if let Some(meta) = self.get_setting("global", &meta_key, 8192)? {
            let manifest = manifest(&meta)?;
            return self.read_generation(base, &manifest).map(Some);
        }
        // No manifest: the legacy single value is the only live representation. Stray chunks from
        // an interrupted write are ignored, never assembled.
        let legacy = self.get_setting("global", base, usize::MAX)?;
        Ok(legacy.as_deref().and_then(decode))
    }

    fn read_generation(&mut self, base: &str, manifest: &Manifest) -> Result<String, String> {
        let mut chunks = Vec::new();
        for index in 0..manifest.chunks {
            let key = match &manifest.generation {
                Some(generation) => format!("{base}.{generation}.{index}"),
                None => format!("{base}.{index}"),
            };
            let chunk = self
                .get_setting("global", &key, CHUNK_HEX_CHARS + 64)?
                .ok_or_else(|| {
                    format!(
                        "The TV's chunked design is incomplete: chunk {index} is missing. Nothing was changed."
                    )
                })?;
            chunks.push(chunk);
        }
        assemble(&serde_json::to_string(manifest).map_err(|e| e.to_string())?, &chunks)
    }

    pub fn current(&mut self) -> Result<Settings, String> {
        Ok(Settings {
            design: self.design_value()?,
            dream: self.read_setting(DREAM_NAMESPACE, DREAM_KEY, 32768)?,
        })
    }

    /// Write a design through generation-scoped chunked settings, then read it back and hash-verify.
    pub fn write_design(&mut self, value: &Option<String>) -> Result<(), String> {
        self.write_chunked(SETTING, value)
    }

    /// Write one chunk value through a pushed file and `settings put`, without reading it back.
    /// Each on-device argument is at most one chunk, never the whole document.
    fn write_long_value(&mut self, key: &str, value: &str) -> Result<(), String> {
        std::fs::create_dir_all(&self.scratch).map_err(|_| {
            "Could not prepare the design upload. Nothing was changed."
        })?;
        let local = self.scratch.join(format!("design-{}.hex", crate::id()));
        std::fs::write(&local, value.as_bytes()).map_err(|_| {
            "Could not prepare the design upload. Nothing was changed."
        })?;
        let local_text = local.to_string_lossy().into_owned();
        let pushed = self.adb(&["push", &local_text, REMOTE_FILE]);
        let _ = std::fs::remove_file(&local);
        pushed?;
        let substituted = format!("\"$(cat {REMOTE_FILE})\"");
        let put = self.adb(&["shell", "settings", "put", "global", key, &substituted]);
        let _ = self.adb(&["shell", "rm", "-f", REMOTE_FILE]);
        put?;
        Ok(())
    }

    fn delete_setting(&mut self, key: &str) -> Result<(), String> {
        self.adb(&["shell", "settings", "delete", "global", key])?;
        Ok(())
    }

    fn delete_previous(&mut self, base: &str, previous: &Previous) -> Result<(), String> {
        match (previous.layout.as_str(), previous.generation.as_deref()) {
            ("generation", Some(generation)) => {
                for index in 0..previous.chunks {
                    self.delete_setting(&format!("{base}.{generation}.{index}"))?;
                }
            }
            ("numbered", _) => {
                for index in 0..previous.chunks {
                    self.delete_setting(&format!("{base}.{index}"))?;
                }
            }
            _ => {
                return Err(
                    "The TV's previous design generation is invalid. Nothing was changed.".into(),
                );
            }
        }
        Ok(())
    }

    fn parse_pending(&mut self, base: &str) -> Result<Option<Pending>, String> {
        let key = format!("{base}.pending");
        self.get_setting("global", &key, 8192)?
            .map(|text| {
                serde_json::from_str::<Pending>(&text).map_err(|_| {
                    "The TV's pending design generation is invalid. Nothing was changed.".to_string()
                })
            })
            .transpose()
    }

    /// Write a design store atomically:
    /// 1. delete any abandoned pending generation and any retired previous generation;
    /// 2. write a pending marker, then the new generation's chunks;
    /// 3. re-read and hash-verify the new generation **before** the manifest is published;
    /// 4. update the legacy mirror, publish the manifest last;
    /// 5. delete the previous generation and the pending marker, then verify the active document.
    pub fn write_chunked(&mut self, base: &str, value: &Option<String>) -> Result<(), String> {
        let meta_key = format!("{base}.meta");
        let pending_key = format!("{base}.pending");
        let old = self
            .get_setting("global", &meta_key, 8192)?
            .as_deref()
            .and_then(|text| manifest(text).ok());
        let pending = self.parse_pending(base)?;
        if let Some(pending) = &pending
            && old.as_ref().and_then(|m| m.generation.as_deref())
                != Some(pending.generation.as_str())
        {
            self.delete_previous(
                base,
                &Previous {
                    generation: Some(pending.generation.clone()),
                    chunks: pending.chunks,
                    layout: "generation".into(),
                },
            )?;
        }
        self.delete_setting(&pending_key)?;
        if let Some(previous) = old.as_ref().and_then(|m| m.previous.as_ref())
            && old.as_ref().and_then(|m| m.generation.as_deref())
                != previous.generation.as_deref()
        {
            self.delete_previous(base, previous)?;
        }
        match value {
            Some(value) => {
                let json = decode(value).ok_or_else(|| {
                    "The design value cannot be written safely. Nothing was changed.".to_string()
                })?;
                let generation = crate::id();
                let previous = old.as_ref().map(|manifest| Previous {
                    generation: manifest.generation.clone(),
                    chunks: manifest.chunks,
                    layout: if manifest.generation.is_some() {
                        "generation".into()
                    } else {
                        "numbered".into()
                    },
                });
                let stored = stored_with(&json, &generation, previous)?;
                let pending = Pending {
                    generation: generation.clone(),
                    chunks: stored.chunks.len(),
                };
                self.write_long_value(
                    &pending_key,
                    &serde_json::to_string(&pending).map_err(|e| e.to_string())?,
                )?;
                for (index, chunk) in stored.chunks.iter().enumerate() {
                    self.write_long_value(&format!("{base}.{generation}.{index}"), chunk)?;
                }
                // Verify the new generation before publishing its manifest. A failure here leaves
                // the previous manifest (and therefore the previous design) active.
                let staged = manifest(&stored.meta)?;
                let verified = self.read_generation(base, &staged);
                if !matches!(verified, Ok(ref value) if value == &json) {
                    let _ = self.delete_previous(
                        base,
                        &Previous {
                            generation: Some(generation.clone()),
                            chunks: stored.chunks.len(),
                            layout: "generation".into(),
                        },
                    );
                    let _ = self.delete_setting(&pending_key);
                    return Err(
                        "The TV did not keep the new design generation exactly. The previous design is still active."
                            .into(),
                    );
                }
                match &stored.legacy {
                    Some(legacy) => self.write_long_value(base, legacy)?,
                    None => self.delete_setting(base)?,
                }
                // Publish the manifest last: this is the atomic switch to the new generation.
                self.write_long_value(&meta_key, &stored.meta)?;
                self.delete_setting(&pending_key)?;
                if let Some(previous) = manifest(&stored.meta)?.previous {
                    self.delete_previous(base, &previous)?;
                }
                if self.read_chunked(base)?.as_deref() != Some(json.as_str()) {
                    return Err(
                        "The TV did not keep the chunked design exactly. Its backup is retained."
                            .into(),
                    );
                }
            }
            None => {
                self.delete_setting(&meta_key)?;
                self.delete_setting(base)?;
                self.delete_setting(&pending_key)?;
                if let Some(old) = old {
                    self.delete_previous(
                        base,
                        &Previous {
                            generation: old.generation.clone(),
                            chunks: old.chunks,
                            layout: if old.generation.is_some() {
                                "generation".into()
                            } else {
                                "numbered".into()
                            },
                        },
                    )?;
                    if let Some(previous) = old.previous {
                        self.delete_previous(base, &previous)?;
                    }
                }
                if self.read_chunked(base)?.is_some() {
                    return Err("The TV kept part of the design. Its backup is retained.".into());
                }
            }
        }
        Ok(())
    }
}

// ---- Exact recovery records -----------------------------------------------------------

fn digest(value: &Option<String>) -> Value {
    match value {
        Some(value) => Value::String(
            Sha256::digest(value.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        ),
        None => Value::Null,
    }
}

/// Full values: only the original state is restored, so only it is stored in full.
fn full(settings: &Settings) -> Value {
    json!({"design": settings.design, "dream": settings.dream})
}

/// Comparable fingerprint for states Remotif wrote (keeps records well under 128 KiB).
fn fingerprint(settings: &Settings) -> Value {
    json!({"design_sha256": digest(&settings.design), "dream": settings.dream})
}

fn saved_design(value: &Value) -> Result<Option<String>, String> {
    match value {
        Value::Null => Ok(None),
        Value::String(v) if !v.chars().any(char::is_control) => Ok(Some(v.clone())),
        _ => Err("The saved design backup is invalid. Nothing was changed.".into()),
    }
}

fn saved_fingerprint(value: &Value) -> Result<Value, String> {
    let digest_ok = match &value["design_sha256"] {
        Value::Null => true,
        Value::String(d) => {
            d.len() == 64
                && d.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }
        _ => false,
    };
    if !digest_ok || value.as_object().is_none_or(|o| o.len() != 2) {
        return Err("The saved design backup is invalid. Nothing was changed.".into());
    }
    let dream = settings::saved_setting(value, "dream")?;
    Ok(json!({"design_sha256": value["design_sha256"], "dream": dream}))
}

/// The exact state saved before Remotif's first design write.
pub fn original(record: &Value) -> Result<Settings, String> {
    if record["kind"] != RECOVERY_KIND {
        return Err("The saved design backup is invalid. Nothing was changed.".into());
    }
    Ok(Settings {
        design: saved_design(&record["before"]["design"])?,
        dream: settings::saved_setting(&record["before"], "dream")?,
    })
}

/// The record is a valid design backup.
fn check_record(record: &Value) -> Result<(), String> {
    original(record)?;
    saved_fingerprint(&record["after"])?;
    if record.get("previous").is_some() {
        saved_fingerprint(&record["previous"])?;
    }
    Ok(())
}

pub fn record(
    owner: &Value,
    original: &Settings,
    previous: &Settings,
    after: &Settings,
) -> Value {
    json!({"version": 1, "kind": RECOVERY_KIND, "owner": owner, "before": full(original),
        "previous": fingerprint(previous), "after": fingerprint(after)})
}

/// Whether each current setting is one Remotif's design history accounts for: the original,
/// the applied state, or (after an interrupted write) the state just before it.
pub fn owns_current(current: &Settings, record: &Value) -> Result<bool, String> {
    check_record(record)?;
    let now = fingerprint(current);
    let original = fingerprint(&original(record)?);
    let applied = saved_fingerprint(&record["after"])?;
    let previous = match record.get("previous") {
        Some(previous) => Some(saved_fingerprint(previous)?),
        None => None,
    };
    Ok(["design_sha256", "dream"].iter().all(|key| {
        now[key] == original[key]
            || now[key] == applied[key]
            || previous.as_ref().is_some_and(|p| now[key] == p[key])
    }))
}

fn load(path: &Path, owner: &Value) -> Result<Option<Value>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let record = settings::load_record(path, owner)?;
    check_record(&record)?;
    Ok(Some(record))
}

/// Whether the saved record is bound to this TV and its current design/screensaver state is
/// still one of the states accounted for by Remotif's recovery history.
pub fn recovery_available<T: Transport>(
    tv: &mut Tv<T>,
    path: &Path,
    current: &Settings,
) -> bool {
    if !path.is_file() {
        return false;
    }
    let Ok(owner) = tv.owner() else {
        return false;
    };
    let Ok(Some(record)) = load(path, &owner) else {
        return false;
    };
    owns_current(current, &record).unwrap_or(false)
}

// ---- Plans ----------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Apply,
    Clear,
    Undo,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::Apply => "apply",
            Action::Clear => "clear",
            Action::Undo => "undo",
        }
    }
}

/// What to do: write a document (JSON text), return to classic Home, or restore the backup.
#[derive(Clone, Debug)]
pub enum Change {
    Apply(String),
    Clear,
    Undo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Canonical lowercase hex of the active document, reassembled from the chunked store or
    /// read from the legacy key (None = classic Home). The writer re-chunks it.
    pub design: Option<String>,
    /// Raw `secure screensaver_components` (None = absent).
    pub dream: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    pub id: String,
    pub created: u64,
    pub target: String,
    pub name: String,
    pub action: Action,
    pub owner: Value,
    pub before: Settings,
    pub after: Settings,
    /// Meta of the design that will be shown afterwards, or None for the classic Home.
    pub meta: Option<Value>,
    /// [`summary`] of that design, or `{}` for the classic Home.
    pub summary: Value,
    pub recovery: Option<Value>,
    /// The current TV state is outside Remotif's backup history, so this apply
    /// starts a fresh exact baseline from what the TV shows now.
    #[serde(default)]
    pub rebase: bool,
    /// Bundled media (a built-in design's footage) to copy to the TV, as part of this apply, before
    /// any setting is written.
    #[serde(default)]
    pub stage_media: Option<String>,
}

fn shown(design: &Option<String>) -> (Option<Value>, Value) {
    match design
        .as_deref()
        .and_then(decode)
        .and_then(|json| serde_json::from_str::<Value>(&json).ok())
    {
        Some(document) => (Some(meta_of(&document)), summary(&document)),
        None => (None, json!({})),
    }
}

pub fn preview_with<T: Transport>(
    tv: &mut Tv<T>,
    path: &Path,
    name: String,
    change: Change,
) -> Result<Plan, String> {
    let owner = tv.owner()?;
    if !tv.installed()? {
        return Err(
            "Install Remotif Home through the reviewed setup first. Nothing was changed.".into(),
        );
    }
    // Undo is always allowed: it restores the exact earlier settings, even after a downgrade.
    if !matches!(change, Change::Undo) && tv.launcher_version()? < MIN_LAUNCHER_VERSION {
        return Err(tvadb::design::UPDATE_REQUIRED.into());
    }
    let before = tv.current()?;
    let recovery = load(path, &owner)?;
    let mut rebase = false;
    if let Some(saved) = &recovery
        && !owns_current(&before, saved)?
    {
        if matches!(change, Change::Undo) {
            return Err(
                "The TV's design or screensaver changed outside Remotif since the backup. Exact Undo is blocked to preserve it. Nothing was changed."
                    .into(),
            );
        }
        // Applying a new design is still safe: the TV's current state becomes
        // the new exact baseline, so Undo restores what the person has now
        // instead of refusing to let them change the design at all.
        rebase = true;
    }
    let mut media: Option<String> = None;
    let mut sound_files: Vec<(String, String)> = Vec::new();
    let (action, after) = match change {
        Change::Apply(json) => {
            let encoded = encode(&json)?;
            let doc = serde_json::from_str::<Value>(&json).ok();
            media = doc.as_ref().and_then(|d| d["shader"]["video"].as_str().map(str::to_owned));
            sound_files = doc.as_ref().map(tvadb::design::sound_files).unwrap_or_default();
            (
                Action::Apply,
                Settings {
                    design: Some(encoded.hex),
                    dream: Some(tvadb::design::dream()),
                },
            )
        }
        Change::Clear => {
            if before.design.is_none() {
                return Err("No design is active; the classic Home is already showing. Nothing was changed.".into());
            }
            (
                Action::Clear,
                Settings {
                    design: None,
                    dream: before.dream.clone(),
                },
            )
        }
        Change::Undo => {
            let saved = recovery
                .as_ref()
                .ok_or("No saved design backup exists for this TV. Nothing was changed.")?;
            (Action::Undo, original(saved)?)
        }
    };
    // A sound edit is its own reversible transaction. Retaining the first visual
    // baseline would make sound Undo remove unrelated visual work added since it.
    let audio_snapshot = action == Action::Apply && {
        let prior = before.design.as_deref().and_then(decode).and_then(|s|serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null);
        let next = after.design.as_deref().and_then(decode).and_then(|s|serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null);
        prior.get("sounds") != next.get("sounds")
    };
    if audio_snapshot { rebase = true; }
    if action == Action::Undo {
        if let Some(doc)=after.design.as_deref().and_then(decode).and_then(|s|serde_json::from_str::<Value>(&s).ok()) {
            if tvadb::design::uses_nasa_hourly(&doc) && tv.launcher_version()? < tvadb::design::NASA_HOURLY_VERSION {
                return Err("NASA hourly moon imagery requires launcher versionCode 22 or later. Nothing was changed.".into());
            }
            if tvadb::design::uses_calendar_detail(&doc) && tv.launcher_version()? < tvadb::design::CALENDAR_DETAIL_VERSION {
                return Err("The native Today calendar requires launcher versionCode 24 or later. Nothing was changed.".into());
            }
            if tvadb::design::uses_calendar_canvas_detail(&doc) && tv.launcher_version()? < tvadb::design::CALENDAR_CANVAS_DETAIL_VERSION {
                return Err("Opening Today from an existing canvas card requires launcher versionCode 25 or later. Nothing was changed.".into());
            }
        }
    }
    if action != Action::Undo {
        if let Some(doc)=after.design.as_deref().and_then(decode).and_then(|s|serde_json::from_str::<Value>(&s).ok()) {
            if (tvadb::canvas::uses_feed_metadata(&doc) || tvadb::design::uses_sun_gradient(&doc)) && tv.launcher_version()? < tvadb::canvas::SHARED_FEED_VERSION {
                return Err("Shared feed metadata and daylight progress gradients require launcher versionCode 17 or later. Nothing was changed.".into());
            }
            tvadb::design::validate_sun_gradient(&doc)?;
            tvadb::design::validate_lunar_artwork(&doc)?;
            if tvadb::design::uses_radar(&doc) && tv.launcher_version()? < tvadb::design::RADAR_VERSION {
                return Err("Weather radar requires launcher versionCode 23 or later. Nothing was changed.".into());
            }
            if tvadb::design::uses_calendar_detail(&doc) && tv.launcher_version()? < tvadb::design::CALENDAR_DETAIL_VERSION {
                return Err("The native Today calendar requires launcher versionCode 24 or later. Nothing was changed.".into());
            }
            if tvadb::design::uses_calendar_canvas_detail(&doc) && tv.launcher_version()? < tvadb::design::CALENDAR_CANVAS_DETAIL_VERSION {
                return Err("Opening Today from an existing canvas card requires launcher versionCode 25 or later. Nothing was changed.".into());
            }
            if tvadb::design::uses_nasa_hourly(&doc) && tv.launcher_version()? < tvadb::design::NASA_HOURLY_VERSION {
                return Err("NASA hourly moon imagery requires launcher versionCode 22 or later. Nothing was changed.".into());
            }
            if tvadb::design::uses_lunar_artwork(&doc) && tv.launcher_version()? < tvadb::design::LUNAR_ARTWORK_VERSION {
                return Err("Canvas artwork, oval clipping, and NASA lunar artwork require launcher versionCode 20 or later. Nothing was changed.".into());
            }
            if tvadb::canvas::uses_clock_format(&doc) && tv.launcher_version()? < tvadb::canvas::CLOCK_FORMAT_VERSION {
                return Err("Following the TV clock setting in canvas widgets requires launcher versionCode 16 or later. Nothing was changed.".into());
            }
            tvadb::sounds::validate_bindings(&doc)?;
            if tvadb::sounds::scoped(&doc) && tv.launcher_version()? < tvadb::sounds::MIN_SCOPED_VERSION {
                return Err("Widget/action sounds require launcher versionCode 19 or later. Update through approved setup first; nothing changed.".into());
            }
            if tvadb::ai_usage::enabled(&doc) && tv.launcher_version()? < tvadb::ai_usage::MIN_VERSION {
                return Err("Local AI usage requires Remotif launcher versionCode 15 or later. Update the launcher first; nothing was changed.".into());
            }
        }
    }
    let (meta, mut summary) = shown(&after.design);
    if audio_snapshot { summary["audio_undo_policy"] = json!("exact_state_before_sound_change"); }
    // A design that names a staged video is only as good as the file on this TV. A built-in's footage
    // ships with the app and is staged by this apply; anything else must already be staged.
    let named: Vec<&(String, String)> = sound_files.iter().filter(|(_, f)| tvadb::design::sound_file_ok(f)).collect();
    if !named.is_empty() {
        let staged = tv.media_files();
        for (event, file) in named {
            if !staged.iter().any(|(n, _)| n == file) {
                if event.starts_with("widgets."){return Err(format!("Sound {file} for {event} is not uploaded to this TV. Use the native sound Preview or stage_media before applying; nothing changed."));}
                if let Some(list) = summary["warnings"].as_array_mut() {
                    list.push(json!(format!(
                        "sounds.events.{event}.file \"{file}\" is not staged on this TV, so {event} plays its synthesized fallback. Put it in the staging folder and stage_media it (list_media)."
                    )));
                }
            }
        }
    }
    let mut stage_media = None;
    if let Some(id) = media.filter(|id| tvadb::design::media_id_ok(id)) {
        let size = tv.media_files().into_iter().find(|(n, _)| *n == format!("{id}.mp4")).map(|(_, b)| b);
        let mut note = |text: String| {
            if let Some(list) = summary["warnings"].as_array_mut() {
                list.push(json!(text));
            }
        };
        match (crate::media::bundled(&id), size) {
            (Some(bytes), Some(have)) if have == bytes.len() as u64 => {
                summary["media"] = json!([crate::media::summary_entry(&id, have, "present")]);
            }
            (Some(bytes), have) => {
                if let Some((total, free)) = tv.storage() {
                    let replaced = have.unwrap_or(0);
                    if let Some(error) = crate::media::room_error(&format!("{id}.mp4"), bytes.len() as u64, total, free, replaced) {
                        return Err(format!("{error} Nothing was changed."));
                    }
                }
                summary["media"] = json!([crate::media::summary_entry(&id, bytes.len() as u64, "stage")]);
                stage_media = Some(id);
            }
            (None, Some(_)) => {}
            (None, None) => note(format!(
                "shader.video \"{id}\" is not staged on this TV, so the design shows its declared gradient. Render the loop, then stage_media it (list_media shows the staging folder)."
            )),
        }
    }
    Ok(Plan {
        id: crate::id(),
        created: crate::now(),
        target: tv.device.clone(),
        name,
        action,
        owner,
        before,
        after,
        meta,
        summary,
        recovery,
        rebase,
        stage_media,
    })
}

pub fn execute_with<T: Transport>(
    tv: &mut Tv<T>,
    path: &Path,
    plan: &Plan,
) -> Result<Value, String> {
    if tv.device != plan.target || crate::now().saturating_sub(plan.created) > tvadb::agent::TTL {
        return Err("The TV selection or preview expired. Request a new preview.".into());
    }
    let owner = tv.owner()?;
    if owner != plan.owner || tv.current()? != plan.before {
        return Err(
            "The physical TV or its design settings changed since review. Nothing was changed."
                .into(),
        );
    }
    let saved = load(path, &owner)?;
    if saved != plan.recovery {
        return Err("The saved design backup changed since preview. Request a new preview; nothing was changed.".into());
    }
    let undoing = plan.action == Action::Undo;
    if undoing {
        if let Some(doc)=plan.after.design.as_deref().and_then(decode).and_then(|s|serde_json::from_str::<Value>(&s).ok()) {
            if tvadb::design::uses_nasa_hourly(&doc) && tv.launcher_version()? < tvadb::design::NASA_HOURLY_VERSION {
                return Err("NASA hourly moon imagery requires launcher versionCode 22 or later. Nothing was changed.".into());
            }
        }
    }
    if !undoing {
        if let Some(doc)=plan.after.design.as_deref().and_then(decode).and_then(|s|serde_json::from_str::<Value>(&s).ok()) {
            if (tvadb::canvas::uses_feed_metadata(&doc) || tvadb::design::uses_sun_gradient(&doc)) && tv.launcher_version()? < tvadb::canvas::SHARED_FEED_VERSION {
                return Err("Shared feed metadata and daylight progress gradients require launcher versionCode 17 or later. Nothing was changed.".into());
            }
            tvadb::design::validate_sun_gradient(&doc)?;
            tvadb::design::validate_lunar_artwork(&doc)?;
            if tvadb::design::uses_radar(&doc) && tv.launcher_version()? < tvadb::design::RADAR_VERSION {
                return Err("Weather radar requires launcher versionCode 23 or later. Nothing was changed.".into());
            }
            if tvadb::design::uses_calendar_detail(&doc) && tv.launcher_version()? < tvadb::design::CALENDAR_DETAIL_VERSION {
                return Err("The native Today calendar requires launcher versionCode 24 or later. Nothing was changed.".into());
            }
            if tvadb::design::uses_calendar_canvas_detail(&doc) && tv.launcher_version()? < tvadb::design::CALENDAR_CANVAS_DETAIL_VERSION {
                return Err("Opening Today from an existing canvas card requires launcher versionCode 25 or later. Nothing was changed.".into());
            }
            if tvadb::design::uses_nasa_hourly(&doc) && tv.launcher_version()? < tvadb::design::NASA_HOURLY_VERSION {
                return Err("NASA hourly moon imagery requires launcher versionCode 22 or later. Nothing was changed.".into());
            }
            if tvadb::design::uses_lunar_artwork(&doc) && tv.launcher_version()? < tvadb::design::LUNAR_ARTWORK_VERSION {
                return Err("Canvas artwork, oval clipping, and NASA lunar artwork require launcher versionCode 20 or later. Nothing was changed.".into());
            }
            if tvadb::canvas::uses_clock_format(&doc) && tv.launcher_version()? < tvadb::canvas::CLOCK_FORMAT_VERSION {
                return Err("Following the TV clock setting in canvas widgets requires launcher versionCode 16 or later. Nothing was changed.".into());
            }
            if tvadb::sounds::scoped(&doc) {
                let staged=tv.media_files();
                for(binding,file)in tvadb::design::sound_files(&doc).into_iter().filter(|(b,_)|b.starts_with("widgets.")) {
                    if !staged.iter().any(|(name,_)|name==&file){return Err(format!("Sound asset for {binding} disappeared since review. Nothing changed."));}
                }
            }
            tvadb::sounds::validate_bindings(&doc)?;
            if tvadb::sounds::scoped(&doc) && tv.launcher_version()? < tvadb::sounds::MIN_SCOPED_VERSION {
                return Err("Widget/action sounds require launcher versionCode 19 or later. Update through approved setup first; nothing changed.".into());
            }
            if tvadb::ai_usage::enabled(&doc) && tv.launcher_version()? < tvadb::ai_usage::MIN_VERSION {
                return Err("Local AI usage requires launcher versionCode 15 or later. Nothing was changed.".into());
            }
        }
    }
    if let Some(id) = &plan.stage_media {
        // The footage goes first: if it cannot be staged, no setting has been touched.
        tv.stage_bundled(id)?;
    }
    if !undoing {
        // A rebase apply starts a new baseline from the TV's current state;
        // otherwise keep the original pre-Remotif state as the exact Undo.
        let first = if plan.rebase {
            plan.before.clone()
        } else {
            match &saved {
                Some(saved) => original(saved)?,
                None => plan.before.clone(),
            }
        };
        settings::save_record(path, &record(&owner, &first, &plan.before, &plan.after))?;
    }
    let design_changed = plan.after.design != plan.before.design;
    let dream_changed = plan.after.dream != plan.before.dream;
    if design_changed {
        tv.write_design(&plan.after.design)?;
    }
    if dream_changed {
        tv.write_setting(DREAM_NAMESPACE, DREAM_KEY, &plan.after.dream)?;
    }
    tv.wake();
    let opened = tv.open_home();
    if undoing {
        std::fs::remove_file(path).map_err(|_| {
            "Design settings restored, but the completed backup could not be cleared. Retry Undo."
        })?;
    } else {
        // Retire the transitional state only after every write verified.
        let mut completed = settings::load_record(path, &owner)?;
        completed
            .as_object_mut()
            .ok_or("The design backup is invalid.")?
            .remove("previous");
        settings::save_record(path, &completed)?;
    }
    let message = match plan.action {
        Action::Apply => "Design applied and verified. Exact Undo is saved on this computer.",
        Action::Clear => {
            "Classic Home restored and verified. Exact Undo is saved on this computer."
        }
        Action::Undo => "Previous design and screensaver settings restored and verified.",
    };
    Ok(json!({
        "message": message,
        "action": plan.action.label(),
        "tv_name": plan.name,
        "design": plan.meta,
        "summary": plan.summary,
        "changed": {"remotif_design": design_changed, "screensaver_components": dream_changed,
            "remotif_home": false, "default_home": false},
        "screensaver": plan.after.dream,
        "home_opened": opened,
        "undo_available": !undoing,
    }))
}

// ---- Transport-bound entry points -----------------------------------------------------

pub fn status_with<T: Transport>(tv: &mut Tv<T>, path: &Path) -> Result<Status, String> {
    let installed = tv.installed()?;
    let version = if installed { tv.launcher_version()? } else { 0 };
    let current = tv.current()?;
    let can_undo = recovery_available(tv, path, &current);
    Ok(describe(installed, version, current.design.clone(), can_undo))
}

/// Describe a design using settings already read by another part of the Home discovery path.
pub fn describe_current<T: Transport>(
    tv: &mut Tv<T>,
    root: &Path,
    device: &str,
    installed: bool,
    version: u64,
    current: Settings,
) -> Status {
    let path = crate::recovery_path(root, device, RECOVERY_KIND);
    let can_undo = recovery_available(tv, &path, &current);
    describe(installed, version, current.design.clone(), can_undo)
}

/// Prepare an exact, device-bound plan. Reads only; never changes the TV.
pub fn preview<T: Transport>(
    tv: &mut Tv<T>,
    root: &Path,
    name: String,
    change: Change,
) -> Result<Plan, String> {
    let path = crate::recovery_path(root, &tv.device.clone(), RECOVERY_KIND);
    preview_with(tv, &path, name, change)
}

/// Execute a reviewed plan after fresh owner/state/backup checks.
pub fn execute<T: Transport>(
    tv: &mut Tv<T>,
    root: &Path,
    plan: &Plan,
) -> Result<Value, String> {
    let path = crate::recovery_path(root, &plan.target, RECOVERY_KIND);
    execute_with(tv, &path, plan)
}

/// Raw `remotif_design` value of a TV (for discovery). Never changes the TV.
pub fn read_value<T: Transport>(tv: &mut Tv<T>) -> Result<Option<String>, String> {
    tv.design_value()
}

/// Read installed launcher version and active design for a TV. Never changes the TV.
pub fn status<T: Transport>(tv: &mut Tv<T>, root: &Path) -> Result<Status, String> {
    status_with(tv, &crate::recovery_path(root, &tv.device.clone(), RECOVERY_KIND))
}

/// A built-in's complete document, for an agent to start from (`read_design` with `design`).
pub fn built_in_document(id: &str) -> Result<Value, String> {
    let text = built_in(id).ok_or_else(|| format!("Choose a built-in design: {}.", tvadb::design::BUILT_IN.join(", ")))?;
    let document: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    Ok(json!({
        "id": id,
        "document": document,
        "json_bytes": text.len(),
        "next_step": "Edit what the person asked for, keep the rest, then call preview_design with the complete document and fix every summary.warnings entry.",
    }))
}

/// `read_design` result: discovery, active document, catalog and authoring reference.
pub fn read_result(status: &Status) -> Value {
    let mut value = json!({
        "design": status.discovery(),
        "document": status.document,
        "catalog": catalog(),
        "reference": tvadb::design::reference(),
        "next_step": if status.supported {
            "Use preview_design or preview_edit_design, then apply_design with its plan_id. Eligible visual-only plans may use an existing native owner visual-mode grant; otherwise native review is required. Inspect visual_edit_mode in the preview."
        } else {
            tvadb::design::UPDATE_REQUIRED
        },
    });
    // MCP messages are limited to 64 KiB. An active document is the reason for this read, so drop
    // the authoring reference and then the catalog before ever omitting the document.
    let fits = |value: &Value| {
        serde_json::to_vec(value).map_or(usize::MAX, |bytes| bytes.len())
            <= tvadb::agent::MAX_MESSAGE.saturating_sub(4096)
    };
    for field in ["reference", "catalog"] {
        if fits(&value) {
            break;
        }
        value[field] = Value::Null;
        value[format!("{field}_omitted")] = json!(true);
    }
    if !fits(&value) {
        value["document"] = Value::Null;
        value["document_omitted"] = json!(true);
        value["document_omitted_reason"] = json!(
            "The MCP message envelope is 64 KiB; the document is stored on the TV but not echoed here."
        );
    }
    value
}

/// The scratch folder for the pushed long-value file.
pub fn scratch(dir: &Path) -> PathBuf {
    dir.join("tmp")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every built-in is a worked example for agents, so it must pass the same lint they are held to.
    #[test]
    fn built_ins_have_no_authoring_warnings() {
        let mut report = String::new();
        for (id, text) in BUILT_IN {
            let document: Value = serde_json::from_str(text).unwrap();
            for warning in tvadb::design::lint(&document) {
                report.push_str(&format!("{id}: {warning}\n"));
            }
        }
        assert!(report.is_empty(), "built-in lint warnings:\n{report}");
    }

    #[test]
    fn chunk_store_round_trips_exact_bytes_and_hash() {
        for target in [64 * 1024, 1024 * 1024] {
            let mut document: Value = serde_json::from_str(built_in("ma").unwrap()).unwrap();
            document["meta"]["description"] = json!("x".repeat(target));
            let encoded = encode(&document.to_string()).unwrap();
            assert!(encoded.json.len() >= target);
            let stored = stored(&encoded.json, "gen-1").unwrap();
            assert_eq!(stored.legacy, None, "{target}: no truncated legacy value");
            assert_eq!(stored.generation, "gen-1");
            assert!(stored.meta.contains("\"generation\":\"gen-1\""));
            assert!(stored.chunks.len() > 1);
            assert!(
                stored
                    .chunks
                    .iter()
                    .all(|chunk| chunk.len() <= CHUNK_HEX_CHARS)
            );
            let assembled = assemble(&stored.meta, &stored.chunks).unwrap();
            assert_eq!(assembled, encoded.json);
            assert_eq!(
                sha256_hex(assembled.as_bytes()),
                sha256_hex(encoded.json.as_bytes())
            );
            assert_eq!(hex(assembled.as_bytes()), encoded.hex);
        }
    }

    #[test]
    fn chunk_store_writes_a_legacy_mirror_only_below_the_old_limit() {
        let small = encode(built_in("ma").unwrap()).unwrap();
        let parts = stored(&small.json, "gen-1").unwrap();
        assert_eq!(parts.legacy.as_deref(), Some(small.hex.as_str()));
        assert_eq!(decode(parts.legacy.as_deref().unwrap()).as_deref(), Some(small.json.as_str()));

        let mut document: Value = serde_json::from_str(built_in("ma").unwrap()).unwrap();
        document["meta"]["description"] = json!("x".repeat(LEGACY_MAX_JSON_BYTES));
        let large = encode(&document.to_string()).unwrap();
        assert!(stored(&large.json, "gen-1").unwrap().legacy.is_none());
    }

    #[test]
    fn missing_partial_and_mismatched_chunks_are_explicit_errors() {
        let mut document: Value = serde_json::from_str(built_in("ma").unwrap()).unwrap();
        document["meta"]["description"] = json!("x".repeat(64 * 1024));
        let encoded = encode(&document.to_string()).unwrap();
        let stored = stored(&encoded.json, "gen-1").unwrap();

        let missing = assemble(&stored.meta, &stored.chunks[..stored.chunks.len() - 1]).unwrap_err();
        assert!(missing.contains("incomplete"), "{missing}");

        let mut malformed = stored.chunks.clone();
        malformed[0].replace_range(0..2, "zz");
        assert!(assemble(&stored.meta, &malformed).unwrap_err().contains("malformed"));

        let mut mismatched = stored.chunks.clone();
        let first = mismatched[0].as_bytes()[0];
        mismatched[0].replace_range(
            0..2,
            if first == b'0' { "01" } else { "00" },
        );
        assert!(assemble(&stored.meta, &mismatched).unwrap_err().contains("SHA-256"));

        let mut wrong_meta: Value = serde_json::from_str(&stored.meta).unwrap();
        wrong_meta["sha256"] = json!("0".repeat(64));
        assert!(
            assemble(&wrong_meta.to_string(), &stored.chunks)
                .unwrap_err()
                .contains("SHA-256")
        );

        let mut absurd: Value = serde_json::from_str(&stored.meta).unwrap();
        absurd["chunks"] = json!(1_000_000usize);
        absurd["bytes"] = json!(1_000_000usize * CHUNK_BYTES);
        assert!(
            assemble(&absurd.to_string(), &stored.chunks)
                .unwrap_err()
                .contains("incomplete")
        );
    }

    #[test]
    fn the_legacy_single_setting_still_reads() {
        let encoded = encode(built_in("bauhaus").unwrap()).unwrap();
        assert_eq!(decode(&encoded.hex).as_deref(), Some(encoded.json.as_str()));
        assert!(decode("").is_none());
        assert!(decode("zz").is_none());
    }

    #[test]
    fn reference_fits_one_mcp_message() {
        let bytes = serde_json::to_string(&tvadb::design::reference()).unwrap().len();
        assert!(
            bytes < tvadb::agent::MAX_MESSAGE.saturating_sub(4096),
            "reference is {bytes} bytes; MCP messages are capped at 64 KiB"
        );
    }
}
