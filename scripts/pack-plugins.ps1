# MIT License — MT5TickDesk Plugin Packaging Script (Windows PowerShell 5.1)
param(
    [string]$PluginsRoot = (Join-Path (Resolve-Path (Join-Path $PSScriptRoot "..")).Path "official-plugins"),
    [string]$OutDir = (Join-Path (Resolve-Path (Join-Path $PSScriptRoot "..")).Path "dist\mtdplug")
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$sums = New-Object System.Collections.Generic.List[string]

Get-ChildItem -Path $PluginsRoot -Directory | Sort-Object Name | ForEach-Object {
    $pdir = $_.FullName
    $manifestPath = Join-Path $pdir "manifest.json"
    if (-not (Test-Path $manifestPath)) { return }

    $m = Get-Content -Path $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $pkgName = "$($m.id)-$($m.version).mtdplug"
    $outPath = Join-Path $OutDir $pkgName
    if (Test-Path $outPath) { Remove-Item -Force $outPath }

    # Write ZIP with POSIX '/' separators and exclude external descriptor JSON so SHA-256 is deterministic
    $fs = [System.IO.File]::Open($outPath, [System.IO.FileMode]::Create)
    try {
        $zip = New-Object System.IO.Compression.ZipArchive($fs, [System.IO.Compression.ZipArchiveMode]::Create, $false)
        try {
            $rootPrefixLen = $pdir.TrimEnd('\', '/').Length + 1
            Get-ChildItem -Path $pdir -Recurse -File | Sort-Object FullName | ForEach-Object {
                if ($_.Name -eq "mt5tickdesk-plugin.json") { return }
                $rel = $_.FullName.Substring($rootPrefixLen).Replace('\', '/')
                $entry = $zip.CreateEntry($rel, [System.IO.Compression.CompressionLevel]::Optimal)
                $inStream = [System.IO.File]::OpenRead($_.FullName)
                $outStream = $entry.Open()
                try { $inStream.CopyTo($outStream) } finally { $outStream.Dispose(); $inStream.Dispose() }
            }
        } finally {
            $zip.Dispose()
        }
    } finally {
        $fs.Dispose()
    }

    $hash = (Get-FileHash -Path $outPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $sums.Add("$hash  $pkgName")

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
[System.IO.File]::WriteAllText($sumsPath, (($sums -join "`n") + "`n"), $utf8NoBom)
Write-Host "Wrote $($sums.Count) .mtdplug packages + SHA256SUMS.txt -> $OutDir"
