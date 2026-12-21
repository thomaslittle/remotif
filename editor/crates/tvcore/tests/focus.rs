mod common;

use std::{collections::BTreeMap, fs};

use serde::Deserialize;
use serde_json::Value;
use tvcore::{
    doc::{load_document, ThemeDocument},
    focus::{focus_target, initial_focus},
    geom::{scale_surface, Dir},
    spec::{load_specs, WidgetSpec},
};

#[derive(Deserialize)]
struct Device {
    width: i32,
}

#[derive(Deserialize)]
struct ExpectedTarget {
    from: String,
    dir: Dir,
    to: Option<String>,
}

#[derive(Deserialize)]
struct CaseExpected {
    initial: Option<String>,
    #[serde(default)]
    targets: Vec<ExpectedTarget>,
}

#[derive(Deserialize)]
struct Case {
    document: Value,
    expected: CaseExpected,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    name: String,
    device: Device,
    document: Value,
    expected: Vec<ExpectedTarget>,
    expected_initial: Option<String>,
    #[serde(default)]
    cases: BTreeMap<String, Case>,
}

fn fixture(name: &str) -> Fixture {
    let path = common::repo_root()
        .join("schema/fixtures/focus")
        .join(format!("{name}.json"));
    serde_json::from_str(&fs::read_to_string(path).expect("read focus fixture"))
        .expect("parse focus fixture")
}

fn assert_targets(
    doc: &ThemeDocument,
    device: &Device,
    specs: &BTreeMap<String, WidgetSpec>,
    expected: &[ExpectedTarget],
    name: &str,
) {
    let rects = scale_surface(doc, "home", device.width, specs);
    // Geometry's keyed map is for lookup; only visible focusable widgets enter
    // the explicit document order used for candidate filtering and tie breaking.
    let order: Vec<_> = doc
        .widgets("home")
        .iter()
        .filter(|widget| widget.visible && widget.focusable)
        .map(|widget| widget.id.clone())
        .collect();
    for target in expected {
        let focused = doc
            .widgets("home")
            .iter()
            .find(|widget| widget.id == target.from)
            .expect("fixture focused widget exists");
        let scope_axis = if focused.focus_scope {
            focused.axis.clone()
        } else {
            None
        };
        assert_eq!(
            focus_target(
                &target.from,
                target.dir,
                scope_axis,
                &rects,
                &order,
                &doc.focus.overrides,
            ),
            target.to,
            "{name}: {} {:?}",
            target.from,
            target.dir
        );
    }
}

#[test]
fn every_focus_fixture_matches_its_expected_target() {
    let specs = load_specs(&common::repo_root().join("schema/widgets")).expect("load specs");
    for name in ["grid", "tie", "none", "overrides"] {
        let fixture = fixture(name);
        let doc = load_document(&fixture.document.to_string()).expect("load fixture document");
        assert_targets(
            &doc,
            &fixture.device,
            &specs,
            &fixture.expected,
            &fixture.name,
        );
    }
}

#[test]
fn initial_focus_prefers_the_named_widget_then_document_order() {
    let fixture = fixture("overrides");
    let doc = load_document(&fixture.document.to_string()).expect("load fixture document");
    assert_eq!(initial_focus(&doc, "home"), fixture.expected_initial);

    let case = &fixture.cases["named-initial"];
    let doc = load_document(&case.document.to_string()).expect("load named-initial document");
    assert_eq!(initial_focus(&doc, "home"), case.expected.initial);
}

#[test]
fn a_focus_scope_is_skipped_by_its_own_axis() {
    let specs = load_specs(&common::repo_root().join("schema/widgets")).expect("load specs");
    let fixture = fixture("overrides");
    let case = &fixture.cases["horizontal-scope"];
    let doc = load_document(&case.document.to_string()).expect("load scope document");
    assert_targets(
        &doc,
        &fixture.device,
        &specs,
        &case.expected.targets,
        "horizontal-scope",
    );
}
