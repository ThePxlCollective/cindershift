//! The running app: shift the screen through the day and flip red on with a key.
//!
//! Cindershift registers a few global hotkeys, sets the screen to the right
//! warmth and brightness for the current time, and then keeps that up to date on
//! a timer while it waits on the hotkeys. Quitting restores everything.
//!
//! These hotkeys use Windows' built in registration, which is reliable but
//! keyboard only. Binding mouse side buttons and fully custom keys needs a lower
//! level input hook and lands in a later pass, so for now the bindings below are
//! fixed, sensible defaults.

#[cfg(target_os = "windows")]
pub use windows::{current_red_mode, request_red_mode, reset, run};

#[cfg(not(target_os = "windows"))]
pub fn run() {
    println!("Cindershift's running mode is Windows only for now.");
}

#[cfg(not(target_os = "windows"))]
pub fn reset() {
    println!("Nothing to reset on this platform yet.");
}

/// Ask the running app to switch red mode by index (see `RedMode::index`). A no-op
/// off Windows, and a no-op when nothing is running to receive it.
#[cfg(not(target_os = "windows"))]
pub fn request_red_mode(_index: usize) {}

/// The running app's current red mode index, or 0 (off) when nothing is running.
#[cfg(not(target_os = "windows"))]
pub fn current_red_mode() -> usize { 0 }

#[cfg(target_os = "windows")]
mod windows {
    use crate::config::Config;
    use crate::display::{self, Display};
    use crate::redmode::RedMode;
    use crate::schedule::{Curve, target_at};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU32, Ordering};

    type Handle = *mut c_void;

    // The running app's message-loop thread, and its current red mode index. Both
    // are set while `run` is going so the settings window (a separate thread in the
    // same process) can post it a mode change and read back what is on right now.
    static RUNTIME_TID: AtomicU32 = AtomicU32::new(0);
    static CURRENT_MODE: AtomicU32 = AtomicU32::new(0);

    // A private message the settings buttons post to the run loop to switch mode.
    // WPARAM carries the RedMode index. WM_APP is the base for app-defined messages.
    const WM_APP_SET_MODE: u32 = 0x8000 + 1;

    /// Ask the running app to switch red mode by index. Posted from the settings
    /// window; picked up by the run loop below. Does nothing if nothing is running.
    pub fn request_red_mode(index: usize) {
        let tid = RUNTIME_TID.load(Ordering::SeqCst);
        if tid != 0 {
            // SAFETY: posting a thread message to our own process's run loop.
            unsafe { PostThreadMessageW(tid, WM_APP_SET_MODE, index, 0) };
        }
    }

    /// The red mode index the running app currently has on, or 0 (off).
    pub fn current_red_mode() -> usize {
        CURRENT_MODE.load(Ordering::SeqCst) as usize
    }

    // One id per hotkey, matched against the message Windows posts when it fires.
    const ID_TOGGLE: i32 = 1;
    const ID_BRIGHTER: i32 = 2;
    const ID_DIMMER: i32 = 3;
    const ID_QUIT: i32 = 4;

    // Modifier and key codes from the Windows headers. Ctrl and Alt with the
    // arrow keys can rotate the screen on some Intel drivers; if that ever gets in
    // the way, the fix is to turn off the driver's own rotation hotkeys.
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_NO_REPEAT: u32 = 0x4000;
    const VK_R: u32 = 0x52;
    const VK_Q: u32 = 0x51;
    const VK_UP: u32 = 0x26;
    const VK_DOWN: u32 = 0x28;
    const WM_HOTKEY: u32 = 0x0312;
    const WM_TIMER: u32 = 0x0113;

    /// How much one press moves the red brightness.
    const STEP: f32 = 0.05;

    /// How often the daily warmth and brightness are refreshed, in milliseconds.
    const CYCLE_MS: u32 = 60_000;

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

    /// Matches the Windows SYSTEMTIME struct, used to read the local clock.
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterHotKey(window: Handle, id: i32, modifiers: u32, key: u32) -> i32;
        fn UnregisterHotKey(window: Handle, id: i32) -> i32;
        fn GetMessageW(message: *mut Message, window: Handle, min: u32, max: u32) -> i32;
        fn TranslateMessage(message: *const Message) -> i32;
        fn DispatchMessageW(message: *const Message) -> isize;
        fn SetTimer(window: Handle, id: usize, elapse: u32, callback: *const c_void) -> usize;
        fn KillTimer(window: Handle, id: usize) -> i32;
        fn PostThreadMessageW(id: u32, msg: u32, w_param: usize, l_param: isize) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(time: *mut SystemTime);
        fn GetCurrentThreadId() -> u32;
    }

    /// Run Cindershift until the quit hotkey is pressed. Registers the hotkeys,
    /// starts the daily cycle, waits, and restores the screen on the way out.
    pub fn run() {
        let mut display = display::active();
        let mut config = Config::load();
        let combo = MOD_CONTROL | MOD_ALT | MOD_NO_REPEAT;
        let combo_repeat = MOD_CONTROL | MOD_ALT;

        // SAFETY: registering global hotkeys against this thread's message queue.
        // Toggle and quit use no-repeat so a held key can't spam them. The
        // brightness keys allow repeat so holding them ramps the level smoothly.
        let all_registered = unsafe {
            let mut ok = true;
            ok &= RegisterHotKey(std::ptr::null_mut(), ID_TOGGLE, combo, VK_R) != 0;
            ok &= RegisterHotKey(std::ptr::null_mut(), ID_BRIGHTER, combo_repeat, VK_UP) != 0;
            ok &= RegisterHotKey(std::ptr::null_mut(), ID_DIMMER, combo_repeat, VK_DOWN) != 0;
            ok &= RegisterHotKey(std::ptr::null_mut(), ID_QUIT, combo, VK_Q) != 0;
            ok
        };

        // A running brightness nudge from the up/down hotkeys, folded into the
        // screen brightness on top of the curve. This is the *same* screen
        // brightness the settings slider controls, so the keys and the slider
        // always mean the same thing.
        let mut bright_trim: f32 = 0.0;

        // Set the screen for right now, then keep it current on a one minute timer.
        apply_cycle(&mut display, &config, bright_trim);
        // SAFETY: a thread timer that posts WM_TIMER onto this queue every minute.
        let timer = unsafe { SetTimer(std::ptr::null_mut(), 0, CYCLE_MS, std::ptr::null()) };

        println!("Cindershift is running. Warmth and brightness follow the time of day.");
        println!("  Ctrl+Alt+R          cycle red mode (off, readable red, pure red, amber)");
        println!("  Ctrl+Alt+Up         brighter");
        println!("  Ctrl+Alt+Down       dimmer");
        println!("  Ctrl+Alt+Q          quit and restore");
        if !all_registered {
            println!("Note: one or more hotkeys were already in use by another app.");
        }

        let _tray = crate::tray::Tray::install();

        // Publish our thread id so the settings window can post us mode changes.
        RUNTIME_TID.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);

        let mut mode = RedMode::Off;
        let mut message = blank_message();
        // SAFETY: GetMessageW fills our struct and blocks until a message arrives.
        // It returns 0 at WM_QUIT and -1 on error, so the loop ends on anything
        // but a real message. TranslateMessage and DispatchMessageW are called for
        // every message so tray window messages (WM_TRAY, WM_COMMAND) reach the
        // tray's WndProc; they are no-ops for the thread-queue hotkey and timer
        // messages that have no window.
        while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            match message.message {
                WM_HOTKEY => match message.w_param as i32 {
                    ID_TOGGLE => {
                        mode = mode.next();
                        display.set_red_mode(mode);
                        CURRENT_MODE.store(mode.index() as u32, Ordering::SeqCst);
                        println!("Red mode: {mode:?}");
                    }
                    ID_BRIGHTER => nudge_brightness(&mut display, &mut config, &mut bright_trim, STEP),
                    ID_DIMMER => nudge_brightness(&mut display, &mut config, &mut bright_trim, -STEP),
                    ID_QUIT => break,
                    _ => {}
                },
                // The settings window asked for a specific mode.
                WM_APP_SET_MODE => {
                    mode = RedMode::from_index(message.w_param);
                    display.set_red_mode(mode);
                    CURRENT_MODE.store(mode.index() as u32, Ordering::SeqCst);
                    println!("Red mode: {mode:?}");
                }
                WM_TIMER => {
                    config = Config::load();
                    apply_cycle(&mut display, &config, bright_trim);
                }
                _ => {}
            }
        }

        // We are leaving the loop; forget our thread id so nothing posts to it.
        RUNTIME_TID.store(0, Ordering::SeqCst);

        // SAFETY: stop the timer and release exactly the hotkeys we registered.
        unsafe {
            KillTimer(std::ptr::null_mut(), timer);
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

    /// Set the screen's warmth and brightness to match the daily curves right now,
    /// and sync cursor brightness from config in case it changed.
    fn apply_cycle(display: &mut Box<dyn Display>, config: &Config, bright_trim: f32) {
        let mut target = target_at(&config.warmth, &config.brightness, local_hour());
        // Fold the up/down brightness nudge into the curve's brightness.
        target.brightness = (target.brightness + bright_trim).clamp(0.0, 1.0);
        display.apply(target);
    }

    /// Nudge the screen brightness from the up/down hotkeys. In Constant mode this
    /// edits and saves the single brightness the settings slider shows, so the keys
    /// and the slider stay in lockstep. In Day cycle mode there is no one number to
    /// move, so it rides a runtime trim on top of the curve instead.
    fn nudge_brightness(display: &mut Box<dyn Display>, config: &mut Config, trim: &mut f32, step: f32) {
        if config.brightness.points().len() == 1 {
            let current = config.brightness.points()[0].value;
            let updated = (current + step).clamp(0.0, 1.0);
            config.brightness = Curve::new(vec![(0.0, updated)]);
            config.save();
            *trim = 0.0;
        } else {
            *trim = (*trim + step).clamp(-1.0, 1.0);
        }
        apply_cycle(display, config, *trim);
    }

    /// The current local time as an hour from 0.0 to 24.0.
    fn local_hour() -> f32 {
        let mut now = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        // SAFETY: GetLocalTime fills the struct we hand it.
        unsafe { GetLocalTime(&mut now) };
        now.hour as f32 + now.minute as f32 / 60.0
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
