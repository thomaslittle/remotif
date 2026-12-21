use std::{env, fs, path::PathBuf};
fn main() {
    let path = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../../brand.json");
    println!("cargo:rerun-if-changed={}", path.display());
    let brand: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let mut text = String::new();
    for (key, name) in [
        ("display_name", "DISPLAY_NAME"),
        ("short_id", "SHORT_ID"),
        ("data_folder", "DATA_FOLDER"),
        ("android_application_id", "APPLICATION_ID"),
        ("hook", "HOOK"),
        ("export_headline", "EXPORT_HEADLINE"),
        ("selected_changes_headline", "SELECTED_CHANGES_HEADLINE"),
        ("selected_changes_hook", "SELECTED_CHANGES_HOOK"),
    ] {
        text.push_str(&format!(
            "pub const {name}: &str = {:?};\n",
            brand[key].as_str().unwrap()
        ));
    }
    let legacy = brand["legacy_android_application_ids"]
        .as_array()
        .expect("legacy_android_application_ids")
        .iter()
        .map(|value| format!("{:?}", value.as_str().expect("legacy application id")))
        .collect::<Vec<_>>()
        .join(", ");
    text.push_str(&format!(
        "pub const LEGACY_APPLICATION_IDS: &[&str] = &[{legacy}];\n"
    ));
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("brand.rs"),
        text,
    )
    .unwrap();
}
