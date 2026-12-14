# M7 admin checks: reinstall the service from this build, then run the Lab's
# end-to-end tests with framegen as the game (about 12 minutes):
#  - an A/A experiment, interrupted by a service restart, must not return
#    improves or hurts;
#  - arm B with a 10% lower frame cost must return improves.
# Keep this window in front of nothing else: framegen windows open and close.
# Run elevated:
#   powershell -ExecutionPolicy Bypass -File tools\m7-admin.ps1 [-Log <path>]
param([string]$Log = "$env:TEMP\verity-m7-admin.log")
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

# One at a time: both tests drive the same service and framegen.
cargo test -p verity-cli --test lab_e2e -- --ignored --test-threads=1 --nocapture
$code = $LASTEXITCODE
Write-Host "lab end-to-end exit code: $code"
Stop-Transcript | Out-Null
exit $code
