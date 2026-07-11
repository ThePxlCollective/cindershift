//! Talking to the actual display.
//!
//! This is the one part of Cindershift that has to speak each operating system's
//! own language, so the platform specific code is split into its own file per OS.
//! The rest of the app only ever sees the `Display` trait below and never has to
//! care which platform it is running on.

use crate::redmode::RedMode;
use crate::schedule::ScreenTarget;

#[cfg(target_os = "windows")]
mod cursor;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

/// Anything that can change what the screen actually emits.
pub trait Display {
    /// Apply the current warmth and brightness for the time of day.
    fn apply(&mut self, target: ScreenTarget);
    /// Switch the on demand red light mode.
    fn set_red_mode(&mut self, mode: RedMode);
    /// Remember the screen's current color state so it can be put back exactly as
    /// it was when Cindershift exits. Called once at startup, before any change.
    /// The default does nothing; platforms that can snapshot their gamma override
    /// it. Never call this after adjusting the screen, or the "original" it saves
    /// would already be Cindershift's own tint.
    fn capture_baseline(&mut self) {}
    /// Put the screen back exactly to the captured baseline right now and clear any
    /// red mode, for the "Restore original screen" action. Default: no-op.
    fn restore_original(&mut self) {}
    /// Whether the on-demand red modes can actually take effect on this machine.
    /// False when the platform's color-transform facility is missing (e.g.
    /// `Magnification.dll` failed to load or initialize on Windows), so the UI can
    /// say red modes are unavailable instead of pretending they worked. Default:
    /// true, for platforms with no such dependency.
    fn red_modes_available(&self) -> bool {
        true
    }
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

#[cfg(not(target_os = "windows"))]
pub fn preview(_target: ScreenTarget) {}

/// Force the screen and cursor back to normal. A safety valve for the rare case
/// where something left a mode on, reachable from the command line as `reset`.
#[cfg(target_os = "windows")]
pub fn reset() {
    cursor::restore();
    let mut display = windows::WindowsDisplay::new();
    display.set_red_mode(RedMode::Off);
    // Force a neutral gamma ramp so `reset` reliably clears any tint, even one
    // left behind by a different process.
    windows::force_identity_ramp();
}

#[cfg(not(target_os = "windows"))]
pub fn reset() {}
