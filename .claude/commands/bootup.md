# /bootup

Read the harness state and print a compact session summary.

## Steps

1. Read `docs/PROJECT_STATE.md` — current state snapshot
2. Read `docs/LOOP_LOG.md` — what changed last session, what's blocked
3. Read `docs/PLATFORM_MATRIX.md` — what is real vs. stubbed
4. Run `git status` and `git log --oneline -5`
5. Run `cargo test` (confirm baseline still green)
6. Print a compact boot summary:

```
=== Cindershift Boot Summary ===
Branch:       main
Last commit:  <hash> <message>
Rust:         <version>
Tests:        <N passed, M failed, K ignored>

Platform:     Windows=verified  macOS=compile-stub  Linux=compile-stub
Last session: <date> — <milestone/chunk>
Next chunk:   <what LOOP_LOG.md says is next>
Blocked:      <anything blocked>

Working tree: <clean / N uncommitted changes>
================================
```

7. If tests failed: STOP. Report the failure before doing anything else.
8. If working tree is dirty: report which files are modified and why.
9. If everything is clean: confirm ready to proceed and identify the next chunk.
