# Android launcher runtime notices

On December 20, 2026 the debug and release runtime configurations each resolved 66 entries and 64 unique Maven coordinates. Duplicate artifacts were byte-identical. The inventory includes Lottie, MapLibre, jHDF and their runtime dependencies. Meteocons by Bas Milius ships with its MIT notice in the APK.

The manifest records SHA-256 digests of the resolved binaries, official source archives and copied notices. The public copies omit Maven contributor contact blocks. The manifest retains original hashes for those POMs. The public copies omit Maven contributor contact blocks. The manifest retains original hashes for those POMs. It includes Maven POMs, embedded notices, source copyright headers where present and the BSD licenses from both MapLibre release tags. The Guava parent POM and additional Kotlin license texts are retained for attribution. The Kotlin supplemental texts come from the older revision named in the manifest. Check native transitive notices and distribution terms separately before public release.

Staging copies this directory to `licenses/android/`. The portable package's
complete SHA256 inventory includes those files. Before staging, the verification
script checks every recorded notice hash and the launcher Gradle input hashes
(normalized to UTF-8/LF for checkout portability). Changed build inputs fail with
a refresh request instead of silently claiming a stale dependency inventory.

The read-only `scripts/android-notice-inventory.init.gradle` helper can resolve
both actual runtime classpaths without assembling an APK:

```powershell
$env:ANDROID_HOME = 'C:/Android/Sdk'
$env:REMOTIF_NOTICE_OUTPUT = [IO.Path]::GetFullPath('editor/target/android-runtime-artifacts.json')
$noticeInit = [IO.Path]::GetFullPath('scripts/android-notice-inventory.init.gradle')
./launcher/gradlew.bat -p launcher -I $noticeInit :app:remotifNoticeInventory --offline --console plain
./scripts/verify-android-notices.ps1 -Verbose
```

Refreshing this directory requires reviewing both resolved coordinate lists,
inspecting exact binary/source archives for embedded notices and copyright
comments, preserving applicable upstream license texts, and updating the
provenance/file/input hashes. Do not merely change input hashes after adding a
dependency. The generator's absolute cache paths belong only in the temporary
developer inventory, never in this checked-in or packaged manifest.

This resolves the identified runtime notice collection gap. It does not certify
a public release, establish Android signing compatibility, or verify launcher
behavior on a real TV.
