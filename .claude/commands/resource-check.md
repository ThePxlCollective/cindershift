# /resource-check

Check binary size and document resource usage.

## Steps

1. Run `cargo build --release` (or confirm it was just run)
2. Report binary size:
   ```powershell
   $size = (Get-Item "target\release\cindershift.exe").Length / 1MB
   Write-Host "Binary: $([math]::Round($size, 2)) MB"
   ```
3. Compare against budget (target: < 10 MB):
   - GREEN if < 5 MB
   - YELLOW if 5–10 MB
   - RED if > 10 MB — block release

4. Print manual check reminder:
   ```
   Manual checks required (cannot be automated):
   - Idle CPU: open Task Manager → Details → cindershift.exe → CPU%
     Target: ≈ 0% (will show occasional 0-1% blips on 60s timer)
   - Idle memory: Task Manager → Details → Private Working Set
     Target: < 10 MB (last measured: ~3.6 MB)
   - Animation CPU: N/A until Milestone 4
   ```

5. Update `docs/RESOURCE_BUDGET.md` if measurements have changed.

## What NOT to do

Do not claim idle CPU/memory measurements from CI or automated tools unless
they reflect real runtime behavior with the app actually running and doing work.
