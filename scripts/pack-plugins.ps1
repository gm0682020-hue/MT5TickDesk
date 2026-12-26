# MIT License — MT5TickDesk Plugin Packaging Script (Windows PowerShell 5.1)
param(
    [string]$PluginsRoot = (Join-Path (Resolve-Path (Join-Path $PSScriptRoot "..")).Path "official-plugins"),
    [string]$OutDir = (Join-Path (Resolve-Path (Join-Path $PSScriptRoot "..")).Path "dist\mtdplug")
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$sums = New-Object System.Collections.Generic.List[string]

Get-ChildItem -Path $PluginsRoot -Directory | Sort-Object Name | ForEach-Object {
    $pdir = $_.FullName
    $manifestPath = Join-Path $pdir "manifest.json"
    if (-not (Test-Path $manifestPath)) { return }

    $m = Get-Content -Path $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $pkgName = "$($m.id)-$($m.version).mtdplug"
    $zipTmp = Join-Path $OutDir "$($m.id)-$($m.version).zip"
    $outPath = Join-Path $OutDir $pkgName

    if (Test-Path $zipTmp) { Remove-Item -Force $zipTmp }
    if (Test-Path $outPath) { Remove-Item -Force $outPath }

    Compress-Archive -Path (Join-Path $pdir "*") -DestinationPath $zipTmp -CompressionLevel Optimal
    Move-Item -Path $zipTmp -Destination $outPath -Force

    $hash = (Get-FileHash -Path $outPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $sums.Add("$hash  $pkgName")

    # Update descriptor sha256 if mt5tickdesk-plugin.json exists
    $descPath = Join-Path $pdir "mt5tickdesk-plugin.json"
    if (Test-Path $descPath) {
        $desc = Get-Content -Path $descPath -Raw -Encoding UTF8 | ConvertFrom-Json
        $desc.version = $m.version
        $desc.sha256 = $hash
        $json = $desc | ConvertTo-Json -Depth 10
        [System.IO.File]::WriteAllText($descPath, $json + "`n", $utf8NoBom)
    }

    Write-Host "Packed $pkgName ($hash)"
}

$sumsPath = Join-Path $OutDir "SHA256SUMS.txt"
[System.IO.File]::WriteAllLines($sumsPath, $sums, $utf8NoBom)
Write-Host "Wrote $($sums.Count) .mtdplug packages + SHA256SUMS.txt -> $OutDir"
