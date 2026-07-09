# /release-gate

Run the full release readiness check.

## Steps

1. Run `/quality-gate` — must be fully green
2. Run `/resource-check` — binary must be within budget
3. Read `docs/RELEASE_CRITERIA.md` — check each gate:
   - CI gates: need CI run results
   - Windows functional gates: need manual verification record
   - macOS gates: currently BLOCKED (not implemented)
   - Linux gates: currently BLOCKED (not implemented)
   - Resource gates: verify measurements are current
   - Privacy gates: verify privacy audit was run
   - Documentation gates: README matches implementation
   - Review gate: latest-review.md must be current

4. Run `/opus-review` if not already done for this session

5. Print release gate summary:

```
=== Release Gate ===
CI (Windows):     GREEN / YELLOW / RED / PENDING
CI (macOS):       GREEN / YELLOW / RED / PENDING
CI (Linux):       GREEN / YELLOW / RED / PENDING
Windows verified: GREEN / YELLOW / RED
macOS:            BLOCKED (not implemented)
Linux:            BLOCKED (not implemented)
Resources:        GREEN / YELLOW / RED
Privacy:          GREEN / YELLOW / RED
Documentation:    GREEN / YELLOW / RED
Review:           GREEN / YELLOW / RED

Overall: GREEN / YELLOW / RED
====================
Blocking items:
  - <list each RED/BLOCKED item>
```

## Release rule

Do not publish any release until overall verdict is GREEN.
macOS/Linux blocking items must be resolved before a cross-platform release,
but do not block a Windows-only release if all Windows gates are green.
