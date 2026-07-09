# Known Limitations

These are documented, accepted limitations — not bugs. Each has a rationale.

## Platform

### macOS: not implemented

The macOS display backend (`src/display/macos.rs`) is a stub that compiles but
does nothing at runtime. The full implementation (CoreGraphics gamma, Magnification
equivalent, NSStatusItem, CGEventTap, AppKit/SwiftUI settings) is planned for
Milestone 7.

### Linux: not implemented

The Linux display backend (`src/display/linux.rs`) is a stub that compiles but
does nothing at runtime. The X11 implementation (XRandR gamma, SNI tray,
XGrabKey hotkeys, GTK4 settings) is planned for Milestone 8.

### Linux + Wayland: no uniform gamma control

Wayland compositors do not expose a universal gamma control protocol. The
`wlr-gamma-control-unstable-v1` protocol works on compositors that implement it
(sway, river, some others), but not on GNOME or KDE. Cindershift will document
which compositors are supported rather than pretending Wayland has uniform support.

### Linux: no global hotkeys on Wayland

Wayland has no standardized global hotkey API. XGrabKey only works on X11.
Cindershift's Linux global hotkeys will be X11-only until a cross-compositor
protocol exists.

## Features

### Location-based scheduling: not wired

The `Config` struct has a `location: Option<Location>` field, but it is always
`None`. The Day cycle mode uses fixed clock times rather than real sunrise/sunset.
Location-based scheduling is planned for Milestone 2.

### Mouse-button bindings: not implemented

The settings bindings panel captures keyboard combos only. Global mouse-button
bindings (via WH_MOUSE_LL) are planned for Milestone 5.

### Custom day-curve editor: not implemented

The `Curve` type supports multi-point drag editing and `add_point`/`remove_point`,
but there is no UI for it. "Day cycle" always uses the built-in default curve.
A curve editor is planned but not yet scheduled.

### Transition overlay/animation: not implemented

Sunrise/sunset overlay animations are planned for Milestone 4. The toggle for
enabling/disabling animations will be added in Milestone 3.

## Windows-specific

### Gamma ramp range: driver-dependent

Some display drivers silently clamp `SetDeviceGammaRamp` values at the extremes
of the range. Very warm (< ~1500K) settings may not be applied exactly as
requested on all hardware. This is a Windows driver behavior, not a Cindershift bug.

### Magnification API availability

The red mode color transform uses `Magnification.dll`, loaded at runtime. If the
DLL is not present (unusual but possible on stripped-down systems), red modes
silently do nothing. The app logs "Magnification runtime ready: false" in that case.

### Multi-monitor red modes

The gamma ramp (warmth/brightness) is applied per-display by walking
`EnumDisplayDevices`. The Magnification color transform is a single full-screen
effect that covers all displays simultaneously. Per-monitor red modes are not
currently possible with the Magnification API.

### Code signing / SmartScreen

Cindershift binaries are not code-signed. Windows SmartScreen will show a warning
on first run for unsigned executables downloaded from the internet. Users who build
from source do not see this warning. Code signing requires a certificate purchase;
it is deferred until the project is ready for public distribution.

## Accessibility

### No screen reader support in settings

The custom-painted settings window does not implement UI Automation or MSAA
accessibility interfaces. Screen readers cannot enumerate the settings controls.
This is a tradeoff of the custom-painted approach (see D-004 in DECISION_LOG.md).

### No high-contrast mode support

The settings window's hardcoded campfire palette is not adjusted for Windows high-
contrast mode. Users who rely on high-contrast mode will see the normal palette.
