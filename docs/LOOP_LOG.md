# Loop Log

One entry per engineering session. Most recent at the top.

---

## Session 2 — 2026-07-10 — v0.3.4 Windows corrective release

### State before this session

- Version 0.3.3. Docs stale (PROJECT_STATE said v0.1.0). Two rival platform
  matrices (root + docs) with contradictory macOS/Linux claims. PRIVACY.md
  falsely claimed "never touches the internet" while `geocode.rs` called
  Nominatim. `cindershift settings` opened Settings standalone with no
  restoration owner. Handwritten JSON parsing. No config validation or atomic
  writes. Synchronous geocode on the UI thread. Silent hotkey/red-mode failures.

### Environment note (blocker resolved)

- The `-gnu` toolchain could not link: `ring` (via ureq's default rustls) needs
  gcc, and `windows-sys` import libs need `dlltool` + an assembler, neither
  present. Resolved by (a) switching ureq to `native-tls` only + adding
  `serde_json` (D-014), and (b) installing a full MinGW-w64 (WinLibs) on PATH for
  linking. All gates now run locally.

### Changes (v0.3.4)

- **Privacy honesty:** rewrote PRIVACY.md, README, AUDIT, DECISION_LOG, ROADMAP,
  RELEASE_CRITERIA, PLATFORM_MATRIX, PROJECT_STATE, CHANGELOG to one truthful
  claim. Removed the duplicate root PLATFORM_MATRIX.md.
- **Geocode:** typed `serde_json` model, bounded query, timeout, validated
  coordinates, richer errors; pure `parse_places` unit-tested. Worker thread
  posts an owned result to the settings window (no UI-thread block).
- **Location UX:** always-offer "Skip location"; offline manual `lat, lon` path;
  disclosure beside the action; no auto-requests.
- **Settings safety:** `cindershift settings` routes through the runtime/open
  path so a baseline owner always restores the screen.
- **Config:** validation (finite/bounds), atomic `MoveFileExW` writes, corrupt
  files preserved as `config.invalid.toml` and reported.
- **Feedback:** duplicate-binding detection, `RegisterHotKey` failure flags,
  mouse-capture suppression, red-modes-unavailable notice.
- **Cleanup:** removed broad `#![allow(dead_code)]`; narrow justified allows.
  Added `cargo xtask doc-check` release-doc validator.

### Validation run

```
cargo fmt --check                         → PASS
cargo clippy --workspace --all-targets    → PASS (0 warnings)
cargo test --workspace                    → 56 passed, 1 ignored; xtask 10 passed
cargo build --release --workspace         → PASS (binary ~1.06 MB)
cargo run -p xtask -- doc-check           → PASS
```

Tests grew from 34 → 57 (`#[test]` count). Ignored: `red_flip` (takes the display).

### Manual validation (completed on real Windows hardware)

All 11 manual checks PASS: settings safety (Cancel/close restore), saved-settings
persistence, Restore vs Quit, offline onboarding (Skip location), online location
(disclosure, lookup-only-on-Set, responsive, manual coords, Enter-to-submit), red
modes + cursor, duplicate-binding feedback, mouse-capture suppression, tray
recovery after Explorer restart, autostart add/remove, and dual monitors.

Two defects surfaced during manual testing and were fixed in this release:
1. **HTTPS lookup never connected** — `ureq` with `default-features = false` had no
   TLS backend wired, so every place/postal lookup failed with `RequestFailed`.
   Fixed by building the agent with an explicit `native-tls` connector (added
   `native-tls` as a direct dep). Verified live. See D-014.
2. **Enter did not submit the location field** (it beeped). Fixed by subclassing
   the location EDIT control to submit on Enter (WM_APP_LOC_SUBMIT).

Not a defect (working as designed): a bare "London" resolves to London, KY via the
US country-hint scoping (type "London, UK" to disambiguate). Pre-existing cosmetic
issue noted for later: `cindershift location status` prints `°E` for negative
longitudes; untouched, out of scope.

### Blocked / not done here

- macOS/Linux remain experimental and unverified (out of scope; no hardware).

---

## Session 1 — 2026-07-08 — Milestone 0: Harness Foundation

### State before this session

- No harness docs, no CI, no loop commands, no project state files.
- 4 tests passing (schedule x3, color x1), 1 ignored (display visual).
- Windows: feature-complete v0.1.0.
- macOS/Linux: compile-broken (missing cfg gates).
- README had two overclaims: "based on where you are" (location not wired),
  "extra buttons on your mouse" (mouse bindings not implemented).

### Chunk: Harness foundation + compile fixes

**Files added:**
- `CLAUDE.md` — root guidance for every session
- `docs/PROJECT_STATE.md` — current state snapshot
- `docs/ROADMAP.md` — milestone breakdown
- `docs/DECISION_LOG.md` — architectural decisions
- `docs/PLATFORM_MATRIX.md` — feature × platform support matrix
- `docs/RELEASE_CRITERIA.md` — gates before public release
- `docs/TESTING.md` — test categories and manual test scripts
- `docs/TOOLCHAIN.md` — toolchain requirements
- `docs/PRIVACY.md` — privacy commitments
- `docs/KNOWN_LIMITATIONS.md` — documented limitations
- `docs/RESOURCE_BUDGET.md` — CPU/memory targets and measurements
- `docs/ARCHITECTURE.md` — module map and design rationale
- `docs/LOOP_LOG.md` — this file
- `docs/reviews/OPUS_REVIEW_TEMPLATE.md` — review packet template
- `docs/reviews/latest-review.md` — harness review
- `.claude/commands/bootup.md` — session resume command
- `.claude/commands/loop.md` — loop orchestration command
- `.claude/commands/quality-gate.md` — quality gate command
- `.claude/commands/platform-matrix.md` — platform matrix command
- `.claude/commands/resource-check.md` — resource check command
- `.claude/commands/opus-review.md` — review command
- `.claude/commands/commit-review.md` — pre-commit review command
- `.claude/commands/handoff.md` — handoff command
- `.claude/commands/release-gate.md` — release gate command
- `.claude/commands/exit-check.md` — loop exit check command
- `.claude/agents/sonnet-implementer.md`
- `.claude/agents/opus-overseer.md`
- `.claude/agents/windows-platform-engineer.md`
- `.claude/agents/macos-platform-engineer.md`
- `.claude/agents/linux-platform-engineer.md`
- `.claude/agents/rust-safety-reviewer.md`
- `.claude/agents/resource-auditor.md`
- `.claude/agents/privacy-claims-reviewer.md`
- `.claude/agents/release-engineer.md`
- `.claude/agents/docs-voice-editor.md`
- `.github/workflows/ci.yml` — CI for Windows + macOS + Linux
- `xtask/Cargo.toml` — xtask workspace member
- `xtask/src/main.rs` — xtask commands (doctor, test-all, build-all, ci-check, etc.)
- `scripts/quality-gate.ps1` — runnable quality gate script

**Files modified:**
- `README.md` — removed two overclaims (location, mouse buttons)
- `Cargo.toml` — added [workspace] for xtask member
- `src/display/mod.rs` — added non-Windows stubs for `preview()` and `reset()`
- `src/ui/mod.rs` — cfg-gated settings module; added non-Windows stub
- `src/main.rs` — cfg-gated `mod tray;` behind Windows
- `src/autostart.rs` — added non-Windows stub for `enable_path()`

### Validation run

```
cargo fmt --check      → PASS
cargo clippy -- -D warnings → PASS (or documented)
cargo test             → 4 passed, 0 failed, 1 ignored
cargo build --release  → PASS
cargo xtask ci-check   → PASS
```

### Platform status after this session

- Windows: verified (feature-complete, all tests pass)
- macOS: compile-stub (now actually compiles; was broken before)
- Linux: compile-stub (now actually compiles; was broken before)

### What was blocked

- macOS/Linux runtime validation: no hardware or CI runner yet
- CI Actions run: workflow added but not yet triggered/confirmed

### Next chunk

**Milestone 1 — Baseline Hardening**

Priority order:
1. Add more unit tests: config round-trip, red mode cycling, binding serialization
2. Add warmth/brightness curve interpolation edge cases
3. Verify clippy passes cleanly on Windows
4. Confirm CI Actions runs complete on all three platforms
5. Start Milestone 2 (local sun scheduling)

---
