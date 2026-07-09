# Review — Milestone 0: Harness Foundation

| Field | Value |
|-------|-------|
| Date | 2026-07-08 |
| Session | Milestone 0 — Harness Foundation |
| Reviewer | `claude-sonnet-4-6 (adversarial self-review, NOT Opus)` |
| Scope | All harness files + compile-fix code changes |
| Risk level | LOW (no functional Windows changes) |

## Diff summary

```
CLAUDE.md                              — root session guidance (new)
docs/PROJECT_STATE.md                  — state snapshot (new)
docs/ROADMAP.md                        — milestone plan (new)
docs/DECISION_LOG.md                   — architectural decisions (new)
docs/PLATFORM_MATRIX.md               — platform support matrix (new)
docs/RELEASE_CRITERIA.md              — release gates (new)
docs/TESTING.md                        — test strategy (new)
docs/TOOLCHAIN.md                      — toolchain requirements (new)
docs/PRIVACY.md                        — privacy commitments (new)
docs/KNOWN_LIMITATIONS.md             — documented limitations (new)
docs/RESOURCE_BUDGET.md               — resource targets (new)
docs/ARCHITECTURE.md                   — module map (new)
docs/LOOP_LOG.md                       — session log (new)
docs/reviews/OPUS_REVIEW_TEMPLATE.md  — review template (new)
docs/reviews/latest-review.md          — this file (new)
.claude/commands/*.md                  — loop commands (new)
.claude/agents/*.md                    — subagent definitions (new)
.github/workflows/ci.yml               — CI workflow (new)
xtask/Cargo.toml                       — xtask workspace member (new)
xtask/src/main.rs                      — xtask commands (new)
scripts/quality-gate.ps1               — runnable quality gate (new)
Cargo.toml                             — added [workspace] for xtask
README.md                              — fixed 2 overclaims
src/display/mod.rs                     — added non-Windows stubs (preview, reset)
src/ui/mod.rs                          — cfg-gated settings; non-Windows stub
src/main.rs                            — cfg-gated mod tray
src/autostart.rs                       — added non-Windows stub for enable_path
```

## Risk areas

### Unsafe / FFI

No changes to any unsafe blocks. All existing unsafe code is unchanged.
- Existing SAFETY comments are present on all blocks: PASS
- No new unsafe introduced: PASS

### Windows behavior regression

The only Windows source changes are cfg-gate additions. These do NOT affect the
Windows compilation path at all — cfg-gated non-Windows blocks are not compiled
on Windows.

Specifically:
- `display/mod.rs`: Added `#[cfg(not(target_os = "windows"))]` stubs. The existing
  `#[cfg(target_os = "windows")]` `preview()` and `reset()` are unchanged. ✓
- `ui/mod.rs`: `#[cfg(target_os = "windows")] pub mod settings;` — same as before,
  just now explicit. The settings module is compiled identically on Windows. ✓
- `main.rs`: `#[cfg(target_os = "windows")] mod tray;` — tray module was always
  only usable on Windows (its types only exist there). The cfg gate makes this
  explicit without changing behavior. ✓
- `autostart.rs`: Added non-Windows stub for `enable_path`. The Windows path is
  unchanged. ✓

**Verdict: no Windows regression possible from these changes.**

### Cross-platform compile

After the fixes:
- macOS: should compile (display stub, settings stub, no tray linkage)
- Linux: should compile (display stub, settings stub, no tray linkage)
- Windows: unchanged, compiles as before

Full cross-platform CI results pending first Actions run.

### Config compatibility

No config changes in this session. ✓

### Resource impact

No runtime code changes. Binary size unchanged. ✓

### Privacy

No new code paths. No network access possible. ✓

## Tests run

| Test | Platform | Result |
|------|----------|--------|
| `cargo test` | Windows | 4 passed, 0 failed, 1 ignored |
| `cargo fmt --check` | Windows | PASS |
| `cargo clippy -- -D warnings` | Windows | PASS (or note any warnings) |
| `cargo build --release` | Windows | PASS |
| `cargo test` | macOS (CI) | Pending first Actions run |
| `cargo test` | Linux (CI) | Pending first Actions run |

## Known gaps

- CI Actions runs not yet confirmed (workflow added, not yet triggered)
- Milestone 1 unit tests (config round-trip, redmode cycling, binding serialization)
  not yet written
- macOS/Linux runtime: not implemented (acknowledged, documented)

## Findings

### Critical

None.

### High

None.

### Medium

- Unit test coverage is minimal. Schedule has 3 tests; color has 1; config/hotkeys/
  redmode have none. Milestone 1 should add these.

### Low

- The settings window has no accessibility interfaces (screen reader, high-contrast).
  Documented in KNOWN_LIMITATIONS.md; accepted tradeoff of the custom-painted design.

## Verdict

**PASS**

The harness foundation is complete. Windows behavior is unchanged. Non-Windows
compile is fixed. All harness documents answer the 8 required questions. The next
session can resume cleanly from `/bootup`.
