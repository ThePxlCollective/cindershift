# Privacy

## The one honest claim

Cindershift is a local-only utility with a single, optional exception: an
**explicit** location lookup you can choose to use. It never runs a network
request on its own — not at startup, not on a timer, not at launch. The only
time anything leaves your machine is when you type a place name or postal code
into the location field and press **Set**. Nothing else is ever sent.

### What never happens

- No network activity at startup, on a timer, or in the background
- No IP geolocation to estimate where you are
- No OS location API (Windows Location, Core Location, GeoClue)
- No telemetry or usage analytics
- No crash reporting or error logging to any service
- No auto-update checks
- No license validation

### The one network feature: location lookup (optional)

Day cycle can follow your local sunrise and sunset. There are two ways to set a
location, and you choose:

1. **Manual coordinates — fully offline.** Type `latitude, longitude` and press
   Set. Cindershift never touches the network on this path. Sunrise/sunset is
   computed locally with an astronomical formula.
2. **Place / postal lookup — one HTTPS request, only when you ask.** If you type
   a postal code or place name and press Set, Cindershift sends *only that text*
   (plus, on Windows, your region as a two-letter country hint) to
   **OpenStreetMap's Nominatim** service (`nominatim.openstreetmap.org`) over
   HTTPS to resolve coordinates. This happens only on that button press. The
   disclosure is shown right next to the field so the choice is always informed.
   The resolved coordinates are stored locally; nothing else is sent or kept
   remotely.

You can skip location entirely — the first-run tutorial always offers **Skip
location** before any lookup — and Day cycle falls back to fixed clock times.

### What happens locally

- Config is stored in `%APPDATA%\Cindershift\config.toml` on Windows
- Config contains: warmth/brightness curve points, mode, bindings, and (when set)
  latitude/longitude for sun scheduling
- Lat/lon is used locally to compute sunrise/sunset with an astronomical formula
- The gamma ramp and Magnification color transform are applied via OS APIs that
  operate entirely within the local display pipeline

## Audit checklist

Run this before any release:

- [ ] The only outbound network code is in `src/geocode.rs` (the Nominatim lookup)
- [ ] `geocode::lookup`/`lookup_postal` are called only from explicit user actions
      in `ui::settings` (button press), never from startup, a timer, or launch
- [ ] Nothing in `src/` uses `WinHttpOpen`, `WinInet`, `URLDownload`, or an OS
      location API
- [ ] With no location lookup performed, a network sniffer shows zero outbound
      connections during 5 minutes of normal operation
- [ ] A place lookup shows exactly one HTTPS connection to
      `nominatim.openstreetmap.org`, and only after the Set button is pressed
- [ ] The manual-coordinate path shows zero network connections
- [ ] `Cargo.toml` networking surface is limited to `ureq` (HTTPS via native-tls)
      used solely by `geocode.rs`
- [ ] `cargo xtask doc-check` passes (privacy claims match the code)

## Medical/wellness claims

Cindershift is a display utility, not a medical device.

**Acceptable:**
- "Built because late-night screen use gave the author headaches"
- "May help reduce eye strain for some users"
- "Designed for circadian-aware late-night use"

**Not acceptable:**
- "Cures, treats, prevents, or diagnoses headaches or migraines"
- "Clinically proven to improve sleep"
- "Medically endorsed"
- Any claim that implies it is a health device or has FDA/CE approval

Review all user-facing copy (README, settings text, release notes) against this
list before any public release.
