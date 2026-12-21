# Live Home configuration samples

These examples describe the `remotif_home` live setting, not theme-document
widget nodes. `valid-cards.json` should be accepted by Java `HomeLayout.parse`
and Rust `tvadb::home::Layout` deserialization plus `validate`.
`invalid-duplicate-card-id.json` should be rejected by both validators.
They are review/E2E samples; no automated fixture runner is added.

To clear custom cards while preserving other live settings, preview the patch
`{"cards":[]}`. To show the Home clock header again, preview
`{"showClock":true}`. Deleting the setting restores compiled defaults.

The accepted top-level fields are `dock`, `homeColor`, `backdropSource`,
`backdropColor`, `showQuote`, `quote`, `quoteBy`, `showClock`, `cards`, and `weather`.
Fields are optional but explicit nulls are rejected. There are at most three
cards. Their IDs are unique lowercase slugs of at most 40 characters;
`title` and `text` are required strings of at most 40 and 160 UTF-16 units.
Control characters and unknown fields are rejected. Optional card `background`
and `color` are six-digit RGB hex colors. See `docs/widgets.md` for placement
and data limitations.

`valid-weather.json` configures the live Open-Meteo panel on launcher v4 or later.
The optional `weather` object is atomic: all five fields are required. Latitude is
−90…90, longitude −180…180, place is 1–60 UTF-16 units, and units are
`celsius` or `fahrenheit`. `enabled:false` hides it on Home and the screensaver.
Omitting `weather` preserves the current setting; its absence from the stored
layout uses compiled defaults. No account or secret is needed.
