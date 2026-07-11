# Roadmap

_Status as of v0.3.4 (2026-07-10): Milestones 1, 2, 5, and 6 shipped on Windows.
Location scheduling and mouse bindings are done. v0.3.4 was a Windows corrective
release (privacy honesty, settings safety, config hardening, failure feedback) —
see `docs/PROJECT_STATE.md`. macOS/Linux (M7/M8) remain experimental and
unverified. The overlay system (M4) was cut; Cindershift runs without animations._

## Milestone 0 — Harness Foundation ✓ COMPLETE (2026-07-08)

- CLAUDE.md and all docs state files
- Loop commands and subagent definitions
- Quality-gate automation (xtask + scripts)
- Platform matrix
- CI skeleton (GitHub Actions)
- README overclaims fixed
- Non-Windows compile stubs fixed (cfg gates)

## Milestone 1 — Baseline Hardening

**Goal:** Solid tests, accurate docs, no false-green CI, no Windows regression.

- [ ] Config round-trip tests (save → load → assert equal)
- [ ] Red mode cycling tests (Off → Mono → Pure → Amber → Off)
- [ ] Binding serialization tests (action id round-trip)
- [ ] Schedule edge cases (single-point curve, polar midnight wrap)
- [ ] CI Actions run confirmed green on all three platforms
- [ ] `cargo clippy -- -D warnings` passes with zero suppressions
- [ ] PLATFORM_MATRIX.md updated with CI column filled

**Protected:** Windows feature behavior must be identical before and after.

## Milestone 2 — Sun Scheduling ✓ SHIPPED (v0.3.x)

**Goal:** Day cycle anchors to real sunrise/sunset when the user sets a location.
Manual `lat, lon` entry is fully offline; an opt-in Nominatim lookup (disclosed,
explicit) can resolve a place/postal code. Sunrise/sunset is computed locally.

- [ ] Solar calculation module (`src/sun.rs`)
  - Sunrise/sunset for given lat/lon/date using NOAA algorithm or equivalent
  - Accurate to ±2 minutes (good enough for circadian use)
  - Handle polar edge cases (midnight sun, polar night)
- [ ] Config persistence for location (lat/lon in config.toml)
- [ ] Wire location into the Day cycle schedule
- [ ] Settings UI: location entry (manual lat/lon fields)
- [ ] Tests for known coordinates/dates (equinox, solstice, equator, poles)
- [ ] No network calls (verify with resource auditor)

## Milestone 3 — Settings UX Improvements

**Goal:** Location entry in settings; animation toggle.

- [ ] Location input fields (lat/lon) in settings window
- [ ] Day cycle / Constant mode toggle connected to config
- [ ] Animation enabled/disabled toggle (for Milestone 4)
- [ ] Preview button for transitions
- [ ] Preserve campfire-card aesthetic
- [ ] Warmth/brightness sliders stay working as before

## Milestone 4 — Transition Overlay/Animation System

**Goal:** Optional sunrise/sunset overlay that is calm, skip-dismissable, and
idle-zero when not playing.

- [ ] Platform overlay abstraction (trait with Windows impl first)
- [ ] Multi-monitor coverage
- [ ] Fade in/out (no strobing, no rapid motion)
- [ ] Short randomized calming phrases
- [ ] Skip/dismiss on any key or click
- [ ] Rate-limited (no back-to-back triggers)
- [ ] Config toggle (default: disabled)
- [ ] Idle-zero: zero CPU/GPU when not playing
- [ ] Fail-closed: any error → disappear, restore input, normal display
- [ ] Non-Windows: compile-stub (safe stubs, no runtime effect)
- [ ] Tests: phrase selection, rate limiting, event scheduling

## Milestone 5 — Mouse-Button Bindings ✓ SHIPPED

**Goal:** Extend binding model to mouse buttons in addition to keyboard combos.

- [ ] Extend `Trigger` enum: `KeyCombo` | `MouseButton`
- [ ] Config migration: existing keyboard bindings load as `KeyCombo` triggers
- [ ] Windows: WH_MOUSE_LL low-level hook for global mouse button capture
- [ ] Binding UI: mouse button capture in the bindings panel
- [ ] Emergency quit fixed: cannot accidentally remove `Ctrl+Alt+Q`
- [ ] Platform design docs for macOS/Linux mouse hooks
- [ ] Tests: config migration, trigger display labels

## Milestone 6 — Cross-Platform Architecture Cleanup

**Goal:** Clean platform separation so Windows path stays intact while macOS/Linux
can be added without rewriting shared logic.

- [ ] Platform adapter traits in `src/platform/`
  - `DisplayAdapter` (gamma, color transform)
  - `TrayAdapter` (system tray / menu bar)
  - `HotkeyAdapter` (global hotkey registration)
  - `AutostartAdapter` (login item)
  - `OverlayAdapter` (transition animation)
- [ ] Core logic (`schedule`, `color`, `sun`, `config`, `redmode`) stays pure
- [ ] Windows implementation migrated to adapters (behavior unchanged)
- [ ] macOS/Linux: adapter stubs added
- [ ] No Windows regression

## Milestone 7 — macOS Implementation

**Goal:** macOS feature-complete (smoke-tested on real macOS hardware or CI runner).

- [ ] `DisplayAdapter`: CoreGraphics gamma table for warmth/brightness
- [ ] Red modes: closest available native transform (document any limitation)
- [ ] `TrayAdapter`: NSStatusItem menu bar item
- [ ] `HotkeyAdapter`: CGEventTap global hotkeys
- [ ] `AutostartAdapter`: SMLoginItemSetEnabled / LaunchAgent plist
- [ ] `OverlayAdapter`: NSWindow or CGWindow overlay
- [ ] Settings: AppKit window (or port the hand-painted approach)
- [ ] Build on macOS runner (GitHub Actions macos-latest)
- [ ] Runtime test: only on real macOS hardware — no false claims

## Milestone 8 — Linux Implementation

**Goal:** Linux X11 feature-complete (smoke-tested in a real graphical environment).

- [ ] `DisplayAdapter`: XRandR gamma (`XRRSetCrtcGamma`) for warmth/brightness
- [ ] Wayland: detect and document limitations honestly
- [ ] Red modes: XRandR color transform or documented fallback
- [ ] `TrayAdapter`: SNI / libappindicator (fragmented; document what works)
- [ ] `HotkeyAdapter`: XGrabKey (X11 only; Wayland has no global hotkey API)
- [ ] `AutostartAdapter`: XDG desktop file in ~/.config/autostart/
- [ ] `OverlayAdapter`: X11 window or Wayland surface
- [ ] Settings: GTK4 window
- [ ] Build on Linux runner (GitHub Actions ubuntu-latest)
- [ ] Runtime test: only in a real graphical Linux session

## Milestone 9 — Packaging and Release Prep

- [ ] Windows: NSIS or WiX installer, or standalone exe with SmartScreen note
- [ ] macOS: .app bundle + .dmg
- [ ] Linux: AppImage + .deb
- [ ] SHA256 checksums for all release artifacts
- [ ] Release notes (from LOOP_LOG.md + git log)
- [ ] Private GitHub release draft (repo stays private until all gates pass)
- [ ] Code signing: document status; don't spend money on certificates not yet available

## Milestone 10 — Final Release Gate

- [ ] Full test matrix (all platforms)
- [ ] CI green on all three platforms
- [ ] Resource check: binary, idle CPU, idle memory within budget
- [ ] Privacy review: no background network, opt-in lookup disclosed, no tracking
- [ ] Opus review (or adversarial self-review if unavailable)
- [ ] PLATFORM_MATRIX.md fully accurate
- [ ] README matches what is actually implemented
- [ ] Final report: GREEN/YELLOW/RED per platform
