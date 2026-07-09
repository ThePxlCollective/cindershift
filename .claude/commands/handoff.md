# /handoff

Generate a session handoff document for the next Claude Code session.

## Steps

1. Read `docs/LOOP_LOG.md` (most recent entry)
2. Run `git log --oneline -10`
3. Run `git status`
4. Run `cargo test` and record result

5. Print handoff summary:

```
=== Cindershift Session Handoff ===
Date:         YYYY-MM-DD
Session:      Milestone N — description

Commits this session:
  <hash> <message>
  <hash> <message>

Tests:        N passed, M failed, K ignored
Build:        PASS / FAIL
Working tree: clean / N uncommitted changes

What was done:
  - <brief list of changes>

What was NOT done (planned but deferred):
  - <deferred items with reason>

Next chunk:
  <specific next task from ROADMAP.md>

Blocked:
  <anything blocked, with reason>

How to resume:
  1. cd D:\Projects\cindershift
  2. Run /bootup
  3. Confirm tests still green
  4. Pick up from: <specific next task>

Files the next session should read first:
  - docs/PROJECT_STATE.md
  - docs/LOOP_LOG.md (most recent entry)
  - <any specific files relevant to the next task>
===================================
```

6. Update `docs/LOOP_LOG.md` with the final validation results before handoff.
