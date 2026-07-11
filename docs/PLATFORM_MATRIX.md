# Platform Matrix

_Canonical platform-support record. Last updated: 2026-07-10 (v0.3.4)._

This is the single source of truth for platform support. A duplicate that once
lived at the repo root has been removed; if you find another matrix anywhere, it
is stale — this file wins.

Status labels: `not-impl` | `compile-stub` | `implemented` | `smoke-tested` | `verified`

**Windows is the only supported release platform.** macOS and Linux are
**experimental and unverified**: some backend code exists, but Cindershift has
never been run on real macOS or Linux hardware, so nothing there is trusted.

## Feature matrix

| Feature | Windows | macOS | Linux |
|---------|---------|-------|-------|
| Warmth/brightness (gamma ramp) | **verified** | experimental (unverified) | experimental (unverified) |
| Red modes (color transform) | **verified** | not-impl | not-impl |
| Red cursor recoloring | **verified** | not-impl | not-impl |
| System tray / menu bar | **verified** | experimental (unverified) | experimental (unverified) |
| Settings window | **verified** | not-impl | not-impl |
| Keyboard hotkey rebinding | **verified** | experimental (unverified) | experimental (unverified) |
| Mouse-button bindings | **verified** | not-impl | not-impl |
| Location sun scheduling | **verified** | experimental (unverified) | experimental (unverified) |
| Location lookup (Nominatim, opt-in) | **verified** | experimental (unverified) | experimental (unverified) |
| Autostart at login | **verified** | experimental (unverified) | experimental (unverified) |
| Emergency quit/reset | **verified** | compile-stub | compile-stub |

"experimental (unverified)" means backend code is present and compiles, but has
never run on that OS. It is not shipped, promoted, or supported.

## Runtime verification environment

| Platform | Hardware | Date | Who |
|----------|----------|------|-----|
| Windows 11 | Lenovo Legion 5, i9-14900HX, RTX 4060, AW3423DWF OLED | 2026-07 | author |
| macOS | none — never run | — | — |
| Linux | none — never run | — | — |

## CI

CI compiles all three targets. **Compile success is not runtime verification** —
a green macOS/Linux build proves only that the code compiles, never that any
feature works there.

## macOS / Linux status

Both are experimental and unsupported. The backend modules
(`display/macos.rs`, `display/linux.rs`, and the macOS/Linux arms of
`runtime.rs` / `platform.rs`) are unverified scaffolding. Red modes are not
implemented off Windows (they depend on the Windows Magnification color
transform). See `docs/KNOWN_LIMITATIONS.md` for the specifics that block a
macOS or Linux release.
