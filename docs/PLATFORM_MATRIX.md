# Platform Matrix

_Last updated: 2026-07-08_

Status labels: `not-impl` | `compile-stub` | `implemented` | `smoke-tested` | `verified` | `release-ready`

## Feature matrix

| Feature | Windows | macOS | Linux |
|---------|---------|-------|-------|
| Warmth/brightness (gamma ramp) | **verified** | compile-stub | compile-stub |
| Red modes (color transform) | **verified** | not-impl | not-impl |
| Red cursor recoloring | **verified** | not-impl | not-impl |
| System tray / menu bar | **verified** | not-impl | not-impl |
| Settings window | **verified** | not-impl | not-impl |
| Keyboard hotkey rebinding | **verified** | not-impl | not-impl |
| Autostart at login | **verified** | not-impl | not-impl |
| Emergency quit/reset | **verified** | compile-stub | compile-stub |
| Location-based scheduling | not-impl | not-impl | not-impl |
| Mouse-button bindings | not-impl | not-impl | not-impl |
| Transition overlay/animation | not-impl | not-impl | not-impl |
| Custom day-curve editor | not-impl | not-impl | not-impl |

## CI status

| Job | Windows | macOS | Linux |
|-----|---------|-------|-------|
| cargo fmt --check | not wired | not wired | not wired |
| cargo clippy | not wired | not wired | not wired |
| cargo test | not wired | not wired | not wired |
| cargo build --release | not wired | not wired | not wired |

_CI workflow added in harness commit; results pending first Actions run._

## Runtime verification environment

| Platform | Hardware | Date | Who |
|----------|----------|------|-----|
| Windows 11 | Lenovo Legion 5, i9-14900HX, RTX 4060, AW3423DWF OLED | 2026-07-08 | author |
| macOS | none | — | — |
| Linux | none | — | — |

## macOS implementation notes

Required for smoke-tested status:
- CoreGraphics gamma table (`CGSetDisplayTransferByTable`) for warmth/brightness
- Full-screen color transform equivalent for red modes (no direct Magnification
  analog; CGDisplayModeRef or CALayer color matrix are candidates — needs research)
- NSStatusItem for menu bar
- AppKit or SwiftUI settings window (or a custom-painted equivalent)
- Global hotkeys via CGEventTap (Carbon is deprecated)
- Login item via SMLoginItemSetEnabled or ServiceManagement

## Linux implementation notes

Required for smoke-tested status:
- XRandR gamma (`XRRSetCrtcGamma`) for warmth/brightness on X11
- Wayland: no uniform gamma control; wlr-gamma-control-unstable-v1 where supported
  (sway, river); GNOME/KDE have partial/none. Must document honestly.
- Red modes: color transform via XRandR or Wayland protocols (no clean universal path)
- tray: libappindicator / SNI protocol (fragmented: works on GNOME with extension,
  works natively on KDE and XFCE)
- Settings: GTK4 or hand-painted X11/Wayland equivalent
- Global hotkeys: X11 XGrabKey or libxkbcommon; Wayland has no global hotkey API
- Autostart: XDG desktop file in ~/.config/autostart/
