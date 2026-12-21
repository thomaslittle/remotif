# Cargo license text omitted from published crates

These are verbatim license files from each dependency's official source repository.
They fill gaps where the locked crates.io archive has a license declaration but
does not include a root license file. `sources.json` records the exact package
version, package source commit from `.cargo_vcs_info.json`, official pinned raw
URL and SHA256 for every copied file. No copyright owner or year was invented.

`scripts/release.ps1` uses a fallback only when package name, version and published
source commit match. It verifies every fallback file's hash before creating an
output directory. Packaging remains offline; these texts are checked into the
repository. The package contains the used source records and each copied license.

Eighteen packages use the repository-root notices from the precise commit recorded
in their published crate. `simd_helpers` 0.1.0 and `seahash` 4.1.0 declare MIT in
their published manifests but have no LICENSE at that commit. Their official
projects subsequently added LICENSE files. Those exact later revisions are
recorded separately as `noticeRevision`, and their license text is preserved
without adding an attribution absent from upstream. Review that distinction when
upgrading or doing a final distribution review.

For `zune-inflate` 0.2.54 the upstream root declaration and full `LICENSE-ZLIB`
are included; its manifest offers `MIT OR Apache-2.0 OR Zlib`. This collection does
not substitute an unrelated project's MIT/Apache text for an upstream notice.

AccessKit's root Chromium notice is retained alongside its MIT and Apache files.
These files cover the Cargo source-notice gaps identified for the current lockfile.
They do not assert completeness of Android or optional-helper transitive notices.
