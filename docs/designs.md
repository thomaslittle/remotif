
## AFTERLIGHT / Scene Home retired (2026-10-25)

AFTERLIGHT (native `native_home_v1` scene documents and the **Scene Home** page)
was retired on 2026-10-25 and removed from the TV launcher and the desktop app.
Designs are the design v1 documents described below; the Designs page lists only
those. Native scene drafts already in the local draft file are left untouched but
are not shown.

# Remotif launcher designs (Home 5)

A **design** is a complete launcher look: its own layout, typefaces, widget styling, backgrounds,
data widgets and motion. Designs are theme documents (`schema/theme.schema.json`, schemaVersion 1)
rendered natively by Remotif Home **version 5+**. The v4 static Home contract (`remotif_home`,
`docs/widgets.md`) still exists underneath: clearing the design returns to it unchanged.

Built-in designs live in `schema/designs/*.json`. The desktop **Designer** edits any of them —
move/resize widgets on a 1920×1080 canvas, change fonts, colors, backgrounds, sources and motion —
and applies the result to the selected TV with an exact backup.
Each open design keeps up to 256 undo/redo snapshots within an estimated 16 MiB; older history is
discarded first, while typing and each pointer gesture remain grouped as one step.

Desktop previews cache their rendered subtree until the document, surface, dimensions, sample time
or sky changes. Built-in documents are parsed once and Apply serializes the selected document only
when clicked. Idle Designer and Presets pages keep background state polling, but redraw only on a
device-state change or minute refresh; local interactions still redraw immediately. Live TV screenshot
capture pauses on these pages, which show design previews, and resumes on returning to a TV view.

## Transport

| Item | Contract |
| --- | --- |
| Store | `Settings.Global` keys `remotif_design.<generation>.<n>` (lowercase-hex chunks), `remotif_design.meta` (the active manifest), `remotif_design.pending` (an in-progress generation) and the legacy `remotif_design` value for compatibility |
| Encoding | Each chunk is lowercase hex of at most 12 KiB of UTF-8 JSON bytes. The manifest is compact JSON `{"version":1,"generation":"…","chunks":N,"bytes":L,"sha256":"…","previous":{…}}`. |
| Commit | A pending marker is written, then the new generation's chunks; the chunks are re-read and hash-verified **before** the manifest is published. The manifest is written last as the atomic switch. The legacy mirror is updated while the document fits, then the previous generation and pending marker are deleted. A missing chunk, absent manifest or hash mismatch is never rendered as a partial design; a failed write leaves the previous manifest active. |
| Size | **No fixed total-document byte cap.** The writer attempts the document and reports the real allocation, transport or storage failure. Remaining bounds are per-chunk (24 576 hex characters), per-asset (for example the 32 768-character shader source), and the 64 KiB MCP message envelope. |
| Cleanup | The manifest records the previous generation and chunk count. The next write deletes it, plus any generation named by a leftover `remotif_design.pending` marker, so abandoned writes cannot accumulate chunks indefinitely. |
| Legacy | Documents ≤ 49 152 bytes are also written whole to `remotif_design`, so launchers before the chunked store still read them. Larger documents are chunk-only and never truncated into the legacy key. A legacy value is read only when no manifest exists; an active manifest is authoritative. |
| Absent / empty / invalid | Launcher shows the native v4 Home. An invalid document or an incomplete chunked store never crashes Home and is never applied partially. |
| Activation | Home re-reads in `onResume` and observes `remotif_design` and `remotif_design.meta`, so the manifest switch is the activation point. The screensaver reads when it attaches. |
| Undo | The desktop and launcher store the exact previous document and `secure screensaver_components` and restore them byte-exact through the same atomic chunked write. |
| Saved designs | `remotif_saved_designs` (JSON index `[{id, name, savedAt, bytes}]`, ≤ 12) and, per id, `remotif_saved_design_<id>.<generation>.<n>` plus `remotif_saved_design_<id>.meta` and a legacy mirror under `remotif_saved_design_<id>` (same generation, hash and cleanup rules). Written only through the MCP's confirmed `save_design`/`delete_saved_design`; they survive template switches and launcher reinstalls. The TV's Templates picker lists them first. The desktop keeps the same document in `~/.local/share/Remotif/designs/<id>.json`. See [MCP](mcp.md#saved-designs). |
| Capability | Launcher `versionCode >= 5` ⇒ `design_documents`. Desktop discovery reports it from the installed package, never from brand. |

## Canvas

1920×1080 virtual units, scaled uniformly (`s = widthPx / 1920`). `rect` is `{x,y,w,h}` in canvas
units. `z` orders drawing (higher on top). Widgets with `visible:false` are not drawn.
All lengths in `style`, `props` and `theme.fonts.*.size` are canvas units.

## Document root additions

```jsonc
{
  "schemaVersion": 1,
  "meta": { "id": "broadsheet", "name": "Broadsheet", "designer": "Remotif",
            "inspiration": "…", "description": "…", "version": 1 },
  "location": { "latitude": 40.7128, "longitude": -74.006, "place": "New York", "units": "fahrenheit" },
  "surfaces": { "home": {…}, "screensaver": {…} },
  "theme": { "fonts": {…}, "colors": {…}, "radii": {…}, "spacing": {…}, "motion": {…} },
  "focus": { "initial": "dock", "overrides": [ {"from":"dock","dir":"up","to":"system"} ] },
  "sources": [ … ]
}
```

`location` is optional. Resolve a weather-dependent widget in this order:

1. that widget's own `props.location` object (an intentional per-widget override; it uses the same
   `latitude`/`longitude`/`place`/`units` fields);
2. the design's root `location`;
3. the v4 weather settings in `remotif_home` (`weather.latitude/longitude/place/units`), which the
   person sets from **Weather location** on the TV (manual city/ZIP or an explicitly granted
   approximate network location);
4. the compiled weather settings in `config.xml`.

There is **no** time-zone default city. Without one of the above, weather/forecast/sun/moon widgets
hide rather than invent a place. Built-ins omit `location`, so every TV follows the place its owner
chose. The Designer shows the resolved source and can copy it into a single widget's
`props.location` or clear that override.

## Fonts

`theme.fonts` maps a token to a FontSpec. Bundled families (SIL OFL, `brand/fonts/designs/` unless noted):

| `family` | File(s) | Axes |
| --- | --- | --- |
| `Outfit` | `launcher/app/src/main/res/font/outfit.ttf` | wght |
| `Anton` | `anton/anton_regular.ttf` | — (400) |
| `Archivo Black` | `archivoblack/archivoblack_regular.ttf` | — (400) |
| `Montserrat` | `montserrat/montserrat.ttf` | wght (100–900) |
| `Oswald` | `oswald/oswald.ttf` | wght (200–700) |
| `League Spartan` | `leaguespartan/leaguespartan.ttf` | wght (100–900) |
| `Lilita One` | `lilitaone/lilitaone_regular.ttf` | — (400) |
| `Jaro` | `jaro/jaro.ttf` | opsz; weight 400 |
| `Geist` | `editor/vendor/bezel-ui/assets/fonts/Geist.ttf` (shared, existing OFL notice) | wght (100–900) |
| `Instrument Serif` | `instrument_serif.ttf`, `instrument_serif_italic.ttf` (`italic:true`) | — |
| `Rethink Sans` | `rethinksans/rethinksans.ttf` | wght (400–900) |
| `Inter` | `inter/inter.ttf` | opsz, wght (100–900) |
| `Poppins` | `poppins/poppins_{thin,extralight,light,regular,medium,semibold,bold,extrabold,black}.ttf` | — (100–900 static weights) |
| `Fraunces` | `fraunces.ttf` | wght, opsz, SOFT, WONK |
| `IBM Plex Mono` | `plex_mono.ttf` (weight < 500), `plex_mono_medium.ttf` (≥ 500) | — |
| `Space Grotesk` | `space_grotesk.ttf` | wght |
| `JetBrains Mono` | `jetbrains_mono.ttf` | wght |
| `Bebas Neue` | `bebas_neue.ttf` | — |
| `Barlow Condensed` | `barlow_condensed_medium.ttf` (500), `barlow_condensed_semibold.ttf` (600) | — |
| `Bricolage Grotesque` | `bricolage.ttf` | wght, wdth, opsz |
| `Syne` | `syne.ttf` | wght |
| `Cormorant Garamond` | `cormorant.ttf` | wght |
| `Unbounded` | `unbounded.ttf` | wght |

The family picker lists registered, bundled families. Montserrat Black is Montserrat at weight 900.
Gotham is not bundled: embedding it in the desktop app and Android launcher requires an app
distribution license covering editable font software. The desktop font installation is not used by
the TV renderer.

FontSpec fields: `family` (required), `weight` (1–1000, default 400, applied as the `wght` axis on
variable files), `size` (canvas units, default 32), `tracking` (em, default 0), `lineHeight`
(multiplier, default 1.15), `italic` (bool), `case` (`none` | `upper` | `lower`), `axes`
(object of extra variation axes, e.g. `{"opsz":144,"SOFT":100,"WONK":1,"wdth":75}`).

## Colors

`theme.colors` maps tokens to `#RRGGBBAA` (alpha last). Any style color field accepts a token or a
literal `#RRGGBBAA`. Unknown tokens resolve to `#FFFFFFFF`.

## Widget style (all widgets)

| key | meaning | default |
| --- | --- | --- |
| `font` | font token for primary text | `body` |
| `font2` | font token for secondary text (labels, captions, meta) | `label` |
| `color` | primary text/ink color | `text` |
| `muted` | secondary text color | `muted` |
| `accent` | accent color (highlights, today, progress, focus tint) | `accent` |
| `background` | panel fill; omit for transparent | — |
| `border` / `borderWidth` | panel stroke color and width | — / 0 |
| `radius` | corner radius, or a `theme.radii` token | 0 |
| `padding` | inner padding | 0 |
| `align` | `start` \| `center` \| `end` horizontal alignment | `start` |
| `valign` | `top` \| `center` \| `bottom` | `top` |
| `size` | overrides the primary font size | font size |
| `opacity` | 0–1 | 1 |
| `shadow` | color of a soft drop shadow/glow; omit for none | — |
| `case` | overrides the font's case | — |

## Motion

`theme.motion`:

```jsonc
"motion": {
  "entrance": { "type": "rise", "durationMs": 700, "staggerMs": 70, "delayMs": 0 },
  "focus":    { "type": "lift", "scale": 1.08, "color": "accent", "durationMs": 220 },
  "ambient":  { "type": "kenburns", "speed": 1.0, "intensity": 0.6, "colors": ["accent", "accent2"],
                "overlay": "grain", "overlayIntensity": 0.2 }
}
```

A widget may override with `"motion": { "entrance": "flap", "delayMs": 300, "loop": "spin" }`
(extra widget member, preserved by both loaders).

* **entrance** (`type`): `none`, `fade`, `rise`, `drop` (falls in with overshoot), `scale`,
  `wipe` (clip reveal left→right), `slide` (from the right), `blur` (blur 24→0 + fade),
  `typewriter` (text widgets reveal per character), `flap` (split-flap: each character cycles
  through glyphs before settling). Entrances play when Home resumes, staggered in reading order
  (by `y`, then `x`) after `delayMs`.
* **focus** (`type`): `lift` (scale + shadow), `glow` (a crisp ring in `color` that follows the tile's real shape — rounded banner, circle or pill — over a soft Gaussian bloom outside the tile, settling with a slight overshoot; drawn in the design surface overlay so no widget edge clips it; `glowSize` 0.25–3 scales the bloom's reach (default 1) and `glowStrength` 0–1 its opacity (default 0.62)), `underline` (animated
  bar under the item), `invert` (swap fill and ink), `outline` (ring in `color`), `fill` (accent
  bar sweeps behind the label), `tilt` (slight 3-D tilt + lift), `spotlight` (non-focused items in
  the same widget dim to 40%), `console` (a game-console home selection in the style of PS5/Xbox:
  a crisp anti-aliased border that hugs the tile's real shape — slanted `shard` cards included —
  built as one filled ring with no clip edges, a subtle lift and `scale`, a tight drop shadow instead
  of a halo, and a slow soft light sweep across the tile). `console` fields: `lift` 0–40 canvas units
  (default 6), `borderWidth` 0.5–16 (3), `borderGap` 0–24 (0), `borderRadius` 0–60 (0 keeps the
  tile's corners), `borderColor` (default the focus `color`), `shadowSize` 0–80 (18; 0 none),
  `shadowOpacity` 0–1 (0.5), and `glowSize`/`glowStrength` for an optional halo (`glowStrength`
  defaults to 0 for `console`). The light sweep (`sheen`, default true) is a soft feathered band
  clipped to the tile, moved on every vsync by a shader matrix (one GPU fill per frame, dithered,
  33 gradient stops, so no stepping or banding): `sheenRepeat` `once` (default: one sweep each
  time a tile gains focus) or `loop` (a sweep every `sheenPeriodMs`, 1500–20000, default 4200),
  `sheenDurationMs` 120–5000 (550, one pass, in real time: not shortened by the TV's animator scale, and a frame hitch delays the sweep rather than skipping it; no sweep when system animations are off), `sheenDelayMs` 0–2000 (0), `sheenEasing` `linear`,
  `ease-in`, `ease-out` (default), `ease-in-out`, `cubic-out` or `expo-out`, `sheenWidth` 0.1–1.5
  of the tile width (0.5), `sheenSoftness` 0 hard edge – 1 all feather (0.85), `sheenAngle`
  −60–60° (20) and `sheenIntensity` 0–1 peak white (0.16).
* **ambient** (background layer, continuous, ~30 fps max): `none`, `kenburns` (slow pan/zoom of the
  background image), `drift` (gradient slowly moves), `breathe` (scrim slowly pulses),
  `starfield` (parallax stars), `grain` (animated film grain), `scanlines`, `aurora` (soft
  flowing color blobs from `colors`), `sky` (time-of-day sky gradient from `location`),
  `fireflies` (soft bokeh particles), `shapes` (all `shape` widgets drift gently).
* **ambient.overlay**: an optional second effect drawn above the background and scrim but below
  widgets — one of `grain`, `scanlines`, `starfield`, `fireflies`, `aurora` — with
  `overlayIntensity` 0–1.
* A surface may set its own `"motion"` object (same shape) to override `theme.motion` — e.g. a calmer
  screensaver.
* **widget transform** (widget member `transform`): `{rotateX, rotateY (degrees, ±80), rotate, pivotX, pivotY
  (fractions of the rect), perspective (canvas units, default 1600)}` poses the whole widget in 3-D. A tilted
  widget is drawn flat into a GPU layer that is then projected, so it clips to its rect; focus rings and launch
  stingers follow the pose.
* **widget loop** (`motion.loop`): `none`, `spin`, `float`, `pulse`.
* **launch** (`theme.motion.launch`): the stinger played when an app is opened from Home.
  `{"type": "iris", "durationMs": 460, "mark": true, "color": "accent"}`. `none` (default) launches
  at once; `iris` expands a disc of light from the selected tile until it fills the screen, with a
  crisp leading ring, and `mark: true` reveals the bundled Remotif mark at its centre; `zoom` lifts
  the tile while the screen dims; `shatter` breaks the focused tile into about 90 textured triangles that burst
  toward the viewer, tumbling to show dark backs, while a slanted ink panel with a `color` edge sweeps across
  (750–900 ms reads best). `durationMs` is 200–900. The app starts at about 70% so the stinger
  hands off into the app's own opening; reduced motion (animator scale 0) skips it.

Motion respects Android's animator duration scale (0 disables continuous ambient effects).

## Backgrounds and sources

`surfaces.<name>.background`:

| key | meaning |
| --- | --- |
| `source` | id of an entry in `sources` |
| `fit` | `cover` \| `contain` \| `tile` |
| `scrim` | 0–1 opacity of `scrimColor` over the image |
| `scrimColor` | token/literal, default black |
| `gradient` | `"bottom"` \| `"top"` \| `"left"` \| `"radial"` — scrim as a gradient instead of flat |
| `tint` | color multiplied over the image |
| `duotone` | `[darkColor, lightColor]` — maps image luminance between two colors |
| `grayscale` | bool |
| `blur` | blur radius in canvas units (API 31+, ignored before) |
| `vignette` | 0–1 |

`sources[]` types:

| type | fields | behaviour |
| --- | --- | --- |
| `nasa` | `queries[]`, `intervalSeconds` | NASA APOD with NASA Image Library fallback (existing `NasaBackdrop`). |
| `wikimedia` | `intervalSeconds` | Wikimedia Commons Picture of the Day (`api.wikimedia.org/feed/v1/wikipedia/en/featured/YYYY/MM/DD`, `image` field), last 14 days rotated. |
| `urls` | `urls[]`, `intervalSeconds` | rotates the listed image URLs |
| `feed` | `feedUrl`, `intervalSeconds` | RSS/Atom/JSON image feed (existing behaviour) |
| `image` | `url` | single image |
| `solid` | `color` | flat color |
| `gradient` | `colors[]` (2–4), `angle` (degrees) | linear gradient |
| `sky` | — | time-of-day sky gradient computed from sun elevation at `location` |

Image sources expose the current item's **title** and **credit** to `caption` widgets.

## Shader backgrounds (launcher)

A document may add a root `shader` object. Both loaders preserve it as an unknown root member, so it changes no widget or source contract. The Android launcher renders it as a real-time OpenGL ES layer above the declared background and below the scrim and widget views; every other renderer (the desktop Designer preview included) shows the declared `surfaces.*.background` and ignores it. The built-in **Neon Glass** design is the reference.

```jsonc
"shader": {
  "name": "glitch",         // "blob" (base layer) | "glitch" (base + glitch filter)
  "speed": 0.55,            // 0–2, animation clock multiplier
  "softness": 0.42,         // 0–1, blob edge width (0 = hard, 1 = very soft)
  "deformation": 0.55,      // 0–1, organic radius wobble
  "intensity": 0.9,         // 0–1, blob specular highlight
  "reducedMotion": false,
  "colors": ["#0D3A4A", "#2C96A4", "#34102E", "#8E2A58", "#BFF8FF"],
  "background": ["#04060C", "#0A1220"],
  "glitch": {
    "enabled": true,        // also turns the filter on for name "blob"
    "intensity": 0.55,      // 0–1, burst strength
    "intervalMs": 9000,     // 3000–120000 between bursts
    "burstMs": 180,         // 80–800, burst length with a decaying tail
    "rgbShift": 16,         // 0–20, chromatic split
    "blockDensity": 12,     // 2–50, horizontal tear bands
    "mirror": 0.3,          // 0–1, mirrored band chance
    "colorBars": 0.4,       // 0–1, neon bar fill inside torn bands
    "scanlines": 0.35       // 0–1, CRT lines inside torn bands
  }
}
```

Those are the values Neon Glass ships. An omitted `glitch` object keeps the component's own defaults (`intensity` 0.35, `rgbShift` 6, `blockDensity` 10, `mirror` 0.3, `colorBars` 0.2, `scanlines` 0.2, `intervalMs` 9000, `burstMs` 180), which are deliberately softer than a reference design should look.

`name` accepts `custom` and `video` (below), the ray-marched scenes, `ocean` (the live TV-profile sunset described below), `blob` (the shaders.com [Blob](https://shaders.com/docs/components/blob) component, ported to GLSL ES), `glitch` (the same blob base with the shaders.com [Glitch](https://shaders.com/docs/components/glitch) filter over it, ported to GLSL ES) and `silk` (Remotif's own folded-satin sculpture, `assets/shader/silk.frag`: a domain-warped height field shaded through its gradient, confined to a breathing mass on the right two thirds with a contact shadow, ember glow and rim light; it never glitches). For `silk` the five `colors` are lit body, shadowed body, ember glow, deepest fold and sheen; `softness` widens the silhouette edge and `deformation` folds the cloth. Tuned looks for all three are kept in `schema/shader-presets/` as complete `shader` objects to copy into a design. An unknown or disabled name removes the layer, so the declared gradient shows. `colors` are blob A inner/outer, blob B inner/outer and the shared highlight; `background` is the top/bottom gradient. Values are `#RRGGBB`/`#RRGGBBAA` literals or `theme.colors` tokens. Missing entries fall back to the built-in defaults, and out-of-range numbers are clamped rather than rejected, so a design written for a newer launcher still renders on an older one.

### Real-time 3D and environment scenes

`name` also accepts six scenes written for this launcher (`assets/shader/<name>.frag`). Each is a
fragment program that renders real geometry or a live environment every pixel, shares the
base uniforms (`speed`, `softness`, `deformation`, `intensity`, five `colors`, `background`), never
glitches, and turns with D-pad focus where a camera applies. Colors are listed in the order of the `colors` array.

| `name` | scene | colors | `softness` / `deformation` |
| --- | --- | --- | --- |
| `wormhole` | flight down an endless hexagonal tunnel: six faces ray-cast with depth `1/hex-norm`, a winding bore with parallax, a rolling camera, panel seams, light packets, gates, per-channel refraction | seam light, lit panel, core glow, deepest shadow, gate/packet | fog / how hard the bore winds |
| `outrun` | a height-field landscape ray-marched under a moving camera: ridged wireframe mountains, a winding road with lane dashes, a slatted sun, stars | grid, land, sun/haze, dark, sun top and lane paint | haze / ridge height |
| `liquid` | seven chrome spheres smooth-unioned as an SDF cluster on the right, reflecting an analytic studio with a fresnel film and dispersion | left rim, studio fill, right rim, deepest studio, soft-box white | how far the drops fuse / orbit energy |
| `orrery` | a brass armillary sphere on the right: four gimballed torus rings engraved with ticks, orbiting beads, a burning core | bright brass, dark brass, core/bead glow, deep studio, bead white-hot | glow bloom / gimbal speed |
| `planet` | a world from orbit on the right: continents under their own clouds with shadows, a sun that sweeps the terminator into night-side city lights, atmosphere scattering, a moon passing in front | land, ocean, atmosphere, night, cloud and city light | atmosphere depth / cloud cover |
| `ocean` | a live open-ocean sunset: four analytic swell bands plus gradient-noise chop, Fresnel sky reflection, low sun and broken glitter path, crest foam, warm subsurface scatter, drifting cloud bands and horizon haze | deep water, sunset horizon, shallow scatter, upper sky, sun | haze / chop |

The GPU is pixel-bound, so the launcher renders each scene at the most it holds at 60 fps on the
reference BRAVIA (Mali-G52): `liquid`, `planet` and `orrery` at 800x450, `outrun` at 576x324,
`wormhole` and `ocean` at 640x360 (`ShaderConfig.sceneSize`). The first five measured 59-60 fps.
`ocean` is a deliberately reduced TV profile of [Ultra-Water](https://github.com/Humpalumps/Ultra-Water)
(MIT; see `launcher/UPSTREAM-LICENSE`): one 640x360 pass with analytic wave derivatives rather than
four FFT cascades and a half-float HDR chain. Its `params` are optional and default when zero:

| param | meaning | default |
| --- | --- | --- |
| `uP0` | wind speed, m/s | 9 |
| `uP1` | chop, 0-1 | 0.55 |
| `uP2` | sun azimuth, radians (negative is left of centre) | -0.36 |
| `uP3` | sun elevation, degrees | 4.3 |
| `uP4` | foam, 0-1 | 0.5 |
| `uP5` | haze, 0-1 | 0.55 |
| `uP6` | exposure | 1.0 |
| `uP7` | glitter, 0-1 | 0.6 |

A launcher without a scene shows the declared gradient. Built-ins using them: Hyperlane, Midnight Run, Mercury, Orrery and Overview; `ocean` is available through `read_design`, `preview_design` and `preview_edit_design` for any design. Measure a new ocean design with `read_shader_diagnostics` on the actual TV before promising a frame rate.

### Custom shaders and video

Nothing limits what a design can draw. Two open-ended scenes sit beside the built-in ones; the choice
between them (and combining them) is documented in [`tools/render-kit`](../tools/render-kit/README.md) and the
`remotif-render` skill.

**`name: "custom"`**: your own real-time fragment shader.

```jsonc
"shader": {
  "name": "custom",
  "source": "void main() { /* GLSL ES 1.00, sets FRAGCOLOR */ }",   // at most 32768 chars
  "speed": 1, "softness": 0.5, "deformation": 0.5, "intensity": 0.8,
  "colors": ["#A1", "#A2", "#B1", "#B2", "#HL"], "background": ["#top", "#bottom"],
  "params": [0.5, 1.0],        // up to 8 floats, uP0..uP7
  "loopSeconds": 12,           // uLoop, 1-120
  "size": [800, 450],          // render size, 160-1920 x 90-1080, keep 16:9
  "adaptive": true,            // let the launcher lower the size when frames run long
  "video": "nebula-loop"       // optional: also sample a staged video as videoAt(uv)
}
```

The launcher prepends `common.glsl` and `assets/shader/custom_preamble.glsl`, which declare `vUV` and the
uniforms: `uTime`, `uLoop`, `uIntro`, `uAspect`, `uFocus`, `uSoftness`, `uDeformation`, `uIntensity`,
`uColA1 uColA2 uColB1 uColB2 uHighlight`, `uBgTop uBgBottom`, `uP0..uP7` and, with `video`, `videoAt(uv)` and
`uVideoSize`. Compile errors keep the declared gradient showing and are reported with the author's own
line numbers. Drawing at 800x450 by default, the layer lowers its render size by a fifth (up to four
times, never below 320x180) after three consecutive two-second windows slower than about 48 fps, and only
once it has run for eight seconds (the first seconds carry the decoder start and every widget's entrance), and
records that in the diagnostics; `adaptive: false` forbids it. `reducedMotion` and `remotif_shader_motion` apply as
for other shaders.

**`name: "video"`**: a staged looping video.

```jsonc
"shader": { "name": "video", "video": "nebula-loop", "deformation": 0.4, "intensity": 0.9,
            "params": [0.3, 0.0, 0.0], "background": ["#04060E", "#080C18"] }
```

The file lives in the launcher's media folder on the TV (`/sdcard/Android/data/dev.remotif.launcher/files/media/<id>.mp4`,
written by the `stage_media` MCP tool). It is decoded by the hardware decoder into an external texture and
drawn cover-fit at 1920x1080, so nothing is computed per frame. `deformation` is focus parallax zoom and pan,
`intensity` exposure (0.9 leaves the picture unchanged), `params` are vignette, saturation change and tint
toward `colors[4]`. A missing or undecodable file keeps the declared gradient. Media ids are 1-64 lowercase
letters, digits, dot, dash or underscore. Encode as H.264 High level 4.1, yuv420p, silent, 1920x1080 at 30 or
60 fps with a keyframe every two seconds (`tools/render-kit` does this); other codecs and 4K may play on some TVs.

**Built-in templates with footage.** A built-in that needs video ships it inside the desktop app (`schema/media/<id>.mp4`, e.g.
**Helios** and `reactor-hall`). Previewing it lists the media in `summary.media` (`action: stage` or `present`), and **Confirm design**
stages the file as part of the same apply, before any setting is written, after checking the TV's free space; if staging fails nothing
is changed. Staging reads the TV's free space and refuses to leave less than Android's low-storage threshold (a tenth of storage, at most
500 MiB) plus 32 MiB, because many TVs have only 4 GB. Undo restores the design and leaves the footage staged.

**Diagnostics.** Every shader layer writes `files/diagnostics/shader.json` on the TV every two seconds
(`scene`, `ok`, `error`, `fps`, `avgMs`, `p95Ms`, `renderSize`, `tier`, `video`, `videoPlaying`, `updatedAt`);
the `read_shader_diagnostics` MCP tool returns it with the layer's recent log lines. `capture_screen` returns a PNG
of the actual screen.

### Live sky (`atmos`)

`name: "atmos"` renders a living sky that follows the design's `location` (or the TV's weather
settings): the current Open-Meteo condition, wind and gusts, the real sun elevation and the real
moon phase (`Astro.moon`), and the season from the date (flipped south of the equator). Weather
changes cross-fade over about three seconds and daylight over about ten.

| Condition | What renders |
| --- | --- |
| clear / partly / cloudy | two drifting cloud decks scaled to cover, lit rims at dusk; stars and the moon at its real phase (maria, limb darkening, earthshine) on clear nights |
| drizzle / rain | rain at three depths with wind slant and gust sheets; refracting droplets bead, grow, evaporate and slide down the glass leaving trails |
| snow | flakes at three depths with depth of field; frost grows from the glass edges |
| storm | dark decks, heavy rain and lightning: a jagged forked bolt with a double flicker, at least six seconds apart; reduced motion removes lightning |
| hail (WMO 96/99) | small fast pellets with motion streaks over storm rain |
| wind / hurricane | gusts drive slant, sheets and leaf speed; sustained wind of 90 km/h or more forces full cloud and rain |
| fog | a rising haze |
| calm weather | seasonal motes: spring cherry petals, summer fireflies at night or pollen by day, rare glints in autumn and winter; `seasonal: false` keeps the glints year round (falling leaves were removed: they read as clutter) |

Focus moves every layer by its depth, so navigating turns the scene gently. `colors` are day zenith,
day horizon, night zenith, night horizon and light (sun, moon, rims, dusk band); `motes` (0–1)
scales the seasonal layer; `softness` and `deformation` shape the clouds; `intensity` sets exposure.
Keep a `surfaces.*.background` gradient and a light `scrim` for text contrast.

Rendering is three passes. (1) The soft sky (gradient, clouds, fog, flash glow, optional city
bokeh) draws into a 640×360 texture, refreshed half per frame: 30 Hz at an even per-frame cost, and
whole while lightning flashes. (2) The detail pass (`atmos_glass.frag`) adds precipitation, hail,
seasonal motes, the bolt and frost at 960×540; that content is soft or motion-blurred, so its 2×
upscale is invisible. (3) The final pass (`atmos_final.frag`) writes the window at the full 1080p UI
size: it refracts the detail through the **droplet video** and draws the real moon and stars crisp.

The droplets are not computed live. `tools/atmos-droplets` simulates rain on a window pane offline
(impacts, coalescence with volume conserved, per-drop pinning, runners with stick-slip speed and
meander that sweep up beads and shed trail droplets and a fading wet track, evaporation) and writes a
24-second seamless loop of the water height as 1080p grayscale H.264
(`assets/atmos/droplets.mp4`, 5.6 MB). The launcher decodes it on the hardware video decoder into an
OES texture only while it is wet, and the final pass shades it: refraction by the height gradient, a
dark edge away from the light, a faint caustic and a sharp glint. This is the normal-map refraction
technique games use for wet glass, driven by a physical simulation instead of static stamps. Rebuild
the asset with `cargo run --release` in `tools/atmos-droplets` piped to ffmpeg (command in its
source); `--preview <background.ppm>` writes shaded RGB frames to review motion before shipping.

The Android TV UI is 1920×1080 on 4K panels. Measured on a Sony BRAVIA 4K VH2 (Mali-G52) with the
droplet video playing: 59.8–60 fps, p95 about 17–18 ms; clear, snow and storm likewise hold 60 fps,
storm dipping to about 59 only while a flash redraws the whole sky.

`backdrop` (`sky` default, `city`, `neon`) puts a **real city** behind the weather: photographic
stills reprojected from CC0 Poly Haven panoramas (`tools/atmos-plates`, `assets/atmos/city-*.jpg`,
2112x1188 with sky masks). `city` is Düsseldorf's Medienhafen by day and Shanghai's Pudong by night,
switching in one four-second crossfade once the sun is about 4 degrees up; `neon` stays on Pudong.
With a city the sky pass draws nothing: a cached city pass (`atmos_plate.frag`) grades the still at
1080p only when the weather, focus or day/night mix changes (cloud and rain desaturate and darken,
fog veils, snow lifts, lightning flashes the sky), replaces the day still's overcast sky with a live
blue one when it is clear outside (and tints the water to match), and shades under the dock and
behind the clock for legibility. The final pass samples that cache once per pixel, refracted through
the rain on the glass, with the detail pass's rain, snow and bolt added over it; the moon draws only
where the night mask shows open sky, stars and seasonal motes are left out over a photograph. Measured
on the BRAVIA: day and night, clear, rain, storm and snow all 59.9-60 fps, p95 17.4-18.8 ms.
Remotif Signature and Window Seat use `city`; Night Drive uses `neon`. Previews (`remotif_shader_weather`, `remotif_shader_daylight`) also set the greeting and the
current-weather glyph so the whole Home reads as the previewed time and weather; widgets restart
when a preview changes. `shade: {"x": px, "y": px}`
(1920x1080 design space) moves the legibility shade behind the design's clock; the default sits
behind a top-left clock.

The layer is a `SurfaceView`: its buffer is composited by the system behind the window, so a new sky
frame never makes the app recomposite the widgets. With a TextureView every shader frame redrew the
whole window through the app's renderer (measured: Signature 51 fps, UI median 42 ms per frame); with
the SurfaceView the UI draws nothing between changes and the sky runs at the shader's own rate. The
design background view is hidden while the shader runs (it is fully covered), and only `image` panels
clip to their rounded outline. Weather icons are static unless the widget sets
`props.animateIcons: true` (Designer: “Animate weather icon”; Motif sets the same property only on
request); Android's animator scale of 0 always keeps them still. With animation enabled the icon
plays one cycle every 20 s instead of
looping, so the window is not repainted continuously.

Two `Settings.Global` keys audition a look and are never written by designs:
`remotif_shader_weather` = clear | partly | cloudy | fog | drizzle | rain | snow | storm | hail |
windy | hurricane, and `remotif_shader_daylight` = day | dusk | night. Delete them to return to live.

### Glitch filter

The glitch pass draws the blob scene into a 640×360 offscreen texture, then samples that texture through the ported component: multi-scale horizontal band displacement, a 4-column block shift, mirrored bands, a red/blue channel split around the g-band, neon or SMPTE block fills and scanlines confined to the distorted bands. It sits **behind** every native widget view, so text, icons and panels are never displaced — only the background tears.

The port keeps the component's geometry and hashes verbatim. Three things are adapted, and each is marked in `glitch.frag`: the burst schedule is the launcher's envelope instead of the component's hash clock; the child-texture gather becomes three taps into the offscreen scene; and active bands get a small exposure step (plus a whole-frame lift across the burst) because a displaced soft aurora is otherwise almost invisible, where the component expects detailed child content. `hash11` uses the component's integer bitcast hash under ES 3 and a sin-fract hash under the ES 2 fallback.

Timing is deliberately not the component's own hash clock. The launcher schedules one short burst every `intervalMs` (±15% jitter, never closer than 3 s) with a ~20 ms attack and an exponential decay across `burstMs`, so the TV shows an occasional tear rather than continuous strobing. Each burst picks a new seed, so two bursts never tear the same way. `reducedMotion: true`, `Settings.Global remotif_shader_motion=reduce` or an animator duration scale of 0 disables bursts entirely — the glitch program and framebuffer are never created, and the blob keeps its slow drift; there is no slowed-down glitch mode.

### Rendering, fallback and settings

```text
design "shader" object
   └─ ShaderConfig (parse + clamp)
        └─ ShaderBackdrop: TextureView + dedicated EGL thread (ES 3, ES 2 fallback)
             └─ ShaderRenderer
                  ├─ blob pass  → window surface   (name "blob", or glitch fallback)
                  └─ blob pass  → 640×360 FBO texture → glitch pass → window surface
```

The launcher renders the scene at 640×360 and upscales once; native widget text stays at panel resolution. Glitch costs one extra 640×360 pass and one RGBA texture. Every pass owns its own framebuffer, viewport and scissor state, and the final composite covers the real EGL destination size instead of assuming 640×360: TextureView can re-create its layer at the view size (as observed on screen off/on, without an `onSurfaceTextureSizeChanged` callback), so the EGL thread reads `eglQuerySurface` every frame and the layer re-asserts its 640×360 producer buffer on attach, resize, resume and after a detected destination change. If GLES 2 is missing, the program or the glitch framebuffer fails to build, or the view is detached, the layer removes itself and the design's declared gradient remains — that gradient is the required fallback for every shader design, not an optional nicety. A glitch failure alone only drops back to the direct blob draw. Two live settings apply without rebuilding: `Settings.Global remotif_shader_motion` = `full` or `reduce` overrides `reducedMotion`, and Android's animator duration scale of 0 also reduces motion. Reduced motion slows the shader clock to 16% and disables the focus parallax nudge. The layer pauses when Home or the screensaver stops and releases its EGL context, programs, buffer and framebuffer on detach, and only the GL thread that owns the context tears EGL down.


### Porting a shaders.com component

Components are published at [shaders.com/docs/components](https://shaders.com/docs/components) and their GLSL lives in the [source repository](https://github.com/shader-effects-inc/shaders): the component definition in `packages/core/src/shaders/<Name>/index.ts` and its shader graph in `packages/core/src/std/effects/*.ts` and `packages/core/src/gpu/kit/*.ts`. Port the geometry and hashes, keep GLSL ES 1.00 compatibility (`common.glsl` supplies `VIN`/`FRAGCOLOR`/`TEX` for the ES 3 and ES 2 paths), add a `ShaderConfig` field block with clamps, and give the design a gradient fallback. See [MCP design authoring](mcp.md#launcher-designs-home-5) for the agent workflow.

The Shaders MCP is not a shortcut for this. `npx shaders@latest install-mcp -a opencode -y` writes a project `opencode.json` with a remote `https://shaders.com/mcp` server, but the endpoint answers an unauthenticated `initialize` with `401 Unauthorized` (`WWW-Authenticate: Bearer`, Clerk OAuth) and a running agent session does not gain its tools without a sign-in and restart. Read the public component source and port it by hand; that is how **Blob** and **Glitch** were added.



## Widgets

Each type has a spec in `schema/widgets/<type>.json`. Props marked † exist on older specs.

| type | props | renders |
| --- | --- | --- |
| `clock` | `format`† `12h`/`24h`, `showSeconds`†, `showDate`†, `face`: `digital` \| `flip` \| `analog` \| `words` \| `stacked`, `showMeridiem` | `flip`: split-flap cards that flip on change. `analog`: drawn hands/ticks in `color`/`accent`. `words`: “IT IS TWENTY PAST TEN” with lit words in `color`, unlit in `muted`. `stacked`: hours over minutes. |
| `date` | `pattern` (java.time pattern, default `EEEE d MMMM`) | formatted date |
| `greeting` | `morning`, `afternoon`, `evening`, `night`, `name` (strings) | time-of-day greeting, followed by ", name" when `name` is set (the TV's *Your name* option sets it) |
| `text` | `text`†, `maxLines` | static text; `{weekday}`, `{date}`, `{place}`, `{dayOfYear}`, `{year}`, `{week}` placeholders |
| `image` | `src`† (source id, https URL, or `brand:mark`), `fit`†, `scrim`†, `duotone`, `grayscale` | framed image; `brand:mark` draws the approved Remotif mark bundled as a vector (`res/drawable/brand_mark.xml`, generated by `brand/generate.py`), sharp at any size and without network |
| `caption` | `source` (source id), `showCredit` | title + credit of the source's current image |
| `dock` | `apps`† (package ids), `showAll`, `limit`, `iconSize`†, `showLabels`†, `spacing`†, `tileStyle`, `columns`, `bodyOpacity` (0.2–1, default 1), `backdropBlur` (0–32 canvas px, default 0, API 31+) | focusable row/grid of chosen apps; a translucent body reveals a genuine blurred snapshot of the background behind the card, while titles/icons/art stay opaque |
| `applist` | `tileStyle`, `columns`, `rows`, `spacing` (the visible edge-to-edge gap between neighbouring tiles, in canvas units; with `shard` tiles between the slanted edges: the cards nest; card width is unchanged, so this one value moves tiles closer or farther), `endPadding`, `iconFrame` (`shard`: keyline box around the icon at the card foot, default off), `showLabels`, `pinned[]`, `exclude[]`, `limit`, `bodyOpacity` (0.2–1, default 1), `backdropBlur` (0–32 canvas px, default 0, API 31+) | all launchable TV apps, scrolls; `pinned` package ids lead in their listed order, the rest follow alphabetically; in a horizontal carousel `endPadding` (canvas units) is room kept after the last tile when the end is reached, so a rect that runs past the screen (or a pose that enlarges its far side) still brings the last tile fully into view |
| `system` | `items` (`search`, `inputs`, `network`, `settings`), `style` `pill` \| `text` \| `icon` | focusable actions; `search` opens the Remotif panel (search apps and actions, TV facts and storage) |
| `weather` | `style` `large` \| `compact` \| `line` \| `glyph`, `showHighLow`, `showPlace`, `icons` `glyph` \| `meteocons-fill` \| `meteocons-line`, `animateIcons` bool (default false), optional `location` object | Open-Meteo current conditions; `meteocons-*` draws the [Meteocons](https://github.com/basmilius/meteocons) icon (MIT, Lottie), static unless `animateIcons` is true; `location` overrides the place for this widget only |
| `forecast` | `days` (3–7), `style` `columns` \| `rows` \| `bars`, `icons` (as `weather`) | Open-Meteo daily forecast; day icons hold a still frame so a row costs nothing per frame |
| `quote` | `text`†, `attribution`† | quotation |
| `divider` | `orientation`, `thickness` | rule in `color` |
| `worldclock` | `zones` (strings `"Label=Area/City"`, IANA zone ids), `style` `row` \| `stack` \| `board`, `format` | times in other zones |
| `moon` | `style` `disc` \| `line`, `showName`, `showIllumination`, `artwork` `flat` \| `nasa_nearside` \| `nasa_hourly` | locally computed moon phase, or the hourly NASA model when `nasa_hourly` is set |
| `sun` | `style` `arc` \| `line` | sunrise, sunset, daylight left (local NOAA calc at `location`) |
| `onthisday` | `count`, `rotateSeconds`, `showYear` | Wikipedia “On this day” selected events (`api.wikimedia.org/feed/v1/wikipedia/en/onthisday/selected/MM/DD`) |
| `headlines` | `source` `hackernews` \| `rss`, `url`, `list` `top` \| `best` \| `new` \| `ask` \| `show`, `count`, `rotateSeconds`, `style` `list` \| `lead` \| `ticker`, `label`, `labelSlant` | a Hacker News story list (Firebase API) or an RSS/Atom feed; an item's `<source>` (Google News) is shown as its publisher and dropped from the title. `ticker` crawls continuously past the `label` chip; `labelSlant` (0–0.6) makes the chip a slanted plate the strip's height, its foot shifted by that share of its height |
| `quakes` | `minMagnitude`, `count`, `style` `list` \| `ticker` | USGS past-day earthquakes GeoJSON |
| `iss` | `style` `map` \| `readout`, `trail` (minutes) | ISS live position (`api.wheretheiss.at/v1/satellites/25544`), lat/long grid, ground-track trail |
| `calendar` | `startOfWeek` `monday` \| `sunday`, `showWeekNumbers` | month grid, today in `accent`; selects into the native Today window (launcher 24+) with a navigable month, selected-day agenda and upcoming events from the desktop's read-only Google Calendar snapshot |
| `hardware` | `metrics` (ordered keys), `hidden`, `labels`, `colors`, `units`, `warnings`, `criticals` (parallel lists), `chartStyle` `filled` \| `bars`, `grouping` `pairs` \| `metrics`, `temperatureScale` `standard` \| `wide` \| `narrow`, `showGrid`, `animationMs` (0–2000), `refreshSeconds` (1–2), `historySeconds` (0–240, at most 120 samples) | bounded CPU/GPU temperature and utilization plus RAM from the computer running Remotif; utilization stays on a fixed 0–100 scale and temperature on the chosen stable scale. No TV hardware, command or synthetic zero. Missing/permission/unsupported/stale states stay explicit. Launcher 26+. |
| `progress` | `kind` `day` \| `week` \| `month` \| `year`, `style` `ring` \| `bar` \| `dots` \| `percent`, `label` | how far through the period |
| `spectrum` | `enabled` (default false), `bands` 4–32, `sensitivity` 0.25–4, `smoothing` 0–0.95, `style` `bars` \| `mirror` \| `radial`, `colors[]`, `glow` 0–1, `showState`, `animate` | output-mix FFT/envelope from the shared native Visualizer, never the microphone. Off until the person grants `RECORD_AUDIO` in Remotif settings; denied, unavailable, waiting and quiet/paused states stay visible. Reduced motion disables smoothing/glow. Launcher 5.36+. |
| `shape` | `kind` `circle` \| `square` \| `semicircle` \| `quarter` \| `triangle` \| `ring` \| `line` \| `arc`, `rotation`, `fill` (color) | decorative geometry |
| `canvas` | `fps`, `vars`, `data`, `draw` | a widget defined entirely in the document: see [Canvas widgets](#canvas-widgets). Draws on the TV; the desktop Designer shows a placeholder |

`bodyOpacity` and `backdropBlur` are app-card glass controls for `dock` and `applist`. The launcher captures one shared, low-resolution snapshot of the background layer (the shader SurfaceView or backdrop view, plus any canvas marked `props.backdrop: true`, never the cards or foreground UI) and reuses it for every card; it never captures per card or blurs the cards into themselves. Mark a background decoration canvas—such as an animated globe—with `backdrop: true` so its moving grid is included. API 31+ uses a cached GPU `RenderEffect` blur; older devices keep the authored body opacity without claiming a blur. Labels, icons and key art remain fully opaque, and the blur is clipped to the card's own rounded or slanted path. Defaults preserve the existing opaque appearance.

`dock.apps: []` means "this TV's dock": the launcher uses `remotif_home.dock` when set, otherwise
the compiled `dock_apps`. Built-in designs ship with an empty list so they keep each person's apps;
the Designer can pin an explicit list. `showAll: true` on a dock uses every launchable TV app
instead of the explicit list or this TV's dock. A dock is not scrollable, so it draws the tiles that
fit its rect; use an `applist` widget for a scrolling list of every app. Uninstalled packages are
skipped silently.

`limit: 0` means no cap; a positive `limit` keeps the first N tiles of the dock or app list.
`applist.exclude` lists package ids to leave out of the app list (the older `hidden` member is
still honoured by the launcher). The Designer lists the selected TV's launchable apps with
include checkboxes, a live count and arrow reordering for the dock.

The picker keeps unticked apps selectable after an explicit dock list is started.
Its bounded list scrolls independently; at its top/bottom edge, further wheel
movement scrolls the inspector. Filtering resets the list position. These desktop
interactions and Save/reopen have a guarded native regression workflow;
the workflow uses isolated data and does not apply a design to the TV.

### Canvas widgets

`type: "canvas"` is how a design (or an agent through the MCP) **creates a widget type that does not exist yet**,
with no app update: a small drawing language with an expression engine and live JSON, executed by the launcher
every frame. Gauges, charts, sparklines, radars, trackers, countdowns, custom clocks and scoreboards are all
expressible. The language is pure data (no scripts, loops without bounds, I/O or user functions), so a design
stays a document that can be reviewed, linted and applied safely.

```jsonc
{ "id": "temp", "type": "canvas", "rect": {"x": 0, "y": 0, "w": 420, "h": 160}, "z": 10,
  "props": {
    "fps": 30,                                   // 0..60 redraws/second; 0 = once a second (clock-like)
    "data": { "wx": { "url": "https://api.open-meteo.com/v1/forecast?...&hourly=temperature_2m",
                      "every": 900, "path": "hourly.temperature_2m" } },
    "vars": { "lo": "=minOf(data.wx)", "hi": "=maxOf(data.wx)" },
    "draw": [
      { "op": "text", "text": "='NOW '+fmt(at(data.wx,0),0)+'°'", "x": 0, "y": 28, "size": 28, "fill": "text" },
      { "op": "path", "stroke": "accent", "sw": 3, "blur": 4, "do": [
          { "op": "repeat", "n": "=len(data.wx)", "as": "i", "do": [
              { "op": "if", "when": "i==0", "do": [{"op":"M","x":0,"y":"=h-map(data.wx[0],lo,hi,8,h-50)"}],
                "else": [{"op":"L","x":"=i*w/(len(data.wx)-1)","y":"=h-map(data.wx[i],lo,hi,8,h-50)"}] } ] } ] } ] } }
```

**Coordinates** are canvas units relative to the widget's top-left; `w` and `h` are its size. **Fields.** Numeric
fields (`x`, `w`, `r`, `n`, `from`, `rot`, ...) take a number or an expression string. Colour and text fields
(`fill`, `stroke`, `text`, `font`, `align`, ...) take a literal (a theme colour token, `#RRGGBB[AA]`, plain text)
unless the string starts with `=`, which makes the rest an expression; `=` is also accepted on numeric fields.

**Ops** (`draw` is executed in order, every frame):

| op | fields |
| --- | --- |
| `rect` / `oval` | `x y w h` (`r` rounds a rect), `fill stroke sw alpha blur` |
| `circle` | `cx cy r`, `fill stroke sw alpha blur` |
| `arc` | `cx cy r from to` (degrees, 0 = right, clockwise), `cap`, `fill` (a pie) `stroke sw alpha blur` |
| `line` | `x1 y1 x2 y2`, `stroke sw cap alpha blur` |
| `path` | `do`: `M x y`, `L x y`, `Q x1 y1 x y`, `C x1 y1 x2 y2 x y`, `Z` (and `repeat`, `if`, `let`), `fill stroke sw alpha blur` |
| `text` | `text x y`, `size font align baseline maxw` (`maxw` shrinks to fit), `fill alpha blur` |
| `group` | `do`, `tx ty rot sx sy px py` (pivot), `alpha`, `clip [x,y,w,h]` |
| `repeat` | `n` (max 4000), `as` (default `i`), `do` |
| `if` | `when`, `do`, `else` |
| `let` | `name value`: binds a variable for the ops after it in the same list |

`fill`/`stroke` also take gradients: `{"linear":[x1,y1,x2,y2],"stops":[[0,c],[1,c]]}` or `{"radial":[cx,cy,r],"stops":[...]}`.
`blur` is a glow radius in canvas units.

**Variables.** `w h t dt frame pi tau now hour minute second ms day month year weekday doy dayProgress yearProgress data`
plus your `vars` and loop variables. Each `data` source is read as `data.<id>` (e.g. `data.wx`, `at(data.gh,0)`); a bare id is an unknown name. `t` is seconds since the widget started; `ms` is the current second with its fraction (0 to 60; `fract(ms)` is the part of a second).
**Operators:** `+ - * / % == != < <= > >= && || !` and `a ? b : c`; `+` joins text when either side is text; member access
`data.a.b`, indexing `rows[2]`, `.length`. **Functions** (48, defined in `schema/canvas/functions.json`): math (`abs floor
ceil round sqrt pow sin cos tan atan2 clamp lerp map smoothstep mod fract hash noise`), text (`str num len upper lower
substr fmt pad shorten clock`), arrays (`sum avg maxOf minOf at`) and colours (`rgba hsl mixc alpha`, which return colour
strings).

**Data.** `props.data` maps an id to `{url, every, path?}` (up to six) or an inline `{value}`. The URL must be HTTPS on a
**public host**: the launcher refuses private, loopback and link-local addresses and re-checks every redirect, for every
design fetch, so a design can never probe this TV's network. `every` is 5 to 86400 seconds; `path` picks inside the response
(`hourly.temperature_2m`, `items[0]`). The last good copy is kept when a fetch fails. Responses are capped at 4 MiB. Refreshes are conditional: the launcher sends the cached copy's `ETag` as `If-None-Match`, and a `304` keeps that copy (on GitHub it does not count against the hourly limit), so a short `every` stays cheap.

**Performance.** Ops whose values cannot change between frames (nothing they read depends on time, data or a
loop index) are recorded once and replayed, so a widget pays per frame only for what moves; widgets at the
same `fps` redraw on the same vsync. A moving op with `blur` gets a halo of widening strokes instead of a
per-frame mask. Keep continuously animated widgets few and close together (the screen repaints the box
around everything that moved) and use `fps: 0` for anything that changes at most once a second.

**Limits.** 600 ops per widget, nested 8 deep, 20 000 ops executed per frame, 2 000 characters per expression. A program
with an error still draws the ops that parsed.

**Validation and feedback.** `tvadb::canvas` (Rust) mirrors the launcher's `Expr`/`CanvasProgram` (Java); both run
`schema/fixtures/canvas/expressions.json` and share `schema/canvas/functions.json`. `preview_design` lists every error with
its field path (`draw[3].rect.w: unknown function nope`, `unknown name "hh"`) before anything is applied. After applying,
`read_shader_diagnostics` returns `widgets.<id>` (`ok`, `errors`, `ops` and each data source's last fetch) from the TV's
`files/diagnostics/widgets.json`, and `capture_screen` shows the result. The built-in **Canvas Lab** is a worked example of six
new widgets (a day gauge, a live USGS seismograph, a radar, a binary clock, ISS telemetry and an orrery clock).

### App tile styles (`dock.tileStyle`, `applist.tileStyle`)

`banner` (TV banner art, the v4 look), `icon` (app icon + optional label), `circle` (icon in a
circular plate), `text` (label only, in `font`), `index` (label · leader dots · number, like a
contents page), `row` (full-width board row: index, label, status), `swatch` (solid color square
from `palette` (color tokens, cycled) or, when `palette` is empty, the app's dominant banner color,
with the label set in `font`), `poster` (tall 2:3 tile; a landscape banner is fitted whole across the middle over its own backdrop colour, so logos are never cut).

`shard` is a slanted game-menu card standing on a mirror floor (the lower fifth of the tile is its
reflection): banner art dissolving into a body colour (`palette`, cycled, else the app colour), the name in
`font`, `tileCaption` under it in `font2`/`muted` (`{n}` is the two-digit index), the icon in a keyline box and
an `accent` triangle with the index. Glow and outline focus follow the slant; the card grows from its foot.

`applist.orientation: "horizontal"` makes a carousel: one row of every app, `columns` tiles visible (default 4),
gliding sideways and keeping focus in the second slot; cards leave at the rect's edges with a fade, and the
top 7% of the rect is headroom for the focused card to grow.

`columns: 0` means "fit": as many equal tiles as fit the rect in one row (dock) or 5 (applist).
`applist.rows: 0` means as many rows as fit; the list scrolls to keep focus visible. `row` tiles show
`NN` index, label, and a right-aligned status (`READY`; `ON SCREEN` for the app that was last in
front).

### Data rules

* All network reads are HTTPS, off the main thread, timeout 10 s, cached in the app's files dir
  with the last good value shown on failure. No API keys, accounts or credentials.
* A data widget with no data yet shows a quiet placeholder for ≤ 10 s, then collapses (no
  permanent “Loading…”, no blank card).
* Refresh: weather/forecast 30 min, headlines 15 min, onthisday 6 h, quakes 10 min, iss 10 s,
  wikimedia/nasa per source interval.

## Focus

Focusable widgets: `dock`, `applist`, `system`, plus every widget that opens a detail window (see
below), which becomes a focusable card with the design's own focus look. D-pad moves within a widget
first; at its edge, `focus.overrides` then geometric search (`launcher/core` `FocusEngine`) choose the
next widget. A scope (`focusScope`) at its edge along its own axis lets focus out to the nearest card
only (LEFT from a carousel's first tile reaches Conditions), never to another scope.
`focus.initial` names the widget focused on resume (default: first `dock`). With `focus.rest: true`
Home opens (boot, Home button, back from an app) with nothing focused, every tile at rest; the first
D-pad key (or OK) only focuses: the tile left last, else `focus.initial`. Back does nothing on
Home. OK launches the focused app/action.

## Detail windows

Info widgets are cards: OK opens a window themed from the design, with a transition; Back plays it in
reverse and gives focus back to the card. Every design gets this with defaults; nothing is
Meridian-specific. `read_design` `reference.detail` is the authoritative field list.

- **Which widgets:** root `detail.widgets` (ids), else every visible `weather`, `forecast`, `radar`,
  `sun`, `moon`, `calendar` and `worldclock` widget. `detail.enabled: false` turns it all off. A widget's own
  `detail.open` opts out (`false`) or in (`true`).
- **Content:** `weather` and `forecast` open the Conditions window (`detail.kind: weather`): current
  temperature, condition, feels-like, high/low and place; rain chance, wind with direction and gusts,
  humidity, UV with its word and the day's max, pressure, sunrise, sunset with day length, moon phase;
  a 24-hour curve with rain bars; 7 days with icons, hi/lo range bars and rain chance. One Open-Meteo
  request (current, hourly, daily), cached 10 minutes and single-flight, following the TV's °F/°C; the
  data and icons are prefetched when the card gains focus. `detail.sections` picks and orders `now`,
  `details`, `hourly`, `daily` (forecast defaults to `daily, hourly, details`).
  A `moon` widget opens the Dial-A-Moon window (`detail.kind: moon`): the NASA SVS hourly image and
  that frame's own validated model values — phase name and illumination; Earth distance, lunar age
  and angular diameter; libration and orientation (sub-Earth and subsolar lon/lat, bright-limb angle,
  J2000 RA/Dec); source, frame UTC and local time, and a quiet fresh/cached/stale/fallback state.
  `detail.sections` picks and orders `overview`, `orbit`, `orientation`, `source` (default all four).
  When the model is unavailable, bundled near-side artwork with the local phase is labeled. Up/Down
  and Page Up/Page Down scroll. One hourly fetch/cache is shared with the widget; no rise/set,
  next new/full or visibility prediction is invented.
  A `calendar` widget opens the Today window (`detail.kind: calendar`): selected date, a navigable
  month (D-pad day/week, Page Up/Down month), the selected day's agenda and the next upcoming events.
  `detail.sections` picks and orders `month`, `agenda`, `upcoming`. Events come from the desktop's
  explicit read-only Google Calendar connection; multiple calendars, all-day events and time zones
  are handled by the desktop and TV clock preference. Connection states are explicit:
  `setup_required`, `disconnected`, `connecting`, `fresh`, `empty`, `stale` and `error`. No OAuth
  token, refresh token, iCal URL or calendar address is ever placed in the design document. Back
  closes the window.
  An **existing `canvas` card** can opt into the same Today window without changing its drawing:
  set that widget's `detail` to `{"kind":"calendar","open":true,"title":"Today","sections":[...]}`.
  This preserves the canvas visually and makes the whole card selectable; launcher versionCode 25
  or later is required, and preview/apply reject it on older launchers. The `radar` widget opens
  its native playback window instead. Every other widget opens `generic`: the widget itself,
  enlarged in the window.
- **Window** (`detail.window`): `rect`, `shape` `rect`|`slant` with `slant`, `radius`, `background`,
  `opacity`, `border`, `borderWidth`, `accent`, `text`, `muted`, `font`, `font2`, `fontNum`, `header`
  `plain`|`tag`|`none`, `tagColor`, `tagInk`, `accentBar`, `padding`, `tiltY`, `tiltX`. Unset values
  come from the opened widget's style and the theme; the default background is the first theme glass,
  panel, surface, ground, bg or ink token that contrasts with the text.
- **Transition** (`detail.transition`): `type` `shatter`|`fade`|`zoom` (default)|`slide`|`flip`|
  `dissolve`|`none`, `durationMs` (120–3000), `closeMs`, `easing`, `flash`/`flashMs`/`flashOpacity`,
  `shards`, `burst`, `spin`, `shardGrowth`, `camera {dolly, tilt}`, `dim`, `blur`, `from`, `windowAt`,
  `startScale`, `startTilt`, `enabled`. Shatter reuses the launch-shatter shard engine (`Shards`).
- **Card shape:** a widget's `card.outline` (3–16 canvas points relative to its rect) gives the card's
  real outline when the design paints the panel elsewhere; the focus ring, sheen, shatter and the dark
  hole follow it. When one widget paints several cards (Today above Conditions on the same `canvas`),
  `card.focus` (the same format) is the interactive card and wins over `card.outline`; it lets the
  focus target wrap only that card and it grows with the widget's own drawing. A `card.outline` card
  is painted elsewhere, so focus does not apply its scale to that ring: it stays on the painted card
  even when another widget owns it.

Everything is set with `preview_edit_design` (`{path:"/detail/transition/type", set:"shatter"}`,
`{widget:"wx", field:"card.outline", set:[...]}`) and linted by `preview_design`.

Performance contract: GPU only, no per-frame bitmap work. The Home (quarter size, box-blurred once
off the main thread) and the card's texture are copied while a card is focused (200 ms after it gains
focus, kept fresh every 45 s), so OK starts the transition on the very next frame: about 25–40 ms
from the key to the first animated frame on the BRAVIA (it was 230–310 ms, up to 650 ms while the
weather loaded, when the copies, the blur and the data were awaited first). Without a fresh copy (OK
within 200 ms of focusing) they are taken at OK, which blocks about 45 ms, and the blur, shards and
data join as they arrive. The window does not wait for data; it fills in when the weather arrives,
and its layer is built while it is still invisible. The timeline runs in real time (not scaled by the
TV animator scale). Once the blurred copy covers the Home the live surface is hidden, so a settled
window costs almost nothing; everything is released on close or when focus leaves the card.
Measured on the BRAVIA: 59–62 fps through a Meridian shatter and ~1 MB PSS change over 12 open/close
cycles. `RemotifDetail` logs `first frame <ms> after OK` for every open.

## UI sounds

A design's root `sounds` object gives Home sounds: `focus` (the d-pad moves focus; held keys tick at
most every 45 ms; restores and refocusing are silent), `select` (OK on anything), `launch` (an app
starts, after `select`), `open` (a detail window's transition starts), `close` (Back closes it) and
`toggle` (a value changes in the Remotif panel's options). `read_design` `reference.sounds` is the
authoritative field list.

```json
"sounds": {"enabled": true, "volume": 0.55, "set": "default",
           "events": {"focus": {"preset": "softtick", "gain": 0.17}, "open": "shatter", "toggle": "none"}}
```

- A design **without** `sounds` is silent unless the TV's *UI sounds* option is On, which plays the
  default set; Off silences every design. *Sound volume* replaces the design's `volume` (default 0.6).
- Each event is a preset name, `"none"`, or a recipe object (optionally starting from `preset`):
  `wave` `sine|triangle|square|noise|glass`, `pitch`/`pitchEnd` (Hz sweep), `ms`, `attackMs`, `gain`,
  `bright`/`brightEnd` (noise brightness), `grains` (glass pings), `echo`, and up to 6 `layers`.
  Presets: `tick`, `softtick`, `click`, `crisp`, `pop`, `blip`, `thud`, `chime`, `whoosh`,
  `whooshdown`, `shatter`. The default set is focus `tick`, select `click`, launch `whoosh`, open
  `shatter`, close `whooshdown`, toggle `blip`. `set: "none"` leaves unnamed events silent.
- **Recorded sounds:** a recipe with `file` plays a staged sound instead of synthesizing:
  `{"file": "chime-1.wav", "preset": "crisp", "gain": 0.6}`. Stage it first with `stage_media`
  (`.wav` PCM or float, mono or stereo, 8–48 kHz; `.ogg`; `.mp3`; at most 512 KiB and 3 s; the WAV
  header and length are checked, OGG and MP3 lengths with ffprobe when installed). `gain` (0–1, default
  1) scales the file. When the file is not on the TV (never staged, deleted, invalid name, over the
  size limit) the event plays the recipe's other fields, here `crisp`, or the default set's sound
  for that event when there are none, and logs `RemotifSound: sound file … is not staged`;
  `preview_design` warns about it. Replacing the file on the TV reloads the set on the next sound.
- **Sources:** the default set and the presets are synthesized on the TV by Remotif's own code
  (`UiSounds.java`); no audio ships with Remotif. Staged files are whatever the design's author
  supplies, so record their license in the design's `meta`.
- Rendering: each distinct recipe is rendered once, off the main thread, to a 16-bit 44.1 kHz mono WAV
  in the app cache. The set is preloaded into one `SoundPool` (4 streams, a few hundred KB) on the
  sonification stream, so the TV's volume and mute apply; a muted TV skips playback
  (`RemotifSound: muted`). Every play is logged as `RemotifSound: play <event> vol=… stream=…`
  (`play <event> (file)` for a staged file).
- MCP: set sounds with `preview_edit_design` (`{path:"/sounds/events/open", set:{...}}`) and hear one
  first with `preview_sound {sound}` (a preset, a recipe, or `{file}`) or `preview_sound {event}`,
  which changes nothing. `list_media` shows staged sounds (`kind: "sound"`) and `delete_media`
  removes one.

## Screensaver

**TV widget options.** The Remotif panel's *Widget options* card keeps a few data choices on the TV
in `Settings.Global remotif_tv_options` (one compact JSON object) and applies them on top of any design,
only for keys that are set (an unset key, *Design* in the panel, keeps the design's value): `name`, the
greeting's name (*Your name*; Android does not let an app read the TV profile's name; an empty one shows
just the greeting, unset keeps the design's `greeting.name`), `units` (`fahrenheit`|`celsius`, overrides
the place's `units`), `clock` (`12h`|`24h`, `format` on `clock`, `sun` and `worldclock`), `news` (what
`headlines` reads: Google News public RSS `gnews-top|nation|world|business|technology|science|local`,
local for `newsPlace` or else the weather place, or a Hacker News list `hn-top|best|new|ask|show`),
`newsPlace`, and for a canvas data URL on `https://api.github.com/users/<user>/…` the `githubUser` and
`githubEvery` (60, 120, 300 or 900 s), `sounds` (`on`|`off`, *UI sounds*; unset follows the design) and
`soundVolume` (25, 50, 75 or 100 %, *Sound volume*; replaces the design's `sounds.volume`). Agents read them with MCP `read_widget_options` and change them
with `preview_widget_options` + `apply_widget_options` (native *Confirm options*; null resets a key).
Home re-renders as soon as the setting changes; the screensaver reads them each time it starts. The
weather place itself is the live Home layout's `weather` (`read_home` / `preview_home`).

When a design is active, the dream renders `surfaces.screensaver` (non-interactive) with the same
renderer; if the design has no screensaver surface it uses its home background and clock only.

## Desktop backend, backups and MCP

`editor/crates/remotif-live/src/design.rs` owns the shared design transport, validation and exact
backups; `editor/crates/tvapp/src/design_home.rs` binds it to the desktop's native ADB transport for
the Designer and MCP. Shared limits and the built-in id list live in `editor/crates/tvadb/src/design.rs`.

* **Validation.** A document must load with `tvcore::doc::load_document`, use `schemaVersion` 1,
  and contain `surfaces.home`. There is no total-byte cap; the desktop writes the compact JSON as
  generation-scoped lowercase-hex chunks plus a hash manifest. Decoding applies the same checks, so
  a value the launcher would ignore is reported as no active design.
* **Gating.** Apply and Clear require the installed `dev.remotif.launcher` `versionCode >= 5`
  (read from `dumpsys package`) and refuse otherwise: "Update Remotif Home to version 5 to use
  designs. Nothing was changed." Undo is always allowed because it only restores earlier settings.
* **Device binding.** Each plan records the physical owner (user 0, serial, manufacturer, model)
  and the exact current `remotif_design` and `secure screensaver_components`. Confirmation re-reads
  both and refuses if the TV, the settings or the saved backup changed since review.
* **Exact backup.** Before the first write, the desktop saves
  `%APPDATA%/Remotif/live-recovery-v1/<device>/design-home.json` with the original document (or
  `null` for absent) and `screensaver_components`. Later applies keep that original. The states
  Remotif wrote are stored as SHA-256 fingerprints. If either setting was changed outside Remotif,
  **Undo** of the older backup is refused so that change is preserved. A new **Apply** or **Clear**
  is still allowed: it takes the TV's current design and screensaver as the new exact baseline, so
  its Undo restores that state.
* **Writes.** Apply writes a pending marker, the new generation's chunks, verifies them, updates
  the legacy mirror while it fits, then publishes `remotif_design.meta` last and sets
  `screensaver_components = dev.remotif.launcher/com.gathin.tvhome.TvHomeDream`. It then deletes the
  previous/pending generations. Clear deletes every declared generation, the pending marker, the
  manifest and the legacy key and leaves the screensaver as it is. Undo restores the exact previous
  document through the same path, then deletes the backup. `remotif_home` is never changed. Each
  write is reassembled and hash-verified before success, then the TV is woken and Remotif Home
  opened.
* **Long values.** No `settings put` receives the whole document. The desktop pushes one chunk at a
  time to `/data/local/tmp/remotif-design.hex`, runs
  `settings put global remotif_design.<generation>.<n> "$(cat /data/local/tmp/remotif-design.hex)"`,
  removes the file, and writes `remotif_design.meta` last with the version, generation, chunk count,
  byte length and SHA-256. Each on-device argument is at most 24 576 hex characters, well below the
  Linux and Binder limits. There is no total-document argument; the whole document is assembled and
  verified on the TV.

The Designer's own Apply, Return to classic Home and Undo buttons are the person's confirmation
and write directly. Apply is revision-guarded: it reads the selected TV's current document again
and refuses to write a desktop draft or saved design if the TV changed since this page last read it.
The page must refresh first, so app startup, a stale draft or an old saved design cannot silently
replace newer MCP work. MCP tools always go through native review in Remotif:

| Tool | Behaviour |
| --- | --- |
| `read_design` | Discovery (`design` object below), the active document, built-in catalog with `meta`, and a compact authoring reference (canvas, widget types, fonts, motion, sources, limits). No writes. The 64 KiB MCP envelope is the remaining message bound: `read_design` drops its reference and then its catalog before it omits a document that cannot fit the message. |
| `preview_design` | Exactly one of `design` (built-in id) or `document` (full JSON object). Validates against the selected TV and returns `plan_id`, `design` meta and `summary`. No writes. |
| `apply_design` | `plan_id` only. Shows the native **Review launcher design** panel; only **Confirm design** writes. |
| `undo_design` | Native review of the exact saved backup for this physical TV. |
| `clear_design` | Native review of returning to the classic Home (removes `remotif_design`). |
| `list_saved_designs`, `save_design`, `apply_saved_design`, `delete_saved_design` | Named saved designs on the TV and desktop; save and delete wait for native **Confirm save/delete**, apply goes through the normal design review. See [MCP](mcp.md#saved-designs). |

The phone bridge (`remotifd`) exposes the same engine to Motif without a second design path:
`POST /motif/designs/edit` and `POST /motif/designs/create` build a system prompt from the bridge's
own active document plus `tvadb::design::reference()`, ask a local-ai-kit model for one JSON
document, validate it with `remotif-live::design::encode` and return a real preview `plan_id`
(writes nothing). Edits force the active `meta.id`/`meta.name`; creations get a fresh phone-safe id
and are saved in the phone's Designs after apply. The phone's **Apply to TV** is the confirmation and
the exact device-bound backup still governs Undo. The model never applies.

`read_home`, `read_setup` and `read_design` report:

```jsonc
"design": { "supported": true, "installed": true, "launcher_version": 5, "min_launcher_version": 5,
            "active": { "id": "ma", "name": "Ma", … } /* or null */,
            "built_in": ["remotif-signature", "almanac", "…", "neon-glass"] /* all 18, in gallery order */,
            "undo_available": false }
```

`read_home` adds the capability string `design_documents` and `theme_document_renderer: true`
only when version 5 or later is installed. A v4 TV reports its unchanged static Home contract.


## Local AI Kit / OriginLM usage source (launcher versionCode 15+)

Discover `read_widget_sources`, then call `read_widget_data {"source":"local_ai_usage"}`.
This returns only sanitized Codex, Claude and OpenCode Go allowance readings, their provider-reported plan labels, and a `suggested_widget` canvas.
Add that node to the requested design surface (for a screensaver request, only
`surfaces.screensaver.widgets`) with `preview_edit_design` or `preview_design`, then
`apply_design` and the existing native Confirm design review. Preserve Home and all
other widgets. Reading data does not apply or enable the feed. Older launchers reject
preview/apply of this native source until updated.

Canvas configuration is exactly `"data":{"usage":{"source":"local_ai_usage"}}`.
The open desktop reads the selected TV's applied design every 60 seconds; only this
explicit source enables delivery. It uses the existing Remotif app-scoped shared broker,
`runtime.handshake`, `snapshot.get` and `usage.read`; no installer, new grant, provider
credential access, native inference or standalone scanner is used. It copies a bounded
allowlist of readings through existing authorized ADB to `remotif_ai_usage`, after
selection, physical-owner and unchanged-design checks and the shared mutation lock.
No LAN/public HTTP endpoint is created; normal canvas URL restrictions stay in place.
Remove the source from the design to stop delivery. The last sanitized TV snapshot can
remain stored; no refreshed data is sent after opt-out.

The source has `schemaVersion`, `fetchedAt`, `maxAgeSeconds`, `codex`, `claude_code` and `opencode_go`.
Each provider explicitly uses its first discovered connection and first associated quota
pool (no combining accounts, routes or pools). Codex and Claude expose `session` (duration 18000s)
and `weekly` (604800s). Claude’s native `five_hour` / `seven_day` map buckets and `session` / `weekly_all` rate-limit kinds are also
accepted when its protocol omits duration; arbitrary bucket names are never inferred. OpenCode Go exposes
`rolling`, `weekly` and `monthly` from the recognized `Rolling`/`Weekly`/`Monthly` windows on an
`opencode-go` route of the first `opencode` connection. A plain `opencode` (Console/free/Zen)
route, a lookalike route, a token-unit reading, or a missing window stays unavailable; Go is never
relabeled from free/Zen data and its quota is never inferred from token totals. Windows have `state` fresh/stale/unavailable, `usedPercent`,
`remainingPercent`, `observedAt`, optional `resetsAt` and `expiresAt`, and source kind.
Only known official protocol/API quota fractions with timestamps are accepted. Unknown,
missing, token-count-only, synthetic and unsupported data are unavailable, never zero.
A broker that attributes the Go pool to the root `opencode` route is recognized by the broker’s
exact deterministic Go pool id; a plain opencode/Zen pool without that id yields unavailable
Go rows. The source never relabels another pool to make them appear.
A provider observation older than 600 seconds, expired observation, passed reset, stale
provider evidence or stopped desktop feed is visibly stale. Resets are provider times,
not fabricated windows. Each provider also carries `plan`: `{"state":"known","label":"...",
"source":"official_protocol|official_api","observedAt":...,"freshness":"fresh|stale"}`,
or `{"state":"unavailable"}`. The label is the tier the provider reported (for example
`Claude Max`), never a guess from quota size, account plan or price. Unknown, user-declared,
derived and unofficial plans are unavailable; OpenCode Go requires the exact `opencode-go`
route and does not borrow a plain opencode/Zen/free plan. The TV reads this local setting while the surface runs; it never
receives credentials or queries the provider. The supplied meter shows used/left percentages,
reset time in the TV's timezone, a compact stale label, and unavailable rows without a fake bar.

The Meridian suggestion uses slanted provider panels and exact Meridian theme tokens, with real OpenAI/Claude sunburst paths in its title tabs. It shows Codex weekly only and Claude five-hour/weekly; the full source data contract is unchanged. It omits observation/footer prose.


### Shared live feed freshness and daylight line gradients (launcher 17+)

Remote canvas URL feeds and DataWidget-backed weather/forecast, RSS/Hacker News,
ISS, quakes and on-this-day widgets share one last-good snapshot and one active
poll per exact HTTPS URL across Home/screensaver. Resume immediately receives the
latest process snapshot and revalidates only when due; a failed/invalid fetch
retains the last valid body and real check time, shows STALE/UNAVAILABLE, and does
not retry faster than the requested interval. Source/account URL changes isolate
both memory and atomic disk caches. Stale chips use the shared TV/design clock
preference. Static/astronomical widgets have no network freshness state; rotating
image sources retain their separate image pipeline. Native local_ai_usage retains
its existing observed/reset/expiry rules.

Canvas authors may read `dataMeta.<id>.state`, `.checkedAt`, `.attemptedAt` and
`.error` (times in epoch milliseconds; divide checkedAt by 1000 for clock()).
`read_shader_diagnostics` exposes each widget's source states; renderer `ok` does
not itself prove fresh data. `read_widget_sources.native_feed_contract` and
`read_design.reference.native_feed_freshness` describe capability/version limits.
MCP preview AND apply reject new metadata expressions on launcher <17.

`sun` accepts optional `props.progressStart` and `props.progressEnd` colour tokens
or literals. Edit either through `preview_edit_design` (`surface`, `widget`,
`field: "progressStart"`, `set: "#E3C690"`, and progressEnd `#7FE8C8`), then
`apply_design` and native Confirm. The fixed sunrise-to-sunset gradient changes
only the travelled daylight arc; sunrise/sunset computation, marker, horizon,
labels and progress remain native. New properties require launcher 17 at both
preview and execution. This is a reusable property, not a Meridian special case.


## Widget/action sound authoring (launcher 19+)

A design may set `sounds.widgets.<widget-id>.<event>` for Home `focus`, `select`, `open`, `close`
and `launch`. Resolution is widget/action, then `sounds.events`, then the configured set. Explicit
`"none"` or JSON null is silence; deleting the override inherits. A widget-specific open cue replaces
the implicit global select cue when that card slot opens, unless the widget explicitly defines select
as well. Inner controls retain select. Mute, volume and focus throttling still apply.

When adding the first cue to a document without sounds, `set: "inherit"` preserves its previous
implicit global policy: unbound events are silent in design mode, built-in defaults with TV UI sounds
On, and all cues silent with TV Off. Existing `default` and `none` keep their meanings.

The desktop Designer's widget Sounds controls choose recipes per action, import a **user-selected**
WAV/OGG/MP3 (one mono/stereo audio stream, 8–48 kHz, at most 512 KiB and 3 s), generate an optional
Earshot thunder cue, and explicitly preview on the selected TV. Imports use content-addressed names;
nonfinite/truncated WAVs and inconsistent frame metadata are rejected. Compressed imports require
ffprobe. Configure Earshot selects the Python executable from an existing 0.4.0 procedural environment;
it installs nothing. No agent-supplied filesystem import or interpreter path is accepted.

MCP `generate_sound` returns an inert Remotif recipe or an optional Earshot WAV in the local staging
folder. Earshot uses procedural DSP only: no models, downloads, services or inference. Use
`stage_media` to upload a generated file, then `preview_sound` (optionally `widget` plus `event`)
for a native Play once/Cancel review. `preview_sound_assignment` prepares a widget/action design plan;
`apply_design` still requires native confirmation and Undo restores the exact prior document. Audio
is outside visual-edit permission scope v1. Scoped assignment rejects unknown widgets/actions,
missing uploads and installed launcher versions below 19. Apply rechecks assets before changing settings.

Example: `generate_sound {engine:"earshot",sound:"thunder",duration_ms:1644,seed:94}`, then stage its
returned file, audition, and `preview_sound_assignment {widget:"weather",event:"open",sound:{file:"<returned-file>",gain:1}}`.
For Remotif synthesis, use `generate_sound {engine:"remotif",recipe:{wave:"noise",bright:0.1,ms:1400}}`.
The complete layered thunder recipe and authoring contract are in `tools/sound-authoring/`.


Sound edits establish a fresh exact Undo baseline from the current design/screensaver state. This
preserves visual overlays made before the sound edit; sound Undo does not return to an older initial
visual baseline. The preview reports `audio_undo_policy: exact_state_before_sound_change`.

### Bundled lunar artwork and canvas image primitives (launcher 20+)

Moon widgets can set `props.artwork` to `nasa_nearside` for a bundled near-side image, or `flat` for the existing disc. The live illumination and hemisphere still determine the clip. The image is a fixed full-Moon LRO-derived visualization, so libration and phase-dependent terrain shadows are not modeled. Credit and usage information are in `launcher/LUNAR-ATTRIBUTION.txt`.

Any Home or screensaver `image` widget may use `src: "artwork:lunar-nearside"`. Canvas widgets may draw `{"op":"image","src":"artwork:lunar-nearside","x":0,"y":0,"w":100,"h":100,"fit":"cover"}` or use a declared image `sources[]` id. Fit is `cover`, `contain`, or `stretch`; optional `alpha` is 0–1. Canvas images never accept inline URLs or paths; existing source permissions and network safeguards apply. A canvas is limited to six distinct image sources.

A group can clip to an oval using `{"op":"group","clip":[0,0,100,100],"clipKind":"oval","do":[...]}` (the default is `rect`). Combine `repeat` with image or other drawing ops to make bounded patterns. `preview_edit_design` and `preview_design` validate these features and require version 20, and `apply_design` rechecks compatibility. New image resources and removal of widgets remain subject to native review. The desktop Designer's schematic preview may not reproduce textured images; use `capture_screen` and `read_shader_diagnostics` after application to verify actual TV rendering.

Moon `props.artwork: "nasa_hourly"` (launcher versionCode 22+) uses NASA SVS Dial-A-Moon's hourly model imagery. Home and screensaver share the current UTC-hour frame; the image already includes shading and libration. Its illumination label matches the returned frame. When the current frame cannot be fetched, the widget uses the bundled near-side image and locally computed phase; `read_shader_diagnostics` reports the frame time and fallback. This is a NASA visualization, not a live photograph. See https://svs.gsfc.nasa.gov/help/ for the API and NASA SVS attribution.

### Weather radar (launcher 23+)

The `radar` widget follows the configured TV location; it has no per-widget latitude/longitude prop and shows "Set a location to view radar" when the TV has none. `props.mode` is `reflectivity` (default) or `velocity`. Reflectivity uses LibreWXR observed radar raster tiles rendered by MapLibre Native in dBZ; outside LibreWXR's radar coverage the layer falls back to satellite-derived observed precipitation rather than radar-grade detail. Velocity stays on the measured IEM single-station NEXRAD N0S path: storm-relative radial motion toward or away from the nearest station, not a full wind field, and never derived from optical flow.

`props.fullBleed` (default false) draws the map under the overlays for the whole card instead of reserving the compact frame; `props.showHeader` (default true) keeps the built-in RADAR title, and `props.showLegend` (default true) keeps the dBZ legend. In full-bleed mode the design's own label can replace the internal header while time, legend and attribution remain overlays. These three controls require launcher versionCode 40 or later.

A canvas may set `props.backdrop: true` to join the shared glass backdrop snapshot used by `dock`/`applist`; it is captured below the cards and never recurses into them. This is a layer role, not a widget id.

`props.overlays` is an array drawn on reflectivity only, defaulting to `["cells", "lightning"]`. `cells` marks detected storm cells and derives their motion arrows from optical flow between successive frames; that is motion estimation, not Doppler radar, and cells are detected on the latest observation only. `lightning` marks approximate GOES GLM optical flash centroids from about the past five minutes; they are not precise ground-strike points, not a full lightning network, and coverage is the Americas and adjacent oceans. `alerts` shows active NWS alert areas for the TV location. An empty array hides all overlays. `props.basemap` selects MapLibre Native cartography: `dark` (default) or `positron` (light), both using OpenFreeMap vector tiles. `props.timelineSeconds` is 1 (default), 2 or 3 seconds per observed frame in detail playback; the compact card rests on the newest observation.

Home opens a native detail view: Up/Down changes product, Left/Right scrubs observed frames from the past two hours, and OK plays or pauses the cached loop at the configured timeline speed. Every timestamp under the map is the source observation time, never the fetch time; a latest observation older than 20 minutes, or timestamped in the future, is labelled `STALE`, and a failed refresh keeps the last good frames marked stale. Unavailable and stale data are labeled.

Attribution is required and shown on the card and in detail. Radar: LibreWXR, whose public tiles are CC BY 4.0. The Italy DPC composite is the exception: CC BY-SA 4.0, attribution-share-alike. Map: OpenFreeMap © OpenMapTiles, data from OpenStreetMap. Lightning: NOAA GOES-R Geostationary Lightning Mapper (GLM). Sources: https://github.com/JoshuaKimsey/LibreWXR, https://maplibre.org/, https://openfreemap.org/, https://www.openstreetmap.org/copyright, https://mesonet.agron.iastate.edu/GIS/ridge.phtml and NOAA's public GOES GLM-L2-LCFA archive (https://registry.opendata.aws/noaa-goes/). IEM requests are limited and cached; its service is not intended for thousands of concurrent users.
