# Remotif theme schema

This document is the normative prose companion to `schema/theme.schema.json`.

## Canvas and geometry

| Rule | Normative value |
| --- | --- |
| Canvas units | The document is expressed in a 1920×1080 virtual canvas, using integer units. |
| Device scaling | Device pixels are derived by a single uniform scale factor: `s = deviceWidthPx / 1920`. The same `s` is applied to both axes. |
| Rounding | Apply scaling to each edge, round each edge half away from zero, then derive `width` and `height` from the rounded edges. Do not round `w` / `h` independently. |
| Rectangle default | If a widget omits `rect`, it defaults to `{0, 0, minSize.w, minSize.h}`. |

## Colour and token rules

| Rule | Normative value |
| --- | --- |
| Colour format | Colours are written as `#RRGGBBAA` (alpha last). |
| Token namespace | Tokens are resolved by field: `style.font` looks up `theme.fonts`, and `style.color` looks up `theme.colors`. |
| Unknown colour token | An unknown colour token resolves to `#FFFFFFFF`. |
| Unknown font token | An unknown font token resolves to `sans-serif`. |

## Document rules

| Rule | Normative value |
| --- | --- |
| `schemaVersion` | Required at the document root and must be the constant `1`. |
| Required root fields | Only `schemaVersion` and `surfaces` are required at the document root. |
| Optional root fields | `meta`, `theme`, `focus`, and `sources` are optional. |
| `home` optionality | `surfaces.home` is optional; a document with only `screensaver` and/or `appgrid` is legal. |
| Widget required fields | A widget requires only `id` and `type`. An omitted `rect` is valid and uses the default above. |
| Widget id pattern | `id` must match `^[a-z0-9][a-z0-9-]*$`. |
| Widget id uniqueness | Widget ids are unique within their surface. |
| Optional widget fields | `rect`, `props`, `style`, `focusable`, `focusScope`, `axis`, `visible`, `locked`, `z`. |
| Unknown widget keys | Preserved on round trip because every object in the schema sets `additionalProperties: true`. |
| Unknown property keys | Preserved on round trip for the same reason: the schema allows additional properties everywhere. |
| Unknown widget type | An unknown widget type degrades to `minWidth = minHeight = 1`. |

## Widget node defaults

| Field | Default |
| --- | --- |
| `rect` | `{0, 0, minSize.w, minSize.h}` |
| `props` | `{}` |
| `style` | `{}` |
| `focusable` | `false` |
| `focusScope` | `false` |
| `axis` | unset |
| `visible` | `true` |
| `locked` | `false` |
| `z` | `0` |

## Focus and direction names

| Rule | Normative value |
| --- | --- |
| Direction values | `left`, `right`, `up`, `down` |
| Axis values | `horizontal`, `vertical` |

## Sources

| fetch value | Meaning |
| --- | --- |
| `device` | The TV fetches the asset directly from the source and caches it locally. |
| `editor` | The editor serves the asset bytes over the link service. |
