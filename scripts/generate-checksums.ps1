param(
    [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path,
    [string]$TargetDir = $(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path (Resolve-Path (Join-Path $PSScriptRoot "..")).Path "target" }),
    [string]$TargetTriple = $(if ($env:CARGO_BUILD_TARGET) { $env:CARGO_BUILD_TARGET } else { "" }),
    [string]$OutFile = "",
    [string]$RepoManifestOut = "",
    [switch]$VerifyOnly
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Resolve-BundleRoots {
    $roots = New-Object System.Collections.Generic.List[string]
    $seen = New-Object System.Collections.Generic.HashSet[string]([System.StringComparer]::OrdinalIgnoreCase)

    $candidates = New-Object System.Collections.Generic.List[string]
    if (-not [string]::IsNullOrWhiteSpace($TargetTriple)) {
        $candidates.Add((Join-Path (Join-Path $TargetDir $TargetTriple) "release\bundle"))
    }
    $candidates.Add((Join-Path $TargetDir "release\bundle"))

    if (Test-Path $TargetDir) {
        Get-ChildItem -Path $TargetDir -Directory -ErrorAction SilentlyContinue | Sort-Object Name | ForEach-Object {
            if ($_.Name -ne "release" -and $_.Name -ne "debug") {
                $candidates.Add((Join-Path $_.FullName "release\bundle"))
            }
        }
    }

    foreach ($cand in $candidates) {
        if (Test-Path $cand) {
            $resolved = (Resolve-Path $cand).Path
            if ($seen.Add($resolved)) {
                $roots.Add($resolved)
            }
        }
    }

    return $roots
}

$bundleRoots = @(Resolve-BundleRoots)
$nsisDir = $null
foreach ($br in $bundleRoots) {
    $candNsis = Join-Path $br "nsis"
    if (Test-Path $candNsis) {
        $nsisDir = $candNsis
        break
    }
}

if ([string]::IsNullOrWhiteSpace($OutFile)) {
    if ($null -ne $nsisDir) {
        $OutFile = Join-Path $nsisDir "SHA256SUMS.txt"
    } else {
        $OutFile = Join-Path $RepoRoot "packaging\SHA256SUMS.txt"
    }
}

if ([string]::IsNullOrWhiteSpace($RepoManifestOut)) {
    $RepoManifestOut = Join-Path $RepoRoot "packaging\SHA256SUMS.txt"
}

function Get-ArtifactEntries {
    $items = New-Object System.Collections.Generic.List[object]
    $seenLabels = New-Object System.Collections.Generic.HashSet[string]([System.StringComparer]::OrdinalIgnoreCase)

    $patterns = @(
        @{ SubDir = "nsis"; Filter = "*.exe"; Prefix = "" },
        @{ SubDir = "appimage"; Filter = "*.AppImage"; Prefix = "" },
        @{ SubDir = "deb"; Filter = "*.deb"; Prefix = "" }
    )

    foreach ($br in $bundleRoots) {
        foreach ($p in $patterns) {
            $dir = Join-Path $br $p.SubDir
            if (Test-Path $dir) {
                Get-ChildItem -Path $dir -Filter $p.Filter -File | Sort-Object Name | ForEach-Object {
                    $label = "$($p.Prefix)$($_.Name)"
                    if ($seenLabels.Add($label)) {
                        $items.Add([pscustomobject]@{
                            FullPath = $_.FullName
                            Label    = $label
                        })
                    }
                }
            }
        }
    }

    $staticFiles = @(
        @{ Path = (Join-Path $RepoRoot "src-tauri\resources\mt5\MT5TickDesk.ex5"); Label = "mt5/MT5TickDesk.ex5" },
        @{ Path = (Join-Path $RepoRoot "src-tauri\resources\mt5\CleanReplayHelper.ex5"); Label = "mt5/CleanReplayHelper.ex5" },
        @{ Path = (Join-Path $RepoRoot "packaging\linux\install-mt5.sh"); Label = "packaging/linux/install-mt5.sh" },
        @{ Path = (Join-Path $RepoRoot "packaging\linux\cleanreplay-wrapper.sh"); Label = "packaging/linux/cleanreplay-wrapper.sh" }
    )

    foreach ($s in $staticFiles) {
        if (Test-Path $s.Path) {
            $items.Add([pscustomobject]@{
                FullPath = $s.Path
                Label    = $s.Label
            })
        }
    }

    return $items
}

$entries = @(Get-ArtifactEntries)
if ($entries.Count -eq 0) {
    throw "No release artifacts found under '$TargetDir' or '$RepoRoot\src-tauri\resources\mt5'."
}

if (-not $VerifyOnly) {
    $lines = New-Object System.Collections.Generic.List[string]
    foreach ($entry in $entries) {
        $hash = (Get-FileHash -Path $entry.FullPath -Algorithm SHA256).Hash.ToLowerInvariant()
        $lines.Add("$hash  $($entry.Label)")
    }

    $outDir = Split-Path -Parent $OutFile
    if (-not [string]::IsNullOrWhiteSpace($outDir) -and -not (Test-Path $outDir)) {
        New-Item -ItemType Directory -Force -Path $outDir | Out-Null
    }
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    $content = ($lines -join "`n") + "`n"
    [System.IO.File]::WriteAllText($OutFile, $content, $utf8NoBom)

    if ($RepoManifestOut -ne $OutFile) {
        $repoOutDir = Split-Path -Parent $RepoManifestOut
        if (-not (Test-Path $repoOutDir)) {
            New-Item -ItemType Directory -Force -Path $repoOutDir | Out-Null
        }
        [System.IO.File]::WriteAllText($RepoManifestOut, $content, $utf8NoBom)
    }
    Write-Host "Wrote SHA256SUMS.txt ($($lines.Count) entries) -> $OutFile"
    if ($RepoManifestOut -ne $OutFile) {
        Write-Host "Wrote repo checksum manifest -> $RepoManifestOut"
    }
}

# Verify every line in $OutFile against on-disk files
if (-not (Test-Path $OutFile)) {
    throw "Checksum manifest not found: $OutFile"
}

$lookup = @{}
foreach ($entry in $entries) {
    $lookup[$entry.Label] = $entry.FullPath
}

$manifestLines = Get-Content -Path $OutFile | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
$verified = 0
foreach ($line in $manifestLines) {
    if ($line -notmatch '^([0-9a-f]{64})  (.+)$') {
        throw "Malformed checksum line in ${OutFile}: $line"
    }
    $expectedHash = $Matches[1]
    $label = $Matches[2]
    if (-not $lookup.ContainsKey($label)) {
        throw "Artifact referenced in checksum manifest not found on disk: $label"
    }
    $actualHash = (Get-FileHash -Path $lookup[$label] -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualHash -ne $expectedHash) {
        throw "SHA-256 mismatch for ${label}: expected $expectedHash, got $actualHash"
    }
    Write-Host "OK  $expectedHash  $label"
    $verified++
}

Write-Host "Verified $verified checksum(s) successfully."
