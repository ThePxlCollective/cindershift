//! The macOS color pipeline.
//!
//! On macOS the warmth and brightness shifts go through CoreGraphics gamma
//! tables. The monochrome red mode uses a full screen color transform. That
//! wiring lands in the next pass. For now this driver holds the shape and simply
//! remembers what it was asked to do, so the rest of the app can run end to end.

use super::Display;
use crate::redmode::RedMode;
use crate::schedule::ScreenTarget;

pub struct MacDisplay {
    red_mode: RedMode,
}

impl MacDisplay {
    pub fn new() -> Self {
        MacDisplay {
            red_mode: RedMode::Off,
        }
    }
}

impl Display for MacDisplay {
    fn apply(&mut self, _target: ScreenTarget) {
        // TODO: push the warmth and brightness onto the CoreGraphics gamma table.
    }

    fn set_red_mode(&mut self, mode: RedMode) {
        self.red_mode = mode;
        // TODO: monochrome uses a full screen color transform, pure zeroes the
        // green and blue channels in the gamma table.
    }

    fn nudge_red_level(&mut self, _delta: f32) {
        // TODO: adjust and reapply once the macOS red modes are wired up.
    }
}
