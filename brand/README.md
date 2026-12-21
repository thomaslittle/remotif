# Remotif brand assets

The seven `remotif-*.svg` files are the final artwork approved on 18 October 2026. They are copied byte for byte from the supplied final logo package. Their SHA-256 digests are recorded in [approved-sha256.json](approved-sha256.json). The master is `remotif-mark.svg`; the horizontal and stacked wordmarks contain the supplied outlined Outfit SemiBold paths. No font is loaded or redrawn during export.

Run `python -m pip install resvg-py Pillow`, then `python brand/generate.py` from the repository root. The generator verifies the approved hashes, rasterizes with resvg, and uses Pillow only for flat canvas composition and ICO/ICNS packaging. It never constructs logo paths or reads an external/private source directory. Use the committed masters to reproduce every export.

| Asset | Source |
| --- | --- |
| Windows ICO, window PNG, macOS ICNS/PNGs, Linux PNGs, Android density icons, favicon | `remotif-icon.svg`: charcoal mark on amber tile |
| GPUI header | `remotif-mark.svg`: amber vector mark beside live Outfit SemiBold “Remotif” text |
| Android vector | Exact path data, even-odd fill and nested transforms from `remotif-icon.svg` |
| TV banners, README header and 1280×640 social image | Centered `remotif-wordmark-dark.svg` on #141414 |
| Legacy `icon.svg`, `icon-light.svg`, `wordmark.svg`, `wordmark-light.svg` | Exact byte aliases to approved icon, dark icon, dark wordmark and light wordmark respectively |

Palette: amber #E8A31A, charcoal #1C1C1C, off-white #F4F1EA, background #141414. Flat fills only. Outfit is the only typeface. [favicon.ico](favicon.ico) is supplied for future web consumers; this repository has no website/favicon wiring.
