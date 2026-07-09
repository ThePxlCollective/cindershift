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
| City-name geocoding | ✅ Smoke-tested | ✅ Implemented | ✅ Implemented |
| Settings UI | ✅ Smoke-tested | ✅ Implemented (NSWindow/ObjC FFI) | ✅ Implemented (GTK3) |
| Transition overlay | ✅ Removed (no animation) | ⚠️ Stub | ⚠️ Stub |
| System tray | ✅ Smoke-tested | ⚠️ Stub (TODO: NSStatusItem) | ✅ Implemented (GTK StatusIcon) |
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
  autostart, solar scheduling, SIGINT-based quit, config round-trips,
  NSWindow settings panel with sliders/city-name geocoding (raw ObjC FFI).
- **What does not work yet**: Tray icon, global hotkeys. Requires Objective-C
  runtime class registration (NSStatusItem, CGEventTap) deferred to a future
  milestone. Transition overlay removed — no animations by design.

### Linux (X11)

- **Smoke-tested**: No. Verified to compile and link against `libX11`,
  `libXrandr`, and `libgtk-3` on `ubuntu-latest` in CI.
- **What works**: XRandR gamma via `XRRSetCrtcGamma` on all CRTCs, XDG
  autostart, solar scheduling, SIGINT/SIGTERM quit, GTK3 settings window
  (full UI: mode toggle, warmth/brightness sliders, red mode, city geocoding,
  key-binding capture), system-tray icon via `gtk::StatusIcon` (X11 desktops).
- **What does not work yet**: Global hotkeys (XGrabKey — stub, no runtime
  effect), Wayland gamma control, transition overlay (removed by design).

## Manual gate checklist (Windows)

Run these before tagging a public release.

- [ ] `cindershift` starts and shifts the screen at the correct warmth
- [ ] `Ctrl+Alt+R` cycles through red modes
- [ ] `Ctrl+Alt+Up` / `Ctrl+Alt+Down` adjust brightness
- [ ] Tray icon appears; right-click menu shows Settings and Quit
- [ ] Settings window opens; sliders, location page, and bindings panel respond
- [ ] City-name geocoding works in the Settings location page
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
