//! The theme document model and its loader.
//!
//! A theme document deserialises into [`ThemeDocument`]. Only `schemaVersion`
//! and `surfaces` are required at the root; a widget requires only `id` and
//! `type`. Objects carry a flattened `extra` map so that keys this model does
//! not know about survive a round trip untouched, matching
//! `schema/theme.schema.json`'s `additionalProperties: true` everywhere.
//!
//! Keyed collections are [`BTreeMap`]s rather than `serde_json::Map`: the latter
//! only implements its traits for `Map<String, Value>`, so it cannot carry the
//! `Surface`, `FontSpec` or `String` values this model needs.

use std::{collections::BTreeMap, error::Error, fmt};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::spec::{Axis, WidgetSpec};

/// Widget node defaults, `schema/README.md` → "Widget node defaults".
const DEFAULT_FOCUSABLE: bool = false;
const DEFAULT_FOCUS_SCOPE: bool = false;
const DEFAULT_VISIBLE: bool = true;
const DEFAULT_LOCKED: bool = false;
const DEFAULT_Z: i32 = 0;

/// `schema/README.md` → "Colour and token rules".
const FALLBACK_COLOR: &str = "#FFFFFFFF";
const FALLBACK_FONT: &str = "sans-serif";

/// `schema/README.md` → "Unknown widget type degrades to minWidth = minHeight = 1".
const UNKNOWN_MIN_SIZE: i32 = 1;

fn default_focusable() -> bool {
    DEFAULT_FOCUSABLE
}

fn default_focus_scope() -> bool {
    DEFAULT_FOCUS_SCOPE
}

fn default_visible() -> bool {
    DEFAULT_VISIBLE
}

fn default_locked() -> bool {
    DEFAULT_LOCKED
}

fn default_z() -> i32 {
    DEFAULT_Z
}

/// A rectangle in 1920×1080 canvas units.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// One widget placed on a surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetNode {
    pub id: String,
    #[serde(rename = "type")]
    pub type_name: String,
    #[serde(default)]
    pub rect: Option<Rect>,
    #[serde(default)]
    pub props: BTreeMap<String, Value>,
    #[serde(default)]
    pub style: BTreeMap<String, Value>,
    #[serde(default = "default_focusable")]
    pub focusable: bool,
    #[serde(default = "default_focus_scope")]
    pub focus_scope: bool,
    #[serde(default)]
    pub axis: Option<Axis>,
    #[serde(default = "default_visible")]
    pub visible: bool,
    #[serde(default = "default_locked")]
    pub locked: bool,
    #[serde(default = "default_z")]
    pub z: i32,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl WidgetNode {
    /// The rectangle this widget occupies. A widget without an explicit `rect`
    /// defaults to its type's minimum size at the origin, or a 1×1 minimum when
    /// the type is unknown to `specs` (`schema/README.md`).
    pub fn resolved_rect(&self, specs: &BTreeMap<String, WidgetSpec>) -> Rect {
        if let Some(rect) = &self.rect {
            return rect.clone();
        }

        let (w, h) = specs
            .get(&self.type_name)
            .map(|spec| (spec.min_width, spec.min_height))
            .unwrap_or((UNKNOWN_MIN_SIZE, UNKNOWN_MIN_SIZE));

        Rect { x: 0, y: 0, w, h }
    }
}

/// A named group of widgets, addressed as `surfaces.<name>`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Surface {
    #[serde(default)]
    pub widgets: Vec<WidgetNode>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A font token entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FontSpec {
    pub family: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// The document's palette and typography tokens.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    #[serde(default)]
    pub fonts: BTreeMap<String, FontSpec>,
    #[serde(default)]
    pub colors: BTreeMap<String, String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Theme {
    /// Resolve a `style.color` value. A literal `#RRGGBBAA` passes through;
    /// otherwise the value is a token looked up in `theme.colors`, falling back
    /// to `#FFFFFFFF`.
    pub fn resolve_color(&self, value: &str) -> String {
        if is_color_literal(value) {
            return value.to_string();
        }

        self.colors
            .get(value)
            .cloned()
            .unwrap_or_else(|| FALLBACK_COLOR.to_string())
    }

    /// Resolve a `style.font` value by looking it up in `theme.fonts` and
    /// returning that entry's family, falling back to `sans-serif`.
    pub fn resolve_font(&self, value: &str) -> String {
        self.fonts
            .get(value)
            .map(|font| font.family.clone())
            .unwrap_or_else(|| FALLBACK_FONT.to_string())
    }
}

/// One `focus.overrides` entry. `dir` stays the wire string (`left`, `right`,
/// `up`, `down`); the geometry module owns the typed `Dir` enum.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Override {
    pub from: String,
    pub dir: String,
    pub to: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Focus configuration: the starting widget and explicit directional overrides.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Focus {
    #[serde(default)]
    pub initial: Option<String>,
    #[serde(default)]
    pub overrides: Vec<Override>,
    /// Home opens with nothing focused until the first D-pad key.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rest: bool,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// One wallpaper-ish source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    #[serde(rename = "type")]
    pub type_name: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A whole theme document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeDocument {
    pub schema_version: i32,
    pub surfaces: BTreeMap<String, Surface>,
    #[serde(default)]
    pub theme: Theme,
    #[serde(default)]
    pub focus: Focus,
    #[serde(default)]
    pub sources: Vec<Source>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl ThemeDocument {
    /// The named surface, if the document declares it.
    pub fn surface(&self, name: &str) -> Option<&Surface> {
        self.surfaces.get(name)
    }

    /// The widgets on the named surface, in document order. An undeclared
    /// surface has no widgets.
    pub fn widgets(&self, surface: &str) -> &[WidgetNode] {
        self.surface(surface)
            .map(|surface| surface.widgets.as_slice())
            .unwrap_or(&[])
    }
}

/// Why a document could not be loaded.
#[derive(Debug)]
pub enum DocError {
    Parse(serde_json::Error),
}

impl fmt::Display for DocError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(source) => write!(f, "{source}"),
        }
    }
}

impl Error for DocError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Parse(source) => Some(source),
        }
    }
}

/// Load a theme document from its JSON text.
pub fn load_document(json: &str) -> Result<ThemeDocument, DocError> {
    serde_json::from_str(json).map_err(DocError::Parse)
}

/// True when `value` is already a literal `#RRGGBBAA` colour.
fn is_color_literal(value: &str) -> bool {
    value.len() == 9 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}
