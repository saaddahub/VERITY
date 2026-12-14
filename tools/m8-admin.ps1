# M8 admin checks: reinstall the service from this build, then
#  - the handle audit: with strict passive on, Verity never opens the game,
#    even with the game priority action switched on;
#  - the IFEO priority round trip (ifeo_priority).
# Run elevated:
#   powershell -ExecutionPolicy Bypass -File tools\m8-admin.ps1 [-Log <path>]
param([string]$Log = "$env:TEMP\verity-m8-admin.log")
$ErrorActionPreference = 'Continue'
Set-Location (Split-Path $PSScriptRoot -Parent)
Start-Transcript -Path $Log -Force | Out-Null

cargo build --workspace
if ($LASTEXITCODE -ne 0) { Write-Host 'FAILED: build'; Stop-Transcript; exit 1 }

$verity = '.\target\debug\verity.exe'
& $verity service stop 2>$null
& $verity service uninstall 2>$null
& $verity service install --start
if ($LASTEXITCODE -ne 0) { Write-Host 'FAILED: service install'; Stop-Transcript; exit 1 }
Start-Sleep -Seconds 3

cargo test -p verity-cli --test handle_audit_e2e -- --ignored --nocapture
$audit = $LASTEXITCODE
cargo test -p verity-actions --test real -- --ignored ifeo_priority --nocapture
$ifeo = $LASTEXITCODE
Write-Host "handle audit exit code: $audit; IFEO round trip exit code: $ifeo"
Stop-Transcript | Out-Null
exit ($audit + $ifeo)
