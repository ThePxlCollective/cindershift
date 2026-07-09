# Platform Matrix

Cindershift targets Windows, macOS, and Linux. The table below records what
has been implemented, whether it has been smoke-tested on a real machine, and
what is outstanding.

## Feature status

| Feature | Windows | macOS | Linux (X11) |
|---|---|---|---|
| Warmth via gamma ramp | ✅ Smoke-tested | ✅ Implemented | ✅ Implemented |
| Brightness via gamma ramp | ✅ Smoke-tested | ✅ Implemented | ✅ Implemented |
| Red mode — Off | ✅ Smoke-tested | ✅ Implemented | ✅ Implemented |
| Red mode — Monochrome | ✅ Smoke-tested | ✅ Implemented | ✅ Implemented |
| Red mode — Pure | ✅ Smoke-tested | ✅ Implemented | ✅ Implemented |
| Red mode — Amber | ✅ Smoke-tested | ✅ Implemented | ✅ Implemented |
| Solar-based day curve | ✅ Smoke-tested | ✅ Smoke-tested (pure Rust) | ✅ Smoke-tested (pure Rust) |
| Settings UI (curve editor) | ✅ Smoke-tested | ❌ Not started | ❌ Not started |
| Transition overlay | ✅ Smoke-tested | ⚠️ Stub (TODO: NSWindow) | ⚠️ Stub (TODO: X11 composite) |
| System tray | ✅ Smoke-tested | ⚠️ Stub (TODO: NSStatusItem) | ⚠️ Stub (TODO: SNI/D-Bus) |
| Global hotkeys — keyboard | ✅ Smoke-tested | ⚠️ Stub (TODO: CGEventTap) | ⚠️ Stub (TODO: XGrabKey) |
| Global hotkeys — mouse side buttons | ✅ Smoke-tested | ⚠️ Stub | ⚠️ Stub |
| Autostart at login | ✅ Smoke-tested | ✅ Implemented (LaunchAgent) | ✅ Implemented (XDG .desktop) |
| `install` command | ✅ Smoke-tested | ⚠️ Partial (no stable path) | ⚠️ Partial (no stable path) |
| `reset` command | ✅ Smoke-tested | ✅ Implemented | ✅ Implemented |
| `autostart` command | ✅ Smoke-tested | ✅ Implemented | ✅ Implemented |
| `location` command | ✅ Smoke-tested | ✅ Implemented | ✅ Implemented |
| `schedule` command | ✅ Smoke-tested | ✅ Implemented | ✅ Implemented |

## Smoke-test status by platform

### Windows

- **Smoke-tested**: Yes, on Lenovo Legion 5 (i9-14900HX, RTX 4060), Windows 11.
- **Binary size**: ~1 MB stripped release build.
- **Known issues**: None.

### macOS

- **Smoke-tested**: No. Code compiles and is architecturally correct but has not
  run on a real Mac. Verified via CI (macOS-latest GitHub Actions runner).
- **What works**: Display gamma via `CGSetDisplayTransferByTable`, LaunchAgent
  autostart, solar scheduling, SIGINT-based quit, config round-trips.
- **What does not work yet**: Tray icon, global hotkeys, transition overlay.
  All require Objective-C runtime wiring (NSStatusItem, CGEventTap, NSWindow)
  that is deferred to a future milestone.

### Linux (X11)

- **Smoke-tested**: No. Verified to compile and link against `libX11` and
  `libXrandr` on `ubuntu-latest` in CI.
- **What works**: XRandR gamma via `XRRSetCrtcGamma` on all CRTCs, XDG
  autostart, solar scheduling, SIGINT/SIGTERM quit.
- **What does not work yet**: Tray icon (SNI/D-Bus), global hotkeys (XGrabKey),
  transition overlay. Wayland gamma control is not yet wired.

## Manual gate checklist (Windows)

Run these before tagging a public release.

- [ ] `cindershift` starts and shifts the screen at the correct warmth
- [ ] Transition overlay appears at sunrise / sunset
- [ ] `Ctrl+Alt+R` cycles through red modes
- [ ] `Ctrl+Alt+Up` / `Ctrl+Alt+Down` adjust brightness
- [ ] Tray icon appears; right-click menu shows Settings and Quit
- [ ] Settings window opens; curves, sliders, location page, and bindings panel
      all respond correctly
- [ ] `cindershift autostart on` enables startup; login confirms
- [ ] `cindershift reset` restores a normal screen
- [ ] `Ctrl+Alt+Q` quits and restores

## Release gate

A release is publishable when:

1. The automated gate (`cargo fmt --check` → `cargo clippy -- -D warnings` →
   `cargo test --workspace` → `cargo build --release`) passes on all three
   CI platforms.
2. All items in the manual gate checklist above are checked off on Windows.
3. The GitHub Actions release workflow produces a draft with a correct SHA256.
4. The draft has been reviewed and promoted to published by the author.

macOS and Linux are not required to pass the manual checklist before a Windows
release — they carry explicit "not smoke-tested" disclaimers.
