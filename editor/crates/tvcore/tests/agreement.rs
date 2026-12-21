mod common;

use std::{collections::BTreeSet, fs};

use serde_json::Value;

#[test]
fn fixture_corpus_is_complete_and_shared() {
    let root = common::repo_root();
    let mut spec_types = BTreeSet::new();
    for (suite, expected_names) in [
        (
            "geometry",
            vec![
                "identity",
                "fractional",
                "half-away",
                "min-size",
                "defaults-rect",
            ],
        ),
        ("focus", vec!["grid", "tie", "none", "overrides"]),
        ("specs", vec!["expected-specs"]),
    ] {
        let mut names = BTreeSet::new();
        for entry in
            fs::read_dir(root.join("schema/fixtures").join(suite)).expect("read fixture directory")
        {
            let path = entry.expect("read fixture entry").path();
            if !path.is_file() || path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let fixture: Value =
                serde_json::from_str(&fs::read_to_string(&path).expect("read fixture JSON"))
                    .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()));
            if suite == "specs" {
                let expected = fixture.as_object().expect("spec expectation object");
                assert!(
                    !expected.is_empty(),
                    "{}: empty expectation",
                    path.display()
                );
                spec_types.extend(expected.keys().cloned());
            } else {
                let expected = fixture["expected"].as_array().expect("expectation array");
                assert!(
                    !expected.is_empty(),
                    "{}: empty expectation",
                    path.display()
                );
            }
            names.insert(path.file_stem().unwrap().to_str().unwrap().to_owned());
        }
        assert_eq!(
            names,
            expected_names.into_iter().map(str::to_owned).collect(),
            "{suite}: exact fixture names"
        );
    }

    let widget_files: BTreeSet<_> = fs::read_dir(root.join("schema/widgets"))
        .expect("read widget specifications")
        .map(|entry| entry.expect("read widget entry").path())
        .filter(|path| {
            path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("json")
        })
        .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        widget_files.len(),
        29,
        "the corpus has twenty-nine widget specs"
    );
    assert_eq!(spec_types, widget_files, "expected spec types match files");
}
