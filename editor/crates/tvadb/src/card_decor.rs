//! Decorative app-card controls shared by `applist` and `dock`.
//!
//! Every control here changes only how an app tile is drawn. None changes which apps appear, what
//! an app launches, focus, data, assets or a device capability, so the existing owner-enabled
//! visual scope may set them without a new grant.

use serde_json::{json, Map, Value};

/// The only widgets that read these properties.
pub const WIDGETS: [&str; 2] = ["applist", "dock"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Int,
    Number,
    ColorToken,
    Text,
}

impl Kind {
    fn wire(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int => "int",
            Self::Number => "double",
            Self::ColorToken => "colorToken",
            Self::Text => "str",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DefaultValue {
    Bool(bool),
    Int(i64),
    Number(f64),
    Text(&'static str),
}

impl DefaultValue {
    fn to_json(self) -> Value {
        match self {
            Self::Bool(value) => json!(value),
            Self::Int(value) => json!(value),
            Self::Number(value) => json!(value),
            Self::Text(value) => json!(value),
        }
    }
}

/// One typed card-control property.
#[derive(Debug, Clone, Copy)]
pub struct Spec {
    pub name: &'static str,
    pub kind: Kind,
    pub default: DefaultValue,
    /// Explicit minimum. When `auto` is true, `-1` is also accepted and means automatic.
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub auto: bool,
    pub unit: Option<&'static str>,
    pub description: &'static str,
}

macro_rules! spec {
    ($name:literal, Bool, $default:expr, $min:expr, $max:expr, $auto:expr, $unit:expr, $description:literal) => {
        Spec {
            name: $name,
            kind: Kind::Bool,
            default: DefaultValue::Bool($default),
            min: $min,
            max: $max,
            auto: $auto,
            unit: $unit,
            description: $description,
        }
    };
    ($name:literal, Int, $default:expr, $min:expr, $max:expr, $auto:expr, $unit:expr, $description:literal) => {
        Spec {
            name: $name,
            kind: Kind::Int,
            default: DefaultValue::Int($default),
            min: $min,
            max: $max,
            auto: $auto,
            unit: $unit,
            description: $description,
        }
    };
    ($name:literal, Number, $default:expr, $min:expr, $max:expr, $auto:expr, $unit:expr, $description:literal) => {
        Spec {
            name: $name,
            kind: Kind::Number,
            default: DefaultValue::Number($default),
            min: $min,
            max: $max,
            auto: $auto,
            unit: $unit,
            description: $description,
        }
    };
    ($name:literal, ColorToken, $default:expr, $min:expr, $max:expr, $auto:expr, $unit:expr, $description:literal) => {
        Spec {
            name: $name,
            kind: Kind::ColorToken,
            default: DefaultValue::Text($default),
            min: $min,
            max: $max,
            auto: $auto,
            unit: $unit,
            description: $description,
        }
    };
    ($name:literal, Text, $default:expr, $min:expr, $max:expr, $auto:expr, $unit:expr, $description:literal) => {
        Spec {
            name: $name,
            kind: Kind::Text,
            default: DefaultValue::Text($default),
            min: $min,
            max: $max,
            auto: $auto,
            unit: $unit,
            description: $description,
        }
    };
}

pub static SPECS: &[Spec] = &[
    spec!("tileCaption", Text, "", None, None, false, None,
        "Shard-only caption under the title; {n} is the two-digit index."),
    spec!("showIcon", Bool, true, None, None, false, None,
        "Draw the app's icon on the tile (art fallback, foot logo, or icon tile). Off removes the icon only."),
    spec!("showTitle", Bool, true, None, None, false, None,
        "Show the app title. When omitted, each tile style keeps its historical title/label behaviour; once set, this is the single title visibility control for every style."),
    spec!("showIndexBadge", Bool, true, None, None, false, None,
        "Hide only the decorative accent index badge (the shard tile's triangle and two-digit numeral). The app, caption, icon, geometry, reflection and focus stay exactly as authored."),
    spec!("titleSize", Int, 0, Some(0.0), Some(300.0), false, Some("px"),
        "Title size in canvas pixels, 0 = automatic (the style font)."),
    spec!("captionSize", Int, 0, Some(0.0), Some(200.0), false, Some("px"),
        "Caption size in canvas pixels, 0 = automatic (font2)."),
    spec!("iconOffsetX", Int, 0, Some(-100.0), Some(100.0), false, Some("px"),
        "Horizontal icon offset in canvas pixels."),
    spec!("iconOffsetY", Int, 0, Some(-100.0), Some(100.0), false, Some("px"),
        "Vertical icon offset in canvas pixels."),
    spec!("titleOffsetX", Int, 0, Some(-200.0), Some(200.0), false, Some("px"),
        "Horizontal title offset in canvas pixels."),
    spec!("titleOffsetY", Int, 0, Some(-200.0), Some(200.0), false, Some("px"),
        "Vertical title offset in canvas pixels."),
    spec!("captionOffsetX", Int, 0, Some(-200.0), Some(200.0), false, Some("px"),
        "Horizontal caption offset in canvas pixels."),
    spec!("captionOffsetY", Int, 0, Some(-200.0), Some(200.0), false, Some("px"),
        "Vertical caption offset in canvas pixels."),
    spec!("titleMaxLines", Int, 0, Some(0.0), Some(4.0), false, None,
        "Maximum title lines, 0 = the tile style's default (2 on shard/swatch, 1 elsewhere)."),
    spec!("titleLineSpacing", Number, -1.0, Some(0.0), Some(2.0), true, None,
        "Title line-spacing multiplier, -1 = the tile style's default."),
    spec!("footerRuleInset", Int, -1, Some(0.0), Some(200.0), true, Some("px"),
        "Right inset of the shard footer rule. Auto (-1) reserves the badge width only when showIndexBadge draws the badge; otherwise the rule reaches the card's right edge. 0-200 sets an explicit inset from that same endpoint."),
    spec!("footerRuleThickness", Number, 1.5, Some(0.0), Some(12.0), false, Some("px"),
        "Shard footer-rule thickness in canvas pixels; 0 hides it."),
    spec!("footerRuleColor", ColorToken, "", None, None, false, None,
        "Shard footer-rule colour token or literal; empty uses the style colour."),
    spec!("footerRuleOpacity", Number, 0.227, Some(0.0), Some(1.0), false, None,
        "Shard footer-rule opacity, 0-1."),
    spec!("sideShade", Bool, true, None, None, false, None,
        "Draw the shard card's left-edge side shading. Off removes the shade only; the rest of the card is unchanged."),
    spec!("sideShadeOpacity", Number, 1.0, Some(0.0), Some(1.0), false, None,
        "Peak opacity of the shard card's side shading, 0-1."),
    spec!("sideShadeExtent", Number, 1.0, Some(0.2), Some(1.0), false, None,
        "Fraction of the card width the side shading fades across, 0.2-1. The gradient reaches transparent at that edge, so there is no hard cutoff."),
    spec!("reflection", Bool, true, None, None, false, None,
        "Draw the shard card's floor reflection. Off removes the reflection and keeps the card where it is."),
    spec!("reflectionHeight", Number, -1.0, Some(0.0), Some(0.5), true, None,
        "Reflection height as a fraction of tile height, -1 = fill the space below the card and gap."),
    spec!("reflectionGap", Int, -1, Some(0.0), Some(100.0), true, Some("px"),
        "Gap above the shard reflection in canvas pixels, -1 = automatic."),
    spec!("reflectionOpacity", Number, 1.0, Some(0.0), Some(1.0), false, None,
        "Shard reflection opacity, 0-1."),
    spec!("rim", Bool, true, None, None, false, None,
        "Draw the shard card's top and leading rim light."),
    spec!("rimOpacity", Number, 1.0, Some(0.0), Some(1.0), false, None,
        "Shard rim-light opacity, 0-1."),
    spec!("watermark", Bool, true, None, None, false, None,
        "Draw the shard card's tilted name watermark."),
    spec!("watermarkOpacity", Number, 1.0, Some(0.0), Some(1.0), false, None,
        "Watermark opacity relative to its faint default, 0-1."),
    spec!("watermarkAngle", Number, -14.0, Some(-180.0), Some(180.0), false, Some("°"),
        "Watermark rotation in degrees."),
    spec!("watermarkSize", Number, 0.34, Some(0.05), Some(1.0), false, None,
        "Watermark text size as a fraction of card height."),
    spec!("watermarkX", Number, 0.12, Some(-0.5), Some(1.5), false, None,
        "Watermark x position as a fraction of card width."),
    spec!("watermarkY", Number, 0.72, Some(-0.5), Some(1.5), false, None,
        "Watermark y position as a fraction of card height."),
    spec!("hexOrnament", Bool, true, None, None, false, None,
        "Draw the shard card's hexagon ornament."),
    spec!("hexOpacity", Number, 1.0, Some(0.0), Some(1.0), false, None,
        "Hexagon ornament opacity relative to its faint default, 0-1."),
    spec!("hexColor", ColorToken, "", None, None, false, None,
        "Hexagon ornament colour token or literal; empty uses the style colour."),
    spec!("hexSize", Number, 0.085, Some(0.02), Some(0.3), false, None,
        "Hexagon radius as a fraction of card height."),
    spec!("art", Bool, true, None, None, false, None,
        "Draw the shard card's key art (banner, or the icon fallback)."),
    spec!("artHeight", Number, 0.6, Some(0.0), Some(1.0), false, None,
        "Key-art height as a fraction of card height."),
    spec!("artOpacity", Number, 1.0, Some(0.0), Some(1.0), false, None,
        "Key-art opacity, 0-1."),
    spec!("artDissolve", Number, 1.0, Some(0.0), Some(1.0), false, None,
        "How strongly key art dissolves into the card body, 0 = none, 1 = full."),
    spec!("titleShadow", Bool, true, None, None, false, None,
        "Draw the shard title's drop shadow."),
    spec!("titleShadowOpacity", Number, 1.0, Some(0.0), Some(1.0), false, None,
        "Shard title-shadow opacity, 0-1."),
    spec!("iconFrame", Bool, false, None, None, false, None,
        "Draw a keyline frame around the app's foot icon on a shard card."),
];

fn error(widget: &str, spec: &Spec, value: &Value) -> String {
    let range = match (spec.min, spec.max) {
        (Some(min), Some(max)) if spec.auto => {
            format!("-1 for auto or {min} to {max}")
        }
        (Some(min), Some(max)) => format!("{min} to {max}"),
        _ => "a valid value".to_string(),
    };
    format!(
        "{widget} props.{}: use {range} ({}), got {value}. Nothing was changed.",
        spec.name,
        spec.kind.wire()
    )
}

/// Validates one typed card control. Absent or null keeps the default.
fn check(widget: &str, spec: &Spec, props: &Value) -> Result<(), String> {
    let value = match props.get(spec.name) {
        None | Some(Value::Null) => return Ok(()),
        Some(value) => value,
    };
    match spec.kind {
        Kind::Bool => {
            if !value.is_boolean() {
                return Err(error(widget, spec, value));
            }
        }
        Kind::ColorToken | Kind::Text => {
            if !value.is_string() {
                return Err(error(widget, spec, value));
            }
        }
        Kind::Int | Kind::Number => {
            let Some(number) = value.as_f64().filter(|number| number.is_finite()) else {
                return Err(error(widget, spec, value));
            };
            if spec.kind == Kind::Int && number.fract() != 0.0 {
                return Err(error(widget, spec, value));
            }
            if spec.auto && number == -1.0 {
                return Ok(());
            }
            if spec.min.is_some_and(|min| number < min)
                || spec.max.is_some_and(|max| number > max)
            {
                return Err(error(widget, spec, value));
            }
        }
    }
    Ok(())
}

/// Rejects an invalid card control on every `applist` and `dock` widget.
pub fn validate(document: &Value) -> Result<(), String> {
    for surface in ["home", "screensaver"] {
        for widget in document["surfaces"][surface]["widgets"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let kind = widget["type"].as_str().unwrap_or("");
            if !WIDGETS.contains(&kind) {
                continue;
            }
            let at = format!("{surface}/{}", widget["id"].as_str().unwrap_or(kind));
            let props = &widget["props"];
            for spec in SPECS {
                check(&at, spec, props)?;
            }
        }
    }
    Ok(())
}

/// MCP discovery fragment: every card control, its default, range and units.
pub fn reference() -> Value {
    let mut props = Map::new();
    for spec in SPECS {
        let mut entry = Map::new();
        entry.insert("kind".into(), json!(spec.kind.wire()));
        entry.insert("default".into(), spec.default.to_json());
        if let Some(min) = spec.min {
            entry.insert("min".into(), json!(min));
        }
        if let Some(max) = spec.max {
            entry.insert("max".into(), json!(max));
        }
        if spec.auto {
            entry.insert("auto".into(), json!(-1));
        }
        if let Some(unit) = spec.unit {
            entry.insert("unit".into(), json!(unit));
        }
        entry.insert("description".into(), json!(spec.description));
        props.insert(spec.name.into(), Value::Object(entry));
    }
    json!({
        "widgets": WIDGETS,
        "scope": "purely visual: an existing owner-enabled visual-mode grant may set these; they need no new grant and change no data, action, asset or device capability",
        "tile": "shard (icon/title controls also apply to the other tile styles)",
        "props": props,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(widgets: Value) -> Value {
        json!({
            "surfaces": {
                "home": {"widgets": widgets},
                "screensaver": {"widgets": []},
            }
        })
    }

    fn accepts(name: &str, value: Value) -> bool {
        let document = doc(json!([{"id": "apps", "type": "applist", "props": {name: value}}]));
        validate(&document).is_ok()
    }

    #[test]
    fn absent_and_null_keep_every_default() {
        let empty = doc(json!([{"id": "apps", "type": "dock", "props": {}}]));
        assert!(validate(&empty).is_ok());
        for spec in SPECS {
            let document = doc(json!([{
                "id": "apps",
                "type": "dock",
                "props": {spec.name: Value::Null}
            }]));
            assert!(validate(&document).is_ok(), "{}", spec.name);
        }
    }

    #[test]
    fn every_default_is_accepted_and_ranges_are_fail_closed() {
        for spec in SPECS {
            let default = spec.default.to_json();
            assert!(accepts(spec.name, default.clone()), "default {}", spec.name);
            let (Some(min), Some(max)) = (spec.min, spec.max) else {
                continue;
            };
            let below = if spec.kind == Kind::Int { min - 1.0 } else { min - 0.1 };
            if !(spec.auto && below == -1.0) {
                assert!(!accepts(spec.name, json!(below)), "below {}", spec.name);
            }
            let above = if spec.kind == Kind::Int { max + 1.0 } else { max + 0.1 };
            assert!(!accepts(spec.name, json!(above)), "above {}", spec.name);
        }
    }

    #[test]
    fn auto_minus_one_is_accepted_only_where_documented() {
        for spec in SPECS.iter().filter(|spec| spec.auto) {
            assert!(accepts(spec.name, json!(-1)), "{}", spec.name);
            if spec.kind == Kind::Number {
                assert!(!accepts(spec.name, json!(-0.5)), "{}", spec.name);
            }
        }
    }

    #[test]
    fn wrong_json_types_are_rejected() {
        assert!(!accepts("showIcon", json!("false")));
        assert!(!accepts("showTitle", json!(0)));
        assert!(!accepts("titleSize", json!("20")));
        assert!(!accepts("titleMaxLines", json!(1.5)));
        assert!(!accepts("footerRuleColor", json!(3)));
        assert!(!accepts("tileCaption", json!(false)));
        assert!(accepts("sideShade", json!(false)));
    }

    #[test]
    fn validate_checks_both_widgets_and_surfaces() {
        for kind in WIDGETS {
            let bad = doc(json!([{"id": "apps", "type": kind, "props": {"rimOpacity": 2}}]));
            assert!(validate(&bad).is_err(), "{kind}");
        }
        let other = doc(json!([{"id": "t", "type": "text", "props": {"rimOpacity": 2}}]));
        assert!(validate(&other).is_ok());
        let screensaver = json!({
            "surfaces": {
                "home": {"widgets": []},
                "screensaver": {"widgets": [{"id": "apps", "type": "applist", "props": {"artHeight": 2}}]},
            }
        });
        assert!(validate(&screensaver).is_err());
    }

    #[test]
    fn reference_exposes_every_typed_control_and_scope() {
        let reference = reference();
        assert_eq!(reference["widgets"], json!(["applist", "dock"]));
        assert!(reference["scope"].as_str().unwrap().contains("no new grant"));
        let props = reference["props"].as_object().unwrap();
        assert_eq!(props.len(), SPECS.len());
        for spec in SPECS {
            let entry = &props[spec.name];
            assert_eq!(entry["kind"], json!(spec.kind.wire()), "{}", spec.name);
            assert_eq!(entry["default"], spec.default.to_json(), "{}", spec.name);
            if let Some(min) = spec.min {
                assert_eq!(entry["min"], json!(min), "{}", spec.name);
            }
            if let Some(max) = spec.max {
                assert_eq!(entry["max"], json!(max), "{}", spec.name);
            }
            if spec.auto {
                assert_eq!(entry["auto"], json!(-1), "{}", spec.name);
            }
            assert!(entry["description"].as_str().unwrap().len() > 20, "{}", spec.name);
        }
        assert_eq!(props["footerRuleInset"]["default"], json!(-1));
        assert_eq!(props["footerRuleInset"]["auto"], json!(-1));
        assert_eq!(props["footerRuleInset"]["max"], json!(200.0));
        assert_eq!(props["sideShade"]["default"], json!(true));
        assert_eq!(props["sideShadeOpacity"]["default"], json!(1.0));
        assert_eq!(props["sideShadeExtent"]["default"], json!(1.0));
        assert_eq!(props["footerRuleColor"]["kind"], json!("colorToken"));
    }

    #[test]
    fn bad_values_name_the_widget_property() {
        let bad = doc(json!([{"id": "apps", "type": "applist", "props": {"watermarkAngle": 999}}]));
        let error = validate(&bad).expect_err("out of range");
        assert!(error.contains("props.watermarkAngle"), "{error}");
        assert!(error.contains("Nothing was changed"), "{error}");
    }
}
