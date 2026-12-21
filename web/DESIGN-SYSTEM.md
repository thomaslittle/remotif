# Remotif web design system

A short working contract for the two browser surfaces:

- `web/` — the phone app served by the bridge or the TV companion
- `web/landing/` — the marketing and setup site

It is intentionally a sketch, not a component catalogue. The code is the catalogue.

## Single source of truth

`web/src/design/tokens.css` owns the palette, type family, radii and shadcn semantic aliases.
`web/src/tailwind.css` and `web/landing/src/tailwind.css` both import it. Never copy a hex value,
font stack or radius into a page.

| Role | Token | Use |
| --- | --- | --- |
| Page | `bg`, `bg-deep` | warm paper in light mode, warm charcoal in dark |
| Surface | `surface`, `surface-2`, `surface-3` | cards, inputs, raised controls |
| Ink | `ink`, `ink-soft`, `ink-muted` | primary, secondary, supporting text |
| Hairline | `line`, `line-strong` | dividers and focusable edges |
| Accent | `amber`, `amber-fill`, `on-amber`, `amber-soft` | primary action, selected state, live status |
| Success | `sage` | connected/saved only |
| Failure | `danger` | errors only |
| Type | `font-ui`, `font-mono` | Outfit for all display and body; JetBrains Mono for commands, versions and tabular values |
| Radii | `12 / 18 / 26` | controls / cards / large sheets |

The app's shadcn aliases (`background`, `foreground`, `primary`, `muted`, `border`, `ring`, etc.)
are derived from those values. Use the semantic aliases in shared components and Tailwind
utilities.

## Type and voice

- **Outfit only for headings and body.** No italic display headings, no serif marketing face, no
  mixed sans/serif headline. Weight, size and colour carry emphasis.
- JetBrains Mono is for **actual** technical text: commands, ports, revisions, timestamps, design
  document values. It is not a decorative eyebrow.
- Use sentence case. Avoid the repeated `number / uppercase label` pattern.
- Copy should name a real action or result. No invented metrics, testimonials, customer counts or
  performance claims.

## Layout and surfaces

- 4-pt spacing rhythm; content width up to 1240px; section rhythm 72–128px on desktop, 56–72px
  on phones.
- Cards use `bg-card`, `border-line`, `rounded-[26px]` and are for real groups of content. Do not
  turn every section into identical cards.
- Use open composition, full-width captures and two-column editorial rows to vary rhythm.
- Product screenshots stand on their own: a hairline border and a radius, no fake browser bar,
  phone shell, notch or glowing hardware bezel.
- Dark landing uses the dark token set (`data-theme="dark"`), with the same warm amber as the app.
  The phone app keeps its light/dark preference.

## Components

Shared shadcn primitives live in `web/src/components/ui` and are imported by both surfaces:

- `Button` — primary amber, secondary/outline, ghost; sizes default/sm/lg/icon.
- `Card` — 26px warm surface with a hairline.
- `Tabs` — Radix Tabs, used for the setup walkthrough.
- `ToggleGroup` — Radix ToggleGroup, used for the design selector and compact mode switches.
- `Separator`, `Input`, `Field`, `Select`, `Switch`, `Checkbox` — same interaction and focus model.

The shared icon set is `web/src/components/Icon.tsx`; use it instead of introducing a second icon
language. The landing imports it.

## Phone app patterns (2026-10-24 pass)

- **Screen heads.** Every screen opens with one visible sentence-case `h1.screen-title` and a short
  `.sub`. On phones the top chrome shows the brand on tab screens and a named back link
  (`‹ More`, `‹ Designs`) on nested ones, so the page title is never repeated.
- **Where a design is.** One state language, `StateChip` (`components/StateChip.tsx`): *On your TV*
  (sage dot), *Saved on this phone* (outline dot), *Draft · not saved* (amber), *Draft on the TV*
  (amber outline), *Demo* (dashed). The editor adds a state track (draft → saved on this phone →
  previewed for TV → on your TV) so local, saved, previewed and applied are never confused.
- **Runtime honesty.** Connect says a browser cannot reach the TV on its own and compares TV direct
  with the desktop bridge; in TV direct the sidebar names the screens that need the bridge, and More
  lists the honest limits. Demo data is always labelled in the app.
- **Errors and empties.** `ErrorPanel` and `EmptyState` put the icon inline with a specific heading
  (“Could not read the TV’s design”), then readable body text and one action.
- **Keyboard.** `watchKeyboard()` in `lib/platform.ts` plus `interactive-widget=resizes-content`:
  focused fields scroll into view, the tab bar hides while typing, toasts sit above the keyboard.
- **Touch.** Buttons are at least 44px (`sm` and `icon` sizes included); coarse pointers get 44px
  link and chrome targets.
- **Sheets** focus themselves on open (not the close button), so no ring flashes on open.
- **Layers.** `styles.css` is the older base; `surfaces.css` loads after it and owns the current
  shell, state language and screen compositions. Put new rules in `surfaces.css`.

## Motion

- Controls: 140–180ms; section entrances: 200–320ms, short distance; no continuous ambient motion.
- Do not animate the hero or every card. One purposeful moment per section is enough.
- Respect `prefers-reduced-motion`; keep content visible and stop videos.
- Never use autoplay audio, scroll hijacking or scroll-triggered video.

## Impeccable gate

Run the same deterministic detector against both served surfaces after a visual change:

```powershell
npx --yes impeccable@latest detect http://127.0.0.1:4174/ --viewport 1280x800
npx --yes impeccable@latest detect http://127.0.0.1:4174/ --viewport 390x844
```

For the phone app, scan the Connect screen and the signed-in screens (through a demo bridge or the live bridge).
Aim for no primary findings; advisories such as a deliberate line break are acceptable only when documented.
The 22 October pass was clean on the landing and on Connect, Home, Designs, Remote, Motif, More,
Settings, Cleanup, Library, Routines and Home layout. The 24–25 October redesign was not re-scanned
(the detector is not installed locally); its rules were followed by hand.

Do not reintroduce:

- functional text below 11px or body text below 12px;
- accent radial spotlights, glowing page halos, pulsing status dots or decorative scanline gradients;
- icon tiles sitting above a heading; keep icons inline with the heading or omit them;
- cards nested inside cards; use a rule, divider or inset band instead.

## Capture tooling

- `node scripts/ui-review-capture.mjs --out <dir>` captures every app screen (DEV-only `?demo=`
  transport, always labelled demo) at 390/768/1440, the light theme, interaction flows (preview,
  apply, template, undo, connect error) and the landing. `--tall` adds full-length app screens;
  `--filter <name>` limits app screens.
- `node scripts/phone-stills.mjs` regenerates the landing's phone stills from the same demo screens.
- `npm run landing:capture` refreshes `landing/screenshots/`; `npm run landing:check` must stay green.

## Sync checklist

1. Change a token only in `web/src/design/tokens.css`; build the phone app and the landing.
2. Change a shared primitive only in `web/src/components/ui`; both surfaces pick it up.
3. A new screen or state used on the landing needs a current real capture in
   `web/landing/CAPTURE-SOURCES.md` and `FEATURE-EVIDENCE.md`.
4. Re-run `npm run build` and `npm run landing:build`; smoke the landing at 1440, 834, 390 and 320.
5. Keep `npm run landing:check` green and refresh the evidence screenshots when the UI changes.

## Current known boundary

The phone app and landing use the same tokens and primitives. The landing is dark-only by design.
The phone app remains independently light/dark aware.

## Setup copy evidence (2026-10-25)

Landing and phone Connect help lead with the existing automatic discovery flow:
same network → open Remotif → choose detected TV → approve TV prompt if asked →
guided setup. **Enter TV address / Connect / Pair** belong only inside **TV not
showing up?** troubleshooting. Keep packaging, SDK, port and source-build details
in technical/support documentation, with concise platform availability elsewhere.
Current captures: `docs/evidence/2026-10-25-discovery-first-setup/`.
The original hero composition is preserved, with no added animation or artwork.
The Impeccable CLI is not installed locally and no downloads were permitted;
no detector run is claimed.
