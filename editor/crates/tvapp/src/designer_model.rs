//! Launcher design documents as the desktop Designer edits them (docs/designs.md).
//!
//! The document stays a `serde_json::Value` so keys the Designer does not know
//! survive every edit untouched. Typed accessors read it; every mutation goes
//! through [`Editor::edit`], which records an undo snapshot. Nothing here does
//! I/O except the explicit file helpers at the bottom, which take a directory.
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

pub const CANVAS_W: i32 = 1920;
pub const CANVAS_H: i32 = 1080;
pub const GRID: i32 = 8;
/// A moved widget keeps at least this much of itself on the canvas.
pub const KEEP: i32 = 32;
pub const MIN_SIDE: i32 = 8;
pub const SAFE: i32 = 96;
pub const SURFACES: [&str; 2] = ["home", "screensaver"];
const HISTORY_LIMIT_BYTES: usize = 16 * 1024 * 1024;
const HISTORY_LIMIT_SNAPSHOTS: usize = 256;

/// The bundled families (docs/designs.md → Fonts). Keep this list in sync with the Android registry.
pub const FAMILIES: [&str; 23] = [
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

pub const ENTRANCES: [(&str, &str); 10] = [
    ("none", "Widgets are simply there."),
    ("fade", "Fades in."),
    ("rise", "Rises a little while fading in."),
    ("drop", "Falls in with a small overshoot."),
    ("scale", "Grows from slightly smaller."),
    ("wipe", "Revealed left to right."),
    ("slide", "Slides in from the right."),
    ("blur", "Comes into focus from a soft blur."),
    ("typewriter", "Text appears one character at a time."),
    ("flap", "Characters cycle like a split-flap board."),
];
pub const FOCUS_TYPES: [(&str, &str); 9] = [
    ("lift", "Grows and casts a shadow."),
    ("glow", "A colored outer glow."),
    ("underline", "An animated bar under the item."),
    ("invert", "Swaps fill and ink."),
    ("outline", "A ring in the focus color."),
    ("fill", "An accent bar sweeps behind the label."),
    ("tilt", "A slight 3-D tilt and lift."),
    ("spotlight", "Other items in the widget dim."),
    ("console", "A crisp border, a small lift and a tight shadow, like a game console home."),
];
pub const AMBIENTS: [(&str, &str); 11] = [
    ("none", "A still background."),
    ("kenburns", "Slow pan and zoom of the image."),
    ("drift", "The gradient slowly moves."),
    ("breathe", "The scrim slowly pulses."),
    ("starfield", "Parallax stars."),
    ("grain", "Animated film grain."),
    ("scanlines", "CRT scanlines."),
    ("aurora", "Soft flowing color blobs."),
    ("sky", "Time-of-day sky from the location."),
    ("fireflies", "Soft drifting bokeh."),
    ("shapes", "Shape widgets drift gently."),
];
pub const OVERLAYS: [&str; 6] = [
    "none",
    "grain",
    "scanlines",
    "starfield",
    "fireflies",
    "aurora",
];
pub const LOOPS: [&str; 4] = ["none", "spin", "float", "pulse"];
pub const SOURCE_TYPES: [(&str, &str); 8] = [
    ("nasa", "NASA picture of the day, with search fallback"),
    ("wikimedia", "Wikimedia Commons picture of the day"),
    ("urls", "Rotate your own image links"),
    ("feed", "Images from an RSS, Atom or JSON feed"),
    ("image", "One image link"),
    ("solid", "A flat color"),
    ("gradient", "A linear gradient"),
    ("sky", "Sky that follows the real sun"),
];
pub const FITS: [&str; 3] = ["cover", "contain", "tile"];
pub const GRADIENTS: [&str; 5] = ["none", "bottom", "top", "left", "radial"];
pub const ALIGNS: [&str; 3] = ["start", "center", "end"];
pub const VALIGNS: [&str; 3] = ["top", "center", "bottom"];

// ---------------------------------------------------------------- widget specs

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Int,
    Double,
    Str,
    Enum,
    ColorToken,
    FontToken,
    IdList,
    StrList,
}

#[derive(Clone, Debug)]
pub struct PropSpec {
    pub name: String,
    pub kind: Kind,
    pub values: Vec<String>,
    pub default: Value,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Spec {
    pub type_name: String,
    pub title: String,
    pub min_w: i32,
    pub min_h: i32,
    pub focusable: bool,
    pub focus_scope: bool,
    pub props: Vec<PropSpec>,
}

const SPEC_FILES: [&str; 28] = [
    include_str!("../../../../schema/widgets/clock.json"),
    include_str!("../../../../schema/widgets/date.json"),
    include_str!("../../../../schema/widgets/greeting.json"),
    include_str!("../../../../schema/widgets/text.json"),
    include_str!("../../../../schema/widgets/quote.json"),
    include_str!("../../../../schema/widgets/divider.json"),
    include_str!("../../../../schema/widgets/shape.json"),
    include_str!("../../../../schema/widgets/image.json"),
    include_str!("../../../../schema/widgets/caption.json"),
    include_str!("../../../../schema/widgets/dock.json"),
    include_str!("../../../../schema/widgets/applist.json"),
    include_str!("../../../../schema/widgets/system.json"),
    include_str!("../../../../schema/widgets/weather.json"),
    include_str!("../../../../schema/widgets/forecast.json"),
    include_str!("../../../../schema/widgets/radar.json"),
    include_str!("../../../../schema/widgets/calendar.json"),
    include_str!("../../../../schema/widgets/hardware.json"),
    include_str!("../../../../schema/widgets/progress.json"),
    include_str!("../../../../schema/widgets/worldclock.json"),
    include_str!("../../../../schema/widgets/moon.json"),
    include_str!("../../../../schema/widgets/sun.json"),
    include_str!("../../../../schema/widgets/onthisday.json"),
    include_str!("../../../../schema/widgets/headlines.json"),
    include_str!("../../../../schema/widgets/quakes.json"),
    include_str!("../../../../schema/widgets/iss.json"),
    include_str!("../../../../schema/widgets/nowPlaying.json"),
    include_str!("../../../../schema/widgets/usage.json"),
    include_str!("../../../../schema/widgets/spectrum.json"),
];

fn parse_spec(text: &str) -> Spec {
    let v: Value = serde_json::from_str(text).expect("bundled widget spec");
    let kind = |k: &str| match k {
        "bool" => Kind::Bool,
        "int" => Kind::Int,
        "double" => Kind::Double,
        "enum" => Kind::Enum,
        "colorToken" => Kind::ColorToken,
        "fontToken" => Kind::FontToken,
        "idList" => Kind::IdList,
        "strList" => Kind::StrList,
        _ => Kind::Str,
    };
    Spec {
        type_name: v["type"].as_str().unwrap_or_default().into(),
        title: v["title"].as_str().unwrap_or_default().into(),
        min_w: v["minSize"]["w"].as_i64().unwrap_or(1) as i32,
        min_h: v["minSize"]["h"].as_i64().unwrap_or(1) as i32,
        focusable: v["focusable"].as_bool().unwrap_or(false),
        focus_scope: v["focusScope"].as_bool().unwrap_or(false),
        props: v["properties"]
            .as_array()
            .map(|props| {
                props
                    .iter()
                    .map(|p| PropSpec {
                        name: p["name"].as_str().unwrap_or_default().into(),
                        kind: kind(p["kind"].as_str().unwrap_or("str")),
                        values: p["values"]
                            .as_array()
                            .map(|v| {
                                v.iter()
                                    .filter_map(|s| s.as_str().map(String::from))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        default: p["default"].clone(),
                        min: p["min"].as_f64(),
                        max: p["max"].as_f64(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// Every bundled widget spec, in catalog order.
pub fn specs() -> &'static [Spec] {
    static SPECS: std::sync::OnceLock<Vec<Spec>> = std::sync::OnceLock::new();
    SPECS.get_or_init(|| SPEC_FILES.iter().map(|text| parse_spec(text)).collect())
}

pub fn spec(type_name: &str) -> Option<&'static Spec> {
    specs().iter().find(|spec| spec.type_name == type_name)
}

/// Widget types that are embedded and renderable but never offered by the Add
/// widget picker. `canvas` is a document-defined drawing program: inserting a
/// blank one would draw nothing, so it is authored through design JSON or the
/// MCP tools instead. Everything else must stay reachable from the picker.
pub const INTERNAL_ONLY_WIDGETS: &[&str] = &["canvas"];

/// Picker category for every public widget type, keyed by schema `type`. Add a
/// tuple when a new widget schema is embedded: the coverage test below fails
/// until it is either categorized here or added to `INTERNAL_ONLY_WIDGETS`.
const PICKER_CATEGORIES: &[(&str, &str)] = &[
    ("clock", "Time and text"),
    ("date", "Time and text"),
    ("greeting", "Time and text"),
    ("text", "Time and text"),
    ("quote", "Time and text"),
    ("worldclock", "Time and text"),
    ("calendar", "Time and text"),
    ("progress", "Time and text"),
    ("dock", "Apps and system"),
    ("applist", "Apps and system"),
    ("system", "Apps and system"),
    ("hardware", "Apps and system"),
    ("weather", "Live data"),
    ("forecast", "Live data"),
    ("radar", "Live data"),
    ("moon", "Live data"),
    ("sun", "Live data"),
    ("onthisday", "Live data"),
    ("headlines", "Live data"),
    ("quakes", "Live data"),
    ("iss", "Live data"),
    ("nowPlaying", "Live data"),
    ("usage", "Live data"),
    ("spectrum", "Live data"),
    ("shape", "Shapes and images"),
    ("divider", "Shapes and images"),
    ("image", "Shapes and images"),
    ("caption", "Shapes and images"),
];

/// Add picker section order. Types are assigned to sections by
/// `PICKER_CATEGORIES`; an uncategorized spec still appears under "Other"
/// rather than disappearing, and the coverage test reports it.
const PICKER_GROUP_ORDER: &[&str] = &[
    "Time and text",
    "Apps and system",
    "Live data",
    "Shapes and images",
];

fn picker_category(type_name: &str) -> Option<&'static str> {
    PICKER_CATEGORIES
        .iter()
        .find(|(ty, _)| *ty == type_name)
        .map(|(_, group)| *group)
}

/// One Add picker section, built from the embedded widget specs.
#[derive(Clone, Debug)]
pub struct PickerGroup {
    pub title: String,
    pub specs: Vec<&'static Spec>,
}

/// The Add widget picker's sections, derived entirely from `specs()` metadata.
pub fn picker_groups() -> Vec<PickerGroup> {
    let mut groups: Vec<(String, Vec<&'static Spec>)> = PICKER_GROUP_ORDER
        .iter()
        .map(|title| ((*title).to_string(), Vec::new()))
        .collect();
    for spec in specs() {
        if INTERNAL_ONLY_WIDGETS.contains(&spec.type_name.as_str()) {
            continue;
        }
        let group = picker_category(&spec.type_name).unwrap_or("Other");
        match groups.iter_mut().find(|(title, _)| title == group) {
            Some((_, members)) => members.push(spec),
            None => groups.push((group.to_string(), vec![spec])),
        }
    }
    groups
        .into_iter()
        .filter(|(_, members)| !members.is_empty())
        .map(|(title, specs)| PickerGroup { title, specs })
        .collect()
}

/// A comfortable starting size for a new widget of this type.
pub fn default_size(type_name: &str) -> (i32, i32) {
    let (w, h) = match type_name {
        "clock" => (560, 180),
        "date" | "greeting" => (560, 48),
        "text" => (560, 64),
        "quote" => (800, 140),
        "divider" => (480, 8),
        "shape" => (200, 200),
        "image" => (640, 360),
        "caption" => (640, 72),
        "dock" => (1728, 160),
        "applist" => (1728, 540),
        "system" => (480, 64),
        "hardware" => (480, 260),
        "weather" => (480, 200),
        "forecast" => (560, 160),
        "radar" => (640, 360),
        "calendar" => (420, 330),
        "progress" => (480, 40),
        "worldclock" => (960, 64),
        "moon" => (280, 180),
        "sun" => (320, 180),
        "onthisday" | "headlines" => (800, 240),
        "quakes" => (800, 120),
        "iss" => (560, 300),
        "spectrum" => (480, 140),
        _ => (480, 200),
    };
    let (min_w, min_h) = spec(type_name)
        .map(|s| (s.min_w, s.min_h))
        .unwrap_or((MIN_SIDE, MIN_SIDE));
    (w.max(min_w).min(CANVAS_W), h.max(min_h).min(CANVAS_H))
}

// ---------------------------------------------------------------- geometry

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn of(widget: &Value) -> Self {
        let r = &widget["rect"];
        let n = |k: &str| r[k].as_f64().unwrap_or(0.).round() as i32;
        if r.is_object() {
            Self::new(n("x"), n("y"), n("w"), n("h"))
        } else {
            let (w, h) = spec(widget["type"].as_str().unwrap_or(""))
                .map(|s| (s.min_w, s.min_h))
                .unwrap_or((1, 1));
            Self::new(0, 0, w, h)
        }
    }
    pub fn to_value(self) -> Value {
        json!({"x": self.x, "y": self.y, "w": self.w, "h": self.h})
    }
    pub fn right(self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(self) -> i32 {
        self.y + self.h
    }
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x as f32
            && x < self.right() as f32
            && y >= self.y as f32
            && y < self.bottom() as f32
    }
    pub fn intersects(self, other: Rect) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

fn snap(v: i32, on: bool) -> i32 {
    if on {
        ((v as f32 / GRID as f32).round() as i32) * GRID
    } else {
        v
    }
}

/// Keep at least [`KEEP`] units of the rect on the canvas.
pub fn clamp_position(r: Rect) -> Rect {
    let keep_w = KEEP.min(r.w);
    let keep_h = KEEP.min(r.h);
    Rect {
        x: r.x.clamp(keep_w - r.w, CANVAS_W - keep_w),
        y: r.y.clamp(keep_h - r.h, CANVAS_H - keep_h),
        ..r
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    N,
    S,
    E,
    W,
    NE,
    NW,
    SE,
    SW,
}

impl Handle {
    pub const ALL: [Handle; 8] = [
        Handle::NW,
        Handle::N,
        Handle::NE,
        Handle::E,
        Handle::SE,
        Handle::S,
        Handle::SW,
        Handle::W,
    ];
    /// Position of the handle on the unit square (0, 0.5 or 1 on each axis).
    pub fn anchor(self) -> (f32, f32) {
        match self {
            Handle::NW => (0., 0.),
            Handle::N => (0.5, 0.),
            Handle::NE => (1., 0.),
            Handle::E => (1., 0.5),
            Handle::SE => (1., 1.),
            Handle::S => (0.5, 1.),
            Handle::SW => (0., 1.),
            Handle::W => (0., 0.5),
        }
    }
    fn moves(self) -> (i32, i32) {
        // -1 = moves the left/top edge, 1 = the right/bottom edge, 0 = not that axis.
        match self {
            Handle::NW => (-1, -1),
            Handle::N => (0, -1),
            Handle::NE => (1, -1),
            Handle::E => (1, 0),
            Handle::SE => (1, 1),
            Handle::S => (0, 1),
            Handle::SW => (-1, 1),
            Handle::W => (-1, 0),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Handle::N => "n",
            Handle::S => "s",
            Handle::E => "e",
            Handle::W => "w",
            Handle::NE => "ne",
            Handle::NW => "nw",
            Handle::SE => "se",
            Handle::SW => "sw",
        }
    }
}

/// Resize `start` by dragging `handle` by (dx, dy) canvas units. Edges snap to
/// the grid when `snap_on`; `aspect` keeps the starting proportions on corners.
pub fn resize_rect(
    start: Rect,
    handle: Handle,
    dx: i32,
    dy: i32,
    aspect: bool,
    snap_on: bool,
) -> Rect {
    let (mx, my) = handle.moves();
    let (mut left, mut top, mut right, mut bottom) =
        (start.x, start.y, start.right(), start.bottom());
    match mx {
        -1 => left = snap(start.x + dx, snap_on).min(right - MIN_SIDE),
        1 => right = snap(start.right() + dx, snap_on).max(left + MIN_SIDE),
        _ => {}
    }
    match my {
        -1 => top = snap(start.y + dy, snap_on).min(bottom - MIN_SIDE),
        1 => bottom = snap(start.bottom() + dy, snap_on).max(top + MIN_SIDE),
        _ => {}
    }
    let mut r = Rect::new(left, top, right - left, bottom - top);
    if aspect && mx != 0 && my != 0 && start.h > 0 {
        let ratio = start.w as f32 / start.h as f32;
        // Follow whichever axis moved further, proportionally.
        let w_from_h = (r.h as f32 * ratio).round() as i32;
        if (r.w - start.w).abs() >= (r.h - start.h).abs() {
            r.h = ((r.w as f32 / ratio).round() as i32).max(MIN_SIDE);
        } else {
            r.w = w_from_h.max(MIN_SIDE);
        }
        if mx == -1 {
            r.x = start.right() - r.w;
        }
        if my == -1 {
            r.y = start.bottom() - r.h;
        }
    }
    r
}

/// An alignment guide line in canvas units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guide {
    V(i32),
    H(i32),
}

/// Snap a moving rect's edges or center to the canvas center, the safe margins
/// and other widgets' edges and centers within `threshold` units. Returns the
/// snapped x and/or y (None on an axis with nothing close) and the guides to draw.
pub fn align_snap(
    r: Rect,
    others: &[Rect],
    threshold: i32,
) -> (Option<i32>, Option<i32>, Vec<Guide>) {
    let mut xs = vec![0, CANVAS_W / 2, CANVAS_W, SAFE, CANVAS_W - SAFE];
    let mut ys = vec![0, CANVAS_H / 2, CANVAS_H, SAFE, CANVAS_H - SAFE];
    for o in others {
        xs.extend([o.x, o.x + o.w / 2, o.right()]);
        ys.extend([o.y, o.y + o.h / 2, o.bottom()]);
    }
    fn best(start: i32, len: i32, lines: &[i32], threshold: i32) -> Option<(i32, i32)> {
        let edges = [start, start + len / 2, start + len];
        let mut found: Option<(i32, i32, i32)> = None;
        for (i, e) in edges.iter().enumerate() {
            for l in lines {
                let d = (l - e).abs();
                if d <= threshold && found.is_none_or(|(fd, _, _)| d < fd) {
                    let offset = [0, len / 2, len][i];
                    found = Some((d, l - offset, *l));
                }
            }
        }
        found.map(|(_, pos, line)| (pos, line))
    }
    let mut guides = Vec::new();
    let x = best(r.x, r.w, &xs, threshold).map(|(pos, line)| {
        guides.push(Guide::V(line));
        pos
    });
    let y = best(r.y, r.h, &ys, threshold).map(|(pos, line)| {
        guides.push(Guide::H(line));
        pos
    });
    (x, y, guides)
}

// ---------------------------------------------------------------- colors and fonts

/// `#RRGGBBAA` or `#RRGGBB` → RGBA bytes.
pub fn parse_hex(text: &str) -> Option<[u8; 4]> {
    let hex = text.trim().strip_prefix('#')?;
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    match hex.len() {
        8 => Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]),
        6 => Some([byte(0)?, byte(2)?, byte(4)?, 255]),
        _ => None,
    }
}

pub fn format_hex(rgba: [u8; 4]) -> String {
    format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        rgba[0], rgba[1], rgba[2], rgba[3]
    )
}

/// Normalize user input to `#RRGGBBAA`; None when it is not a color.
pub fn normalize_hex(text: &str) -> Option<String> {
    let t = text.trim();
    let t = if t.starts_with('#') {
        t.to_string()
    } else {
        format!("#{t}")
    };
    parse_hex(&t).map(format_hex)
}

/// A style or prop color value: literal or token. Unknown tokens are white.
pub fn resolve_color(doc: &Value, value: &str) -> [u8; 4] {
    if let Some(rgba) = parse_hex(value) {
        return rgba;
    }
    doc["theme"]["colors"][value]
        .as_str()
        .and_then(parse_hex)
        .unwrap_or([255, 255, 255, 255])
}

pub fn has_color_token(doc: &Value, token: &str) -> bool {
    doc["theme"]["colors"][token].is_string()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub family: String,
    pub weight: f32,
    pub size: f32,
    pub tracking: f32,
    pub line_height: f32,
    pub italic: bool,
    pub case: String,
}

impl Default for Font {
    fn default() -> Self {
        Self {
            family: "Outfit".into(),
            weight: 400.,
            size: 32.,
            tracking: 0.,
            line_height: 1.15,
            italic: false,
            case: "none".into(),
        }
    }
}

impl Font {
    pub fn apply_case(&self, text: &str) -> String {
        match self.case.as_str() {
            "upper" => text.to_uppercase(),
            "lower" => text.to_lowercase(),
            _ => text.to_string(),
        }
    }
}

pub fn font(doc: &Value, token: &str) -> Font {
    let spec = &doc["theme"]["fonts"][token];
    let d = Font::default();
    if !spec.is_object() {
        return d;
    }
    let family = spec["family"].as_str().unwrap_or("Outfit");
    Font {
        family: if FAMILIES.contains(&family) {
            family.into()
        } else {
            "Outfit".into()
        },
        weight: spec["weight"]
            .as_f64()
            .map(|v| v as f32)
            .unwrap_or(d.weight)
            .clamp(1., 1000.),
        size: spec["size"].as_f64().map(|v| v as f32).unwrap_or(d.size),
        tracking: spec["tracking"].as_f64().map(|v| v as f32).unwrap_or(0.),
        line_height: spec["lineHeight"]
            .as_f64()
            .map(|v| v as f32)
            .unwrap_or(d.line_height),
        italic: spec["italic"].as_bool().unwrap_or(false),
        case: spec["case"].as_str().unwrap_or("none").into(),
    }
}

/// The widget's primary and secondary fonts after `style.size` / `style.case`.
pub fn widget_fonts(doc: &Value, widget: &Value) -> (Font, Font) {
    let style = &widget["style"];
    let mut primary = font(doc, style["font"].as_str().unwrap_or("body"));
    if let Some(size) = style["size"].as_f64() {
        primary.size = size as f32;
    }
    if let Some(case) = style["case"].as_str() {
        primary.case = case.into();
    }
    (
        primary,
        font(doc, style["font2"].as_str().unwrap_or("label")),
    )
}

pub fn radius(doc: &Value, value: &Value) -> f32 {
    match value {
        Value::Number(n) => n.as_f64().unwrap_or(0.) as f32,
        Value::String(token) => doc["theme"]["radii"][token.as_str()].as_f64().unwrap_or(0.) as f32,
        _ => 0.,
    }
}

// ---------------------------------------------------------------- editor

#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    doc: Value,
    surface: String,
    selected: Option<String>,
    estimated_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub level: Level,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionScope {
    Theme,
    Surface,
}

/// One open design with bounded undo/redo history.
#[derive(Clone, Debug)]
pub struct Editor {
    doc: Value,
    saved: Value,
    pub surface: String,
    pub selected: Option<String>,
    pub snap: bool,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    coalesce: Option<String>,
    gesture: Option<Snapshot>,
}

impl Editor {
    pub fn new(doc: Value) -> Self {
        Self {
            saved: doc.clone(),
            doc,
            surface: "home".into(),
            selected: None,
            snap: true,
            undo: Vec::new(),
            redo: Vec::new(),
            coalesce: None,
            gesture: None,
        }
    }
    pub fn from_json(text: &str) -> Result<Self, String> {
        let doc: Value =
            serde_json::from_str(text).map_err(|e| format!("This is not valid JSON: {e}"))?;
        if !doc.is_object() {
            return Err("A design must be a JSON object.".into());
        }
        if doc["schemaVersion"].as_i64() != Some(1) {
            return Err("This file is not a Remotif design (schemaVersion 1).".into());
        }
        if !doc["surfaces"].is_object() {
            return Err("This design has no surfaces.".into());
        }
        Ok(Self::new(doc))
    }
    pub fn doc(&self) -> &Value {
        &self.doc
    }
    pub fn dirty(&self) -> bool {
        self.doc != self.saved
    }
    pub fn mark_saved(&mut self) {
        self.saved = self.doc.clone();
    }
    pub fn revert(&mut self) {
        if self.dirty() {
            let saved = self.saved.clone();
            self.edit(None, |doc| *doc = saved);
        }
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            doc: self.doc.clone(),
            surface: self.surface.clone(),
            selected: self.selected.clone(),
            estimated_bytes: 0,
        }
    }
    fn account_snapshot(snapshot: &mut Snapshot) {
        snapshot.estimated_bytes = serde_json::to_vec(&snapshot.doc)
            .map(|json| json.len())
            .unwrap_or(0)
            + snapshot.surface.len()
            + snapshot.selected.as_ref().map_or(0, String::len);
    }
    fn retained_history(&self) -> (usize, usize) {
        let snapshots = self.undo.len() + self.redo.len() + usize::from(self.gesture.is_some());
        let bytes = self
            .undo
            .iter()
            .chain(&self.redo)
            .map(|snapshot| snapshot.estimated_bytes)
            .sum::<usize>()
            + self
                .gesture
                .as_ref()
                .map_or(0, |snapshot| snapshot.estimated_bytes);
        (snapshots, bytes)
    }
    fn trim_history(&mut self) {
        loop {
            let (snapshots, bytes) = self.retained_history();
            if snapshots <= HISTORY_LIMIT_SNAPSHOTS && bytes <= HISTORY_LIMIT_BYTES {
                break;
            }
            if !self.undo.is_empty() {
                self.undo.remove(0);
            } else if !self.redo.is_empty() {
                self.redo.remove(0);
            } else {
                break;
            }
        }
    }
    fn push_undo(&mut self, mut snapshot: Snapshot) {
        Self::account_snapshot(&mut snapshot);
        self.undo.push(snapshot);
        self.trim_history();
    }
    fn push_redo(&mut self, mut snapshot: Snapshot) {
        Self::account_snapshot(&mut snapshot);
        self.redo.push(snapshot);
        self.trim_history();
    }
    fn restore(&mut self, snap: Snapshot) {
        self.doc = snap.doc;
        self.surface = snap.surface;
        self.selected = snap.selected.filter(|id| self.widget_index(id).is_some());
    }
    pub fn undo(&mut self) -> bool {
        self.coalesce = None;
        match self.undo.pop() {
            Some(snap) => {
                self.push_redo(self.snapshot());
                self.restore(snap);
                true
            }
            None => false,
        }
    }
    pub fn redo(&mut self) -> bool {
        self.coalesce = None;
        match self.redo.pop() {
            Some(snap) => {
                self.push_undo(self.snapshot());
                self.restore(snap);
                true
            }
            None => false,
        }
    }
    /// Apply `f` to the document. A change records one undo step, unless it
    /// continues the previous edit with the same `coalesce` key (typing).
    pub fn edit(&mut self, coalesce: Option<&str>, f: impl FnOnce(&mut Value)) -> bool {
        let before = self.snapshot();
        f(&mut self.doc);
        if self.doc == before.doc {
            return false;
        }
        if self.gesture.is_none() {
            let continues = coalesce.is_some() && self.coalesce.as_deref() == coalesce;
            self.redo.clear();
            if !continues {
                self.push_undo(before);
            }
        }
        self.coalesce = coalesce.map(String::from);
        true
    }
    /// Start a pointer gesture: live edits until [`Self::end_gesture`] are one step.
    pub fn begin_gesture(&mut self) {
        self.coalesce = None;
        let mut snapshot = self.snapshot();
        Self::account_snapshot(&mut snapshot);
        self.gesture = Some(snapshot);
        self.trim_history();
    }
    pub fn end_gesture(&mut self) {
        if let Some(before) = self.gesture.take()
            && before.doc != self.doc
        {
            self.push_undo(before);
            self.redo.clear();
        }
    }

    // ---- reading

    pub fn meta(&self, key: &str) -> String {
        self.doc["meta"][key]
            .as_str()
            .unwrap_or_default()
            .to_string()
    }
    pub fn name(&self) -> String {
        let name = self.meta("name");
        if name.is_empty() {
            "Untitled design".into()
        } else {
            name
        }
    }
    pub fn has_surface(&self, surface: &str) -> bool {
        self.doc["surfaces"][surface].is_object()
    }
    pub fn widgets(&self) -> &[Value] {
        self.doc["surfaces"][self.surface.as_str()]["widgets"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
    pub fn widget_index(&self, id: &str) -> Option<usize> {
        self.widgets()
            .iter()
            .position(|w| w["id"].as_str() == Some(id))
    }
    pub fn widget(&self, id: &str) -> Option<&Value> {
        self.widgets().iter().find(|w| w["id"].as_str() == Some(id))
    }
    pub fn selected_widget(&self) -> Option<&Value> {
        self.selected.as_deref().and_then(|id| self.widget(id))
    }
    /// Widget indices in drawing order (z, then document order).
    pub fn draw_order(&self) -> Vec<usize> {
        draw_order(self.widgets())
    }
    /// The topmost visible widget under a canvas point.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<String> {
        let widgets = self.widgets();
        self.draw_order()
            .into_iter()
            .rev()
            .map(|i| &widgets[i])
            .find(|w| w["visible"].as_bool() != Some(false) && Rect::of(w).contains(x, y))
            .and_then(|w| w["id"].as_str().map(String::from))
    }
    pub fn background(&self) -> &Value {
        &self.doc["surfaces"][self.surface.as_str()]["background"]
    }
    pub fn sources(&self) -> &[Value] {
        self.doc["sources"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
    pub fn color_tokens(&self) -> Vec<(String, String)> {
        self.doc["theme"]["colors"]
            .as_object()
            .map(|m| {
                m.iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn font_tokens(&self) -> Vec<String> {
        self.doc["theme"]["fonts"]
            .as_object()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }
    pub fn motion(&self, scope: MotionScope) -> &Value {
        match scope {
            MotionScope::Theme => &self.doc["theme"]["motion"],
            MotionScope::Surface => &self.doc["surfaces"][self.surface.as_str()]["motion"],
        }
    }
    pub fn compact_json(&self) -> String {
        serde_json::to_string(&self.doc).unwrap_or_default()
    }
    pub fn pretty_json(&self) -> String {
        serde_json::to_string_pretty(&self.doc).unwrap_or_default()
    }

    // ---- surface and selection

    pub fn set_surface(&mut self, surface: &str) {
        if self.surface != surface {
            self.surface = surface.into();
            self.selected = None;
            self.coalesce = None;
        }
    }
    /// Give the design a screensaver surface: its home background and clock.
    pub fn add_screensaver(&mut self) {
        if self.has_surface("screensaver") {
            return;
        }
        self.edit(None, |doc| {
            let background = doc["surfaces"]["home"]["background"].clone();
            let mut surface = json!({"widgets": [{
                "id": "ss-clock", "type": "clock",
                "rect": {"x": 460, "y": 380, "w": 1000, "h": 260}, "z": 10,
                "props": {"format": "24h", "face": "digital"},
                "style": {"size": 220, "align": "center"}
            }]});
            if background.is_object() {
                surface["background"] = background;
            }
            doc["surfaces"]["screensaver"] = surface;
        });
        self.set_surface("screensaver");
    }
    pub fn select(&mut self, id: Option<String>) {
        self.selected = id.filter(|id| self.widget_index(id).is_some());
        self.coalesce = None;
    }

    // ---- widget edits

    fn with_widget(
        &mut self,
        id: &str,
        coalesce: Option<&str>,
        f: impl FnOnce(&mut Map<String, Value>),
    ) -> bool {
        let Some(index) = self.widget_index(id) else {
            return false;
        };
        let surface = self.surface.clone();
        self.edit(coalesce, |doc| {
            if let Some(w) = doc["surfaces"][surface.as_str()]["widgets"][index].as_object_mut() {
                f(w);
            }
        })
    }
    pub fn locked(&self, id: &str) -> bool {
        self.widget(id)
            .is_some_and(|w| w["locked"].as_bool() == Some(true))
    }
    /// Set a rect, clamped to the canvas rules; snapped when snapping is on.
    pub fn set_rect(&mut self, id: &str, rect: Rect, coalesce: Option<&str>) -> bool {
        let r = clamp_position(Rect {
            w: rect.w.max(MIN_SIDE),
            h: rect.h.max(MIN_SIDE),
            ..rect
        });
        if self.gesture.is_some() {
            let Some(index) = self.widget_index(id) else {
                return false;
            };
            let rect = r.to_value();
            if self.widgets()[index]["rect"] == rect {
                return false;
            }
            self.doc["surfaces"][self.surface.as_str()]["widgets"][index]["rect"] = rect;
            self.coalesce = coalesce.map(String::from);
            return true;
        }
        self.with_widget(id, coalesce, |w| {
            w.insert("rect".into(), r.to_value());
        })
    }
    /// Move to (x, y), snapping and clamping. Locked widgets stay put.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn move_to(&mut self, id: &str, x: i32, y: i32) -> bool {
        if self.locked(id) {
            return false;
        }
        let Some(r) = self.widget(id).map(Rect::of) else {
            return false;
        };
        let snap_on = self.snap;
        self.set_rect(
            id,
            Rect {
                x: snap(x, snap_on),
                y: snap(y, snap_on),
                ..r
            },
            None,
        )
    }
    pub fn nudge(&mut self, dx: i32, dy: i32) -> bool {
        let Some(id) = self.selected.clone() else {
            return false;
        };
        if self.locked(&id) {
            return false;
        }
        let Some(r) = self.widget(&id).map(Rect::of) else {
            return false;
        };
        self.set_rect(
            &id,
            Rect {
                x: r.x + dx,
                y: r.y + dy,
                ..r
            },
            Some("nudge"),
        )
    }
    pub fn set_field(
        &mut self,
        id: &str,
        key: &str,
        value: Option<Value>,
        coalesce: Option<&str>,
    ) -> bool {
        self.with_widget(id, coalesce, |w| match value {
            Some(v) => {
                w.insert(key.into(), v);
            }
            None => {
                w.remove(key);
            }
        })
    }
    pub fn toggle_visible(&mut self, id: &str) -> bool {
        let visible = self
            .widget(id)
            .is_some_and(|w| w["visible"].as_bool() != Some(false));
        self.set_field(id, "visible", (visible).then_some(Value::Bool(false)), None)
    }
    pub fn toggle_locked(&mut self, id: &str) -> bool {
        let locked = self.locked(id);
        self.set_field(id, "locked", (!locked).then_some(Value::Bool(true)), None)
    }
    pub fn set_style(
        &mut self,
        id: &str,
        key: &str,
        value: Option<Value>,
        coalesce: Option<&str>,
    ) -> bool {
        self.with_widget(id, coalesce, |w| {
            let style = w.entry("style").or_insert_with(|| json!({}));
            if !style.is_object() {
                *style = json!({});
            }
            let style = style.as_object_mut().unwrap();
            match value {
                Some(v) => {
                    style.insert(key.into(), v);
                }
                None => {
                    style.remove(key);
                }
            }
            if style.is_empty() {
                w.remove("style");
            }
        })
    }
    pub fn set_prop(
        &mut self,
        id: &str,
        key: &str,
        value: Option<Value>,
        coalesce: Option<&str>,
    ) -> bool {
        self.with_widget(id, coalesce, |w| {
            let props = w.entry("props").or_insert_with(|| json!({}));
            if !props.is_object() {
                *props = json!({});
            }
            let props = props.as_object_mut().unwrap();
            match value {
                Some(v) => {
                    props.insert(key.into(), v);
                }
                None => {
                    props.remove(key);
                }
            }
        })
    }
    pub fn set_widget_motion(&mut self, id: &str, key: &str, value: Option<Value>) -> bool {
        self.with_widget(id, None, |w| {
            let motion = w.entry("motion").or_insert_with(|| json!({}));
            if !motion.is_object() {
                *motion = json!({});
            }
            let m = motion.as_object_mut().unwrap();
            match value {
                Some(v) => {
                    m.insert(key.into(), v);
                }
                None => {
                    m.remove(key);
                }
            }
            if m.is_empty() {
                w.remove("motion");
            }
        })
    }
    fn unique_id(&self, base: &str) -> String {
        let taken = |id: &str| {
            SURFACES.iter().any(|s| {
                self.doc["surfaces"][*s]["widgets"]
                    .as_array()
                    .is_some_and(|ws| ws.iter().any(|w| w["id"].as_str() == Some(id)))
            })
        };
        if !taken(base) {
            return base.into();
        }
        (2..)
            .map(|n| format!("{base}-{n}"))
            .find(|id| !taken(id))
            .unwrap()
    }
    /// Rename a widget id, keeping focus references in step.
    pub fn rename_widget(&mut self, id: &str, new_id: &str) -> Result<(), String> {
        let new_id = new_id.trim();
        if new_id.is_empty() {
            return Err("A widget needs an id.".into());
        }
        if new_id == id {
            return Ok(());
        }
        if self.unique_id(new_id) != new_id {
            return Err("Another widget already uses that id.".into());
        }
        let Some(index) = self.widget_index(id) else {
            return Err("That widget is gone.".into());
        };
        let surface = self.surface.clone();
        let (old, new) = (id.to_string(), new_id.to_string());
        self.edit(Some(&format!("rename:{new}")), |doc| {
            doc["surfaces"][surface.as_str()]["widgets"][index]["id"] = Value::String(new.clone());
            if surface == "home" && let Some(scopes) = doc["sounds"]["widgets"].as_object_mut()
                && let Some(sound) = scopes.remove(&old) {
                scopes.insert(new.clone(), sound);
            }
            if doc["focus"]["initial"].as_str() == Some(&old) {
                doc["focus"]["initial"] = Value::String(new.clone());
            }
            if let Some(overrides) = doc["focus"]["overrides"].as_array_mut() {
                for o in overrides {
                    for key in ["from", "to"] {
                        if o[key].as_str() == Some(&old) {
                            o[key] = Value::String(new.clone());
                        }
                    }
                }
            }
        });
        self.selected = Some(new_id.into());
        Ok(())
    }
    pub fn duplicate(&mut self, id: &str) -> Option<String> {
        let index = self.widget_index(id)?;
        let mut copy = self.widgets()[index].clone();
        let new_id = self.unique_id(&format!("{}-copy", id));
        copy["id"] = Value::String(new_id.clone());
        let r = clamp_position(Rect::of(&copy));
        let r = clamp_position(Rect {
            x: r.x + 24,
            y: r.y + 24,
            ..r
        });
        copy["rect"] = r.to_value();
        if let Some(m) = copy.as_object_mut() {
            m.remove("locked");
        }
        let surface = self.surface.clone();
        self.edit(None, |doc| {
            if surface == "home" && let Some(scopes) = doc["sounds"]["widgets"].as_object_mut()
                && let Some(sound) = scopes.get(id).cloned() {
                scopes.insert(new_id.clone(), sound);
            }
            if let Some(ws) = doc["surfaces"][surface.as_str()]["widgets"].as_array_mut() {
                ws.insert(index + 1, copy);
            }
        });
        self.selected = Some(new_id.clone());
        Some(new_id)
    }
    pub fn delete(&mut self, id: &str) -> bool {
        let Some(index) = self.widget_index(id) else {
            return false;
        };
        let surface = self.surface.clone();
        let changed = self.edit(None, |doc| {
            if surface == "home" && let Some(scopes) = doc["sounds"]["widgets"].as_object_mut() {
                scopes.remove(id);
            }
            if let Some(ws) = doc["surfaces"][surface.as_str()]["widgets"].as_array_mut() {
                ws.remove(index);
            }
        });
        if self.selected.as_deref() == Some(id) {
            self.selected = None;
        }
        changed
    }
    fn z_values(&self) -> Vec<i64> {
        self.widgets()
            .iter()
            .map(|w| w["z"].as_i64().unwrap_or(0))
            .collect()
    }
    /// Move one step up or down the stack, past the next distinct z.
    pub fn z_step(&mut self, id: &str, up: bool) -> bool {
        let Some(w) = self.widget(id) else {
            return false;
        };
        let z = w["z"].as_i64().unwrap_or(0);
        let zs = self.z_values();
        let target = if up {
            zs.iter()
                .copied()
                .filter(|v| *v > z)
                .min()
                .map(|v| v + 1)
                .unwrap_or(z + 1)
        } else {
            zs.iter()
                .copied()
                .filter(|v| *v < z)
                .max()
                .map(|v| v - 1)
                .unwrap_or(z - 1)
        };
        self.set_field(id, "z", Some(json!(target)), None)
    }
    pub fn z_extreme(&mut self, id: &str, front: bool) -> bool {
        let zs = self.z_values();
        let target = if front {
            zs.iter().max().copied().unwrap_or(0) + 1
        } else {
            zs.iter().min().copied().unwrap_or(0) - 1
        };
        self.set_field(id, "z", Some(json!(target)), None)
    }
    /// A free spot for a new widget of size (w, h): the first grid position,
    /// scanning from the safe margin, that overlaps no visible widget.
    pub fn free_spot(&self, w: i32, h: i32) -> (i32, i32) {
        let rects: Vec<Rect> = self
            .widgets()
            .iter()
            .filter(|w| w["visible"].as_bool() != Some(false))
            .map(Rect::of)
            .collect();
        let mut y = SAFE;
        while y + h <= CANVAS_H - SAFE / 2 {
            let mut x = SAFE;
            while x + w <= CANVAS_W - SAFE {
                let r = Rect::new(x, y, w, h);
                if !rects.iter().any(|o| o.intersects(r)) {
                    return (x, y);
                }
                x += 32;
            }
            y += 32;
        }
        (
            snap((CANVAS_W - w) / 2, true),
            snap((CANVAS_H - h) / 2, true),
        )
    }
    /// Add a widget of any spec type with its spec defaults.
    pub fn add_widget(&mut self, type_name: &str) -> Option<String> {
        let spec = spec(type_name)?;
        let (w, h) = default_size(type_name);
        let (x, y) = self.free_spot(w, h);
        let id = self.unique_id(type_name);
        let mut props = Map::new();
        for p in &spec.props {
            props.insert(p.name.clone(), p.default.clone());
        }
        let z = self.z_values().into_iter().max().unwrap_or(0).max(9) + 1;
        let mut widget = json!({
            "id": id, "type": type_name,
            "rect": {"x": x, "y": y, "w": w, "h": h},
            "z": z, "props": props,
        });
        if spec.focusable {
            widget["focusable"] = Value::Bool(true);
            widget["focusScope"] = Value::Bool(spec.focus_scope);
        }
        let surface = self.surface.clone();
        self.edit(None, |doc| {
            if !doc["surfaces"][surface.as_str()].is_object() {
                doc["surfaces"][surface.as_str()] = json!({});
            }
            let ws = &mut doc["surfaces"][surface.as_str()]["widgets"];
            if !ws.is_array() {
                *ws = json!([]);
            }
            ws.as_array_mut().unwrap().push(widget);
        });
        self.selected = Some(id.clone());
        Some(id)
    }

    // ---- theme edits

    pub fn set_font_field(
        &mut self,
        token: &str,
        key: &str,
        value: Option<Value>,
        coalesce: Option<&str>,
    ) -> bool {
        self.edit(coalesce, |doc| {
            let fonts = ensure_object(&mut doc["theme"]["fonts"]);
            let spec = fonts
                .entry(token)
                .or_insert_with(|| json!({"family": "Outfit"}));
            if !spec.is_object() {
                *spec = json!({"family": "Outfit"});
            }
            let spec = spec.as_object_mut().unwrap();
            match value {
                Some(v) => {
                    spec.insert(key.into(), v);
                }
                None => {
                    spec.remove(key);
                }
            }
        })
    }
    pub fn add_font_token(&mut self, name: &str) -> Result<String, String> {
        let name = token_name(name).ok_or("Use letters, numbers and dashes for a font name.")?;
        if self.doc["theme"]["fonts"][name.as_str()].is_object() {
            return Err("That font token already exists.".into());
        }
        let base = self.doc["theme"]["fonts"]["body"].clone();
        let base = if base.is_object() {
            base
        } else {
            json!({"family": "Outfit", "weight": 400, "size": 32})
        };
        let n = name.clone();
        self.edit(None, |doc| {
            ensure_object(&mut doc["theme"]["fonts"]).insert(n, base);
        });
        Ok(name)
    }
    /// Set a color token to a hex value (normalized to `#RRGGBBAA`).
    pub fn set_color(&mut self, token: &str, hex: &str) -> Result<(), String> {
        let hex = normalize_hex(hex).ok_or("Use #RRGGBB or #RRGGBBAA.")?;
        let key = format!("color:{token}");
        self.edit(Some(&key), |doc| {
            ensure_object(&mut doc["theme"]["colors"]).insert(token.into(), Value::String(hex));
        });
        Ok(())
    }
    pub fn add_color(&mut self, name: &str, hex: &str) -> Result<String, String> {
        let name =
            token_name(name).ok_or("Use letters, numbers, dots and dashes for a color name.")?;
        if has_color_token(&self.doc, &name) {
            return Err("That color token already exists.".into());
        }
        let hex = normalize_hex(hex).ok_or("Use #RRGGBB or #RRGGBBAA.")?;
        let n = name.clone();
        self.edit(None, |doc| {
            ensure_object(&mut doc["theme"]["colors"]).insert(n, Value::String(hex));
        });
        Ok(name)
    }
    /// Rename a color token and every reference to it.
    pub fn rename_color(&mut self, old: &str, new: &str) -> Result<(), String> {
        let new =
            token_name(new).ok_or("Use letters, numbers, dots and dashes for a color name.")?;
        if new == old {
            return Ok(());
        }
        if has_color_token(&self.doc, &new) {
            return Err("That color token already exists.".into());
        }
        let Some(value) = self.doc["theme"]["colors"][old].as_str().map(String::from) else {
            return Err("That color token is gone.".into());
        };
        let (old, new2) = (old.to_string(), new.clone());
        self.edit(None, |doc| {
            let colors = ensure_object(&mut doc["theme"]["colors"]);
            // Keep the token's place in the palette.
            let entries: Vec<(String, Value)> = std::mem::take(colors).into_iter().collect();
            for (k, v) in entries {
                if k == old {
                    colors.insert(new2.clone(), Value::String(value.clone()));
                } else {
                    colors.insert(k, v);
                }
            }
            rename_refs(doc, &old, &new2);
        });
        Ok(())
    }

    pub fn set_motion(
        &mut self,
        scope: MotionScope,
        group: &str,
        key: &str,
        value: Option<Value>,
        coalesce: Option<&str>,
    ) -> bool {
        let surface = self.surface.clone();
        self.edit(coalesce, |doc| {
            let motion = match scope {
                MotionScope::Theme => &mut doc["theme"]["motion"],
                MotionScope::Surface => &mut doc["surfaces"][surface.as_str()]["motion"],
            };
            let g = ensure_object(motion)
                .entry(group)
                .or_insert_with(|| json!({}));
            let g = ensure_object(g);
            match value {
                Some(v) => {
                    g.insert(key.into(), v);
                }
                None => {
                    g.remove(key);
                }
            }
        })
    }
    /// Give this surface its own motion (seeded from the theme), or drop it.
    pub fn set_surface_motion_override(&mut self, on: bool) -> bool {
        let surface = self.surface.clone();
        let theme = self.doc["theme"]["motion"].clone();
        self.edit(None, |doc| {
            let s = &mut doc["surfaces"][surface.as_str()];
            if on {
                if !s["motion"].is_object() {
                    s["motion"] = if theme.is_object() { theme } else { json!({}) };
                }
            } else if let Some(m) = s.as_object_mut() {
                m.remove("motion");
            }
        })
    }

    // ---- background and sources

    pub fn set_background(
        &mut self,
        key: &str,
        value: Option<Value>,
        coalesce: Option<&str>,
    ) -> bool {
        let surface = self.surface.clone();
        self.edit(coalesce, |doc| {
            let s = &mut doc["surfaces"][surface.as_str()];
            if !s.is_object() {
                *s = json!({"widgets": []});
            }
            let bg = ensure_object(&mut s["background"]);
            match value {
                Some(v) => {
                    bg.insert(key.into(), v);
                }
                None => {
                    bg.remove(key);
                }
            }
        })
    }
    pub fn source_index(&self, id: &str) -> Option<usize> {
        self.sources()
            .iter()
            .position(|s| s["id"].as_str() == Some(id))
    }
    pub fn add_source(&mut self, type_name: &str) -> String {
        let id = {
            let taken = |id: &str| self.source_index(id).is_some();
            if !taken(type_name) {
                type_name.to_string()
            } else {
                (2..)
                    .map(|n| format!("{type_name}-{n}"))
                    .find(|id| !taken(id))
                    .unwrap()
            }
        };
        let source = source_defaults(&id, type_name, None);
        self.edit(None, |doc| {
            if !doc["sources"].is_array() {
                doc["sources"] = json!([]);
            }
            doc["sources"].as_array_mut().unwrap().push(source);
        });
        id
    }
    /// Change a source's type, keeping its id and any field the new type shares.
    pub fn set_source_type(&mut self, index: usize, type_name: &str) -> bool {
        let Some(old) = self.sources().get(index).cloned() else {
            return false;
        };
        if old["type"].as_str() == Some(type_name) {
            return false;
        }
        let id = old["id"].as_str().unwrap_or("source").to_string();
        let new = source_defaults(&id, type_name, Some(&old));
        self.edit(None, |doc| doc["sources"][index] = new)
    }
    pub fn set_source_field(
        &mut self,
        index: usize,
        key: &str,
        value: Option<Value>,
        coalesce: Option<&str>,
    ) -> bool {
        if self.sources().get(index).is_none() {
            return false;
        }
        self.edit(coalesce, |doc| {
            if let Some(s) = doc["sources"][index].as_object_mut() {
                match value {
                    Some(v) => {
                        s.insert(key.into(), v);
                    }
                    None => {
                        s.remove(key);
                    }
                }
            }
        })
    }
    pub fn source_in_use(&self, id: &str) -> bool {
        SURFACES.iter().any(|s| {
            let surface = &self.doc["surfaces"][*s];
            surface["background"]["source"].as_str() == Some(id)
                || surface["widgets"].as_array().is_some_and(|ws| {
                    ws.iter().any(|w| {
                        w["type"].as_str() != Some("headlines")
                            && (w["props"]["src"].as_str() == Some(id)
                                || w["props"]["source"].as_str() == Some(id))
                    })
                })
        })
    }
    pub fn remove_source(&mut self, index: usize) -> Result<(), String> {
        let Some(id) = self
            .sources()
            .get(index)
            .and_then(|s| s["id"].as_str())
            .map(String::from)
        else {
            return Err("That source is gone.".into());
        };
        if self.source_in_use(&id) {
            return Err("A background or widget still uses this source.".into());
        }
        self.edit(None, |doc| {
            if let Some(list) = doc["sources"].as_array_mut() {
                list.remove(index);
            }
        });
        Ok(())
    }

    // ---- location and meta

    pub fn set_location(
        &mut self,
        key: &str,
        value: Option<Value>,
        coalesce: Option<&str>,
    ) -> bool {
        self.edit(coalesce, |doc| {
            let loc = ensure_object(&mut doc["location"]);
            match value {
                Some(v) => {
                    loc.insert(key.into(), v);
                }
                None => {
                    loc.remove(key);
                }
            }
            if loc.is_empty()
                && let Some(root) = doc.as_object_mut()
            {
                root.remove("location");
            }
        })
    }
    pub fn clear_location(&mut self) -> bool {
        self.edit(None, |doc| {
            if let Some(root) = doc.as_object_mut() {
                root.remove("location");
            }
        })
    }
    /// Set the four location fields as one undo step; unknown location members are preserved.
    pub fn set_location_place(
        &mut self,
        place: &str,
        latitude: f64,
        longitude: f64,
        units: &str,
    ) -> bool {
        self.edit(None, |doc| {
            let loc = ensure_object(&mut doc["location"]);
            loc.insert("place".into(), Value::String(place.into()));
            loc.insert("latitude".into(), json!(latitude));
            loc.insert("longitude".into(), json!(longitude));
            loc.insert("units".into(), Value::String(units.into()));
        })
    }
    pub fn set_meta(&mut self, key: &str, value: &str) -> bool {
        let coalesce = format!("meta:{key}");
        self.edit(Some(&coalesce), |doc| {
            ensure_object(&mut doc["meta"]).insert(key.into(), Value::String(value.into()));
        })
    }
    /// Rename the design: its name and a matching id slug.
    pub fn rename(&mut self, name: &str) -> bool {
        if self.doc["meta"]["name"].as_str() == Some(name) {
            return false;
        }
        let slug = slug(name);
        self.edit(Some("meta:rename"), |doc| {
            let meta = ensure_object(&mut doc["meta"]);
            meta.insert("name".into(), Value::String(name.into()));
            if !slug.is_empty() {
                meta.insert("id".into(), Value::String(slug));
            }
        })
    }

    // ---- validation

    pub fn validate(&self) -> Vec<Issue> {
        validate(&self.doc)
    }
}

fn ensure_object(value: &mut Value) -> &mut Map<String, Value> {
    if !value.is_object() {
        *value = json!({});
    }
    value.as_object_mut().unwrap()
}

pub fn draw_order(widgets: &[Value]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..widgets.len()).collect();
    order.sort_by_key(|i| (widgets[*i]["z"].as_i64().unwrap_or(0), *i));
    order
}

fn token_name(text: &str) -> Option<String> {
    let t = text.trim();
    (!t.is_empty()
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
    .then(|| t.to_string())
}

pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').chars().take(48).collect()
}

fn rename_refs(doc: &mut Value, old: &str, new: &str) {
    fn at<'a>(v: &'a mut Value, path: &[&str]) -> Option<&'a mut Value> {
        path.iter().try_fold(v, |v, key| v.get_mut(*key))
    }
    fn swap(v: Option<&mut Value>, old: &str, new: &str) {
        match v {
            Some(Value::String(s)) if s == old => *s = new.into(),
            Some(Value::Array(items)) => {
                for item in items {
                    if let Value::String(s) = item
                        && s == old
                    {
                        *s = new.into();
                    }
                }
            }
            _ => {}
        }
    }
    const STYLE: [&str; 6] = ["color", "muted", "accent", "background", "border", "shadow"];
    const PROPS: [&str; 4] = ["fill", "palette", "duotone", "color"];
    for surface in SURFACES {
        let Some(s) = at(doc, &["surfaces", surface]) else {
            continue;
        };
        for key in ["scrimColor", "tint", "duotone"] {
            swap(at(s, &["background", key]), old, new);
        }
        swap(at(s, &["motion", "focus", "color"]), old, new);
        swap(at(s, &["motion", "ambient", "colors"]), old, new);
        if let Some(ws) = s.get_mut("widgets").and_then(Value::as_array_mut) {
            for w in ws {
                for key in STYLE {
                    swap(at(w, &["style", key]), old, new);
                }
                for key in PROPS {
                    swap(at(w, &["props", key]), old, new);
                }
            }
        }
    }
    swap(at(doc, &["theme", "motion", "focus", "color"]), old, new);
    swap(at(doc, &["theme", "motion", "ambient", "colors"]), old, new);
}

/// Default fields for a source of `type_name`, carrying over shared fields from `old`.
pub fn source_defaults(id: &str, type_name: &str, old: Option<&Value>) -> Value {
    let keep = |key: &str, default: Value| {
        old.map(|o| o[key].clone())
            .filter(|v| !v.is_null())
            .unwrap_or(default)
    };
    let mut s = match type_name {
        "nasa" => {
            json!({"queries": keep("queries", json!(["nebula", "galaxy", "aurora"])), "intervalSeconds": keep("intervalSeconds", json!(120))})
        }
        "wikimedia" => json!({"intervalSeconds": keep("intervalSeconds", json!(3600))}),
        "urls" => {
            json!({"urls": keep("urls", json!([])), "intervalSeconds": keep("intervalSeconds", json!(120))})
        }
        "feed" => {
            json!({"feedUrl": keep("feedUrl", json!("")), "intervalSeconds": keep("intervalSeconds", json!(300))})
        }
        "image" => json!({"url": keep("url", json!(""))}),
        "solid" => json!({"color": keep("color", json!("#111111FF"))}),
        "gradient" => {
            json!({"colors": keep("colors", json!(["#1B2A4AFF", "#0B0B12FF"])), "angle": keep("angle", json!(180))})
        }
        _ => json!({}),
    };
    let m = s.as_object_mut().unwrap();
    // `fetch` and other unknown members survive a type switch.
    if let Some(old) = old.and_then(|o| o.as_object()) {
        for (k, v) in old {
            if !matches!(
                k.as_str(),
                "id" | "type"
                    | "queries"
                    | "intervalSeconds"
                    | "urls"
                    | "feedUrl"
                    | "url"
                    | "color"
                    | "colors"
                    | "angle"
            ) {
                m.insert(k.clone(), v.clone());
            }
        }
    }
    let mut out = Map::new();
    out.insert("id".into(), Value::String(id.into()));
    out.insert("type".into(), Value::String(type_name.into()));
    out.extend(m.clone());
    Value::Object(out)
}

/// Problems a person should fix before applying. Errors block Apply.
pub fn validate(doc: &Value) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut err = |text: String| {
        issues.push(Issue {
            level: Level::Error,
            text,
        })
    };
    let compact = serde_json::to_string(doc).unwrap_or_default();
    if let Err(e) = tvcore::doc::load_document(&compact) {
        err(format!("The launcher could not read this design: {e}"));
    }
    if doc["schemaVersion"].as_i64() != Some(1) {
        err("schemaVersion must be 1.".into());
    }
    let mut warn = Vec::new();
    for (token, value) in doc["theme"]["colors"].as_object().into_iter().flatten() {
        if value.as_str().and_then(parse_hex).is_none()
            || value.as_str().is_some_and(|s| s.len() != 9)
        {
            issues.push(Issue {
                level: Level::Error,
                text: format!("Color “{token}” must be #RRGGBBAA."),
            });
        }
    }
    for (token, spec) in doc["theme"]["fonts"].as_object().into_iter().flatten() {
        let family = spec["family"].as_str().unwrap_or("");
        if !FAMILIES.contains(&family) {
            warn.push(format!(
                "Font “{token}” uses {family:?}, which TVs don't have; it will show in Outfit."
            ));
        }
    }
    let source_ids: Vec<&str> = doc["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["id"].as_str())
        .collect();
    for surface in SURFACES {
        let s = &doc["surfaces"][surface];
        if !s.is_object() {
            continue;
        }
        if let Some(src) = s["background"]["source"].as_str()
            && !source_ids.contains(&src)
        {
            issues.push(Issue {
                level: Level::Error,
                text: format!("The {surface} background uses a missing source “{src}”."),
            });
        }
        let mut ids = Vec::new();
        for w in s["widgets"].as_array().into_iter().flatten() {
            let id = w["id"].as_str().unwrap_or("");
            let type_name = w["type"].as_str().unwrap_or("");
            if id.is_empty() {
                issues.push(Issue {
                    level: Level::Error,
                    text: format!("A {type_name} widget on {surface} has no id."),
                });
            } else if ids.contains(&id) {
                issues.push(Issue {
                    level: Level::Error,
                    text: format!("Two widgets on {surface} share the id “{id}”."),
                });
            }
            ids.push(id);
            if spec(type_name).is_none() {
                warn.push(format!(
                    "“{id}” is a {type_name:?} widget, which TVs don't know; it won't show."
                ));
            }
            let r = Rect::of(w);
            if r.right() <= 0 || r.bottom() <= 0 || r.x >= CANVAS_W || r.y >= CANVAS_H {
                warn.push(format!("“{id}” is entirely off the canvas."));
            }
            for key in ["font", "font2"] {
                if let Some(token) = w["style"][key].as_str()
                    && !doc["theme"]["fonts"][token].is_object()
                {
                    warn.push(format!("“{id}” uses a missing font token “{token}”."));
                }
            }
            for key in ["color", "muted", "accent", "background", "border", "shadow"] {
                if let Some(token) = w["style"][key].as_str()
                    && parse_hex(token).is_none()
                    && !has_color_token(doc, token)
                {
                    warn.push(format!(
                        "“{id}” uses a missing color “{token}”; it will be white."
                    ));
                }
            }
            if type_name != "headlines" {
                for key in ["src", "source"] {
                    if let Some(src) = w["props"][key].as_str()
                        && !src.is_empty()
                        && !src.contains("://")
                        && !source_ids.contains(&src)
                    {
                        warn.push(format!("“{id}” uses a missing source “{src}”."));
                    }
                }
            }
        }
    }
    if let Some(loc) = doc["location"].as_object() {
        let lat = loc.get("latitude").and_then(Value::as_f64);
        let lon = loc.get("longitude").and_then(Value::as_f64);
        let valid = lat.is_some_and(|v| (-90.0..=90.0).contains(&v))
            && lon.is_some_and(|v| (-180.0..=180.0).contains(&v));
        if !valid {
            warn.push(
                "Location needs latitude −90 to 90 and longitude −180 to 180. Location widgets use this TV's weather settings instead."
                    .into(),
            );
        }
    }
    if let Some(initial) = doc["focus"]["initial"].as_str() {
        let ok = doc["surfaces"]["home"]["widgets"]
            .as_array()
            .is_some_and(|ws| {
                ws.iter().any(|w| {
                    w["id"].as_str() == Some(initial) && w["focusable"].as_bool() == Some(true)
                })
            });
        if !ok {
            warn.push(format!(
                "Focus starts on “{initial}”, which isn't a focusable Home widget."
            ));
        }
    }
    issues.extend(warn.into_iter().map(|text| Issue {
        level: Level::Warning,
        text,
    }));
    issues
}

// ---------------------------------------------------------------- files

#[derive(Clone, Debug)]
pub struct Saved {
    pub path: PathBuf,
    pub name: String,
    pub doc: Value,
}

/// Every readable design JSON in `dir`, by name. Unreadable files are reported, not fatal.
pub fn list_saved(dir: &Path) -> (Vec<Saved>, Vec<String>) {
    let mut saved = Vec::new();
    let mut errors = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (saved, errors);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        match read_design(&path) {
            Ok(editor) => saved.push(Saved {
                name: editor.name(),
                doc: editor.doc().clone(),
                path,
            }),
            Err(e) => errors.push(format!(
                "{}: {e}",
                path.file_name().unwrap_or_default().to_string_lossy()
            )),
        }
    }
    saved.sort_by_key(|s| s.name.to_lowercase());
    (saved, errors)
}

pub fn read_design(path: &Path) -> Result<Editor, String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|_| "Could not open that file.".to_string())?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|_| "Could not read that file.".to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| "That file is not UTF-8 text.".to_string())?;
    Editor::from_json(&text)
}

/// Write via a temporary file and rename, so a crash never leaves half a design.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    let parent = path.parent().ok_or("Choose a folder to save in.")?;
    std::fs::create_dir_all(parent)
        .map_err(|_| "Could not create the designs folder.".to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = parent.join(format!(
        ".{}.{stamp}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    let result = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err("Could not save the design. Check that the folder is writable.".into());
    }
    Ok(())
}

/// A new file name in `dir` for a design id that does not overwrite anything.
pub fn new_path(dir: &Path, id: &str) -> PathBuf {
    let base = if slug(id).is_empty() {
        "design".to_string()
    } else {
        slug(id)
    };
    let first = dir.join(format!("{base}.json"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{base}-{n}.json")))
        .find(|p| !p.exists())
        .unwrap()
}

// ---------------------------------------------------------------- sample time

/// The moment the canvas shows: local wall time and the date it falls on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

impl Sample {
    pub fn parse(day: &str, hour: u8, minute: u8) -> Self {
        let mut parts = day.split('-').map(|p| p.parse::<i64>().unwrap_or(1));
        Self {
            year: parts.next().unwrap_or(2026) as i32,
            month: parts.next().unwrap_or(1).clamp(1, 12) as u32,
            day: parts.next().unwrap_or(1).clamp(1, 31) as u32,
            hour: hour.min(23) as u32,
            minute: minute.min(59) as u32,
        }
    }
    fn leap(&self) -> bool {
        (self.year % 4 == 0 && self.year % 100 != 0) || self.year % 400 == 0
    }
    pub fn days_in_month(&self) -> u32 {
        match self.month {
            2 if self.leap() => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }
    /// 0 = Monday … 6 = Sunday.
    pub fn weekday_of(&self, day: u32) -> u32 {
        // Sakamoto's method: 0 = Sunday.
        const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let mut y = self.year;
        if self.month < 3 {
            y -= 1;
        }
        let w =
            (y + y / 4 - y / 100 + y / 400 + T[self.month as usize - 1] + day as i32).rem_euclid(7);
        ((w + 6) % 7) as u32
    }
    pub fn weekday(&self) -> u32 {
        self.weekday_of(self.day)
    }
    pub fn day_of_year(&self) -> u32 {
        let mut days = 0;
        for m in 1..self.month {
            days += Sample { month: m, ..*self }.days_in_month();
        }
        days + self.day
    }
    pub fn iso_week(&self) -> u32 {
        let ordinal = self.day_of_year() as i32;
        let weekday = self.weekday() as i32 + 1;
        (((ordinal - weekday + 10) / 7).max(1)) as u32
    }
}

pub const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
pub const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A practical subset of java.time patterns: E, d, M, y, D, H, h, m, a and 'quoted' text.
pub fn format_date(pattern: &str, t: &Sample) -> String {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '\'' {
                out.push(chars[j]);
                j += 1;
            }
            if j == i + 1 && j < chars.len() {
                out.push('\'');
            }
            i = j + 1;
            continue;
        }
        let mut n = 1;
        while i + n < chars.len() && chars[i + n] == c {
            n += 1;
        }
        let weekday = WEEKDAYS[t.weekday() as usize];
        let month = MONTHS[t.month as usize - 1];
        match c {
            'E' => out.push_str(if n >= 4 { weekday } else { &weekday[..3] }),
            'd' => out.push_str(&if n >= 2 {
                format!("{:02}", t.day)
            } else {
                t.day.to_string()
            }),
            'M' | 'L' => out.push_str(&match n {
                1 => t.month.to_string(),
                2 => format!("{:02}", t.month),
                3 => month[..3].to_string(),
                _ => month.to_string(),
            }),
            'y' | 'u' => out.push_str(&if n == 2 {
                format!("{:02}", t.year % 100)
            } else {
                t.year.to_string()
            }),
            'D' => out.push_str(&t.day_of_year().to_string()),
            'H' => out.push_str(&format!("{:0w$}", t.hour, w = n)),
            'h' => out.push_str(&format!("{:0w$}", (t.hour + 11) % 12 + 1, w = n)),
            'm' => out.push_str(&format!("{:02}", t.minute)),
            'a' => out.push_str(if t.hour < 12 { "AM" } else { "PM" }),
            'w' => out.push_str(&t.iso_week().to_string()),
            _ => {
                for _ in 0..n {
                    out.push(c);
                }
            }
        }
        i += n;
    }
    out
}

/// Expand `{weekday}`, `{date}`, `{place}`, `{dayOfYear}`, `{year}`, `{week}`.
pub fn expand_placeholders(text: &str, t: &Sample, place: &str) -> String {
    text.replace("{weekday}", WEEKDAYS[t.weekday() as usize])
        .replace("{date}", &format_date("d MMMM", t))
        .replace("{place}", place)
        .replace("{dayOfYear}", &t.day_of_year().to_string())
        .replace("{year}", &t.year.to_string())
        .replace("{week}", &t.iso_week().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built_in(id: &str) -> Editor {
        let (_, json) = crate::design_home::BUILT_IN
            .iter()
            .find(|(i, _)| *i == id)
            .unwrap();
        Editor::from_json(json).unwrap()
    }

    #[test]
    fn card_glass_props_are_typed_and_round_trip() {
        let applist = spec("applist").expect("applist");
        let opacity = applist.props.iter().find(|p| p.name == "bodyOpacity").unwrap();
        let blur = applist.props.iter().find(|p| p.name == "backdropBlur").unwrap();
        assert_eq!((opacity.min, opacity.max), (Some(0.2), Some(1.0)));
        assert_eq!((blur.min, blur.max), (Some(0.0), Some(32.0)));
        let source = json!({
            "schemaVersion":1,
            "surfaces":{"home":{"widgets":[
                {"id":"apps","type":"applist","rect":{"x":0,"y":0,"w":800,"h":400},"props":{}}
            ]}}
        }).to_string();
        let mut e = Editor::from_json(&source).unwrap();
        assert!(e.set_prop("apps", "bodyOpacity", Some(json!(0.55)), None));
        assert!(e.set_prop("apps", "backdropBlur", Some(json!(16.5)), None));
        assert_eq!(e.doc()["surfaces"]["home"]["widgets"][0]["props"]["bodyOpacity"], json!(0.55));
        assert_eq!(e.doc()["surfaces"]["home"]["widgets"][0]["props"]["backdropBlur"], json!(16.5));
        let saved = e.doc().to_string();
        let reopened = Editor::from_json(&saved).unwrap();
        assert_eq!(reopened.doc()["surfaces"]["home"]["widgets"][0]["props"]["bodyOpacity"], json!(0.55));
        assert_eq!(reopened.doc()["surfaces"]["home"]["widgets"][0]["props"]["backdropBlur"], json!(16.5));
        e.set_prop("apps", "bodyOpacity", None, None);
        e.set_prop("apps", "backdropBlur", None, None);
        assert!(e.doc()["surfaces"]["home"]["widgets"][0]["props"].get("bodyOpacity").is_none());
        assert!(e.doc()["surfaces"]["home"]["widgets"][0]["props"].get("backdropBlur").is_none());
    }

    #[test]
    fn specs_embed_all_widgets_with_defaults() {
        assert_eq!(specs().len(), 28);
        let clock = spec("clock").unwrap();
        assert_eq!((clock.min_w, clock.min_h), (320, 120));
        let face = clock.props.iter().find(|p| p.name == "face").unwrap();
        assert_eq!(face.kind, Kind::Enum);
        assert!(face.values.contains(&"words".to_string()));
        assert_eq!(
            spec("dock")
                .unwrap()
                .props
                .iter()
                .find(|p| p.name == "apps")
                .unwrap()
                .kind,
            Kind::IdList
        );
    }

    #[test]
    fn add_picker_offers_every_public_widget_once() {
        let groups = picker_groups();
        let visible: Vec<&str> = groups
            .iter()
            .flat_map(|group| group.specs.iter().map(|spec| spec.type_name.as_str()))
            .collect();
        let mut unique = visible.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(
            unique.len(),
            visible.len(),
            "a widget appears in more than one picker section"
        );
        let mut expected = 0;
        for spec in specs() {
            if INTERNAL_ONLY_WIDGETS.contains(&spec.type_name.as_str()) {
                continue;
            }
            expected += 1;
            assert!(
                picker_category(&spec.type_name).is_some(),
                "{} needs a PICKER_CATEGORIES entry or INTERNAL_ONLY_WIDGETS",
                spec.type_name
            );
            assert!(
                unique.contains(&spec.type_name.as_str()),
                "{} is not reachable from the Add picker",
                spec.type_name
            );
        }
        assert_eq!(
            visible.len(),
            expected,
            "every embedded public spec must be offered"
        );
        for ty in ["radar", "hardware", "calendar"] {
            assert!(unique.contains(&ty), "{ty} must be offered by the Add picker");
        }
        assert!(groups.iter().all(|group| !group.title.is_empty()));
        assert!(groups.iter().all(|group| !group.specs.is_empty()));
    }

    #[test]
    fn every_widget_schema_is_embedded_or_internal() {
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../schema/widgets");
        let mut files: Vec<String> = std::fs::read_dir(&dir)
            .expect("read schema/widgets")
            .filter_map(|entry| {
                let path = entry.expect("widget entry").path();
                (path.extension().and_then(|ext| ext.to_str()) == Some("json"))
                    .then(|| path.file_stem().unwrap().to_str().unwrap().to_owned())
            })
            .collect();
        files.sort();
        assert!(!files.is_empty(), "no widget schemas found in {dir:?}");
        for ty in files {
            assert!(
                spec(&ty).is_some() || INTERNAL_ONLY_WIDGETS.contains(&ty.as_str()),
                "schema/widgets/{ty}.json is not embedded in SPEC_FILES and is not internal-only"
            );
        }
    }

    #[test]
    fn new_picker_widgets_insert_with_usable_defaults() {
        let mut editor = Editor::new(json!({
            "schemaVersion": 1,
            "surfaces": {"home": {"widgets": []}},
        }));
        for (ty, expected) in [
            ("radar", (640, 360)),
            ("hardware", (480, 260)),
            ("calendar", (420, 330)),
        ] {
            assert_eq!(default_size(ty), expected, "{ty} default size");
            let id = editor.add_widget(ty).expect("spec exists");
            let widget = editor.widget(&id).expect("inserted widget");
            let rect = Rect::of(widget);
            assert_eq!((rect.w, rect.h), expected, "{ty} inserted rect");
            for prop in &spec(ty).unwrap().props {
                assert_eq!(
                    widget["props"][prop.name.as_str()], prop.default,
                    "{ty} prop {} must start at its schema default",
                    prop.name
                );
            }
        }
    }

    #[test]
    fn built_ins_load_and_validate_without_errors() {
        for (id, json) in crate::design_home::BUILT_IN {
            let editor = Editor::from_json(json).unwrap();
            assert_eq!(editor.meta("id"), id);
            let errors: Vec<_> = editor
                .validate()
                .into_iter()
                .filter(|i| i.level == Level::Error)
                .collect();
            assert!(errors.is_empty(), "{id}: {errors:?}");
        }
    }

    #[test]
    fn unknown_keys_survive_edits() {
        let mut e = built_in("broadsheet");
        let fetch = e.doc()["sources"][1]["fetch"].clone();
        assert_eq!(fetch, json!("device"));
        e.move_to("masthead", 200, 200);
        e.set_source_type(1, "nasa");
        assert_eq!(e.doc()["sources"][1]["fetch"], fetch);
        assert_eq!(e.doc()["sources"][1]["type"], "nasa");
        assert_eq!(e.doc()["theme"]["fonts"]["headline"]["axes"]["opsz"], 72);
    }

    #[test]
    fn move_snaps_clamps_and_respects_locks() {
        let mut e = built_in("departures");
        e.move_to("flip", 1301, 53);
        assert_eq!(
            Rect::of(e.widget("flip").unwrap()),
            Rect::new(1304, 56, 524, 128)
        );
        e.move_to("flip", 5000, -5000);
        let r = Rect::of(e.widget("flip").unwrap());
        assert_eq!((r.x, r.y), (CANVAS_W - KEEP, KEEP - r.h));
        e.snap = false;
        e.move_to("flip", 101, 99);
        assert_eq!(Rect::of(e.widget("flip").unwrap()).x, 101);
        e.toggle_locked("flip");
        assert!(!e.move_to("flip", 400, 400));
        e.select(Some("flip".into()));
        assert!(!e.nudge(10, 0));
    }

    #[test]
    fn resize_keeps_minimum_and_aspect() {
        let start = Rect::new(100, 100, 200, 100);
        let r = resize_rect(start, Handle::SE, -1000, -1000, false, true);
        assert_eq!((r.w, r.h), (MIN_SIDE, MIN_SIDE));
        let r = resize_rect(start, Handle::E, 37, 0, false, true);
        assert_eq!(r, Rect::new(100, 100, 236, 100));
        let r = resize_rect(start, Handle::SE, 200, 10, true, false);
        assert_eq!((r.w, r.h), (400, 200));
        let r = resize_rect(start, Handle::NW, -100, 0, true, false);
        assert_eq!(r, Rect::new(0, 50, 300, 150));
    }

    #[test]
    fn undo_redo_history_is_bounded_and_gestures_are_one_step() {
        let mut e = built_in("ma");
        let original = e.doc().clone();
        for i in 0..300 {
            e.set_style("time", "size", Some(json!(100 + i)), None);
        }
        e.begin_gesture();
        for x in 0..10 {
            e.move_to("time", 96 + x * 8, 296);
        }
        e.end_gesture();
        let mut steps = 0;
        while e.undo() {
            steps += 1;
        }
        assert_eq!(steps, HISTORY_LIMIT_SNAPSHOTS);
        assert_eq!(e.widget("time").unwrap()["style"]["size"], 144);
        assert!(e.dirty());
        while e.redo() {}
        assert_eq!(Rect::of(e.widget("time").unwrap()).x, 168);
        assert!(e.dirty());
        e.revert();
        assert_eq!(e.doc(), &original);
        assert!(e.undo(), "revert itself can be undone");
    }

    #[test]
    fn typing_coalesces_into_one_step() {
        let mut e = built_in("ma");
        for text in ["I", "It", "It i", "It is"] {
            e.set_prop("words", "text", Some(json!(text)), Some("prop:words:text"));
        }
        assert!(e.undo());
        assert!(!e.can_undo());
        assert_eq!(
            e.doc()["surfaces"]["home"]["widgets"][5]["props"]["text"],
            built_in("ma").doc()["surfaces"]["home"]["widgets"][5]["props"]["text"]
        );
    }

    #[test]
    fn add_duplicate_delete_and_z() {
        let mut e = built_in("bauhaus");
        let id = e.add_widget("forecast").unwrap();
        let w = e.widget(&id).unwrap();
        assert_eq!(w["props"]["days"], 5);
        assert_eq!(w["props"]["style"], "columns");
        assert_eq!(e.selected.as_deref(), Some(id.as_str()));
        let copy = e.duplicate(&id).unwrap();
        assert_ne!(copy, id);
        let a = Rect::of(e.widget(&id).unwrap());
        let b = Rect::of(e.widget(&copy).unwrap());
        assert_eq!((b.x - a.x, b.y - a.y), (24, 24));
        let top = e.hit_test((b.x + 4) as f32, (b.y + 4) as f32);
        assert_eq!(top.as_deref(), Some(copy.as_str()));
        e.z_extreme(&id, true);
        assert_eq!(
            e.hit_test((b.x + 4) as f32, (b.y + 4) as f32).as_deref(),
            Some(id.as_str())
        );
        e.toggle_visible(&id);
        assert_eq!(
            e.hit_test((b.x + 4) as f32, (b.y + 4) as f32).as_deref(),
            Some(copy.as_str())
        );
        assert!(e.delete(&copy));
        assert!(e.widget(&copy).is_none());
        let shape = e.add_widget("shape").unwrap();
        assert_eq!(e.widget(&shape).unwrap()["props"]["fill"], "accent");
        let dock = e.add_widget("dock").unwrap();
        assert_eq!(e.widget(&dock).unwrap()["focusable"], true);
    }

    #[test]
    fn colors_fonts_and_rename_references() {
        let mut e = built_in("bauhaus");
        assert!(e.set_color("red", "#ff0000").is_ok());
        assert_eq!(e.doc()["theme"]["colors"]["red"], "#FF0000FF");
        assert!(e.set_color("red", "nope").is_err());
        e.rename_color("yellow", "sun").unwrap();
        assert!(e.doc()["theme"]["colors"]["yellow"].is_null());
        assert_eq!(e.widget("sun-disc").unwrap()["props"]["fill"], "sun");
        assert_eq!(e.widget("blocks").unwrap()["props"]["palette"][1], "sun");
        assert!(
            e.widget("sun-disc").unwrap().get("style").is_none(),
            "no placeholder objects created"
        );
        assert!(e.doc()["surfaces"]["home"].get("motion").is_none());
        e.add_color("mint", "#AAFFCC").unwrap();
        assert!(e.add_color("mint", "#000000").is_err());
        e.set_font_field("words", "family", Some(json!("Unbounded")), None);
        assert_eq!(font(e.doc(), "words").family, "Unbounded");
        let t = e.add_font_token("caption").unwrap();
        assert_eq!(font(e.doc(), &t).family, font(e.doc(), "body").family);
    }

    #[test]
    fn sources_switch_type_and_guard_removal() {
        let mut e = built_in("ma");
        assert!(e.set_source_type(0, "gradient"));
        let s = &e.doc()["sources"][0];
        assert_eq!(s["id"], "sky");
        assert_eq!(s["colors"].as_array().unwrap().len(), 2);
        assert!(s.get("queries").is_none());
        assert!(e.remove_source(0).is_err());
        let id = e.add_source("urls");
        let index = e.source_index(&id).unwrap();
        assert!(e.remove_source(index).is_ok());
        e.set_background("scrim", Some(json!(0.5)), None);
        assert_eq!(e.background()["scrim"], 0.5);
    }

    #[test]
    fn location_meta_motion_and_surfaces() {
        let mut e = built_in("ma");
        e.set_location("latitude", Some(json!(51.5)), None);
        assert_eq!(e.doc()["location"]["latitude"], 51.5);
        e.clear_location();
        assert!(e.doc().get("location").is_none());
        e.rename("Quiet Evening");
        assert_eq!(e.meta("id"), "quiet-evening");
        e.set_motion(
            MotionScope::Theme,
            "entrance",
            "type",
            Some(json!("rise")),
            None,
        );
        assert_eq!(e.motion(MotionScope::Theme)["entrance"]["type"], "rise");
        e.set_surface("screensaver");
        assert_eq!(e.widgets().len(), 1);
        e.set_motion(
            MotionScope::Surface,
            "ambient",
            "overlay",
            Some(json!("grain")),
            None,
        );
        assert_eq!(
            e.doc()["surfaces"]["screensaver"]["motion"]["ambient"]["overlay"],
            "grain"
        );
        e.rename_widget("ss-time", "big-time").unwrap();
        assert_eq!(e.selected.as_deref(), Some("big-time"));
    }

    #[test]
    fn validation_reports_size_ids_and_sources() {
        let mut e = built_in("ma");
        e.set_background("source", Some(json!("missing")), None);
        e.set_prop("words", "text", Some(json!("x".repeat(1024 * 1024))), None);
        let issues = e.validate();
        assert!(
            !issues
                .iter()
                .any(|i| i.level == Level::Error && i.text.contains("KB")),
            "a large document is not rejected by a total-size cap: {issues:?}"
        );
        assert!(
            issues
                .iter()
                .any(|i| i.level == Level::Error && i.text.contains("missing source"))
        );
    }

    #[test]
    fn alignment_snaps_to_center_and_neighbours() {
        let (x, y, guides) = align_snap(
            Rect::new(757, 300, 400, 100),
            &[Rect::new(100, 404, 300, 50)],
            6,
        );
        assert_eq!(x, Some(760), "centered on the canvas");
        assert_eq!(y, Some(304), "bottom meets the neighbour's top");
        assert_eq!(guides, vec![Guide::V(960), Guide::H(404)]);
        let (x, y, guides) = align_snap(Rect::new(500, 700, 10, 10), &[], 6);
        assert_eq!((x, y), (None, None));
        assert!(guides.is_empty());
    }

    #[test]
    fn dates_and_placeholders() {
        let t = Sample::parse("2026-10-20", 10, 20);
        assert_eq!(t.weekday(), 1);
        assert_eq!(
            format_date("EEEE, d MMMM yyyy", &t),
            "Tuesday, 20 October 2026"
        );
        assert_eq!(
            format_date("EEE dd MMM yyyy '· DAY' D", &t),
            "Tue 20 Oct 2026 · DAY 293"
        );
        assert_eq!(
            expand_placeholders("Vol. {year} · No. {dayOfYear}", &t, "Oslo"),
            "Vol. 2026 · No. 293"
        );
        assert_eq!(t.iso_week(), 43);
    }

    #[test]
    fn files_round_trip_atomically() {
        let dir =
            std::env::temp_dir().join(format!("remotif-designer-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let e = built_in("broadsheet");
        let path = new_path(&dir, &e.meta("id"));
        write_atomic(&path, &e.pretty_json()).unwrap();
        assert_eq!(
            new_path(&dir, "broadsheet").file_name().unwrap(),
            "broadsheet-2.json"
        );
        write_atomic(&path, &e.pretty_json()).unwrap();
        let (saved, errors) = list_saved(&dir);
        assert!(errors.is_empty());
        assert_eq!(saved.len(), 1);
        assert_eq!(&saved[0].doc, e.doc());
        std::fs::write(dir.join("bad.json"), "{").unwrap();
        assert_eq!(list_saved(&dir).1.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
