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
    /// Move the red brightness up or down by `delta` and show it right away, so a
    /// hotkey can dim or lift the red while it is on.
    fn nudge_red_level(&mut self, delta: f32);
    /// Set how bright the cursor is in red mode. Takes effect immediately if red
    /// mode is currently on, otherwise waits until the next mode switch.
    fn set_cursor_level(&mut self, _level: f32) {}
}

/// Hand back the display driver for whatever operating system we are on, ready
/// for the rest of the app to use without knowing which one it got.
#[cfg(target_os = "windows")]
pub fn active() -> Box<dyn Display> {
    Box::new(windows::WindowsDisplay::new())
}

#[cfg(target_os = "macos")]
pub fn active() -> Box<dyn Display> {
    Box::new(macos::MacDisplay::new())
}

#[cfg(target_os = "linux")]
pub fn active() -> Box<dyn Display> {
    Box::new(linux::LinuxDisplay::new())
}

/// Apply a warmth and brightness setting to the screen immediately, without
/// going through the running display loop. Used for live settings preview.
#[cfg(target_os = "windows")]
pub fn preview(target: ScreenTarget) {
    windows::apply_target_to_screen(&target);
}

/// Swap in a red cursor at the given brightness so the settings cursor slider
/// shows its effect live as it is dragged. Uses a mid, monochrome-style tint as a
/// stand-in, since the setting is a brightness rather than a specific mode.
#[cfg(target_os = "windows")]
pub fn preview_cursor(level: f32) {
    cursor::swap_red(level.clamp(0.05, 1.0), 80.0, 40.0);
}

/// Put the normal cursor back after a cursor preview. The running app re-applies
/// the saved cursor brightness on its next tick if a red mode is on.
#[cfg(target_os = "windows")]
pub fn restore_cursor() {
    cursor::restore();
}

/// Force the screen and cursor back to normal. A safety valve for the rare case
/// where something left a mode on, reachable from the command line as `reset`.
#[cfg(target_os = "windows")]
pub fn reset() {
    cursor::restore();
    let mut display = windows::WindowsDisplay::new();
    display.set_red_mode(RedMode::Off);
}
