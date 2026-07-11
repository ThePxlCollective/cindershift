//! The Windows color pipeline.
//!
//! Two mechanisms live here, each suited to its job. The on demand red modes use
//! the Magnification color transform, a full screen color matrix that Windows
//! does not clamp and that can express monochrome red. The daily warmth and
//! brightness shifts use the graphics card's gamma ramp, which is the natural fit
//! for gentle color temperature changes and which Windows accepts happily.
//!
//! The Magnification calls are loaded from the system at runtime rather than
//! linked at build time, so the app does not depend on that library being present
//! at compile time.

use super::Display;
use crate::color::kelvin_to_rgb;
use crate::redmode::RedMode;
use crate::schedule::ScreenTarget;
use std::ffi::c_void;
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether Cindershift has actually changed the screen's gamma since startup (via
/// the runtime or the settings live preview). We only put the original ramps back
/// on exit or on "Restore original screen" when this is set, so we never disturb
/// the screen — or another color tool — if we never touched it.
static SCREEN_MODIFIED: AtomicBool = AtomicBool::new(false);

/// The red modes are applied at full strength; how dim the screen ends up is set
/// by the one screen brightness (the settings slider and the up/down hotkeys),
/// which the gamma ramp applies underneath the red color transform.
const RED_STRENGTH: f32 = 1.0;

/// How bright the recolored cursor is, from 0.0 to 1.0. Fixed rather than a
/// setting: the cursor needs to stay clearly visible against the screen, and each
/// mode gives it its own tint so it always suits the background it sits on.
const CURSOR_BRIGHTNESS: f32 = 1.0;

/// A gamma ramp holds 256 levels for each of the red, green, and blue channels,
/// laid out one channel after another.
const RAMP: usize = 256 * 3;

/// A full screen color transform. Windows treats each pixel as the row vector
/// `[red, green, blue, alpha, 1]` and multiplies it by this 5x5 matrix, so a
/// column decides how much every input channel feeds one output channel.
#[repr(C)]
struct ColorEffect {
    matrix: [f32; 25],
}

/// An opaque Windows handle: a loaded library, or a screen device context.
type Handle = *mut c_void;

// The shapes of the three Magnification calls we look up at runtime.
type MagInitialize = unsafe extern "system" fn() -> i32;
type MagUninitialize = unsafe extern "system" fn() -> i32;
type MagSetFullscreenColorEffect = unsafe extern "system" fn(*const ColorEffect) -> i32;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> Handle;
    fn FreeLibrary(module: Handle) -> i32;
    fn GetProcAddress(module: Handle, name: *const u8) -> *const c_void;
}

#[link(name = "user32")]
extern "system" {
    fn EnumDisplayDevicesW(
        device: *const u16,
        index: u32,
        info: *mut DisplayDevice,
        flags: u32,
    ) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateDCW(
        driver: *const u16,
        device: *const u16,
        port: *const u16,
        mode: *const c_void,
    ) -> Handle;
    fn DeleteDC(context: Handle) -> i32;
    fn SetDeviceGammaRamp(context: Handle, ramp: *const u16) -> i32;
    fn GetDeviceGammaRamp(context: Handle, ramp: *mut u16) -> i32;
}

/// Matches the Windows DISPLAY_DEVICEW struct. Field order and sizes must stay
/// exact. We only read the device name and its state flags.
#[repr(C)]
struct DisplayDevice {
    cb: u32,
    device_name: [u16; 32],
    device_string: [u16; 128],
    state_flags: u32,
    device_id: [u16; 128],
    device_key: [u16; 128],
}

pub struct WindowsDisplay {
    /// The loaded Magnification library, or null if it could not be loaded.
    library: Handle,
    /// The one Magnification call we make often, kept ready once looked up.
    set_effect: Option<MagSetFullscreenColorEffect>,
    /// Paired with the Magnification initialize call, run once on the way out.
    uninitialize: Option<MagUninitialize>,
    /// Whether the Magnification runtime started cleanly. Without it the red modes
    /// do nothing, so we check before leaning on them.
    ready: bool,
    /// Whether the system cursor is currently swapped for a red one, so we know
    /// to put it back.
    cursor_red: bool,
    red_mode: RedMode,
    /// Each display's gamma ramp as it was before Cindershift touched anything,
    /// paired with the display's device name. Filled by `capture_baseline`; empty
    /// until then. On exit these are put back so the screen returns exactly to how
    /// the user had it (respecting any other color tool they were running). When
    /// empty we fall back to a plain neutral ramp so we never leave a tint behind.
    original_ramps: Vec<([u16; 32], [u16; RAMP])>,
}

impl WindowsDisplay {
    pub fn new() -> Self {
        // SAFETY: load Magnification for the red modes and look up its calls,
        // checking every pointer before use. The gamma ramp for warmth is opened
        // per display each time it is set, so there is nothing to hold here.
        unsafe {
            let library = LoadLibraryW(wide("Magnification.dll").as_ptr());
            let (set_effect, uninitialize, ready) = if library.is_null() {
                (None, None, false)
            } else {
                let initialize: Option<MagInitialize> = find(library, b"MagInitialize\0");
                let set_effect = find(library, b"MagSetFullscreenColorEffect\0");
                let uninitialize = find(library, b"MagUninitialize\0");
                let ready = matches!(initialize, Some(start) if start() != 0);
                (set_effect, uninitialize, ready)
            };

            WindowsDisplay {
                library,
                set_effect,
                uninitialize,
                ready,
                cursor_red: false,
                red_mode: RedMode::Off,
                original_ramps: Vec::new(),
            }
        }
    }

    /// Keep the mouse cursor in step with the mode, since the screen color effect
    /// cannot reach it on its own. Each mode gets its own tint: monochrome uses a
    /// warm orange-red so the cursor reads against a red-toned screen; pure uses
    /// near-zero green and blue so it does not look grey against a red-only screen.
    fn follow_with_cursor(&mut self, mode: RedMode) {
        match mode {
            RedMode::Off => {
                if self.cursor_red {
                    super::cursor::restore();
                    self.cursor_red = false;
                }
            }
            RedMode::Monochrome => {
                super::cursor::swap_red(CURSOR_BRIGHTNESS, 80.0, 40.0);
                self.cursor_red = true;
            }
            RedMode::Pure => {
                super::cursor::swap_red(CURSOR_BRIGHTNESS, 20.0, 20.0);
                self.cursor_red = true;
            }
            RedMode::Amber => {
                // A warm amber cursor to sit against the warm amber screen.
                super::cursor::swap_red(CURSOR_BRIGHTNESS, 150.0, 25.0);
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
    fn apply(&mut self, target: ScreenTarget) {
        let (red, green, blue) = kelvin_to_rgb(target.warmth_kelvin);
        let brightness = target.brightness.clamp(0.0, 1.0);
        let mut ramp = [0u16; RAMP];
        for level in 0..256 {
            // The straight, untouched value for this input level.
            let base = (level * 257) as f32;
            ramp[level] = scale(base, red * brightness);
            ramp[256 + level] = scale(base, green * brightness);
            ramp[512 + level] = scale(base, blue * brightness);
        }
        apply_ramp_to_all(&ramp);
        SCREEN_MODIFIED.store(true, Ordering::SeqCst);
    }

    fn set_red_mode(&mut self, mode: RedMode) {
        // Without the Magnification runtime the color transform cannot be applied.
        // Do nothing rather than recolor only the cursor, which would imply the
        // screen went red when it did not. The UI reads `red_modes_available` to
        // tell the user instead.
        if !self.ready {
            if mode != RedMode::Off {
                eprintln!(
                    "Cindershift: red modes are unavailable (Magnification did not initialize)."
                );
            }
            return;
        }
        self.red_mode = mode;
        let effect = match mode {
            RedMode::Off => identity(),
            RedMode::Pure => pure_red(RED_STRENGTH),
            RedMode::Monochrome => monochrome_red(RED_STRENGTH),
            RedMode::Amber => amber_red(RED_STRENGTH),
        };
        self.apply_effect(&effect);
        self.follow_with_cursor(mode);
        if mode != RedMode::Off {
            SCREEN_MODIFIED.store(true, Ordering::SeqCst);
        }
    }

    fn red_modes_available(&self) -> bool {
        self.ready
    }

    fn capture_baseline(&mut self) {
        self.original_ramps = capture_ramps();
    }

    fn restore_original(&mut self) {
        // Clearing our own red-mode transform and cursor is always safe. Only put
        // the gamma back if we actually changed it, so we never undo another color
        // tool when Cindershift had not touched the screen.
        if self.ready {
            self.apply_effect(&identity());
        }
        if self.cursor_red {
            super::cursor::restore();
            self.cursor_red = false;
        }
        if SCREEN_MODIFIED.load(Ordering::SeqCst) {
            restore_ramps(&self.original_ramps);
            SCREEN_MODIFIED.store(false, Ordering::SeqCst);
        }
    }
}

/// Apply a warmth and brightness target directly to all displays. Used by the
/// settings window for live preview without going through the display runtime.
pub fn apply_target_to_screen(target: &ScreenTarget) {
    let (red, green, blue) = kelvin_to_rgb(target.warmth_kelvin);
    let brightness = target.brightness.clamp(0.0, 1.0);
    let mut ramp = [0u16; RAMP];
    for level in 0..256 {
        let base = (level * 257) as f32;
        ramp[level] = scale(base, red * brightness);
        ramp[256 + level] = scale(base, green * brightness);
        ramp[512 + level] = scale(base, blue * brightness);
    }
    apply_ramp_to_all(&ramp);
    SCREEN_MODIFIED.store(true, Ordering::SeqCst);
}

impl Drop for WindowsDisplay {
    fn drop(&mut self) {
        // Put everything back the way we found it, even on a panic, so we never
        // leave the screen or cursor stuck in a mode.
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
        // Only put the gamma back if we actually changed it. If Cindershift never
        // touched the screen (the user never engaged it), leave it completely
        // alone so we do not disturb the screen or another color tool on the way out.
        if SCREEN_MODIFIED.load(Ordering::SeqCst) {
            restore_ramps(&self.original_ramps);
        }
        if !self.library.is_null() {
            // SAFETY: releasing the library we loaded in `new`.
            unsafe { FreeLibrary(self.library) };
        }
    }
}

/// Read the current gamma ramp of every attached display, paired with its device
/// name, so it can be restored on exit. A display whose ramp cannot be read is
/// skipped; it will fall back to a neutral ramp at restore time.
fn capture_ramps() -> Vec<([u16; 32], [u16; RAMP])> {
    const ATTACHED_TO_DESKTOP: u32 = 0x0000_0001;
    let display = wide("DISPLAY");
    let mut ramps = Vec::new();
    // SAFETY: walk the display devices, open a context for each attached one, read
    // its gamma ramp, and release the context. Every handle is checked.
    unsafe {
        let mut index = 0;
        loop {
            let mut device: DisplayDevice = mem::zeroed();
            device.cb = mem::size_of::<DisplayDevice>() as u32;
            if EnumDisplayDevicesW(std::ptr::null(), index, &mut device, 0) == 0 {
                break;
            }
            index += 1;
            if device.state_flags & ATTACHED_TO_DESKTOP == 0 {
                continue;
            }
            let context = CreateDCW(
                display.as_ptr(),
                device.device_name.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
            );
            if !context.is_null() {
                let mut ramp = [0u16; RAMP];
                if GetDeviceGammaRamp(context, ramp.as_mut_ptr()) != 0 {
                    ramps.push((device.device_name, ramp));
                }
                DeleteDC(context);
            }
        }
    }
    ramps
}

/// Put each display's gamma back to the ramp captured at startup. Any display we
/// have no captured ramp for (none captured, or a monitor plugged in since) gets a
/// neutral ramp so it is never left tinted.
fn restore_ramps(saved: &[([u16; 32], [u16; RAMP])]) {
    const ATTACHED_TO_DESKTOP: u32 = 0x0000_0001;
    let display = wide("DISPLAY");
    let neutral = identity_ramp();
    // SAFETY: walk the display devices and set each attached one's gamma ramp back.
    unsafe {
        let mut index = 0;
        loop {
            let mut device: DisplayDevice = mem::zeroed();
            device.cb = mem::size_of::<DisplayDevice>() as u32;
            if EnumDisplayDevicesW(std::ptr::null(), index, &mut device, 0) == 0 {
                break;
            }
            index += 1;
            if device.state_flags & ATTACHED_TO_DESKTOP == 0 {
                continue;
            }
            let ramp = saved
                .iter()
                .find(|(name, _)| *name == device.device_name)
                .map(|(_, r)| r)
                .unwrap_or(&neutral);
            let context = CreateDCW(
                display.as_ptr(),
                device.device_name.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
            );
            if !context.is_null() {
                SetDeviceGammaRamp(context, ramp.as_ptr());
                DeleteDC(context);
            }
        }
    }
}

/// One gamma ramp entry: the straight value scaled by a channel factor, capped at
/// the top of the 16 bit range.
fn scale(base: f32, factor: f32) -> u16 {
    (base * factor).clamp(0.0, 65535.0) as u16
}

/// Set a gamma ramp on every display attached to the desktop. Doing each display
/// on its own is what makes this work across more than one monitor, and across
/// more than one graphics card, where a single screen wide call would miss some.
fn apply_ramp_to_all(ramp: &[u16; RAMP]) {
    const ATTACHED_TO_DESKTOP: u32 = 0x0000_0001;
    let display = wide("DISPLAY");
    // SAFETY: walk the display devices, and for each attached one open a context
    // by name, set the ramp, and release it. Every handle is checked.
    unsafe {
        let mut index = 0;
        loop {
            let mut device: DisplayDevice = mem::zeroed();
            device.cb = mem::size_of::<DisplayDevice>() as u32;
            if EnumDisplayDevicesW(std::ptr::null(), index, &mut device, 0) == 0 {
                break;
            }
            index += 1;
            if device.state_flags & ATTACHED_TO_DESKTOP == 0 {
                continue;
            }
            let context = CreateDCW(
                display.as_ptr(),
                device.device_name.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
            );
            if !context.is_null() {
                SetDeviceGammaRamp(context, ramp.as_ptr());
                DeleteDC(context);
            }
        }
    }
}

/// Force every display's gamma to a plain neutral ramp. Used by the `reset`
/// command as a guaranteed "make my screen normal again" action, regardless of
/// whether this process is the one that changed it.
pub fn force_identity_ramp() {
    apply_ramp_to_all(&identity_ramp());
}

/// A plain, neutral gamma ramp: every channel rises in a straight line, which is
/// the screen's normal, untouched state.
fn identity_ramp() -> [u16; RAMP] {
    let mut ramp = [0u16; RAMP];
    for level in 0..256 {
        let value = (level * 257) as u16;
        ramp[level] = value;
        ramp[256 + level] = value;
        ramp[512 + level] = value;
    }
    ramp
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

/// Like `monochrome_red`, but the monochrome fold lands on a warm amber instead
/// of a hard red: the red output is kept full while a little green and a touch of
/// blue ride along, so the screen glows amber and stays readable. The amber tint
/// (green 0.25, blue 0.06 of red) matches the warm amber the old tool used.
fn amber_red(level: f32) -> ColorEffect {
    // A generous green share (and a whisper of blue) pulls the fold well away from
    // saturated red into a clear warm amber, so it reads as its own mode rather
    // than a slightly-off red.
    const AMBER_G: f32 = 0.60;
    const AMBER_B: f32 = 0.05;
    // Each input channel's contribution to overall brightness, scaled by level.
    let lr = 0.299 * level;
    let lg = 0.587 * level;
    let lb = 0.114 * level;
    ColorEffect {
        #[rustfmt::skip]
        matrix: [
            lr, lr * AMBER_G, lr * AMBER_B, 0.0, 0.0, // red   feeds amber out
            lg, lg * AMBER_G, lg * AMBER_B, 0.0, 0.0, // green feeds amber out
            lb, lb * AMBER_G, lb * AMBER_B, 0.0, 0.0, // blue  feeds amber out
            0.0, 0.0, 0.0, 1.0, 0.0,                  // alpha kept
            0.0, 0.0, 0.0, 0.0, 1.0,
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

    #[test]
    fn warm_light_pulls_blue_down_more_than_red() {
        // A warm evening temperature should keep red full while cutting blue back.
        let (red, _green, blue) = kelvin_to_rgb(2700.0);
        assert!(red > blue);
        assert!(red > 0.9);
    }
}
