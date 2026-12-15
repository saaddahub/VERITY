# Builds the Verity installer: release binaries, licence notices, optional
# code signing, then the NSIS installer. Run from any folder.
#
# Code signing (off unless configured): put the certificate in the current
# user's or machine's certificate store and set
#   $env:VERITY_SIGN_THUMBPRINT = '<SHA-1 thumbprint>'
# Optional: $env:VERITY_SIGN_TIMESTAMP (default http://timestamp.digicert.com).
# Then verity.exe, verity-service.exe, the app and the installer are all signed
# with SHA-256 and timestamped. Without it the build is unsigned and says so.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

$pm = Join-Path $root 'tools\presentmon\PresentMon-2.6.0-x64.exe'
if (-not (Test-Path $pm)) { throw "PresentMon is missing: see tools\presentmon\README.md" }
$want = 'b2a706bc6ad475749e3b7e3409263aa1e6906d45bdcf993f6dbc0f660188f1af'
if ((Get-FileHash $pm -Algorithm SHA256).Hash.ToLower() -ne $want) { throw "PresentMon hash does not match README.md" }

cargo build --release -p verity-cli -p verity-service --manifest-path (Join-Path $root 'Cargo.toml')
if ($LASTEXITCODE) { throw 'cargo build failed' }
& (Join-Path $PSScriptRoot 'notices.ps1')

$extra = @()
$thumb = $env:VERITY_SIGN_THUMBPRINT
if ($thumb) {
    $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $signtool) { throw 'signtool.exe not found: install the Windows SDK' }
    $ts = if ($env:VERITY_SIGN_TIMESTAMP) { $env:VERITY_SIGN_TIMESTAMP } else { 'http://timestamp.digicert.com' }
    $sign = "`"$($signtool.FullName)`" sign /sha1 $thumb /fd sha256 /tr $ts /td sha256"
    foreach ($exe in 'verity.exe', 'verity-service.exe') {
        cmd /c "$sign `"$(Join-Path $root "target\release\$exe")`""
        if ($LASTEXITCODE) { throw "signing $exe failed" }
    }
    # Tauri signs the app and the installer with the same command.
    $cfg = @{ bundle = @{ windows = @{ signCommand = "$sign %1" } } } | ConvertTo-Json -Depth 5 -Compress
    $extra = @('--config', $cfg)
} else {
    Write-Warning 'VERITY_SIGN_THUMBPRINT is not set: this build is unsigned. Windows SmartScreen will warn on install.'
}

# Update signature (free, separate from code signing): with the updater key set,
# Tauri writes a .sig beside the installer and latest.json is made below.
# $env:TAURI_SIGNING_PRIVATE_KEY = path or contents of the key; add
# $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD if the key has one.
$updater = [bool]$env:TAURI_SIGNING_PRIVATE_KEY
if ($updater) {
    $cfg = if ($extra) { $extra[1] | ConvertFrom-Json } else { [pscustomobject]@{ bundle = [pscustomobject]@{} } }
    $cfg.bundle | Add-Member createUpdaterArtifacts $true
    $extra = @('--config', ($cfg | ConvertTo-Json -Depth 5 -Compress))
} else {
    Write-Warning 'TAURI_SIGNING_PRIVATE_KEY is not set: no update signature, so installed copies cannot update to this build.'
}

Push-Location (Join-Path $root 'apps\verity-ui')
try {
    npm ci
    if ($extra) {
        # Windows PowerShell strips the quotes from JSON passed to npx, so hand Tauri a file.
        $cfgFile = Join-Path $env:TEMP 'verity-release.conf.json'
        [IO.File]::WriteAllText($cfgFile, $extra[1], (New-Object Text.UTF8Encoding $false))
        $extra = @('--config', $cfgFile)
    }
    npx tauri build @extra
    if ($LASTEXITCODE) { throw 'tauri build failed' }
} finally { Pop-Location }
$nsis = Join-Path $root 'target\release\bundle\nsis'
$version = (Get-Content (Join-Path $root 'apps\verity-ui\src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json).version
$setup = Get-Item (Join-Path $nsis "Verity_${version}_x64-setup.exe")
Write-Host "installer: $($setup.FullName)"
if ($updater) {
    # The app's updater endpoint is releases/latest/download/latest.json, so the
    # release must be tagged v<version> and carry both files.
    @{
        version   = $version
        pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        platforms = @{ 'windows-x86_64' = @{
            signature = (Get-Content "$($setup.FullName).sig" -Raw).Trim()
            url       = "https://github.com/saaddahub/VERITY/releases/download/v$version/$($setup.Name)"
        } }
    } | ConvertTo-Json -Depth 5 | ForEach-Object {
        # No byte-order mark: the updater's JSON parser rejects one.
        [IO.File]::WriteAllText((Join-Path $nsis 'latest.json'), $_, (New-Object Text.UTF8Encoding $false))
    }
    Write-Host "update manifest: $(Join-Path $nsis 'latest.json')"
}
