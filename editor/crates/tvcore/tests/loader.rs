mod common;

use serde_json::Value;

use tvcore::doc::{load_document, Rect, ThemeDocument};
use tvcore::spec::load_specs;

fn load(name: &str) -> ThemeDocument {
    let path = common::repo_root()
        .join("schema/fixtures/documents")
        .join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    load_document(&text).unwrap_or_else(|error| panic!("load {}: {error}", path.display()))
}

#[test]
fn missing_rect_defaults_to_minimum_size_at_origin() {
    let specs = load_specs(&common::repo_root().join("schema/widgets")).expect("load specs");
    let doc = load("defaults-rect.json");
    let widgets = doc.widgets("home");
    let path = common::repo_root().join("schema/fixtures/loader/expected-default-rects.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let expected: std::collections::BTreeMap<String, Rect> =
        serde_json::from_str(&text).expect("parse expected default rectangles");

    assert_eq!(widgets[0].resolved_rect(&specs), expected["text"]);
    assert_eq!(widgets[1].resolved_rect(&specs), expected["clock"]);
}

#[test]
fn unset_flags_default_to_visible_unfocused_unlocked_unscoped() {
    let doc = load("defaults-rect.json");
    let node = &doc.widgets("home")[0];

    assert!(node.visible);
    assert!(!node.focusable);
    assert!(!node.focus_scope);
    assert_eq!(node.axis, None);
    assert!(!node.locked);
    assert_eq!(node.z, 0);
}

#[test]
fn unknown_widget_type_is_preserved_not_rejected() {
    let doc = load("unknown-type.json");
    let widgets = doc.widgets("home");

    assert_eq!(widgets[0].type_name, "hologram");
    assert_eq!(widgets[0].props["beamWidth"], 42);
}

#[test]
fn unknown_props_and_style_keys_survive_a_round_trip() {
    let doc = load("unknown-props.json");
    let text = serde_json::to_string(&doc).expect("serialise document");
    let json: Value = serde_json::from_str(&text).expect("parse serialised document");
    let node = &json["surfaces"]["home"]["widgets"][0];

    assert_eq!(node["props"]["futureKnob"], true);
    assert_eq!(node["style"]["shadow"], "hard");
}

#[test]
fn unknown_root_surface_and_widget_keys_survive_a_round_trip() {
    let doc = load_document(
        r#"{
        "schemaVersion": 1,
        "rootKey": { "enabled": true, "version": 42 },
        "surfaces": { "home": {
            "surfaceKey": ["future", 7, false],
            "widgets": [{ "id": "t", "type": "text", "customWidgetKey": "untouched" }]
        } }
    }"#,
    )
    .expect("load document with unknown keys");
    let text = serde_json::to_string(&doc).expect("serialise document");
    let json: Value = serde_json::from_str(&text).expect("parse serialised document");

    assert_eq!(
        json["rootKey"],
        serde_json::json!({ "enabled": true, "version": 42 })
    );
    assert_eq!(
        json["surfaces"]["home"]["surfaceKey"],
        serde_json::json!(["future", 7, false])
    );
    assert_eq!(
        json["surfaces"]["home"]["widgets"][0]["customWidgetKey"],
        "untouched"
    );
}

#[test]
fn colour_tokens_resolve_by_field_with_a_documented_fallback() {
    let doc = load("tokens.json");

    assert_eq!(doc.theme.resolve_color("#FF0000FF"), "#FF0000FF");
    assert_eq!(doc.theme.resolve_color("accent"), "#7DD3FCFF");
    assert_eq!(doc.theme.resolve_color("no.such.token"), "#FFFFFFFF");
}

#[test]
fn font_tokens_resolve_by_field_with_a_documented_fallback() {
    let doc = load("tokens.json");

    assert_eq!(doc.theme.resolve_font("display"), "Outfit");
    assert_eq!(doc.theme.resolve_font("no-such-font"), "sans-serif");
}
