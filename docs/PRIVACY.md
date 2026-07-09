# Privacy

## Commitments

Cindershift is a local-only utility. It does not communicate with the internet.
Ever. Not for setup, not for features, not for error reporting.

### What never happens

- No network calls of any kind during normal operation
- No IP geolocation to estimate location
- No cloud geocoding (reverse or forward)
- No OS location API (Windows Location, Core Location, GeoClue)
- No telemetry or usage analytics
- No crash reporting or error logging to any service
- No auto-update checks
- No license validation

### What happens locally

- Config is stored in `%APPDATA%\Cindershift\config.toml` on Windows
  (equivalent OS-standard directories on macOS/Linux when implemented)
- Config contains: warmth/brightness curve points, mode, bindings, and (when set)
  manual lat/lon for sun scheduling
- Lat/lon is used locally to compute sunrise/sunset times using an astronomical
  formula — it never leaves the machine
- The screen gamma ramp and Magnification color transform are applied via OS APIs
  that operate entirely within the local display pipeline

### Location feature (when implemented)

- User types coordinates (lat/lon) manually
- Sunrise/sunset is computed by Cindershift's own code using NOAA or similar formula
- No network request is made at any point in this flow
- If an optional offline city database is ever added, it will ship bundled with the
  app (not downloaded at runtime) and will be clearly documented

## Audit checklist

Run this before any release:

- [ ] `cargo grep -r "http" src/` — should return nothing
- [ ] `cargo grep -r "reqwest\|ureq\|hyper\|curl\|socket\|TcpStream\|UdpSocket" src/` — should return nothing
- [ ] `cargo grep -r "WinHttpOpen\|WinInet\|URLDownload\|InternetOpen" src/` — should return nothing
- [ ] `cargo grep -r "NSURLSession\|URLSession\|NSURLConnection" src/` — should return nothing
- [ ] Network sniffer (Wireshark or Process Monitor) shows zero outbound connections
  during 5 minutes of normal operation
- [ ] `Cargo.toml` dependencies have no networking capability:
  - `serde` — serialization only ✓
  - `toml` — parsing only ✓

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
