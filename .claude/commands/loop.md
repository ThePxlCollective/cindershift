# /loop

Run one full iteration of the engineering loop.

## Loop steps

1. **Bootup** — run `/bootup` to confirm baseline state
2. **Plan** — identify the next chunk from `docs/LOOP_LOG.md` / `docs/ROADMAP.md`
   - Must be small and reviewable (ideally < 300 lines of code changed)
   - Must have a clear test strategy
   - Must not risk Windows regression
3. **Implement** — make the changes
   - Prefer editing existing files over creating new ones
   - Add tests with the code
   - Update docs with the code
4. **Validate** — run `/quality-gate`
   - Fix any failures before proceeding
5. **Review** — run `/commit-review` then `/opus-review`
   - Fix critical findings before committing
6. **Commit** — commit only when gate is green
   - `git add <specific files>` (never `git add .` without review)
   - Commit with a concise imperative message
   - Push if remote/auth is available
7. **Update harness** — always before the next iteration:
   - Update `docs/LOOP_LOG.md` with what changed, what passed, what's blocked
   - Update `docs/PROJECT_STATE.md` if the state changed
   - Update `docs/PLATFORM_MATRIX.md` if platform status changed

## Loop exit conditions

Continue looping until:
- All milestones complete and `/release-gate` passes (done), OR
- A stop condition from CLAUDE.md is hit (blocked)

Run `/exit-check` to decide whether to pause.
