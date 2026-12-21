mod common;

use std::{collections::BTreeMap, fs};

use serde::Deserialize;
use serde_json::Value;
use tvcore::{
    doc::{load_document, ThemeDocument},
    geom::{round_half_away, scale_rect, scale_surface, DeviceRect, Dir},
    spec::{load_specs, WidgetSpec},
};

#[derive(Deserialize)]
struct Device {
    width: i32,
    // Fixture metadata only: geometry intentionally consumes width alone.
    #[serde(rename = "height")]
    _height: i32,
}

#[derive(Deserialize)]
struct Expected {
    id: String,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

impl Expected {
    fn rect(&self) -> DeviceRect {
        DeviceRect {
            left: self.left,
            top: self.top,
            width: self.width,
            height: self.height,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReferencedCase {
    device: Device,
    document_fixture: String,
    expected: Vec<Expected>,
}

#[derive(Deserialize)]
struct Fixture {
    name: String,
    device: Device,
    document: Value,
    expected: Vec<Expected>,
    #[serde(default)]
    cases: BTreeMap<String, ReferencedCase>,
}

fn assert_rects(
    doc: &ThemeDocument,
    device: &Device,
    specs: &BTreeMap<String, WidgetSpec>,
    expected: &[Expected],
    name: &str,
) {
    let actual = scale_surface(doc, "home", device.width, specs);
    assert_eq!(actual.len(), expected.len(), "{name}: all widgets placed");
    assert_eq!(doc.widgets("home").len(), expected.len(), "{name}");

    // BTreeMap sorts keys; retrieve by the explicit document order used by focus.
    for (widget, expected) in doc.widgets("home").iter().zip(expected) {
        assert_eq!(widget.id, expected.id, "{name}: document order");
        assert_eq!(actual[&widget.id], expected.rect(), "{name}: {}", widget.id);

        let (min_width, min_height) = specs
            .get(&widget.type_name)
            .map(|spec| (spec.min_width, spec.min_height))
            .unwrap_or((1, 1));
        assert_eq!(
            scale_rect(
                widget.resolved_rect(specs),
                device.width,
                min_width,
                min_height
            ),
            expected.rect(),
            "{name}: scale_rect {}",
            widget.id
        );
    }
}

#[test]
fn every_geometry_fixture_matches_its_expected_rects() {
    let specs = load_specs(&common::repo_root().join("schema/widgets")).expect("load specs");
    let dir = common::repo_root().join("schema/fixtures/geometry");
    let mut paths: Vec<_> = fs::read_dir(dir)
        .expect("read geometry fixtures")
        .map(|entry| entry.expect("read fixture entry").path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
        .collect();
    paths.sort();
    assert_eq!(paths.len(), 5, "the shared geometry corpus has five files");

    for path in paths {
        let fixture: Fixture =
            serde_json::from_str(&fs::read_to_string(&path).expect("read fixture"))
                .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()));
        let doc = load_document(&fixture.document.to_string()).expect("load nested document");
        assert_rects(
            &doc,
            &fixture.device,
            &specs,
            &fixture.expected,
            &fixture.name,
        );

        // Visibility does not affect placement; filtering belongs to callers.
        let mut hidden = doc.clone();
        for widget in &mut hidden
            .surfaces
            .get_mut("home")
            .expect("home surface")
            .widgets
        {
            widget.visible = false;
        }
        assert_rects(
            &hidden,
            &fixture.device,
            &specs,
            &fixture.expected,
            &fixture.name,
        );
    }
}

#[test]
fn rounding_is_half_away_from_zero() {
    assert_eq!(round_half_away(2.5), 3);
    assert_eq!(round_half_away(-52.5), -53);
    assert_eq!(round_half_away(2.4), 2);
    assert_eq!(round_half_away(-2.4), -2);
}

#[test]
fn an_unknown_type_scales_with_a_one_unit_minimum() {
    let specs = load_specs(&common::repo_root().join("schema/widgets")).expect("load specs");
    let fixture: Fixture = serde_json::from_str(
        &fs::read_to_string(
            common::repo_root().join("schema/fixtures/geometry/defaults-rect.json"),
        )
        .expect("read defaults fixture"),
    )
    .expect("parse defaults fixture");
    let case = &fixture.cases["unknown-type"];
    let document_path = common::repo_root()
        .join("schema/fixtures")
        .join(&case.document_fixture);
    let doc =
        load_document(&fs::read_to_string(document_path).expect("read original unknown document"))
            .expect("load original unknown document");
    assert_rects(&doc, &case.device, &specs, &case.expected, "unknown-type");
}

#[test]
fn directions_use_lowercase_wire_names() {
    for (dir, wire) in [
        (Dir::Left, "\"left\""),
        (Dir::Right, "\"right\""),
        (Dir::Up, "\"up\""),
        (Dir::Down, "\"down\""),
    ] {
        assert_eq!(
            serde_json::to_string(&dir).expect("serialize direction"),
            wire
        );
        assert_eq!(
            serde_json::from_str::<Dir>(wire).expect("parse direction"),
            dir
        );
    }
}
