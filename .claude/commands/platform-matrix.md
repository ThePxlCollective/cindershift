# /platform-matrix

Print the current platform support matrix.

## Steps

Read `docs/PLATFORM_MATRIX.md` and print a compact version:

```
=== Platform Matrix ===
                     Windows    macOS      Linux
Warmth/brightness    verified   not-impl   not-impl
Red modes            verified   not-impl   not-impl
Red cursor           verified   not-impl   not-impl
Tray/menu bar        verified   not-impl   not-impl
Settings window      verified   not-impl   not-impl
Hotkeys              verified   not-impl   not-impl
Autostart            verified   not-impl   not-impl
Quit/reset           verified   stub       stub
Location scheduling  not-impl   not-impl   not-impl
Mouse bindings       not-impl   not-impl   not-impl
CI: fmt/clippy/test  pending    pending    pending
CI: build            pending    pending    pending
======================
Legend: verified | compile-stub | implemented | smoke-tested | release-ready | not-impl
```

Then check if any feature is marked "implemented" but not yet "verified" or
"smoke-tested" — these are the ones at most risk and should be noted.
