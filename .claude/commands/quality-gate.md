# /quality-gate

Run the full quality gate and report results.

## Steps

```powershell
$env:PATH += ";$env:USERPROFILE\.cargo\bin"
cargo fmt --check
cargo clippy -- -D warnings
cargo test
cargo build --release
```

Or: `cargo xtask ci-check`

## Report format

```
=== Quality Gate ===
cargo fmt --check     PASS / FAIL
cargo clippy          PASS / FAIL (N warnings)
cargo test            N passed, M failed, K ignored
cargo build --release PASS / FAIL (binary: X MB)
====================
Overall: PASS / FAIL
```

## On failure

- `fmt --check` fails: run `cargo fmt` and show the diff
- `clippy` warns: show each warning with file:line; fix before committing
- Tests fail: show the failure output; investigate before committing
- Build fails: show the error; fix before committing

## Gate rule

Do not commit if any gate step fails. The only exception is a CI-unavailable
platform (macOS/Linux when not running on that OS) — document it as pending.
