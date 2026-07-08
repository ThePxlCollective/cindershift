//! Talking to the actual display.
//!
//! This is the one part of Cindershift that has to speak each operating system's
//! own language, so the platform specific code is split into its own file per OS.
//! The rest of the app only ever sees the `Display` trait below and never has to
//! care which platform it is running on.

use crate::redmode::RedMode;
use crate::schedule::ScreenTarget;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
mod cursor;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "linux")]
mod linux;

/// Anything that can change what the screen actually emits.
pub trait Display {
    /// Apply the current warmth and brightness for the time of day.
    fn apply(&mut self, target: ScreenTarget);
    /// Switch the on demand red light mode.
    fn set_red_mode(&mut self, mode: RedMode);
}

/// Hand back the display driver for whatever operating system we are on.
#[cfg(target_os = "windows")]
pub fn active() -> impl Display {
    windows::WindowsDisplay::new()
}

#[cfg(target_os = "macos")]
pub fn active() -> impl Display {
    macos::MacDisplay::new()
}

#[cfg(target_os = "linux")]
pub fn active() -> impl Display {
    linux::LinuxDisplay::new()
}
