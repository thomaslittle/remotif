use std::{
    collections::BTreeMap,
    error::Error,
    fmt, fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetSpec {
    pub type_name: String,
    pub title: String,
    pub min_width: i32,
    pub min_height: i32,
    pub focusable: bool,
    pub focus_scope: bool,
    pub axis: Option<Axis>,
    pub properties: Vec<PropertySpec>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawWidgetSpec {
    #[serde(rename = "type")]
    type_name: String,
    title: String,
    #[serde(rename = "minSize")]
    min_size: RawSize,
    focusable: bool,
    focus_scope: bool,
    axis: Option<Axis>,
    properties: Vec<PropertySpec>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawSize {
    w: i32,
    h: i32,
}

impl From<RawWidgetSpec> for WidgetSpec {
    fn from(raw: RawWidgetSpec) -> Self {
        Self {
            type_name: raw.type_name,
            title: raw.title,
            min_width: raw.min_size.w,
            min_height: raw.min_size.h,
            focusable: raw.focusable,
            focus_scope: raw.focus_scope,
            axis: raw.axis,
            properties: raw.properties,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropertySpec {
    pub name: String,
    pub kind: PropertyKind,
    pub default: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PropertyKind {
    #[serde(rename = "bool")]
    Bool,
    #[serde(rename = "int")]
    Int,
    #[serde(rename = "double")]
    Double,
    #[serde(rename = "str")]
    Str,
    #[serde(rename = "enum")]
    Enum,
    #[serde(rename = "colorToken")]
    ColorToken,
    #[serde(rename = "fontToken")]
    FontToken,
    #[serde(rename = "idList")]
    IdList,
    #[serde(rename = "strList")]
    StrList,
}

impl PropertyKind {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int => "int",
            Self::Double => "double",
            Self::Str => "str",
            Self::Enum => "enum",
            Self::ColorToken => "colorToken",
            Self::FontToken => "fontToken",
            Self::IdList => "idList",
            Self::StrList => "strList",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    #[serde(rename = "horizontal")]
    Horizontal,
    #[serde(rename = "vertical")]
    Vertical,
}

impl Axis {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }
}

#[derive(Debug)]
pub enum SpecError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
}

impl fmt::Display for SpecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "{}: {}", path.display(), source),
            Self::Parse { path, source } => write!(f, "{}: {}", path.display(), source),
        }
    }
}

impl Error for SpecError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Parse { source, .. } => Some(source),
        }
    }
}

pub fn load_specs(dir: &Path) -> Result<BTreeMap<String, WidgetSpec>, SpecError> {
    let mut specs = BTreeMap::new();

    for entry in fs::read_dir(dir).map_err(|source| SpecError::Io {
        path: dir.to_path_buf(),
        source,
    })? {
        let entry = entry.map_err(|source| SpecError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }

        let text = fs::read_to_string(&path).map_err(|source| SpecError::Io {
            path: path.clone(),
            source,
        })?;
        let spec: WidgetSpec = serde_json::from_str::<RawWidgetSpec>(&text)
            .map(Into::into)
            .map_err(|source| SpecError::Parse {
                path: path.clone(),
                source,
            })?;
        specs.insert(spec.type_name.clone(), spec);
    }

    Ok(specs)
}

pub fn defaults(spec: &WidgetSpec) -> Map<String, Value> {
    let mut defaults = Map::new();
    for property in &spec.properties {
        defaults.insert(property.name.clone(), property.default.clone());
    }
    defaults
}

pub fn normalize(specs: &BTreeMap<String, WidgetSpec>) -> Value {
    let mut normalized = Map::new();

    for (type_name, spec) in specs {
        let mut spec_json = Map::new();
        let mut min_size = Map::new();
        min_size.insert("w".to_string(), Value::from(spec.min_width));
        min_size.insert("h".to_string(), Value::from(spec.min_height));

        let properties = spec
            .properties
            .iter()
            .map(|property| {
                let mut property_json = Map::new();
                property_json.insert("name".to_string(), Value::String(property.name.clone()));
                property_json.insert(
                    "kind".to_string(),
                    Value::String(property.kind.as_str().to_string()),
                );
                property_json.insert("default".to_string(), property.default.clone());
                Value::Object(property_json)
            })
            .collect();

        spec_json.insert("minSize".to_string(), Value::Object(min_size));
        spec_json.insert("focusable".to_string(), Value::Bool(spec.focusable));
        spec_json.insert("focusScope".to_string(), Value::Bool(spec.focus_scope));
        spec_json.insert(
            "axis".to_string(),
            spec.axis
                .as_ref()
                .map(|axis| Value::String(axis.as_str().to_string()))
                .unwrap_or(Value::Null),
        );
        spec_json.insert("properties".to_string(), Value::Array(properties));

        normalized.insert(type_name.clone(), Value::Object(spec_json));
    }

    Value::Object(normalized)
}
