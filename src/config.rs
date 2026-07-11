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
    // Legacy field — ignored on load, never written. Kept so a config written by
    // an older version still deserializes instead of failing the whole load.
    #[allow(dead_code)]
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

// ── Validation bounds ─────────────────────────────────────────────────────────

/// The Kelvin range Cindershift accepts, matching the runtime's warmth clamp.
const KELVIN_MIN: f32 = 1000.0;
const KELVIN_MAX: f32 = 10000.0;

fn valid_hour(h: f32) -> bool {
    h.is_finite() && (0.0..=24.0).contains(&h)
}
fn valid_kelvin(k: f32) -> bool {
    k.is_finite() && (KELVIN_MIN..=KELVIN_MAX).contains(&k)
}
fn valid_bright(b: f32) -> bool {
    b.is_finite() && (0.0..=1.0).contains(&b)
}

/// Why a config file could not be turned into a valid `Config`. Kept specific so
/// a malformed file can be reported (and preserved) rather than silently ignored.
#[derive(Debug, PartialEq, Eq)]
pub enum ConfigError {
    /// The text was not valid TOML in the shape we expect.
    Parse,
    /// The TOML parsed but a value was out of range or not finite.
    Invalid(&'static str),
}

// ── Config impl ───────────────────────────────────────────────────────────────

impl Config {
    /// Load the saved config, or a safe default when there is none. A file that
    /// exists but is corrupt or out of range is never silently discarded: it is
    /// copied aside for diagnosis and reported, and the default is used so the app
    /// still starts. See [`Config::preserve_broken`].
    pub fn load() -> Self {
        let Some(path) = config_path() else {
            return Self::default();
        };
        match std::fs::read_to_string(&path) {
            // No file yet — first run.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                eprintln!("Cindershift: could not read config ({e}); using defaults.");
                Self::default()
            }
            Ok(text) => match Self::from_toml_str(&text) {
                Ok(config) => config,
                Err(err) => {
                    Self::preserve_broken(&path, &err);
                    Self::default()
                }
            },
        }
    }

    /// Parse and validate a config from TOML text. Rejects non-finite numbers and
    /// out-of-range hours, brightness, Kelvin, and coordinates rather than letting
    /// them reach a `Curve` or the runtime's location state.
    fn from_toml_str(text: &str) -> Result<Self, ConfigError> {
        let file: ConfigFile = toml::from_str(text).map_err(|_| ConfigError::Parse)?;
        if file.warmth.is_empty() || file.brightness.is_empty() {
            return Err(ConfigError::Invalid(
                "a warmth or brightness curve is empty",
            ));
        }
        for p in &file.warmth {
            if !valid_hour(p[0]) || !valid_kelvin(p[1]) {
                return Err(ConfigError::Invalid("a warmth point is out of range"));
            }
        }
        for p in &file.brightness {
            if !valid_hour(p[0]) || !valid_bright(p[1]) {
                return Err(ConfigError::Invalid("a brightness point is out of range"));
            }
        }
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
        if !valid_kelvin(const_warmth) {
            return Err(ConfigError::Invalid("const_warmth is out of range"));
        }
        if !valid_bright(const_bright) {
            return Err(ConfigError::Invalid("const_bright is out of range"));
        }
        let location = match (file.lat, file.lon) {
            (Some(lat), Some(lon)) => {
                if !crate::geocode::valid_coords(lat, lon) {
                    return Err(ConfigError::Invalid(
                        "location coordinates are out of range",
                    ));
                }
                Some(Location {
                    latitude: lat,
                    longitude: lon,
                    city_name: file.city,
                })
            }
            _ => None,
        };
        Ok(Config {
            location,
            warmth: Curve::new(file.warmth.iter().map(|p| (p[0], p[1])).collect()),
            brightness: Curve::new(file.brightness.iter().map(|p| (p[0], p[1])).collect()),
            const_warmth,
            const_bright,
            bindings: parse_bindings(file.bindings),
            tutorial_seen: file.tutorial_seen,
            engaged: file.engaged,
        })
    }

    /// Copy a corrupt config aside so it is retained for diagnosis instead of
    /// being overwritten by the next save, and report what was wrong.
    fn preserve_broken(path: &std::path::Path, err: &ConfigError) {
        let backup = path.with_extension("invalid.toml");
        match std::fs::copy(path, &backup) {
            Ok(_) => eprintln!(
                "Cindershift: config is invalid ({err:?}); kept a copy at {} and using defaults.",
                backup.display()
            ),
            Err(e) => eprintln!(
                "Cindershift: config is invalid ({err:?}) and could not be backed up ({e}); using defaults."
            ),
        }
    }

    /// Save the config atomically: write to a temporary file in the same directory
    /// and replace the target in one step, so a crash mid-write can never leave a
    /// half-written config. Returns whether the save succeeded; failures are logged.
    pub fn save(&self) -> bool {
        match self.save_result() {
            Ok(()) => true,
            Err(e) => {
                eprintln!("Cindershift: could not save config: {e}");
                false
            }
        }
    }

    fn save_result(&self) -> std::io::Result<()> {
        let path =
            config_path().ok_or_else(|| std::io::Error::other("no config directory available"))?;
        let text = self
            .to_toml_str()
            .ok_or_else(|| std::io::Error::other("config could not be serialized"))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Write to a sibling temp file first. Using the same directory guarantees
        // the final replace is a rename within one volume (never a cross-device
        // copy), which is what makes it atomic.
        let tmp = path.with_extension("toml.tmp");
        if let Err(e) = std::fs::write(&tmp, text) {
            let _ = std::fs::remove_file(&tmp); // don't leave a partial temp behind
            return Err(e);
        }
        if let Err(e) = replace_atomic(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(())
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

/// Atomically replace `to` with `from` (both in the same directory). On Windows
/// `std::fs::rename` fails when the destination exists, so use `MoveFileExW` with
/// `MOVEFILE_REPLACE_EXISTING`, which replaces in a single step. On other
/// platforms a same-directory `rename` is already atomic.
#[cfg(target_os = "windows")]
fn replace_atomic(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

    let wide = |p: &std::path::Path| {
        p.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let (f, t) = (wide(from), wide(to));
    // SAFETY: both pointers are to null-terminated wide strings kept alive for the
    // call; MoveFileExW reads them and returns nonzero on success.
    let ok = unsafe {
        MoveFileExW(
            f.as_ptr(),
            t.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(target_os = "windows"))]
fn replace_atomic(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::rename(from, to)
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
    fn empty_warmth_curve_is_invalid() {
        let text = "warmth = []\nbrightness = [[0.0, 1.0]]\n";
        assert!(matches!(
            Config::from_toml_str(text),
            Err(ConfigError::Invalid(_))
        ));
    }

    #[test]
    fn const_values_seed_from_single_point_curve() {
        let text = "warmth = [[12.0, 3000.0]]\nbrightness = [[12.0, 0.5]]\n";
        let config = Config::from_toml_str(text).expect("valid");
        assert!((config.const_warmth - 3000.0).abs() < 0.001);
        assert!((config.const_bright - 0.5).abs() < 0.001);
    }

    #[test]
    fn garbage_text_is_a_parse_error() {
        assert!(matches!(
            Config::from_toml_str("this is not toml = = ="),
            Err(ConfigError::Parse)
        ));
    }

    #[test]
    fn nan_and_infinite_values_are_rejected() {
        let nan = "warmth = [[12.0, nan]]\nbrightness = [[12.0, 0.5]]\n";
        assert!(matches!(
            Config::from_toml_str(nan),
            Err(ConfigError::Invalid(_))
        ));
        let inf = "warmth = [[12.0, inf]]\nbrightness = [[12.0, 0.5]]\n";
        assert!(matches!(
            Config::from_toml_str(inf),
            Err(ConfigError::Invalid(_))
        ));
    }

    #[test]
    fn out_of_range_hours_are_rejected() {
        let text = "warmth = [[25.0, 3000.0]]\nbrightness = [[12.0, 0.5]]\n";
        assert!(matches!(
            Config::from_toml_str(text),
            Err(ConfigError::Invalid(_))
        ));
    }

    #[test]
    fn out_of_range_brightness_is_rejected() {
        let text = "warmth = [[12.0, 3000.0]]\nbrightness = [[12.0, 1.5]]\n";
        assert!(matches!(
            Config::from_toml_str(text),
            Err(ConfigError::Invalid(_))
        ));
    }

    #[test]
    fn out_of_range_kelvin_is_rejected() {
        let low = "warmth = [[12.0, 500.0]]\nbrightness = [[12.0, 0.5]]\n";
        assert!(matches!(
            Config::from_toml_str(low),
            Err(ConfigError::Invalid(_))
        ));
        let high = "warmth = [[12.0, 50000.0]]\nbrightness = [[12.0, 0.5]]\n";
        assert!(matches!(
            Config::from_toml_str(high),
            Err(ConfigError::Invalid(_))
        ));
    }

    #[test]
    fn out_of_range_coordinates_are_rejected() {
        let text =
            "warmth = [[12.0, 3000.0]]\nbrightness = [[12.0, 0.5]]\nlat = 200.0\nlon = 0.0\n";
        assert!(matches!(
            Config::from_toml_str(text),
            Err(ConfigError::Invalid(_))
        ));
    }

    #[test]
    fn valid_coordinates_are_kept() {
        let text =
            "warmth = [[12.0, 3000.0]]\nbrightness = [[12.0, 0.5]]\nlat = 51.5\nlon = -0.13\n";
        let config = Config::from_toml_str(text).expect("valid");
        let loc = config.location.expect("has a location");
        assert!((loc.latitude - 51.5).abs() < 0.001);
        assert!((loc.longitude - -0.13).abs() < 0.001);
    }

    #[test]
    fn day_cycle_and_constant_persist_distinctly() {
        // Day cycle: a multi-point warmth curve. Constant values are stored
        // separately and must survive the round trip alongside the curve.
        let (w, b) = default_day_curves();
        let day = Config {
            warmth: w,
            brightness: b,
            const_warmth: 2700.0,
            const_bright: 0.5,
            ..Config::default()
        };
        let loaded = Config::from_toml_str(&day.to_toml_str().unwrap()).unwrap();
        assert!(
            loaded.warmth.points().len() > 1,
            "day cycle stays multi-point"
        );
        assert!((loaded.const_warmth - 2700.0).abs() < 0.001);
        assert!((loaded.const_bright - 0.5).abs() < 0.001);

        // Constant: a single-point curve. It must not become a day cycle.
        let constant = Config {
            warmth: Curve::new(vec![(0.0, 4200.0)]),
            brightness: Curve::new(vec![(0.0, 0.6)]),
            ..Config::default()
        };
        let loaded = Config::from_toml_str(&constant.to_toml_str().unwrap()).unwrap();
        assert_eq!(
            loaded.warmth.points().len(),
            1,
            "constant stays single-point"
        );
        assert!((loaded.warmth.points()[0].value - 4200.0).abs() < 0.001);
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn save_then_load_round_trips_on_disk() {
        // Point the config at a unique temp path and exercise the real atomic
        // save + load path end to end, including replacing an existing file.
        let dir = std::env::temp_dir().join(format!("cindershift_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("config.toml");
        std::env::set_var("APPDATA", &dir);
        // Windows config_path() joins APPDATA/Cindershift/config.toml.
        let real_path = dir.join("Cindershift").join("config.toml");

        let mut config = Config {
            const_warmth: 3300.0,
            engaged: true,
            ..Config::default()
        };
        assert!(config.save(), "first save succeeds");
        assert!(real_path.exists(), "config file was written");

        // Save again to prove the atomic replace works when the target exists.
        config.const_warmth = 5100.0;
        assert!(config.save(), "second save replaces atomically");

        let loaded = Config::load();
        assert!((loaded.const_warmth - 5100.0).abs() < 0.001);
        assert!(loaded.engaged);

        let _ = std::fs::remove_dir_all(&dir);
        let _ = path; // silence unused on non-windows shapes
    }
}
