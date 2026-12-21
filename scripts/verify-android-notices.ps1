[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$noticeRoot = Join-Path $repo 'docs/third-party/android'
$manifest = Get-Content -LiteralPath (Join-Path $noticeRoot 'dependencies.json') -Raw | ConvertFrom-Json
function Notice-Path([string]$Root, [string]$Relative) {
    $path = [IO.Path]::GetFullPath((Join-Path $Root $Relative))
    if (!$path.StartsWith($Root + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw 'Android notice paths must remain within their recorded root.' }
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) { throw "Android notice input is missing: $Relative" }
    return $path
}
foreach ($dependencyInput in $manifest.dependencyInputs) {
    $path = Notice-Path $repo $dependencyInput.path
    $normalized = [IO.File]::ReadAllText($path).Replace("`r`n", "`n").Replace("`r", "`n")
    $sha = [Security.Cryptography.SHA256]::Create()
    try { $hash = [BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($normalized))).Replace('-', '').ToLowerInvariant() }
    finally { $sha.Dispose() }
    if ($hash -ne $dependencyInput.sha256) { throw "Android dependency inputs changed: $($dependencyInput.path). Refresh docs/third-party/android against both actual runtime classpaths before staging." }
}
foreach ($file in $manifest.files) {
    $path = Notice-Path $noticeRoot $file.path
    if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $file.sha256) { throw "Android notice checksum differs: $($file.path). Review the recorded upstream source before staging." }
}
$debug = @($manifest.configurations.debugRuntimeClasspath | Sort-Object -Unique)
$release = @($manifest.configurations.releaseRuntimeClasspath | Sort-Object -Unique)
$documented = @($manifest.dependencies.coordinate | Sort-Object -Unique)
if ((Compare-Object $debug $documented) -or (Compare-Object $release $documented)) { throw 'Android notice inventory does not cover both recorded runtime classpaths.' }
Write-Verbose "Verified Android notice inputs, $($documented.Count) runtime dependencies and $($manifest.files.Count) notice files."
