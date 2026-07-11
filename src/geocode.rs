//! Postal / ZIP code (or place name) → latitude/longitude via Nominatim
//! (OpenStreetMap).
//!
//! Privacy: this is the only part of Cindershift that ever touches the network.
//! It runs *only* when the user explicitly presses the location lookup button,
//! never at startup, on a timer, or on launch. A lookup sends exactly the text
//! the user typed (plus, on Windows, their region as a country hint) to
//! `nominatim.openstreetmap.org` over HTTPS to resolve coordinates. Nothing else
//! is sent, nothing is stored remotely, and the manual latitude/longitude path
//! never calls this module at all.
//!
//! The HTTP call blocks, so it is invoked from a background worker thread (see
//! `ui::settings`) to keep the window responsive. The response is parsed into a
//! typed model with `serde_json`; `parse_places` is pure and network-free so it
//! can be unit-tested without any request.

use serde::Deserialize;

/// The longest query we will send to Nominatim. Postal codes and place names are
/// short; anything longer is almost certainly a mistake, and bounding it keeps a
/// pathological input from being turned into a huge URL.
const MAX_QUERY_LEN: usize = 120;

/// How long to wait for the whole request before giving up.
const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

/// Sent with every request so Nominatim can identify the client, as its usage
/// policy requires. Points at the project so an operator can reach the author.
const USER_AGENT: &str = "Cindershift/0.3.4 (+https://github.com/ThePxlCollective/cindershift)";

/// What can go wrong resolving a location. Surfaced to the settings UI so it can
/// tell the difference between "couldn't reach the service" and "no such place".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeocodeError {
    /// The query was empty or longer than [`MAX_QUERY_LEN`].
    InvalidQuery,
    /// The request could not be made or completed (offline, timeout, HTTP error).
    RequestFailed,
    /// The response body was not the JSON array we expected.
    BadResponse,
    /// The service returned no matching place.
    NoResults,
    /// A place was returned but its coordinates were missing or out of range.
    InvalidCoordinates,
}

impl GeocodeError {
    /// A short, user-facing sentence for the settings status line.
    pub fn message(self) -> &'static str {
        match self {
            GeocodeError::InvalidQuery => "Enter a shorter postal code or place name.",
            GeocodeError::RequestFailed => {
                "Couldn't reach the lookup service. Check your connection, or enter coordinates."
            }
            GeocodeError::BadResponse => {
                "The lookup service gave an unexpected reply. Try again, or enter coordinates."
            }
            GeocodeError::NoResults => "Couldn't find that place. Check it, or enter coordinates.",
            GeocodeError::InvalidCoordinates => {
                "The lookup returned an invalid location. Enter coordinates instead."
            }
        }
    }
}

/// A resolved place: coordinates plus the human-readable name Nominatim returned.
pub type Resolved = (f64, f64, String);

/// One entry in a Nominatim `search` response. `lat`/`lon` come back as strings.
#[derive(Debug, Deserialize)]
struct NominatimPlace {
    lat: String,
    lon: String,
    #[serde(default)]
    display_name: String,
}

/// Resolve a postal / ZIP code to a location, scoping the search to the user's
/// country when it can be determined. A bare code like "90210" matches the same
/// digits in many countries, so without a country hint it can resolve to the
/// wrong place; the Windows region setting supplies one. Falls back to a
/// worldwide search if the scoped one finds nothing.
///
/// Only call this in response to an explicit user action — it makes a network
/// request. See the module docs.
pub fn lookup_postal(code: &str) -> Result<Resolved, GeocodeError> {
    let code = validate_query(code)?;
    if let Some(cc) = country_code() {
        let url = format!(
            "https://nominatim.openstreetmap.org/search?q={}&countrycodes={}&format=json&limit=1",
            url_encode(&code),
            url_encode(&cc),
        );
        match fetch(&url) {
            Ok(hit) => return Ok(hit),
            // Only fall back to a worldwide search when the scoped one simply had
            // no match; a transport/parse error should surface, not be masked.
            Err(GeocodeError::NoResults) => {}
            Err(other) => return Err(other),
        }
    }
    lookup(&code)
}

/// Resolve any free-form query (place name or postal code) worldwide.
///
/// Only call this in response to an explicit user action — it makes a network
/// request. See the module docs.
pub fn lookup(query: &str) -> Result<Resolved, GeocodeError> {
    let query = validate_query(query)?;
    let url = format!(
        "https://nominatim.openstreetmap.org/search?q={}&format=json&limit=1",
        url_encode(&query)
    );
    fetch(&url)
}

/// Trim and bound the query. Returns the cleaned query or [`GeocodeError::InvalidQuery`].
fn validate_query(query: &str) -> Result<String, GeocodeError> {
    let trimmed = query.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_QUERY_LEN {
        return Err(GeocodeError::InvalidQuery);
    }
    Ok(trimmed.to_string())
}

/// Build an agent with an explicit native-tls (schannel on Windows) connector.
/// With ureq's default features off, no TLS backend is wired automatically, so
/// this must be supplied or every HTTPS call fails with "no TLS backend".
fn build_agent() -> Result<ureq::Agent, GeocodeError> {
    let connector = native_tls::TlsConnector::new().map_err(|_| GeocodeError::RequestFailed)?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(connector))
        .build())
}

/// Make the request and return the first valid result.
fn fetch(url: &str) -> Result<Resolved, GeocodeError> {
    let response = build_agent()?
        .get(url)
        .set("User-Agent", USER_AGENT)
        .timeout(TIMEOUT)
        .call()
        .map_err(|_| GeocodeError::RequestFailed)?;
    let body = response
        .into_string()
        .map_err(|_| GeocodeError::RequestFailed)?;
    let places = parse_places(&body)?;
    first_valid(&places)
}

/// Parse a Nominatim `search` JSON array into typed places. Pure and network-free
/// so it can be unit-tested directly; returns [`GeocodeError::BadResponse`] when
/// the body is not the expected JSON array.
fn parse_places(body: &str) -> Result<Vec<NominatimPlace>, GeocodeError> {
    serde_json::from_str(body).map_err(|_| GeocodeError::BadResponse)
}

/// Pick the first place whose coordinates parse and fall within valid ranges.
fn first_valid(places: &[NominatimPlace]) -> Result<Resolved, GeocodeError> {
    if places.is_empty() {
        return Err(GeocodeError::NoResults);
    }
    for place in places {
        if let (Ok(lat), Ok(lon)) = (place.lat.parse::<f64>(), place.lon.parse::<f64>()) {
            if valid_coords(lat, lon) {
                let name = if place.display_name.is_empty() {
                    format!("{lat:.4}, {lon:.4}")
                } else {
                    place.display_name.clone()
                };
                return Ok((lat, lon, name));
            }
        }
    }
    Err(GeocodeError::InvalidCoordinates)
}

/// Whether a latitude/longitude pair is finite and within the valid ranges.
pub fn valid_coords(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
}

/// The user's country as a 2-letter ISO code (e.g. "us"), from the Windows region
/// setting. Returns None off Windows or if it cannot be read.
#[cfg(target_os = "windows")]
fn country_code() -> Option<String> {
    extern "system" {
        fn GetUserDefaultGeoName(geo_name: *mut u16, geo_name_count: i32) -> i32;
    }
    let mut buf = [0u16; 16];
    // Returns the ISO 3166-1 name (e.g. "US"); 0 on failure.
    let len = unsafe { GetUserDefaultGeoName(buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 1 {
        return None;
    }
    let name = String::from_utf16_lossy(&buf[..(len - 1) as usize]);
    let name = name.trim();
    if name.len() == 2 && name.chars().all(|c| c.is_ascii_alphabetic()) {
        Some(name.to_ascii_lowercase())
    } else {
        None
    }
}

#[cfg(not(target_os = "windows"))]
fn country_code() -> Option<String> {
    None
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            b => {
                out.push('%');
                out.push(hex_nibble(b >> 4));
                out.push(hex_nibble(b & 0xF));
            }
        }
    }
    out
}

fn hex_nibble(n: u8) -> char {
    if n < 10 {
        (b'0' + n) as char
    } else {
        (b'a' + n - 10) as char
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_normal_response() {
        let body = r#"[{"lat":"51.5074","lon":"-0.1278","display_name":"London, England, UK"}]"#;
        let places = parse_places(body).expect("valid JSON");
        let (lat, lon, name) = first_valid(&places).expect("one valid place");
        assert!((lat - 51.5074).abs() < 1e-6);
        assert!((lon - -0.1278).abs() < 1e-6);
        assert_eq!(name, "London, England, UK");
    }

    #[test]
    fn empty_array_is_no_results() {
        let places = parse_places("[]").expect("valid empty JSON");
        assert_eq!(first_valid(&places), Err(GeocodeError::NoResults));
    }

    #[test]
    fn non_json_is_bad_response() {
        assert_eq!(
            parse_places("not json at all").unwrap_err(),
            GeocodeError::BadResponse
        );
        assert_eq!(parse_places("").unwrap_err(), GeocodeError::BadResponse);
        // An HTML error page (Nominatim sometimes returns one) is not our array.
        assert_eq!(
            parse_places("<html><body>Error</body></html>").unwrap_err(),
            GeocodeError::BadResponse
        );
    }

    #[test]
    fn missing_coordinate_fields_is_bad_response() {
        // lat/lon are required by the model, so a place without them fails parsing.
        let body = r#"[{"display_name":"Nowhere"}]"#;
        assert_eq!(parse_places(body).unwrap_err(), GeocodeError::BadResponse);
    }

    #[test]
    fn unparseable_coordinates_are_invalid() {
        let body = r#"[{"lat":"north","lon":"west","display_name":"Nowhere"}]"#;
        let places = parse_places(body).expect("parses structurally");
        assert_eq!(first_valid(&places), Err(GeocodeError::InvalidCoordinates));
    }

    #[test]
    fn out_of_range_coordinates_are_invalid() {
        let body = r#"[{"lat":"999.0","lon":"0.0","display_name":"Impossible"}]"#;
        let places = parse_places(body).expect("parses");
        assert_eq!(first_valid(&places), Err(GeocodeError::InvalidCoordinates));
    }

    #[test]
    fn skips_invalid_and_takes_first_valid() {
        let body = r#"[
            {"lat":"999.0","lon":"0.0","display_name":"Bad"},
            {"lat":"40.7128","lon":"-74.0060","display_name":"New York"}
        ]"#;
        let places = parse_places(body).expect("parses");
        let (lat, _, name) = first_valid(&places).expect("second one is valid");
        assert!((lat - 40.7128).abs() < 1e-6);
        assert_eq!(name, "New York");
    }

    #[test]
    fn missing_display_name_falls_back_to_coords() {
        let body = r#"[{"lat":"1.0","lon":"2.0"}]"#;
        let places = parse_places(body).expect("parses");
        let (_, _, name) = first_valid(&places).expect("valid");
        assert_eq!(name, "1.0000, 2.0000");
    }

    #[test]
    fn empty_query_is_rejected() {
        assert_eq!(validate_query("   "), Err(GeocodeError::InvalidQuery));
        assert_eq!(validate_query(""), Err(GeocodeError::InvalidQuery));
    }

    #[test]
    fn overlong_query_is_rejected() {
        let long = "a".repeat(MAX_QUERY_LEN + 1);
        assert_eq!(validate_query(&long), Err(GeocodeError::InvalidQuery));
        // Exactly at the limit is allowed, and trimming is applied.
        let ok = "b".repeat(MAX_QUERY_LEN);
        assert_eq!(
            validate_query(&format!("  {ok}  ")).unwrap().len(),
            MAX_QUERY_LEN
        );
    }

    #[test]
    fn valid_coords_ranges() {
        assert!(valid_coords(0.0, 0.0));
        assert!(valid_coords(90.0, 180.0));
        assert!(valid_coords(-90.0, -180.0));
        assert!(!valid_coords(90.1, 0.0));
        assert!(!valid_coords(0.0, 180.1));
        assert!(!valid_coords(f64::NAN, 0.0));
        assert!(!valid_coords(0.0, f64::INFINITY));
    }
}
