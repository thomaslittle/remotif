//! Renders a launcher design surface for the Designer: backgrounds, sources and
//! every widget type with representative sample content, in the design's own
//! bundled fonts and colors. Not pixel-identical to Android, but faithful in
//! layout, typography and color so a person can design with it.
use crate::designer_model::{self as m, Font, Rect, Sample};
use gpui::{prelude::*, *};
use serde_json::Value;
use std::{cell::RefCell, collections::HashMap, f32::consts::PI, sync::OnceLock};

/// Built-in documents are immutable; parse them once, not on every app poll.
pub fn built_in_documents() -> &'static [(String, Value)] {
    static DOCUMENTS: OnceLock<Vec<(String, Value)>> = OnceLock::new();
    DOCUMENTS.get_or_init(|| {
        crate::design_home::BUILT_IN
            .iter()
            .map(|(id, json)| {
                (
                    id.to_string(),
                    serde_json::from_str(json).expect("valid built-in design"),
                )
            })
            .collect()
    })
}

/// Retain a bounded set of independently invalidated preview subtrees. App
/// polling can redraw the shell without rebuilding static design typography,
/// layout and decorative canvas geometry.
#[derive(Default)]
pub struct PreviewCache(RefCell<HashMap<String, Entity<Preview>>>);

impl PreviewCache {
    pub fn stage(&self, key: String, scene: &Scene, cx: &mut App) -> AnyElement {
        let mut entries = self.0.borrow_mut();
        let view = if let Some(view) = entries.get(&key)
            && view.read(cx).matches(scene)
        {
            view.clone()
        } else {
            // This runs during the parent's render. Notifying an existing
            // entity here does not invalidate GPUI's current-frame cache or
            // schedule another frame. Give a changed scene a fresh identity so
            // a single edit or minute tick paints now, without a second input.
            let view = cx.new(|_| Preview::new(scene));
            // Bound retained documents without evicting the whole visible set.
            // Overflow entries still get the visibility check below.
            if entries.len() < 64 || entries.contains_key(&key) {
                entries.insert(key, view.clone());
            }
            view
        };
        let width = px(scene.width);
        let height = px(scene.width * 9. / 16.);
        // GPUI cached views still render and lay out when their absolute bounds
        // or clip changes. Scrolling used to rebuild every preview, including
        // the entire offscreen library. Keep its layout slot, but enter the
        // full-fidelity subtree only when it intersects the current clip.
        canvas(
            move |bounds, window, cx| {
                let visible = bounds.intersect(&window.content_mask().bounds);
                if visible.size.width <= px(0.) || visible.size.height <= px(0.) {
                    return None;
                }
                let mut element = view
                    .cached(
                        StyleRefinement::default()
                            .w(width)
                            .h(height)
                            .flex_shrink_0(),
                    )
                    .into_any_element();
                element.layout_as_root(bounds.size.into(), window, cx);
                element.prepaint_at(bounds.origin, window, cx);
                Some(element)
            },
            |_, element, window, cx| {
                if let Some(mut element) = element {
                    element.paint(window, cx);
                }
            },
        )
        .w(width)
        .h(height)
        .flex_shrink_0()
        .into_any_element()
    }
}

struct Preview {
    doc: Value,
    surface: String,
    width: f32,
    t: Sample,
    sky_hour: f32,
    labels: bool,
}
impl Preview {
    fn new(scene: &Scene) -> Self {
        Self {
            doc: scene.doc.clone(),
            surface: scene.surface.to_owned(),
            width: scene.width,
            t: scene.t,
            sky_hour: scene.sky_hour,
            labels: scene.labels,
        }
    }
    fn matches(&self, scene: &Scene) -> bool {
        self.width == scene.width
            && self.surface == scene.surface
            && self.t == scene.t
            && self.sky_hour == scene.sky_hour
            && self.labels == scene.labels
            && self.doc == *scene.doc
    }
}
impl Render for Preview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        stage(&Scene {
            doc: &self.doc,
            surface: &self.surface,
            width: self.width,
            t: self.t,
            sky_hour: self.sky_hour,
            labels: self.labels,
        })
    }
}

// ---------------------------------------------------------------- fonts

const FONT_FILES: [&[u8]; 33] = [
    include_bytes!("../../../../brand/fonts/designs/anton/anton_regular.ttf"),
    include_bytes!("../../../../brand/fonts/designs/archivoblack/archivoblack_regular.ttf"),
    include_bytes!("../../../../brand/fonts/designs/montserrat/montserrat.ttf"),
    include_bytes!("../../../../brand/fonts/designs/oswald/oswald.ttf"),
    include_bytes!("../../../../brand/fonts/designs/leaguespartan/leaguespartan.ttf"),
    include_bytes!("../../../../brand/fonts/designs/lilitaone/lilitaone_regular.ttf"),
    include_bytes!("../../../../brand/fonts/designs/jaro/jaro.ttf"),
    include_bytes!("../../../../editor/vendor/bezel-ui/assets/fonts/Geist.ttf"),
    include_bytes!("../../../../brand/fonts/designs/instrument_serif.ttf"),
    include_bytes!("../../../../brand/fonts/designs/instrument_serif_italic.ttf"),
    include_bytes!("../../../../brand/fonts/designs/rethinksans/rethinksans.ttf"),
    include_bytes!("../../../../brand/fonts/designs/inter/inter.ttf"),
    include_bytes!("../../../../brand/fonts/designs/poppins/poppins_regular.ttf"),
    include_bytes!("../../../../brand/fonts/designs/poppins/poppins_medium.ttf"),
    include_bytes!("../../../../brand/fonts/designs/poppins/poppins_semibold.ttf"),
    include_bytes!("../../../../brand/fonts/designs/poppins/poppins_bold.ttf"),
    include_bytes!("../../../../brand/fonts/designs/poppins/poppins_extrabold.ttf"),
    include_bytes!("../../../../brand/fonts/designs/poppins/poppins_black.ttf"),
    include_bytes!("../../../../brand/fonts/designs/poppins/poppins_thin.ttf"),
    include_bytes!("../../../../brand/fonts/designs/poppins/poppins_extralight.ttf"),
    include_bytes!("../../../../brand/fonts/designs/poppins/poppins_light.ttf"),
    include_bytes!("../../../../brand/fonts/designs/fraunces.ttf"),
    include_bytes!("../../../../brand/fonts/designs/plex_mono.ttf"),
    include_bytes!("../../../../brand/fonts/designs/plex_mono_medium.ttf"),
    include_bytes!("../../../../brand/fonts/designs/space_grotesk.ttf"),
    include_bytes!("../../../../brand/fonts/designs/jetbrains_mono.ttf"),
    include_bytes!("../../../../brand/fonts/designs/bebas_neue.ttf"),
    include_bytes!("../../../../brand/fonts/designs/bricolage.ttf"),
    include_bytes!("../../../../brand/fonts/designs/syne.ttf"),
    include_bytes!("../../../../brand/fonts/designs/cormorant.ttf"),
    include_bytes!("../../../../brand/fonts/designs/unbounded.ttf"),
    include_bytes!("../../../../brand/fonts/designs/barlow_condensed_medium.ttf"),
    include_bytes!("../../../../brand/fonts/designs/barlow_condensed_semibold.ttf"),
];

thread_local! {static NAMES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };}

/// Register the design families with GPUI (Outfit is registered by the theme).
pub fn register_fonts(cx: &mut App) {
    use std::borrow::Cow;
    thread_local! {static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };}
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let fonts = FONT_FILES
        .iter()
        .map(|bytes| Cow::Borrowed(*bytes))
        .collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("Designer fonts could not be registered: {error}");
    }
    let names = cx.text_system().all_font_names();
    NAMES.with(|n| *n.borrow_mut() = names);
}

/// Family names GPUI reports for the bundled design fonts, for diagnostics.
#[cfg(any(test, feature = "headless"))]
pub fn registered_families() -> Vec<String> {
    NAMES.with(|n| {
        n.borrow()
            .iter()
            .filter(|name| {
                m::FAMILIES.iter().any(|f| name.starts_with(f))
                    || name.contains("arlow")
                    || name.contains("Plex")
                    || name.starts_with("Geist")
            })
            .cloned()
            .collect()
    })
}

/// Map a contract family to the GPUI family that carries it at this weight.
pub fn gpui_family(family: &str, weight: f32) -> SharedString {
    let family = if m::FAMILIES.contains(&family) {
        family
    } else {
        "Outfit"
    };
    NAMES.with(|names| {
        let names = names.borrow();
        let has = |name: &str| names.iter().any(|n| n == name);
        // Static families split by weight register under their style names.
        let split = match family {
            "Barlow Condensed" => Some(if weight >= 600. {
                "Barlow Condensed SemiBold"
            } else {
                "Barlow Condensed Medium"
            }),
            "IBM Plex Mono" if weight >= 500. => Some("IBM Plex Mono Medium"),
            _ => None,
        };
        if let Some(name) = split
            && has(name)
        {
            return name.into();
        }
        if names.is_empty() || has(family) {
            return family.into();
        }
        // Variable files may register under a named instance ("Fraunces 9pt"),
        // and DirectWrite groups Barlow Condensed under its WWS family "Barlow".
        names
            .iter()
            .find(|n| n.starts_with(family))
            .or_else(|| {
                names
                    .iter()
                    .filter(|n| n.len() >= 4 && family.starts_with(n.as_str()))
                    .max_by_key(|n| n.len())
            })
            .map(|n| SharedString::from(n.clone()))
            .unwrap_or_else(|| family.into())
    })
}

// ---------------------------------------------------------------- scene

pub struct Scene<'a> {
    pub doc: &'a Value,
    pub surface: &'a str,
    /// Stage width in pixels; height is 9/16 of it.
    pub width: f32,
    pub t: Sample,
    /// Hour of day (0–24) the sky shows.
    pub sky_hour: f32,
    /// Show source labels and empty-surface hints (the editing stage, not thumbnails).
    pub labels: bool,
}

impl Scene<'_> {
    fn s(&self) -> f32 {
        self.width / m::CANVAS_W as f32
    }
    fn u(&self, units: f32) -> Pixels {
        px(units * self.s())
    }
    pub fn color(&self, value: &str) -> Hsla {
        rgba8(m::resolve_color(self.doc, value))
    }
    fn place(&self) -> String {
        self.doc["location"]["place"]
            .as_str()
            .filter(|p| !p.is_empty())
            .unwrap_or("Home")
            .to_string()
    }
    fn fahrenheit(&self) -> bool {
        self.doc["location"]["units"].as_str() == Some("fahrenheit")
    }
    fn latitude(&self) -> f32 {
        self.doc["location"]["latitude"].as_f64().unwrap_or(40.7) as f32
    }
}

pub fn rgba8(c: [u8; 4]) -> Hsla {
    Rgba {
        r: c[0] as f32 / 255.,
        g: c[1] as f32 / 255.,
        b: c[2] as f32 / 255.,
        a: c[3] as f32 / 255.,
    }
    .into()
}
fn hex(c: u32) -> Hsla {
    rgb(c).into()
}
fn with_alpha(mut c: Hsla, a: f32) -> Hsla {
    c.a *= a;
    c
}
fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b): (Rgba, Rgba) = (a.into(), b.into());
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
    .into()
}

/// One full surface at `scene.width`.
pub fn stage(scene: &Scene) -> Div {
    let surface = &scene.doc["surfaces"][scene.surface];
    let widgets = surface["widgets"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let motion = motion_for(scene.doc, scene.surface);
    let height = scene.width * 9. / 16.;
    div()
        .relative()
        .w(px(scene.width))
        .h(px(height))
        .flex_shrink_0()
        .overflow_hidden()
        .bg(hex(0x000000))
        .child(background(scene, &surface["background"], &motion))
        .children(
            m::draw_order(widgets)
                .into_iter()
                .map(|i| &widgets[i])
                .filter(|w| w["visible"].as_bool() != Some(false))
                .map(|w| widget(scene, w, &motion)),
        )
        .when(scene.labels && widgets.is_empty(), |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(chip(
                        "This surface is empty · add a widget from the toolbar",
                    )),
            )
        })
}

fn motion_for(doc: &Value, surface: &str) -> Value {
    let own = &doc["surfaces"][surface]["motion"];
    if own.is_object() {
        own.clone()
    } else {
        doc["theme"]["motion"].clone()
    }
}

fn chip(text: impl Into<SharedString>) -> Div {
    div()
        .px(px(8.))
        .py(px(3.))
        .rounded(px(6.))
        .bg(with_alpha(hex(0x000000), 0.55))
        .border(px(1.))
        .border_color(with_alpha(hex(0xffffff), 0.14))
        .font_family(crate::theme::FONT)
        .text_size(px(11.))
        .line_height(px(15.))
        .text_color(with_alpha(hex(0xffffff), 0.82))
        .child(text.into())
}

// ---------------------------------------------------------------- backgrounds

fn source<'a>(doc: &'a Value, id: &str) -> Option<&'a Value> {
    doc["sources"]
        .as_array()?
        .iter()
        .find(|s| s["id"].as_str() == Some(id))
}

/// Color transform for image placeholders: grayscale, duotone and tint.
#[derive(Clone)]
struct Tone {
    grayscale: bool,
    duotone: Option<(Hsla, Hsla)>,
    tint: Option<Hsla>,
}
impl Tone {
    fn of(scene: &Scene, spec: &Value) -> Self {
        let duotone = spec["duotone"]
            .as_array()
            .filter(|d| d.len() == 2)
            .map(|d| {
                (
                    scene.color(d[0].as_str().unwrap_or("#000000FF")),
                    scene.color(d[1].as_str().unwrap_or("#FFFFFFFF")),
                )
            });
        Self {
            grayscale: spec["grayscale"].as_bool() == Some(true),
            duotone,
            tint: spec["tint"].as_str().map(|t| scene.color(t)),
        }
    }
    fn apply(&self, c: Hsla) -> Hsla {
        let mut c = c;
        if let Some((dark, light)) = self.duotone {
            let rgba: Rgba = c.into();
            let lum = 0.2126 * rgba.r + 0.7152 * rgba.g + 0.0722 * rgba.b;
            let mut out = mix(dark, light, lum.clamp(0., 1.));
            out.a = c.a;
            return out;
        }
        if self.grayscale {
            c.s = 0.;
        }
        if let Some(tint) = self.tint {
            let (a, t): (Rgba, Rgba) = (c.into(), tint.into());
            c = Rgba {
                r: a.r * t.r,
                g: a.g * t.g,
                b: a.b * t.b,
                a: a.a,
            }
            .into();
        }
        c
    }
}

fn background(scene: &Scene, bg: &Value, motion: &Value) -> Div {
    let src = bg["source"].as_str().and_then(|id| source(scene.doc, id));
    let kind = src.and_then(|s| s["type"].as_str()).unwrap_or("solid");
    let tone = Tone::of(scene, bg);
    let mut layer = div().absolute().inset_0().overflow_hidden();
    layer = match (kind, src) {
        ("solid", Some(s)) => {
            layer.bg(tone.apply(scene.color(s["color"].as_str().unwrap_or("#000000FF"))))
        }
        ("gradient", Some(s)) => {
            let colors: Vec<Hsla> = s["colors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c.as_str())
                .map(|c| tone.apply(scene.color(c)))
                .collect();
            layer.child(gradient(
                &colors,
                s["angle"].as_f64().unwrap_or(180.) as f32,
            ))
        }
        ("sky", _) => layer.child(gradient(&sky(scene.sky_hour).map(|c| tone.apply(c)), 180.)),
        (_, None) => layer.bg(hex(0x000000)),
        (kind, Some(s)) => layer.child(photo(scene, kind, s, &tone, scene.labels)),
    };
    let scrim = bg["scrim"].as_f64().unwrap_or(0.) as f32;
    let scrim_color = scene.color(bg["scrimColor"].as_str().unwrap_or("#000000FF"));
    if scrim > 0. {
        let dark = with_alpha(scrim_color, scrim);
        let clear = with_alpha(scrim_color, 0.);
        layer = layer.child(match bg["gradient"].as_str() {
            Some("bottom") => div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(clear, 0.),
                linear_color_stop(dark, 1.),
            )),
            Some("top") => div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(dark, 0.),
                linear_color_stop(clear, 1.),
            )),
            Some("left") => div().absolute().inset_0().bg(linear_gradient(
                90.,
                linear_color_stop(dark, 0.15),
                linear_color_stop(with_alpha(scrim_color, scrim * 0.25), 1.),
            )),
            Some("radial") => div().absolute().inset_0().shadow(vec![BoxShadow {
                color: dark,
                offset: point(px(0.), px(0.)),
                blur_radius: px(scene.width * 0.3),
                spread_radius: px(scene.width * 0.02),
                inset: true,
            }]),
            _ => div().absolute().inset_0().bg(dark),
        });
    }
    let vignette = bg["vignette"].as_f64().unwrap_or(0.) as f32;
    if vignette > 0. {
        layer = layer.child(div().absolute().inset_0().shadow(vec![BoxShadow {
            color: with_alpha(hex(0x000000), vignette.min(1.)),
            offset: point(px(0.), px(0.)),
            blur_radius: px(scene.width * 0.22),
            spread_radius: px(scene.width * 0.01),
            inset: true,
        }]));
    }
    // Ambient and overlay effects, frozen at one frame.
    let ambient = &motion["ambient"];
    for (effect, intensity) in [
        (
            ambient["type"].as_str().unwrap_or("none"),
            ambient["intensity"].as_f64().unwrap_or(0.6) as f32,
        ),
        (
            ambient["overlay"].as_str().unwrap_or("none"),
            ambient["overlayIntensity"].as_f64().unwrap_or(0.2) as f32,
        ),
    ] {
        if let Some(el) = effect_layer(scene, effect, intensity, ambient) {
            layer = layer.child(el);
        }
    }
    layer
}

/// Linear gradient with any number of stops. GPUI draws two stops at a time, so
/// axis-aligned gradients are built from bands; other angles use the end colors.
fn gradient(colors: &[Hsla], angle: f32) -> Div {
    let base = div().absolute().inset_0();
    match colors.len() {
        0 => return base.bg(hex(0x000000)),
        1 => return base.bg(colors[0]),
        _ => {}
    }
    let a = angle.rem_euclid(360.);
    let axis = [0., 90., 180., 270.]
        .into_iter()
        .find(|v: &f32| (a - v).abs() < 1.);
    let Some(axis) = axis else {
        return base.bg(linear_gradient(
            a,
            linear_color_stop(colors[0], 0.),
            linear_color_stop(*colors.last().unwrap(), 1.),
        ));
    };
    let mut stops: Vec<Hsla> = colors.to_vec();
    if axis == 0. || axis == 270. {
        stops.reverse();
    }
    let vertical = axis == 0. || axis == 180.;
    base.flex()
        .when(vertical, |d| d.flex_col())
        .children(stops.windows(2).map(|pair| {
            div().flex_1().bg(linear_gradient(
                if vertical { 180. } else { 90. },
                linear_color_stop(pair[0], 0.),
                linear_color_stop(pair[1], 1.),
            ))
        }))
}

/// A representative sky for an hour of the day, top to bottom.
pub fn sky(hour: f32) -> [Hsla; 3] {
    let h = hour.rem_euclid(24.);
    let (a, b, c) = if !(5. ..21.).contains(&h) {
        (0x070D1F, 0x14203F, 0x26355A)
    } else if h < 7.5 {
        (0x24305C, 0xC86F6A, 0xF4B886)
    } else if h < 17. {
        (0x2F6FCF, 0x6FA7E6, 0xC4E0F6)
    } else if h < 19. {
        (0x2E2A5E, 0xC25B78, 0xF2A35C)
    } else {
        (0x111A3A, 0x3B3466, 0x8A5A7A)
    };
    [hex(a), hex(b), hex(c)]
}

/// Placeholder for image sources: deep space for NASA, a landscape photo tone
/// for Wikimedia, a neutral photo for links and feeds.
fn photo(_scene: &Scene, kind: &str, src: &Value, tone: &Tone, label: bool) -> Div {
    let t = tone.clone();
    let mut d = div().absolute().inset_0().overflow_hidden();
    match kind {
        "nasa" => {
            d = d.child(gradient(
                &[hex(0x060914), hex(0x15102E), hex(0x0B1A2E)].map(|c| t.apply(c)),
                135.,
            ));
            let blobs = [
                (0.62, 0.38, 0.42, 0xB0407E, 0.30),
                (0.74, 0.55, 0.30, 0x2A9DB5, 0.26),
                (0.55, 0.28, 0.22, 0xF0A35A, 0.18),
                (0.3, 0.7, 0.35, 0x3A2E8A, 0.25),
            ];
            let t2 = t.clone();
            d = d.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let w = f32::from(bounds.size.width);
                        for (x, y, r, c, a) in blobs {
                            for ring in 0..6 {
                                let k = 1. - ring as f32 / 6.;
                                disc(
                                    window,
                                    bounds,
                                    x * w,
                                    y * f32::from(bounds.size.height),
                                    r * w * 0.5 * (0.35 + 0.65 * k),
                                    with_alpha(t2.apply(hex(c)), a * 0.32),
                                );
                            }
                        }
                        stars(window, bounds, 260, 0.9, with_alpha(hex(0xffffff), 0.75));
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        }
        "wikimedia" => {
            d = d.child(gradient(
                &[hex(0x7FA6C9), hex(0xC9D6DC), hex(0xE9CFA5)].map(|c| t.apply(c)),
                180.,
            ));
            let t2 = t.clone();
            d = d.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                        let o = bounds.origin;
                        let ridge = |pts: &[(f32, f32)]| -> Vec<Point<Pixels>> {
                            let mut v: Vec<Point<Pixels>> = pts
                                .iter()
                                .map(|(x, y)| point(o.x + px(x * w), o.y + px(y * h)))
                                .collect();
                            v.push(point(o.x + px(w), o.y + px(h)));
                            v.push(point(o.x, o.y + px(h)));
                            v
                        };
                        poly(
                            window,
                            &ridge(&[
                                (0., 0.62),
                                (0.18, 0.45),
                                (0.3, 0.55),
                                (0.46, 0.32),
                                (0.6, 0.5),
                                (0.78, 0.38),
                                (1., 0.58),
                            ]),
                            t2.apply(hex(0x6C7F86)),
                        );
                        poly(
                            window,
                            &ridge(&[
                                (0., 0.74),
                                (0.22, 0.62),
                                (0.4, 0.7),
                                (0.62, 0.6),
                                (0.82, 0.7),
                                (1., 0.66),
                            ]),
                            t2.apply(hex(0x3F4F4A)),
                        );
                        poly(
                            window,
                            &ridge(&[
                                (0., 0.86),
                                (0.3, 0.8),
                                (0.55, 0.88),
                                (0.8, 0.82),
                                (1., 0.86),
                            ]),
                            t2.apply(hex(0x26302A)),
                        );
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        }
        _ => {
            d = d.child(gradient(
                &[hex(0x6E7B86), hex(0x3E464F), hex(0x23272C)].map(|c| t.apply(c)),
                160.,
            ));
            let t2 = t.clone();
            d = d.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let w = f32::from(bounds.size.width);
                        let h = f32::from(bounds.size.height);
                        for ring in 0..6 {
                            let k = 1. - ring as f32 / 6.;
                            disc(
                                window,
                                bounds,
                                0.68 * w,
                                0.4 * h,
                                0.22 * w * (0.4 + 0.6 * k),
                                with_alpha(t2.apply(hex(0xD9B68C)), 0.07),
                            );
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        }
    }
    if label {
        let text = match kind {
            "nasa" => {
                let q: Vec<&str> = src["queries"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|q| q.as_str())
                    .take(3)
                    .collect();
                format!(
                    "NASA imagery{}",
                    if q.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", q.join(", "))
                    }
                )
            }
            "wikimedia" => "Wikimedia picture of the day".into(),
            "urls" => format!(
                "{} image links",
                src["urls"].as_array().map(|u| u.len()).unwrap_or(0)
            ),
            "feed" => format!(
                "Image feed · {}",
                src["feedUrl"]
                    .as_str()
                    .filter(|u| !u.is_empty())
                    .unwrap_or("no feed URL yet")
            ),
            _ => format!(
                "Image · {}",
                src["url"]
                    .as_str()
                    .filter(|u| !u.is_empty())
                    .unwrap_or("no URL yet")
            ),
        };
        let every = src["intervalSeconds"]
            .as_u64()
            .map(|s| format!(" · every {}", duration(s)))
            .unwrap_or_default();
        d = d.child(
            div()
                .absolute()
                .right(px(10.))
                .bottom(px(10.))
                .child(chip(format!("{text}{every} · placeholder"))),
        );
    }
    d
}

fn duration(seconds: u64) -> String {
    if seconds >= 3600 && seconds % 3600 == 0 {
        format!("{} h", seconds / 3600)
    } else if seconds >= 60 && seconds % 60 == 0 {
        format!("{} min", seconds / 60)
    } else {
        format!("{seconds} s")
    }
}

fn effect_layer(scene: &Scene, effect: &str, intensity: f32, ambient: &Value) -> Option<Div> {
    let k = intensity.clamp(0., 1.);
    let el = match effect {
        "grain" => canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                stars(
                    window,
                    bounds,
                    1400,
                    0.5,
                    with_alpha(hex(0xffffff), 0.10 * k),
                );
                stars_seeded(
                    window,
                    bounds,
                    1400,
                    0.5,
                    with_alpha(hex(0x000000), 0.16 * k),
                    7,
                );
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element(),
        "scanlines" => {
            let step = (4. * scene.s()).max(2.);
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let mut y = 0.;
                    while y < f32::from(bounds.size.height) {
                        window.paint_quad(fill(
                            Bounds::new(
                                point(bounds.origin.x, bounds.origin.y + px(y)),
                                size(bounds.size.width, px((step * 0.4).max(1.))),
                            ),
                            with_alpha(hex(0x000000), 0.5 * k + 0.1),
                        ));
                        y += step;
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .into_any_element()
        }
        "starfield" => canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                stars_seeded(
                    window,
                    bounds,
                    180,
                    1.4,
                    with_alpha(hex(0xffffff), 0.35 + 0.5 * k),
                    3,
                );
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element(),
        "fireflies" => canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let mut seed = 11u32;
                for _ in 0..26 {
                    let x = rand(&mut seed) * w;
                    let y = rand(&mut seed) * h;
                    let r = (1.5 + rand(&mut seed) * 3.) * w / 960.;
                    for ring in 0..4 {
                        disc(
                            window,
                            bounds,
                            x,
                            y,
                            r * (1. + ring as f32 * 0.9),
                            with_alpha(hex(0xFFD98A), (0.45 * k + 0.05) / (1. + ring as f32 * 2.5)),
                        );
                    }
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element(),
        "aurora" => {
            let colors: Vec<Hsla> = ambient["colors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c.as_str())
                .map(|c| scene.color(c))
                .collect();
            let colors = if colors.is_empty() {
                vec![hex(0x4FD1A5), hex(0x7B61FF)]
            } else {
                colors
            };
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    for (i, c) in colors.iter().enumerate() {
                        let x = (0.25 + 0.5 * (i as f32 * 0.61).fract()) * w;
                        for ring in 0..8 {
                            disc(
                                window,
                                bounds,
                                x,
                                h * 0.3,
                                w * 0.3 * (1. - ring as f32 / 9.),
                                with_alpha(*c, 0.05 * k + 0.02),
                            );
                        }
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .into_any_element()
        }
        _ => return None,
    };
    Some(div().absolute().inset_0().child(el))
}

fn rand(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed % 10_000) as f32 / 10_000.
}
fn stars(window: &mut Window, bounds: Bounds<Pixels>, n: usize, size_units: f32, color: Hsla) {
    stars_seeded(window, bounds, n, size_units, color, 1)
}
fn stars_seeded(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    n: usize,
    size_units: f32,
    color: Hsla,
    seed: u32,
) {
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let mut s = 2_463_534_242u32.wrapping_add(seed * 7919);
    let unit = (w / 960.).max(0.25);
    for _ in 0..n {
        let x = rand(&mut s) * w;
        let y = rand(&mut s) * h;
        let r = (0.4 + rand(&mut s)) * size_units * unit;
        let a = 0.3 + 0.7 * rand(&mut s);
        window.paint_quad(fill(
            Bounds::new(
                point(bounds.origin.x + px(x), bounds.origin.y + px(y)),
                size(px(r), px(r)),
            ),
            with_alpha(color, a),
        ));
    }
}

// ---------------------------------------------------------------- painting helpers

fn poly(window: &mut Window, pts: &[Point<Pixels>], color: Hsla) {
    if pts.len() < 3 {
        return;
    }
    let mut b = PathBuilder::fill();
    b.move_to(pts[0]);
    for p in &pts[1..] {
        b.line_to(*p);
    }
    b.close();
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}
fn polyline(window: &mut Window, pts: &[Point<Pixels>], width: f32, color: Hsla, closed: bool) {
    if pts.len() < 2 || width <= 0. {
        return;
    }
    let mut b = PathBuilder::stroke(px(width));
    b.move_to(pts[0]);
    for p in &pts[1..] {
        b.line_to(*p);
    }
    if closed {
        b.close();
    }
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}
fn ellipse_pts(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    from: f32,
    to: f32,
    n: usize,
) -> Vec<(f32, f32)> {
    (0..=n)
        .map(|i| {
            let a = from + (to - from) * i as f32 / n as f32;
            (cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}
fn disc(window: &mut Window, bounds: Bounds<Pixels>, x: f32, y: f32, r: f32, color: Hsla) {
    let o = bounds.origin;
    let pts: Vec<Point<Pixels>> = ellipse_pts(x, y, r, r, 0., 2. * PI, 40)
        .into_iter()
        .map(|(x, y)| point(o.x + px(x), o.y + px(y)))
        .collect();
    poly(window, &pts, color);
}

/// A `shape` widget's geometry on the unit square, rotated about its center.
fn shape_canvas(kind: String, rotation: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let (cx, cy) = (w / 2., h / 2.);
            let rot = rotation.to_radians();
            let map = |pts: Vec<(f32, f32)>| -> Vec<Point<Pixels>> {
                pts.into_iter()
                    .map(|(x, y)| {
                        let (dx, dy) = (x - cx, y - cy);
                        let (rx, ry) = (
                            dx * rot.cos() - dy * rot.sin(),
                            dx * rot.sin() + dy * rot.cos(),
                        );
                        point(bounds.origin.x + px(cx + rx), bounds.origin.y + px(cy + ry))
                    })
                    .collect()
            };
            match kind.as_str() {
                "square" => poly(
                    window,
                    &map(vec![(0., 0.), (w, 0.), (w, h), (0., h)]),
                    color,
                ),
                "semicircle" => {
                    // Flat edge along the bottom, dome filling the rect.
                    poly(
                        window,
                        &map(ellipse_pts(cx, h, w / 2., h, PI, 2. * PI, 48)),
                        color,
                    )
                }
                "quarter" => {
                    let mut pts = vec![(0., h)];
                    pts.extend(ellipse_pts(0., h, w, h, -PI / 2., 0., 32));
                    poly(window, &map(pts), color)
                }
                "triangle" => poly(window, &map(vec![(cx, 0.), (w, h), (0., h)]), color),
                "ring" => {
                    let t = w.min(h) * 0.12;
                    let pts = map(ellipse_pts(
                        cx,
                        cy,
                        (w - t) / 2.,
                        (h - t) / 2.,
                        0.,
                        2. * PI,
                        64,
                    ));
                    polyline(window, &pts, t, color, true)
                }
                "line" => poly(
                    window,
                    &map(vec![(0., 0.), (w, 0.), (w, h), (0., h)]),
                    color,
                ),
                "arc" => {
                    let t = w.min(h) * 0.1;
                    let pts = map(ellipse_pts(
                        cx,
                        h - t / 2.,
                        (w - t) / 2.,
                        h - t,
                        PI,
                        2. * PI,
                        48,
                    ));
                    polyline(window, &pts, t, color, false)
                }
                _ => poly(
                    window,
                    &map(ellipse_pts(cx, cy, w / 2., h / 2., 0., 2. * PI, 72)),
                    color,
                ),
            }
        },
    )
    .size_full()
}

// ---------------------------------------------------------------- widget style

struct St {
    font: Font,
    font2: Font,
    color: Hsla,
    muted: Hsla,
    accent: Hsla,
    bg: Option<Hsla>,
    border: Option<Hsla>,
    border_w: f32,
    radius: f32,
    pad: f32,
    align: String,
    valign: String,
    opacity: f32,
    shadow: Option<Hsla>,
}

fn style(scene: &Scene, w: &Value) -> St {
    let s = &w["style"];
    let doc = scene.doc;
    let (font, font2) = m::widget_fonts(doc, w);
    let color = scene.color(s["color"].as_str().unwrap_or("text"));
    let token = |key: &str, fallback: Hsla| match s[key].as_str() {
        Some(v) => scene.color(v),
        None if m::has_color_token(doc, key) => scene.color(key),
        None => fallback,
    };
    St {
        font,
        font2,
        color,
        muted: token("muted", with_alpha(color, 0.6)),
        accent: token("accent", color),
        bg: s["background"].as_str().map(|c| scene.color(c)),
        border: s["border"].as_str().map(|c| scene.color(c)),
        border_w: s["borderWidth"].as_f64().unwrap_or(0.) as f32,
        radius: m::radius(doc, &s["radius"]),
        pad: s["padding"].as_f64().unwrap_or(0.) as f32,
        align: s["align"].as_str().unwrap_or("start").into(),
        valign: s["valign"].as_str().unwrap_or("top").into(),
        opacity: s["opacity"].as_f64().unwrap_or(1.).clamp(0., 1.) as f32,
        shadow: s["shadow"].as_str().map(|c| scene.color(c)),
    }
}

fn justify(d: Div, align: &str) -> Div {
    match align {
        "center" => d.justify_center(),
        "end" => d.justify_end(),
        _ => d.justify_start(),
    }
}
fn items(d: Div, align: &str) -> Div {
    match align {
        "center" => d.items_center(),
        "end" => d.items_end(),
        _ => d.items_start(),
    }
}

/// Text in a font token at `size` canvas units; tracking is drawn per glyph.
fn text(scene: &Scene, value: &str, f: &Font, size: f32, color: Hsla) -> Div {
    let px_size = size * scene.s();
    let value = f.apply_case(value);
    let base = div()
        .flex_shrink_0()
        .font_family(gpui_family(&f.family, f.weight))
        .font_weight(FontWeight(f.weight))
        .text_size(px(px_size))
        .line_height(relative(f.line_height.max(0.8)))
        .text_color(color)
        .whitespace_nowrap()
        .when(f.italic, |d| d.italic());
    // Positive tracking is drawn per glyph. Negative tracking (tight display
    // type, at most a few percent) is drawn untracked: Taffy measures runs
    // with negative margins as zero width, which breaks alignment.
    if f.tracking > 0.004 && value.chars().count() <= 96 {
        let gap = px_size * f.tracking;
        if !value.contains(['\n', '\r']) {
            return base
                .flex()
                .flex_row()
                .child(crate::designer_text::TrackedText {
                    text: value,
                    gap: px(gap),
                });
        }
        // Letter spacing goes between glyphs (as a left margin after the first),
        // so the run measures and aligns like the TV's tracked text.
        base.flex()
            .flex_row()
            .children(value.chars().enumerate().map(move |(i, ch)| {
                let lead = if i == 0 { 0. } else { gap.max(0.) };
                if ch == ' ' {
                    div()
                        .flex_shrink_0()
                        .w(px((px_size * 0.26 + gap).max(0.)))
                        .into_any_element()
                } else {
                    div()
                        .flex_shrink_0()
                        .ml(px(lead))
                        .child(ch.to_string())
                        .into_any_element()
                }
            }))
    } else {
        base.child(value)
    }
}
/// One line of text aligned in the full width.
fn line(scene: &Scene, value: &str, f: &Font, size: f32, color: Hsla, align: &str) -> Div {
    // The run itself spans the width and aligns its glyphs, so per-glyph
    // tracked text aligns exactly like plain text.
    justify(
        text(scene, value, f, size, color)
            .w_full()
            .flex()
            .overflow_hidden(),
        align,
    )
}
/// Wrapping text (tracking is not applied to paragraphs).
fn para(
    scene: &Scene,
    value: &str,
    f: &Font,
    size: f32,
    color: Hsla,
    align: &str,
    max_lines: usize,
) -> Div {
    div()
        .w_full()
        .flex_shrink_0()
        .font_family(gpui_family(&f.family, f.weight))
        .font_weight(FontWeight(f.weight))
        .text_size(px(size * scene.s()))
        .line_height(relative(f.line_height.max(0.8)))
        .text_color(color)
        .when(f.italic, |d| d.italic())
        .text_align(match align {
            "center" => TextAlign::Center,
            "end" => TextAlign::Right,
            _ => TextAlign::Left,
        })
        .when(max_lines > 0, |d| d.line_clamp(max_lines))
        .child(f.apply_case(value))
}

fn prop<'a>(w: &'a Value, key: &str) -> &'a Value {
    &w["props"][key]
}
fn prop_str<'a>(w: &'a Value, key: &str, default: &'a str) -> &'a str {
    w["props"][key].as_str().unwrap_or(default)
}
fn prop_bool(w: &Value, key: &str, default: bool) -> bool {
    w["props"][key].as_bool().unwrap_or(default)
}
fn prop_num(w: &Value, key: &str, default: f64) -> f64 {
    w["props"][key].as_f64().unwrap_or(default)
}

/// Widgets that draw `style.background` per item instead of as one panel.
fn item_background(w: &Value) -> bool {
    match w["type"].as_str().unwrap_or("") {
        "clock" => prop_str(w, "face", "digital") == "flip",
        "dock" | "applist" => prop_str(w, "tileStyle", "banner") == "row",
        "system" => prop_str(w, "style", "pill") == "pill",
        _ => false,
    }
}

fn widget(scene: &Scene, w: &Value, motion: &Value) -> AnyElement {
    let r = Rect::of(w);
    let st = style(scene, w);
    let own_bg = !item_background(w);
    let iw = (r.w as f32 - 2. * st.pad).max(1.);
    let ih = (r.h as f32 - 2. * st.pad).max(1.);
    let body = content(scene, w, &st, iw, ih, motion);
    let panel = div()
        .absolute()
        .left(scene.u(r.x as f32))
        .top(scene.u(r.y as f32))
        .w(scene.u(r.w as f32))
        .h(scene.u(r.h as f32))
        .opacity(st.opacity)
        .rounded(scene.u(st.radius))
        .when(own_bg, |d| d.when_some(st.bg, |d, bg| d.bg(bg)))
        .when(st.border_w > 0., |d| {
            d.when_some(st.border, |d, b| {
                d.border(scene.u(st.border_w).max(px(0.5))).border_color(b)
            })
        })
        .when_some(st.shadow, |d, c| {
            d.shadow(vec![BoxShadow {
                color: c,
                offset: point(px(0.), px(0.)),
                blur_radius: scene.u(28.),
                spread_radius: px(0.),
                inset: false,
            }])
        });
    // Shapes and dividers may be thinner than a pixel at thumbnail scale; never clip them away.
    let clip = !matches!(w["type"].as_str(), Some("shape" | "divider"));
    panel
        .when(clip, |d| d.overflow_hidden())
        .child(
            div()
                .size_full()
                .p(scene.u(st.pad))
                .flex()
                .flex_col()
                .map(|d| match st.valign.as_str() {
                    "center" => d.justify_center(),
                    "bottom" => d.justify_end(),
                    _ => d.justify_start(),
                })
                .child(body),
        )
        .into_any_element()
}

// ---------------------------------------------------------------- sample data

const APPS: [(&str, u32, u32); 12] = [
    ("Netflix", 0x141414, 0xE50914),
    ("YouTube", 0xFF0033, 0xFFFFFF),
    ("Spotify", 0x1DB954, 0x0B0B0B),
    ("Plex", 0x1F1F1F, 0xE5A00D),
    ("Disney+", 0x0E2A6B, 0xFFFFFF),
    ("Prime Video", 0x00A8E1, 0x0F171E),
    ("Twitch", 0x9146FF, 0xFFFFFF),
    ("Apple TV", 0x0B0B0B, 0xF5F5F7),
    ("Max", 0x002BE7, 0xFFFFFF),
    ("Hulu", 0x1CE783, 0x040405),
    ("Crunchyroll", 0xF47521, 0xFFFFFF),
    ("Kodi", 0x17B2E7, 0xFFFFFF),
];

fn app_name(package: &str) -> String {
    crate::designer_apps::label(package)
}

fn tiles_for(w: &Value, count: usize, list: bool) -> Vec<(String, Hsla, Hsla)> {
    let limit = prop_num(w, "limit", 0.).max(0.) as usize;
    let take_max = |n: usize| if limit > 0 { n.min(limit) } else { n };
    let show_all = !list && prop_bool(w, "showAll", false);
    let explicit: Vec<String> = prop(w, "apps")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a.as_str())
        .map(app_name)
        .collect();
    if !list && !show_all && !explicit.is_empty() {
        let take = if limit > 0 {
            limit.min(explicit.len())
        } else {
            explicit.len()
        };
        return explicit
            .into_iter()
            .take(take)
            .map(|name| {
                let (fill, ink) = APPS
                    .iter()
                    .find(|a| a.0 == name)
                    .map(|a| (a.1, a.2))
                    .unwrap_or((0x2B2824, 0xFFFFFF));
                (name, hex(fill), hex(ink))
            })
            .collect();
    }
    // The preview has no TV package list, so it uses the sample apps and the document's
    // exclusions by label. The TV still resolves the real apps.
    let excluded: Vec<String> = prop(w, "exclude")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a.as_str())
        .map(app_name)
        .collect();
    let base: Vec<(&str, u32, u32)> = APPS
        .iter()
        .filter(|app| !excluded.contains(&app.0.to_string()))
        .copied()
        .collect();
    // The preview cannot know the TV's apps, so showAll still fills the widget's fitted cells.
    let take = take_max(count);
    base.iter()
        .cycle()
        .take(take)
        .map(|a| (a.0.to_string(), hex(a.1), hex(a.2)))
        .collect()
}

fn hour12(h: u32) -> u32 {
    (h + 11) % 12 + 1
}
fn clock_text(t: &Sample, twelve: bool, seconds: bool) -> String {
    let h = if twelve { hour12(t.hour) } else { t.hour };
    let mut s = if twelve {
        format!("{h}:{:02}", t.minute)
    } else {
        format!("{h:02}:{:02}", t.minute)
    };
    if seconds {
        s.push_str(":42");
    }
    s
}

// ---------------------------------------------------------------- widget content

fn content(scene: &Scene, w: &Value, st: &St, iw: f32, ih: f32, motion: &Value) -> AnyElement {
    let t = scene.t;
    let size = st.font.size;
    let align = st.align.as_str();
    match w["type"].as_str().unwrap_or("") {
        "clock" => clock(scene, w, st, iw, ih),
        "date" => line(
            scene,
            &m::format_date(prop_str(w, "pattern", "EEEE d MMMM"), &t),
            &st.font,
            size,
            st.color,
            align,
        )
        .into_any_element(),
        "greeting" => {
            let (key, default) = match t.hour {
                5..=11 => ("morning", "Good morning"),
                12..=16 => ("afternoon", "Good afternoon"),
                17..=21 => ("evening", "Good evening"),
                _ => ("night", "Good night"),
            };
            line(
                scene,
                prop_str(w, key, default),
                &st.font,
                size,
                st.color,
                align,
            )
            .into_any_element()
        }
        "text" => {
            let value = m::expand_placeholders(prop_str(w, "text", ""), &t, &scene.place());
            let value = if value.is_empty() && scene.labels {
                "Text".to_string()
            } else {
                value
            };
            let max_lines = prop_num(w, "maxLines", 0.) as usize;
            if max_lines == 1 || ih < size * st.font.line_height * 1.7 {
                line(scene, &value, &st.font, size, st.color, align).into_any_element()
            } else {
                para(scene, &value, &st.font, size, st.color, align, max_lines).into_any_element()
            }
        }
        "quote" => items(
            div().w_full().flex().flex_col().gap(scene.u(size * 0.35)),
            align,
        )
        .child(para(
            scene,
            &format!("“{}”", prop_str(w, "text", "Your quote goes here.")),
            &st.font,
            size,
            st.color,
            align,
            0,
        ))
        .when(!prop_str(w, "attribution", "").is_empty(), |d| {
            d.child(line(
                scene,
                &format!("— {}", prop_str(w, "attribution", "")),
                &st.font2,
                st.font2.size,
                st.muted,
                align,
            ))
        })
        .into_any_element(),
        "divider" => {
            let color = w["style"]["color"]
                .as_str()
                .or(prop(w, "color").as_str())
                .map(|c| scene.color(c))
                .unwrap_or(st.muted);
            let thick = scene.u(prop_num(w, "thickness", 2.) as f32).max(px(0.6));
            let vertical = prop_str(w, "orientation", "horizontal") == "vertical";
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(if vertical {
                    div().h_full().w(thick).bg(color)
                } else {
                    div().w_full().h(thick).bg(color)
                })
                .into_any_element()
        }
        "shape" => {
            let fill_color = scene.color(prop_str(w, "fill", "accent"));
            div()
                .size_full()
                .child(shape_canvas(
                    prop_str(w, "kind", "circle").into(),
                    prop_num(w, "rotation", 0.) as f32,
                    fill_color,
                ))
                .into_any_element()
        }
        "image" => {
            let src = prop_str(w, "src", "");
            let s = source(scene.doc, src);
            let kind = s.and_then(|s| s["type"].as_str()).unwrap_or("image");
            let tone = Tone::of(scene, &w["props"]);
            let scrim = prop_num(w, "scrim", 0.) as f32;
            let fallback = serde_json::json!({"url": src});
            div()
                .relative()
                .size_full()
                .overflow_hidden()
                .child(match kind {
                    "solid" | "gradient" | "sky" => {
                        let bg = serde_json::json!({"source": src});
                        background(scene, &bg, &Value::Null)
                    }
                    _ => photo(scene, kind, s.unwrap_or(&fallback), &tone, false),
                })
                .when(scrim > 0., |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .bg(with_alpha(hex(0x000000), scrim)),
                    )
                })
                .into_any_element()
        }
        "caption" => {
            let src = source(scene.doc, prop_str(w, "source", ""))
                .and_then(|s| s["type"].as_str())
                .unwrap_or("nasa");
            let (title, credit) = match src {
                "wikimedia" => (
                    "Morning mist over the Dolomites, Val di Funes",
                    "Photo: Wikimedia Commons · CC BY-SA 4.0",
                ),
                "nasa" => (
                    "The Pillars of Creation in the Eagle Nebula",
                    "NASA, ESA, CSA, STScI · James Webb Space Telescope",
                ),
                _ => ("Harbour lights after rain", "Photo credit from your feed"),
            };
            items(div().w_full().flex().flex_col().gap(scene.u(6.)), align)
                .child(para(scene, title, &st.font, size, st.color, align, 2))
                .when(prop_bool(w, "showCredit", true), |d| {
                    d.child(line(
                        scene,
                        credit,
                        &st.font2,
                        st.font2.size,
                        st.muted,
                        align,
                    ))
                })
                .into_any_element()
        }
        "dock" | "applist" => apps(scene, w, st, iw, ih, motion),
        "system" => system(scene, w, st),
        "weather" => weather(scene, w, st, iw, ih),
        "forecast" => forecast(scene, w, st, iw, ih),
        "calendar" => calendar(scene, w, st, iw, ih),
        "progress" => progress(scene, w, st, iw, ih),
        "worldclock" => worldclock(scene, w, st, iw),
        "moon" => moon(scene, w, st, ih),
        "sun" => sun(scene, w, st, iw, ih),
        "onthisday" => onthisday(scene, w, st),
        "headlines" => headlines(scene, w, st),
        "quakes" => quakes(scene, w, st),
        "iss" => iss(scene, w, st, ih),
        // A canvas widget is a program the TV runs against the clock and live data; the desktop cannot
        // evaluate it, so the Designer says what it is instead of drawing a guess.
        "canvas" => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(st.muted)
            .rounded(scene.u(6.))
            .child(text(
                scene,
                &format!(
                    "canvas · {} ops · draws on the TV",
                    w["props"]["draw"].as_array().map_or(0, Vec::len)
                ),
                &st.font2,
                st.font2.size,
                st.muted,
            )).into_any_element(),
        "nowPlaying" => div()
            .size_full()
            .flex()
            .items_center()
            .gap(scene.u(24.))
            .child(
                div()
                    .size(scene.u(ih.min(prop_num(w, "artworkSize", 180.) as f32)))
                    .rounded(scene.u(12.))
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(hex(0xF2A65A), 0.),
                        linear_color_stop(hex(0x8A3F7A), 1.),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(scene.u(6.))
                    .child(text(scene, "Midnight City", &st.font, size, st.color))
                    .when(prop_bool(w, "showArtist", true), |d| {
                        d.child(text(
                            scene,
                            "M83 · Spotify",
                            &st.font2,
                            st.font2.size,
                            st.muted,
                        ))
                    }),
            )
            .into_any_element(),
        "usage" => div()
            .size_full()
            .flex()
            .flex_col()
            .gap(scene.u(18.))
            .children([("Session", 0.34f32), ("Week", 0.61)].map(|(label, v)| {
                div()
                    .flex()
                    .flex_col()
                    .gap(scene.u(8.))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(text(scene, label, &st.font2, st.font2.size, st.muted))
                            .child(text(
                                scene,
                                &format!("{}%", (v * 100.) as u32),
                                &st.font2,
                                st.font2.size,
                                st.color,
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(scene.u(8.))
                            .rounded_full()
                            .bg(with_alpha(st.color, 0.15))
                            .child(div().h_full().w(relative(v)).rounded_full().bg(st.accent)),
                    )
            }))
            .into_any_element(),
        other => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .border(px(1.))
            .border_color(with_alpha(st.color, 0.3))
            .child(text(
                scene,
                &format!("Unknown widget “{other}”"),
                &st.font2,
                18.,
                st.muted,
            ))
            .into_any_element(),
    }
}

fn clock(scene: &Scene, w: &Value, st: &St, iw: f32, ih: f32) -> AnyElement {
    let t = scene.t;
    let twelve = prop_str(w, "format", "24h") == "12h";
    let seconds = prop_bool(w, "showSeconds", false);
    let size = st.font.size;
    let align = st.align.as_str();
    let meridiem = twelve && prop_bool(w, "showMeridiem", true);
    let date_line = prop_bool(w, "showDate", false).then(|| m::format_date("EEEE d MMMM", &t));
    let el = match prop_str(w, "face", "digital") {
        "flip" => {
            let digits: Vec<String> = clock_text(&t, twelve, seconds)
                .chars()
                .map(|c| c.to_string())
                .collect();
            let card_h = ih.min(size * 1.15);
            let card_w = card_h * 0.64;
            let fill = st.bg.unwrap_or(with_alpha(st.color, 0.08));
            let r = scene.u(st.radius.min(card_w / 3.));
            let mut f = st.font.clone();
            f.tracking = 0.;
            justify(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .gap(scene.u(card_w * 0.08)),
                align,
            )
            .children(digits.into_iter().map(|d| {
                if d == ":" {
                    return div()
                        .w(scene.u(card_w * 0.3))
                        .flex()
                        .justify_center()
                        .child(text(scene, ":", &f, size * 0.8, with_alpha(st.color, 0.6)))
                        .into_any_element();
                }
                div()
                    .relative()
                    .w(scene.u(card_w))
                    .h(scene.u(card_h))
                    .rounded(r)
                    .bg(fill)
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(text(scene, &d, &f, size, st.color))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(scene.u(card_h / 2.))
                            .h(scene.u(3.).max(px(1.)))
                            .bg(with_alpha(hex(0x000000), 0.55)),
                    )
                    .into_any_element()
            }))
            .when(meridiem, |d| {
                d.child(text(
                    scene,
                    if t.hour < 12 { "AM" } else { "PM" },
                    &st.font2,
                    st.font2.size,
                    st.muted,
                ))
            })
            .into_any_element()
        }
        "analog" => {
            let d = ih.min(iw);
            let (color, accent, muted) = (st.color, st.accent, st.muted);
            let (h, mi) = (t.hour as f32, t.minute as f32);
            justify(div().size_full().flex().items_center(), align)
                .child(
                    div().size(scene.u(d)).child(
                        canvas(
                            |_, _, _| (),
                            move |b, _, window, _| {
                                let r = f32::from(b.size.width) / 2.;
                                let c = point(b.origin.x + px(r), b.origin.y + px(r));
                                for i in 0..60 {
                                    let a = i as f32 / 60. * 2. * PI;
                                    let (inner, width, col) = if i % 5 == 0 {
                                        (0.82, r * 0.035, color)
                                    } else {
                                        (0.9, r * 0.012, muted)
                                    };
                                    let p = |k: f32| {
                                        point(c.x + px(a.sin() * r * k), c.y - px(a.cos() * r * k))
                                    };
                                    polyline(
                                        window,
                                        &[p(inner), p(0.97)],
                                        width.max(0.6),
                                        col,
                                        false,
                                    );
                                }
                                let hand =
                                    |angle: f32,
                                     len: f32,
                                     width: f32,
                                     col: Hsla,
                                     window: &mut Window| {
                                        let tail = point(
                                            c.x - px(angle.sin() * r * 0.1),
                                            c.y + px(angle.cos() * r * 0.1),
                                        );
                                        let tip = point(
                                            c.x + px(angle.sin() * r * len),
                                            c.y - px(angle.cos() * r * len),
                                        );
                                        polyline(window, &[tail, tip], width.max(0.8), col, false);
                                    };
                                hand(
                                    (h % 12. + mi / 60.) / 12. * 2. * PI,
                                    0.52,
                                    r * 0.06,
                                    color,
                                    window,
                                );
                                hand(mi / 60. * 2. * PI, 0.78, r * 0.04, color, window);
                                hand(42. / 60. * 2. * PI, 0.84, r * 0.015, accent, window);
                                disc(window, b, r, r, r * 0.045, accent);
                            },
                        )
                        .size_full(),
                    ),
                )
                .into_any_element()
        }
        "words" => {
            let lit = word_clock(t.hour, t.minute);
            let words = [
                ("IT", "it"),
                ("IS", "is"),
                ("HALF", "half"),
                ("TEN", "m10"),
                ("QUARTER", "quarter"),
                ("TWENTY", "twenty"),
                ("FIVE", "m5"),
                ("MINUTES", "minutes"),
                ("TO", "to"),
                ("PAST", "past"),
                ("ONE", "h1"),
                ("TWO", "h2"),
                ("THREE", "h3"),
                ("FOUR", "h4"),
                ("FIVE", "h5"),
                ("SIX", "h6"),
                ("SEVEN", "h7"),
                ("EIGHT", "h8"),
                ("NINE", "h9"),
                ("TEN", "h10"),
                ("ELEVEN", "h11"),
                ("TWELVE", "h12"),
                ("O’CLOCK", "oclock"),
            ];
            let mut f = st.font.clone();
            f.tracking = f.tracking.min(0.);
            // Shrink the face until every word fits the rect (estimated glyph widths).
            let wide = caps_width(&f.family) * (1. + (f.weight - 400.).max(0.) / 2000.);
            let mut size = size;
            for _ in 0..24 {
                let gap = size * 0.32;
                let (mut rows, mut x) = (1., 0.);
                for (word, _) in words.iter() {
                    let w = word.chars().count() as f32 * size * wide;
                    if x > 0. && x + gap + w > iw {
                        rows += 1.;
                        x = w;
                    } else {
                        x += if x > 0. { gap + w } else { w };
                    }
                }
                if rows * size * f.line_height.max(0.9) <= ih {
                    break;
                }
                size *= 0.94;
            }
            justify(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .gap_x(scene.u(size * 0.32))
                    .gap_y(scene.u(size * 0.02)),
                align,
            )
            .children(words.iter().map(|(word, key)| {
                text(
                    scene,
                    word,
                    &f,
                    size,
                    if lit.contains(key) {
                        st.color
                    } else {
                        st.muted
                    },
                )
            }))
            .into_any_element()
        }
        "stacked" => {
            let hh = if twelve {
                hour12(t.hour).to_string()
            } else {
                format!("{:02}", t.hour)
            };
            let mm = format!("{:02}", t.minute);
            let s = size.min(ih / (2. * st.font.line_height.max(0.8)));
            items(div().w_full().flex().flex_col(), align)
                .child(text(scene, &hh, &st.font, s, st.color))
                .child(text(scene, &mm, &st.font, s, st.accent))
                .into_any_element()
        }
        _ => {
            let row = justify(
                div()
                    .w_full()
                    .flex()
                    .items_baseline()
                    .gap(scene.u(size * 0.12)),
                align,
            )
            .child(text(
                scene,
                &clock_text(&t, twelve, seconds),
                &st.font,
                size,
                st.color,
            ))
            .when(meridiem, |d| {
                d.child(text(
                    scene,
                    if t.hour < 12 { "AM" } else { "PM" },
                    &st.font2,
                    st.font2.size.max(size * 0.18),
                    st.muted,
                ))
            });
            row.into_any_element()
        }
    };
    match date_line {
        Some(date) => items(div().w_full().flex().flex_col().gap(scene.u(8.)), align)
            .child(el)
            .child(text(scene, &date, &st.font2, st.font2.size, st.muted))
            .into_any_element(),
        None => el,
    }
}

/// Rough average advance of an uppercase letter, in em, per bundled family.
fn caps_width(family: &str) -> f32 {
    match family {
        "Syne" => 1.05,
        "Unbounded" => 0.95,
        "Bebas Neue" => 0.45,
        "Barlow Condensed" => 0.52,
        "IBM Plex Mono" | "JetBrains Mono" => 0.62,
        "Cormorant Garamond" | "Instrument Serif" => 0.62,
        _ => 0.7,
    }
}

/// Lit word keys for a word clock at h:m (rounded to five minutes).
pub fn word_clock(hour: u32, minute: u32) -> Vec<&'static str> {
    let five = ((minute + 2) / 5) * 5;
    let mut hour = hour;
    let mut lit = vec!["it", "is"];
    let rel = match five {
        0 | 60 => None,
        m if m <= 30 => Some((m, "past")),
        m => Some((60 - m, "to")),
    };
    if five == 60 || matches!(rel, Some((_, "to"))) {
        hour += 1;
    }
    match rel {
        None => lit.push("oclock"),
        Some((m, dir)) => {
            match m {
                5 => lit.extend(["m5", "minutes"]),
                10 => lit.extend(["m10", "minutes"]),
                15 => lit.push("quarter"),
                20 => lit.extend(["twenty", "minutes"]),
                25 => lit.extend(["twenty", "m5", "minutes"]),
                _ => lit.push("half"),
            }
            lit.push(dir);
        }
    }
    const HOURS: [&str; 12] = [
        "h12", "h1", "h2", "h3", "h4", "h5", "h6", "h7", "h8", "h9", "h10", "h11",
    ];
    lit.push(HOURS[(hour % 12) as usize]);
    lit
}

#[allow(clippy::too_many_arguments)]
fn focus_decor(
    d: Div,
    scene: &Scene,
    motion: &Value,
    st: &St,
    focused: bool,
    fill: Option<Hsla>,
) -> Div {
    let kind = motion["focus"]["type"].as_str().unwrap_or("lift");
    let focus_color = motion["focus"]["color"]
        .as_str()
        .map(|c| scene.color(c))
        .unwrap_or(st.accent);
    if !focused {
        return if kind == "spotlight" {
            d.opacity(0.4)
        } else {
            d
        };
    }
    match kind {
        "glow" => d.shadow(vec![BoxShadow {
            color: with_alpha(focus_color, 0.7),
            offset: point(px(0.), px(0.)),
            blur_radius: scene.u(26.),
            spread_radius: scene.u(2.),
            inset: false,
        }]),
        "outline" => d.border(scene.u(3.).max(px(1.))).border_color(focus_color),
        "console" => {
            let border = motion["focus"]["borderColor"].as_str().map(|c| scene.color(c)).unwrap_or(focus_color);
            let width = motion["focus"]["borderWidth"].as_f64().unwrap_or(3.) as f32;
            d.border(scene.u(width).max(px(1.))).border_color(border).shadow(vec![BoxShadow {
                color: with_alpha(hex(0x000000), 0.5),
                offset: point(px(0.), scene.u(8.)),
                blur_radius: scene.u(18.),
                spread_radius: px(0.),
                inset: false,
            }])
        }
        "lift" | "tilt" => d.shadow(vec![BoxShadow {
            color: with_alpha(hex(0x000000), 0.5),
            offset: point(px(0.), scene.u(10.)),
            blur_radius: scene.u(24.),
            spread_radius: px(0.),
            inset: false,
        }]),
        "invert" | "fill" => d.bg(focus_color),
        _ => {
            let _ = fill;
            d
        }
    }
}

fn apps(scene: &Scene, w: &Value, st: &St, iw: f32, ih: f32, motion: &Value) -> AnyElement {
    let dock = w["type"].as_str() == Some("dock");
    let tile = prop_str(w, "tileStyle", "banner");
    let spacing = prop_num(w, "spacing", if dock { 28. } else { 24. }) as f32;
    let title_explicit = !prop(w, "showTitle").is_null();
    let show_title = prop_bool(w, "showTitle", true);
    let labels = if title_explicit {
        show_title
    } else {
        prop_bool(w, "showLabels", false)
    };
    let show_icon = prop_bool(w, "showIcon", true);
    let title_shown = !title_explicit || show_title;
    let show_index_badge = prop_bool(w, "showIndexBadge", true);
    let footer_rule_inset = prop_num(w, "footerRuleInset", -1.);
    let footer_thickness = prop_num(w, "footerRuleThickness", 1.5).clamp(0., 12.) as f32;
    let footer_opacity = prop_num(w, "footerRuleOpacity", 0.227).clamp(0., 1.) as f32;
    let footer_color = prop(w, "footerRuleColor")
        .as_str()
        .filter(|c| !c.is_empty())
        .map(|c| scene.color(c))
        .unwrap_or(st.color);
    let side_shade = prop_bool(w, "sideShade", true);
    let shade_opacity = prop_num(w, "sideShadeOpacity", 1.).clamp(0., 1.) as f32;
    let shade_extent = prop_num(w, "sideShadeExtent", 1.).clamp(0.2, 1.) as f32;
    let title_size = prop_num(w, "titleSize", 0.) as f32;
    let art_on = prop_bool(w, "art", true);
    let art_height = prop_num(w, "artHeight", 0.6).clamp(0., 1.) as f32;
    let art_opacity = prop_num(w, "artOpacity", 1.).clamp(0., 1.) as f32;
    let hex_on = prop_bool(w, "hexOrnament", true);
    let hex_opacity = prop_num(w, "hexOpacity", 1.).clamp(0., 1.) as f32;
    let hex_size = prop_num(w, "hexSize", 0.085).clamp(0.02, 0.3) as f32;
    let hex_color = prop(w, "hexColor")
        .as_str()
        .filter(|c| !c.is_empty())
        .map(|c| scene.color(c))
        .unwrap_or(st.color);
    let icon = prop_num(w, "iconSize", if dock { 64. } else { 72. }) as f32;
    let palette: Vec<Hsla> = prop(w, "palette")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.as_str())
        .map(|c| scene.color(c))
        .collect();
    let label_h = if labels {
        st.font.size * st.font.line_height + 10.
    } else {
        0.
    };
    let align = st.align.as_str();
    let focus_kind = motion["focus"]["type"].as_str().unwrap_or("lift");
    let focus_color = motion["focus"]["color"]
        .as_str()
        .map(|c| scene.color(c))
        .unwrap_or(st.accent);
    let columns = prop_num(w, "columns", 0.) as usize;
    // Natural tile width per style, used for "fit" columns.
    let natural = match tile {
        "banner" => (ih - label_h).max(20.) * 16. / 9.,
        "poster" => (ih - label_h).max(20.) * 2. / 3.,
        "icon" | "circle" => icon.max(40.) * 1.5,
        "text" => st.font.size * 6.5,
        "index" => 360.,
        "swatch" => 300.,
        "shard" => ih * 0.8,
        _ => iw,
    };
    let cols = if columns > 0 {
        columns
    } else if dock {
        (((iw + spacing) / (natural + spacing)).floor() as usize).clamp(1, 8)
    } else {
        5
    };
    let rows = if dock || prop_str(w, "orientation", "vertical") == "horizontal" {
        1
    } else if tile == "row" {
        (prop_num(w, "rows", 0.) as usize).max(if prop_num(w, "rows", 0.) > 0. {
            1
        } else {
            ((ih + spacing) / (st.font.size * 1.9 + spacing))
                .floor()
                .max(1.) as usize
        })
    } else {
        let r = prop_num(w, "rows", 0.) as usize;
        if r > 0 { r } else { 2 }
    };
    let count = if tile == "row" && !dock {
        rows
    } else {
        cols * rows
    };
    let names = tiles_for(w, count, !dock);
    let explicit = names.len() != count && !names.is_empty();
    let count = if explicit { names.len() } else { count };
    let cols = cols.min(count.max(1));
    let tile_w = ((iw - spacing * (cols as f32 - 1.)) / cols as f32).max(1.);
    let row_h = if tile == "row" {
        ((ih - spacing * (count as f32 - 1.)) / count as f32).max(1.)
    } else {
        ((ih - spacing * (rows as f32 - 1.)) / rows as f32).max(1.)
    };
    let tiles = names.into_iter().enumerate().map(|(i, (name, fill, ink))| {
        let focused = i == 0;
        let label = |color: Hsla| line(scene, &name, &st.font, st.font.size, color, "center");
        let el: Div = match tile {
            "text" => {
                let mut t = text(
                    scene,
                    &name,
                    &st.font,
                    st.font.size,
                    if focused || focus_kind == "spotlight" {
                        st.color
                    } else {
                        st.color
                    },
                );
                if !focused && focus_kind == "spotlight" {
                    t = t.opacity(0.4);
                }
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(scene.u(8.))
                    .when(title_shown, |d| d.child(t))
                    .child(
                        div()
                            .h(scene.u(2.).max(px(0.6)))
                            .w(relative(if focused { 1. } else { 0. }))
                            .bg(focus_color),
                    )
            }
            "index" => div()
                .w(scene.u(tile_w))
                .flex()
                .items_baseline()
                .gap(scene.u(10.))
                .when(title_shown, |d| d.child(text(scene, &name, &st.font, st.font.size, st.color)))
                .child(div().flex_1().min_w_0().overflow_hidden().child(text(
                    scene,
                    &"·".repeat(60),
                    &st.font2,
                    st.font2.size,
                    st.muted,
                )))
                .child(text(
                    scene,
                    &format!("{}", i + 1),
                    &st.font,
                    st.font.size,
                    if focused { st.accent } else { st.color },
                ))
                .child(if focused { div() } else { div() })
                .map(|d| {
                    if focused && focus_kind == "underline" {
                        d.border_b(scene.u(3.).max(px(1.)))
                            .border_color(focus_color)
                    } else {
                        d
                    }
                }),
            "row" => {
                let bullet = palette
                    .get(i % palette.len().max(1))
                    .copied()
                    .unwrap_or(st.accent);
                let bg = st.bg.unwrap_or(with_alpha(st.color, 0.06));
                let (bg, ink_c) = if focused && focus_kind == "invert" {
                    (focus_color, st.bg.unwrap_or(hex(0x000000)))
                } else {
                    (bg, st.color)
                };
                let h = row_h;
                div()
                    .w_full()
                    .h(scene.u(h))
                    .flex_shrink_0()
                    .rounded(scene.u(st.radius))
                    .bg(bg)
                    .px(scene.u(24.))
                    .flex()
                    .items_center()
                    .gap(scene.u(24.))
                    .child(
                        div()
                            .size(scene.u((h * 0.56).min(56.)))
                            .rounded_full()
                            .bg(bullet)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(text(
                                scene,
                                &format!("{}", i + 1),
                                &st.font2,
                                st.font2.size * 1.2,
                                hex(0x0B0B0B),
                            )),
                    )
                    .child(text(
                        scene,
                        &format!("{:02}", i + 1),
                        &st.font2,
                        st.font2.size,
                        if focused && focus_kind == "invert" {
                            ink_c
                        } else {
                            st.muted
                        },
                    ))
                    .when(title_shown, |d| {
                        d.child(div().flex_1().min_w_0().overflow_hidden().child(text(
                            scene,
                            &name,
                            &st.font,
                            st.font.size,
                            ink_c,
                        )))
                    })
                    .child(text(
                        scene,
                        if i == 0 { "ON SCREEN" } else { "READY" },
                        &st.font2,
                        st.font2.size,
                        if focused && focus_kind == "invert" {
                            ink_c
                        } else if i == 0 {
                            st.accent
                        } else {
                            st.muted
                        },
                    ))
            }
            "swatch" => {
                let color = if palette.is_empty() {
                    fill
                } else {
                    palette[i % palette.len()]
                };
                let block = div()
                    .w(scene.u(tile_w))
                    .h(scene.u(row_h))
                    .rounded(scene.u(st.radius))
                    .bg(color)
                    .p(scene.u(20.))
                    .flex()
                    .flex_col()
                    .justify_end()
                    .when(title_shown, |d| d.child(text(scene, &name, &st.font, st.font.size, st.color)))
                    .when(labels, |d| {
                        d.child(text(
                            scene,
                            &format!("{:02}", i + 1),
                            &st.font2,
                            st.font2.size,
                            with_alpha(st.color, 0.7),
                        ))
                    });
                focus_decor(block, scene, motion, st, focused, Some(color))
            }
            "shard" => {
                // The Designer cannot skew; the card, its foot badge and the floor gap stand in.
                let color = if palette.is_empty() {
                    fill
                } else {
                    palette[i % palette.len()]
                };
                let card_h = row_h * 0.8;
                // A horizontal gradient stands in for the real left-edge shade: dark at the card
                // edge, fading to the card colour at the authored extent.
                let card_bg = if side_shade {
                    linear_gradient(
                        90.,
                        linear_color_stop(mix(color, hex(0x000000), 0.5 * shade_opacity), 0.),
                        linear_color_stop(color, shade_extent),
                    )
                } else {
                    color.into()
                };
                let inset = if footer_rule_inset < 0. {
                    if show_index_badge { card_h * 0.26 } else { 0. }
                } else {
                    footer_rule_inset as f32
                };
                let rule_scale = (1. - inset / tile_w.max(1.)).clamp(0.05, 1.);
                let title_px = if title_size > 0. {
                    title_size
                } else {
                    st.font.size.min(row_h * 0.1)
                };
                let art_alpha = (art_opacity * 0.75).clamp(0., 1.);
                let card = div()
                    .w(scene.u(tile_w))
                    .h(scene.u(card_h))
                    .bg(card_bg)
                    .p(scene.u(tile_w * 0.08))
                    .flex()
                    .flex_col()
                    .justify_end()
                    .when(art_on && art_height > 0., |d| {
                        d.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(scene.u(card_h * art_height))
                                .bg(with_alpha(mix(color, hex(0x000000), 0.45), art_alpha)),
                        )
                    })
                    .when(hex_on && hex_opacity > 0., |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(scene.u(card_h * 0.17 - card_h * hex_size))
                                .right(scene.u(tile_w * 0.12))
                                .size(scene.u(card_h * hex_size * 2.))
                                .rounded_full()
                                .bg(with_alpha(hex_color, 0.14 * hex_opacity)),
                        )
                    })
                    .when(show_icon, |d| {
                        d.child(
                            div()
                                .mt(scene.u(4.))
                                .size(scene.u(row_h * 0.08))
                                .rounded(scene.u(2.))
                                .bg(with_alpha(st.color, 0.5)),
                        )
                    })
                    .when(title_shown, |d| {
                        d.child(text(scene, &name, &st.font, title_px, st.color))
                    })
                    .when(footer_thickness > 0. && footer_opacity > 0., |d| {
                        d.child(
                            div()
                                .mt(scene.u(6.))
                                .h(scene.u(footer_thickness).max(px(0.5)))
                                .w(relative(rule_scale))
                                .bg(with_alpha(footer_color, footer_opacity)),
                        )
                    })
                    .when(show_index_badge, |d| {
                        d.child(div().mt(scene.u(10.)).h(scene.u(row_h * 0.07)).w(scene.u(row_h * 0.09)).bg(st.accent))
                    });
                focus_decor(card, scene, motion, st, focused, Some(color))
            }
            "icon" | "circle" => {
                let size = icon.min(row_h - label_h).max(8.);
                let plate = if tile == "circle" {
                    div()
                        .size(scene.u(size))
                        .rounded_full()
                        .bg(with_alpha(st.color, 0.1))
                        .border(scene.u(1.5).max(px(0.5)))
                        .border_color(with_alpha(st.color, 0.22))
                } else {
                    div()
                        .size(scene.u(size))
                        .rounded(scene.u(size * 0.22))
                        .bg(fill)
                };
                let initial = name.chars().next().unwrap_or('?').to_string();
                let letter_color = if tile == "circle" { st.color } else { ink };
                let mut f = st.font.clone();
                f.tracking = 0.;
                f.case = "none".into();
                f.weight = f.weight.max(500.);
                let plate = focus_decor(
                    plate
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(show_icon, |d| {
                            d.child(text(scene, &initial, &f, size * 0.42, letter_color))
                        }),
                    scene,
                    motion,
                    st,
                    focused,
                    None,
                );
                div()
                    .w(scene.u(tile_w))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(scene.u(10.))
                    .child(plate)
                    .when(labels, |d| {
                        d.child(label(if focused { st.color } else { st.muted }))
                    })
            }
            _ => {
                // banner / poster: brand art with the name set in the app's ink.
                let poster = tile == "poster";
                let th = (row_h - label_h).max(4.);
                let tw = if poster {
                    (th * 2. / 3.).min(tile_w)
                } else {
                    tile_w.min(th * 16. / 9.).max(tile_w.min(th * 16. / 9.))
                };
                let art = div()
                    .w(scene.u(tw))
                    .h(scene.u(if poster { th } else { tw * 9. / 16. }.min(th)))
                    .rounded(scene.u(st.radius.max(10.)))
                    .bg(if poster {
                        linear_gradient(
                            180.,
                            linear_color_stop(fill, 0.),
                            linear_color_stop(mix(fill, hex(0x000000), 0.5), 1.),
                        )
                    } else {
                        fill.into()
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(crate::theme::FONT)
                    .font_weight(FontWeight::BOLD)
                    .text_size(scene.u(tw * 0.12))
                    .text_color(ink)
                    .child(name.clone());
                div()
                    .w(scene.u(tile_w))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(scene.u(10.))
                    .child(focus_decor(art, scene, motion, st, focused, Some(fill)))
                    .when(labels, |d| {
                        d.child(label(if focused { st.color } else { st.muted }))
                    })
            }
        };
        el
    });
    let tiles: Vec<Div> = tiles.collect();
    if tile == "row" {
        return div()
            .size_full()
            .flex()
            .flex_col()
            .gap(scene.u(spacing))
            .children(tiles)
            .into_any_element();
    }
    if dock {
        let wrap = justify(
            div()
                .size_full()
                .flex()
                .items_center()
                .gap(scene.u(spacing)),
            if tile == "text" && align == "start" {
                "start"
            } else {
                align
            },
        );
        return wrap.children(tiles).into_any_element();
    }
    let mut grid = div().size_full().flex().flex_col().gap(scene.u(spacing));
    let mut tiles = tiles.into_iter();
    for _ in 0..rows {
        let row: Vec<Div> = tiles.by_ref().take(cols).collect();
        if row.is_empty() {
            break;
        }
        grid = grid.child(div().w_full().flex().gap(scene.u(spacing)).children(row));
    }
    grid.into_any_element()
}

fn system(scene: &Scene, w: &Value, st: &St) -> AnyElement {
    use bezel::icons::glyph;
    let items: Vec<String> = prop(w, "items")
        .as_array()
        .map(|v| {
            v.iter()
                .filter_map(|s| s.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_else(|| vec!["inputs".into(), "network".into(), "settings".into()]);
    let style_name = prop_str(w, "style", "pill");
    let size = st.font.size;
    let row = justify(
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(scene.u(if style_name == "text" { size * 2. } else { 16. })),
        &st.align,
    );
    row.children(items.iter().map(|item| {
        let (label, icon) = match item.as_str() {
            "inputs" => ("Inputs", glyph::Cable),
            "network" => ("Network", glyph::Wifi),
            "settings" => ("Settings", glyph::Settings),
            other => (other, glyph::Circle),
        };
        match style_name {
            "text" => text(scene, label, &st.font, size, st.color),
            "icon" => div()
                .size(scene.u(48.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    bezel::icons::icon(icon)
                        .size(scene.u(26.))
                        .text_color(st.color),
                ),
            _ => div()
                .h(scene.u((size * 2.6).max(44.)))
                .px(scene.u(size.max(16.)))
                .rounded(scene.u(if st.radius > 0. { st.radius } else { 999. }))
                .bg(st.bg.unwrap_or(with_alpha(st.color, 0.12)))
                .flex()
                .items_center()
                .gap(scene.u(10.))
                .child(
                    bezel::icons::icon(icon)
                        .size(scene.u(size * 1.3))
                        .text_color(st.color),
                )
                .child(text(scene, label, &st.font, size, st.color)),
        }
    }))
    .into_any_element()
}

fn temps(scene: &Scene, c: i32) -> i32 {
    if scene.fahrenheit() {
        (c as f32 * 9. / 5. + 32.).round() as i32
    } else {
        c
    }
}

/// Weather glyph: a sun, optionally behind a cloud.
fn weather_glyph(scene: &Scene, size_units: f32, sun: Hsla, cloud: Hsla, cloudy: bool) -> Div {
    div().size(scene.u(size_units)).flex_shrink_0().child(
        canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                let s = f32::from(b.size.width);
                let (cx, cy) = (s * 0.42, s * 0.4);
                for i in 0..8 {
                    let a = i as f32 / 8. * 2. * PI;
                    let p = |k: f32| {
                        point(
                            b.origin.x + px(cx + a.cos() * s * k),
                            b.origin.y + px(cy + a.sin() * s * k),
                        )
                    };
                    polyline(window, &[p(0.25), p(0.34)], (s * 0.04).max(0.6), sun, false);
                }
                disc(window, b, cx, cy, s * 0.18, sun);
                if cloudy {
                    for (x, y, r) in [(0.5, 0.66, 0.17), (0.66, 0.6, 0.2), (0.82, 0.68, 0.14)] {
                        disc(window, b, x * s, y * s, r * s, cloud);
                    }
                    poly(
                        window,
                        &[
                            point(b.origin.x + px(0.5 * s), b.origin.y + px(0.68 * s)),
                            point(b.origin.x + px(0.84 * s), b.origin.y + px(0.68 * s)),
                            point(b.origin.x + px(0.84 * s), b.origin.y + px(0.82 * s)),
                            point(b.origin.x + px(0.5 * s), b.origin.y + px(0.82 * s)),
                        ],
                        cloud,
                    );
                }
            },
        )
        .size_full(),
    )
}

fn weather(scene: &Scene, w: &Value, st: &St, iw: f32, ih: f32) -> AnyElement {
    let (now, hi, lo) = (temps(scene, 18), temps(scene, 21), temps(scene, 12));
    let hl = prop_bool(w, "showHighLow", true).then(|| format!("H {hi}°  L {lo}°"));
    let place = prop_bool(w, "showPlace", true).then(|| scene.place());
    let size = st.font.size;
    let align = st.align.as_str();
    match prop_str(w, "style", "large") {
        "line" => {
            let mut parts = vec![format!("{now}°"), "Partly cloudy".into()];
            parts.extend(hl);
            parts.extend(place);
            line(scene, &parts.join("  ·  "), &st.font, size, st.color, align).into_any_element()
        }
        "compact" => justify(
            div().size_full().flex().items_center().gap(scene.u(18.)),
            align,
        )
        .child(weather_glyph(
            scene,
            ih.min(64.),
            st.accent,
            with_alpha(st.color, 0.85),
            true,
        ))
        .child(text(
            scene,
            &format!("{now}°"),
            &st.font,
            size * 1.3,
            st.color,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(scene.u(4.))
                .child(text(
                    scene,
                    "Partly cloudy",
                    &st.font2,
                    st.font2.size,
                    st.color,
                ))
                .when_some(hl, |d, hl| {
                    d.child(text(scene, &hl, &st.font2, st.font2.size, st.muted))
                }),
        )
        .into_any_element(),
        "glyph" => justify(
            div().size_full().flex().items_center().gap(scene.u(18.)),
            align,
        )
        .child(weather_glyph(
            scene,
            ih.min(iw * 0.45),
            st.accent,
            with_alpha(st.color, 0.9),
            true,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(scene.u(4.))
                .child(text(
                    scene,
                    &format!("{now}°"),
                    &st.font,
                    size * 1.4,
                    st.color,
                ))
                .when_some(hl, |d, hl| {
                    d.child(text(scene, &hl, &st.font2, st.font2.size, st.muted))
                }),
        )
        .into_any_element(),
        _ => items(div().size_full().flex().flex_col().gap(scene.u(6.)), align)
            .when_some(place, |d, p| {
                d.child(text(scene, &p, &st.font2, st.font2.size, st.muted))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scene.u(16.))
                    .child(text(
                        scene,
                        &format!("{now}°"),
                        &st.font,
                        size * 2.2,
                        st.color,
                    ))
                    .child(weather_glyph(
                        scene,
                        (size * 2.).min(ih * 0.5),
                        st.accent,
                        with_alpha(st.color, 0.85),
                        true,
                    )),
            )
            .child(text(scene, "Partly cloudy", &st.font, size * 0.8, st.color))
            .when_some(hl, |d, hl| {
                d.child(text(scene, &hl, &st.font2, st.font2.size, st.muted))
            })
            .into_any_element(),
    }
}

fn forecast(scene: &Scene, w: &Value, st: &St, iw: f32, ih: f32) -> AnyElement {
    let days = (prop_num(w, "days", 5.) as usize).clamp(3, 7);
    let data = [
        (21, 12, true),
        (19, 11, true),
        (23, 14, false),
        (17, 9, true),
        (16, 8, true),
        (20, 10, false),
        (22, 13, false),
    ];
    let names = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let start = scene.t.weekday() as usize;
    let size = st.font.size;
    let entry = |i: usize| {
        (
            if i == 0 {
                "Today".to_string()
            } else {
                names[(start + i) % 7].to_string()
            },
            temps(scene, data[i].0),
            temps(scene, data[i].1),
            data[i].2,
        )
    };
    match prop_str(w, "style", "columns") {
        "rows" => div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .children((0..days).map(|i| {
                let (name, hi, lo, cloudy) = entry(i);
                div()
                    .flex()
                    .items_center()
                    .gap(scene.u(16.))
                    .child(div().w(scene.u(iw * 0.3)).child(text(
                        scene,
                        &name,
                        &st.font2,
                        st.font2.size,
                        st.muted,
                    )))
                    .child(weather_glyph(
                        scene,
                        (ih / days as f32 * 0.8).min(40.),
                        st.accent,
                        with_alpha(st.color, 0.85),
                        cloudy,
                    ))
                    .child(div().flex_1())
                    .child(text(
                        scene,
                        &format!("{hi}° / {lo}°"),
                        &st.font,
                        size * 0.8,
                        st.color,
                    ))
            }))
            .into_any_element(),
        "bars" => div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .children((0..days).map(|i| {
                let (name, hi, lo, _) = entry(i);
                let (a, b) = ((data[i].1 - 5) as f32 / 25., (data[i].0 - 5) as f32 / 25.);
                div()
                    .flex()
                    .items_center()
                    .gap(scene.u(12.))
                    .child(div().w(scene.u(iw * 0.18)).child(text(
                        scene,
                        &name,
                        &st.font2,
                        st.font2.size,
                        st.muted,
                    )))
                    .child(text(
                        scene,
                        &format!("{lo}°"),
                        &st.font2,
                        st.font2.size,
                        st.muted,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .h(scene.u(8.))
                            .rounded_full()
                            .bg(with_alpha(st.color, 0.12))
                            .relative()
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(relative(a))
                                    .w(relative(b - a))
                                    .rounded_full()
                                    .bg(st.accent),
                            ),
                    )
                    .child(text(
                        scene,
                        &format!("{hi}°"),
                        &st.font2,
                        st.font2.size,
                        st.color,
                    ))
            }))
            .into_any_element(),
        _ => div()
            .size_full()
            .flex()
            .justify_between()
            .children((0..days).map(|i| {
                let (name, hi, lo, cloudy) = entry(i);
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(scene.u(4.))
                    .child(text(scene, &name, &st.font2, st.font2.size, st.muted))
                    .child(weather_glyph(
                        scene,
                        (ih * 0.35).min(56.),
                        st.accent,
                        with_alpha(st.color, 0.85),
                        cloudy,
                    ))
                    .child(text(
                        scene,
                        &format!("{hi}°"),
                        &st.font,
                        size.min(ih * 0.3),
                        st.color,
                    ))
                    .child(text(
                        scene,
                        &format!("{lo}°"),
                        &st.font2,
                        st.font2.size,
                        st.muted,
                    ))
            }))
            .into_any_element(),
    }
}

fn calendar(scene: &Scene, w: &Value, st: &St, iw: f32, ih: f32) -> AnyElement {
    let t = scene.t;
    let monday = prop_str(w, "startOfWeek", "monday") != "sunday";
    let weeks_col = prop_bool(w, "showWeekNumbers", false);
    let first = t.weekday_of(1);
    let offset = if monday { first } else { (first + 1) % 7 };
    let heads = if monday {
        ["M", "T", "W", "T", "F", "S", "S"]
    } else {
        ["S", "M", "T", "W", "T", "F", "S"]
    };
    let cols = 7 + weeks_col as usize;
    let cell_w = iw / cols as f32;
    let header = st.font2.size * 1.6;
    let cell_h = ((ih - header * 2.) / 6.).max(4.);
    let size = st.font.size.min(cell_h * 0.62);
    let mut grid = div().size_full().flex().flex_col();
    grid = grid.child(div().h(scene.u(header)).flex().items_center().child(text(
        scene,
        &format!("{} {}", m::MONTHS[t.month as usize - 1], t.year),
        &st.font2,
        st.font2.size,
        st.accent,
    )));
    grid = grid.child(
        div()
            .h(scene.u(header))
            .flex()
            .items_center()
            .when(weeks_col, |d| d.child(div().w(scene.u(cell_w))))
            .children(heads.iter().map(|h| {
                div().w(scene.u(cell_w)).flex().justify_center().child(text(
                    scene,
                    h,
                    &st.font2,
                    st.font2.size,
                    st.muted,
                ))
            })),
    );
    let days = t.days_in_month();
    for week in 0..6 {
        let mut row = div().h(scene.u(cell_h)).flex().items_center();
        if weeks_col {
            let day = (week * 7 + 1u32).saturating_sub(offset).max(1).min(days);
            row = row.child(div().w(scene.u(cell_w)).flex().justify_center().child(text(
                scene,
                &m::Sample { day, ..t }.iso_week().to_string(),
                &st.font2,
                st.font2.size,
                st.muted,
            )));
        }
        let mut any = false;
        for col in 0..7 {
            let n = week * 7 + col;
            let cell = div()
                .w(scene.u(cell_w))
                .h_full()
                .flex()
                .items_center()
                .justify_center();
            if n >= offset && n - offset < days {
                any = true;
                let day = n - offset + 1;
                let today = day == t.day;
                row = row.child(
                    cell.child(
                        div()
                            .size(scene.u(cell_h * 0.92))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(today, |d| d.bg(st.accent))
                            .child(text(
                                scene,
                                &day.to_string(),
                                &st.font,
                                size,
                                if today { hex(0xFFFFFF) } else { st.color },
                            )),
                    ),
                );
            } else {
                row = row.child(cell);
            }
        }
        if any {
            grid = grid.child(row);
        }
    }
    grid.into_any_element()
}

fn period_fraction(t: &Sample, kind: &str) -> f32 {
    let day = (t.hour as f32 * 60. + t.minute as f32) / 1440.;
    match kind {
        "week" => (t.weekday() as f32 + day) / 7.,
        "month" => ((t.day - 1) as f32 + day) / t.days_in_month() as f32,
        "year" => {
            ((t.day_of_year() - 1) as f32 + day)
                / if t.days_in_month() == 29 || (t.year % 4 == 0) {
                    366.
                } else {
                    365.
                }
        }
        _ => day,
    }
}

fn progress(scene: &Scene, w: &Value, st: &St, iw: f32, ih: f32) -> AnyElement {
    let kind = prop_str(w, "kind", "day");
    let f = period_fraction(&scene.t, kind);
    let pct = format!("{}%", (f * 100.).round() as i32);
    let label = m::expand_placeholders(prop_str(w, "label", ""), &scene.t, &scene.place());
    let (track, fill_c) = (with_alpha(st.color, 0.15), st.accent);
    let head = |d: Div| {
        d.child(
            div()
                .w_full()
                .flex()
                .justify_between()
                .child(text(scene, &label, &st.font, st.font.size, st.muted))
                .child(text(scene, &pct, &st.font, st.font.size, st.color)),
        )
    };
    match prop_str(w, "style", "bar") {
        "ring" => {
            let d = ih.min(iw);
            justify(
                div().size_full().flex().items_center().gap(scene.u(16.)),
                &st.align,
            )
            .child(
                div().relative().size(scene.u(d)).child(
                    canvas(
                        |_, _, _| (),
                        move |b, _, window, _| {
                            let s = f32::from(b.size.width);
                            let t = s * 0.1;
                            let c = s / 2.;
                            let to_pts = |from: f32, to: f32| -> Vec<Point<Pixels>> {
                                ellipse_pts(c, c, c - t / 2., c - t / 2., from, to, 72)
                                    .into_iter()
                                    .map(|(x, y)| point(b.origin.x + px(x), b.origin.y + px(y)))
                                    .collect()
                            };
                            polyline(window, &to_pts(0., 2. * PI), t, track, true);
                            if f > 0.002 {
                                polyline(
                                    window,
                                    &to_pts(-PI / 2., -PI / 2. + 2. * PI * f),
                                    t,
                                    fill_c,
                                    false,
                                );
                            }
                        },
                    )
                    .size_full(),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(text(scene, &pct, &st.font, st.font.size * 1.4, st.color))
                    .when(!label.is_empty(), |d| {
                        d.child(text(scene, &label, &st.font, st.font.size, st.muted))
                    }),
            )
            .into_any_element()
        }
        "dots" => {
            let n = match kind {
                "week" => 7,
                "month" => scene.t.days_in_month() as usize,
                "year" => 52,
                _ => 24,
            };
            let filled = (f * n as f32).floor() as usize;
            let dot = ((iw - (n as f32 - 1.) * 4.) / n as f32).clamp(2., 22.);
            div()
                .size_full()
                .flex()
                .flex_col()
                .gap(scene.u(8.))
                .map(head)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(scene.u(4.))
                        .children((0..n).map(|i| {
                            div().size(scene.u(dot)).rounded_full().bg(if i < filled {
                                fill_c
                            } else {
                                track
                            })
                        })),
                )
                .into_any_element()
        }
        "percent" => items(div().size_full().flex().flex_col(), &st.align)
            .child(text(scene, &pct, &st.font, st.font.size * 2., st.color))
            .when(!label.is_empty(), |d| {
                d.child(text(scene, &label, &st.font, st.font.size, st.muted))
            })
            .into_any_element(),
        _ => div()
            .size_full()
            .flex()
            .flex_col()
            .gap(scene.u(8.))
            .map(head)
            .child(
                div()
                    .w_full()
                    .h(scene.u(6.))
                    .rounded_full()
                    .bg(track)
                    .child(div().h_full().w(relative(f)).rounded_full().bg(fill_c)),
            )
            .into_any_element(),
    }
}

fn zone_offset(zone: &str) -> f32 {
    match zone {
        "Europe/London" | "Europe/Lisbon" => 1.,
        "Europe/Paris" | "Europe/Berlin" | "Europe/Madrid" | "Europe/Rome" | "Europe/Oslo"
        | "Europe/Stockholm" => 2.,
        "Europe/Athens" | "Europe/Helsinki" => 3.,
        "Asia/Tokyo" | "Asia/Seoul" => 9.,
        "Asia/Shanghai" | "Asia/Singapore" | "Asia/Hong_Kong" => 8.,
        "Asia/Kolkata" => 5.5,
        "Asia/Dubai" => 4.,
        "Australia/Sydney" | "Australia/Melbourne" => 11.,
        "America/Los_Angeles" => -7.,
        "America/Denver" => -6.,
        "America/Chicago" => -5.,
        "America/New_York" | "America/Toronto" => -4.,
        "America/Sao_Paulo" => -3.,
        "Pacific/Auckland" => 13.,
        _ => 0.,
    }
}

fn worldclock(scene: &Scene, w: &Value, st: &St, iw: f32) -> AnyElement {
    let zones: Vec<(String, String)> = prop(w, "zones")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|z| z.as_str())
        .map(|z| match z.split_once('=') {
            Some((label, zone)) => (label.to_string(), zone.to_string()),
            None => (
                z.rsplit('/').next().unwrap_or(z).replace('_', " "),
                z.to_string(),
            ),
        })
        .collect();
    let twelve = prop_str(w, "format", "24h") == "12h";
    // The sample moment is shown as London wall time; other cities follow from offsets.
    let base = scene.t.hour as f32 + scene.t.minute as f32 / 60. - 1.;
    let time = |zone: &str| {
        let local = (base + zone_offset(zone)).rem_euclid(24.);
        let (h, m) = (
            local.floor() as u32,
            ((local.fract() * 60.).round() as u32).min(59),
        );
        clock_text(
            &Sample {
                hour: h,
                minute: m,
                ..scene.t
            },
            twelve,
            false,
        )
    };
    let style_name = prop_str(w, "style", "row");
    match style_name {
        "stack" => div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .children(zones.iter().map(|(label, zone)| {
                div()
                    .flex()
                    .justify_between()
                    .items_baseline()
                    .child(text(scene, label, &st.font2, st.font2.size, st.muted))
                    .child(text(scene, &time(zone), &st.font, st.font.size, st.color))
            }))
            .into_any_element(),
        _ => {
            let board = style_name == "board";
            let n = zones.len().max(1);
            justify(
                div().size_full().flex().items_center(),
                if board { "start" } else { &st.align },
            )
            .when(!board, |d| d.gap(scene.u(48.)))
            .children(zones.iter().enumerate().map(|(i, (label, zone))| {
                div()
                    .when(board, |d| {
                        d.w(scene.u(iw / n as f32)).h_full().px(scene.u(14.))
                    })
                    .when(board && i > 0, |d| {
                        d.border_l(scene.u(2.).max(px(0.5)))
                            .border_color(with_alpha(st.color, 0.12))
                    })
                    .flex()
                    .items_center()
                    .when(board, |d| d.justify_between())
                    .gap(scene.u(14.))
                    .child(text(scene, label, &st.font2, st.font2.size, st.muted))
                    .child(text(
                        scene,
                        &time(zone),
                        &st.font,
                        st.font.size,
                        if board && i == 0 { st.accent } else { st.color },
                    ))
            }))
            .into_any_element()
        }
    }
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Moon age as a fraction of the synodic month (0 = new, 0.5 = full).
pub fn moon_age(t: &Sample) -> f32 {
    let days = days_from_civil(t.year, t.month, t.day) as f64 + t.hour as f64 / 24.;
    let reference = days_from_civil(2000, 1, 6) as f64 + 18.23 / 24.;
    (((days - reference) / 29.530_588).rem_euclid(1.)) as f32
}
fn moon_name(age: f32) -> &'static str {
    match age {
        a if a < 0.03 => "New moon",
        a if a < 0.22 => "Waxing crescent",
        a if a < 0.28 => "First quarter",
        a if a < 0.47 => "Waxing gibbous",
        a if a < 0.53 => "Full moon",
        a if a < 0.72 => "Waning gibbous",
        a if a < 0.78 => "Last quarter",
        a if a < 0.97 => "Waning crescent",
        _ => "New moon",
    }
}

fn moon(scene: &Scene, w: &Value, st: &St, ih: f32) -> AnyElement {
    let age = moon_age(&scene.t);
    let illum = ((1. - (2. * PI * age).cos()) / 2. * 100.).round() as i32;
    let name = prop_bool(w, "showName", true).then_some(moon_name(age));
    let lit = prop_bool(w, "showIllumination", true).then(|| format!("{illum}% lit"));
    if prop_str(w, "style", "disc") == "line" {
        let mut parts = vec!["Moon".to_string()];
        parts.extend(name.map(String::from));
        parts.extend(lit);
        return line(
            scene,
            &parts.join(" · "),
            &st.font,
            st.font.size,
            st.color,
            &st.align,
        )
        .into_any_element();
    }
    let (dark, light) = (with_alpha(st.color, 0.12), st.color);
    let d = (ih * 0.62).max(8.);
    items(
        div().size_full().flex().flex_col().gap(scene.u(10.)),
        &st.align,
    )
    .child(
        div().size(scene.u(d)).child(
            canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    let r = f32::from(b.size.width) / 2.;
                    disc(window, b, r, r, r, dark);
                    let k = (2. * PI * age).cos();
                    let mut right = Vec::new();
                    let mut left = Vec::new();
                    for i in 0..=40 {
                        let y = -r + 2. * r * i as f32 / 40.;
                        let xl = (r * r - y * y).max(0.).sqrt();
                        let (a, bx) = if age < 0.5 {
                            (k * xl, xl)
                        } else {
                            (-xl, -k * xl)
                        };
                        left.push(point(b.origin.x + px(r + a), b.origin.y + px(r + y)));
                        right.push(point(b.origin.x + px(r + bx), b.origin.y + px(r + y)));
                    }
                    right.extend(left.into_iter().rev());
                    poly(window, &right, light);
                },
            )
            .size_full(),
        ),
    )
    .when_some(name, |d, n| {
        d.child(text(scene, n, &st.font, st.font.size, st.color))
    })
    .when_some(lit, |d, l| {
        d.child(text(scene, &l, &st.font2, st.font2.size, st.muted))
    })
    .into_any_element()
}

/// Sunrise and sunset (local solar hours) for a latitude and day of year.
pub fn sun_times(latitude: f32, day_of_year: u32) -> (f32, f32) {
    let decl = 23.44f32.to_radians() * (2. * PI * (284. + day_of_year as f32) / 365.).sin();
    let lat = latitude.to_radians();
    let cos_w = (-(lat.tan() * decl.tan())).clamp(-1., 1.);
    let half = cos_w.acos().to_degrees() / 15.;
    (12. - half, 12. + half)
}
fn hm(hours: f32, twelve: bool) -> String {
    let h = hours.floor() as u32;
    let m = ((hours.fract() * 60.).round() as u32).min(59);
    if twelve {
        format!("{}:{m:02} {}", hour12(h), if h < 12 { "AM" } else { "PM" })
    } else {
        format!("{h:02}:{m:02}")
    }
}

fn sun(scene: &Scene, w: &Value, st: &St, iw: f32, ih: f32) -> AnyElement {
    let twelve = prop_str(w, "format", "24h") == "12h";
    let (rise, set) = sun_times(scene.latitude(), scene.t.day_of_year());
    let now = scene.t.hour as f32 + scene.t.minute as f32 / 60.;
    let left = (set - now).max(0.);
    let left_text = if now < rise || now > set {
        "after dark".to_string()
    } else {
        format!(
            "{}h {:02}m of light left",
            left.floor(),
            (left.fract() * 60.).round() as u32
        )
    };
    if prop_str(w, "style", "arc") == "line" {
        let value = format!(
            "Sunrise {}  ·  Sunset {}",
            hm(rise, twelve),
            hm(set, twelve)
        );
        return line(scene, &value, &st.font, st.font.size, st.color, &st.align).into_any_element();
    }
    let frac = ((now - rise) / (set - rise)).clamp(0., 1.);
    let (track, accent) = (with_alpha(st.color, 0.3), st.accent);
    let arc_h = (ih - st.font2.size * 3.).max(8.);
    let _ = iw;
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(scene.u(6.))
        .child(text(scene, &left_text, &st.font2, st.font2.size, st.muted))
        .child(
            div().w_full().h(scene.u(arc_h)).child(
                canvas(
                    |_, _, _| (),
                    move |b, _, window, _| {
                        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                        let pts: Vec<Point<Pixels>> =
                            ellipse_pts(w / 2., h, w / 2. - 4., h - 4., PI, 2. * PI, 48)
                                .into_iter()
                                .map(|(x, y)| point(b.origin.x + px(x), b.origin.y + px(y)))
                                .collect();
                        polyline(window, &pts, (w / 160.).max(0.8), track, false);
                        polyline(
                            window,
                            &[
                                point(b.origin.x, b.origin.y + px(h - 0.5)),
                                point(b.origin.x + px(w), b.origin.y + px(h - 0.5)),
                            ],
                            (w / 300.).max(0.5),
                            track,
                            false,
                        );
                        let a = PI + PI * frac;
                        disc(
                            window,
                            b,
                            w / 2. + (w / 2. - 4.) * a.cos(),
                            h + (h - 4.) * a.sin(),
                            (w / 28.).max(1.5),
                            accent,
                        );
                    },
                )
                .size_full(),
            ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .justify_between()
                .child(text(
                    scene,
                    &hm(rise, twelve),
                    &st.font,
                    st.font.size,
                    st.color,
                ))
                .child(text(
                    scene,
                    &hm(set, twelve),
                    &st.font,
                    st.font.size,
                    st.color,
                )),
        )
        .into_any_element()
}

const EVENTS: [(&str, &str); 6] = [
    (
        "1973",
        "The Sydney Opera House is opened by Queen Elizabeth II after sixteen years of construction.",
    ),
    (
        "1803",
        "The United States Senate ratifies the Louisiana Purchase, doubling the size of the young nation.",
    ),
    (
        "1944",
        "Allied forces land on Leyte as General MacArthur returns to the Philippines.",
    ),
    (
        "1947",
        "The House Un-American Activities Committee opens its hearings into Hollywood.",
    ),
    (
        "1968",
        "Jacqueline Kennedy marries the Greek shipping magnate Aristotle Onassis on Skorpios.",
    ),
    (
        "2011",
        "Muammar Gaddafi is killed in Sirte, ending eight months of civil war in Libya.",
    ),
];

fn onthisday(scene: &Scene, w: &Value, st: &St) -> AnyElement {
    let count = (prop_num(w, "count", 5.) as usize).clamp(1, EVENTS.len());
    let year = prop_bool(w, "showYear", true);
    let align = st.align.as_str();
    if prop_str(w, "style", "lead") == "list" {
        return div()
            .size_full()
            .flex()
            .flex_col()
            .gap(scene.u(14.))
            .children(EVENTS.iter().take(count).map(|(y, e)| {
                div()
                    .flex()
                    .gap(scene.u(16.))
                    .when(year, |d| {
                        d.child(text(scene, y, &st.font2, st.font2.size, st.accent))
                    })
                    .child(div().flex_1().min_w_0().child(para(
                        scene,
                        e,
                        &st.font,
                        st.font.size * 0.7,
                        st.color,
                        "start",
                        1,
                    )))
            }))
            .into_any_element();
    }
    let (y, e) = EVENTS[0];
    items(div().size_full().flex().flex_col().gap(scene.u(14.)), align)
        .child(line(
            scene,
            &format!(
                "On this day{}",
                if year {
                    format!(" · {y}")
                } else {
                    String::new()
                }
            ),
            &st.font2,
            st.font2.size,
            st.accent,
            align,
        ))
        .child(para(scene, e, &st.font, st.font.size, st.color, align, 4))
        .child(line(
            scene,
            &format!("1 of {count} · Wikipedia"),
            &st.font2,
            st.font2.size,
            st.muted,
            align,
        ))
        .into_any_element()
}

const STORIES: [(&str, &str); 6] = [
    (
        "A tiny e-ink weather station that runs for a year on one charge",
        "412 points · 96 comments",
    ),
    (
        "Show HN: I rebuilt my TV's launcher around a split-flap board",
        "268 points · 51 comments",
    ),
    (
        "The forgotten typefaces of mid-century railway signage",
        "190 points · 38 comments",
    ),
    (
        "Why the night sky is darker than you think",
        "157 points · 44 comments",
    ),
    (
        "Restoring a 1975 NASA graphics standards manual, page by page",
        "133 points · 19 comments",
    ),
    (
        "How public broadcasters chose their station idents",
        "98 points · 12 comments",
    ),
];

fn headlines(scene: &Scene, w: &Value, st: &St) -> AnyElement {
    let count = (prop_num(w, "count", 5.) as usize).clamp(1, STORIES.len());
    let label = prop_str(w, "label", "");
    let label = if label.is_empty() {
        if prop_str(w, "source", "hackernews") == "rss" {
            "Your feed"
        } else {
            "Hacker News"
        }
    } else {
        label
    };
    let align = st.align.as_str();
    match prop_str(w, "style", "list") {
        "ticker" => div()
            .size_full()
            .flex()
            .items_center()
            .gap(scene.u(24.))
            .overflow_hidden()
            .child(text(scene, label, &st.font2, st.font2.size, st.accent))
            .child(text(
                scene,
                &STORIES
                    .iter()
                    .take(count)
                    .map(|s| s.0)
                    .collect::<Vec<_>>()
                    .join("   •   "),
                &st.font,
                st.font.size,
                st.color,
            ))
            .into_any_element(),
        "lead" => items(div().size_full().flex().flex_col().gap(scene.u(10.)), align)
            .child(line(
                scene,
                label,
                &st.font2,
                st.font2.size,
                st.accent,
                align,
            ))
            .child(para(
                scene,
                STORIES[0].0,
                &st.font,
                st.font.size * 1.4,
                st.color,
                align,
                3,
            ))
            .child(line(
                scene,
                STORIES[0].1,
                &st.font2,
                st.font2.size,
                st.muted,
                align,
            ))
            .into_any_element(),
        _ => div()
            .size_full()
            .flex()
            .flex_col()
            .gap(scene.u(10.))
            .child(line(
                scene,
                label,
                &st.font2,
                st.font2.size,
                st.accent,
                align,
            ))
            .children(
                STORIES
                    .iter()
                    .take(count)
                    .enumerate()
                    .map(|(i, (title, meta))| {
                        div()
                            .flex()
                            .gap(scene.u(14.))
                            .child(text(
                                scene,
                                &format!("{}", i + 1),
                                &st.font2,
                                st.font2.size,
                                st.muted,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(para(
                                        scene,
                                        title,
                                        &st.font,
                                        st.font.size,
                                        st.color,
                                        "start",
                                        1,
                                    ))
                                    .child(text(
                                        scene,
                                        meta,
                                        &st.font2,
                                        st.font2.size * 0.9,
                                        st.muted,
                                    )),
                            )
                    }),
            )
            .into_any_element(),
    }
}

const QUAKES: [(&str, &str, &str); 6] = [
    ("4.6", "12 km SW of Ridgecrest, California", "14 min ago"),
    ("5.1", "Off the east coast of Honshu, Japan", "38 min ago"),
    ("3.2", "8 km N of Anchorage, Alaska", "1 h ago"),
    ("2.9", "Central Mid-Atlantic Ridge", "2 h ago"),
    ("4.0", "22 km E of Hualien City, Taiwan", "3 h ago"),
    ("3.4", "Reykjanes Peninsula, Iceland", "4 h ago"),
];

fn quakes(scene: &Scene, w: &Value, st: &St) -> AnyElement {
    let count = (prop_num(w, "count", 6.) as usize).clamp(1, QUAKES.len());
    let min = prop_num(w, "minMagnitude", 2.5);
    let shown: Vec<_> = QUAKES
        .iter()
        .filter(|q| q.0.parse::<f64>().unwrap_or(0.) >= min)
        .take(count)
        .collect();
    let label = prop_str(w, "label", "Earthquakes");
    let label = if label.is_empty() {
        "Earthquakes"
    } else {
        label
    };
    if prop_str(w, "style", "list") == "ticker" {
        return div()
            .size_full()
            .flex()
            .items_center()
            .gap(scene.u(28.))
            .overflow_hidden()
            .child(text(scene, label, &st.font2, st.font2.size, st.color))
            .child(text(
                scene,
                &shown
                    .iter()
                    .map(|q| format!("M{} {} · {}", q.0, q.1, q.2))
                    .collect::<Vec<_>>()
                    .join("   ///   "),
                &st.font,
                st.font.size,
                st.color,
            ))
            .into_any_element();
    }
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(scene.u(8.))
        .child(text(scene, label, &st.font2, st.font2.size, st.accent))
        .children(shown.iter().map(|q| {
            div()
                .flex()
                .items_baseline()
                .gap(scene.u(14.))
                .child(text(
                    scene,
                    &format!("M {}", q.0),
                    &st.font,
                    st.font.size,
                    st.accent,
                ))
                .child(div().flex_1().min_w_0().overflow_hidden().child(text(
                    scene,
                    q.1,
                    &st.font,
                    st.font.size * 0.8,
                    st.color,
                )))
                .child(text(scene, q.2, &st.font2, st.font2.size, st.muted))
        }))
        .into_any_element()
}

fn iss(scene: &Scene, w: &Value, st: &St, ih: f32) -> AnyElement {
    let readout = [("LAT", "23.41° N"), ("LON", "101.27° E"), ("ALT", "418 km")];
    if prop_str(w, "style", "map") == "readout" {
        return items(
            div().size_full().flex().flex_col().gap(scene.u(4.)),
            &st.align,
        )
        .child(text(
            scene,
            "ISS · live",
            &st.font2,
            st.font2.size,
            st.accent,
        ))
        .child(text(
            scene,
            &format!("{}  {}", readout[0].1, readout[1].1),
            &st.font,
            st.font.size,
            st.color,
        ))
        .child(text(
            scene,
            &format!("{} · 7.66 km/s", readout[2].1),
            &st.font2,
            st.font2.size,
            st.muted,
        ))
        .into_any_element();
    }
    let trail = prop_num(w, "trail", 45.) as f32;
    let (grid_c, accent, color) = (with_alpha(st.color, 0.14), st.accent, st.color);
    let map_h = (ih - st.font2.size * 2.6).max(8.);
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(scene.u(10.))
        .child(
            div()
                .w_full()
                .flex()
                .justify_between()
                .child(text(
                    scene,
                    "International Space Station",
                    &st.font2,
                    st.font2.size,
                    st.muted,
                ))
                .child(text(scene, "LIVE", &st.font2, st.font2.size, accent)),
        )
        .child(
            div().w_full().h(scene.u(map_h)).child(
                canvas(
                    |_, _, _| (),
                    move |b, _, window, _| {
                        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                        let o = b.origin;
                        let thin = (w / 500.).max(0.5);
                        for i in 0..=12 {
                            let x = w * i as f32 / 12.;
                            polyline(
                                window,
                                &[point(o.x + px(x), o.y), point(o.x + px(x), o.y + px(h))],
                                thin,
                                grid_c,
                                false,
                            );
                        }
                        for i in 0..=6 {
                            let y = h * i as f32 / 6.;
                            polyline(
                                window,
                                &[point(o.x, o.y + px(y)), point(o.x + px(w), o.y + px(y))],
                                thin,
                                grid_c,
                                false,
                            );
                        }
                        let span = (trail / 92.).clamp(0.05, 1.);
                        let end = 0.78;
                        let pts: Vec<Point<Pixels>> = (0..=60)
                            .map(|i| {
                                let u = end - span + span * i as f32 / 60.;
                                let lat = 51.6 * (u * 2. * PI * 1.0 + 0.6).sin();
                                point(
                                    o.x + px(u.rem_euclid(1.) * w),
                                    o.y + px(h / 2. - lat / 90. * h / 2.),
                                )
                            })
                            .collect();
                        polyline(
                            window,
                            &pts,
                            (w / 220.).max(0.8),
                            with_alpha(accent, 0.8),
                            false,
                        );
                        if let Some(p) = pts.last() {
                            disc(
                                window,
                                b,
                                f32::from(p.x - o.x),
                                f32::from(p.y - o.y),
                                (w / 70.).max(1.5),
                                accent,
                            );
                            disc(
                                window,
                                b,
                                f32::from(p.x - o.x),
                                f32::from(p.y - o.y),
                                (w / 35.).max(3.),
                                with_alpha(accent, 0.25),
                            );
                        }
                        let _ = color;
                    },
                )
                .size_full(),
            ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .justify_between()
                .children(readout.iter().map(|(k, v)| {
                    div()
                        .flex()
                        .items_baseline()
                        .gap(scene.u(8.))
                        .child(text(scene, k, &st.font2, st.font2.size, st.muted))
                        .child(text(
                            scene,
                            v,
                            &st.font,
                            st.font.size.min(st.font2.size * 1.25),
                            st.color,
                        ))
                })),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{Sample, gpui_family, moon_age, sun_times, word_clock};

    #[test]
    fn word_clock_lights_the_right_words() {
        assert_eq!(
            word_clock(10, 20),
            vec!["it", "is", "twenty", "minutes", "past", "h10"]
        );
        assert_eq!(word_clock(10, 0), vec!["it", "is", "oclock", "h10"]);
        assert_eq!(word_clock(10, 45), vec!["it", "is", "quarter", "to", "h11"]);
        assert_eq!(word_clock(23, 58), vec!["it", "is", "oclock", "h12"]);
        assert_eq!(word_clock(12, 30), vec!["it", "is", "half", "past", "h12"]);
    }

    #[test]
    fn almanac_math_is_plausible() {
        let full = Sample::parse("2026-10-26", 12, 0);
        assert!((moon_age(&full) - 0.5).abs() < 0.1, "{}", moon_age(&full));
        let (rise, set) = sun_times(40.7, 172);
        assert!((set - rise - 15.).abs() < 0.6, "{rise} {set}");
        let (rise, set) = sun_times(40.7, 355);
        assert!((set - rise - 9.3).abs() < 0.6, "{rise} {set}");
    }

    #[test]
    fn family_mapping_falls_back_to_outfit() {
        assert_eq!(gpui_family("Comic Sans", 400.).as_ref(), "Outfit");
        assert_eq!(gpui_family("Fraunces", 400.).as_ref(), "Fraunces");
    }
}
