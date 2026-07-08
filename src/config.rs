//! The user's settings.
//!
//! Everything a person can control lives here: where they are, how warm and how
//! bright the screen should be through the day, and which keys do what. The
//! defaults below are meant to feel good the moment the app is installed, before
//! anyone opens the settings.

use crate::hotkeys::Bindings;
use crate::schedule::Curve;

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
    /// Which key or mouse button triggers each action.
    pub bindings: Bindings,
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
            bindings: Bindings::default(),
        }
    }
}
