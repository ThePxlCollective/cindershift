# Cindershift — Claude Code Guidance

Cindershift is a native Rust red-light/circadian screen utility. Windows is
feature-complete. macOS and Linux are compile stubs.

## Always start here

Before any code changes:
1. Run `/bootup` or read `docs/PROJECT_STATE.md` + `docs/LOOP_LOG.md` manually.
2. Check `docs/PLATFORM_MATRIX.md` to see what is real vs. stubbed.
3. Confirm the test baseline is still green: `cargo test`

## Invariants — never break these

1. **Windows must not regress.** Any change touching `display/windows.rs`,
   `runtime.rs`, `tray.rs`, `ui/settings.rs`, or `autostart.rs` requires
   `cargo test` + `cargo build --release` on Windows before committing.
2. **Emergency quit/reset always exists.** `Ctrl+Alt+Q` and `cindershift reset`
   are fixed. They cannot be removed or accidentally rebound.
3. **No files outside this repo.** Do not write to, delete, or modify files
   anywhere else on the machine.
4. **No force-push. No history rewrite. No destructive git reset.**
5. **No Co-Authored-By: Claude in any commit.**
6. **Never claim runtime verification on an OS unless Cindershift actually ran there.**
7. **No false green.** CI compile success ≠ working feature.

## Platform status shorthand

| Label | Meaning |
|-------|---------|
| `not-impl` | No code written |
| `compile-stub` | Compiles but does nothing at runtime |
| `implemented` | Code written, not yet tested |
| `smoke-tested` | Ran without crashing |
| `verified` | Manually confirmed correct behavior |
| `release-ready` | All release gates pass |

## Quality gate (run before every commit)

```powershell
$env:PATH += ";$env:USERPROFILE\.cargo\bin"
cargo fmt --check
cargo clippy -- -D warnings
cargo test
cargo build --release
```

Or: `cargo xtask ci-check`

## Loop commands

| Command | Purpose |
|---------|---------|
| `/bootup` | Read harness state, print compact session summary |
| `/quality-gate` | Run fmt + clippy + test + build |
| `/platform-matrix` | Print current platform support status |
| `/opus-review` | Generate review packet; run Opus or adversarial self-review |
| `/commit-review` | Review staged diff before committing |
| `/handoff` | Generate session handoff document |
| `/release-gate` | Run full release readiness check |
| `/exit-check` | Decide if loop can pause cleanly |

## Harness files — what answers which question

| Question | File |
|----------|------|
| What is the current state? | `docs/PROJECT_STATE.md` |
| What platform support is real vs. stubbed? | `docs/PLATFORM_MATRIX.md` |
| What tests prove the current claim? | `docs/TESTING.md` |
| What is the next chunk? | `docs/ROADMAP.md` + `docs/LOOP_LOG.md` |
| What files changed in the last loop? | `docs/LOOP_LOG.md` |
| What validation passed? | `docs/LOOP_LOG.md` |
| What remains blocked? | `docs/KNOWN_LIMITATIONS.md` + `docs/LOOP_LOG.md` |
| How does the next session resume? | `CLAUDE.md` + `/bootup` |

## All harness files

- `docs/PROJECT_STATE.md` — current state snapshot
- `docs/LOOP_LOG.md` — per-session change and validation log
- `docs/PLATFORM_MATRIX.md` — feature x platform support matrix
- `docs/ROADMAP.md` — milestone breakdown and next chunk
- `docs/DECISION_LOG.md` — architectural decisions and rationale
- `docs/RELEASE_CRITERIA.md` — gates before any public release
- `docs/KNOWN_LIMITATIONS.md` — documented limitations (not bugs)
- `docs/TESTING.md` — test categories and manual test scripts
- `docs/TOOLCHAIN.md` — toolchain requirements and install notes
- `docs/PRIVACY.md` — privacy commitments and audit checklist
- `docs/RESOURCE_BUDGET.md` — CPU/memory targets and measurements
- `docs/ARCHITECTURE.md` — module map and design rationale
- `docs/reviews/latest-review.md` — most recent loop review

## Commit message style

One imperative line, no trailing period, no Co-Authored-By:

```
Add local sun scheduling
Build Cindershift loop harness
Fix settings sync after location save
Wire CI for all three platforms
```

## Dependency policy

Any new dependency needs all of: reason, license check, resource impact, platform
impact, and alternative considered. Record in `docs/DECISION_LOG.md` before adding.

## Voice

User-facing copy (README, UI text, HISTORY.md): personal, direct, slightly
informal. No em-dashes. No AI-sounding phrases. No corporate tone.

Engineering docs (this file, docs/): precise, structured, durable.
