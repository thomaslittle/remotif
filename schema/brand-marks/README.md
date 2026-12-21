# Provider marks for native canvas

These are mechanical path-command conversions of the existing provider identity SVGs,
not new illustrations. `openai-canvas.json` comes from
`editor/crates/tvapp/assets/providers/openai.svg`; `claude-canvas.json` comes from the
unchanged `claude.svg` copied alongside it from Local AI Kit's demo provider assets.
The latter is Claude's sunburst/splat mark, not the Claude Code mascot or Anthropic wordmark.
SVG coordinates/viewBox remain 24×24; relative commands and arcs were converted to absolute
M/L/C/Q/Z using fontTools.svgLib.path, with coordinates rounded to six decimal places.
Contour winding preserves the OpenAI knot's holes. Colour is supplied by the design.

Upstream artwork: LobeHub `@lobehub/icons-static-svg@1.95.1`, `icons/openai.svg` and
`icons/claude.svg` (https://github.com/lobehub/lobe-icons), MIT. Marks remain trademarks
of their owners and are used only as provider identifiers. Existing Kit provider notices
apply; no affiliation or endorsement is implied.
