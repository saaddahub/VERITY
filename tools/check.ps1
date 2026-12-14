# Full check suite. A change is not done until this passes.
#   .\tools\check.ps1          build, test, clippy, fmt
#   .\tools\check.ps1 -Admin   also the admin-only integration tests (elevated terminal)
param([switch]$Admin)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)

function Step($name, [scriptblock]$cmd) {
    Write-Host "==> $name" -ForegroundColor Cyan
    & $cmd
    if ($LASTEXITCODE -ne 0) { Write-Host "FAILED: $name" -ForegroundColor Red; exit 1 }
}

Step 'build'  { cargo build --workspace }
Step 'test'   { cargo test --workspace }
# cargo test rewrites the app's generated TypeScript types; a diff means they drifted.
Step 'types'  { git diff --exit-code -- apps/verity-ui/src/generated }
Step 'ui'     { Push-Location apps/verity-ui; npx tsc --noEmit; $c = $LASTEXITCODE; if ($c -eq 0) { npm test; $c = $LASTEXITCODE }; Pop-Location; $global:LASTEXITCODE = $c }
Step 'clippy' { cargo clippy --workspace --all-targets -- -D warnings }
Step 'fmt'    { cargo fmt --all -- --check }
if ($Admin) { Step 'admin tests' { cargo test --workspace -- --ignored --test-threads=1 } }

Write-Host 'All checks passed.' -ForegroundColor Green
