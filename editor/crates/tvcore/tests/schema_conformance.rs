mod common;

use std::fs;

use serde_json::Value;

fn load_json(path: std::path::PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("read json fixture")).expect("parse json")
}

#[test]
fn example_document_conforms_to_schema() {
    let schema = load_json(common::repo_root().join("schema/theme.schema.json"));
    let document = load_json(common::repo_root().join("schema/fixtures/documents/example.json"));
    let validator = jsonschema::validator_for(&schema).expect("valid schema");
    assert!(validator.is_valid(&document));
}

#[test]
fn document_without_surfaces_is_rejected() {
    let schema = load_json(common::repo_root().join("schema/theme.schema.json"));
    let document = load_json(
        common::repo_root().join("schema/fixtures/documents/invalid-missing-surfaces.json"),
    );
    let validator = jsonschema::validator_for(&schema).expect("valid schema");
    assert!(!validator.is_valid(&document));
}
