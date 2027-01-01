param(
    [string]$Version = "",
    [string]$OutputDir = "release-assets",
    [string]$TargetDir = "src-tauri\target\release"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path

if ([string]::IsNullOrWhiteSpace($Version)) {
    $tauriConfPath = Join-Path (Join-Path $repoRoot "src-tauri") "tauri.conf.json"
    $tauriConf = Get-Content -Path $tauriConfPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $Version = [string]$tauriConf.version
}

$safeVersion = ($Version -replace '^[vV]', '') -replace '[^0-9A-Za-z._-]', '-'
if ([string]::IsNullOrWhiteSpace($safeVersion)) {
    throw "Could not determine application version."
}

$resolvedTargetDir = if ([System.IO.Path]::IsPathRooted($TargetDir)) {
    $TargetDir
} else {
    Join-Path $repoRoot $TargetDir
}

$resolvedOutputDir = if ([System.IO.Path]::IsPathRooted($OutputDir)) {
    $OutputDir
} else {
    Join-Path $repoRoot $OutputDir
}

if (Test-Path $resolvedOutputDir) {
    Remove-Item -Path $resolvedOutputDir -Recurse -Force
}
New-Item -ItemType Directory -Path $resolvedOutputDir -Force | Out-Null

$collected = New-Object System.Collections.Generic.List[object]

# 1. Standalone portable executable (.exe)
$portableSrc = Join-Path $resolvedTargetDir "axpp300s-studio.exe"
if (-not (Test-Path $portableSrc)) {
    throw "Built executable not found: $portableSrc"
}
$portableName = "AX-PP300S-Studio_${safeVersion}_x64-portable.exe"
$portableDst = Join-Path $resolvedOutputDir $portableName
Copy-Item -Path $portableSrc -Destination $portableDst -Force
$collected.Add([PSCustomObject]@{
    Kind = "Portable EXE"
    Name = $portableName
    Path = $portableDst
})

# 2. NSIS installer (.exe)
$nsisDir = Join-Path (Join-Path $resolvedTargetDir "bundle") "nsis"
if (Test-Path $nsisDir) {
    $nsisFiles = @(Get-ChildItem -Path $nsisDir -Filter "*-setup.exe" -File | Sort-Object LastWriteTime -Descending)
    if ($nsisFiles.Count -gt 0) {
        $nsisName = "AX-PP300S-Studio_${safeVersion}_x64-setup.exe"
        $nsisDst = Join-Path $resolvedOutputDir $nsisName
        Copy-Item -Path $nsisFiles[0].FullName -Destination $nsisDst -Force
        $collected.Add([PSCustomObject]@{
            Kind = "NSIS Installer EXE"
            Name = $nsisName
            Path = $nsisDst
        })
    }
}

# 3. MSI installer (.msi)
$msiDir = Join-Path (Join-Path $resolvedTargetDir "bundle") "msi"
if (Test-Path $msiDir) {
    $msiFiles = @(Get-ChildItem -Path $msiDir -Filter "*.msi" -File | Sort-Object LastWriteTime -Descending)
    if ($msiFiles.Count -gt 0) {
        $msiName = "AX-PP300S-Studio_${safeVersion}_x64.msi"
        $msiDst = Join-Path $resolvedOutputDir $msiName
        Copy-Item -Path $msiFiles[0].FullName -Destination $msiDst -Force
        $collected.Add([PSCustomObject]@{
            Kind = "MSI Installer"
            Name = $msiName
            Path = $msiDst
        })
    }
}

if ($collected.Count -eq 0) {
    throw "No release files were collected from $resolvedTargetDir"
}

# 4. Generate SHA256SUMS.txt (UTF-8 without BOM, LF line endings)
$checksumLines = New-Object System.Collections.Generic.List[string]
$summaryRows = New-Object System.Collections.Generic.List[string]

foreach ($item in $collected) {
    $fileInfo = Get-Item -Path $item.Path
    $sizeMb = [Math]::Round($fileInfo.Length / 1MB, 2)
    $hash = (Get-FileHash -Path $item.Path -Algorithm SHA256).Hash.ToLowerInvariant()
    $checksumLines.Add("$hash  $($item.Name)")
    $summaryRows.Add("| $($item.Kind) | ``$($item.Name)`` | $sizeMb MB | ``$hash`` |")
    Write-Host ("[{0}] {1} ({2} MB) SHA256={3}" -f $item.Kind, $item.Name, $sizeMb, $hash)
}

$checksumPath = Join-Path $resolvedOutputDir "SHA256SUMS.txt"
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($checksumPath, (($checksumLines -join "`n") + "`n"), $utf8NoBom)

if (-not [string]::IsNullOrWhiteSpace($env:GITHUB_STEP_SUMMARY)) {
    $summaryText = @(
        "## Windows Packaging Summary (v$safeVersion)",
        "",
        "| Type | Filename | Size | SHA-256 |",
        "| --- | --- | ---: | --- |"
    ) + $summaryRows
    [System.IO.File]::AppendAllText($env:GITHUB_STEP_SUMMARY, (($summaryText -join "`n") + "`n"), $utf8NoBom)
}

Write-Host "Collected $($collected.Count) package(s) into $resolvedOutputDir"
