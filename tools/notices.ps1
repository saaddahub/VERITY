# Writes THIRD-PARTY-NOTICES.txt: every Rust crate and npm package that ships
# inside Verity, with its version and licence, plus PresentMon's licence in
# full. Run from the repository root; tools/release.ps1 runs it.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$out = Join-Path $root 'THIRD-PARTY-NOTICES.txt'
$lines = [System.Collections.Generic.List[string]]::new()
$lines.Add('Verity third-party notices')
$lines.Add('Verity is licensed under the Apache License 2.0 (LICENSE). It includes the')
$lines.Add('components below, each under its own licence. Licence texts for the SPDX')
$lines.Add('identifiers are at https://spdx.org/licenses/.')
$lines.Add('')

# Rust: the dependency graph of the shipped binaries on Windows, workspace members left out.
$meta = cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc --manifest-path (Join-Path $root 'Cargo.toml') | ConvertFrom-Json
$own = @{}
foreach ($id in $meta.workspace_members) { $own[$id] = $true }
$lines.Add('== Rust crates ==')
$meta.packages | Where-Object { -not $own[$_.id] } | Sort-Object name, version | ForEach-Object {
    $lic = if ($_.license) { $_.license } elseif ($_.license_file) { "see $($_.license_file) in the crate" } else { 'not stated' }
    $lines.Add(('{0} {1} - {2} - {3}' -f $_.name, $_.version, $lic, $_.repository))
}

# npm: production dependencies bundled into the app's web view.
$lines.Add('')
$lines.Add('== npm packages (app interface) ==')
$ui = Join-Path $root 'apps\verity-ui'
Push-Location $ui
try {
    $paths = npm ls --omit=dev --all --parseable 2>$null | Select-Object -Skip 1
} finally { Pop-Location }
$paths | Sort-Object -Unique | ForEach-Object {
    $pj = Join-Path $_ 'package.json'
    if (Test-Path $pj) {
        $p = Get-Content $pj -Raw | ConvertFrom-Json
        $lic = if ($p.license) { $p.license } else { 'not stated' }
        $lines.Add(('{0} {1} - {2}' -f $p.name, $p.version, $lic))
    }
}

$lines.Add('')
$lines.Add('== PresentMon 2.6.0 (Intel Corporation), shipped unmodified ==')
Get-Content (Join-Path $root 'tools\presentmon\LICENSE.txt') | ForEach-Object { $lines.Add($_) }
[System.IO.File]::WriteAllLines($out, $lines)
Write-Host "wrote $out ($($lines.Count) lines)"
