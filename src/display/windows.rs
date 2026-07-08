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
            red_mode: RedMode::Off,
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
            RedMode::Pure => pure_red(),
            RedMode::Monochrome => monochrome_red(),
        };
        self.apply_effect(&effect);
    }
}

impl Drop for WindowsDisplay {
    fn drop(&mut self) {
        // Clear the screen back to normal and shut the runtime down, so we never
        // leave someone stuck in red, even on a panic.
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

/// Keeps red as it is and drops green and blue to nothing. Simple and solid,
/// though anything that was pure green or blue goes dark.
fn pure_red() -> ColorEffect {
    ColorEffect {
        #[rustfmt::skip]
        matrix: [
            1.0, 0.0, 0.0, 0.0, 0.0, // red in   -> red out
            0.0, 0.0, 0.0, 0.0, 0.0, // green in -> nothing
            0.0, 0.0, 0.0, 0.0, 0.0, // blue in  -> nothing
            0.0, 0.0, 0.0, 1.0, 0.0, // alpha kept
            0.0, 0.0, 0.0, 0.0, 1.0,
        ],
    }
}

/// Folds each pixel's brightness onto the red channel, so the whole screen reads
/// as shades of red and stays usable. The weights match how the eye senses
/// brightness across red, green, and blue.
fn monochrome_red() -> ColorEffect {
    ColorEffect {
        #[rustfmt::skip]
        matrix: [
            0.299, 0.0, 0.0, 0.0, 0.0, // red   feeds red out
            0.587, 0.0, 0.0, 0.0, 0.0, // green feeds red out
            0.114, 0.0, 0.0, 0.0, 0.0, // blue  feeds red out
            0.0,   0.0, 0.0, 1.0, 0.0, // alpha kept
            0.0,   0.0, 0.0, 0.0, 1.0,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A hands on check that flips the whole screen to a red mode for a few seconds
    // and then restores it. Ignored by default since it takes over the display.
    // Run it on its own with:
    //   cargo test red_flip -- --ignored --nocapture
    #[test]
    #[ignore]
    fn red_flip() {
        use std::{thread, time::Duration};

        let display = WindowsDisplay::new();
        println!("Magnification runtime ready: {}", display.ready);

        let pure_ok = display.apply_effect(&pure_red());
        println!("Pure red accepted: {pure_ok} (screen should be red for 4s)");
        thread::sleep(Duration::from_secs(4));

        let mono_ok = display.apply_effect(&monochrome_red());
        println!("Monochrome red accepted: {mono_ok} (readable red for 4s)");
        thread::sleep(Duration::from_secs(4));

        display.apply_effect(&identity());
        println!("Restored the original screen.");
    }
}
