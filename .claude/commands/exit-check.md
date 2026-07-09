# /exit-check

Decide whether the loop can pause cleanly at this point.

## Steps

1. Run `git status` — working tree must be clean or staged
2. Run `cargo test` — tests must be green
3. Check `docs/LOOP_LOG.md` — is the current session entry complete?
4. Check `docs/PROJECT_STATE.md` — does it reflect the current state?

5. Answer these questions:
   - Is the working tree clean? (Uncommitted changes = not safe to exit)
   - Is the test baseline green? (Failing tests = not safe to exit)
   - Is the harness state current? (Stale docs = not safe to exit)
   - Is there a dangling operation? (Open settings window, running process, etc.)

6. Print exit decision:

```
=== Exit Check ===
Working tree:  clean / DIRTY (list files)
Tests:         N passed / FAILING
Harness state: current / STALE
Open ops:      none / <describe>

Exit: SAFE / NOT SAFE

If NOT SAFE:
  - <what must be done before exiting>
==================
```

## If safe to exit

Ensure the following are done before ending the session:
- [ ] All uncommitted work is committed or explicitly deferred in LOOP_LOG.md
- [ ] `docs/LOOP_LOG.md` has the current session entry with validation results
- [ ] `docs/PROJECT_STATE.md` reflects the current state
- [ ] `git push` if remote auth is available

## Stop conditions (always exit immediately)

- A command would delete files outside the repo
- A command would spend money
- A command requires admin and no safe alternative exists
- Tests reveal a severe bug that cannot be fixed in 3 debug attempts
- A push would make the repo public or publish a release
