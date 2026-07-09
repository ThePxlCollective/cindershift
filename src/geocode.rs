//! City name → latitude/longitude via Nominatim (OpenStreetMap).
//!
//! One simple blocking call; intended to be invoked from a background thread
//! in the settings UI so the window stays responsive.

/// Resolve a city name to (latitude, longitude, display_name).
/// Returns None on network failure, bad response, or no results.
pub fn lookup(city: &str) -> Option<(f64, f64, String)> {
    let url = format!(
        "https://nominatim.openstreetmap.org/search?q={}&format=json&limit=1",
        url_encode(city)
    );
    let resp = ureq::get(&url)
        .set(
            "User-Agent",
            "Cindershift/0.1 (https://github.com/ThePxlCollective/cindershift)",
        )
        .timeout(std::time::Duration::from_secs(8))
        .call()
        .ok()?;
    let body = resp.into_string().ok()?;
    parse_first(&body)
}

fn parse_first(json: &str) -> Option<(f64, f64, String)> {
    // Minimal JSON parse — find the first object in the array and extract
    // "lat", "lon", "display_name" without pulling in a JSON crate.
    let arr_start = json.find('[')? + 1;
    let obj_start = json[arr_start..].find('{')? + arr_start;
    let obj_end = json[obj_start..].find('}')? + obj_start + 1;
    let obj = &json[obj_start..obj_end];
    let lat = extract_str(obj, "\"lat\"")?;
    let lon = extract_str(obj, "\"lon\"")?;
    let name = extract_str(obj, "\"display_name\"")?;
    Some((lat.parse().ok()?, lon.parse().ok()?, name))
}

/// Pull the string value after `key:` from a flat JSON object fragment.
fn extract_str(obj: &str, key: &str) -> Option<String> {
    let key_pos = obj.find(key)? + key.len();
    let rest = &obj[key_pos..];
    let colon = rest.find(':')? + 1;
    let after_colon = rest[colon..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let inner = &after_colon[1..];
    let mut result = String::new();
    let mut chars = inner.chars();
    loop {
        match chars.next()? {
            '"' => break,
            '\\' => match chars.next()? {
                '"' => result.push('"'),
                'n' => result.push('\n'),
                '\\' => result.push('\\'),
                c => result.push(c),
            },
            c => result.push(c),
        }
    }
    Some(result)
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
