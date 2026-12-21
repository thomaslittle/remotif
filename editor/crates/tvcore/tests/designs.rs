//! Built-in launcher designs (`schema/designs/`) must stay loadable, bounded and well-formed.
mod common;

use std::collections::BTreeSet;

use tvcore::doc::load_document;
use tvcore::spec::load_specs;

const FAMILIES: [&str; 23] = [
    "Outfit",
    "Anton",
    "Archivo Black",
    "Montserrat",
    "Oswald",
    "League Spartan",
    "Barlow Condensed",
    "Lilita One",
    "Jaro",
    "Geist",
    "Instrument Serif",
    "Rethink Sans",
    "Inter",
    "Poppins",
    "Fraunces",
    "IBM Plex Mono",
    "Space Grotesk",
    "JetBrains Mono",
    "Bebas Neue",
    "Bricolage Grotesque",
    "Syne",
    "Cormorant Garamond",
    "Unbounded",
];
const MAX_BYTES: usize = 49_152;

fn designs() -> Vec<(String, String)> {
    let dir = common::repo_root().join("schema/designs");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("designs dir")
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|path| {
            (
                path.file_stem().unwrap().to_string_lossy().into_owned(),
                std::fs::read_to_string(&path).unwrap(),
            )
        })
        .collect()
}

#[test]
fn built_in_designs_load_with_known_widgets_fonts_and_tokens() {
    let specs = load_specs(&common::repo_root().join("schema/widgets")).expect("specs");
    let all = designs();
    assert_eq!(all.len(), 21, "twenty-one built-in designs");
    let mut names = BTreeSet::new();
    for (stem, json) in &all {
        let compact =
            serde_json::to_vec(&serde_json::from_str::<serde_json::Value>(json).unwrap()).unwrap();
        assert!(
            compact.len() <= MAX_BYTES,
            "{stem} exceeds the transport limit"
        );
        let doc = load_document(json).unwrap_or_else(|e| panic!("{stem}: {e:?}"));
        assert_eq!(
            doc.extra["meta"]["id"],
            stem.as_str(),
            "{stem}: meta.id matches file name"
        );
        assert!(names.insert(doc.extra["meta"]["name"].as_str().unwrap().to_string()));
        for font in doc.theme.fonts.values() {
            assert!(
                FAMILIES.contains(&font.family.as_str()),
                "{stem}: {}",
                font.family
            );
        }
        for color in doc.theme.colors.values() {
            assert!(
                color.len() == 9 && color.starts_with('#'),
                "{stem}: {color}"
            );
        }
        let source_ids: BTreeSet<_> = doc.sources.iter().map(|s| s.id.clone()).collect();
        for surface in ["home", "screensaver"] {
            let surface_doc = doc
                .surface(surface)
                .unwrap_or_else(|| panic!("{stem}: {surface}"));
            let mut ids = BTreeSet::new();
            for widget in &surface_doc.widgets {
                assert!(ids.insert(&widget.id), "{stem}: duplicate {}", widget.id);
                assert!(
                    specs.contains_key(&widget.type_name),
                    "{stem}: no spec for {}",
                    widget.type_name
                );
                let rect = widget.rect.clone().expect("designs place every widget");
                assert!(
                    rect.w > 0 && rect.h > 0,
                    "{stem}: {} has no area",
                    widget.id
                );
                for key in ["font", "font2"] {
                    if let Some(token) = widget.style.get(key).and_then(|v| v.as_str()) {
                        assert!(doc.theme.fonts.contains_key(token), "{stem}: font {token}");
                    }
                }
                for key in ["color", "muted", "accent", "background", "border"] {
                    if let Some(token) = widget.style.get(key).and_then(|v| v.as_str()) {
                        assert!(
                            token.starts_with('#') || doc.theme.colors.contains_key(token),
                            "{stem}: {} color token {token}",
                            widget.id
                        );
                    }
                }
                for key in ["src", "source"] {
                    if let Some(id) = widget.props.get(key).and_then(|v| v.as_str()) {
                        // brand:mark is the launcher-bundled Remotif mark, not a declared source.
                        if widget.type_name != "headlines" && id != "brand:mark" {
                            assert!(source_ids.contains(id), "{stem}: source {id}");
                        }
                    }
                }
            }
            let source = surface_doc
                .extra
                .get("background")
                .and_then(|b| b.get("source"))
                .and_then(|s| s.as_str());
            assert!(
                source.is_some_and(|s| source_ids.contains(s)),
                "{stem}: {surface} background source"
            );
        }
        if let Some(initial) = &doc.focus.initial {
            assert!(
                doc.widgets("home")
                    .iter()
                    .any(|w| &w.id == initial && w.focusable),
                "{stem}: focus.initial {initial} is a focusable home widget"
            );
        }
    }
}
