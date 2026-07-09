# Opus Review Template

Use this template when generating a review packet. Fill in all sections.
If this review was performed by a model other than Opus, mark it clearly at the top.

---

## Review metadata

| Field | Value |
|-------|-------|
| Date | YYYY-MM-DD |
| Session | Milestone N — description |
| Reviewer | `claude-opus-4-8` / `claude-sonnet-4-6 (self-review, NOT Opus)` |
| Scope | Files changed in this session |
| Risk level | LOW / MEDIUM / HIGH |

## Diff summary

List files changed and a one-line description of each change.

```
src/X.rs     — what changed
src/Y.rs     — what changed
docs/Z.md    — what changed
```

## Risk areas

For each risky area, note the specific concern and whether it was addressed.

### Unsafe / FFI

- [ ] Every `unsafe` block has a SAFETY comment explaining why it is valid
- [ ] Function pointers loaded at runtime are checked for null before use
- [ ] All external handle lifetimes are clearly bounded
- [ ] No raw pointer held past its owning allocation

### Windows behavior regression

- [ ] Gamma ramp write still applied to all displays (EnumDisplayDevices path)
- [ ] Magnification transform still loaded/unloaded cleanly
- [ ] Display Drop still restores gamma + cursor on any exit path (panic included)
- [ ] `Ctrl+Alt+Q` quit still calls `PostQuitMessage` and cleans up

### Cross-platform compile

- [ ] New code compiles on Windows (native)
- [ ] New code compiles on macOS (CI runner or local)
- [ ] New code compiles on Linux (CI runner or local)
- [ ] No new platform-gated dead code warnings

### Config compatibility

- [ ] New config fields have `#[serde(default)]` so old files still load
- [ ] No existing field removed or renamed without a migration

### Resource impact

- [ ] No new heap allocations at idle that weren't there before
- [ ] No new timers or background threads at idle
- [ ] Binary size impact estimated: +/- X KB

### Privacy

- [ ] No new network calls
- [ ] No new external API integrations
- [ ] No new data written outside the config directory

## Tests run

| Test | Platform | Result |
|------|----------|--------|
| `cargo test` | Windows | PASS / FAIL |
| `cargo test` | macOS (CI) | PASS / FAIL / N/A |
| `cargo test` | Linux (CI) | PASS / FAIL / N/A |
| `red_flip` (ignored) | Windows | run manually / not run |

## Known gaps (not addressed in this session)

List anything that was identified but not fixed, with reasoning.

## Findings

### Critical (must fix before commit)

- None / list them

### High (should fix soon)

- None / list them

### Medium (fix in next session)

- None / list them

### Low (document and defer)

- None / list them

## Verdict

**PASS / CONDITIONAL PASS / FAIL**

If CONDITIONAL PASS: list exact conditions that must be met before merging.
If FAIL: list what must be fixed and re-reviewed.
