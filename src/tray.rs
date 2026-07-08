//! The tray icon and settings window.
//!
//! Cindershift lives in the system tray and stays out of the way. Opening it
//! brings up the settings, including the daily curve editor where you drag the
//! warmth and brightness for each part of the day and watch the preview update.
//! This gets built out once the core loop is running; the type is here from the
//! start so the module layout mirrors the finished app.

/// Placeholder for the tray icon and settings surface.
pub struct Tray;

impl Tray {
    pub fn new() -> Self {
        Tray
    }
}
