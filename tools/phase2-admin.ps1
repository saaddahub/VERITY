# Phase 2 admin checks: the real apply/revert tests for every catalog action,
# including the elevated ones (services.session_pause, memory.standby_purge,
# sched.game_priority_ifeo). Changes real settings and puts them back.
# Run elevated:
#   powershell -ExecutionPolicy Bypass -File tools\phase2-admin.ps1 [-Log <path>]
param([string]$Log = "$env:TEMP\verity-phase2-admin.log", [string]$Filter = "")
$ErrorActionPreference = 'Continue'
Set-Location (Split-Path $PSScriptRoot -Parent)
Start-Transcript -Path $Log -Force | Out-Null

cargo test -p verity-actions --test real -- --ignored --test-threads=1 --nocapture $Filter
$code = $LASTEXITCODE
Write-Host "real action tests exit code: $code"
Stop-Transcript | Out-Null
exit $code
