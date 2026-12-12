# M9 admin checks (docs/09-safety.md section 8): builds the installer, then
#  - installs it silently and checks the service runs from Program Files;
#  - runs the kill-the-service recovery tests against the installed service;
#  - watches every Verity process for network connections meanwhile;
#  - uninstalls silently and checks nothing is left: no service, no trace
#    session, no "Verity game session" power plan, no start-with-Windows
#    entry, no program files (the data folder is kept, as by default).
# The power-loss test and the firewall-log check are manual; see
# docs/notes/STATUS.md. Run elevated:
#   powershell -ExecutionPolicy Bypass -File tools\m9-admin.ps1 [-Log <path>]
param([string]$Log = "$env:TEMP\verity-m9-admin.log")
$ErrorActionPreference = 'Continue'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
Start-Transcript -Path $Log -Force | Out-Null
$fail = @()

& (Join-Path $PSScriptRoot 'release.ps1')
$setup = Get-ChildItem 'target\release\bundle\nsis\*-setup.exe' | Select-Object -First 1
if (-not $setup) { Write-Host 'FAILED: no installer'; Stop-Transcript; exit 1 }
cargo build --workspace
if ($LASTEXITCODE -ne 0) { Write-Host 'FAILED: build'; Stop-Transcript; exit 1 }

# A development service would collide with the installed one.
& .\target\debug\verity.exe service uninstall 2>$null

Write-Host "== install $($setup.Name)"
Start-Process $setup.FullName -ArgumentList '/S' -Wait
$dir = Join-Path $env:ProgramFiles 'Verity'
$svc = Get-CimInstance Win32_Service -Filter "Name='Verity'"
if (-not $svc -or $svc.State -ne 'Running') { $fail += 'service not running after install' }
elseif ($svc.PathName.Trim('"') -ne (Join-Path $dir 'verity-service.exe')) { $fail += "service runs from $($svc.PathName)" }
foreach ($f in 'verity.exe', 'verity-service.exe', 'PresentMon-2.6.0-x64.exe', 'THIRD-PARTY-NOTICES.txt') {
    if (-not (Test-Path (Join-Path $dir $f))) { $fail += "missing $f" }
}

Write-Host '== recovery tests against the installed service, watching the network'
$seen = [System.Collections.Generic.HashSet[string]]::new()
$watch = {
    $ids = (Get-Process -Name 'verity*' -ErrorAction SilentlyContinue).Id
    if ($ids) {
        Get-NetTCPConnection -ErrorAction SilentlyContinue | Where-Object { $ids -contains $_.OwningProcess } |
            ForEach-Object { [void]$seen.Add("TCP $($_.LocalAddress):$($_.LocalPort) -> $($_.RemoteAddress):$($_.RemotePort)") }
        Get-NetUDPEndpoint -ErrorAction SilentlyContinue | Where-Object { $ids -contains $_.OwningProcess } |
            ForEach-Object { [void]$seen.Add("UDP $($_.LocalAddress):$($_.LocalPort)") }
    }
}
$job = Start-Job {
    Set-Location $using:root
    cargo test -p verity-cli --test actions_e2e --test session_e2e -- --ignored killed_service --nocapture 2>&1
    "EXIT $LASTEXITCODE"
}
while ($job.State -eq 'Running') { & $watch; Start-Sleep -Milliseconds 500 }
$out = Receive-Job $job; $out | Write-Host
if (-not ($out -match 'EXIT 0')) { $fail += 'kill-the-service recovery tests' }
if ($seen.Count) { $fail += "network use: $($seen -join '; ')" }

Write-Host '== uninstall'
$open = & (Join-Path $dir 'verity.exe') journal list --open
Write-Host "open journal entries before uninstall:`n$open"
# _?= runs the uninstaller in place, so -Wait waits for it (it then leaves
# only itself behind).
Start-Process (Join-Path $dir 'uninstall.exe') -ArgumentList '/S', "_?=$dir" -Wait
Start-Sleep -Seconds 3
if (Get-Service Verity -ErrorAction SilentlyContinue) { $fail += 'service still registered' }
if (Test-Path (Join-Path $dir 'verity-service.exe')) { $fail += 'program files left' }
# PresentMon's session is VerityPM; the service's own sessions start with Verity too.
if (logman query -ets | Select-String -SimpleMatch 'Verity') { $fail += 'trace session left' }
if (powercfg /l | Select-String -SimpleMatch 'Verity game session') { $fail += 'session power plan left' }
if (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name Verity -ErrorAction SilentlyContinue) { $fail += 'start-with-Windows entry left' }

if ($fail.Count) { Write-Host "FAILED:`n - $($fail -join "`n - ")" } else { Write-Host 'M9 admin checks passed' }
Stop-Transcript | Out-Null
exit $fail.Count
