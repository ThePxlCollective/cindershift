//! The running app: hold the screen in the mode you pick and flip it with a key.
//!
//! Cindershift registers a few global hotkeys and then waits, doing nothing until
//! you press one. The display driver keeps the screen and cursor in the chosen
//! mode, and quitting restores everything.
//!
//! These hotkeys use Windows' built in registration, which is reliable but
//! keyboard only. Binding mouse side buttons and fully custom keys needs a lower
//! level input hook and lands in a later pass, so for now the bindings below are
//! fixed, sensible defaults.

#[cfg(target_os = "windows")]
pub use windows::{reset, run};

#[cfg(not(target_os = "windows"))]
pub fn run() {
    println!("Cindershift's running mode is Windows only for now.");
}

#[cfg(not(target_os = "windows"))]
pub fn reset() {
    println!("Nothing to reset on this platform yet.");
}

#[cfg(target_os = "windows")]
mod windows {
    use crate::display;
    use crate::redmode::RedMode;
    use std::ffi::c_void;

    type Handle = *mut c_void;

    // One id per hotkey, matched against the message Windows posts when it fires.
    const ID_TOGGLE: i32 = 1;
    const ID_BRIGHTER: i32 = 2;
    const ID_DIMMER: i32 = 3;
    const ID_QUIT: i32 = 4;

    // Modifier and key codes from the Windows headers. Page Up and Page Down are
    // used for brightness on purpose: the arrow keys with Ctrl and Alt already
    // rotate the screen on many graphics drivers.
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_NO_REPEAT: u32 = 0x4000;
    const VK_R: u32 = 0x52;
    const VK_Q: u32 = 0x51;
    const VK_PAGE_UP: u32 = 0x21;
    const VK_PAGE_DOWN: u32 = 0x22;
    const WM_HOTKEY: u32 = 0x0312;

    /// How much one press moves the red brightness.
    const STEP: f32 = 0.05;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    /// Matches the Windows MSG struct. Field order and sizes must stay exact.
    #[repr(C)]
    struct Message {
        window: Handle,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        point: Point,
        private: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterHotKey(window: Handle, id: i32, modifiers: u32, key: u32) -> i32;
        fn UnregisterHotKey(window: Handle, id: i32) -> i32;
        fn GetMessageW(message: *mut Message, window: Handle, min: u32, max: u32) -> i32;
    }

    /// Run Cindershift until the quit hotkey is pressed. Registers the hotkeys,
    /// waits on them, and restores the screen on the way out.
    pub fn run() {
        let mut display = display::active();
        let combo = MOD_CONTROL | MOD_ALT | MOD_NO_REPEAT;

        // SAFETY: registering global hotkeys against this thread's message queue.
        let all_registered = unsafe {
            let mut ok = true;
            ok &= RegisterHotKey(std::ptr::null_mut(), ID_TOGGLE, combo, VK_R) != 0;
            ok &= RegisterHotKey(std::ptr::null_mut(), ID_BRIGHTER, combo, VK_PAGE_UP) != 0;
            ok &= RegisterHotKey(std::ptr::null_mut(), ID_DIMMER, combo, VK_PAGE_DOWN) != 0;
            ok &= RegisterHotKey(std::ptr::null_mut(), ID_QUIT, combo, VK_Q) != 0;
            ok
        };

        println!("Cindershift is running.");
        println!("  Ctrl+Alt+R          cycle red mode (off, readable red, pure red)");
        println!("  Ctrl+Alt+PageUp     less dim");
        println!("  Ctrl+Alt+PageDown   more dim");
        println!("  Ctrl+Alt+Q          quit and restore");
        if !all_registered {
            println!("Note: one or more hotkeys were already in use by another app.");
        }

        let mut mode = RedMode::Off;
        let mut message = blank_message();
        // SAFETY: GetMessageW fills our struct and blocks until a message arrives.
        // It returns 0 at quit and -1 on error, so the loop ends on anything but a
        // real message.
        while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
            if message.message != WM_HOTKEY {
                continue;
            }
            match message.w_param as i32 {
                ID_TOGGLE => {
                    mode = mode.next();
                    display.set_red_mode(mode);
                    println!("Red mode: {mode:?}");
                }
                ID_BRIGHTER => display.nudge_red_level(STEP),
                ID_DIMMER => display.nudge_red_level(-STEP),
                ID_QUIT => break,
                _ => {}
            }
        }

        // SAFETY: releasing exactly the hotkeys we registered above.
        unsafe {
            for id in [ID_TOGGLE, ID_BRIGHTER, ID_DIMMER, ID_QUIT] {
                UnregisterHotKey(std::ptr::null_mut(), id);
            }
        }
        // Dropping the display clears the screen and cursor back to normal.
        drop(display);
        println!("Cindershift stopped. Screen restored.");
    }

    /// Force the screen and cursor back to normal from the command line.
    pub fn reset() {
        display::reset();
        println!("Screen and cursor restored.");
    }

    /// An all zero message to hand to `GetMessageW`.
    fn blank_message() -> Message {
        Message {
            window: std::ptr::null_mut(),
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            point: Point { x: 0, y: 0 },
            private: 0,
        }
    }
}
