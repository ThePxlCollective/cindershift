//! The Windows color pipeline.
//!
//! The red modes use the Magnification color transform: a full screen color
//! matrix, the same engine behind Windows' own accessibility color filters. It
//! sidesteps the limit Windows puts on gamma ramps, needs no reboot, and can
//! express monochrome red, which a per channel gamma ramp cannot.
//!
//! The Magnification calls are loaded from the system at runtime rather than
//! linked at build time, so the app does not depend on that library being present
//! at compile time. Warmth and brightness will ride the graphics card's gamma
//! ramp instead, since those are gentle shifts that Windows accepts. That part
//! gets wired up next.

use super::Display;
use crate::redmode::RedMode;
use crate::schedule::ScreenTarget;
use std::ffi::c_void;
use std::mem;

/// How bright the red modes are, from 0.0 (off) to 1.0 (full strength). Real red
/// light is meant to be dim and easy on the eyes, so the default sits low rather
/// than blasting the screen at full red. The brightness hotkeys will move this.
const DEFAULT_RED_LEVEL: f32 = 0.2;

/// How bright the red cursor is, from 0.0 to 1.0. Kept apart from the screen's
/// red level and set higher, so the pointer stays brighter than the background
/// and does not blend in. A slider will move this.
const DEFAULT_CURSOR_LEVEL: f32 = 1.0;

/// A full screen color transform. Windows treats each pixel as the row vector
/// `[red, green, blue, alpha, 1]` and multiplies it by this 5x5 matrix, so a
/// column decides how much every input channel feeds one output channel.
#[repr(C)]
struct ColorEffect {
    matrix: [f32; 25],
}

/// An opaque Windows handle, here a loaded library.
type Handle = *mut c_void;

// The shapes of the three Magnification calls we look up at runtime.
type MagInitialize = unsafe extern "system" fn() -> i32;
type MagUninitialize = unsafe extern "system" fn() -> i32;
type MagSetFullscreenColorEffect = unsafe extern "system" fn(*const ColorEffect) -> i32;

// Loading a library and finding a function inside it. These live in kernel32,
// which is always available, so unlike Magnification they can be linked normally.
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> Handle;
    fn FreeLibrary(module: Handle) -> i32;
    fn GetProcAddress(module: Handle, name: *const u8) -> *const c_void;
}

pub struct WindowsDisplay {
    /// The loaded Magnification library, or null if it could not be loaded.
    library: Handle,
    /// The one call we make often, kept ready once looked up.
    set_effect: Option<MagSetFullscreenColorEffect>,
    /// Paired with the initialize call, run once on the way out.
    uninitialize: Option<MagUninitialize>,
    /// Whether the runtime started cleanly. Without it the effect calls do
    /// nothing, so we check before leaning on them.
    ready: bool,
    /// How bright the red modes come out. See `DEFAULT_RED_LEVEL`.
    red_level: f32,
    /// How bright the red cursor comes out. See `DEFAULT_CURSOR_LEVEL`.
    cursor_level: f32,
    /// Whether the system cursor is currently swapped for a red one, so we know
    /// to put it back.
    cursor_red: bool,
    red_mode: RedMode,
}

impl WindowsDisplay {
    pub fn new() -> Self {
        // SAFETY: we load Magnification by name, look up its three calls, and run
        // its initializer. Every pointer is checked before it is used.
        unsafe {
            let library = LoadLibraryW(wide("Magnification.dll").as_ptr());
            if library.is_null() {
                return WindowsDisplay::unavailable();
            }

            let initialize: Option<MagInitialize> = find(library, b"MagInitialize\0");
            let set_effect = find(library, b"MagSetFullscreenColorEffect\0");
            let uninitialize = find(library, b"MagUninitialize\0");

            let ready = matches!(initialize, Some(start) if start() != 0);

            WindowsDisplay {
                library,
                set_effect,
                uninitialize,
                ready,
                red_level: DEFAULT_RED_LEVEL,
                cursor_level: DEFAULT_CURSOR_LEVEL,
                cursor_red: false,
                red_mode: RedMode::Off,
            }
        }
    }

    /// A driver that does nothing, used when Magnification is not available.
    fn unavailable() -> Self {
        WindowsDisplay {
            library: std::ptr::null_mut(),
            set_effect: None,
            uninitialize: None,
            ready: false,
            red_level: DEFAULT_RED_LEVEL,
            cursor_level: DEFAULT_CURSOR_LEVEL,
            cursor_red: false,
            red_mode: RedMode::Off,
        }
    }

    /// Keep the mouse cursor in step with the mode, since the screen color effect
    /// cannot reach it on its own.
    fn follow_with_cursor(&mut self, mode: RedMode) {
        match mode {
            RedMode::Off => {
                if self.cursor_red {
                    super::cursor::restore();
                    self.cursor_red = false;
                }
            }
            RedMode::Pure | RedMode::Monochrome => {
                super::cursor::swap_red(self.cursor_level);
                self.cursor_red = true;
            }
        }
    }

    /// Apply a color matrix to the whole screen. Returns whether Windows took it.
    fn apply_effect(&self, effect: &ColorEffect) -> bool {
        match self.set_effect {
            // SAFETY: the effect is a fixed size struct Windows reads once and
            // never keeps a pointer to.
            Some(call) if self.ready => unsafe { call(effect) != 0 },
            _ => false,
        }
    }
}

impl Display for WindowsDisplay {
    fn apply(&mut self, _target: ScreenTarget) {
        // TODO: warmth and brightness ride the gamma ramp; wired next.
    }

    fn set_red_mode(&mut self, mode: RedMode) {
        self.red_mode = mode;
        let effect = match mode {
            RedMode::Off => identity(),
            RedMode::Pure => pure_red(self.red_level),
            RedMode::Monochrome => monochrome_red(self.red_level),
        };
        self.apply_effect(&effect);
        self.follow_with_cursor(mode);
    }

    fn nudge_red_level(&mut self, delta: f32) {
        self.red_level = (self.red_level + delta).clamp(0.05, 1.0);
        // Reapply the current mode's effect so the new brightness shows at once.
        // The cursor keeps its own level, so it does not need redoing here.
        let effect = match self.red_mode {
            RedMode::Off => identity(),
            RedMode::Pure => pure_red(self.red_level),
            RedMode::Monochrome => monochrome_red(self.red_level),
        };
        self.apply_effect(&effect);
    }
}

impl Drop for WindowsDisplay {
    fn drop(&mut self) {
        // Clear the screen back to normal and shut the runtime down, so we never
        // leave someone stuck in red, even on a panic.
        if self.cursor_red {
            super::cursor::restore();
        }
        if self.ready {
            self.apply_effect(&identity());
            if let Some(stop) = self.uninitialize {
                // SAFETY: matched with the initialize call in `new`.
                unsafe { stop() };
            }
        }
        if !self.library.is_null() {
            // SAFETY: releasing the library we loaded in `new`.
            unsafe { FreeLibrary(self.library) };
        }
    }
}

/// Turn a string into the null terminated wide form Windows expects.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Look up a function in a loaded library by its null terminated name. The caller
/// promises the requested type matches the real function's shape.
///
/// SAFETY: `name` must be null terminated, and `T` must be the correct function
/// pointer type for that export.
unsafe fn find<T>(library: Handle, name: &[u8]) -> Option<T> {
    let address = GetProcAddress(library, name.as_ptr());
    if address.is_null() {
        None
    } else {
        // A function pointer is the same size as this address; copy it across.
        Some(mem::transmute_copy(&address))
    }
}

/// Leaves every channel untouched. Setting this clears any red mode.
fn identity() -> ColorEffect {
    ColorEffect {
        #[rustfmt::skip]
        matrix: [
            1.0, 0.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0, 0.0, 1.0,
        ],
    }
}

/// Keeps only the red channel and scales it down to `level`, so the screen glows
/// a dim red. Anything that was pure green or blue goes dark.
fn pure_red(level: f32) -> ColorEffect {
    ColorEffect {
        #[rustfmt::skip]
        matrix: [
            level, 0.0, 0.0, 0.0, 0.0, // red in scaled down -> red out
            0.0,   0.0, 0.0, 0.0, 0.0, // green in -> nothing
            0.0,   0.0, 0.0, 0.0, 0.0, // blue in  -> nothing
            0.0,   0.0, 0.0, 1.0, 0.0, // alpha kept
            0.0,   0.0, 0.0, 0.0, 1.0,
        ],
    }
}

/// Folds each pixel's brightness onto the red channel and scales it down to
/// `level`, so the whole screen reads as dim shades of red and stays usable. The
/// weights match how the eye senses brightness across red, green, and blue.
fn monochrome_red(level: f32) -> ColorEffect {
    let red = 0.299 * level;
    let green = 0.587 * level;
    let blue = 0.114 * level;
    ColorEffect {
        #[rustfmt::skip]
        matrix: [
            red,   0.0, 0.0, 0.0, 0.0, // red   feeds red out
            green, 0.0, 0.0, 0.0, 0.0, // green feeds red out
            blue,  0.0, 0.0, 0.0, 0.0, // blue  feeds red out
            0.0,   0.0, 0.0, 1.0, 0.0, // alpha kept
            0.0,   0.0, 0.0, 0.0, 1.0,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A hands on check that turns on monochrome red, screen and cursor together,
    // for a few seconds and then restores everything. Ignored by default since it
    // takes over the display. Run it on its own with:
    //   cargo test red_flip -- --ignored --nocapture
    #[test]
    #[ignore]
    fn red_flip() {
        use std::{thread, time::Duration};

        let mut display = WindowsDisplay::new();
        println!("Magnification runtime ready: {}", display.ready);

        display.set_red_mode(RedMode::Monochrome);
        println!("Monochrome red on, screen and cursor. Move the mouse to see it. 8s...");
        thread::sleep(Duration::from_secs(8));

        display.set_red_mode(RedMode::Off);
        println!("Restored the screen and the cursor.");
    }
}
