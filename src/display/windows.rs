//! The Windows color pipeline.
//!
//! On Windows the warmth and brightness shifts go through the graphics adapter's
//! gamma ramp. The monochrome red mode uses a full screen color transform. That
//! wiring lands in the next pass. For now this driver holds the shape and simply
//! remembers what it was asked to do, so the rest of the app can run end to end.

use super::Display;
use crate::redmode::RedMode;
use crate::schedule::ScreenTarget;

pub struct WindowsDisplay {
    red_mode: RedMode,
}

impl WindowsDisplay {
    pub fn new() -> Self {
        WindowsDisplay {
            red_mode: RedMode::Off,
        }
    }
}

impl Display for WindowsDisplay {
    fn apply(&mut self, _target: ScreenTarget) {
        // TODO: push the warmth and brightness onto the adapter's gamma ramp.
    }

    fn set_red_mode(&mut self, mode: RedMode) {
        self.red_mode = mode;
        // TODO: monochrome uses a full screen color matrix, pure zeroes the green
        // and blue channels in the gamma ramp.
    }
}
