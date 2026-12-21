param(
    [string]$PlatformTools = $(if ($env:ANDROID_HOME) { Join-Path $env:ANDROID_HOME 'platform-tools' } else { Join-Path $env:LOCALAPPDATA 'Android/Sdk/platform-tools' }),
    [string]$OutputDirectory = "$PSScriptRoot/../editor/target/debug",
    [string]$VideoExporter = '',
    [string]$LauncherApk = "$PSScriptRoot/../launcher/app/build/outputs/apk/debug/app-debug.apk"
)
$ErrorActionPreference = 'Stop'
$destination = [IO.Path]::GetFullPath($OutputDirectory)
$brand = Get-Content -LiteralPath "$PSScriptRoot/../brand.json" -Raw | ConvertFrom-Json
& "$PSScriptRoot/verify-android-notices.ps1"
New-Item -ItemType Directory -Force "$destination/platform-tools" | Out-Null
foreach ($name in @('adb.exe','AdbWinApi.dll','AdbWinUsbApi.dll','NOTICE.txt','source.properties')) {
    Copy-Item -LiteralPath (Join-Path $PlatformTools $name) -Destination "$destination/platform-tools/$name"
}
Copy-Item -LiteralPath $LauncherApk -Destination "$destination/$($brand.short_id)-launcher.apk"
Copy-Item -LiteralPath "$PSScriptRoot/../launcher/UPSTREAM-LICENSE" -Destination "$destination/LAUNCHER-LICENSE.txt"
Copy-Item -LiteralPath "$PSScriptRoot/../launcher/FONT-LICENSE-OFL.txt" -Destination "$destination/FONT-LICENSE-OFL.txt"
New-Item -ItemType Directory -Force "$destination/licenses" | Out-Null
Copy-Item -LiteralPath "$PSScriptRoot/../schema/upstream/cleanyourtv/LICENSE" -Destination "$destination/licenses/CLEANYOURTV-MIT.txt"
Copy-Item -LiteralPath "$PSScriptRoot/../schema/upstream/cleanyourtv/README.md" -Destination "$destination/licenses/CLEANYOURTV-SOURCES.md"
Copy-Item -LiteralPath "$PSScriptRoot/../editor/THIRD_PARTY_NOTICES.md" -Destination "$destination/licenses/DESKTOP-THIRD-PARTY-NOTICES.md"
Copy-Item -LiteralPath "$PSScriptRoot/../editor/LICENSES/Apache-2.0-gpui-kit.txt" -Destination "$destination/licenses/GPUI-KIT-APACHE-2.0.txt"
Copy-Item -LiteralPath "$PSScriptRoot/../editor/LICENSES/MIT-crntly.txt" -Destination "$destination/licenses/CRNTLY-MIT.txt"
Copy-Item -LiteralPath "$PSScriptRoot/../docs/third-party/android" -Destination "$destination/licenses" -Recurse -Force
foreach ($notice in @(
    @('LICENSE', 'REMOTIF-LICENSE.txt'),
    @('editor/vendor/LICENSE-MIT', 'BEZEL-LICENSE.txt'),
    @('editor/vendor/bezel-icons/LICENSE-LUCIDE', 'LUCIDE-LICENSE.txt'),
    @('editor/vendor/bezel-ui/assets/fonts/OFL.txt', 'GEIST-FONT-LICENSE.txt'),
    @('launcher/FONT-LICENSE-OFL.txt', 'OUTFIT-FONT-LICENSE.txt')
)) {
    Copy-Item -LiteralPath (Join-Path "$PSScriptRoot/.." $notice[0]) -Destination (Join-Path "$destination/licenses" $notice[1])
}
$files = Get-ChildItem -LiteralPath "$destination/platform-tools" -File
New-Item -ItemType Directory -Force "$destination/licenses/design-fonts" | Out-Null
Get-ChildItem -LiteralPath "$PSScriptRoot/../brand/fonts/designs" -Recurse -File | Where-Object { $_.Name -eq 'OFL.txt' -or $_.Name -like '*-OFL.txt' } | ForEach-Object {
    $noticeName = if ($_.Name -eq 'OFL.txt') { "$($_.Directory.Name)-OFL.txt" } else { $_.Name }
    Copy-Item -LiteralPath $_.FullName -Destination "$destination/licenses/design-fonts/$noticeName"
}
$files += Get-Item -LiteralPath "$destination/$($brand.short_id)-launcher.apk"
if ($VideoExporter -and (Test-Path -LiteralPath $VideoExporter)) {
    Copy-Item -LiteralPath $VideoExporter -Destination "$destination/ffmpeg.exe"
    & $VideoExporter -version 2>&1 | Set-Content "$destination/FFMPEG-VERSION.txt"
    & $VideoExporter -L 2>&1 | Set-Content "$destination/FFMPEG-LICENSE.txt"
    $files += Get-Item -LiteralPath "$destination/ffmpeg.exe"
}
$files += Get-ChildItem -LiteralPath "$destination/licenses" -Recurse -File
$files | ForEach-Object {
    [ordered]@{ Path = $_.FullName.Substring($destination.Length + 1).Replace('\', '/'); Hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash }
} | ConvertTo-Json | Set-Content "$destination/staging-checksums.json"
Write-Output "Staged $($brand.display_name) dependencies in $destination"
