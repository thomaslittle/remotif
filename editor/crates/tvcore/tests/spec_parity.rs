#![recursion_limit = "256"]

mod common;

use serde_json::{json, Value};

use tvcore::spec::{defaults, load_specs, normalize};

#[test]
fn every_spec_file_loads_and_matches_the_golden_dump() {
    let specs = load_specs(&common::repo_root().join("schema/widgets")).expect("load specs");
    let expected: Value = serde_json::from_str(
        &std::fs::read_to_string(
            common::repo_root().join("schema/fixtures/specs/expected-specs.json"),
        )
        .expect("read golden dump"),
    )
    .expect("parse golden dump");

    assert_eq!(normalize(&specs), expected);
}

#[test]
fn defaults_returns_every_declared_property() {
    let specs = load_specs(&common::repo_root().join("schema/widgets")).expect("load specs");
    let dock = specs.get("dock").expect("dock spec");

    assert_eq!(
        defaults(dock),
        json!({
            "apps": [],
            "showAll": false,
            "limit": 0,
            "columns": 0,
            "tileStyle": "banner",
            "spacing": 28,
            "iconSize": 64,
            "palette": [],
            "bodyOpacity": 1.0,
            "backdropBlur": 0.0,
            "tileCaption": "",
            "iconFrame": false,
            "showIcon": true,
            "showTitle": true,
            "showIndexBadge": true,
            "titleSize": 0,
            "captionSize": 0,
            "iconOffsetX": 0,
            "iconOffsetY": 0,
            "titleOffsetX": 0,
            "titleOffsetY": 0,
            "captionOffsetX": 0,
            "captionOffsetY": 0,
            "titleMaxLines": 0,
            "titleLineSpacing": -1,
            "footerRuleInset": -1,
            "footerRuleThickness": 1.5,
            "footerRuleColor": "",
            "footerRuleOpacity": 0.227,
            "sideShade": true,
            "sideShadeOpacity": 1.0,
            "sideShadeExtent": 1.0,
            "reflection": true,
            "reflectionHeight": -1,
            "reflectionGap": -1,
            "reflectionOpacity": 1.0,
            "rim": true,
            "rimOpacity": 1.0,
            "watermark": true,
            "watermarkOpacity": 1.0,
            "watermarkAngle": -14,
            "watermarkSize": 0.34,
            "watermarkX": 0.12,
            "watermarkY": 0.72,
            "hexOrnament": true,
            "hexOpacity": 1.0,
            "hexColor": "",
            "hexSize": 0.085,
            "art": true,
            "artHeight": 0.6,
            "artOpacity": 1.0,
            "artDissolve": 1.0,
            "titleShadow": true,
            "titleShadowOpacity": 1.0,
        })
        .as_object()
        .cloned()
        .expect("object")
    );
}

#[test]
fn quote_spec_resolves_to_a_static_unfocused_text_card() {
    let specs = load_specs(&common::repo_root().join("schema/widgets")).expect("load specs");
    let quote = specs.get("quote").expect("quote spec");

    assert_eq!((quote.min_width, quote.min_height), (320, 120));
    assert!(!quote.focusable);
    assert!(!quote.focus_scope);
    assert_eq!(quote.axis, None);
    assert_eq!(
        defaults(quote),
        json!({"text": "Your quote goes here.", "attribution": ""})
            .as_object()
            .cloned()
            .expect("object")
    );
}
