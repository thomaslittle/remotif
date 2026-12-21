//! Original native Home choices inspired by community launcher projects.
//! These are patches for Remotif's installed Android renderer, not imported themes.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommunityPreset {
    pub name: &'static str,
    pub mood: &'static str,
    pub home: &'static str,
    pub backdrop: &'static str,
    pub source_name: &'static str,
    pub source_url: &'static str,
    pub provenance: &'static str,
}

pub const PRESETS: [CommunityPreset; 3] = [
    CommunityPreset {
        name: "Quiet Shelf",
        mood: "A clean, app-first home with a deep ink palette and no distractions.",
        home: "#101820",
        backdrop: "#101820FF",
        source_name: "CleanYourTV",
        source_url: "https://github.com/Gathin23/cleanyourtv",
        provenance: "Inspired by its clean, app-first home-screen direction. Original Remotif colors; no theme files or assets copied.",
    },
    CommunityPreset {
        name: "Evening Glass",
        mood: "A warm dark home with a single calm line and the clock kept close.",
        home: "#211B18",
        backdrop: "#211B18FF",
        source_name: "Free My TV",
        source_url: "https://github.com/simbasjungles/free-my-tv",
        provenance: "Inspired by its calm home and coordinated screensaver. The adaptive sunset behavior and artwork are not included.",
    },
    CommunityPreset {
        name: "Gallery Night",
        mood: "A quiet charcoal canvas with the clock tucked away so the apps lead.",
        home: "#17191D",
        backdrop: "#17191DFF",
        source_name: "CleanFrame",
        source_url: "https://github.com/nthnclrk/CleanFrame",
        provenance: "Inspired by its restrained, art-first presentation. This does not add Tizen control or art assets.",
    },
];

pub fn get(index: usize) -> Option<&'static CommunityPreset> {
    PRESETS.get(index)
}

pub fn layout(preset: &CommunityPreset) -> tvadb::home::Layout {
    let (show_quote, quote, quote_by, show_clock) = match preset.name {
        "Quiet Shelf" => (
            Some(false),
            Some("Fewer things, better chosen.".into()),
            Some("Remotif".into()),
            Some(true),
        ),
        "Evening Glass" => (
            Some(true),
            Some("The evening is a room you can rearrange.".into()),
            Some("Remotif".into()),
            Some(true),
        ),
        _ => (
            Some(false),
            Some("Leave room for the picture.".into()),
            Some("Remotif".into()),
            Some(false),
        ),
    };
    tvadb::home::Layout {
        dock: None,
        home_color: Some(preset.home.into()),
        backdrop_source: Some("solid".into()),
        backdrop_color: Some(preset.backdrop.into()),
        show_quote,
        quote,
        quote_by,
        show_clock,
        cards: None,
        weather: None,
    }
}
