# M11 admin checks: reinstall the service from this build, confirm the
# kernel-network payload layout, and create and remove a QoS policy and a
# firewall rule pair named for a program that does not exist.
# Run elevated:
#   powershell -ExecutionPolicy Bypass -File tools\m11-admin.ps1 [-Log <path>]
param([string]$Log = "$env:TEMP\verity-m11-admin.log")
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

cargo run -p verity-probes --bin net
$probe = $LASTEXITCODE
cargo test -p verity-sys --lib -- --ignored network --nocapture
$roundtrip = $LASTEXITCODE
# Nothing Verity made may be left behind.
$left = @(Get-NetQosPolicy -ErrorAction SilentlyContinue | Where-Object Name -like 'Verity-verity-selftest*').Count +
        @(Get-NetFirewallRule -DisplayName 'Verity: verity-selftest*' -ErrorAction SilentlyContinue).Count
Write-Host "net probe exit code: $probe; QoS/firewall round trip exit code: $roundtrip; left behind: $left"
Stop-Transcript | Out-Null
exit ($probe + $roundtrip + $left)
