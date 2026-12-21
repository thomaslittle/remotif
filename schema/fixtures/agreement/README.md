# Shared fixture agreement

Both `cargo test` (from `editor/`) and `:core:test` (from `launcher/`) read
these shared fixtures. Expected rectangles, focus targets, and normalized
specifications live in `schema/fixtures/`; an expectation may only be changed
in one place, in its fixture, for both languages to consume.

The Rust `tests/agreement.rs` audit checks JSON parsing, non-empty expectations,
the exact geometry and focus fixture names, and coverage of all twenty-five widget spec
files by `specs/expected-specs.json`. It audits the corpus; the Rust and Java
suite tests compare each implementation against the shared expectations.

Supplemental geometry expectations live in `geometry/defaults-rect.json`,
and supplemental focus expectations live in `focus/overrides.json`. Loader
minimum-rectangle expectations are shared in `loader/expected-default-rects.json`.
These are common expectation sources for the corresponding Rust and Java tests.

Adding a fixture requires updating the name lists in the Rust agreement test
and the corresponding per-suite loops on both the Rust and Java sides. For
widget specifications, keep the shared expected-specs dump in step with the
files in `schema/widgets/`.
