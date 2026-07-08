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
}

impl RedMode {
    /// The order the toggle hotkey walks through: off, then the truest mode, then
    /// the simple one, then back to off.
    pub fn next(self) -> RedMode {
        match self {
            RedMode::Off => RedMode::Monochrome,
            RedMode::Monochrome => RedMode::Pure,
            RedMode::Pure => RedMode::Off,
        }
    }
}
