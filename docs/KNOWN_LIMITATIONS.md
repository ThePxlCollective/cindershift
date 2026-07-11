# Known Limitations

These are documented, accepted limitations — not bugs. Each has a rationale.

## Platform

### macOS: experimental and unverified

The macOS backend (`src/display/macos.rs` and the macOS arms of `runtime.rs` /
`platform.rs`) contains real code but has **never been run on real macOS
hardware**, so nothing there is trusted or supported. Red modes are not
implemented off Windows (they depend on the Windows Magnification transform).
Menu-bar interaction and hotkeys are incomplete. Not for release.

### Linux: experimental and unverified

The Linux backend (`src/display/linux.rs` and the Linux arms of `runtime.rs` /
`platform.rs`) contains real code but has **never been run on real Linux
hardware**, so nothing there is trusted or supported. Red modes are not
implemented off Windows. Not for release.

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

### Location lookup requires the network (place/postal only)

Resolving a *place name or postal code* needs a network connection, because it
queries OpenStreetMap Nominatim. This is opt-in and disclosed, and there is a
fully-offline alternative: type `lat, lon` directly. With no internet and no
coordinates, Day cycle falls back to fixed clock times. This is by design, not a
bug (see D-013 in DECISION_LOG.md and `docs/PRIVACY.md`).

### Custom day-curve editor: not implemented

The `Curve` type supports multi-point drag editing and `add_point`/`remove_point`,
but there is no UI for it. "Day cycle" always uses the built-in default curve.
A curve editor is planned but not yet scheduled.

### Transition overlay/animation: removed

Sunrise/sunset overlay animations were cut. Cindershift runs silently with no
animation system; `src/overlay.rs` is an inert no-op kept only so the runtime
call site stays simple.

## Windows-specific

### Gamma ramp range: driver-dependent

Some display drivers silently clamp `SetDeviceGammaRamp` values at the extremes
of the range. Very warm (< ~1500K) settings may not be applied exactly as
requested on all hardware. This is a Windows driver behavior, not a Cindershift bug.

### Magnification API availability

The red mode color transform uses `Magnification.dll`, loaded at runtime. If the
DLL is not present or fails to initialize (unusual but possible on stripped-down
systems), red modes cannot take effect. As of v0.3.4 the Settings window shows
"Unavailable on this PC" beside the red-mode swatches and ignores clicks, and the
runtime logs the failure, rather than recoloring only the cursor and implying the
screen changed.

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
