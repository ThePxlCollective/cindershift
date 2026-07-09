# Decision Log

One entry per architectural or significant design decision. Newest at the top.

---

## D-010 — 2026-07-08 — Harness before features

**Decision:** Build the full loop engineering harness (docs, CI, xtask, commands,
agents) before implementing any product feature.

**Rationale:** Long autonomous sessions without a harness drift chaotically.
Without a state file, the next session can't tell what's done, what's broken, or
what to do next. The harness overhead is small; the drift cost is large.

**Applies to:** Every future session opens with `/bootup` and closes by updating
`docs/LOOP_LOG.md` and `docs/PROJECT_STATE.md`.

---

## D-009 — 2026-07-08 — GNU toolchain on dev machine; MSVC in CI

**Decision:** Development uses `stable-x86_64-pc-windows-gnu`; GitHub Actions
Windows CI uses the default MSVC toolchain.

**Rationale:** The dev machine has GNU installed and it works. CI Windows runners
ship MSVC by default; switching to GNU in CI adds complexity for no benefit since
the code has no GNU-specific constructs. Both produce valid Windows PE binaries.
The `#[link(name = "...")]` attributes work with both linkers.

**Constraint:** If any GNU-specific dependency is ever added, this decision must be
revisited and CI updated accordingly.

---

## D-008 — pre-2026-07-08 — No IP geolocation / no cloud geocoding / no OS location API

**Decision:** Location-based scheduling will use manual lat/lon entry only. No
network geocoding. No OS location API (no Windows Location API, no Core Location).
Sunrise/sunset computed locally from the coordinates the user types.

**Rationale:** This app is a background utility. The privacy stance is "nothing
leaves the machine." Using IP geolocation or cloud geocoding would require a
network call for basic functionality and would leak the user's IP or location to
a third party. Using the OS location API requires a permission prompt and is
unnecessary for a simple lat/lon computation.

**Future:** An optional offline city lookup (a bundled small database) may be
considered if it is free, small enough to justify, and clearly documented.

---

## D-007 — pre-2026-07-08 — Tray as hidden tool window (not message-only)

**Decision:** The tray host window is a hidden `WS_EX_TOOLWINDOW` top-level window,
not a message-only (`HWND_MESSAGE`) window.

**Rationale:** Message-only windows do not receive broadcast messages like
`TaskbarCreated`. Without that broadcast, the tray icon is not re-added when
Explorer restarts (e.g., after an Explorer crash or a slow login). A hidden
tool window receives the broadcast and can re-add the icon. The `WS_EX_TOOLWINDOW`
style keeps it off the taskbar and out of Alt+Tab.

---

## D-006 — pre-2026-07-08 — Mouse-button bindings deferred

**Decision:** Keyboard-only bindings shipped in v0.1.0. Mouse-button bindings are
planned for Milestone 5.

**Rationale:** Global mouse hooks (WH_MOUSE_LL) are more complex than
`RegisterHotKey`. They require careful hook management, cross-thread message
posting, and timeout handling. Keyboard-first gave users a working, rebindable
experience without the hook complexity. The binding model (`Action` → `Trigger`)
was designed to be extended, so this is a clean addition later.

---

## D-005 — pre-2026-07-08 — Cursor recolor uses two-pass shape extraction

**Decision:** To recolor the system cursor, draw it twice (over black, then over
white), recover the alpha from the difference, then tint the result red.

**Rationale:** A single background color cannot cleanly recover soft cursor edges.
The two-pass approach recovers true per-pixel alpha, giving the recolored cursor
smooth, anti-aliased edges that match the original. A previous single-sentinel
trick rendered the cursor as a black square in some cases.

---

## D-004 — pre-2026-07-08 — Custom-painted settings window (campfire palette)

**Decision:** Settings is a fully hand-painted `WS_POPUP` card with no native
Win32 child controls. All interaction is mouse hit-testing + `WM_KEYDOWN`.

**Rationale:** Native Win32 controls (buttons, sliders, etc.) look dated and
can't carry the app's own identity. A custom-painted card lets the UI express the
"mountain campfire at night" feel that matches the product (warm ember colors,
night-sky gradient). Double-buffered WM_PAINT eliminates flicker during drag.

**Tradeoff:** Accessibility features (screen readers, high-contrast mode) are not
automatically provided. This is a known limitation; the target user is someone who
is actively managing their screen experience, so the tradeoff was accepted.

---

## D-003 — pre-2026-07-08 — Constant mode values persist separately from Day cycle

**Decision:** `const_warmth` and `const_bright` are stored in config alongside the
curve, and are never overwritten by Day cycle. Switching Day cycle → Constant
restores the last Constant values, not whatever the curve happened to show.

**Rationale:** Before this field existed, switching to Constant would show the
curve's current value (e.g., 1900K at 3am), which was confusing. The user had set
6500K as their daytime Constant, but it appeared reset every time they returned
to Constant mode after running Day cycle overnight.

---

## D-002 — pre-2026-07-08 — One unified brightness (slider and hotkeys same model)

**Decision:** The settings Brightness slider and the `BrightnessUp`/`BrightnessDown`
hotkeys control the same underlying screen brightness. There is no separate
"red-mode brightness" or "hotkey-only brightness."

**Rationale:** An earlier design had the hotkeys change a "red level" that only
affected red mode appearance. Users had no way to tell what level they were at
because the slider and the keys operated different values. Unifying them removed
the confusion: move the slider, the hotkey moves the same thing and vice versa.

**Red modes:** Applied at full strength on top of whatever brightness is set.
The red mode strength itself is not user-adjustable (see D-005 for cursor).

---

## D-001 — pre-2026-07-08 — Use Magnification API for red modes (not gamma)

**Decision:** Red modes use `MagSetFullscreenColorEffect` (a 5×5 color matrix from
`Magnification.dll`) rather than the GPU gamma ramp.

**Rationale:** Windows clamps `SetDeviceGammaRamp` values; you cannot push the blue
or green channels to true zero. The predecessor app (RedMode, in C#) used gamma for
red and could never fully suppress green and blue. The Magnification API does not
apply Windows' gamma clamp, so a pure red matrix truly eliminates green and blue.
It is also the right tool for a full color fold (monochrome red requires a
luminance-to-red-channel fold that is a matrix operation, not a simple gamma ramp).

**Tradeoff:** Magnification must be loaded at runtime (`LoadLibraryW`), not linked
at compile time, to avoid a hard dependency on the Magnification accessibility
framework. The gamma ramp (for warmth/brightness) and the Magnification transform
(for red modes) operate on separate layers and stack cleanly.
