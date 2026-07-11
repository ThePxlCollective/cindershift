# Cindershift — Project Audit

A snapshot of the project for an outside reviewer: what it is, why it exists, how
it is built, where it stands, and what is left. First written 2026-07-08; updated
2026-07-10 for v0.3.4. For the live current state, see `docs/PROJECT_STATE.md`
(canonical).

- Repo: `github.com/ThePxlCollective/cindershift` (private)
- Language: Rust 2021, GNU toolchain (`stable-x86_64-pc-windows-gnu`, MinGW-w64 for linking)
- Dependencies: `serde`, `toml`, `ureq` (native-tls only) and `serde_json` for the
  optional location lookup; `gtk` on Linux only. No UI framework, no Electron.
- Latest version: `v0.3.4` (Windows). Windows is the only supported platform.
- Binary: ~2 MB. Memory: ~3.6 MB private working set. CPU: ~0% at idle.

---

## 1. The goal and the vision

**The problem it solves (real, personal):** the author works late, uses OLED
monitors, and gets headaches from late-night screen use that carry into the next
day. Blue light late at night is the trigger. Existing apps only lay a red *tint*
over the screen, which does little because the display is still emitting full blue
and green behind the tint.

**The core idea:** don't tint. Change the actual signal going to the display so
green and blue stop emitting, leaving *real* red light. On an OLED those subpixels
then emit nothing, so the red is clean. Pair that with a warmth-and-brightness
schedule that shifts through the day, and software dimming that can go lower than
the panel normally allows (which also keeps many panels out of the low-brightness
range where PWM flicker causes strain).

**The vision:** a tiny, native, cross-platform background app that (a) shifts
screen warmth and brightness through the day, (b) drops into a true red light mode
on a keypress, and (c) stays out of the way and costs nothing to run. It should
feel like a quiet, well-made utility, not a heavy "app."

**Origin:** there was a rougher C# predecessor called *RedMode* (see `HISTORY.md`).
It used the gamma ramp for red, which Windows clamps, so it could never reach true
red and could not do a readable red where the whole screen stays usable. Cindershift
was rebuilt from scratch in Rust to fix that (via the Magnification color transform,
which Windows does not clamp) and to be portable.

---

## 2. What it does today (Windows)

- **Daily warmth + brightness cycle.** A curve maps time of day to color
  temperature (Kelvin) and brightness (0–1). Applied via the GPU gamma ramp,
  refreshed every 60 seconds. Works across multiple monitors and multiple GPUs.
- **Two scheduling modes:** *Day cycle* (screen shifts on the built-in curve) or
  *Constant* (hold one warmth and brightness you set). The two are independent:
  Constant values are remembered even while Day cycle is active.
- **Three on-demand red modes**, cycled with a hotkey:
  - *Monochrome* — everything folded to shades of red, still readable.
  - *Pure* — green and blue dropped entirely; the truest red.
  - *Amber* — like monochrome but folded onto a warm amber, gentler on the eyes.
- **Red cursor.** The OS draws the cursor on a layer the screen color effect can't
  reach, so Cindershift swaps the system cursors for red copies (own tint per mode,
  fixed brightness) and restores them when red mode turns off.
- **One unified brightness.** The settings Brightness slider and the up/down
  hotkeys control the *same* screen brightness (the gamma ramp). Red modes are
  applied at full strength; how dim the screen looks comes purely from that one
  brightness underneath.
- **Rebindable keyboard shortcuts.** A gear in settings opens a bindings panel;
  every action (red mode, brighter, dimmer, warmer, cooler) can be bound to any
  Ctrl/Alt/Shift + key combo. Quit stays a fixed Ctrl+Alt+Q.
- **A custom-painted settings window** with the app's own look (see §4).
- **System tray** icon, autostart at login, single small config file.

Platform status: **Windows is the only supported platform.** macOS and Linux are
experimental and unverified — some backend code exists but has never run on real
hardware (see `docs/PLATFORM_MATRIX.md`).

---

## 3. How it works (the two core mechanisms)

Everything hangs off two Windows facilities, chosen deliberately:

**Warmth and brightness → the GPU gamma ramp.** `SetDeviceGammaRamp` per display.
A warmth in Kelvin becomes an (r,g,b) scaling via a Tanner-Helland approximation
(`color.rs`), brightness scales all three, and the ramp is written to every
attached display (walking `EnumDisplayDevices`, so it covers multi-monitor and
multi-GPU setups). Gamma is the natural, Windows-accepted fit for gentle color
temperature shifts.

**Red modes → the Magnification full-screen color transform.** `MagSetFullscreenColorEffect`
with a 5x5 color matrix, loaded from `Magnification.dll` at runtime. Windows does
*not* clamp this the way it clamps gamma, so it can reach true pure red, and because
it transforms the whole image at once it can fold content to readable red/amber
(which the gamma approach fundamentally cannot). This effect sits on top of the
gamma ramp, so warmth/brightness still apply underneath a red mode.

Why this split matters: it is the whole reason the app exists. The predecessor used
gamma for red and hit Windows' clamp; the Magnification path is what made true red
and readable red possible.

---

## 4. Architecture (module map)

```
src/
  main.rs            Entry point + CLI subcommands (settings, install, schedule,
                     autostart, reset). No args = run the background app.
  runtime.rs         The running app: message loop, global hotkeys (registered
                     from the user's bindings), the 60s daily-cycle timer, red-mode
                     switching, brightness/warmth nudges, and cross-thread messages
                     to/from the settings window. Publishes current mode/brightness/
                     warmth as atomics so settings can follow along.
  config.rs          Load/save %APPDATA%\Cindershift\config.toml (TOML via serde):
                     warmth + brightness curves, remembered Constant values, and
                     key bindings.
  schedule.rs        Curve type: a few (hour, value) points, linear interpolation,
                     wraps across midnight. target_at() reads both curves at a time.
  color.rs           kelvin_to_rgb (Tanner-Helland approximation).
  redmode.rs         RedMode enum (Off/Monochrome/Pure/Amber), cycle order, index.
  hotkeys.rs         Action, KeyCombo{ctrl,alt,shift,vk}, Bindings, vk label names.
  autostart.rs       HKCU\...\Run registry entry for launch-at-login.
  tray.rs            System tray icon (Shell_NotifyIcon). Recovers the icon on the
                     TaskbarCreated broadcast so it survives login / Explorer restart.
                     Right-click menu; spawns the settings window on a thread.
  ui/settings.rs     The settings window (see below).
  display/
    mod.rs           Display trait + platform dispatch + a preview() free function.
    windows.rs       The Windows color pipeline: gamma ramp (warmth/brightness) and
                     Magnification color transform (red modes). Also the identity/
                     pure_red/monochrome_red/amber_red matrices.
    cursor.rs        Recolor the system cursors to red (two-pass extraction, below).
    macos.rs         Stub (CoreGraphics pipeline is future work).
    linux.rs         Stub (XRandR / Wayland is future work).
```

**The settings window (`ui/settings.rs`) is fully hand-painted.** It is a frameless
`WS_POPUP` card with rounded corners and a drop shadow, no child controls at all.
One double-buffered `WM_PAINT` draws everything (a night-sky-to-ember gradient,
cream text, amber accents, a segmented Day cycle / Constant toggle, two custom
sliders, red-mode swatch buttons, Save/Cancel, and a gear that flips to a second
"Bindings" page). All interaction is mouse hit-testing plus `WM_KEYDOWN` for
capturing a binding. The card was chosen over native controls to carry the app's
own look ("mountain campfire" palette). It can be verified in screenshots via
`PrintWindow` with `PW_RENDERFULLCONTENT`.

**Cursor recolor (`display/cursor.rs`)** draws each system cursor twice, once over
black and once over white, and recovers true shape and soft edges from the
difference (alpha = 255 minus the per-channel gap). It then tints the result red
per mode. This replaced an earlier single-sentinel-color trick that was fragile
(it once rendered the whole cursor as a black square).

**Cross-thread design.** The settings window runs on a thread spawned by the tray,
in the *same process* as the running app. They coordinate with thread messages:
settings asks the runtime to switch red mode, to suspend hotkeys while the bindings
panel captures a combo, and to re-register hotkeys afterward; the runtime publishes
current mode/brightness/warmth as atomics that the settings window polls ~7x/second
so hotkey changes show live in the open window.

---

## 5. Config model (worth understanding)

`config.toml` stores:
- `warmth` and `brightness` as curves (`[[hour, value], ...]`). A single point means
  Constant mode; multiple points mean Day cycle. Day cycle currently always uses the
  built-in default curve (there is no custom-curve editor yet).
- `const_warmth` / `const_bright`: the Constant-mode values, kept *separately and
  always*, so switching Day cycle → Constant restores what was last set rather than
  the day curve. (This was a real bug that this field fixed.)
- `bindings`: a list of `{action, ctrl, alt, shift, vk}`. Absent means "use
  defaults" (Ctrl+Alt+R / Up / Down).

The system clock provides local time. `location` is optional: set by fully-offline
manual `lat, lon` entry, or by an opt-in OpenStreetMap/Nominatim lookup that runs
only on an explicit button press (see `docs/PRIVACY.md`). When set, Day cycle
anchors to that place's real sunrise/sunset; otherwise it uses fixed clock times.

---

## 6. Recent design decisions (context for the current state)

- **One brightness.** The up/down hotkeys used to change a red-mode-only "red level"
  that did nothing outside red mode and was invisible in the app. They now control
  the same screen brightness as the slider. Red modes apply at full strength.
- **Constant values persist across Day cycle** (via `const_warmth`/`const_bright`).
- **Cursor is a fixed color per mode** (no user slider); the earlier per-mode
  brightness slider was removed after it produced a confusing/broken cursor.
- **Settings redesigned** from default grey Win32 controls into the campfire card.
- **Keyboard rebinding shipped;** mouse-button binding deliberately deferred.
- **Tray login-reliability fixed** (message-only window could not receive the
  TaskbarCreated broadcast; now a hidden tool window that re-adds the icon).

---

## 7. Known gaps and roadmap

Done since the original snapshot:

- **Location-based sun scheduling — shipped.** Manual `lat, lon` entry is fully
  offline; an opt-in Nominatim lookup resolves a place/postal code only on an
  explicit button press (disclosed in the UI). Day cycle anchors to real
  sunrise/sunset when a location is set.
- **Mouse-button bindings — shipped.** Middle/X1/X2 via `WH_MOUSE_LL`.

Still approved / planned, roughly in priority order:

1. **macOS port.** `display/macos.rs` is a stub. Needs CoreGraphics gamma
   (`CGSetDisplayTransferByTable`), a color-transform red mode, an NSStatusItem tray,
   an AppKit settings UI, and Carbon/CGEventTap hotkeys. Roughly 2–3 weeks.
4. **Linux port.** `display/linux.rs` is a stub. X11 via XRandR gamma (like Redshift)
   plus the fragmented Wayland story, GTK UI, libappindicator tray. Roughly 3–4 weeks.
5. **Custom day-curve editor.** Today "Day cycle" always uses the built-in default
   curve; the `Curve` type already supports multi-point editing, but there is no UI.
6. **Code signing** for distribution (unsigned builds trip SmartScreen).

(Historical note: the original snapshot flagged two README overclaims — "location"
and "mouse buttons." Both features are now implemented, and the README/privacy
docs were reconciled to one truthful claim in v0.3.4.)

---

## 8. Build and run

```
cargo build --release
./target/release/cindershift install    # copy to %LOCALAPPDATA% + enable autostart
./target/release/cindershift            # run now (tray + hotkeys + daily cycle)
./target/release/cindershift settings   # start the runtime (if needed) and open Settings
./target/release/cindershift reset      # force screen + cursor back to normal
```

Default shortcuts: **Ctrl+Alt+R** cycles red modes, **Ctrl+Alt+Up/Down** brighten/dim,
**Ctrl+Alt+Q** quits and restores. All except Quit are rebindable in settings.

---

## 9. What a reviewer might look at first

- `HISTORY.md` — why the gamma approach failed and why the Magnification transform
  is the heart of the project.
- `display/windows.rs` — the two mechanisms in one file (gamma + color matrices).
- `ui/settings.rs` — the hand-painted window and the cross-thread sync.
- `runtime.rs` — the message loop, binding-driven hotkeys, and the nudge/apply logic.
- `git log` (or `GIT-LOG.txt` in this archive) — the session-by-session progression.
