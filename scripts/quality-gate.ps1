# Cindershift quality gate
# Run from the repo root: .\scripts\quality-gate.ps1

$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

$pass = $true

Write-Host "[1/4] cargo fmt --check" -ForegroundColor Cyan
cargo fmt --check
if ($LASTEXITCODE -ne 0) {
    Write-Host "FAIL: Run 'cargo fmt' to fix formatting." -ForegroundColor Red
    $pass = $false
} else {
    Write-Host "PASS" -ForegroundColor Green
}

Write-Host ""
Write-Host "[2/4] cargo clippy" -ForegroundColor Cyan
cargo clippy -- -D warnings
if ($LASTEXITCODE -ne 0) {
    Write-Host "FAIL: Fix all clippy warnings before committing." -ForegroundColor Red
    $pass = $false
} else {
    Write-Host "PASS" -ForegroundColor Green
}

Write-Host ""
Write-Host "[3/4] cargo test" -ForegroundColor Cyan
cargo test --workspace
if ($LASTEXITCODE -ne 0) {
    Write-Host "FAIL: Fix test failures before committing." -ForegroundColor Red
    $pass = $false
} else {
    Write-Host "PASS" -ForegroundColor Green
}

Write-Host ""
Write-Host "[4/4] cargo build --release" -ForegroundColor Cyan
cargo build --release
if ($LASTEXITCODE -ne 0) {
    Write-Host "FAIL: Fix build errors before committing." -ForegroundColor Red
    $pass = $false
} else {
    Write-Host "PASS" -ForegroundColor Green
    $size = [math]::Round((Get-Item "target\release\cindershift.exe").Length / 1MB, 2)
    Write-Host "  Binary: $size MB" -ForegroundColor Gray
}

Write-Host ""
if ($pass) {
    Write-Host "Quality gate: PASS" -ForegroundColor Green
    exit 0
} else {
    Write-Host "Quality gate: FAIL" -ForegroundColor Red
    exit 1
}
