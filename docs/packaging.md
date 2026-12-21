# Windows portable previews

Run `npm ci` and `npm run build` in `web/` before assembling Android. Build `tvapp`, `tvctl` and `remotifd` together. The portable folder includes the phone bridge and `web/dist`.

`scripts/release.ps1` creates a complete portable folder, ZIP and archive checksum.
It does not build, download helpers, install anything, sign binaries, create keys,
or publish a release. The manual **Windows portable preview** GitHub Actions
workflow builds matching release app/CLI binaries and a development launcher,
then uploads the ZIP as a workflow artifact. It does not create a GitHub Release.

For package users: extract the entire Windows portable folder and launch `Remotif.exe`. It carries ADB and its companion DLLs; no separate Platform Tools/Android SDK installation or terminal commands are part of normal connection setup. For normal connection setup, keep the TV and computer on the same network, open Remotif, choose the detected TV and approve its prompt if shown. Follow the guided setup. Manual connection and conditional pairing belong under [TV not showing up?](setup-sources.md#advanced-connection-troubleshooting), not the normal first step.

The current release workflow packages **Windows only**. `stage.sh` can place host platform-tools beside macOS/Linux source builds, but that is developer staging, not evidence of a complete qualified portable release on those platforms. A raw `tvapp` executable is not the complete package. If packaged connection tools are missing, re-extract the full package; source builders must supply and stage dependencies as below.

For developers/packagers: build the Rust workspace and launcher first. From the repository root:

```powershell
./scripts/release.ps1 -Configuration release -PlatformTools 'C:/Android/Sdk/platform-tools'
```

For a local debug candidate use `-Configuration debug`. Alternate immutable build
folders are accepted with `-BinaryDirectory`; that folder must contain `tvapp.exe`
and `tvctl.exe`. `-LauncherApk` accepts an explicit APK; the default is
`launcher/app/build/outputs/apk/debug/app-debug.apk`. `-OutputDirectory` changes
the output parent. `-PackageVersion` selects a unique portable folder/ZIP name;
existing output is refused. Inputs are validated before the output is created.
Cargo and an already populated dependency cache are needed by the packager for
its offline locked license inventory, but are not needed by the receiving user.

The package contains `Remotif.exe`, matching-path `tvctl.exe`, launcher APK,
Windows ADB and its two companion DLLs, Android notices/version metadata, project
and vendored UI/font notices, and the locked Windows Cargo dependency inventory
with available root license files. GPUI, GPUI Platform and GPUI Windows are the
official Apache-2.0 Zed crates pinned in the Cargo manifests. Bezel is the local
MIT component slice documented in `editor/vendor/README.md`.

`licenses/android/` includes the 29 actual debug/release launcher runtime
dependencies' pinned Maven metadata, verbatim source notices and applicable full
license texts, including Kotlin's Boost/GWT/Guava material. No runtime artifact
embedded a LICENSE/NOTICE resource; the corresponding official source archives
were inspected. Staging verifies the recorded notice hashes and Gradle input
fingerprints before copying this collection. A changed launcher build file
requires reviewing and refreshing that inventory. See
[`third-party/android/README.md`](third-party/android/README.md).

For the 20 locked Cargo packages whose published archives omit root notices,
checked-in official upstream license texts fill the gap. Each fallback is bound
to the exact package version and source commit, and its text is SHA256-checked
before packaging. The used pinned upstream URLs/revisions are recorded in
`licenses/cargo-fallback-sources.json`; see
[`third-party/cargo-fallback/README.md`](third-party/cargo-fallback/README.md).
Two upstream projects added their MIT text after the published crate revision;
that distinction is explicitly recorded rather than inventing an attribution.

The optional AI helper must be supplied explicitly:

```powershell
./scripts/release.ps1 -Configuration debug -PackageVersion '0.1.0-preview-local' `
  -LocalAiKit 'C:/artifacts/local-ai-kit.exe' `
  -LocalAiKitLicense 'C:/artifacts/local-ai-kit-LICENSE.txt'
```

No provider credentials, account configuration or models are copied. Helper
provider authentication remains a user setup step. Its `THIRD_PARTY_NOTICES.md`
is required too: the packager finds it beside the supplied helper license or
executable, or accepts `-LocalAiKitNotices` explicitly. Both the helper license
and notices are included in the portable package. FFmpeg can be supplied using
`-VideoExporter` and `-VideoExporterLicense`; supply the license for that exact
build and assess its distribution obligations. `-ScrcpyServer` accepts only the
pinned scrcpy 3.3.4 artifact with the hash checked by the app. Neither video
dependency is downloaded. When absent, screenshot fallback remains available.

`PACKAGE.json` records configuration, current source commit/dirty state, optional
helpers and dependency notices requiring review. It expressly does not attest
that arbitrary supplied binaries were built from the recorded commit. Build
both executables together from an identified source tree before packaging.
`SHA256.json` covers every other packaged file using relative paths; the adjacent
`.zip.sha256` covers the ZIP. Hashes provide integrity, not publisher identity.

This produces an unsigned preview with a development launcher by default. A
stable production Android signing identity, signing-compatible upgrade strategy,
final distribution review, Windows publisher signing and clean-machine runtime validation remain release
prerequisites. No keys are generated. Windows may require a Visual C++ runtime;
verify on a clean supported Windows installation before promising SDK-free
startup. Generating an archive does not establish real-TV operation.

Installation is extraction to a local folder. Updates are manual: close the app,
extract the entire newer package into a new folder and launch `Remotif.exe`.
Keep the app/CLI pair together. Removing the portable directory preserves
`%APPDATA%/Remotif` and its Undo records. There is no installer or automatic
updater in this candidate.

For smoke verification, extract to a path outside the developer build tree and
verify the inventory hashes. Check the app's own native capture/E2E flow, helper
discovery from the executable directory with SDK variables and PATH helpers
unavailable, missing optional-helper states, and a clean normal startup/shutdown.
These checks should not send hardware commands unless specifically authorized.

Motif coding sessions require a local-ai-kit build that accepts
`--allow-native-policy` and `--review-native-requests` and advertises
`session.host_mcp.native_tools`. Package the matching qualified helper; an older
tools-only helper does not provide Motif coding sessions. Authentication
continues through the native provider client.
