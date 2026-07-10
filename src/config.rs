//! The user's settings.

use crate::hotkeys::{Action, Bindings, KeyCombo, MouseButton, Trigger};
use crate::schedule::Curve;
use serde::{Deserialize, Serialize};

/// Where the user is, resolved to coordinates plus a human-readable label.
#[derive(Clone, Debug)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    /// Display name returned by geocoding (e.g. "London, England, UK").
    /// None when the location was entered as raw coordinates.
    pub city_name: Option<String>,
}

/// The full set of user settings.
#[derive(Clone, Debug)]
pub struct Config {
    pub location: Option<Location>,
    pub warmth: Curve,
    pub brightness: Curve,
    pub const_warmth: f32,
    pub const_bright: f32,
    pub bindings: Bindings,
    /// Whether the first-run tutorial has been completed. False on a fresh install
    /// so the tutorial plays once; set true once the user finishes it.
    pub tutorial_seen: bool,
    /// Whether Cindershift is actively driving the screen. False on a fresh install
    /// (and after "Restore original screen"), so the screen is left completely
    /// untouched until the user turns the effect on by adjusting it and saving.
    pub engaged: bool,
}

/// The built-in day cycle: warm and dim overnight, bright and neutral at midday.
/// Used when the user is in Day cycle mode. Kept separate from `Config::default`
/// so a fresh install can default to a neutral Constant that changes nothing.
pub fn default_day_curves() -> (Curve, Curve) {
    (
        Curve::new(vec![
            (1.0, 1900.0),
            (6.0, 6500.0),
            (12.0, 6500.0),
            (19.0, 4000.0),
            (22.0, 2700.0),
        ]),
        Curve::new(vec![(0.0, 0.30), (8.0, 1.00), (20.0, 0.80), (22.0, 0.50)]),
    )
}

/// The local sunset hour (0.0–24.0) for a location on a date, if it has one.
/// Used to tell the user when Day cycle will start warming and dimming.
pub fn sunset_hour(
    location: Option<(f64, f64)>,
    year: i32,
    month: u32,
    day: u32,
    utc_offset_hours: f64,
) -> Option<f32> {
    let (lat, lon) = location?;
    let jd = crate::sun::to_julian_day(year, month, day);
    let set = crate::sun::sun_times(lat, lon, jd).sunset_utc?;
    Some((set + utc_offset_hours).rem_euclid(24.0) as f32)
}

/// The warmth and brightness curves the Day cycle should follow. When a location
/// is given they are anchored to that place's real sunrise and sunset for the
/// date; otherwise the fixed-clock default is used. Both the settings preview and
/// the running app call this, so what you see equals what gets applied.
pub fn day_curves_for(
    location: Option<(f64, f64)>,
    year: i32,
    month: u32,
    day: u32,
    utc_offset_hours: f64,
) -> (Curve, Curve) {
    if let Some((lat, lon)) = location {
        let jd = crate::sun::to_julian_day(year, month, day);
        let times = crate::sun::sun_times(lat, lon, jd);
        if let (Some(rise), Some(set)) = (times.sunrise_utc, times.sunset_utc) {
            let rise_h = (rise + utc_offset_hours).rem_euclid(24.0) as f32;
            let set_h = (set + utc_offset_hours).rem_euclid(24.0) as f32;
            return crate::schedule::location_curves(rise_h, set_h);
        }
    }
    default_day_curves()
}

// ── On-disk format ────────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize)]
struct ConfigFile {
    warmth: Vec<[f32; 2]>,
    brightness: Vec<[f32; 2]>,
    #[serde(default)]
    const_warmth: Option<f32>,
    #[serde(default)]
    const_bright: Option<f32>,
    #[serde(default)]
    bindings: Option<Vec<BindingRow>>,
    #[serde(default)]
    lat: Option<f64>,
    #[serde(default)]
    lon: Option<f64>,
    #[serde(default)]
    city: Option<String>,
    #[serde(default)]
    tutorial_seen: bool,
    #[serde(default)]
    engaged: bool,
    // Legacy field — ignored on load, never written.
    #[serde(default, skip_serializing)]
    animations: Option<bool>,
}

#[derive(Serialize, Deserialize)]
struct BindingRow {
    action: String,
    #[serde(default)]
    ctrl: bool,
    #[serde(default)]
    alt: bool,
    #[serde(default)]
    shift: bool,
    #[serde(default)]
    vk: u32,
    #[serde(default)]
    mouse: Option<String>,
}

// ── Config impl ───────────────────────────────────────────────────────────────

impl Config {
    pub fn load() -> Self {
        Self::try_load().unwrap_or_default()
    }

    fn try_load() -> Option<Self> {
        let text = std::fs::read_to_string(config_path()?).ok()?;
        Self::from_toml_str(&text)
    }

    fn from_toml_str(text: &str) -> Option<Self> {
        let file: ConfigFile = toml::from_str(text).ok()?;
        if file.warmth.is_empty() || file.brightness.is_empty() {
            return None;
        }
        let bindings = parse_bindings(file.bindings);
        let const_warmth = file.const_warmth.unwrap_or_else(|| {
            if file.warmth.len() == 1 {
                file.warmth[0][1]
            } else {
                6500.0
            }
        });
        let const_bright = file.const_bright.unwrap_or_else(|| {
            if file.brightness.len() == 1 {
                file.brightness[0][1]
            } else {
                0.8
            }
        });
        let location = match (file.lat, file.lon) {
            (Some(lat), Some(lon)) => Some(Location {
                latitude: lat,
                longitude: lon,
                city_name: file.city,
            }),
            _ => None,
        };
        Some(Config {
            location,
            warmth: Curve::new(file.warmth.iter().map(|p| (p[0], p[1])).collect()),
            brightness: Curve::new(file.brightness.iter().map(|p| (p[0], p[1])).collect()),
            const_warmth,
            const_bright,
            bindings,
            tutorial_seen: file.tutorial_seen,
            engaged: file.engaged,
        })
    }

    pub fn save(&self) -> bool {
        let Some(path) = config_path() else {
            return false;
        };
        let Some(text) = self.to_toml_str() else {
            return false;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(path, text).is_ok()
    }

    fn to_toml_str(&self) -> Option<String> {
        let file = ConfigFile {
            warmth: self
                .warmth
                .points()
                .iter()
                .map(|p| [p.hour, p.value])
                .collect(),
            brightness: self
                .brightness
                .points()
                .iter()
                .map(|p| [p.hour, p.value])
                .collect(),
            const_warmth: Some(self.const_warmth),
            const_bright: Some(self.const_bright),
            bindings: Some(
                self.bindings
                    .entries()
                    .iter()
                    .map(|(a, t)| match t {
                        Trigger::Key(c) => BindingRow {
                            action: a.id().to_string(),
                            ctrl: c.ctrl,
                            alt: c.alt,
                            shift: c.shift,
                            vk: c.vk,
                            mouse: None,
                        },
                        Trigger::Mouse(b) => BindingRow {
                            action: a.id().to_string(),
                            ctrl: false,
                            alt: false,
                            shift: false,
                            vk: 0,
                            mouse: Some(b.id().to_string()),
                        },
                    })
                    .collect(),
            ),
            lat: self.location.as_ref().map(|l| l.latitude),
            lon: self.location.as_ref().map(|l| l.longitude),
            city: self.location.as_ref().and_then(|l| l.city_name.clone()),
            tutorial_seen: self.tutorial_seen,
            engaged: self.engaged,
            animations: None,
        };
        toml::to_string_pretty(&file).ok()
    }
}

fn parse_bindings(rows: Option<Vec<BindingRow>>) -> Bindings {
    let Some(rows) = rows else {
        return Bindings::default();
    };
    let mut b = Bindings::empty();
    for r in rows {
        let Some(action) = Action::from_id(&r.action) else {
            continue;
        };
        let trigger = if let Some(ref ms) = r.mouse {
            let Some(btn) = MouseButton::from_id(ms) else {
                continue;
            };
            Trigger::Mouse(btn)
        } else if r.vk != 0 {
            Trigger::Key(KeyCombo {
                ctrl: r.ctrl,
                alt: r.alt,
                shift: r.shift,
                vk: r.vk,
            })
        } else {
            continue;
        };
        b.set(action, trigger);
    }
    b
}

/// Platform-appropriate config directory.
pub fn config_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let appdata = std::env::var("APPDATA").ok()?;
        Some(
            std::path::Path::new(&appdata)
                .join("Cindershift")
                .join("config.toml"),
        )
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").ok()?;
        Some(
            std::path::Path::new(&home)
                .join("Library")
                .join("Application Support")
                .join("Cindershift")
                .join("config.toml"),
        )
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        // XDG_CONFIG_HOME or ~/.config
        let base = std::env::var("XDG_CONFIG_HOME")
            .ok()
            .map(std::path::PathBuf::from)
            .or_else(|| {
                let home = std::env::var("HOME").ok()?;
                Some(std::path::Path::new(&home).join(".config"))
            })?;
        Some(base.join("Cindershift").join("config.toml"))
    }
}

impl Default for Config {
    fn default() -> Self {
        // A fresh install defaults to Constant at neutral daylight (6500K, full
        // brightness). Applying this changes nothing on screen, so even once the
        // user engages it, the screen only shifts when they move something. The
        // day cycle curve lives in `default_day_curves` and is used when chosen.
        Config {
            location: None,
            warmth: Curve::new(vec![(0.0, 6500.0)]),
            brightness: Curve::new(vec![(0.0, 1.0)]),
            const_warmth: 6500.0,
            const_bright: 1.0,
            bindings: Bindings::default(),
            tutorial_seen: false,
            engaged: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_survives_toml_round_trip() {
        let original = Config::default();
        let text = original.to_toml_str().expect("default config serializes");
        let loaded = Config::from_toml_str(&text).expect("parses back");
        let orig_pts = original.warmth.points();
        let load_pts = loaded.warmth.points();
        assert_eq!(orig_pts.len(), load_pts.len());
        for (a, b) in orig_pts.iter().zip(load_pts.iter()) {
            assert!((a.hour - b.hour).abs() < 0.001);
            assert!((a.value - b.value).abs() < 0.001);
        }
        assert!((original.const_warmth - loaded.const_warmth).abs() < 0.001);
        assert!((original.const_bright - loaded.const_bright).abs() < 0.001);
    }

    #[test]
    fn bindings_survive_toml_round_trip() {
        let original = Config::default();
        let text = original.to_toml_str().expect("serializes");
        let loaded = Config::from_toml_str(&text).expect("parses");
        for (action, trigger) in original.bindings.entries() {
            let t = loaded
                .bindings
                .get(*action)
                .expect("binding survives round trip");
            assert_eq!(*trigger, t);
        }
    }

    #[test]
    fn empty_warmth_curve_returns_none() {
        let text = "warmth = []\nbrightness = [[0.0, 1.0]]\n";
        assert!(Config::from_toml_str(text).is_none());
    }

    #[test]
    fn const_values_seed_from_single_point_curve() {
        let text = "warmth = [[12.0, 3000.0]]\nbrightness = [[12.0, 0.5]]\n";
        let config = Config::from_toml_str(text).expect("valid");
        assert!((config.const_warmth - 3000.0).abs() < 0.001);
        assert!((config.const_bright - 0.5).abs() < 0.001);
    }
}
