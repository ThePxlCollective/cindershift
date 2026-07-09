# /commit-review

Review staged changes before committing.

## Steps

1. Show staged diff:
   ```
   git diff --cached
   git diff --cached --stat
   ```

2. For each changed file, check:
   - Does every new `unsafe` block have a SAFETY comment?
   - Are Windows-specific calls still inside `#[cfg(target_os = "windows")]`?
   - Are non-Windows stubs present for every function used cross-platform?
   - Does new config data have `#[serde(default)]` for backward compatibility?
   - Are any secrets, credentials, or machine-specific paths accidentally included?
   - Does any test claim platform behavior it cannot verify?

3. Verify quality gate passed:
   ```
   cargo fmt --check
   cargo clippy -- -D warnings
   cargo test
   ```

4. Check commit message:
   - Imperative voice: "Add X", "Fix Y", "Wire Z"
   - No trailing period
   - No "Co-Authored-By: Claude" or similar
   - Describes WHAT changed, not HOW (the code shows how)

5. If anything fails: fix it before committing. Report findings.

## Staging rule

Stage specific files by name. Do not `git add .` without reviewing what it captures.
Particularly avoid accidentally staging:
- `target/` (should be in .gitignore)
- `.env` files
- Anything in `%APPDATA%\Cindershift\`
