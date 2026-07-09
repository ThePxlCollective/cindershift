//! The on demand red light modes.
//!
//! These are not a colored layer drawn over the screen. They change the actual
//! signal sent to the display so the green and blue subpixels stop emitting,
//! which is what makes the light easy on your eyes late at night. The user turns
//! these on with a hotkey when they need them, separate from the daily curve.

/// Which red mode is currently active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedMode {
    /// Normal screen, no red mode.
    Off,
    /// Everything is redrawn as shades of red, so all content stays readable.
    /// This is the truest red light experience and the default when toggled on.
    Monochrome,
    /// Green and blue are dropped entirely. The simplest and most solid version,
    /// though content that was pure blue or green will go dark.
    Pure,
    /// Like Monochrome, but the fold lands on a warm amber rather than a hard
    /// saturated red. The gentlest, easiest-on-the-eyes option, and the closest
    /// to a warm candle glow while keeping everything readable.
    Amber,
}

impl RedMode {
    /// The order the toggle hotkey walks through: off, then the truest red, then
    /// the simple one, then the warm amber, then back to off.
    pub fn next(self) -> RedMode {
        match self {
            RedMode::Off => RedMode::Monochrome,
            RedMode::Monochrome => RedMode::Pure,
            RedMode::Pure => RedMode::Amber,
            RedMode::Amber => RedMode::Off,
        }
    }

    /// A small stable number for each mode, so the settings buttons and the
    /// running app can name a mode when they talk across threads.
    pub fn index(self) -> usize {
        match self {
            RedMode::Off => 0,
            RedMode::Monochrome => 1,
            RedMode::Pure => 2,
            RedMode::Amber => 3,
        }
    }

    /// The mode for an index from `index`, defaulting to off for anything else.
    pub fn from_index(index: usize) -> RedMode {
        match index {
            1 => RedMode::Monochrome,
            2 => RedMode::Pure,
            3 => RedMode::Amber,
            _ => RedMode::Off,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_through_all_modes_back_to_off() {
        assert_eq!(RedMode::Off.next(), RedMode::Monochrome);
        assert_eq!(RedMode::Monochrome.next(), RedMode::Pure);
        assert_eq!(RedMode::Pure.next(), RedMode::Amber);
        assert_eq!(RedMode::Amber.next(), RedMode::Off);
    }

    #[test]
    fn index_and_from_index_round_trip() {
        for mode in [
            RedMode::Off,
            RedMode::Monochrome,
            RedMode::Pure,
            RedMode::Amber,
        ] {
            assert_eq!(RedMode::from_index(mode.index()), mode);
        }
    }

    #[test]
    fn from_index_out_of_range_gives_off() {
        assert_eq!(RedMode::from_index(99), RedMode::Off);
    }
}
