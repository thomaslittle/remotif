//! Live launcher settings accepted by both the native launcher and MCP.
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

// Omitted fields are patches; explicit nulls are invalid in the Java launcher too.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Layout {
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub dock: Option<Vec<String>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub home_color: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub backdrop_source: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub backdrop_color: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub show_quote: Option<bool>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub quote: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub quote_by: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub show_clock: Option<bool>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub cards: Option<Vec<Card>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub weather: Option<Weather>,
}

/// Optional live Open-Meteo settings. Omission retains the launcher's compiled defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weather {
    pub enabled: bool,
    pub latitude: f64,
    pub longitude: f64,
    pub place: String,
    pub units: String,
}

/// Static native Home cards, separate from shared theme-document widget nodes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub id: String,
    pub title: String,
    pub text: String,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub background: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub color: Option<String>,
}

impl Layout {
    pub fn validate(&self) -> Result<(), String> {
        if let Some(apps) = &self.dock {
            if apps.is_empty() || apps.len() > 8 || apps.iter().any(|p| !package(p)) {
                return Err("Dock needs 1–8 Android package IDs.".into());
            }
        }
        for (value, alpha) in [(&self.home_color, false), (&self.backdrop_color, true)] {
            if value.as_ref().is_some_and(|value| !color(value, alpha)) {
                return Err(
                    "Use colors like #10243F (backdropColor also accepts alpha-last #RRGGBBAA)."
                        .into(),
                );
            }
        }
        if self
            .backdrop_source
            .as_deref()
            .is_some_and(|s| !["solid", "nasa", "urls", "feed", "folder", "image"].contains(&s))
        {
            return Err("Unknown backdrop source. Custom sources use existing compiled launcher source settings.".into());
        }
        for (value, limit) in [(&self.quote, 80), (&self.quote_by, 40)] {
            if value.as_ref().is_some_and(|s| !text(s, limit)) {
                return Err("Quote text is limited to 80 characters and attribution to 40, without control characters.".into());
            }
        }
        if let Some(cards) = &self.cards {
            if cards.len() > 3 {
                return Err("Home supports at most three static cards.".into());
            }
            let mut ids = std::collections::HashSet::new();
            for card in cards {
                if card.id.len() > 40 || !slug(&card.id) || !ids.insert(&card.id) {
                    return Err(
                        "Card IDs must be unique lowercase slugs of at most 40 characters.".into(),
                    );
                }
                if !text(&card.title, 40) || !text(&card.text, 160) {
                    return Err("Card titles allow 40 characters and text 160; control characters are not allowed.".into());
                }
                if [&card.background, &card.color]
                    .into_iter()
                    .flatten()
                    .any(|s| !color(s, false))
                {
                    return Err("Card colors must use #RRGGBB.".into());
                }
            }
        }
        if let Some(weather) = &self.weather {
            if !weather.latitude.is_finite()
                || !(-90.0..=90.0).contains(&weather.latitude)
                || !weather.longitude.is_finite()
                || !(-180.0..=180.0).contains(&weather.longitude)
                || !text(&weather.place, 60)
                || weather.place.trim().is_empty()
                || !["celsius", "fahrenheit"].contains(&weather.units.as_str())
            {
                return Err("Weather needs valid coordinates, a place label of 1–60 characters, and celsius or fahrenheit units.".into());
            }
        }
        Ok(())
    }

    pub fn schema() -> Value {
        json!({"type":"object","additionalProperties":false,"properties":{
            "dock":{"type":"array","minItems":1,"maxItems":8,"items":{"type":"string","maxLength":200,"pattern":"^[a-zA-Z][a-zA-Z0-9_]*(\\.[a-zA-Z][a-zA-Z0-9_]*)+$","description":"Installed Android package ID"}},
            "homeColor":{"type":"string","pattern":"^#[0-9A-Fa-f]{6}$"},
            "backdropSource":{"type":"string","enum":["solid","nasa","urls","feed","folder","image"],"description":"Custom sources use existing compiled launcher source settings; no new URL or path is supplied."},
            "backdropColor":{"type":"string","pattern":"^#[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?$"},
            "showQuote":{"type":"boolean"},
            "quote":{"type":"string","maxLength":80,"pattern":"^[^\\u0000-\\u001F\\u007F-\\u009F]*$"},
            "quoteBy":{"type":"string","maxLength":40,"pattern":"^[^\\u0000-\\u001F\\u007F-\\u009F]*$"},
            "showClock":{"type":"boolean","description":"Show the existing Home greeting, clock and date region. False also hides the optional module clock."},
            "weather":{"type":"object","additionalProperties":false,"required":["enabled","latitude","longitude","place","units"],"description":"Optional Open-Meteo current weather settings. Omit to keep the compiled launcher defaults.","properties":{"enabled":{"type":"boolean"},"latitude":{"type":"number","minimum":-90,"maximum":90},"longitude":{"type":"number","minimum":-180,"maximum":180},"place":{"type":"string","minLength":1,"maxLength":60,"pattern":"^[^\\u0000-\\u001F\\u007F-\\u009F]+$"},"units":{"type":"string","enum":["celsius","fahrenheit"]}}},
            "cards":{"type":"array","maxItems":3,"description":"Static informational cards with unique IDs. Empty array clears custom cards. No live feeds or code. Text lengths use UTF-16 units, matching Android.","items":{
                "type":"object","additionalProperties":false,"required":["id","title","text"],"properties":{
                    "id":{"type":"string","maxLength":40,"pattern":"^[a-z][a-z0-9]*(-[a-z0-9]+)*$"},
                    "title":{"type":"string","maxLength":40,"pattern":"^[^\\u0000-\\u001F\\u007F-\\u009F]*$"},
                    "text":{"type":"string","maxLength":160,"pattern":"^[^\\u0000-\\u001F\\u007F-\\u009F]*$"},
                    "background":{"type":"string","pattern":"^#[0-9A-Fa-f]{6}$"},
                    "color":{"type":"string","pattern":"^#[0-9A-Fa-f]{6}$"}
                }
            }}
        }})
    }
}

fn color(value: &str, alpha: bool) -> bool {
    (value.len() == 7 || alpha && value.len() == 9)
        && value.starts_with('#')
        && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
fn text(value: &str, limit: usize) -> bool {
    value.encode_utf16().count() <= limit && !value.chars().any(char::is_control)
}
fn slug(value: &str) -> bool {
    value.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && value.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}
fn package(value: &str) -> bool {
    value.len() <= 200
        && value.contains('.')
        && value.split('.').all(|part| {
            part.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}
