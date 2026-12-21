//! Versioned, fail-closed scope for owner-enabled visual iteration. No authority lives in MCP args.
use serde_json::{Map, Value};
use std::collections::BTreeMap;
pub const SCOPE_VERSION: u64 = 1;
fn object(value: &Value) -> Result<Map<String, Value>, String> {
    value
        .as_object()
        .cloned()
        .ok_or("Expected an existing ordinary design object".into())
}
fn strip(mut value: Map<String, Value>, keys: &[&str]) -> Map<String, Value> {
    for key in keys {
        value.remove(*key);
    }
    value
}
fn same_except(before: &Value, after: &Value, keys: &[&str]) -> Result<(), String> {
    if strip(object(before)?, keys) != strip(object(after)?, keys) {
        return Err("Nonvisual document fields changed".into());
    }
    Ok(())
}
fn image_ops(value: &Value, out: &mut Vec<Value>) {
    match value {
        Value::Object(m) => {
            if m.get("op").and_then(Value::as_str) == Some("image") {
                out.push(value.clone());
            }
            for v in m.values() {
                image_ops(v, out);
            }
        }
        Value::Array(a) => {
            for v in a {
                image_ops(v, out);
            }
        }
        _ => {}
    }
}
fn references(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(s)
            if s.contains("://")
                || s.starts_with("data:")
                || s.starts_with("file:")
                || s.starts_with("content:")
                || s.starts_with("intent:") =>
        {
            out.push(s.clone())
        }
        Value::Object(m) => {
            for v in m.values() {
                references(v, out);
            }
        }
        Value::Array(a) => {
            for v in a {
                references(v, out);
            }
        }
        _ => {}
    }
}
fn widgets(value: &Value) -> Result<BTreeMap<String, Value>, String> {
    let list = value.as_array().ok_or("Widget list unavailable")?;
    let mut out = BTreeMap::new();
    for w in list {
        let id = w["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("Widget identity unavailable")?;
        if out.insert(id.into(), w.clone()).is_some() {
            return Err("Duplicate widget identity requires review".into());
        }
    }
    Ok(out)
}
fn props_allowed(kind: &str) -> &'static [&'static str] {
    match kind {
        "canvas" => &["fps", "vars", "draw"],
        "applist" => &[
            "columns",
            "rows",
            "tileStyle",
            "spacing",
            "endPadding",
            "iconSize",
            "palette",
            "orientation",
            "tileCaption",
            "iconFrame",
            "showIcon",
            "showTitle",
            "showIndexBadge",
            "titleSize",
            "captionSize",
            "iconOffsetX",
            "iconOffsetY",
            "titleOffsetX",
            "titleOffsetY",
            "captionOffsetX",
            "captionOffsetY",
            "titleMaxLines",
            "titleLineSpacing",
            "footerRuleInset",
            "footerRuleThickness",
            "footerRuleColor",
            "footerRuleOpacity",
            "sideShade",
            "sideShadeOpacity",
            "sideShadeExtent",
            "reflection",
            "reflectionHeight",
            "reflectionGap",
            "reflectionOpacity",
            "rim",
            "rimOpacity",
            "watermark",
            "watermarkOpacity",
            "watermarkAngle",
            "watermarkSize",
            "watermarkX",
            "watermarkY",
            "hexOrnament",
            "hexOpacity",
            "hexColor",
            "hexSize",
            "art",
            "artHeight",
            "artOpacity",
            "artDissolve",
            "titleShadow",
            "titleShadowOpacity",
        ],
        "dock" => &[
            "columns",
            "tileStyle",
            "spacing",
            "iconSize",
            "palette",
            "tileCaption",
            "iconFrame",
            "showIcon",
            "showTitle",
            "showIndexBadge",
            "titleSize",
            "captionSize",
            "iconOffsetX",
            "iconOffsetY",
            "titleOffsetX",
            "titleOffsetY",
            "captionOffsetX",
            "captionOffsetY",
            "titleMaxLines",
            "titleLineSpacing",
            "footerRuleInset",
            "footerRuleThickness",
            "footerRuleColor",
            "footerRuleOpacity",
            "sideShade",
            "sideShadeOpacity",
            "sideShadeExtent",
            "reflection",
            "reflectionHeight",
            "reflectionGap",
            "reflectionOpacity",
            "rim",
            "rimOpacity",
            "watermark",
            "watermarkOpacity",
            "watermarkAngle",
            "watermarkSize",
            "watermarkX",
            "watermarkY",
            "hexOrnament",
            "hexOpacity",
            "hexColor",
            "hexSize",
            "art",
            "artHeight",
            "artOpacity",
            "artDissolve",
            "titleShadow",
            "titleShadowOpacity",
        ],
        "text" => &["text", "font", "align", "maxLines"],
        "hardware" => &[
            "metrics",
            "hidden",
            "labels",
            "colors",
            "units",
            "warnings",
            "criticals",
            "chartStyle",
            "grouping",
            "temperatureScale",
            "showGrid",
            "animationMs",
            "refreshSeconds",
            "historySeconds",
        ],
        "clock" => &["format", "showSeconds", "showDate", "face", "showMeridiem"],
        "date" => &["pattern"],
        "sun" => &["style", "format", "progressStart", "progressEnd"],
        "moon" => &["style", "showName", "showIllumination", "artwork"],
        "shape" => &["kind", "rotation", "fill"],
        _ => &[],
    }
}
fn check_widget(before: Option<&Value>, after: &Value) -> Result<(), String> {
    let kind = after["type"].as_str().ok_or("Widget type unavailable")?;
    let common = [
        "rect",
        "z",
        "visible",
        "style",
        "motion",
        "transform",
        "props",
    ];
    let empty = serde_json::json!({});
    let props = after.get("props").unwrap_or(&empty);
    if kind == "moon" && before.and_then(|b| b.get("props")).and_then(|p| p.get("artwork")) != props.get("artwork") {
        if props.get("artwork").is_some_and(|v| !v.is_null() && !matches!(v.as_str(), Some("flat" | "nasa_nearside" | "nasa_hourly"))) {
            return Err("Unknown lunar artwork requires review".into());
        }
    }
    if let Some(before) = before {
        if before["type"] != after["type"] {
            return Err("Changing widget type requires review".into());
        }
        same_except(before, after, &common)?;
        let bprops = before.get("props").unwrap_or(&empty);
        same_except(bprops, props, props_allowed(kind))?;
    } else {
        if !matches!(
            kind,
            "canvas" | "text" | "clock" | "date" | "sun" | "moon" | "shape"
        ) {
            return Err("New data or interactive widget requires review".into());
        }
        if after.get("focusable").is_some_and(|v| v != &Value::Bool(false)) {
            return Err("New widget field focusable must be false for visual mode".into());
        }
        let rest = strip(
            object(after)?,
            &[
                "id",
                "type",
                "rect",
                "z",
                "visible",
                "style",
                "motion",
                "transform",
                "props",
                "focusable",
            ],
        );
        if !rest.is_empty() {
            return Err(format!("New widget field {} requires review", rest.keys().next().unwrap()));
        }
        let mut allowed = props_allowed(kind).to_vec();
        allowed.push("data");
        if !strip(object(props)?, &allowed).is_empty() {
            return Err("Unknown widget capabilities require review".into());
        }
        if props
            .get("data")
            .is_some_and(|d| !d.is_null() && d.as_object().is_none_or(|m| !m.is_empty()))
        {
            return Err("New data source requires review".into());
        }
    }
    let mut old_images = Vec::new();
    let mut new_images = Vec::new();
    if let Some(b) = before {
        image_ops(b, &mut old_images);
    }
    image_ops(after, &mut new_images);
    if old_images != new_images {
        return Err("Image resources require review".into());
    }
    Ok(())
}
/// Only palette/type/motion, geometry and pure decorative widgets on existing design v1.
/// Data bindings, actions, assets, template identity, shader, sounds and root settings stay exact.
pub fn assess(before: &Value, after: &Value) -> Result<(), String> {
    if before["schemaVersion"] != 1 || after["schemaVersion"] != 1 {
        return Err("Only an existing design v1 can use visual mode".into());
    }
    same_except(before, after, &["theme", "surfaces"])?;
    let empty = serde_json::json!({});
    let bt = before.get("theme").unwrap_or(&empty);
    let at = after.get("theme").unwrap_or(&empty);
    same_except(bt, at, &["colors", "fonts", "motion", "widget"])?;
    let mut old_refs = Vec::new();
    let mut new_refs = Vec::new();
    references(before, &mut old_refs);
    references(after, &mut new_refs);
    new_refs.sort();
    new_refs.dedup();
    old_refs.sort();
    old_refs.dedup();
    if new_refs.iter().any(|r| !old_refs.contains(r)) {
        return Err("New network or asset reference requires review".into());
    }
    let bs = object(&before["surfaces"])?;
    let as_ = object(&after["surfaces"])?;
    if bs.keys().any(|k| !as_.contains_key(k))
        || as_
            .keys()
            .any(|k| !matches!(k.as_str(), "home" | "screensaver"))
    {
        return Err("Removing/adding unsupported surfaces requires review".into());
    }
    for (name, a) in &as_ {
        let b = bs.get(name).unwrap_or(&empty);
        same_except(b, a, &["widgets"])?;
        let old = if let Some(w) = b.get("widgets") {
            widgets(w)?
        } else {
            BTreeMap::new()
        };
        let new = widgets(&a["widgets"])?;
        if old.keys().any(|id| !new.contains_key(id)) {
            return Err("Removing widgets requires review".into());
        }
        for (id, w) in &new {
            check_widget(old.get(id), w)?;
        }
    }
    Ok(())
}
