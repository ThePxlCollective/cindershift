# Resource Budget

## Targets

| Metric | Target | Rationale |
|--------|--------|-----------|
| Binary size | < 10 MB | Small utility; no reason to grow large |
| Idle CPU | ≈ 0% | Background app; 60s timer poll only |
| Idle memory (private WS) | < 10 MB | No large data structures at idle |
| Animation CPU | 0% when not playing | Must not burn background cycles |
| Animation GPU | Bounded, idle-zero | Transition only during event |

Crossing a target is a YELLOW flag. Crossing 2× a target is a RED flag and blocks
release.

## Measurements

### 2026-07-08 — Windows 11, post-v0.1.0

| Metric | Value | Method | Environment |
|--------|-------|--------|-------------|
| Binary size (release) | ~2 MB | Explorer file properties | Windows 11 |
| Idle CPU | ~0% | Task Manager, 1s interval, 5min observation | Windows 11, Legion 5 |
| Idle memory (private WS) | ~3.6 MB | Task Manager, Details tab | Windows 11, Legion 5 |
| Binary size (debug) | not measured | — | — |

Notes:
- The 60-second `WM_TIMER` fires and processes in microseconds → effectively 0% CPU
- The gamma ramp is written to each display at startup and on each 60s tick; writes
  are fast GDI calls and produce no measurable CPU spike at 60s intervals
- No heap allocation at idle; the main loop is a blocking `GetMessageW` call

### How to measure

**Binary size (PowerShell):**
```powershell
cargo build --release
(Get-Item "target\release\cindershift.exe").Length / 1MB
```

**Idle CPU and memory:**
1. Run `cindershift` (background mode, no settings window open)
2. Open Task Manager → Details tab
3. Find `cindershift.exe`
4. Watch CPU % and Private Working Set for 5 minutes
5. Record the peak values seen, not a single snapshot

**Or with xtask:**
```
cargo xtask resource-check
```
(Prints binary size; reminds you to measure CPU/memory manually)

## Budget warnings

If any measurement approaches or exceeds a target:
1. Profile the app to find the source (perf, ETW, Windows Performance Analyzer)
2. Record the finding in DECISION_LOG.md before optimizing
3. Do not blindly optimize; understand the cause first
4. Re-measure after changes and update this table

## Animation budget (future — Milestone 4)

When the transition overlay is implemented:
- Measure CPU during animation playback
- Measure GPU load (Windows Performance Monitor → GPU engine)
- Animation must return to 0% CPU/GPU within 1 second of completion
- Maximum animation CPU: < 5% for the duration of the animation
