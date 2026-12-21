# Vendored bezel layers

Remotif paints with a slice of [bezel](https://github.com/crabtalk/bezel) 0.2.17
(`1d42e33234958cb30092516044c483480711da98`): theme tokens, the motion catalog,
the titlebar, text field, and command palette, and the Lucide glyphs those
screens name. Upstream bezel depends on `bezel-gpui`, a republish of Zed GPUI.
These copies keep the component sources and depend on crates.io `gpui-fast`
0.1.13 (tag `v0.1.13`, commit `cd20d121007002c30b5e37c2792e7fe3a6c9c4ca`) and
`gpui-fast-platform` 0.1.13. The published libraries keep the names `gpui` and
`gpui_platform`. GPUI Kit is no longer vendored: `tvapp` depends on crates.io
`gpui-base`, `gpui-component` and `gpui-kit-assets` 0.9.0 with the `gpui-fast`
feature, so Kit, Bezel and the app share that Fast crate. Published Kit 0.9.0
also links `gpui-pre` =0.3.11, which Fast 0.1.13 is built against. The two
local 0.7.3 adaptations are already upstream in 0.9.0: disabled buttons keep a
focused dispatch node, and the IntoPlot macro resolves the `gpui-fast` package
name. Until 2026-10-25 the layers pointed at `zed-industries/zed`
`56934ec0560bce8929025497411de7f5322fb6ca`, then at GPUI Fast git tag v0.1.10
(`b836dd970b26830f2124b7cf91b0e19018fd12da`). When moving GPUI, change every
manifest that names `gpui-fast` or `gpui-fast-platform` together, and keep Kit
on a release that requires that same Fast version.

Licenses:

* `LICENSE-MIT` — bezel, bezel-ui, bezel-theme, bezel-motion, and bezel-icons.
* `bezel-icons/LICENSE-LUCIDE` — Lucide 1.45.0 glyphs (ISC), including the
  Feather icons Lucide carries under MIT.
* `bezel-ui/assets/fonts/OFL.txt` — Geist faces, SIL Open Font License 1.1.

The `agent` crate is not vendored. Icon assets are the glyphs this repository
and the vendored components name, not the full Lucide set. GPUI Fast and GPUI
Kit stay crates.io dependencies; their licenses are Apache-2.0 and they are not
copied into this tree.
