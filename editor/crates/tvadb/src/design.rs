//! Launcher design documents (Remotif Home 5+). Contract: docs/designs.md.
//! Shared by the desktop backend and MCP argument checks. Full document parsing uses
//! `tvcore` in the desktop app; this module only enforces the transport envelope.
use serde_json::{Value, json};

/// `Settings.Global` key holding the legacy single lowercase-hex UTF-8 JSON document. New writes
/// also mirror here while the document fits [`LEGACY_MAX_JSON_BYTES`].
pub const SETTING: &str = "remotif_design";
/// Manifest key for the chunked store. Written last and hash-verified; without it readers use the
/// legacy single value.
pub const MANIFEST_KEY: &str = "remotif_design.meta";
/// The generation currently being written. A failed write leaves this marker behind so the next
/// writer can delete its chunks even though no manifest was published.
pub const PENDING_KEY: &str = "remotif_design.pending";
/// Per-chunk key: `remotif_design.<generation>.<index>`.
pub fn chunk_key(generation: &str, index: usize) -> String {
    format!("{SETTING}.{generation}.{index}")
}
/// Pre-generation chunk key, read for compatibility and deleted after the next successful write.
pub fn legacy_layout_chunk_key(index: usize) -> String {
    format!("{SETTING}.{index}")
}
/// Largest document still mirrored in the legacy single setting. Older launchers can read exactly
/// this much; larger documents are chunk-only (never truncated into the legacy key).
pub const LEGACY_MAX_JSON_BYTES: usize = 49_152;
/// Lowercase hex characters per chunk (12 KiB of document bytes). This is a per-settings-argument
/// bound, not a total-document cap.
pub const CHUNK_HEX_CHARS: usize = 24_576;
/// Document bytes per chunk.
pub const CHUNK_BYTES: usize = CHUNK_HEX_CHARS / 2;
/// Installed launcher versionCode that renders design documents.
pub const MIN_LAUNCHER_VERSION: u64 = 5;
/// Capability string reported by `read_home` only when Home 5+ is installed.
pub const CAPABILITY: &str = "design_documents";
/// Built-in designs in gallery order (`schema/designs/<id>.json`).
pub const BUILT_IN: [&str; 21] = [
    "remotif-signature",
    "almanac",
    "night-drive",
    "window-seat",
    "northern",
    "hyperlane",
    "midnight-run",
    "mercury",
    "orrery",
    "overview",
    "helios",
    "shakedown",
    "canvas-lab",
    "broadsheet",
    "departures",
    "bauhaus",
    "ma",
    "terminal",
    "sunroom",
    "marquee",
    "neon-glass",
];
/// Widget types the launcher's design renderer draws (`schema/widgets` also holds specs for
/// `nowPlaying` and `usage`, which the design renderer does not draw).
pub const WIDGETS: [&str; 27] = [
    "clock", "date", "greeting", "text", "image", "caption", "dock", "applist", "system", "weather",
    "forecast", "quote", "divider", "worldclock", "moon", "sun", "onthisday", "headlines", "quakes",
    "iss", "calendar", "progress", "shape", "canvas", "radar", "hardware", "spectrum",
];
/// Bundled design typefaces (`brand/fonts/designs`, docs/designs.md "Fonts").
pub const FONTS: [&str; 23] = [
    "Outfit", "Anton", "Archivo Black", "Montserrat", "Oswald", "League Spartan", "Barlow Condensed",
    "Lilita One", "Jaro", "Geist", "Instrument Serif", "Rethink Sans", "Inter", "Poppins", "Fraunces",
    "IBM Plex Mono", "Space Grotesk", "JetBrains Mono", "Bebas Neue", "Bricolage Grotesque", "Syne",
    "Cormorant Garamond", "Unbounded",
];
pub const SHADERS: [&str; 12] = [
    "blob", "glitch", "silk", "atmos", "ocean", "wormhole", "outrun", "liquid", "orrery", "planet", "custom",
    "video",
];
/// A custom GLSL source larger than this is rejected rather than silently ignored.
pub const MAX_SHADER_SOURCE_CHARS: usize = 32_768;
pub const ENTRANCES: [&str; 10] = [
    "none", "fade", "rise", "drop", "scale", "wipe", "slide", "blur", "typewriter", "flap",
];
pub const FOCUS_MOTIONS: [&str; 9] =
    ["lift", "glow", "underline", "invert", "outline", "fill", "tilt", "spotlight", "console"];
pub const AMBIENTS: [&str; 11] = [
    "none", "kenburns", "drift", "breathe", "starfield", "grain", "scanlines", "aurora", "sky",
    "fireflies", "shapes",
];
pub const OVERLAYS: [&str; 5] = ["grain", "scanlines", "starfield", "fireflies", "aurora"];
pub const LAUNCHES: [&str; 4] = ["none", "iris", "zoom", "shatter"];
/// Detail-window transitions (`detail.transition.type`), the launcher's `DetailSpec.TRANSITIONS`.
pub const DETAIL_TRANSITIONS: [&str; 7] = ["shatter", "fade", "zoom", "slide", "flip", "dissolve", "none"];
/// Widget types that open a detail window when `detail.widgets` is absent (`DetailSpec.DEFAULT_TYPES`).
pub const DETAIL_DEFAULT_TYPES: [&str; 7] = ["weather", "forecast", "radar", "sun", "moon", "calendar", "worldclock"];
/// UI sound events (`sounds.events`), the launcher's `UiSounds.EVENTS`.
pub const SOUND_EVENTS: [&str; 6] = ["focus", "select", "launch", "open", "close", "toggle"];
/// Built-in synthesized sound presets, the launcher's `UiSounds.PRESETS`.
pub const SOUND_PRESETS: [&str; 11] = ["tick", "softtick", "click", "crisp", "pop", "blip", "thud", "chime", "whoosh", "whooshdown", "shatter"];
const SOUND_WAVES: [&str; 5] = ["sine", "triangle", "square", "noise", "glass"];

/// Sections of the weather window (`detail.sections` on a weather or forecast widget).
pub const DETAIL_SECTIONS: [&str; 4] = ["now", "details", "hourly", "daily"];
/// Sections of the moon window (`detail.sections` on a moon widget, launcher 23+).
pub const DETAIL_MOON_SECTIONS: [&str; 4] = ["overview", "orbit", "orientation", "source"];
/// Sections of the Today/Calendar window (`detail.sections` on a calendar widget, launcher 24+).
pub const DETAIL_CALENDAR_SECTIONS: [&str; 3] = ["month", "agenda", "upcoming"];
pub const TRANSFORM_KEYS: [&str; 6] = ["rotateX", "rotateY", "rotate", "pivotX", "pivotY", "perspective"];
pub const FOCUSABLE: [&str; 3] = ["dock", "applist", "system"];
pub const UPDATE_REQUIRED: &str =
    "Update Remotif Home to version 5 to use designs. Nothing was changed.";

/// Remotif's screensaver component, set when a design is applied.
pub fn dream() -> String {
    format!("{}/com.gathin.tvhome.TvHomeDream", crate::LAUNCHER)
}

/// Envelope check shared by MCP admission and the desktop encoder: a JSON object with
/// `schemaVersion` 1, an object `surfaces.home`, and compact JSON within the limit.
/// Returns the compact JSON text.
pub fn check(document: &Value) -> Result<String, String> {
    if !document.is_object() {
        return Err("A design document must be a JSON object.".into());
    }
    if document["schemaVersion"] != json!(1) {
        return Err("Design documents must use schemaVersion 1.".into());
    }
    if !document["surfaces"]["home"].is_object() {
        return Err("A design document needs a surfaces.home object.".into());
    }
    let compact = serde_json::to_string(document).map_err(|e| e.to_string())?;
    validate_radar(document)?;
    validate_spectrum(document)?;
    validate_card_glass(document)?;
    crate::card_decor::validate(document)?;
    if let Some(source) = document["shader"]["source"].as_str()
        && source.len() > MAX_SHADER_SOURCE_CHARS
    {
        return Err(format!(
            "shader.source is {} characters; the per-asset limit is {MAX_SHADER_SOURCE_CHARS}. Nothing was changed.",
            source.len()
        ));
    }
    Ok(compact)
}

/// Discovery metadata for the native `radar` widget. `type`, `title`, `fields` and their
/// defaults mirror `schema/widgets/radar.json`; the rest states the implemented data contract
/// so an agent never guesses a prop or confuses optical-flow motion with measured velocity.
fn radar_reference() -> Value {
    json!({
        "type": "radar",
        "title": "Weather radar",
        "min_launcher_version": RADAR_VERSION,
        "requires": {
            "location": "TV weather location (the same DesignContext.place the weather widget uses); no per-widget latitude/longitude prop",
            "network": true,
            "native_review": true,
            "launcher": "Remotif Home 23+",
        },
        "fields": {
            "mode": {
                "path": "props.mode",
                "type": "enum",
                "values": RADAR_MODES,
                "default": "reflectivity",
                "description": "reflectivity = LibreWXR observed radar raster tiles rendered by MapLibre Native; velocity = measured IEM N0S storm-relative radial velocity. Detail Up/Down also switches it.",
            },
            "overlays": {
                "path": "props.overlays",
                "type": "list<enum>",
                "values": RADAR_OVERLAYS,
                "default": RADAR_DEFAULT_OVERLAYS,
                "description": "Independent reflectivity overlays in draw order: cells = detected storm cells with motion arrows derived from optical flow, lightning = approximate GOES GLM optical centroids, alerts = NWS alert areas. Empty hides all overlays. Velocity ignores them.",
            },
            "basemap": {
                "path": "props.basemap",
                "type": "enum",
                "values": RADAR_BASEMAPS,
                "default": RADAR_DEFAULT_BASEMAP,
                "description": "MapLibre Native basemap style: dark or positron light cartography, both from OpenFreeMap vector tiles.",
            },
            "timelineSeconds": {
                "path": "props.timelineSeconds",
                "type": "int",
                "min": RADAR_TIMELINE_MIN_SECONDS,
                "max": RADAR_TIMELINE_MAX_SECONDS,
                "default": RADAR_DEFAULT_TIMELINE_SECONDS,
                "description": "Detail playback speed: seconds per observed frame, 1 (fastest) to 3 (slowest).",
            },
            "fullBleed": {
                "path": "props.fullBleed",
                "type": "bool",
                "default": false,
                "description": "Compact card only: draw the map across the full card and under the overlay, clipped by the authored card path. No reserved header or footer strip.",
            },
            "showHeader": {
                "path": "props.showHeader",
                "type": "bool",
                "default": true,
                "description": "Compact card only: draw the built-in RADAR title/time header when not full-bleed. The design may instead carry its own label.",
            },
            "showLegend": {
                "path": "props.showLegend",
                "type": "bool",
                "default": true,
                "description": "Compact card only: draw the dBZ legend overlay. Attribution and observation time remain.",
            },
        },
        "modes": [
            {"id": "reflectivity", "product": "LibreWXR composite", "title": "Reflectivity", "units": "dBZ", "description": "Observed precipitation reflectivity from LibreWXR raster tiles rendered by MapLibre Native; strongest available radar composite, satellite-derived or modelled where radar coverage ends."},
            {"id": "velocity", "product": "N0S", "title": "Storm-relative velocity", "units": "kt", "description": "Measured single-station IEM N0S radial motion toward or away from the nearest NEXRAD station, storm-relative; not a full wind field and never derived from optical flow."},
        ],
        "products": {
            "reflectivity": {
                "source": "LibreWXR radar raster tiles",
                "renderer": "MapLibre Native",
                "basemap": "OpenFreeMap vector tiles",
                "units": "dBZ",
                "overlays": RADAR_OVERLAYS,
            },
            "velocity": {
                "source": "IEM single-station NEXRAD N0S",
                "measured": true,
                "distinction": "Velocity stays on the measured IEM N0S path. Storm-cell motion arrows are optical-flow estimates and are never labelled velocity or Doppler.",
            },
        },
        "detail": {
            "open": "Home opens the native radar detail; radar is in DETAIL_DEFAULT_TYPES.",
            "controls": "Up/Down switches product, Left/Right scrubs observed frames, OK pauses or plays the cached loop; playback speed is props.timelineSeconds.",
            "props": "Play/pause and scan scrub are detail interactions; mode, overlays, basemap and timelineSeconds are document props.",
        },
        "freshness": {
            "clock": "Timestamps under the map are observation times from the source frame lists, never fetch times.",
            "scan_stale_after_ms": RADAR_SCAN_STALE_MS,
            "scan_stale_label": "STALE",
            "lightning_window_ms": RADAR_GLM_WINDOW_MS,
            "state_labels": ["fresh", "stale", "unavailable"],
            "semantics": "A latest observation at or older than scan_stale_after_ms, or timestamped in the future, is stale; a failed refresh keeps the last good frames and marks them stale.",
            "reflectivity": "LibreWXR raster frames carry their own observation timestamps; the card and detail show those source times, never the fetch time.",
            "velocity": "IEM N0S scans carry their own observation timestamps and use the same stale rule.",
            "storm_cells": "Detected on the latest reflectivity observation. Motion speed and heading come from optical flow between successive frames, not Doppler radar; historical cell positions are not reconstructed.",
            "lightning": "Approximate GOES GLM optical flash centroids from about the past five minutes, each with its own observation time. They are not precise ground-strike points.",
        },
        "layers": {
            "reflectivity": {
                "source": "LibreWXR radar raster tiles",
                "renderer": "MapLibre Native",
                "shown": "when mode is reflectivity",
            },
            "basemap": {
                "source": "OpenFreeMap vector tiles styled with OpenMapTiles",
                "styles": RADAR_BASEMAPS,
                "shown": "always under the reflectivity layer",
            },
            "storm_cells": {
                "source": "LibreWXR storm-cell detection",
                "shown": "with the latest reflectivity observation when overlays contain cells",
                "motion": "optical flow between successive frames; an estimate, not Doppler velocity",
            },
            "lightning": {
                "source": "NOAA GOES-18/19 GLM-L2-LCFA individual flash centroids",
                "window_ms": RADAR_GLM_WINDOW_MS,
                "shown": "on the latest reflectivity observation when overlays contain lightning",
                "wording": "approximate optical flash centroids from about the past five minutes, not precise ground strikes; distances are never synthesized from density",
            },
            "alerts": {
                "source": "NWS active alerts for the TV location",
                "shown": "when overlays contain alerts; the event name is labelled STALE when the alert feed is stale",
            },
        },
        "attribution": {
            "required": true,
            "text": "Radar: LibreWXR (CC BY 4.0; Italy DPC data CC BY-SA 4.0) | Map: OpenFreeMap © OpenMapTiles, data from OpenStreetMap | Lightning: NOAA GOES-R GLM",
            "radar": "LibreWXR public tiles are CC BY 4.0. The Italy DPC composite is the exception: CC BY-SA 4.0, attribution-share-alike. Keep the credit visible on the card and in detail.",
            "basemap": "OpenFreeMap © OpenMapTiles, data from OpenStreetMap. Required wherever the basemap is drawn.",
            "lightning": "Lightning: NOAA GOES-R Geostationary Lightning Mapper (GLM).",
            "display": "Shown on the card and in the native detail; never hidden behind an info interaction.",
        },
        "location": {
            "required": true,
            "source": "TV weather location; the widget has no latitude/longitude prop",
            "missing": "the card shows \"Set a location to view radar\"",
        },
        "limitations": [
            "LibreWXR radar coverage varies by region; outside radar domains the reflectivity layer is satellite-derived observed precipitation, not radar-grade.",
            "Storm-cell motion comes from optical flow between frames; it is not Doppler velocity and does not predict cell initiation or decay.",
            "GLM coverage is the Americas and adjacent oceans; elsewhere individual flashes are unavailable.",
            "GLM centroids are approximate optical flash locations, not precise ground-strike points, and are not a full lightning network.",
            "Velocity remains measured IEM N0S and is unavailable when the nearest NEXRAD station or IEM feed is unavailable.",
            "The map viewport is fixed around the TV location; there is no zoom prop.",
            "Full-screen lightning effects are not implemented.",
            "IEM requests are limited and cached; its service is not intended for thousands of concurrent users.",
        ],
        "sources": [
            {"name": "LibreWXR radar tiles", "url": "https://github.com/JoshuaKimsey/LibreWXR"},
            {"name": "MapLibre Native", "url": "https://maplibre.org/"},
            {"name": "OpenFreeMap", "url": "https://openfreemap.org/"},
            {"name": "OpenMapTiles", "url": "https://www.openmaptiles.org/"},
            {"name": "OpenStreetMap", "url": "https://www.openstreetmap.org/copyright"},
            {"name": "IEM NEXRAD RIDGE", "url": "https://mesonet.agron.iastate.edu/GIS/ridge.phtml"},
            {"name": "NOAA GOES GLM-L2-LCFA archive", "url": "https://registry.opendata.aws/noaa-goes/"},
            {"name": "NWS active alerts API", "url": "https://api.weather.gov/alerts/active"},
        ],
    })
}

/// Compact authoring reference returned by `read_design`. docs/designs.md is authoritative.
pub fn reference() -> Value {
    json!({
        "contract": "docs/designs.md",
        "workflow": [
            "read_design: discovery, the active document, the built-in catalog and this reference",
            "start from the closest built-in (read its document with read_design's catalog ids) or the active document, and change only what the person asked for",
            "preview_design with the full document: fix every entry in summary.warnings, then re-preview",
            "apply_design with the plan_id: the person confirms on the native Review panel; never claim success before the completed result",
            "undo_design / clear_design review a return to the earlier design or the classic Home"
        ],
        "guidelines": [
            "Every design needs surfaces.home with a background.source naming a declared gradient or solid (the shader fallback), one focusable widget (dock, applist or system) and focus.initial naming one",
            "Text over a shader, photo or video needs a scrim, a text widget with style.background, or a calm area: 3D scenes park their subject on the right, leaving the left for text",
            "Keep 96 units of margin; text at least 18 units; one display and one text face",
            "Motion: one entrance type for the whole design (stagger 60-180 ms), one focus type, at most one ambient plus one overlay; a shader already supplies motion, so use ambient none with it",
            "Shaders cost the TV's GPU: one shader per design; the 3D scenes are tuned to 60 fps on a mid-range TV, so do not stack ambient effects over them",
            "Weather, sun, moon and forecast follow the TV's location; do not hard-code a city",
            "Add a screensaver surface; keep it to a clock and at most one caption"
        ],
        "canvas": {"width": 1920, "height": 1080, "units": "rect {x,y,w,h}, z, visible; all lengths in canvas units"},
        "limits": {"max_json_bytes": Value::Null, "document_bytes": "no fixed total cap; per-asset limits and the MCP message envelope still apply", "schema_version": 1, "required": ["schemaVersion", "surfaces.home"]},
        "surfaces": ["home", "screensaver"],
        "widget_types": WIDGETS,
        "widgets": widget_specs(),
        "canvas": canvas_reference(),
        "focusable_widgets": FOCUSABLE,
        "fonts": FONTS,
        "font_fields": ["family", "weight", "size", "tracking", "lineHeight", "italic", "case", "axes"],
        "colors": "theme.colors tokens or literal #RRGGBBAA (alpha last)",
        "style_keys": ["font", "font2", "color", "muted", "accent", "background", "border", "borderWidth", "radius", "padding", "align", "valign", "size", "opacity", "shadow", "case"],
        "motion": {
            "entrance": ENTRANCES,
            "focus": FOCUS_MOTIONS,
            "focus_props": {"type": "one of focus", "color": "ring/glow colour token or literal (default accent)", "scale": "1-1.4, default 1.08", "durationMs": "0-2000, default 200", "glowSize": "glow and console: bloom reach as a multiple of the tile-scaled default, 0-3, default 1 (2 doubles it, 0 none)", "glowStrength": "glow and console: bloom opacity at full focus, 0-1, default 0.62 for glow and 0 (no halo) for console",
                "console": "type console = PS5/Xbox-style selection: a crisp anti-aliased border hugging the tile's real shape (slanted shard cards included), a subtle lift and scale, a tight drop shadow instead of a halo, and an optional slow light sweep across the tile",
                "lift": "console: canvas units the tile rises, 0-40, default 6", "borderWidth": "console: 0.5-16, default 3", "borderGap": "console: clear gap between tile and border, 0-24, default 0", "borderRadius": "console: border corner rounding, 0-60, default 0 (the tile's own corners)", "borderColor": "console: token or literal, default the focus color",
                "shadowSize": "console: shadow blur in canvas units, 0-80, default 18 (0 none)", "shadowOpacity": "console: 0-1, default 0.5", "sheen": "console: bool, default true: a soft feathered light band sweeps across the focused tile (vsync, GPU)", "sheenRepeat": "console: once (default; one sweep each time a tile gains focus) | loop (repeats every sheenPeriodMs)", "sheenDurationMs": "console: one sweep's travel time in real time (not scaled by the TV animator scale), 120-5000, default 550", "sheenDelayMs": "console: wait after focus before the sweep, 0-2000, default 0", "sheenEasing": "console: linear | ease-in | ease-out (default) | ease-in-out | cubic-out | expo-out", "sheenWidth": "console: band width as a fraction of the tile width, 0.1-1.5, default 0.5", "sheenSoftness": "console: edge feather, 0 hard edge to 1 all falloff, default 0.85", "sheenAngle": "console: band tilt in degrees, -60..60, default 20", "sheenPeriodMs": "console: loop only: time between sweep starts, 1500-20000, default 4200", "sheenIntensity": "console: peak white of the sweep, 0-1, default 0.16"},
            "ambient": AMBIENTS,
            "overlay": OVERLAYS,
            "widget_loop": ["none", "spin", "float", "pulse", "marquee"],
            "launch": {"types": LAUNCHES, "props": ["type", "durationMs", "mark", "color"], "durationMs": "200-900", "shatter": "the focused tile breaks into ~90 triangles that burst toward the viewer and tumble to show dark backs while a slanted ink panel with a color leading edge sweeps across; 750-900 ms reads best"}
        },
        "source_types": ["nasa", "wikimedia", "urls", "feed", "image", "solid", "gradient", "sky"],
        "owner_visual_mode":{"default":"off","setting":"Settings → Connection → Visual edits → Review owner setting → Allow visual edits for this TV","enable_via_mcp":false,"scope_version":1,"scope":"Existing design v1 layout, palette, type, motion, pure decoration, and fixed-source NASA lunar artwork, including nasa_hourly on launcher 22+. Physical TV owner, exact document revision/TTL and saved Undo rechecked. New data/accounts/network/external assets/actions, unknown widget capabilities, destructive changes, services, installs and security require native review.","apply":"preview_edit_design/preview_design returns visual_edit_mode eligibility and owner state; apply_design applies eligible edits only under the native owner grant and returns screenshot/diagnostic access. Existing pending reviews are never retroactively confirmed.","off_or_ineligible":"Pending native review opens Motif and the global Open review banner."},
        "native_home_status":{"settings_min_launcher_version":18,"tool":"read_setup","result":"home_identity","fields":{"home_role_holders":"Saved Android HOME role packages; home_role_state marks unavailable reads","saved_preferred_home":"state known|none|unavailable, component only when verified from selected user-0 MAIN/HOME preference","resolved_home":"Actual Android MAIN/HOME intent resolver, may differ on Sony","home_button_routing":"Configured routing basis only; service_connection not_observed is not proof of runtime connection"},"reporting":"Report selection, resolver and Home-button routing separately. Native Settings 18+ reads its own HOME role with live service connection; saved preferred activity is read by desktop diagnostics only. No role or security changes."},
        "lunar_artwork":{"min_launcher_version":20,"moon_prop":"artwork: flat | nasa_nearside", "image_widget_src":"artwork:lunar-nearside", "canvas":"image operation and oval group clipping; sources[] ids are supported, maximum six per canvas","hourly_model":{"prop":"nasa_hourly","min_launcher_version":22,"source":"NASA SVS Dial-A-Moon","refresh":"hourly UTC; bundled phase-rendered fallback when unavailable","network":"fixed validated NASA HTTPS source; direct apply under existing owner-enabled visual mode on launcher 22+","diagnostics":"read_shader_diagnostics"},"source":"NASA Scientific Visualization Studio / LRO WAC and LOLA; bundled with the launcher, no network","behavior":"The existing phase and hemisphere clip the near-side image. A static full-Moon image cannot reproduce changing terrain shadows or libration."},
        "radar": radar_reference(),
        "card_decoration": crate::card_decor::reference(),
        "ocean":{"min_launcher_version":23,"scene":"ocean","profile":"one live 640x360 GLES pass; adaptive governor may lower it. Reduced TV profile inspired by Ultra-Water (MIT), not upstream FFT. Do not promise desktop fps on the TV; verify with read_shader_diagnostics.","params":{"0":"wind speed m/s, default 9","1":"chop 0-1, default 0.55","2":"sun azimuth radians, default -0.36","3":"sun elevation degrees, default 4.3","4":"foam 0-1, default 0.5","5":"haze 0-1, default 0.55","6":"exposure, default 1.0","7":"glitter 0-1, default 0.6"},"colors":"deep water, sunset horizon, shallow scatter, upper sky, sun","preset":"schema/shader-presets/ocean-sunset.json"},
        "native_navigation":{"min_launcher_version":16,"home_back":"At the actual Home root, Back requests Android's current screensaver. Details, dialogs and other activities retain normal Back. This is native launcher behavior, not a template widget prop."},
        "native_feed_freshness":{"min_launcher_version":17,"sharing":"Exact source URL, one active poll per URL, newest last-good snapshot shared between surfaces. Cached/offline data retains checkedAt and is marked stale/unavailable; resume revalidates when due.","canvas":"dataMeta.<id>.state, checkedAt, attemptedAt, error; times are epoch milliseconds. Native local_ai_usage keeps its own allowance observation/expiry contract.","sun_gradient":"progressStart and progressEnd are optional colour-token/literal props on sun (17+). Only the progress line changes; solar calculations, labels, marker and unfilled track stay as authored."},
        "image_src": "a sources[] id, an https URL, brand:mark, or artwork:lunar-nearside (bundled LRO-derived NASA artwork; launcher 20+)",
        "shader": {
            "object": "shader",
            "names": SHADERS,
            "modes": "blob = animated base layer only; glitch = the same blob base with the ported shaders.com Glitch filter over it; silk = Remotif's folded-satin sculpture on the right two thirds; never glitches; a launcher without silk shows the declared background",
            "props": ["name", "speed", "softness", "deformation", "intensity", "reducedMotion", "colors", "background", "motes", "seasonal"],
            "custom": {
                "use": "name custom + shader.source: your own real-time fragment shader, written against the uniforms below. No built-in scene limits what you can draw: raymarching, fluids, fractals, particles, post effects, anything GLSL ES 1.00 can express. Compile errors come back through read_shader_diagnostics with your own line numbers; fall back to the declared gradient.",
                "source": "GLSL fragment body, at most 32768 chars: write void main() and set FRAGCOLOR. The preamble supplies precision, VIN vec2 vUV (0..1, y up) and the uniforms; do not declare them again.",
                "uniforms": ["uTime (seconds x speed)", "uLoop (shader.loopSeconds)", "uIntro (0..1 over 1.2 s)", "uAspect (16/9)", "uFocus (vec2 about -0.45..0.45, steers with the d-pad)", "uSoftness", "uDeformation", "uIntensity (0..1 each)", "uColA1 uColA2 uColB1 uColB2 uHighlight (shader.colors)", "uBgTop uBgBottom (shader.background)", "uP0..uP7 (shader.params, any floats)", "videoAt(vec2 uv), uVideoSize when shader.video is set"],
                "fields": {"params": "up to 8 floats", "loopSeconds": "1-120, default 12; make motion periodic in uLoop so the same source bakes to a seamless video", "size": "[width, height], 160-1920 x 90-1080, default 800x450; keep 16:9, the layer is stretched to the screen", "adaptive": "default true: the launcher lowers the render size by a fifth (up to four times) when frames run slower than about 48 fps, so a heavy shader gets softer instead of stuttering; set false to forbid it"},
                "rules": "GLSL ES 1.00 compatible (constant loop bounds, no bitwise operators, no dynamic uniform array indexing); keep a declared gradient background as the fallback; develop at low size on the TV, then bake heavy looks with tools/render-kit/bake-shader.mjs",
            },
            "video": {
                "use": "name video + shader.video: a staged looping video drawn cover-fit at 1080p by the TV's hardware decoder, always smooth because nothing is computed per frame. Use it for anything that does not depend on live inputs: render at any quality offline (tools/render-kit: bake-shader.mjs for GLSL, fframes or HyperFrames for authored motion, ffmpeg, Blender), stage with stage_media, reference by id.",
                "fields": {"video": "media id (the staged file name without .mp4)", "deformation": "focus parallax zoom and pan 0..1", "intensity": "exposure, 0.9 leaves the picture unchanged", "params": "uP0 vignette 0..1, uP1 saturation change -1..1, uP2 tint toward colors[4] 0..1"},
                "profile": "H.264 High level 4.1, yuv420p, silent, 1920x1080, 30 or 60 fps, keyframe every two seconds, seamless loop; list_media states it and tools/render-kit produces it",
                "combine": "A custom shader with shader.video also gets videoAt(uv): colour-grade, distort, composite or react to focus over pre-rendered footage",
            },
            "choosing": "Pre-rendered video for fixed atmosphere (nebulae, abstract motion, cinematic loops, anything rendered with unlimited steps, resolution or time); real-time custom shaders for scenes that react to focus, the clock, weather or other live state; combine both with video + a custom grade. Verify either with apply_design, then read_shader_diagnostics and capture_screen.",
            "scenes_3d": "ray-marched and fullscreen scenes that never glitch and use the five colors as: wormhole = hexagonal tunnel flight (seam light, lit panel, core glow, deepest shadow, gate/packet); outrun = wireframe highway at sunset (grid, land, sun/haze, dark, sun top); liquid = chrome metaballs on the right (left rim, studio fill, right rim, deepest studio, soft-box white); orrery = brass armillary sphere on the right (bright brass, dark brass, core/bead glow, deep studio, bead white-hot); planet = a world on the right with clouds, night-side cities and a moon (land, ocean, atmosphere, night, cloud/city light); ocean = live open-ocean sunset (deep water, sunset horizon, shallow scatter, upper sky, sun). softness/deformation/intensity retune each (docs/designs.md). D-pad focus steers the camera",
            "atmos": "live sky from the design location: real weather (clouds, rain, snow, hail, fog, storms with lightning, wind), real sun position and moon phase, seasonal leaves/petals/fireflies/glints (seasonal:false keeps a neutral year), droplets and frost on the glass; colors are day zenith, day horizon, night zenith, night horizon, light; motes 0-1. Preview overrides: Settings.Global remotif_shader_weather (clear|partly|cloudy|fog|drizzle|rain|snow|storm|hail|windy|hurricane) and remotif_shader_daylight (day|dusk|night); never set by designs",
            "ranges": {"speed": "0-2", "softness": "0-1", "deformation": "0-1", "intensity": "0-1"},
            "colors": "5 entries: blob A inner/outer, blob B inner/outer, highlight (silk: lit body, shadowed body, ember glow, deepest fold, sheen); background takes 2 (top/bottom)",
            "glitch": {
                "object": "shader.glitch",
                "props": ["enabled", "intensity", "intervalMs", "burstMs", "rgbShift", "blockDensity", "mirror", "colorBars", "scanlines"],
                "defaults": {"intensity": 0.35, "intervalMs": 9000, "burstMs": 180, "rgbShift": 6, "blockDensity": 10, "mirror": 0.3, "colorBars": 0.2, "scanlines": 0.2},
                "clamps": {"intensity": "0-1", "intervalMs": "3000-120000", "burstMs": "80-800", "rgbShift": "0-20", "blockDensity": "2-50", "mirror": "0-1", "colorBars": "0-1", "scanlines": "0-1"},
                "behaviour": "one short burst every intervalMs with a decaying envelope; reducedMotion or remotif_shader_motion=reduce disables bursts entirely"
            },
            "renderer": "Android launcher only, native GLES (no WebView); other renderers show the declared background",
            "rule": "Shaders must be native GLES with a declared gradient or image fallback in surfaces.*.background. Do not promise a shader in a desktop preview."
        },
        "background_keys": ["source", "fit", "scrim", "scrimColor", "gradient", "tint", "duotone", "grayscale", "blur", "vignette"],
        "tile_styles": ["banner", "icon", "circle", "text", "index", "row", "swatch", "poster", "shard"],
        "shard": "tileStyle shard: a slanted game-menu card standing on a mirror floor (the lower fifth of the tile is its reflection): banner art dissolving into a body colour (palette, cycled, else the app colour), the name in font (two lines, shrinks to fit), tileCaption under it in font2/muted ({n} = two-digit index), the app icon (in a keyline box only with iconFrame true; default unframed) and an accent triangle with the index. Glow and outline focus follow the slant; pair it with launch shatter",
        "carousel": "applist orientation horizontal: one row of every app, columns tiles visible (default 4), gliding sideways and keeping focus in the second slot; cards leave at the widget's left and right edges with a fade",
        "transform": "widget member transform {rotateX, rotateY (degrees, -80..80), rotate, pivotX, pivotY (fractions of the rect), perspective (canvas units, default 1600)}: poses the whole widget in 3-D perspective, e.g. a carousel receding to the right with rotateY -14; focus rings and launch stingers follow the pose",
        "detail": detail_reference(),
        "sounds": sounds_reference(),
        "dock": "dock.apps [] keeps this TV's dock; explicit package ids must be installed or are skipped",
        "focus": {"initial": "id of the focusable widget focused on resume (default first dock)", "rest": "true: Home opens (boot, Home button, back from an app) with nothing highlighted; the first D-pad key or OK only focuses (the tile left last, else initial)", "overrides": "[{from, dir up|down|left|right, to}] widget-to-widget moves that beat the geometric search"},
        "key_props": {
            "applist.spacing": "canvas units of visible gap between neighbouring tiles, edge to edge (with shard tiles, between the slanted edges: the cards nest). The one setting for tiles closer or farther apart; card width is unchanged. preview_edit_design scales it relatively: {widget, field: \"spacing\", multiply: 2} doubles, 0.5 halves, add: -6 moves 6 units closer",
            "applist.pinned": "package ids that lead the list in their listed order; the rest follow alphabetically",
            "applist.endPadding": "horizontal carousel: canvas units kept after the last tile when the end is reached, so the last card is fully in view",
            "applist.iconFrame": "shard: draw the keyline box around the app icon at the card foot (default false, unframed)",
            "greeting.name": "added after the greeting (\"Good morning, Thomas\"); the TV widget option name overrides it when set",
            "headlines.source": "hackernews (list top|best|new|ask|show) or rss (url, e.g. Google News public RSS https://news.google.com/rss?hl=en-US&gl=US&ceid=US:en or /rss/headlines/section/topic/TECHNOLOGY); label is the ticker's tag, labelSlant its tilt; the TV widget option news overrides it when set"
        },
        "tv_widget_options": "Per-TV overrides applied on top of any design (temperature units, 12/24-hour clock, news source, local news place, greeting name, GitHub user and refresh). Read them with read_widget_options and change them with preview_widget_options + apply_widget_options; a design value only shows while the matching option is unset",
        "edit_design": "preview_edit_design changes fields of the active document in place (set, multiply or add by widget id or JSON pointer) and returns the same plan as preview_design, so relative changes need no full document. Append a widget with path /surfaces/home/widgets/- or /surfaces/screensaver/widgets/-. Large before/after report values are typed count/byte summaries; the actual edit and native plan remain exact",
        "data": "HTTPS public sources only; no API keys, accounts or credentials. Native canvas {source:local_ai_usage} reads sanitized shared-broker allowances and provider-reported plan labels delivered over existing ADB by the open desktop; launcher 15+. Discover read_widget_sources and read_widget_data local_ai_usage. No LAN URL, credentials or grants."
    })
}

/// Widget detail windows: what opens, how the window looks and how it arrives. docs/designs.md
/// "Detail windows" is authoritative.
fn detail_reference() -> Value {
    json!({
        "what": "Info widgets are focusable cards: d-pad reaches them (LEFT from a carousel's first tile reaches the nearest card), the design's focus look highlights them, OK opens a themed detail window with a transition, Back plays it in reverse. Every design gets this with defaults; the root detail object and two widget members tune it",
        "root": {
            "enabled": "bool, default true; false: no widget opens a window and info widgets are not focusable",
            "widgets": format!("[widget ids] that open a window; absent = every visible widget of type {}", DETAIL_DEFAULT_TYPES.join(", ")),
            "window": {
                "rect": "{x,y,w,h} canvas units, default {300,150,1320,790}; put it center-right for a card on the left",
                "shape": "rect (default) | slant (a parallelogram: slant = bottom-edge shift as a fraction of the height, -0.5..0.5)",
                "radius": "corner rounding, canvas units, 0-120 (default 0)",
                "background": "panel color token or #RRGGBBAA; default the first of the theme's glass, panel, surface, ground, bg, ink tokens that contrasts with the window text, else a dark (light text) or light (dark text) glass; translucent reads as glass over the blurred Home",
                "opacity": "0.3-1, default 0.94 (multiplies the background alpha)",
                "border": "token, default the accent at 1/3", "borderWidth": "0-12, default 2",
                "accent": "token, default the opened widget's style.accent", "text": "token, default the widget's style.color", "muted": "token, default the widget's style.muted",
                "font": "title font token (default the widget's font2)", "font2": "label font token (default the widget's font2)", "fontNum": "number font token (default the widget's font)",
                "header": "plain (title text) | tag (a filled slanted label in tagColor/tagInk, like card tags) | none",
                "tagColor": "token, default text", "tagInk": "token, default theme ink",
                "accentBar": "bool, default true: an accent rule on the top-left edge",
                "padding": "8-120, default 44", "tiltY": "resting 3-D turn of the window in degrees, -30..30 (a slight slant reads as depth)", "tiltX": "-30..30"
            },
            "transition": {
                "type": DETAIL_TRANSITIONS,
                "types": "shatter = the card flashes, breaks into triangles that keep its texture and burst toward the viewer, its place goes dark, the window arrives from the back; fade = dim and cross-fade; zoom (default) = the window grows out of the card; slide = from a side; flip = turns in about Y; dissolve = the card falls apart in place as the window fades in; none = instant",
                "durationMs": "120-3000 (default 560, shatter 1100); real time, not scaled by the TV animator scale",
                "closeMs": "Back's reverse, default 70% of durationMs",
                "easing": "window easing: linear | ease-in | ease-out | ease-in-out | cubic-out (default) | expo-out (strong ease-out) | back-out",
                "flash": "color token or literal of the strike flash over the card (shatter default accent; null or none for no flash); a white core is added", "flashMs": "0-600, default 110", "flashOpacity": "0-1, default 0.85",
                "shards": "8-160 triangles (default 64): more is finer", "burst": "0-3 travel distance (default 1)", "spin": "0-2 tumble (default 1)", "shardGrowth": "0-4 how much shards grow as they come toward the viewer (default 1.7)",
                "camera": "{dolly: 0-0.5 (Home scales in toward the card, e.g. 0.12), tilt: -30..30 degrees about Y}; the Home pivots on the card; skipped under a shader background",
                "dim": "0-1 darkening of the Home (default 0.5, shatter 0.62)", "blur": "0-48 canvas units of Home blur (default 10, shatter 14; 0 none)",
                "from": "back | card | left | right | top | bottom: where the window comes from (zoom card, shatter back, slide right)",
                "windowAt": "0-0.9: fraction of the timeline when the window starts (shatter 0.32)", "startScale": "0.05-1.2 window scale at its start (back 0.35)", "startTilt": "-90..90 extra Y rotation at its start (flip 75)",
                "enabled": "bool, false = type none"
            }
        },
        "widget_members": {
            "detail": format!("{{kind: weather (Conditions: now, feels-like, details, 24-hour strip, 7-day; Open-Meteo, one request cached 10 min, follows °F/°C) | moon (NASA SVS Dial-A-Moon: hourly image, illumination, Earth distance, lunar age, angular diameter, libration/orientation and frame provenance; sections: subset/order of {}) | calendar (Today: date, navigable month, selected-day agenda and upcoming events from the desktop's read-only Google Calendar connection; sections: subset/order of {}; an existing canvas card can opt in with kind calendar, open true, launcher 25+) | generic (the widget itself enlarged), title, sections: subset/order of {} for weather, open: false to opt out, true to opt in a type outside the defaults}}", DETAIL_MOON_SECTIONS.join(", "), DETAIL_CALENDAR_SECTIONS.join(", "), DETAIL_SECTIONS.join(", ")),
            "card": "{outline: [[x,y],...] 3-16 points in canvas units relative to the widget's rect}: the card's real shape when the design paints it elsewhere (a slanted panel drawn by a canvas behind the widget); focus: the same 3-16 points for the interactive card when one widget paints several (e.g. Today above Conditions), which wins over outline. Focus ring, sheen, shatter and the dark hole follow the authored shape. A card.outline is painted elsewhere, so focus does not apply its scale to that ring (it stays on the painted card); card.focus grows with the widget's own drawing. Default: outline, else the widget's rect"
        },
        "edit": "preview_edit_design paths, e.g. {path:\"/detail/transition/type\", set:\"shatter\"}, {path:\"/detail/transition/camera/dolly\", set:0.12}, {widget:\"wx\", field:\"card.outline\", set:[[...]]}, {widget:\"wx\", field:\"detail.sections\", set:[\"now\",\"hourly\"]}",
        "performance": "GPU only: the Home and card are copied (Home blurred once) while the card is focused, so OK starts the transition on the next frame (~25-40 ms), shards transform a single captured texture, nothing is rebuilt per frame; the window settles to a static layer"
    })
}

fn sounds_reference() -> Value {
    json!({
        "what": "Per-design UI sounds, synthesized on the TV from recipes (no audio files), preloaded into one SoundPool on the sonification stream so they follow the TV's volume and mute. A design without a sounds object is silent unless this TV's widget option sounds is on, which plays the default set",
        "root": {
            "enabled": "bool, default true when the object exists",
            "volume": "0-1, default 0.6 (the TV option soundVolume replaces it)",
            "set": "default (built-ins) | none (unbound silent) | inherit (preserve implicit no-sounds policy: unbound silent in design mode, defaults with TV UI sounds On)",
            "widgets": "{widget_id: {event: preset | recipe | none | null}} overrides global events; remove an entry to inherit. Requires launcher 19+. Explicit widget open suppresses the implicit global select on card open unless widget select is also explicit",
            "events": format!("{{event: preset name | recipe object | \"none\"}} for {}; unset events use the set's sound", SOUND_EVENTS.join(", "))
        },
        "events": {"focus": "the d-pad moves focus (held keys tick at most every 45 ms)", "select": "OK on anything", "launch": "an app launches (after select)", "open": "a detail window's transition starts", "close": "Back closes a detail window", "toggle": "a value changes in the Remotif panel's options"},
        "default_set": {"focus": "tick", "select": "click", "launch": "whoosh", "open": "shatter", "close": "whooshdown", "toggle": "blip"},
        "presets": SOUND_PRESETS,
        "recipe": {
            "file": "a staged sound (stage_media: .wav, .ogg or .mp3, at most 512 KiB and 3 s) played instead of synthesis, e.g. \"chime-1.wav\"; gain scales it; when the file is not on the TV the recipe's other fields (or the set's sound for that event) play instead",
            "preset": "start from a preset and override fields",
            "wave": SOUND_WAVES, "glass": "struck-glass grains of inharmonic partials at random pitches",
            "pitch": "Hz 30-12000 (start)", "pitchEnd": "Hz at the end (sweep)", "ms": "4-1500 length", "attackMs": "fade-in, then an exponential decay to -60 dB at ms",
            "gain": "0-1", "bright": "noise brightness 0-1 (low-pass)", "brightEnd": "brightness at the end (a whoosh sweeps it)",
            "grains": "glass: 1-40 pings", "echo": "0-0.8 two short reflections (glassy room)", "layers": "up to 6 more recipes mixed in"
        },
        "authoring": "generate_sound {engine:remotif,recipe:{...}} returns a recipe; optional engine:earshot with sound:thunder|focus|select|open|category/member renders a local WAV. No models or downloads. Stage generated files, request native-reviewed preview_sound, then preview_sound_assignment + apply_design; exact Undo restores bindings. Native Designer imports only user-selected files, never agent-supplied paths.",
        "widget_min_launcher_version": crate::sounds::MIN_SCOPED_VERSION,
        "edit": "preview_edit_design {path:\"/sounds/events/focus\", set:{preset:\"softtick\", gain:0.15}}; hear one with preview_sound {sound:{...}} or preview_sound {event:\"open\"} before applying",
        "sources": "the default set and every preset are synthesized by Remotif's own code (UiSounds.java); staged files are whatever the author supplies (record their license in the design's meta)"
    })
}

/// The `canvas` widget language, for agents: a widget type defined entirely in the document.
fn canvas_reference() -> Value {
    json!({
        "use": "type canvas defines a NEW widget in JSON: shapes, arcs, paths, gradients, glow, text, loops and conditions driven by expressions over the clock, the widget's own animation time and live JSON from public HTTPS APIs. Use it for any widget the built-in types do not cover: gauges, charts, sparklines, radars, trackers, countdowns, custom clocks, scoreboards, status panels. Core drawing works on supported launchers; image ops and oval clipping require launcher versionCode 20+.",
        "props": {"fps": "0..60 redraws per second (default 30; 0 redraws once a second, for clock-like widgets)",
                  "vars": "{name: number | string | =expression}: constants and derived values, evaluated in order every frame, readable by later vars and ops",
                  "data": "{id: {url, every, path?} | {value} | {source:local_ai_usage}}: up to 6 sources. Native local_ai_usage requires launcher versionCode 15+, reads only sanitized local broker allowances delivered by the open selected-TV desktop over existing ADB, and has no URL or credentials; read_widget_data local_ai_usage supplies a working widget. url is https on a public host (private, loopback and link-local hosts are refused, redirects are re-checked), every is 5..86400 seconds (default 300), path picks inside the response like 'hourly.temperature_2m' or 'items[0]'; value is inline JSON. The parsed JSON is data.<id>; the last good copy is kept when a fetch fails",
                  "draw": "array of ops, executed in order every frame"},
        "coordinates": "canvas units (the 1920x1080 space) relative to the widget's top-left; w and h are the widget's size, so draw relative to them to survive resizing",
        "values": "numeric fields take a number or an expression string; colour and text fields (fill, stroke, text, font, align, ...) take a literal (a theme colour token, #RRGGBB[AA], plain text) unless the string starts with '=', which makes the rest an expression; '=' is also accepted on numeric fields",
        "ops": {
            "rect": "x y w h [r] fill stroke sw alpha blur",
            "oval": "x y w h fill stroke sw alpha blur",
            "circle": "cx cy r fill stroke sw alpha blur",
            "arc": "cx cy r from to (degrees, 0 = right, clockwise) [cap butt|round|square] fill (pie) stroke sw alpha blur",
            "line": "x1 y1 x2 y2 stroke sw [cap] alpha blur",
            "path": "do:[M x y | L x y | Q x1 y1 x y | C x1 y1 x2 y2 x y | Z, repeat, if, let] fill stroke sw alpha blur",
            "text": "text x y [size font align start|center|end baseline alphabetic|middle|top|bottom maxw (shrinks to fit)] fill alpha blur",
            "image": "launcher 20+: src is artwork:lunar-nearside or a declared image sources[] id; x y w h, optional fit cover|contain|stretch and alpha. Up to 6 image sources per canvas; no inline URLs or arbitrary files. Existing source permissions and network rules apply.",
            "group": "do [tx ty rot sx sy px py (pivot) alpha clip:[x,y,w,h] clipKind:rect|oval]; oval clipping needs launcher 20+",
            "repeat": "n [as i] do: runs do n times (max 4000) with the counter as a variable",
            "if": "when do [else]",
            "let": "name value: binds a variable for the ops after it in the same list",
        },
        "paints": "fill and stroke take a colour or a gradient: {linear:[x1,y1,x2,y2], stops:[[0,color],[1,color]]} or {radial:[cx,cy,r], stops:[...]}; blur is a glow radius in canvas units",
        "variables": crate::canvas::GLOBALS,
        "variables_note": "clockFormat is the existing TV clock override or this surface's visible design clock format, 12h|24h (launcher 16+), live on each frame; w h (size), t (seconds since the widget started), dt, frame, now (epoch seconds), hour minute second, ms (the second with its fraction, 0..60; fract(ms) is the sub-second part), day month year weekday (1 = Monday) doy, dayProgress yearProgress (0..1), pi tau, data (each source is data.<id>), plus your vars and loop variables. Unknown names are reported by preview_design",
        "operators": "+ - * / % == != < <= > >= && || ! ?: ; + joins text when either side is text; member access data.a.b, indexing data.rows[2], .length on text and arrays",
        "functions": crate::canvas::function_reference(),
        "limits": "600 ops per widget, nested 8 deep, 20000 ops executed per frame, 2000 characters per expression; expressions have no loops, assignment or I/O",
        "artwork_example": {"op":"group","clip":[0,0,100,100],"clipKind":"oval","do":[{"op":"image","src":"artwork:lunar-nearside","x":0,"y":0,"w":100,"h":100,"fit":"cover"}]},
        "pattern_example": {"op":"repeat","n":4,"as":"i","do":[{"op":"image","src":"artwork:lunar-nearside","x":"=i*48","y":0,"w":40,"h":40,"fit":"contain"}]},
        "feedback": "preview_design lists every error with its path (draw[3].rect.w: unknown function ...) before anything is applied; after applying, read_shader_diagnostics returns widgets.<id> with errors and each data source's last fetch result; capture_screen shows the result",
        "example": {"id": "temp", "type": "canvas", "rect": {"x": 0, "y": 0, "w": 420, "h": 160}, "z": 10,
                    "props": {"fps": 30,
                              "data": {"wx": {"url": "https://api.open-meteo.com/v1/forecast?latitude=40.7&longitude=-74&hourly=temperature_2m&forecast_days=1", "every": 900, "path": "hourly.temperature_2m"}},
                              "vars": {"lo": "=minOf(data.wx)", "hi": "=maxOf(data.wx)"},
                              "draw": [{"op": "text", "text": "='NOW '+fmt(at(data.wx,0),0)+'°'", "x": 0, "y": 28, "size": 28, "fill": "text"},
                                       {"op": "path", "stroke": "accent", "sw": 3, "blur": 4, "do": [
                                           {"op": "repeat", "n": "=len(data.wx)", "as": "i", "do": [
                                               {"op": "if", "when": "i==0", "do": [{"op": "M", "x": 0, "y": "=h-map(data.wx[0],lo,hi,8,h-50)"}],
                                                "else": [{"op": "L", "x": "=i*w/(len(data.wx)-1)", "y": "=h-map(data.wx[i],lo,hi,8,h-50)"}]}]}]}]}}
    })
}

macro_rules! specs {
    ($($t:literal),* $(,)?) => {
        [$(($t, include_str!(concat!("../../../../schema/widgets/", $t, ".json")))),*]
    };
}

const WIDGET_SPECS: [(&str, &str); 27] = specs!(
    "clock", "date", "greeting", "text", "image", "caption", "dock", "applist", "system", "weather",
    "forecast", "quote", "divider", "worldclock", "moon", "sun", "onthisday", "headlines", "quakes",
    "iss", "calendar", "progress", "shape", "canvas", "radar", "hardware", "spectrum",
);

/// The raw `schema/widgets` spec files by widget type.
pub fn widget_specs_raw() -> &'static [(&'static str, &'static str)] {
    &WIDGET_SPECS
}

/// Every drawable widget's minimum size, focusability and typed properties, from the same
/// `schema/widgets` specs the desktop and launcher load, so an agent never guesses a prop name.
/// Each prop reads `kind[values]=default`.
pub fn widget_specs() -> Value {
    let mut out = serde_json::Map::new();
    for (name, text) in WIDGET_SPECS {
        let Ok(spec) = serde_json::from_str::<Value>(text) else { continue };
        let props = spec["properties"]
            .as_array()
            .map(|props| {
                props
                    .iter()
                    .filter_map(|p| {
                        let kind = p["kind"].as_str()?;
                        let values = p["values"]
                            .as_array()
                            .map(|v| {
                                let v: Vec<_> = v.iter().filter_map(Value::as_str).collect();
                                format!("[{}]", v.join("|"))
                            })
                            .unwrap_or_default();
                        Some((p["name"].as_str()?.to_owned(), json!(format!("{kind}{values}={}", p["default"]))))
                    })
                    .collect::<serde_json::Map<_, _>>()
            })
            .unwrap_or_default();
        let ranges = spec["properties"]
            .as_array()
            .map(|props| {
                props.iter().filter_map(|p| {
                    let name = p["name"].as_str()?;
                    let min = p["min"].as_f64()?;
                    let max = p["max"].as_f64()?;
                    Some((name.to_owned(), json!([min, max])))
                }).collect::<serde_json::Map<_, _>>()
            })
            .unwrap_or_default();
        out.insert(
            name.to_owned(),
            json!({
                "min": [spec["minSize"]["w"], spec["minSize"]["h"]],
                "focusable": spec["focusable"],
                "props": props,
                "ranges": ranges,
            }),
        );
    }
    Value::Object(out)
}

/// Native bundled lunar artwork, available from launcher version 20.
pub const LUNAR_ARTWORK_VERSION: u64 = 20;
pub fn uses_lunar_artwork(document: &Value) -> bool {
    fn canvas_artwork(value: &Value) -> bool {
        match value {
            Value::Object(m) => m.get("op").and_then(Value::as_str) == Some("image") || m.get("clipKind").and_then(Value::as_str) == Some("oval") || m.values().any(canvas_artwork),
            Value::Array(a) => a.iter().any(canvas_artwork),
            _ => false,
        }
    }
    ["home", "screensaver"].iter().any(|surface| document["surfaces"][surface]["widgets"].as_array().into_iter().flatten().any(|w|
        (w["type"] == "moon" && w["props"]["artwork"] == "nasa_nearside") ||
        (w["type"] == "image" && w["props"]["src"] == "artwork:lunar-nearside") ||
        (w["type"] == "canvas" && canvas_artwork(&w["props"]["draw"]))))
}
pub const RADAR_VERSION: u64 = 23;
/// Radar products the launcher reads from `props.mode` (`RadarWidget`).
pub const RADAR_MODES: [&str; 2] = ["reflectivity", "velocity"];
/// Reflectivity overlays the launcher reads from `props.overlays`, in draw order.
pub const RADAR_OVERLAYS: [&str; 3] = ["cells", "lightning", "alerts"];
/// Default reflectivity overlays.
pub const RADAR_DEFAULT_OVERLAYS: [&str; 2] = ["cells", "lightning"];
/// MapLibre basemap styles the launcher reads from `props.basemap`.
pub const RADAR_BASEMAPS: [&str; 2] = ["dark", "positron"];
pub const RADAR_DEFAULT_BASEMAP: &str = "dark";
/// Detail playback seconds per observed frame (`props.timelineSeconds`).
pub const RADAR_TIMELINE_MIN_SECONDS: u64 = 1;
pub const RADAR_TIMELINE_MAX_SECONDS: u64 = 3;
pub const RADAR_DEFAULT_TIMELINE_SECONDS: u64 = 1;
/// A latest radar observation at or older than this is stale (20 minutes).
pub const RADAR_SCAN_STALE_MS: u64 = 20 * 60 * 1000;
/// Approximate GOES GLM optical centroids are kept for this window.
pub const RADAR_GLM_WINDOW_MS: u64 = 5 * 60 * 1000;

/// Freshness of a radar scan from its observation time, not its fetch time: stale when the
/// timestamp is in the future or older than `RADAR_SCAN_STALE_MS` (`RadarData.Snapshot.stale`).
pub fn radar_scan_state(observed_ms: u64, now_ms: u64) -> &'static str {
    if observed_ms > now_ms || now_ms - observed_ms > RADAR_SCAN_STALE_MS {
        "stale"
    } else {
        "fresh"
    }
}

/// App-card glass props shared by dock and app list; the Designer/MCP discover the same ranges.
pub fn validate_card_glass(document: &Value) -> Result<(), String> {
    for surface in ["home", "screensaver"] {
        for w in document["surfaces"][surface]["widgets"].as_array().into_iter().flatten() {
            if w["type"] != "dock" && w["type"] != "applist" { continue; }
            let id = w["id"].as_str().unwrap_or("apps");
            if let Some(value) = w["props"].get("bodyOpacity") && !value.is_null() {
                let Some(n) = value.as_f64() else {
                    return Err(format!("{surface}/{id} props.bodyOpacity: use a number from 0.2 to 1. Nothing was changed."));
                };
                if !(0.2..=1.0).contains(&n) {
                    return Err(format!("{surface}/{id} props.bodyOpacity: {n} is out of range; use 0.2 to 1. Nothing was changed."));
                }
            }
            if let Some(value) = w["props"].get("backdropBlur") && !value.is_null() {
                let Some(n) = value.as_f64() else {
                    return Err(format!("{surface}/{id} props.backdropBlur: use a number from 0 to 32. Nothing was changed."));
                };
                if !(0.0..=32.0).contains(&n) {
                    return Err(format!("{surface}/{id} props.backdropBlur: {n} is out of range; use 0 to 32 px. Nothing was changed."));
                }
            }
        }
    }
    Ok(())
}

/// Audio spectrum props the launcher reads. The widget is opt-in, and consent is a device
/// permission, never a design field.
pub const SPECTRUM_STYLES: [&str; 3] = ["bars", "mirror", "radial"];
pub fn validate_spectrum(document: &Value) -> Result<(), String> {
    for surface in ["home", "screensaver"] {
        for w in document["surfaces"][surface]["widgets"].as_array().into_iter().flatten() {
            let id = w["id"].as_str().unwrap_or("spectrum");
            if w["type"] == "spectrum" {
                for key in ["enabled", "showState", "animate"] {
                    if let Some(value) = w["props"].get(key)
                        && !value.is_null() && !value.is_boolean()
                    {
                        return Err(format!("{surface}/{id} props.{key}: use true or false. Nothing was changed."));
                    }
                }
                if let Some(value) = w["props"].get("bands") {
                    if value.is_null() { } else if let Some(n) = value.as_u64() {
                        if !(4..=32).contains(&n) {
                            return Err(format!("{surface}/{id} props.bands: use a whole number from 4 to 32. Nothing was changed."));
                        }
                    } else {
                        return Err(format!("{surface}/{id} props.bands: use a whole number from 4 to 32. Nothing was changed."));
                    }
                }
                for (key, min, max) in [("sensitivity", 0.25, 4.0), ("smoothing", 0.0, 0.95), ("glow", 0.0, 1.0)] {
                    if let Some(value) = w["props"].get(key) {
                        if value.is_null() { continue; }
                        let Some(n) = value.as_f64() else {
                            return Err(format!("{surface}/{id} props.{key}: use a number from {min} to {max}. Nothing was changed."));
                        };
                        if !(min..=max).contains(&n) {
                            return Err(format!("{surface}/{id} props.{key}: {n} is out of range; use {min} to {max}. Nothing was changed."));
                        }
                    }
                }
                if let Some(value) = w["props"].get("style") {
                    if !value.is_null() {
                        let Some(look) = value.as_str() else {
                            return Err(format!("{surface}/{id} props.style: use bars, mirror or radial. Nothing was changed."));
                        };
                        if !SPECTRUM_STYLES.contains(&look) {
                            return Err(format!("{surface}/{id} props.style: \"{look}\" is not a spectrum style. Nothing was changed."));
                        }
                    }
                }
                if let Some(value) = w["props"].get("colors") {
                    if !value.is_null() {
                        let Some(items) = value.as_array() else {
                            return Err(format!("{surface}/{id} props.colors: use a list of colour tokens. Nothing was changed."));
                        };
                        if items.is_empty() || items.len() > 4 {
                            return Err(format!("{surface}/{id} props.colors: use 1 to 4 colours. Nothing was changed."));
                        }
                        for (index, item) in items.iter().enumerate() {
                            if !item.is_string() {
                                return Err(format!("{surface}/{id} props.colors[{index}]: use a colour token or literal. Nothing was changed."));
                            }
                        }
                    }
                }
            }
            if w["type"] == "canvas"
                && let Some(value) = w["props"].get("audio")
                && !value.is_null() && !value.is_boolean()
            {
                return Err(format!("{surface}/{id} props.audio: use true or false. Nothing was changed."));
            }
        }
    }
    Ok(())
}

/// Radar props the launcher actually reads: `mode`, `overlays`, `basemap` and
/// `timelineSeconds`, plus no per-widget location. Reject a document that would look
/// configurable but silently do nothing.
pub fn validate_radar(document: &Value) -> Result<(), String> {
    for surface in ["home", "screensaver"] {
        for w in document["surfaces"][surface]["widgets"].as_array().into_iter().flatten().filter(|w| w["type"] == "radar") {
            let id = w["id"].as_str().unwrap_or("radar");
            if let Some(mode) = w["props"]["mode"].as_str() {
                if !RADAR_MODES.contains(&mode) {
                    return Err(format!("{surface}/{id} props.mode: use reflectivity or velocity. Nothing was changed."));
                }
            } else if !w["props"]["mode"].is_null() {
                return Err(format!("{surface}/{id} props.mode: use reflectivity or velocity (a string). Nothing was changed."));
            }
            for key in ["fullBleed", "showHeader", "showLegend"] {
                if let Some(value) = w["props"].get(key)
                    && !value.is_null()
                    && !value.is_boolean()
                {
                    return Err(format!("{surface}/{id} props.{key}: use true or false. Nothing was changed."));
                }
            }
            if let Some(overlays) = w["props"].get("overlays")
                && !overlays.is_null()
            {
                let Some(items) = overlays.as_array() else {
                    return Err(format!("{surface}/{id} props.overlays: use an array containing cells, lightning or alerts. Nothing was changed."));
                };
                let mut seen = std::collections::HashSet::new();
                for (index, item) in items.iter().enumerate() {
                    let Some(value) = item.as_str() else {
                        return Err(format!("{surface}/{id} props.overlays[{index}]: use cells, lightning or alerts (a string). Nothing was changed."));
                    };
                    if !RADAR_OVERLAYS.contains(&value) {
                        return Err(format!("{surface}/{id} props.overlays[{index}]: \"{value}\" is not an overlay; use cells, lightning or alerts. Nothing was changed."));
                    }
                    if !seen.insert(value) {
                        return Err(format!("{surface}/{id} props.overlays[{index}]: \"{value}\" is listed twice; each overlay may appear once. Nothing was changed."));
                    }
                }
            }
            if let Some(basemap) = w["props"].get("basemap")
                && !basemap.is_null()
            {
                match basemap.as_str() {
                    Some(value) if RADAR_BASEMAPS.contains(&value) => {}
                    Some(value) => {
                        return Err(format!("{surface}/{id} props.basemap: \"{value}\" is not a basemap; use dark or positron. Nothing was changed."));
                    }
                    None => {
                        return Err(format!("{surface}/{id} props.basemap: use dark or positron (a string). Nothing was changed."));
                    }
                }
            }
            if let Some(seconds) = w["props"].get("timelineSeconds")
                && !seconds.is_null()
            {
                let Some(value) = seconds.as_u64() else {
                    return Err(format!("{surface}/{id} props.timelineSeconds: use a whole number from {RADAR_TIMELINE_MIN_SECONDS} to {RADAR_TIMELINE_MAX_SECONDS}. Nothing was changed."));
                };
                if !(RADAR_TIMELINE_MIN_SECONDS..=RADAR_TIMELINE_MAX_SECONDS).contains(&value) {
                    return Err(format!("{surface}/{id} props.timelineSeconds: {value} is out of range; use {RADAR_TIMELINE_MIN_SECONDS}, {RADAR_TIMELINE_MAX_SECONDS} or a whole number between them. Nothing was changed."));
                }
            }
            for key in ["latitude", "longitude", "lat", "lon", "location"] {
                if w["props"].get(key).is_some() {
                    return Err(format!("{surface}/{id} props.{key}: radar follows the TV weather location; remove this prop. Nothing was changed."));
                }
            }
        }
    }
    Ok(())
}

/// Native Today detail on a `calendar` widget.
pub const CALENDAR_DETAIL_VERSION: u64 = 24;
/// Native Today detail on an existing `canvas` card, preserving its drawing.
pub const CALENDAR_CANVAS_DETAIL_VERSION: u64 = 25;
pub fn uses_radar(document: &Value) -> bool {
    ["home", "screensaver"].iter().any(|surface| document["surfaces"][surface]["widgets"].as_array().into_iter().flatten().any(|w| w["type"] == "radar"))
}
pub fn uses_calendar_detail(document: &Value) -> bool {
    ["home", "screensaver"].iter().any(|surface| {
        document["surfaces"][surface]["widgets"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|w| w["detail"]["kind"] == "calendar")
    })
}
pub fn uses_calendar_canvas_detail(document: &Value) -> bool {
    ["home", "screensaver"].iter().any(|surface| {
        document["surfaces"][surface]["widgets"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|w| w["type"] == "canvas" && w["detail"]["kind"] == "calendar")
    })
}
pub const NASA_HOURLY_VERSION: u64 = 22;
pub fn uses_nasa_hourly(document: &Value) -> bool {
    ["home", "screensaver"].iter().any(|surface| document["surfaces"][surface]["widgets"].as_array().into_iter().flatten().any(|w| w["type"] == "moon" && w["props"]["artwork"] == "nasa_hourly"))
}
pub fn validate_lunar_artwork(document: &Value) -> Result<(), String> {
    for surface in ["home", "screensaver"] {
        for w in document["surfaces"][surface]["widgets"].as_array().into_iter().flatten().filter(|w| w["type"] == "moon") {
            if let Some(value) = w["props"].get("artwork") {
                if !value.is_null() && !matches!(value.as_str(), Some("flat" | "nasa_nearside" | "nasa_hourly")) { return Err(format!("{surface}/{} props.artwork: use flat, nasa_nearside or nasa_hourly", w["id"].as_str().unwrap_or("moon"))); }
            }
        }
    }
    let sources: std::collections::HashSet<&str> = document["sources"].as_array().into_iter().flatten().filter_map(|s|s["id"].as_str()).collect();
    fn check_images(value: &Value, sources: &std::collections::HashSet<&str>) -> Result<(), String> {
        match value {
            Value::Object(m) => {
                if m.get("op").and_then(Value::as_str) == Some("image") {
                    let src = m.get("src").and_then(Value::as_str).unwrap_or("");
                    if src != "artwork:lunar-nearside" && !sources.contains(src) { return Err(format!("Canvas image source '{src}' is not declared in sources[]. Nothing changed.")); }
                }
                for v in m.values() { check_images(v, sources)?; }
            }
            Value::Array(a) => for v in a { check_images(v, sources)?; },
            _ => {}
        }
        Ok(())
    }
    for surface in ["home", "screensaver"] {
        for w in document["surfaces"][surface]["widgets"].as_array().into_iter().flatten().filter(|w|w["type"] == "canvas") {
            check_images(&w["props"]["draw"], &sources)?;
        }
    }
    Ok(())
}

/// Reusable native solar-progress paint properties, independently of any template.
pub fn uses_sun_gradient(document:&Value)->bool {
    ["home","screensaver"].iter().any(|surface|document["surfaces"][surface]["widgets"].as_array().into_iter().flatten().any(|w|
        w["type"]=="sun" && (w["props"].get("progressStart").is_some() || w["props"].get("progressEnd").is_some())))
}
pub fn validate_sun_gradient(document:&Value)->Result<(),String> {
    let colors=document["theme"]["colors"].as_object();
    for surface in ["home","screensaver"] {
        for widget in document["surfaces"][surface]["widgets"].as_array().into_iter().flatten().filter(|w|w["type"]=="sun") {
            for field in ["progressStart","progressEnd"] {
                let Some(value)=widget["props"].get(field) else{continue};
                if value.is_null(){continue;}
                let valid=value.as_str().is_some_and(|s|s.is_empty() || colors.is_some_and(|c|c.contains_key(s))
                    || ((s.len()==7 || s.len()==9) && s.starts_with('#') && s[1..].bytes().all(|c|c.is_ascii_hexdigit())));
                if !valid{return Err(format!("{surface}/{} props.{field}: use a theme colour token, #RRGGBB, #RRGGBBAA, or null/empty to clear. Nothing was changed.",widget["id"].as_str().unwrap_or("sun")));}
            }
        }
    }
    Ok(())
}

const STYLE_COLORS: [&str; 6] = ["color", "muted", "accent", "background", "border", "shadow"];
const MAX_WARNINGS: usize = 40;

/// A staged media id: the launcher's own pattern (`ShaderConfig.MEDIA_ID`).
/// Staged sound file extensions a design's `sounds` may name (SoundPool decodes all three).
pub const SOUND_EXTENSIONS: [&str; 3] = ["wav", "ogg", "mp3"];

/// A staged sound's file name: a media id plus .wav, .ogg or .mp3.
pub fn sound_file_ok(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(stem, ext)| SOUND_EXTENSIONS.contains(&ext) && media_id_ok(stem))
}

/// Every `(event, file)` a design's `sounds.events` names.
pub fn sound_files(document: &Value) -> Vec<(String, String)> {
    let mut out=Vec::new();
    if let Some(events)=document["sounds"]["events"].as_object(){for(event,sound)in events{if let Some(file)=sound["file"].as_str(){out.push((event.clone(),file.to_owned()));}}}
    if let Some(widgets)=document["sounds"]["widgets"].as_object(){for(id,scope)in widgets{if let Some(events)=scope.as_object(){for(event,sound)in events{if let Some(file)=sound["file"].as_str(){out.push((format!("widgets.{id}.{event}"),file.to_owned()));}}}}}
    out
}

pub fn media_id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

/// Problems that load fine but misbehave on the TV: unknown tokens resolve to white, an unknown
/// font or widget is skipped, a design without a focusable widget cannot launch an app. Returned
/// by `preview_design` and shown in reviews; never blocks a design. Empty means nothing found.
pub fn lint(document: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut warn = |text: String| {
        if out.len() < MAX_WARNINGS {
            out.push(text);
        }
    };
    let theme = &document["theme"];
    let fonts = theme["fonts"].as_object();
    let colors = theme["colors"].as_object();
    let radii = theme["radii"].as_object();
    if let Some(fonts) = fonts {
        for (token, spec) in fonts {
            match spec["family"].as_str() {
                Some(family) if FONTS.contains(&family) => {}
                Some(family) => warn(format!("theme.fonts.{token}: \"{family}\" is not a bundled font; the launcher falls back to its default. Use one of reference.fonts.")),
                None => warn(format!("theme.fonts.{token}: missing \"family\".")),
            }
        }
    }
    if let Some(colors) = colors {
        for (token, value) in colors {
            let ok = value.as_str().is_some_and(|v| {
                v.len() == 9 && v.starts_with('#') && v[1..].bytes().all(|b| b.is_ascii_hexdigit())
            });
            if !ok {
                warn(format!("theme.colors.{token}: use #RRGGBBAA (alpha last), got {value}."));
            }
        }
    }
    let source_ids: Vec<&str> = document["sources"]
        .as_array()
        .map(|s| s.iter().filter_map(|s| s["id"].as_str()).collect())
        .unwrap_or_default();
    let token_known = |value: &str| value.starts_with('#') || colors.is_some_and(|c| c.contains_key(value));
    for (surface_name, surface) in document["surfaces"].as_object().into_iter().flatten() {
        match surface["background"]["source"].as_str() {
            Some(id) if source_ids.contains(&id) => {}
            Some(id) => warn(format!("{surface_name}: background.source \"{id}\" is not declared in sources[].")),
            None => warn(format!("{surface_name}: no background.source; declare a gradient or solid source (it is also the shader fallback).")),
        }
        let mut ids = std::collections::BTreeSet::new();
        for widget in surface["widgets"].as_array().into_iter().flatten() {
            let id = widget["id"].as_str().unwrap_or("?");
            let at = format!("{surface_name}/{id}");
            if !ids.insert(id.to_owned()) {
                warn(format!("{at}: duplicate widget id."));
            }
            let kind = widget["type"].as_str().unwrap_or("");
            if !WIDGETS.contains(&kind) {
                warn(format!("{at}: unknown widget type \"{kind}\"; it is not drawn."));
            }
            if kind == "canvas" {
                for problem in crate::canvas::validate(&widget["props"]) {
                    warn(format!("{at}: {problem}"));
                }
            }
            if let Some(pose) = widget.get("transform") {
                match pose.as_object() {
                    Some(fields) => {
                        for (key, value) in fields {
                            if !TRANSFORM_KEYS.contains(&key.as_str()) {
                                warn(format!("{at}: transform.{key} is unknown; use {}.", TRANSFORM_KEYS.join(", ")));
                            } else if !value.is_number() {
                                warn(format!("{at}: transform.{key} must be a number."));
                            }
                        }
                    }
                    None => warn(format!("{at}: transform must be an object.")),
                }
            }
            let rect = &widget["rect"];
            let (x, y, w, h) = (rect["x"].as_f64(), rect["y"].as_f64(), rect["w"].as_f64(), rect["h"].as_f64());
            match (x, y, w, h) {
                (Some(x), Some(y), Some(w), Some(h)) if w > 0.0 && h > 0.0 => {
                    if x + w <= 0.0 || y + h <= 0.0 || x >= 1920.0 || y >= 1080.0 {
                        warn(format!("{at}: rect is entirely off the 1920x1080 canvas."));
                    }
                }
                _ => warn(format!("{at}: needs rect {{x,y,w,h}} with a positive size.")),
            }
            let style = &widget["style"];
            for key in ["font", "font2"] {
                if let Some(token) = style[key].as_str()
                    && !fonts.is_some_and(|f| f.contains_key(token))
                {
                    warn(format!("{at}: style.{key} \"{token}\" is not in theme.fonts."));
                }
            }
            for key in STYLE_COLORS {
                if let Some(token) = style[key].as_str()
                    && !token_known(token)
                {
                    warn(format!("{at}: style.{key} \"{token}\" is not in theme.colors, so it renders white."));
                }
            }
            if let Some(token) = widget["props"]["fill"].as_str()
                && !token_known(token)
            {
                warn(format!("{at}: props.fill \"{token}\" is not in theme.colors, so it renders white."));
            }
            if let Some(token) = style["radius"].as_str()
                && !radii.is_some_and(|r| r.contains_key(token))
            {
                warn(format!("{at}: style.radius \"{token}\" is not in theme.radii."));
            }
            if kind != "headlines"
                && let Some(id) = widget["props"]["source"].as_str()
                && !source_ids.contains(&id)
            {
                warn(format!("{at}: props.source \"{id}\" is not declared in sources[]."));
            }
        }
    }
    let home = document["surfaces"]["home"]["widgets"].as_array();
    let focusable: Vec<&str> = home
        .into_iter()
        .flatten()
        .filter(|w| w["type"].as_str().is_some_and(|t| FOCUSABLE.contains(&t)))
        .filter_map(|w| w["id"].as_str())
        .collect();
    if focusable.is_empty() {
        // Info widgets that open a detail window are focusable cards (reference.detail).
        let detail = &document["detail"];
        let listed = detail["widgets"].as_array();
        let cards: Vec<&str> = home
            .into_iter()
            .flatten()
            .filter(|_| detail["enabled"].as_bool() != Some(false))
            .filter(|w| w["visible"].as_bool() != Some(false) && w["detail"]["open"].as_bool() != Some(false))
            .filter(|w| match listed {
                Some(ids) => ids.contains(&w["id"]),
                None => w["detail"]["open"].as_bool() == Some(true)
                    || w["type"].as_str().is_some_and(|t| DETAIL_DEFAULT_TYPES.contains(&t)),
            })
            .filter_map(|w| w["id"].as_str())
            .collect();
        if cards.is_empty() {
            warn("home: no dock, applist or system widget and no info card, so nothing can be focused or launched.".into());
        } else {
            warn(format!("home: no dock, applist or system widget, so no app can be launched; only the info cards ({}) can be focused.", cards.join(", ")));
        }
    }
    if let Some(initial) = document["focus"]["initial"].as_str()
        && !focusable.contains(&initial)
    {
        warn(format!("focus.initial \"{initial}\" is not a focusable widget on home."));
    }
    let motion = &theme["motion"];
    let mut check = |group: &str, value: &Value, allowed: &[&str]| {
        if let Some(t) = value.as_str()
            && !allowed.contains(&t)
        {
            warn(format!("theme.motion.{group}: unknown type \"{t}\"."));
        }
    };
    check("entrance", &motion["entrance"]["type"], &ENTRANCES);
    check("focus", &motion["focus"]["type"], &FOCUS_MOTIONS);
    check("ambient", &motion["ambient"]["type"], &AMBIENTS);
    check("ambient.overlay", &motion["ambient"]["overlay"], &OVERLAYS);
    check("launch", &motion["launch"]["type"], &LAUNCHES);
    let detail = &document["detail"];
    if let Some(kind) = detail["transition"]["type"].as_str()
        && !DETAIL_TRANSITIONS.contains(&kind)
    {
        warn(format!("detail.transition.type \"{kind}\" is unknown, so the window uses zoom (reference.detail)."));
    }
    for key in ["durationMs", "closeMs"] {
        if let Some(ms) = detail["transition"][key].as_f64()
            && !(120.0..=3000.0).contains(&ms)
        {
            warn(format!("detail.transition.{key} {ms} is outside 120-3000 and is clamped."));
        }
    }
    let sounds = &document["sounds"];
    if let Some(events) = sounds["events"].as_object() {
        for (event, sound) in events {
            if !SOUND_EVENTS.contains(&event.as_str()) {
                warn(format!("sounds.events.{event} is not an event ({}).", SOUND_EVENTS.join(", ")));
            }
            let preset = sound.as_str().or_else(|| sound["preset"].as_str());
            if let Some(name) = preset
                && name != "none"
                && !SOUND_PRESETS.contains(&name)
            {
                warn(format!("sounds.events.{event}: \"{name}\" is not a sound preset, so it is silent (reference.sounds.presets)."));
            }
            if let Some(file) = sound["file"].as_str()
                && !sound_file_ok(file)
            {
                warn(format!("sounds.events.{event}.file \"{file}\" must be a staged sound: lowercase letters, digits, dot, dash, underscore, ending .wav, .ogg or .mp3 (stage_media); the event plays its synthesized fallback."));
            }
            if let Some(wave) = sound["wave"].as_str()
                && !SOUND_WAVES.contains(&wave)
            {
                warn(format!("sounds.events.{event}.wave \"{wave}\" is unknown, so it plays as sine."));
            }
        }
    }
    if let Some(v) = sounds["volume"].as_f64()
        && !(0.0..=1.0).contains(&v)
    {
        warn(format!("sounds.volume {v} is outside 0-1 and is clamped."));
    }
    if let Some(ids) = detail["widgets"].as_array() {
        for id in ids {
            let known = home.into_iter().flatten().any(|w| w["id"] == *id);
            if !known {
                warn(format!("detail.widgets: {id} is not a widget on home."));
            }
        }
    }
    for w in home.into_iter().flatten() {
        let at = format!("widget {}", w["id"].as_str().unwrap_or("?"));
        if let Some(kind) = w["detail"]["kind"].as_str()
            && !matches!(kind, "weather" | "moon" | "calendar" | "generic")
        {
            warn(format!("{at}: detail.kind \"{kind}\" is unknown (weather | moon | calendar | generic)."));
        }
        if let Some(points) = w["card"]["outline"].as_array()
            && (points.len() < 3 || points.len() > 16 || points.iter().any(|p| p.as_array().is_none_or(|p| p.len() != 2 || !p.iter().all(Value::is_number))))
        {
            warn(format!("{at}: card.outline needs 3-16 [x, y] number pairs; the card falls back to its rect."));
        }
        if let Some(points) = w["card"]["focus"].as_array()
            && (points.len() < 3 || points.len() > 16 || points.iter().any(|p| p.as_array().is_none_or(|p| p.len() != 2 || !p.iter().all(Value::is_number))))
        {
            warn(format!("{at}: card.focus needs 3-16 [x, y] number pairs; the card falls back to card.outline or its rect."));
        }
    }
    if let Some(name) = document["shader"]["name"].as_str()
        && !SHADERS.contains(&name.trim().to_lowercase().as_str())
    {
        warn(format!("shader.name \"{name}\" is unknown, so no shader layer is drawn (reference.shader.names)."));
    }
    let shader = &document["shader"];
    if shader.is_object() {
        let name = shader["name"].as_str().unwrap_or("blob").trim().to_lowercase();
        if name == "custom" && shader["source"].as_str().is_none_or(|s| s.trim().is_empty()) {
            warn("shader.source is missing, so the custom shader draws nothing.".into());
        }
        if shader["source"].as_str().is_some_and(|s| s.len() > MAX_SHADER_SOURCE_CHARS) {
            warn(format!(
                "shader.source is over {MAX_SHADER_SOURCE_CHARS} characters and is rejected by preview."
            ));
        }
        let video = shader["video"].as_str().unwrap_or("");
        let id_ok = media_id_ok(video);
        if name == "video" && !id_ok {
            warn("shader.video must name a staged video: lowercase letters, digits, dot, dash, underscore (stage_media, list_media).".into());
        } else if !video.is_empty() && !id_ok {
            warn(format!("shader.video \"{video}\" is not a valid media id and is ignored."));
        }
        if shader["params"].as_array().is_some_and(|p| p.len() > 8) {
            warn("shader.params has more than 8 entries; only uP0..uP7 exist.".into());
        }
        if let Some(size) = shader["size"].as_array()
            && let (Some(w), Some(h)) = (size.first().and_then(Value::as_f64), size.get(1).and_then(Value::as_f64))
            && ((w / h - 16.0 / 9.0).abs() > 0.02)
        {
            warn(format!("shader.size {w}x{h} is not 16:9; the layer is stretched to the screen."));
        }
    }
    if document["surfaces"]["screensaver"].is_null() {
        warn("no screensaver surface; the dream will show the home background and clock only.".into());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_the_envelope() {
        let ok = json!({"schemaVersion":1,"surfaces":{"home":{"widgets":[]}}});
        assert_eq!(
            check(&ok).unwrap(),
            r#"{"schemaVersion":1,"surfaces":{"home":{"widgets":[]}}}"#
        );
        assert!(check(&json!([])).is_err());
        assert!(check(&json!({"schemaVersion":2,"surfaces":{"home":{}}})).is_err());
        assert!(check(&json!({"schemaVersion":1,"surfaces":{"screensaver":{}}})).is_err());
        // A large document is accepted; only per-asset and actual resource failures reject it.
        let large = json!({
            "schemaVersion": 1,
            "surfaces": {"home": {}},
            "meta": {"description": "x".repeat(1024 * 1024)}
        });
        assert!(check(&large).is_ok());
        assert_eq!(LEGACY_MAX_JSON_BYTES, 49_152);
        assert_eq!(CHUNK_HEX_CHARS, 24_576);
        assert_eq!(chunk_key("abc", 0), "remotif_design.abc.0");
        assert_eq!(legacy_layout_chunk_key(0), "remotif_design.0");
        assert_eq!(MANIFEST_KEY, "remotif_design.meta");
        assert_eq!(PENDING_KEY, "remotif_design.pending");
        let oversized_asset = json!({
            "schemaVersion": 1,
            "surfaces": {"home": {}},
            "shader": {"name": "custom", "source": "x".repeat(MAX_SHADER_SOURCE_CHARS + 1)}
        });
        assert!(
            check(&oversized_asset)
                .unwrap_err()
                .contains("per-asset limit")
        );
    }

    #[test]
    fn dream_is_the_remotif_screensaver() {
        assert!(dream().ends_with("/com.gathin.tvhome.TvHomeDream"));
        assert!(dream().starts_with(crate::LAUNCHER));
    }

    #[test]
    fn widget_specs_cover_every_drawable_widget_with_props() {
        let specs = widget_specs();
        for kind in WIDGETS {
            assert!(specs[kind]["props"].is_object(), "{kind}");
        }
        assert_eq!(
            specs["clock"]["props"]["face"],
            json!("enum[digital|flip|analog|words|stacked]=\"digital\"")
        );
        assert!(specs["dock"]["focusable"].as_bool().unwrap());
    }

    #[test]
    fn lint_names_each_silent_failure() {
        let doc = json!({
            "schemaVersion": 1,
            "theme": {"fonts": {"a": {"family": "Comic Sans"}}, "colors": {"ink": "#FFF"},
                      "motion": {"entrance": {"type": "explode"}}},
            "shader": {"name": "lava"},
            "surfaces": {"home": {"widgets": [
                {"id": "t", "type": "hologram", "rect": {"x": 0, "y": 0, "w": 10, "h": 10}},
                {"id": "t", "type": "text", "rect": {"x": 5000, "y": 0, "w": 10, "h": 10},
                 "style": {"font": "nope", "color": "mist"}}
            ]}}
        });
        let all = lint(&doc).join("\n");
        for needle in [
            "not a bundled font", "#RRGGBBAA", "no background.source", "duplicate widget id",
            "unknown widget type", "off the 1920x1080 canvas", "not in theme.fonts", "renders white",
            "nothing can be focused", "unknown type \"explode\"", "shader.name \"lava\"", "no screensaver",
        ] {
            assert!(all.contains(needle), "missing: {needle}\n{all}");
        }
    }

    #[test]
    fn lint_checks_detail_windows() {
        let doc = json!({"schemaVersion":1,"surfaces":{"home":{"background":{"source":"g"},"widgets":[
            {"id":"wx","type":"weather","rect":{"x":0,"y":0,"w":100,"h":100},"detail":{"kind":"radar"},"card":{"outline":[[0,0],[1,1]],"focus":[[0,0],[1]]}}]}},
            "sources":[{"id":"g"}],
            "detail":{"widgets":["wx","ghost"],"transition":{"type":"explode","durationMs":5200}}});
        let all = lint(&doc).join("\n");
        for needle in ["detail.transition.type \"explode\"", "\"ghost\" is not a widget", "detail.kind \"radar\"",
                       "card.outline needs", "card.focus needs", "durationMs 5200 is outside"] {
            assert!(all.contains(needle), "missing: {needle}\n{all}");
        }
        let reference = reference();
        assert_eq!(reference["detail"]["root"]["transition"]["type"], json!(DETAIL_TRANSITIONS));
    }

    #[test]
    fn lint_counts_info_cards_as_focusable() {
        let doc = |extra: Value| json!({"schemaVersion":1,"surfaces":{"home":{"background":{"source":"g"},"widgets":[
            {"id":"wx","type":"weather","rect":{"x":0,"y":0,"w":100,"h":100}}]}},"sources":[{"id":"g"}],"detail":extra});
        let on = lint(&doc(json!({}))).join("\n");
        assert!(on.contains("only the info cards (wx) can be focused"), "{on}");
        let off = lint(&doc(json!({"enabled":false}))).join("\n");
        assert!(off.contains("nothing can be focused"), "{off}");
    }

    #[test]
    fn lint_checks_sounds() {
        let doc = json!({"schemaVersion":1,"surfaces":{"home":{"background":{"source":"g"},"widgets":[]}},"sources":[{"id":"g"}],
            "sounds":{"volume":2,"events":{"focus":"softtick","hover":"tick","open":{"preset":"glassy"},"close":{"wave":"saw"},
                "select":{"file":"Bad.WAV"},"launch":{"file":"whoosh-1.ogg"}}}});
        let all = lint(&doc).join("\n");
        assert!(!all.contains("whoosh-1.ogg"));
        assert!(sound_file_ok("a-1.mp3") && !sound_file_ok("a.flac") && !sound_file_ok("../a.wav"));
        for needle in ["sounds.events.select.file \"Bad.WAV\"", "sounds.events.hover is not an event", "\"glassy\" is not a sound preset", "wave \"saw\"", "sounds.volume 2"] {
            assert!(all.contains(needle), "missing: {needle}\n{all}");
        }
        assert!(!all.contains("softtick"));
    }

    #[test]
    fn lint_checks_custom_and_video_shaders() {
        let base = |shader: Value| {
            lint(&json!({"schemaVersion":1,"shader":shader,"surfaces":{"home":{"background":{"source":"g"},"widgets":[]}},"sources":[{"id":"g"}]})).join("\n")
        };
        assert!(base(json!({"name":"custom"})).contains("shader.source is missing"));
        assert!(base(json!({"name":"video","video":"Bad Name"})).contains("must name a staged video"));
        assert!(base(json!({"name":"custom","source":"void main(){}","size":[800,600]})).contains("not 16:9"));
        assert!(!base(json!({"name":"custom","source":"void main(){}","video":"loop-1"})).contains("shader."));
    }

    #[test]
    fn the_canvas_reference_example_is_valid() {
        let reference = reference();
        let example = &reference["canvas"]["example"];
        assert_eq!(example["type"], "canvas");
        let problems = crate::canvas::validate(&example["props"]);
        assert!(problems.is_empty(), "{problems:?}");
        let doc = json!({"schemaVersion":1,"surfaces":{"home":{"background":{"source":"g"},"widgets":[example]}},"sources":[{"id":"g"}]});
        assert!(!lint(&doc).iter().any(|w| w.contains("canvas") || w.contains("temp:")), "{:?}", lint(&doc));
    }

    #[test]
    fn lint_reports_canvas_errors_with_the_widget_and_field() {
        let doc = json!({"schemaVersion":1,"surfaces":{"home":{"background":{"source":"g"},"widgets":[
            {"id":"gauge","type":"canvas","rect":{"x":0,"y":0,"w":100,"h":100},"props":{"draw":[{"op":"circle","cx":"w/2","cy":"hh","r":4}]}}]}},"sources":[{"id":"g"}]});
        let all = lint(&doc).join("\n");
        assert!(all.contains("home/gauge: draw[0].circle.cy: unknown name \"hh\""), "{all}");
    }

    #[test]
    fn radar_schema_and_discovery_agree() {
        let spec: Value =
            serde_json::from_str(include_str!("../../../../schema/widgets/radar.json")).unwrap();
        let radar = reference()["radar"].clone();
        assert_eq!(radar["type"], spec["type"]);
        assert_eq!(radar["title"], spec["title"]);
        let prop = |name: &str| {
            spec["properties"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["name"] == name)
                .unwrap()
                .clone()
        };
        let mode = prop("mode");
        assert_eq!(mode["values"], radar["fields"]["mode"]["values"]);
        assert_eq!(mode["default"], radar["fields"]["mode"]["default"]);
        assert_eq!(radar["fields"]["mode"]["type"], "enum");
        assert_eq!(radar["fields"]["mode"]["path"], "props.mode");
        let overlays = prop("overlays");
        assert_eq!(overlays["values"], radar["fields"]["overlays"]["values"]);
        assert_eq!(overlays["default"], radar["fields"]["overlays"]["default"]);
        assert_eq!(radar["fields"]["overlays"]["path"], "props.overlays");
        assert_eq!(
            radar["fields"]["overlays"]["default"],
            json!(RADAR_DEFAULT_OVERLAYS)
        );
        let basemap = prop("basemap");
        assert_eq!(basemap["values"], radar["fields"]["basemap"]["values"]);
        assert_eq!(basemap["default"], radar["fields"]["basemap"]["default"]);
        assert_eq!(radar["fields"]["basemap"]["default"], "dark");
        let timeline = prop("timelineSeconds");
        assert_eq!(timeline["min"], radar["fields"]["timelineSeconds"]["min"]);
        assert_eq!(timeline["max"], radar["fields"]["timelineSeconds"]["max"]);
        assert_eq!(timeline["default"], radar["fields"]["timelineSeconds"]["default"]);
        assert_eq!(radar["fields"]["timelineSeconds"]["default"], 1);
        assert_eq!(radar["fields"]["timelineSeconds"]["path"], "props.timelineSeconds");
        assert_eq!(radar["requires"]["network"], true);
        assert_eq!(radar["requires"]["native_review"], true);
        assert_eq!(radar["location"]["required"], true);
        let modes: Vec<&str> = radar["modes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|m| m["id"].as_str())
            .collect();
        assert_eq!(modes, RADAR_MODES);
        assert!(radar["sources"].as_array().unwrap().len() >= 6);
        assert!(
            radar["sources"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["url"].as_str().unwrap_or("").contains("mesonet.agron.iastate.edu"))
        );
        assert!(
            radar["sources"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["url"].as_str().unwrap_or("").to_lowercase().contains("librewxr"))
        );
        assert!(
            radar["sources"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["url"].as_str().unwrap_or("").contains("openstreetmap.org"))
        );
    }

    #[test]
    fn radar_freshness_uses_observation_time_not_fetch_time() {
        assert_eq!(radar_scan_state(1_000, 1_000 + RADAR_SCAN_STALE_MS), "fresh");
        assert_eq!(
            radar_scan_state(1_000, 1_000 + RADAR_SCAN_STALE_MS + 1),
            "stale"
        );
        assert_eq!(radar_scan_state(2_000, 1_000), "stale");
        let radar = reference()["radar"].clone();
        assert_eq!(
            radar["freshness"]["scan_stale_after_ms"],
            RADAR_SCAN_STALE_MS
        );
        assert_eq!(radar["freshness"]["lightning_window_ms"], RADAR_GLM_WINDOW_MS);
        assert_eq!(RADAR_GLM_WINDOW_MS, 5 * 60 * 1000);
        assert!(
            radar["freshness"]["clock"]
                .as_str()
                .unwrap()
                .contains("never fetch times")
        );
        assert!(
            radar["freshness"]["reflectivity"]
                .as_str()
                .unwrap()
                .contains("observation timestamps")
        );
        assert!(
            radar["freshness"]["velocity"]
                .as_str()
                .unwrap()
                .contains("observation timestamps")
        );
        assert!(
            radar["freshness"]["lightning"]
                .as_str()
                .unwrap()
                .contains("past five minutes")
        );
    }

    #[test]
    fn radar_wording_calls_optical_flow_motion_not_doppler() {
        let radar = reference()["radar"].clone();
        let cells = radar["freshness"]["storm_cells"].as_str().unwrap();
        assert!(cells.contains("optical flow"), "{cells}");
        assert!(cells.contains("not Doppler"), "{cells}");
        let motion = radar["layers"]["storm_cells"]["motion"].as_str().unwrap();
        assert!(motion.contains("not Doppler velocity"), "{motion}");
        let wording = radar["layers"]["lightning"]["wording"]
            .as_str()
            .unwrap()
            .to_lowercase();
        assert!(wording.contains("optical"), "{wording}");
        assert!(wording.contains("approximate"), "{wording}");
        assert!(wording.contains("not precise ground strikes"), "{wording}");
        assert!(
            radar["limitations"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s.as_str().unwrap_or("").contains("not Doppler velocity"))
        );
        assert!(
            radar["attribution"]["radar"]
                .as_str()
                .unwrap()
                .contains("CC BY-SA 4.0")
        );
        assert!(
            radar["attribution"]["basemap"]
                .as_str()
                .unwrap()
                .contains("OpenStreetMap")
        );
    }

    #[test]
    fn radar_keeps_measured_iem_velocity_available() {
        let radar = reference()["radar"].clone();
        let velocity = radar["modes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == "velocity")
            .unwrap();
        assert_eq!(velocity["product"], "N0S");
        assert!(
            velocity["description"]
                .as_str()
                .unwrap()
                .contains("Measured")
        );
        assert_eq!(radar["products"]["velocity"]["source"], "IEM single-station NEXRAD N0S");
        assert_eq!(radar["products"]["velocity"]["measured"], true);
        assert_eq!(radar["layers"]["reflectivity"]["renderer"], "MapLibre Native");
        assert_eq!(radar["products"]["reflectivity"]["source"], "LibreWXR radar raster tiles");
    }

    #[test]
    fn card_glass_ranges_are_shared_with_discovery() {
        let doc = |props: Value| json!({"schemaVersion":1,"surfaces":{"home":{"widgets":[
            {"id":"apps","type":"applist","rect":{"x":0,"y":0,"w":800,"h":400},"props":props}]}}});
        assert!(validate_card_glass(&doc(json!({}))).is_ok());
        assert!(validate_card_glass(&doc(json!({"bodyOpacity":0.55,"backdropBlur":16.5}))).is_ok());
        assert!(validate_card_glass(&doc(json!({"bodyOpacity":0.1}))).is_err());
        assert!(validate_card_glass(&doc(json!({"backdropBlur":33}))).is_err());
        let specs = widget_specs();
        assert_eq!(specs["applist"]["ranges"]["bodyOpacity"], json!([0.2, 1.0]));
        assert_eq!(specs["applist"]["ranges"]["backdropBlur"], json!([0.0, 32.0]));
        assert_eq!(specs["dock"]["ranges"]["bodyOpacity"], json!([0.2, 1.0]));
    }

    #[test]
    fn spectrum_and_canvas_audio_contracts_are_validated() {
        let doc = |props: Value| json!({
            "schemaVersion":1,
            "surfaces":{"home":{"widgets":[
                {"id":"wave","type":"spectrum","rect":{"x":0,"y":0,"w":400,"h":160},"props":props}]}}
        });
        assert!(validate_spectrum(&doc(json!({}))).is_ok());
        assert!(validate_spectrum(&doc(json!({"enabled":true,"bands":8,"style":"mirror"}))).is_ok());
        assert!(validate_spectrum(&doc(json!({"bands":2}))).is_err());
        assert!(validate_spectrum(&doc(json!({"smoothing":1.0}))).is_err());
        assert!(validate_spectrum(&doc(json!({"style":"scribble"}))).is_err());
        assert!(validate_spectrum(&doc(json!({"colors":[]}))).is_err());
        assert!(validate_spectrum(&doc(json!({"enabled":"yes"}))).is_err());
        let canvas = json!({"schemaVersion":1,"surfaces":{"home":{"widgets":[
            {"id":"c","type":"canvas","rect":{"x":0,"y":0,"w":100,"h":100},"props":{"audio":true}}]}}});
        assert!(validate_spectrum(&canvas).is_ok());
        let bad = json!({"schemaVersion":1,"surfaces":{"home":{"widgets":[
            {"id":"c","type":"canvas","rect":{"x":0,"y":0,"w":100,"h":100},"props":{"audio":"yes"}}]}}});
        assert!(validate_spectrum(&bad).is_err());
    }

    #[test]
    fn radar_rejects_invalid_mode_location_overlays_basemap_and_timeline() {
        let doc = |props: Value| {
            json!({"schemaVersion":1,"surfaces":{"home":{"widgets":[
                {"id":"wx","type":"radar","rect":{"x":0,"y":0,"w":400,"h":300},"props":props}]}}})
        };
        assert!(validate_radar(&doc(json!({}))).is_ok());
        assert!(validate_radar(&doc(json!({"mode":"reflectivity"}))).is_ok());
        assert!(validate_radar(&doc(json!({"mode":"velocity"}))).is_ok());
        assert!(
            validate_radar(&doc(json!({"mode":"composite"})))
                .unwrap_err()
                .contains("reflectivity or velocity")
        );
        assert!(validate_radar(&doc(json!({"mode":3}))).is_err());
        assert!(validate_radar(&doc(json!({"overlays":["cells","lightning"]}))).is_ok());
        assert!(validate_radar(&doc(json!({"overlays":[]}))).is_ok());
        assert!(validate_radar(&doc(json!({"overlays":["alerts"]}))).is_ok());
        assert!(
            validate_radar(&doc(json!({"overlays":["hail"]})))
                .unwrap_err()
                .contains("\"hail\" is not an overlay")
        );
        assert!(
            validate_radar(&doc(json!({"overlays":["cells","cells"]})))
                .unwrap_err()
                .contains("listed twice")
        );
        assert!(validate_radar(&doc(json!({"overlays":"cells"}))).is_err());
        assert!(validate_radar(&doc(json!({"overlays":[1]}))).is_err());
        assert!(validate_radar(&doc(json!({"basemap":"dark"}))).is_ok());
        assert!(validate_radar(&doc(json!({"basemap":"positron"}))).is_ok());
        assert!(
            validate_radar(&doc(json!({"basemap":"bright"})))
                .unwrap_err()
                .contains("dark or positron")
        );
        assert!(validate_radar(&doc(json!({"basemap":2}))).is_err());
        assert!(validate_radar(&doc(json!({"timelineSeconds":1}))).is_ok());
        assert!(validate_radar(&doc(json!({"timelineSeconds":3}))).is_ok());
        assert!(
            validate_radar(&doc(json!({"timelineSeconds":4})))
                .unwrap_err()
                .contains("out of range")
        );
        assert!(validate_radar(&doc(json!({"timelineSeconds":0}))).is_err());
        assert!(validate_radar(&doc(json!({"timelineSeconds":1.5}))).is_err());
        assert!(validate_radar(&doc(json!({"timelineSeconds":"2"}))).is_err());
        assert!(
            validate_radar(&doc(json!({"latitude":40.0})))
                .unwrap_err()
                .contains("TV weather location")
        );
        assert!(check(&doc(json!({"mode":"composite"}))).is_err());
        assert!(check(&doc(json!({"overlays":["hail"]}))).is_err());
        assert!(check(&doc(json!({"basemap":"bright"}))).is_err());
        assert!(check(&doc(json!({"timelineSeconds":9}))).is_err());
    }

    #[test]
    fn only_a_canvas_with_the_calendar_opt_in_needs_the_v25_gate() {
        let canvas = |detail: Value| json!({"schemaVersion":1,"surfaces":{"home":{"widgets":[
            {"id":"today","type":"canvas","rect":{"x":0,"y":0,"w":100,"h":100},"detail":detail}]}}});
        assert!(uses_calendar_canvas_detail(&canvas(json!({"kind":"calendar","open":true}))));
        assert!(!uses_calendar_canvas_detail(&canvas(json!({"kind":"generic","open":true}))));
        assert!(!uses_calendar_canvas_detail(&json!({"surfaces":{"home":{"widgets":[
            {"id":"month","type":"calendar","detail":{"kind":"calendar"}}]}}})));
        assert!(uses_calendar_detail(&json!({"surfaces":{"home":{"widgets":[
            {"id":"month","type":"calendar","detail":{"kind":"calendar"}}]}}})));
    }
}
