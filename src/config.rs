//! The user's settings.
//!
//! Everything a person can control lives here: where they are, how warm and how
//! bright the screen should be through the day, and which keys do what. The
//! defaults below are meant to feel good the moment the app is installed, before
//! anyone opens the settings.

use crate::hotkeys::{Action, Bindings, KeyCombo, MouseButton, Trigger};
use crate::schedule::Curve;
use serde::{Deserialize, Serialize};

/// Where the user is. This is used later to line the daily curve up with the real
/// sunrise and sunset instead of fixed clock times.
#[derive(Clone, Debug)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
}

/// The full set of user settings.
#[derive(Clone, Debug)]
pub struct Config {
    /// None until the user sets a location. Until then the curves follow the
    /// clock rather than the sun.
    pub location: Option<Location>,
    /// Screen color temperature in Kelvin across the day. Lower is warmer.
    pub warmth: Curve,
    /// Screen brightness from 0.0 (dimmest) to 1.0 (full) across the day.
    pub brightness: Curve,
    /// The warmth (Kelvin) and brightness (0.0–1.0) to hold in Constant mode.
    /// Kept even while Day cycle is active so switching back to Constant restores
    /// exactly what was last set, rather than whatever the day curve happened to be.
    pub const_warmth: f32,
    pub const_bright: f32,
    /// Which key or mouse button triggers each action.
    pub bindings: Bindings,
    /// Whether transition animations play when the mode changes. Defaults to true.
    pub animations: bool,
}

/// The on-disk format. Kept separate from Config so the public type does not
/// need to derive serde traits (which would infect every nested type).
#[derive(Serialize, Deserialize)]
struct ConfigFile {
    /// Warmth curve as `[[hour, kelvin], ...]`.
    warmth: Vec<[f32; 2]>,
    /// Brightness curve as `[[hour, value], ...]` where value is 0.0–1.0.
    brightness: Vec<[f32; 2]>,
    /// Remembered Constant-mode values. Absent in an old config; then we seed them
    /// from the curve if it is a single point, or sensible neutrals otherwise.
    #[serde(default)]
    const_warmth: Option<f32>,
    #[serde(default)]
    const_bright: Option<f32>,
    /// Key bindings. Absent (an old config) means "use the defaults"; present but
    /// empty means the user really has nothing bound.
    #[serde(default)]
    bindings: Option<Vec<BindingRow>>,
    /// Optional location for sun-based scheduling. Both must be present to be used.
    #[serde(default)]
    lat: Option<f64>,
    #[serde(default)]
    lon: Option<f64>,
    /// Transition animations between modes. Absent in old configs means true.
    #[serde(default = "default_true")]
    animations: bool,
}

/// One binding on disk: which action, and what fires it.
///
/// Key bindings use `vk` (non-zero) with optional modifier booleans.
/// Mouse bindings use `mouse` (a short string id: "middle", "x1", "x2").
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

impl Config {
    /// Load from `%APPDATA%\Cindershift\config.toml`, falling back to defaults
    /// if the file is missing or cannot be parsed.
    pub fn load() -> Self {
        Self::try_load().unwrap_or_default()
    }

    fn try_load() -> Option<Self> {
        let path = config_path()?;
        let text = std::fs::read_to_string(path).ok()?;
        Self::from_toml_str(&text)
    }

    fn from_toml_str(text: &str) -> Option<Self> {
        let file: ConfigFile = toml::from_str(text).ok()?;
        if file.warmth.is_empty() || file.brightness.is_empty() {
            return None;
        }
        let bindings = match file.bindings {
            None => Bindings::default(),
            Some(rows) => {
                let mut b = Bindings::empty();
                for r in rows {
                    let Some(action) = Action::from_id(&r.action) else {
                        continue;
                    };
                    let trigger = if let Some(ref ms) = r.mouse {
                        // Mouse binding: look up the button id.
                        let Some(btn) = MouseButton::from_id(ms) else {
                            continue;
                        };
                        Trigger::Mouse(btn)
                    } else if r.vk != 0 {
                        // Key binding: vk=0 is reserved and means "not set".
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
        };
        // Seed the remembered Constant values from the file, or from the curve when
        // it is a single held point, or neutral defaults.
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
            animations: file.animations,
        })
    }

    /// Save to `%APPDATA%\Cindershift\config.toml`. Returns whether it worked.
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
            animations: self.animations,
        };
        toml::to_string_pretty(&file).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_survives_toml_round_trip() {
        let original = Config::default();
        let text = original
            .to_toml_str()
            .expect("default config serializes cleanly");
        let loaded = Config::from_toml_str(&text).expect("serialized config parses back");
        let orig_pts = original.warmth.points();
        let load_pts = loaded.warmth.points();
        assert_eq!(orig_pts.len(), load_pts.len());
        for (a, b) in orig_pts.iter().zip(load_pts.iter()) {
            assert!((a.hour - b.hour).abs() < 0.001);
            assert!((a.value - b.value).abs() < 0.001);
        }
        assert!((original.const_warmth - loaded.const_warmth).abs() < 0.001);
        assert!((original.const_bright - loaded.const_bright).abs() < 0.001);
        assert_eq!(
            original.bindings.entries().len(),
            loaded.bindings.entries().len()
        );
    }

    #[test]
    fn bindings_survive_toml_round_trip() {
        let original = Config::default();
        let text = original.to_toml_str().expect("serializes");
        let loaded = Config::from_toml_str(&text).expect("parses");
        for (action, trigger) in original.bindings.entries() {
            let loaded_trigger = loaded
                .bindings
                .get(*action)
                .expect("every default binding should survive the round trip");
            assert_eq!(*trigger, loaded_trigger);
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
        let config = Config::from_toml_str(text).expect("single-point curve is valid");
        assert!((config.const_warmth - 3000.0).abs() < 0.001);
        assert!((config.const_bright - 0.5).abs() < 0.001);
    }
}

fn default_true() -> bool {
    true
}

fn config_path() -> Option<std::path::PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    Some(
        std::path::Path::new(&appdata)
            .join("Cindershift")
            .join("config.toml"),
    )
}

impl Default for Config {
    fn default() -> Self {
        Config {
            location: None,
            warmth: Curve::new(vec![
                (1.0, 1900.0),  // deep night, very warm
                (6.0, 6500.0),  // morning, back to neutral daylight
                (12.0, 6500.0), // midday, neutral
                (19.0, 4000.0), // evening, easing off the blue
                (22.0, 2700.0), // night, warm
            ]),
            brightness: Curve::new(vec![
                (0.0, 0.30),  // late night, dim
                (8.0, 1.00),  // daytime, full
                (20.0, 0.80), // evening, easing down
                (22.0, 0.50), // night, low
            ]),
            const_warmth: 6500.0,
            const_bright: 0.8,
            bindings: Bindings::default(),
            animations: true,
        }
    }
}
