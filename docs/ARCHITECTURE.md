# Architecture

## Module map

```
src/
  main.rs            Entry point + CLI subcommands
                     Commands: settings, install, schedule, autostart, reset
                     No args → runtime::run() (the background app)

  runtime.rs         The running app
                     - Windows message loop
                     - Global hotkeys (from user's bindings via RegisterHotKey)
                     - 60s timer → refresh warmth/brightness from curve
                     - Red mode dispatch
                     - Brightness/warmth hotkey nudges
                     - Cross-thread atomics (mode, brightness, warmth, thread id)
                     - WM_APP messages from settings window
                     Non-Windows: stub functions that print and return

  config.rs          Load/save %APPDATA%\Cindershift\config.toml
                     - warmth/brightness curves (multi-point = Day cycle,
                       single-point = Constant)
                     - const_warmth / const_bright (Constant-mode values,
                       kept separately so Day cycle doesn't overwrite them)
                     - bindings [{action, ctrl, alt, shift, vk}]
                     - location: Option<Location> (lat/lon, currently always None)
                     On-disk format (ConfigFile) is separate from Config to avoid
                     serde traits infecting the public type

  schedule.rs        Curve type and interpolation
                     - Point { hour: f32, value: f32 }
                     - Curve: sorted Vec<Point>, linear interpolation, midnight wrap
                     - target_at(): read warmth + brightness at a given hour
                     Pure Rust; no platform dependencies

  color.rs           kelvin_to_rgb()
                     Tanner-Helland approximation, output 0.0–1.0 per channel
                     Pure Rust; no platform dependencies

  redmode.rs         RedMode enum (Off, Monochrome, Pure, Amber)
                     - next(): cycling order
                     - index() / from_index(): cross-thread identity
                     Pure Rust; no platform dependencies

  hotkeys.rs         Action, KeyCombo, Bindings
                     - Action: ToggleRedMode, BrightnessUp, BrightnessDown,
                               WarmerNow, CoolerNow
                     - KeyCombo: {ctrl, alt, shift, vk: u32}
                     - Bindings: Vec<(Action, KeyCombo)>
                     - vk_label(): human-readable VK name
                     Pure Rust; used by runtime (RegisterHotKey) and settings
                     (capture panel)

  autostart.rs       Launch-at-login
                     Windows: HKCU\...\CurrentVersion\Run registry key
                     Non-Windows: stubs (false/false/false)

  tray.rs            System tray icon (Windows only — mod gated in main.rs)
                     - Shell_NotifyIcon + host WndProc
                     - Right-click menu: Settings, Quit
                     - Recovers icon on TaskbarCreated broadcast
                     - Guard prevents multiple concurrent settings windows

  ui/
    mod.rs           Re-exports settings module
                     Windows: pub mod settings (the real window)
                     Non-Windows: pub mod settings { pub fn open() { println! } }

    settings.rs      The settings window (Windows only)
                     - Frameless WS_POPUP card, custom-painted (campfire palette)
                     - Double-buffered WM_PAINT (no flicker on slider drag)
                     - Pages: main (sliders + swatches) and bindings (key capture)
                     - Polls runtime atomics at 150ms to follow hotkey changes
                     - Posts WM_APP messages to runtime (mode change, suspend/rebind)

  display/
    mod.rs           Display trait + platform dispatch
                     - Display trait: apply(ScreenTarget), set_red_mode(RedMode)
                     - active() → platform-specific Display implementation
                     - preview() → apply without going through the runtime
                     - reset() → restore screen + cursor to normal
                     Non-Windows: no-op stubs for preview() and reset()

    windows.rs       Windows color pipeline
                     Warmth/brightness: SetDeviceGammaRamp per display
                       via EnumDisplayDevices (multi-monitor/multi-GPU)
                     Red modes: MagSetFullscreenColorEffect (5×5 color matrix)
                       loaded from Magnification.dll at runtime
                     Matrices: identity, pure_red, monochrome_red, amber_red

    cursor.rs        System cursor recoloring (Windows only, cfg-gated)
                     Two-pass shape extraction (draw over black + over white,
                     recover alpha from difference, tint to red)
                     12 cursor shapes replaced; animated cursors left alone

    macos.rs         macOS stub (compile only, no runtime effect)
    linux.rs         Linux stub (compile only, no runtime effect)

xtask/
  src/main.rs        Project automation commands
                     doctor, test-all, build-all, ci-check,
                     platform-matrix, resource-check, release-gate, handoff
```

## Two core mechanisms (why the app exists)

**Warmth/brightness → GPU gamma ramp**

`SetDeviceGammaRamp` writes a 256-entry per-channel ramp to each display's
device context. Warmth in Kelvin becomes (r, g, b) scaling via the Tanner-Helland
approximation; brightness scales all three channels. Applied to every display
returned by `EnumDisplayDevices` (ATTACHED_TO_DESKTOP filter).

**Red modes → Magnification color transform**

`MagSetFullscreenColorEffect` applies a 5×5 matrix to every pixel before it
reaches the display. Windows does NOT apply the gamma clamp to this path, which
is why the app can produce true pure red (green/blue channels truly zeroed) and
a luminance-preserving monochrome red fold. The predecessor (RedMode, C#) used
only the gamma ramp and could never fully suppress blue/green due to Windows clamping.

The two mechanisms stack: gamma (warmth/brightness) applies first in the signal path;
Magnification transform applies last. Both can be active simultaneously.

## Cross-thread design

The runtime (message loop) and settings window run on separate threads in the same
process. Communication:
- `RUNTIME_TID`: AtomicU32, the runtime thread id — settings window posts `WM_APP`
  messages to this thread
- `CURRENT_MODE`: AtomicU32, the active red mode index
- `CURRENT_BRIGHT` / `CURRENT_WARMTH`: AtomicU32, polled by settings at 150ms
- `WM_APP_SET_MODE` (0x8001): set red mode from settings
- `WM_APP_SUSPEND` (0x8002): drop hotkeys so bindings panel can capture
- `WM_APP_REBIND` (0x8003): re-read config and re-register hotkeys

The settings window never calls Win32 display functions directly; it only asks the
runtime to change state via thread messages. This keeps all gamma/Magnification
calls on one thread and avoids race conditions on the display handles.

## Config model

`config.toml` (TOML via serde):

```toml
warmth = [[hour, kelvin], ...]      # multi-point = Day cycle; single = Constant
brightness = [[hour, value], ...]   # value: 0.0–1.0
const_warmth = 6500.0               # Constant mode value (kept across Day cycle)
const_bright = 0.8

[[bindings]]
action = "toggle_red"
ctrl = true
alt = true
vk = 82                             # 0x52 = 'R'
```

`const_warmth` / `const_bright` are stored separately from the curve so switching
Day cycle → Constant restores the last Constant values, not the curve's current value.

Missing fields fall back to defaults, not errors, so old config files load cleanly.

## Planned architecture changes (Milestone 6)

Platform-specific code will be extracted into adapter traits under `src/platform/`:
- `DisplayAdapter`
- `TrayAdapter`
- `HotkeyAdapter`
- `AutostartAdapter`
- `OverlayAdapter`

The current Windows implementations will become `src/platform/windows/*.rs`.
Core logic (schedule, color, sun, config, redmode) stays platform-agnostic.
