# Release Criteria

These gates must all pass before any public release of Cindershift.
A YELLOW item means "known issue, documented, release blocked."
A RED item means "broken, must be fixed."

## CI gates (must be GREEN in CI, not just locally)

- [ ] `cargo fmt --check` passes on all platforms
- [ ] `cargo clippy -- -D warnings` passes with zero suppressions on all platforms
- [ ] `cargo test` passes on all platforms (platform-specific tests skip cleanly)
- [ ] `cargo build --release` succeeds on all platforms

## Windows functional gates (must be verified on real Windows hardware)

- [ ] App starts from tray, icon appears in notification area
- [ ] Settings window opens from tray right-click and double-click
- [ ] Day cycle mode: warmth and brightness shift on the curve
- [ ] Constant mode: sliders hold the set values
- [ ] Day cycle ↔ Constant switch: Constant values preserved across Day cycle
- [ ] Red mode cycles: Off → Monochrome → Pure → Amber → Off (hotkey)
- [ ] Red cursor matches each mode (monochrome: warm orange, pure: near-zero GB, amber: warm amber)
- [ ] Brightness slider and hotkeys control the same value
- [ ] Warmth slider and hotkeys control the same value
- [ ] Settings Save: values persist across restart
- [ ] Settings Cancel: screen returns to pre-open state
- [ ] Keyboard rebinding: all actions can be rebound; Quit cannot be rebound
- [ ] Quit (Ctrl+Alt+Q): screen and cursor restored to normal
- [ ] `cindershift reset`: screen and cursor restored from command line
- [ ] Autostart install and uninstall (HKCU Run key)
- [ ] Tray icon re-appears after Explorer restart
- [ ] Works on multi-monitor setups (warmth/brightness applied to all displays)

## macOS gates (required for macOS release — NOT yet achieved)

- [ ] All of the above, adapted to macOS (menu bar, AppKit, etc.)
- [ ] Status: **EXPERIMENTAL / UNVERIFIED** — backend code exists but has never
      run on real macOS hardware; not for release. Red modes not implemented.

## Linux gates (required for Linux release — NOT yet achieved)

- [ ] All of the above, adapted to Linux (tray SNI, X11, etc.)
- [ ] Wayland limitations documented in KNOWN_LIMITATIONS.md
- [ ] Status: **EXPERIMENTAL / UNVERIFIED** — backend code exists but has never
      run on real Linux hardware; not for release. Red modes not implemented.

## Resource gates

- [ ] Binary size < 10 MB (current: ~2 MB — easily passes)
- [ ] Idle CPU ≈ 0% on Windows (verified; must be re-verified if the loop changes)
- [ ] Idle memory < 10 MB private working set (current: ~3.6 MB — easily passes)
- [ ] Animation CPU bounded and zero when not playing (N/A until Milestone 4)

## Privacy gates

- [ ] No network calls at startup, on a timer, or in the background (packet sniffer)
- [ ] The only outbound call is the opt-in location lookup, and only on the Set
      button press: exactly one HTTPS request to `nominatim.openstreetmap.org`
- [ ] Manual `lat, lon` entry makes zero network calls
- [ ] No telemetry, analytics, or crash reporting of any kind
- [ ] Config file contains only what the user deliberately set
- [ ] README and `docs/PRIVACY.md` describe the lookup truthfully (one claim)
- [ ] `cargo xtask doc-check` passes

## Documentation gates

- [ ] README matches what is actually implemented (no overclaims)
- [ ] PLATFORM_MATRIX.md shows accurate, up-to-date status for all platforms
- [ ] KNOWN_LIMITATIONS.md lists all known limitations
- [ ] No medical/treatment claims in any user-facing text

## Review gate

- [ ] Opus review (or adversarial self-review with explicit label) passed
- [ ] Review findings addressed or explicitly deferred with documented rationale
- [ ] `docs/reviews/latest-review.md` reflects the final pre-release state

## Repo gate

- [ ] Repo remains private until all of the above are GREEN
- [ ] No secrets, credentials, machine-specific paths, or private data in any commit
- [ ] All commits have coherent messages; no "WIP" or "temp" commits in history
