//! The Linux color pipeline.
//!
//! On X11 the warmth and brightness shifts go through XRandR gamma, close to how
//! Redshift works. On Wayland the compositor owns gamma, so we use its gamma
//! control protocol where it is available. That wiring lands in the next pass.
//! For now this driver holds the shape and simply remembers what it was asked to
//! do, so the rest of the app can run end to end.

use super::Display;
use crate::redmode::RedMode;
use crate::schedule::ScreenTarget;

pub struct LinuxDisplay {
    red_mode: RedMode,
}

impl LinuxDisplay {
    pub fn new() -> Self {
        LinuxDisplay {
            red_mode: RedMode::Off,
        }
    }
}

impl Display for LinuxDisplay {
    fn apply(&mut self, _target: ScreenTarget) {
        // TODO: push the warmth and brightness onto XRandR gamma, or the Wayland
        // gamma control protocol.
    }

    fn set_red_mode(&mut self, mode: RedMode) {
        self.red_mode = mode;
        // TODO: monochrome uses a full screen color transform, pure zeroes the
        // green and blue channels in the gamma ramp.
    }

    fn nudge_red_level(&mut self, _delta: f32) {
        // TODO: adjust and reapply once the Linux red modes are wired up.
    }
}
