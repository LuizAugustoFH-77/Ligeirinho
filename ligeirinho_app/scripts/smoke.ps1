$ErrorActionPreference = 'Stop'

function Invoke-Step {
  param(
    [string]$Label,
    [string]$Command
  )

  Write-Host $Label
  Invoke-Expression $Command
  if ($LASTEXITCODE -ne 0) {
    throw "Step failed: $Command"
  }
}

Invoke-Step 'Running frontend unit tests...' 'npm run test -- --run'
Invoke-Step 'Running frontend lint...' 'npm run lint'
Invoke-Step 'Running frontend build...' 'npm run build'
Invoke-Step 'Running Rust tests...' 'cargo test --manifest-path src-tauri/Cargo.toml'
Invoke-Step 'Running Rust check...' 'cargo check --manifest-path src-tauri/Cargo.toml'

Write-Host 'Smoke pipeline completed.'
