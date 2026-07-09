# Testing

## Test categories

### 1. Pure Rust unit tests (run on every platform, always)

These tests have no platform dependencies and should pass everywhere.

| Module | Test | What it verifies |
|--------|------|-----------------|
| `schedule` | `lands_on_the_points_it_was_given` | Curve hits exact values at control points |
| `schedule` | `sits_halfway_between_two_points` | Linear interpolation between two points |
| `schedule` | `wraps_across_midnight` | Midnight-wrap interpolation is correct |
| `display::windows` | `warm_light_pulls_blue_down_more_than_red` | Color math: warm Kelvin → red > blue |

**To add (Milestone 1):**
- `config`: save → load round-trip preserves all fields
- `config`: missing file → default values loaded
- `config`: missing `bindings` field → default bindings loaded
- `hotkeys`: `Action::from_id` round-trips through `Action::id`
- `hotkeys`: `KeyCombo::label` produces readable string
- `redmode`: cycling Off → Mono → Pure → Amber → Off
- `redmode`: `from_index(index()) == original` for all modes
- `schedule`: single-point curve returns constant value
- `schedule`: multi-point curve with polar-night hours (all before or after midnight)

### 2. Platform runtime tests (Windows only, ignored by default)

These tests take over the display and must be run manually on a real machine.

| Test | Module | How to run |
|------|--------|-----------|
| `red_flip` | `display::windows` | `cargo test red_flip -- --ignored --nocapture` |

The `red_flip` test enables Monochrome red for 8 seconds, then restores. It has a
built-in timeout so the display always returns to normal. Do not run this in CI.

**To add (Milestone 7/8 as platforms are implemented):**
- macOS: `red_flip` equivalent using CoreGraphics
- Linux: `red_flip` equivalent using XRandR

### 3. Manual functional tests (Windows)

These cannot be automated without a display and user interaction. Run them on real
hardware before any release.

See `docs/RELEASE_CRITERIA.md` for the full checklist.

Critical paths to always verify after changes:
1. Quit restores screen and cursor to normal (especially after red mode)
2. `cindershift reset` restores from the command line (the safety valve)
3. Settings Save persists values across a restart
4. Settings Cancel restores the pre-open screen state

### 4. CI checks (automated on every push)

| Check | Command | Platforms |
|-------|---------|-----------|
| Format | `cargo fmt --check` | Windows, macOS, Linux |
| Lint | `cargo clippy -- -D warnings` | Windows, macOS, Linux |
| Tests | `cargo test` | Windows, macOS, Linux |
| Build | `cargo build --release` | Windows, macOS, Linux |

Note: on macOS and Linux, the platform-specific features compile as stubs.
The tests that pass there are the pure Rust unit tests only.

### 5. Resource checks (manual, periodic)

| Metric | Tool | Target |
|--------|------|--------|
| Binary size | `ls -lh target/release/cindershift.exe` | < 10 MB |
| Idle CPU | Windows Task Manager (1s interval) | ≈ 0% |
| Idle memory | Windows Task Manager (private WS) | < 10 MB |

Record measurements in `docs/RESOURCE_BUDGET.md` with date and method.

## Running the full quality gate

```powershell
$env:PATH += ";$env:USERPROFILE\.cargo\bin"
cargo fmt --check
cargo clippy -- -D warnings
cargo test
cargo build --release
```

Or with xtask:
```
cargo xtask ci-check
```

## Writing new tests

- Unit tests go in `#[cfg(test)] mod tests` inside the source file they test.
- Visual/display tests that take over the screen get `#[ignore]` and must include
  a built-in timeout and restore-on-drop.
- Never run a visual test in CI. Use `#[ignore]` and document the manual run command.
- Don't test Windows APIs in unit tests; test the pure Rust logic around them.
