# Project State

_Canonical current-state record. Last updated: 2026-07-11 (v0.3.5 — patch)._

## At a glance

| Item | Value |
|------|-------|
| Version | 0.3.5 |
| Toolchain | stable-x86_64-pc-windows-gnu (MinGW-w64 / WinLibs for linking) |
| Dependencies | serde, toml, ureq (native-tls only), serde_json; gtk (Linux only) |
| Supported release platform | Windows only |
| Automated tests: 63 (62 run + 1 ignored display test); run `cargo test` |
| Binary size | ~2 MB (release build) |

## Platform status

| Platform | Overall | Runtime |
|----------|---------|---------|
| Windows | **verified** | All features working |
| macOS | experimental (unverified) | Never run on real hardware |
| Linux | experimental (unverified) | Never run on real hardware |

macOS and Linux are experimental and unsupported. See
`docs/PLATFORM_MATRIX.md` (the canonical matrix) for the per-feature breakdown.

## What v0.3.5 changed (patch)

- **Fixed the CLI coordinate display.** `cindershift location status` and the
  "location set" message now label hemispheres correctly (N/S for latitude, E/W
  for longitude) using absolute values, instead of always printing N/E. Zero uses
  the positive labels (`0°N, 0°E`) by convention.

## What v0.3.4 changed (Windows corrective release)

- **Privacy claims made truthful.** The old "never touches the internet" claim
  was false — Cindershift has an optional OpenStreetMap/Nominatim location lookup.
  Docs and UI now disclose it plainly, and the disclosure sits beside the action.
- **Location onboarding repaired.** The first-run tutorial always offers
  "Skip location" before any lookup. A manual `latitude, longitude` path resolves
  fully offline. A place/postal lookup runs only on an explicit button press.
- **Geocoding hardened.** Handwritten JSON parsing replaced with a typed
  `serde_json` model; bounded query length, explicit timeout, validated
  coordinates, richer errors. The HTTPS request runs on a worker thread and
  returns an owned result to the UI, so the Settings window never blocks.
- **`cindershift settings` is safe.** It now routes through the same
  single-instance/runtime path as `open`, so Settings always has a runtime owner
  that captured the display baseline and restores it on Cancel/close/Save/Quit.
- **Config persistence hardened.** Values are validated (finite, in-range hours,
  brightness, Kelvin, coordinates); writes are atomic (temp file + `MoveFileExW`
  replace); a corrupt config is preserved as `config.invalid.toml` and reported
  rather than silently discarded.
- **Better failure feedback.** Duplicate bindings are caught before registration;
  failed `RegisterHotKey` calls are flagged in Settings and logged; a mouse
  button being bound no longer fires its old action; if Magnification is
  unavailable, Settings says red modes are unavailable instead of faking success.
- **Docs reconciled.** One canonical platform matrix (the root duplicate was
  removed), one truthful privacy claim, and a `cargo xtask doc-check` validator.

## What works on Windows (verified manually)

- Daily warmth + brightness curve (GPU gamma ramp, multi-monitor, multi-GPU)
- Constant mode and Day cycle mode; location-anchored sunrise/sunset
- Monochrome, Pure, and Amber red modes (Magnification color transform)
- Red cursor recoloring per mode
- System tray icon (recovers on Explorer restart/login)
- Settings window (custom-painted campfire card)
- Keyboard and mouse-button binding
- Optional location lookup (offline coords, or opt-in Nominatim)
- Autostart at login (HKCU Run registry key)
- Emergency quit/reset (`Ctrl+Alt+Q`, `cindershift reset`)

## Config location

`%APPDATA%\Cindershift\config.toml` (a corrupt file is kept as
`config.invalid.toml` for diagnosis).

## Build note

The `x86_64-pc-windows-gnu` toolchain needs a full MinGW-w64 (gcc + binutils) to
link the `windows-sys` import libraries pulled in by the HTTPS stack. WinLibs is
the reference toolchain. See `docs/TOOLCHAIN.md` and `docs/DECISION_LOG.md`.

## Next

Windows hardening is the focus. macOS/Linux remain experimental and out of scope
until they can be run and verified on real hardware.
