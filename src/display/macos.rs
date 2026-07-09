//! The macOS color pipeline.
//!
//! Warmth and brightness are applied through CoreGraphics gamma tables on every
//! active display. Red modes manipulate the same table — since macOS does not
//! expose a global color matrix API without Objective-C, the table approach
//! is the most compatible option. Monochrome and Amber modes fold the warmth
//! multipliers into a single red-channel luminance value.
//!
//! Not smoke-tested — implemented for macOS but verified to compile only.

use super::Display;
use crate::color::kelvin_to_rgb;
use crate::redmode::RedMode;
use crate::schedule::ScreenTarget;

type CGDirectDisplayID = u32;
type CGGammaValue = f64;
type CGError = i32;

const MAX_DISPLAYS: u32 = 16;
const TABLE_SIZE: u32 = 256;

// CoreGraphics display functions.
#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGGetActiveDisplayList(
        max_displays: u32,
        active_displays: *mut CGDirectDisplayID,
        display_count: *mut u32,
    ) -> CGError;

    fn CGSetDisplayTransferByTable(
        display: CGDirectDisplayID,
        table_size: u32,
        red: *const CGGammaValue,
        green: *const CGGammaValue,
        blue: *const CGGammaValue,
    ) -> CGError;

    fn CGDisplayRestoreColorSyncSettings();
}

pub struct MacDisplay {
    red_mode: RedMode,
    last_target: Option<ScreenTarget>,
}

impl MacDisplay {
    pub fn new() -> Self {
        MacDisplay {
            red_mode: RedMode::Off,
            last_target: None,
        }
    }

    fn reapply(&self) {
        let Some(ref target) = self.last_target else {
            return;
        };
        let (rm, gm, bm) = kelvin_to_rgb(target.warmth_kelvin);
        let b = target.brightness as f64;

        let mut red = [0.0f64; 256];
        let mut green = [0.0f64; 256];
        let mut blue = [0.0f64; 256];

        match self.red_mode {
            RedMode::Off => {
                for i in 0..256usize {
                    let v = i as f64 / 255.0;
                    red[i] = (v * rm as f64 * b).clamp(0.0, 1.0);
                    green[i] = (v * gm as f64 * b).clamp(0.0, 1.0);
                    blue[i] = (v * bm as f64 * b).clamp(0.0, 1.0);
                }
                Self::push_tables(&red, &green, &blue);
            }
            RedMode::Pure => {
                // Red channel holds the warmth tint; green and blue are silenced.
                for (i, entry) in red.iter_mut().enumerate() {
                    *entry = (i as f64 / 255.0 * rm as f64 * b).clamp(0.0, 1.0);
                }
                let zeroes = [0.0f64; 256];
                Self::push_tables(&red, &zeroes, &zeroes);
            }
            RedMode::Monochrome => {
                // ITU-R BT.709 luminance weights folded into the warmth multipliers,
                // then displayed through the red channel only so all shades of red.
                for (i, entry) in red.iter_mut().enumerate() {
                    let v = i as f64 / 255.0;
                    let lum =
                        (0.2126 * v * rm as f64 + 0.7152 * v * gm as f64 + 0.0722 * v * bm as f64)
                            * b;
                    *entry = lum.clamp(0.0, 1.0);
                }
                let zeroes = [0.0f64; 256];
                Self::push_tables(&red, &zeroes, &zeroes);
            }
            RedMode::Amber => {
                // Warm amber: full red, 40 % of the warmth-adjusted green, no blue.
                for i in 0..256usize {
                    let v = i as f64 / 255.0;
                    red[i] = (v * rm as f64 * b).clamp(0.0, 1.0);
                    green[i] = (v * gm as f64 * 0.40 * b).clamp(0.0, 1.0);
                }
                let zeroes = [0.0f64; 256];
                Self::push_tables(&red, &green, &zeroes);
            }
        }
    }

    fn push_tables(red: &[f64; 256], green: &[f64; 256], blue: &[f64; 256]) {
        let mut ids = [0u32; MAX_DISPLAYS as usize];
        let mut count = 0u32;
        // SAFETY: ids is sized for MAX_DISPLAYS entries; count is written by the OS.
        #[cfg(target_os = "macos")]
        unsafe {
            CGGetActiveDisplayList(MAX_DISPLAYS, ids.as_mut_ptr(), &mut count);
        }
        for &display in &ids[..count as usize] {
            // SAFETY: each table has TABLE_SIZE entries and count comes from the OS.
            #[cfg(target_os = "macos")]
            unsafe {
                CGSetDisplayTransferByTable(
                    display,
                    TABLE_SIZE,
                    red.as_ptr(),
                    green.as_ptr(),
                    blue.as_ptr(),
                );
            }
        }
    }
}

impl Display for MacDisplay {
    fn apply(&mut self, target: ScreenTarget) {
        self.last_target = Some(target);
        self.reapply();
    }

    fn set_red_mode(&mut self, mode: RedMode) {
        self.red_mode = mode;
        self.reapply();
    }
}

impl Drop for MacDisplay {
    fn drop(&mut self) {
        // Restore the display's own color profile so the screen looks normal
        // once Cindershift stops.
        #[cfg(target_os = "macos")]
        unsafe {
            CGDisplayRestoreColorSyncSettings();
        }
    }
}
