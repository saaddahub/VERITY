# M10 admin checks: reinstall the service from this build, then run the
# process rule end-to-end tests and the real rule.apply test.
# Run elevated:
#   powershell -ExecutionPolicy Bypass -File tools\m10-admin.ps1 [-Log <path>]
param([string]$Log = "$env:TEMP\verity-m10-admin.log")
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

cargo test -p verity-actions --test real rule_apply -- --ignored --nocapture
$real = $LASTEXITCODE
cargo test -p verity-cli --test rules_e2e -- --ignored --test-threads=1 --nocapture
$e2e = $LASTEXITCODE
Write-Host "rule_apply exit code: $real; rules_e2e exit code: $e2e"
Stop-Transcript | Out-Null
exit ($real + $e2e)
