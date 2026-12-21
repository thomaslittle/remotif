# Third-party notices

## CleanYourTV community device reports

The read-only model reports bundled by `tvadb::knowledge` come from
Gathin23/cleanyourtv, commit `2dddc26058c59f5b308a4064d20b17be1346b105`.
Copyright (c) 2026 Gathin, MIT. Complete original text and pinned source/hash
provenance are in `../schema/upstream/cleanyourtv/`; the full upstream license and
source notice ship as `licenses/CLEANYOURTV-MIT.txt` and
`licenses/CLEANYOURTV-SOURCES.md`. No upstream executable, font, theme, add-on or
APK is imported by this evidence catalog. The existing launcher attribution and
font notices remain separate.

## GPUI Kit

The vertical label-and-control composition in `crates/tvapp/src/ui.rs::form_field`
is adapted from the `Field` component in Longbridge's GPUI Kit v0.7.3:

- Source: https://github.com/longbridge/gpui-kit/blob/v0.7.3/crates/component/src/form/field.rs
- Documentation: https://gpui-kit.com/component/form/
- Copyright: Copyright 2024–2026 Longbridge
- License: Apache License 2.0, compatible with this MIT-licensed project. A copy is included in `LICENSES/Apache-2.0-gpui-kit.txt`.

The desktop app now depends on the published GPUI Kit 0.9.0 crates
(`gpui-base`, `gpui-component`, `gpui-kit-assets`) with the `gpui-fast` feature,
and on crates.io `gpui-fast` / `gpui-fast-platform` 0.1.13
(https://github.com/longbridge/gpui-fast/releases/tag/v0.1.13, commit
`cd20d121007002c30b5e37c2792e7fe3a6c9c4ca`). The earlier vendored 0.7.3 tree is
gone. Its two local adaptations — keeping a focused button's dispatch node when
the button is disabled, and resolving the `gpui` package name in the IntoPlot
macro — are already in upstream 0.9.0 and in the published `gpui-fast` package
name. Published Kit 0.9.0 also requires `gpui-pre` =0.3.11, which Fast 0.1.13
is built against. Remotif's inspector adapters style the upstream Select,
Input, NumberInput, Button, Slider and Popover interaction primitives. The
control inventory remains in `../docs/gpui-kit-controls.md`.

## Crntly media engine (screen mirroring)

`crates/remotif-screen` ports Windows Graphics Capture, stable monitor
identity, the Media Foundation H.264 encoder setup and the panic/worker
containment helpers from Crntly Desktop, commit
`c6d7adb3d1584de5007c5a996fd47ec6cec5a70f`:

- https://github.com/thomaslittle/crntly-desktop/tree/c6d7adb3d1584de5007c5a996fd47ec6cec5a70f/engine/media-engine
- `src/capture/wgc.rs`, `src/capture/monitor_identity.rs`, `src/encode_core.rs`,
  `src/mf_activate_array.rs`, `src/worker_thread.rs`, `src/panic_containment.rs`
- `engine/rtmp/src/flv.rs` for the Annex B start-code splitter.
- Copyright (c) 2026 livestreaming.tools.
- MIT License; the complete notice is in `LICENSES/MIT-crntly.txt`.

The port drops the compositor, D3D12 fence handoff, provenance, sample leases
and software encoder fallback. The transport framing and the Android receiver
are new Remotif code.

## Crntly inspector color picker

`crates/tvapp/src/color_picker.rs` ports the HSV mathematics, local hue/precision
retention, SV square, hue/alpha strips, checkerboard, presets and hex/opacity
semantics from Crntly Desktop, commit
`63402e035e4849209aa70741950dd3881c190baf`:

- https://github.com/thomaslittle/crntly-desktop/blob/63402e035e4849209aa70741950dd3881c190baf/tools/prototypes/gpuix-studio/app/ui/inspector/color-picker.tsx
- Production behavior: `packages/ui/src/color-picker.tsx` at the same commit.
- Copyright (c) 2026 livestreaming.tools.
- MIT License; the complete notice is in `LICENSES/MIT-crntly.txt` and packaged
  as `licenses/CRNTLY-MIT.txt`.

The native adaptation uses upstream Kit Popover/Input/NumberInput/Slider/Button
primitives, Remotif tokens, and the Designer's bounded gesture history. It omits
the browser-only eyedropper. No web runtime or global pointer input is involved.
