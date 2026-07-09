# Project State

_Last updated: 2026-07-08 (Milestone 0 — Harness Foundation)_

## At a glance

| Item | Value |
|------|-------|
| Version | 0.1.0 |
| Toolchain | stable-x86_64-pc-windows-gnu (1.96.1) |
| Dependencies | serde 1, toml 0.8 |
| Binary size | ~2 MB (release build) |
| Idle memory | ~3.6 MB private working set |
| Idle CPU | ~0% |
| Last commit | `8112b10` — Add project audit document |

## Platform status

| Platform | Overall | Runtime | CI |
|----------|---------|---------|-----|
| Windows | **verified** | All features working | pending (CI not yet wired) |
| macOS | compile-stub | Nothing runs | pending |
| Linux | compile-stub | Nothing runs | pending |

See `docs/PLATFORM_MATRIX.md` for per-feature breakdown.

## What works on Windows (verified manually)

- Daily warmth + brightness curve (GPU gamma ramp, multi-monitor, multi-GPU)
- Constant mode and Day cycle mode
- Monochrome, Pure, and Amber red modes (Magnification color transform)
- Red cursor recoloring per mode (two-pass shape extraction)
- System tray icon (recovers on Explorer restart/login)
- Settings window (custom-painted campfire card)
- Keyboard hotkey rebinding (bindings panel in settings)
- Brightness and warmth hotkeys (same model as sliders)
- Autostart at login (HKCU Run registry key)
- Emergency quit/reset (`Ctrl+Alt+Q`, `cindershift reset`)

## What is stubbed (compile only, no runtime effect)

- macOS display (`display/macos.rs` — CoreGraphics TODO)
- Linux display (`display/linux.rs` — XRandR/Wayland TODO)
- macOS/Linux settings, tray, hotkeys, autostart (not written)

## What is not yet implemented

- Location-based sun scheduling (config field exists, not wired)
- Mouse-button bindings (binding model ready, hook not written)
- Custom day-curve editor (Curve type supports it, no UI)
- Transition overlay/animation system
- macOS port
- Linux port
- Code signing / packaging

## Test baseline

```
running 5 tests
test display::windows::tests::red_flip ... ignored
test display::windows::tests::warm_light_pulls_blue_down_more_than_red ... ok
test schedule::tests::sits_halfway_between_two_points ... ok
test schedule::tests::wraps_across_midnight ... ok
test schedule::tests::lands_on_the_points_it_was_given ... ok

test result: ok. 4 passed; 0 failed; 1 ignored
```

The `red_flip` test is `#[ignore]` because it takes over the display for 8 seconds.
Run it manually: `cargo test red_flip -- --ignored --nocapture`

## Config location

`%APPDATA%\Cindershift\config.toml`

## Next milestone

**Milestone 1 — Baseline Hardening**

- Fix README overclaims (location, mouse buttons) ✓ (done in harness commit)
- Add cfg gates for non-Windows compile (display stubs, tray, settings) ✓
- Add more unit tests (config round-trip, red mode cycling, binding serialization)
- Add xtask ci-check automation
- Wire GitHub Actions CI (Windows + macOS + Linux compile-check)
- Keep Windows behavior identical

See `docs/ROADMAP.md` for the full milestone breakdown.
