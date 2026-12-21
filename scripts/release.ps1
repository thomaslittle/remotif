[CmdletBinding()]
param(
    [ValidateSet('debug', 'release')][string]$Configuration = 'release',
    [string]$BinaryDirectory = '',
    [string]$PlatformTools = '',
    [string]$LauncherApk = '',
    [string]$OutputDirectory = '',
    [string]$PackageVersion = '',
    [string]$LocalAiKit = '',
    [string]$LocalAiKitLicense = '',
    [string]$LocalAiKitNotices = '',
    [string]$VideoExporter = '',
    [string]$VideoExporterLicense = '',
    [string]$ScrcpyServer = ''
)
$ErrorActionPreference = 'Stop'
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$brand = Get-Content -LiteralPath (Join-Path $repo 'brand.json') -Raw | ConvertFrom-Json
if (!$BinaryDirectory) { $BinaryDirectory = Join-Path $repo "editor/target/$Configuration" }
if (!$LauncherApk) { $LauncherApk = Join-Path $repo 'launcher/app/build/outputs/apk/debug/app-debug.apk' }
if (!$PlatformTools) {
    if ($env:ANDROID_HOME) { $PlatformTools = Join-Path $env:ANDROID_HOME 'platform-tools' }
    elseif ($env:ANDROID_SDK_ROOT) { $PlatformTools = Join-Path $env:ANDROID_SDK_ROOT 'platform-tools' }
    elseif ($env:LOCALAPPDATA) { $PlatformTools = Join-Path $env:LOCALAPPDATA 'Android/Sdk/platform-tools' }
}
if (!$OutputDirectory) { $OutputDirectory = Join-Path $repo 'editor/target/packages' }
if (!$PackageVersion) {
    $manifest = Get-Content -LiteralPath (Join-Path $repo 'editor/crates/tvapp/Cargo.toml') -Raw
    $PackageVersion = [regex]::Match($manifest, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value + '-preview'
}
if ($PackageVersion -notmatch '^[A-Za-z0-9][A-Za-z0-9._-]*$') { throw 'PackageVersion must contain only letters, digits, periods, underscores and hyphens.' }

function Require-File([string]$Path, [string]$Label) {
    if (!$Path -or !(Test-Path -LiteralPath $Path -PathType Leaf)) { throw "$Label is missing. Supply its explicit file/directory parameter or build/stage the prerequisite first." }
}
function Require-PE([string]$Path, [string]$Label) {
    Require-File $Path $Label
    $stream = [IO.File]::OpenRead([IO.Path]::GetFullPath($Path))
    try { if ($stream.ReadByte() -ne 77 -or $stream.ReadByte() -ne 90) { throw "$Label is not a Windows executable/DLL." } }
    finally { $stream.Dispose() }
}
Require-PE (Join-Path $BinaryDirectory 'tvapp.exe') 'Desktop executable (tvapp.exe)'
Require-PE (Join-Path $BinaryDirectory 'tvctl.exe') 'Matching CLI executable (tvctl.exe)'
Require-PE (Join-Path $BinaryDirectory 'remotifd.exe') 'Phone bridge'
Require-File (Join-Path $repo 'web/dist/index.html') 'Phone UI (run npm run build in web)'
if (!$PlatformTools) { throw 'Android platform-tools is missing. Pass -PlatformTools with an official Windows SDK platform-tools directory.' }
foreach ($name in @('adb.exe', 'AdbWinApi.dll', 'AdbWinUsbApi.dll')) { Require-PE (Join-Path $PlatformTools $name) "Android platform-tools $name" }
foreach ($name in @('NOTICE.txt', 'source.properties')) { Require-File (Join-Path $PlatformTools $name) "Android platform-tools $name" }
Require-File $LauncherApk 'Launcher APK'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$apk = [IO.Compression.ZipFile]::OpenRead([IO.Path]::GetFullPath($LauncherApk))
try { if (!$apk.GetEntry('AndroidManifest.xml')) { throw 'Launcher APK has no AndroidManifest.xml.' } }
finally { $apk.Dispose() }
if ($LocalAiKit) {
    Require-PE $LocalAiKit 'local-ai-kit executable'
    Require-File $LocalAiKitLicense 'local-ai-kit license (pass -LocalAiKitLicense)'
    if (!$LocalAiKitNotices) {
        foreach ($parent in @((Split-Path -Parent ([IO.Path]::GetFullPath($LocalAiKitLicense))), (Split-Path -Parent ([IO.Path]::GetFullPath($LocalAiKit))))) {
            $candidate = Join-Path $parent 'THIRD_PARTY_NOTICES.md'
            if (Test-Path -LiteralPath $candidate -PathType Leaf) { $LocalAiKitNotices = $candidate; break }
        }
    }
    Require-File $LocalAiKitNotices 'local-ai-kit third-party notices (pass -LocalAiKitNotices or place THIRD_PARTY_NOTICES.md beside its license/executable)'
}
if ($VideoExporter) {
    Require-PE $VideoExporter 'FFmpeg executable'
    Require-File $VideoExporterLicense 'FFmpeg build license (pass -VideoExporterLicense)'
}
if ($ScrcpyServer) {
    Require-File $ScrcpyServer 'scrcpy server'
    if ((Get-FileHash -LiteralPath $ScrcpyServer -Algorithm SHA256).Hash -ne '8588238C9A5A00AA542906B6EC7E6D5541D9FFB9B5D0F6E1BC0E365E2303079E') { throw 'scrcpy server must be the pinned official v3.3.4 artifact.' }
}
& (Join-Path $PSScriptRoot 'verify-android-notices.ps1')

# cargo metadata is a read-only query: no build, download, or installation.
# Keep the lockfile's dependency inventory and license files alongside the app.
$metadataText = & cargo metadata --manifest-path (Join-Path $repo 'editor/Cargo.toml') --format-version 1 --locked --offline --filter-platform x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { throw 'Could not inspect locked dependencies offline. Build the workspace first with the same lockfile.' }
$metadata = $metadataText | ConvertFrom-Json
$fallbackRoot = Join-Path $repo 'docs/third-party/cargo-fallback'
$fallbackCatalog = @(Get-Content -LiteralPath (Join-Path $fallbackRoot 'sources.json') -Raw | ConvertFrom-Json)
foreach ($record in $fallbackCatalog) {
    foreach ($file in $record.files) {
        $path = [IO.Path]::GetFullPath((Join-Path $fallbackRoot $file.path))
        if (!$path.StartsWith($fallbackRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw 'Fallback notice path must stay inside docs/third-party/cargo-fallback.' }
        Require-File $path 'Pinned fallback license'
        if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $file.sha256) { throw "Fallback license checksum differs: $($file.path). Review its upstream provenance before packaging." }
    }
}
$resolved = @{}
foreach ($node in $metadata.resolve.nodes) { $resolved[$node.id] = $true }
$commit = (& git -C $repo rev-parse HEAD).Trim()
if ($LASTEXITCODE -ne 0) { throw 'Could not record the source commit.' }
$dirty = [bool](& git -C $repo status --porcelain --untracked-files=no)
$name = "$($brand.display_name)-$PackageVersion-windows-x64"
$destination = Join-Path ([IO.Path]::GetFullPath($OutputDirectory)) $name
$archive = "$destination.zip"
if ((Test-Path -LiteralPath $destination) -or (Test-Path -LiteralPath $archive)) { throw 'Package output already exists. Use another -PackageVersion or -OutputDirectory; existing artifacts are never overwritten.' }
New-Item -ItemType Directory -Path $destination -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $BinaryDirectory 'tvapp.exe') -Destination (Join-Path $destination 'Remotif.exe')
Copy-Item -LiteralPath (Join-Path $BinaryDirectory 'tvctl.exe') -Destination $destination
Copy-Item -LiteralPath (Join-Path $BinaryDirectory 'remotifd.exe') -Destination $destination
New-Item -ItemType Directory -Path (Join-Path $destination 'web') | Out-Null
Copy-Item -LiteralPath (Join-Path $repo 'web/dist') -Destination (Join-Path $destination 'web') -Recurse
& (Join-Path $PSScriptRoot 'stage.ps1') -PlatformTools $PlatformTools -OutputDirectory $destination -LauncherApk $LauncherApk
if ($LocalAiKit) {
    Copy-Item -LiteralPath $LocalAiKit -Destination (Join-Path $destination 'local-ai-kit.exe')
    Copy-Item -LiteralPath $LocalAiKitLicense -Destination (Join-Path $destination 'licenses/LOCAL-AI-KIT-LICENSE.txt')
    Copy-Item -LiteralPath $LocalAiKitNotices -Destination (Join-Path $destination 'licenses/LOCAL-AI-KIT-THIRD-PARTY-NOTICES.md')
}
if ($VideoExporter) {
    Copy-Item -LiteralPath $VideoExporter -Destination (Join-Path $destination 'ffmpeg.exe')
    Copy-Item -LiteralPath $VideoExporterLicense -Destination (Join-Path $destination 'licenses/FFMPEG-LICENSE.txt')
}
if ($ScrcpyServer) {
    Copy-Item -LiteralPath $ScrcpyServer -Destination (Join-Path $destination 'scrcpy-server-v3.3.4')
    Copy-Item -LiteralPath (Join-Path $repo 'docs/third-party/scrcpy-LICENSE.txt') -Destination (Join-Path $destination 'licenses/SCRCPY-LICENSE.txt')
}
$inventory = @()
$missingNotices = @()
$usedFallbacks = @()
foreach ($package in $metadata.packages) {
    if (!$resolved.ContainsKey($package.id)) { continue }
    $packageDir = Split-Path -Parent $package.manifest_path
    $licenseFiles = @(Get-ChildItem -LiteralPath $packageDir -File | Where-Object { $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE)([._-].*)?$' })
    if ($package.license_file) {
        $licensePath = Join-Path $packageDir $package.license_file
        if (Test-Path -LiteralPath $licensePath -PathType Leaf) { $licenseFiles += Get-Item -LiteralPath $licensePath }
    }
    $relativeLicenses = @()
    $noticeSources = @()
    if (!$licenseFiles.Count -and $package.source) {
        $fallback = @($fallbackCatalog | Where-Object { $_.name -eq $package.name -and $_.version -eq $package.version })
        if ($fallback.Count -eq 1) {
            $vcsPath = Join-Path $packageDir '.cargo_vcs_info.json'
            Require-File $vcsPath "Published source revision for $($package.name)"
            $vcs = Get-Content -LiteralPath $vcsPath -Raw | ConvertFrom-Json
            if ($vcs.git.sha1 -ne $fallback[0].revision) { throw "Published source revision changed for $($package.name) $($package.version). Review the pinned fallback licenses." }
            foreach ($file in $fallback[0].files) {
                $licenseFiles += Get-Item -LiteralPath (Join-Path $fallbackRoot $file.path)
                $noticeSources += $file.url
            }
            $usedFallbacks += $fallback[0]
        }
    }
    # These specific crate versions offer Apache-2.0 and ship without a root license.
    if (!$licenseFiles.Count -and "$($package.name) $($package.version)" -in @(
        'anes 0.1.6', 'mac 0.1.1', 'oxide-auth 0.6.1', 'zune-core 0.4.12', 'zune-jpeg 0.4.21'
    ) -and $package.license -match 'Apache-2\.0') {
        $licenseFiles += Get-Item -LiteralPath (Join-Path $repo 'docs/third-party/android/LICENSE-APACHE-2.0.txt')
        $noticeSources += 'https://www.apache.org/licenses/LICENSE-2.0.txt'
    }
    foreach ($file in @($licenseFiles | Sort-Object FullName -Unique)) {
        $source = $file.FullName
        # Cargo git checkouts can materialize upstream symlinks as tiny path files.
        if ($file.Length -lt 256) {
            $pointer = (Get-Content -LiteralPath $source -Raw).Trim()
            if ($pointer -match '^\.\.?[/\\][^\r\n]+$') {
                $target = [IO.Path]::GetFullPath((Join-Path $file.DirectoryName $pointer))
                if (Test-Path -LiteralPath $target -PathType Leaf) { $source = $target }
            }
        }
        $relative = "licenses/cargo/$($package.name)-$($package.version)/$($file.Name)"
        $target = Join-Path $destination $relative
        New-Item -ItemType Directory -Path (Split-Path -Parent $target) -Force | Out-Null
        Copy-Item -LiteralPath $source -Destination $target -Force
        $relativeLicenses += $relative
    }
    if (!$relativeLicenses.Count -and $package.source) { $missingNotices += "$($package.name) $($package.version)" }
    $inventory += [ordered]@{ name = $package.name; version = $package.version; license = $package.license; notices = $relativeLicenses; upstreamNoticeSources = $noticeSources }
}
$inventory | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $destination 'licenses/dependencies.json') -Encoding UTF8
$usedFallbacks | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $destination 'licenses/cargo-fallback-sources.json') -Encoding UTF8
Copy-Item -LiteralPath (Join-Path $repo 'brand/icon.png') -Destination (Join-Path $destination 'Remotif.png')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'PORTABLE.txt') -Destination (Join-Path $destination 'START-HERE.txt')
$manifest = [ordered]@{
    product = $brand.display_name; packageVersion = $PackageVersion; architecture = 'windows-x64'; channel = 'unsigned-preview'
    configuration = $Configuration; sourceCommit = $commit; sourceDirty = $dirty
    binaryProvenance = 'Hashes identify the supplied binaries; packaging alone does not prove they were built from sourceCommit.'
    launcher = 'user-supplied APK; default is development/debug signing; production signing and upgrade compatibility unverified'
    localAiKitIncluded = [bool]$LocalAiKit; ffmpegIncluded = [bool]$VideoExporter; scrcpyIncluded = [bool]$ScrcpyServer
    androidRuntimeDependencyNotices = 'licenses/android/dependencies.json'
    dependencyNoticesNeedingReview = $missingNotices
}
$manifest | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $destination 'PACKAGE.json') -Encoding UTF8
# Replace the staging subset with the complete, relocatable package inventory.
Remove-Item -LiteralPath (Join-Path $destination 'staging-checksums.json')
$checksums = @(Get-ChildItem -LiteralPath $destination -Recurse -File | Sort-Object FullName | ForEach-Object {
    [ordered]@{ path = $_.FullName.Substring($destination.Length + 1).Replace('\', '/'); sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() }
})
$checksums | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $destination 'SHA256.json') -Encoding UTF8
# Crates.io archives often use a pre-ZIP epoch. Normalize only copied notices;
# source caches and binary timestamps are left untouched.
Get-ChildItem -LiteralPath (Join-Path $destination 'licenses') -Recurse -File | Where-Object { $_.LastWriteTime.Year -lt 1980 } | ForEach-Object { $_.LastWriteTime = [datetime]'1980-01-01T00:00:00' }
Compress-Archive -LiteralPath $destination -DestinationPath $archive -CompressionLevel Optimal
$archiveHash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
"$archiveHash  $([IO.Path]::GetFileName($archive))" | Set-Content -LiteralPath "$archive.sha256" -Encoding ASCII
if ($missingNotices.Count) { Write-Warning "$($missingNotices.Count) dependency packages had no root license file. Review PACKAGE.json before public distribution." }
Write-Output "Portable preview: $archive"
Write-Output 'This is an unsigned release candidate; no production signing or installer/update validation is claimed.'
