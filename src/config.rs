//! The user's settings.
//!
//! Everything a person can control lives here: where they are, how warm and how
//! bright the screen should be through the day, and which keys do what. The
//! defaults below are meant to feel good the moment the app is installed, before
//! anyone opens the settings.

use crate::hotkeys::Bindings;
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
    /// How bright the red cursor is in red mode, from 0.0 to 1.0.
    pub cursor_level: f32,
    /// Which key or mouse button triggers each action.
    pub bindings: Bindings,
}

/// The on-disk format. Kept separate from Config so the public type does not
/// need to derive serde traits (which would infect every nested type).
#[derive(Serialize, Deserialize)]
struct ConfigFile {
    /// Warmth curve as `[[hour, kelvin], ...]`.
    warmth: Vec<[f32; 2]>,
    /// Brightness curve as `[[hour, value], ...]` where value is 0.0–1.0.
    brightness: Vec<[f32; 2]>,
    /// Cursor brightness in red mode, 0.0–1.0. Absent in old files → default.
    #[serde(default = "default_cursor_level")]
    cursor_level: f32,
}

fn default_cursor_level() -> f32 { 0.7 }

impl Config {
    /// Load from `%APPDATA%\Cindershift\config.toml`, falling back to defaults
    /// if the file is missing or cannot be parsed.
    pub fn load() -> Self {
        Self::try_load().unwrap_or_default()
    }

    fn try_load() -> Option<Self> {
        let path = config_path()?;
        let text = std::fs::read_to_string(path).ok()?;
        let file: ConfigFile = toml::from_str(&text).ok()?;
        if file.warmth.is_empty() || file.brightness.is_empty() {
            return None;
        }
        Some(Config {
            location: None,
            warmth: Curve::new(file.warmth.iter().map(|p| (p[0], p[1])).collect()),
            brightness: Curve::new(file.brightness.iter().map(|p| (p[0], p[1])).collect()),
            cursor_level: file.cursor_level.clamp(0.05, 1.0),
            bindings: Bindings::default(),
        })
    }

    /// Save to `%APPDATA%\Cindershift\config.toml`. Returns whether it worked.
    pub fn save(&self) -> bool {
        let Some(path) = config_path() else {
            return false;
        };
        let file = ConfigFile {
            warmth: self.warmth.points().iter().map(|p| [p.hour, p.value]).collect(),
            brightness: self.brightness.points().iter().map(|p| [p.hour, p.value]).collect(),
            cursor_level: self.cursor_level,
        };
        let text = match toml::to_string_pretty(&file) {
            Ok(t) => t,
            Err(_) => return false,
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(path, text).is_ok()
    }
}

fn config_path() -> Option<std::path::PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    Some(std::path::Path::new(&appdata).join("Cindershift").join("config.toml"))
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
            cursor_level: 0.7,
            bindings: Bindings::default(),
        }
    }
}
