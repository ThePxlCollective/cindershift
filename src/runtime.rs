//! The running app: shift the screen through the day and flip red on with a key.
//!
//! Windows runs a Win32 message loop with RegisterHotKey and WH_MOUSE_LL.
//! macOS runs a CFRunLoop with a timer; hotkey support via CGEventTap is a
//! TODO for when the Obj-C runtime bridge lands. Linux follows in M8.

#[cfg(target_os = "windows")]
pub use windows::{
    current_bright, current_red_mode, current_warmth, hotkey_failed_mask, red_modes_available,
    request_quit, request_rebind, request_red_mode, request_revert, request_settings_on_start,
    request_suspend_hotkeys, reset, run, runtime_running, set_mouse_capture, set_settings_open,
};

#[cfg(target_os = "macos")]
pub use macos::{reset, run};

#[cfg(target_os = "linux")]
pub use linux::{reset, run};

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub fn run() {
    println!("Cindershift's running mode is not yet implemented on this platform.");
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub fn reset() {
    println!("Nothing to reset on this platform yet.");
}

/// Ask the running app to switch red mode by index. No-op off Windows for now.
#[cfg(not(target_os = "windows"))]
pub fn request_red_mode(_index: usize) {}

/// The running app's current red mode index, or 0 (off) when not on Windows.
#[cfg(not(target_os = "windows"))]
pub fn current_red_mode() -> usize {
    0
}

/// The running app's current brightness (percent) and warmth (Kelvin).
/// Off Windows these always return 0.
#[cfg(not(target_os = "windows"))]
pub fn current_bright() -> i32 {
    0
}
#[cfg(not(target_os = "windows"))]
pub fn current_warmth() -> i32 {
    0
}
#[cfg(not(target_os = "windows"))]
pub fn runtime_running() -> bool {
    false
}

/// Suspend hotkeys so the bindings panel can capture. No-op off Windows.
#[cfg(not(target_os = "windows"))]
pub fn request_suspend_hotkeys() {}

/// Re-read config and re-register hotkeys. No-op off Windows.
#[cfg(not(target_os = "windows"))]
pub fn request_rebind() {}

/// Pause / resume the cycle tick while settings is open. No-op off Windows.
#[cfg(not(target_os = "windows"))]
pub fn set_settings_open(_open: bool) {}

/// Bitmask of actions whose hotkey failed to register. Always 0 off Windows.
#[cfg(not(target_os = "windows"))]
pub fn hotkey_failed_mask() -> u32 {
    0
}

/// Whether the on-demand red modes can take effect. True off Windows (stubs).
#[cfg(not(target_os = "windows"))]
pub fn red_modes_available() -> bool {
    true
}

/// Suppress mouse-button action dispatch while a binding is being captured.
/// No-op off Windows.
#[cfg(not(target_os = "windows"))]
pub fn set_mouse_capture(_on: bool) {}

// ---------------------------------------------------------------------------
// macOS runtime — implemented, not smoke-tested
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod macos {
    use crate::config::Config;
    use crate::display;
    use crate::schedule::{location_curves, target_at, Curve};
    use crate::sun;
    use std::sync::atomic::{AtomicBool, Ordering};

    static QUIT: AtomicBool = AtomicBool::new(false);

    /// Run Cindershift on macOS. Applies the daily warmth and brightness curve
    /// every minute. Hotkeys and tray icon are stubs until the Obj-C bridge
    /// lands; use Ctrl+C to quit for now.
    ///
    /// Not smoke-tested — verified to compile on Windows only.
    pub fn run() {
        // Register a SIGINT handler so Ctrl+C exits cleanly.
        libc_signal(2 /* SIGINT */, quit_handler as *const () as usize);

        let mut display = display::active();

        println!("Cindershift is running. Warmth and brightness follow the time of day.");
        println!("Press Ctrl+C to quit and restore.");
        println!("(Hotkeys and menu-bar icon are not yet available on macOS.)");

        while !QUIT.load(Ordering::SeqCst) {
            let config = Config::load();
            apply_cycle(&mut display, &config);
            // Sleep 60 seconds in 1-second slices so SIGINT wakes us quickly.
            for _ in 0..60 {
                if QUIT.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }

        // Dropping display restores the display's color profile.
        drop(display);
        println!("Cindershift stopped. Screen restored.");
    }

    pub fn reset() {
        display::reset();
        println!("Screen restored.");
    }

    extern "C" fn quit_handler(_: i32) {
        QUIT.store(true, Ordering::SeqCst);
    }

    // libc signal() — available on every POSIX system including macOS.
    extern "C" {
        fn signal(signum: i32, handler: usize) -> usize;
    }

    // Renamed to avoid shadowing the extern above inside the module.
    fn libc_signal(signum: i32, handler: usize) {
        unsafe { signal(signum, handler) };
    }

    fn apply_cycle(display: &mut Box<dyn crate::display::Display>, config: &Config) {
        // Location sun curves apply only in Day cycle mode; Constant holds its value.
        let loc = if config.warmth.points().len() > 1 {
            location_sun_curves(config)
        } else {
            None
        };
        let warmth = loc.as_ref().map(|(w, _)| w).unwrap_or(&config.warmth);
        let brightness = loc.as_ref().map(|(_, b)| b).unwrap_or(&config.brightness);
        let target = target_at(warmth, brightness, local_hour());
        display.apply(target);
    }

    fn location_sun_curves(config: &Config) -> Option<(Curve, Curve)> {
        let loc = config.location.as_ref()?;
        let now = unix_now_secs();
        let (y, m, d) = ymd_from_unix(now);
        let jd = sun::to_julian_day(y, m, d);
        let times = sun::sun_times(loc.latitude, loc.longitude, jd);
        let offset = utc_offset_hours();
        let rise = (times.sunrise_utc? + offset).rem_euclid(24.0) as f32;
        let set = (times.sunset_utc? + offset).rem_euclid(24.0) as f32;
        Some(location_curves(rise, set))
    }

    fn local_hour() -> f32 {
        let now = unix_now_secs();
        let secs_since_midnight = now % 86400;
        let offset = utc_offset_hours() as i64;
        let local = (secs_since_midnight + offset * 3600).rem_euclid(86400);
        local as f32 / 3600.0
    }

    fn utc_offset_hours() -> f64 {
        // Read TZ offset via the C library.
        extern "C" {
            fn time(t: *mut i64) -> i64;
            fn localtime(t: *const i64) -> *const std::ffi::c_void;
        }
        // Use the system clock difference approach: compare gmtime and localtime.
        // For simplicity on the macOS path we read /etc/localtime offset via
        // the POSIX tzset. This is an approximation — DST transitions will be
        // picked up on the next 60-second cycle.
        unsafe {
            extern "C" {
                static timezone: i64;
            }
            extern "C" {
                fn tzset();
            }
            tzset();
            -(timezone as f64) / 3600.0
        }
    }

    fn unix_now_secs() -> i64 {
        extern "C" {
            fn time(t: *mut i64) -> i64;
        }
        unsafe { time(std::ptr::null_mut()) }
    }

    fn ymd_from_unix(unix: i64) -> (i32, u32, u32) {
        // Gregorian calendar calculation from Julian Day.
        let days = unix / 86400 + 2440588; // convert Unix epoch to JDN
        let a = days + 32044;
        let b = (4 * a + 3) / 146097;
        let c = a - (146097 * b) / 4;
        let d = (4 * c + 3) / 1461;
        let e = c - (1461 * d) / 4;
        let m = (5 * e + 2) / 153;
        let day = e - (153 * m + 2) / 5 + 1;
        let month = m + 3 - 12 * (m / 10);
        let year = 100 * b + d - 4800 + m / 10;
        (year as i32, month as u32, day as u32)
    }
}

// ---------------------------------------------------------------------------
// Linux runtime — GTK3 main loop with optional system tray icon
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
mod linux {
    use crate::config::Config;
    use crate::display;
    use crate::hotkeys::Action;
    use crate::platform::{HotkeyAdapter, LinuxHotkeys, LinuxTray};
    use crate::schedule::{location_curves, target_at, Curve};
    use crate::sun;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

    static QUIT: AtomicBool = AtomicBool::new(false);
    // Trim offsets applied on top of the day curve: brightness ±%, warmth ±K.
    static BRIGHT_TRIM: AtomicI32 = AtomicI32::new(0);
    static WARM_TRIM: AtomicI32 = AtomicI32::new(0);

    /// Run Cindershift on Linux. Applies the daily warmth and brightness curve
    /// every minute via XRandR gamma. Uses GTK's event loop and shows a
    /// system-tray icon when a compatible indicator is available.
    ///
    /// Not smoke-tested — implemented for Linux but built on Windows only.
    pub fn run() {
        libc_signal(2 /* SIGINT */, quit_handler as *const () as usize);
        libc_signal(15 /* SIGTERM */, quit_handler as *const () as usize);

        if gtk::init().is_err() {
            eprintln!("Cindershift: GTK failed to initialize. Running headless.");
            run_headless();
            return;
        }

        // Wrap display in Rc<RefCell<Option<...>>> so we can:
        // - share it with local (non-Send) GLib callbacks
        // - extract it for explicit drop after gtk::main() returns
        let display: Rc<RefCell<Option<Box<dyn crate::display::Display>>>> =
            Rc::new(RefCell::new(Some(display::active())));

        // Register global hotkeys.
        let mut hotkeys = LinuxHotkeys::new();
        let config = Config::load();
        hotkeys.register(&config.bindings);
        let hk_queue = hotkeys.queue.clone();

        // Initial cycle.
        if let Some(ref mut d) = *display.borrow_mut() {
            let config = Config::load();
            apply_cycle(d, &config, 0, 0);
        }

        // Reapply every 60 seconds using _local (no Send requirement).
        {
            let d_ref = display.clone();
            gtk::glib::timeout_add_seconds_local(60, move || {
                if QUIT.load(Ordering::SeqCst) {
                    gtk::main_quit();
                    return gtk::glib::ControlFlow::Break;
                }
                if let Some(ref mut d) = *d_ref.borrow_mut() {
                    let config = Config::load();
                    let bt = BRIGHT_TRIM.load(Ordering::Relaxed);
                    let wt = WARM_TRIM.load(Ordering::Relaxed);
                    apply_cycle(d, &config, bt, wt);
                }
                gtk::glib::ControlFlow::Continue
            });
        }

        // Poll SIGINT/SIGTERM every second.
        gtk::glib::timeout_add_seconds_local(1, move || {
            if QUIT.load(Ordering::SeqCst) {
                gtk::main_quit();
                gtk::glib::ControlFlow::Break
            } else {
                gtk::glib::ControlFlow::Continue
            }
        });

        // Drain hotkey queue and dispatch actions every 200ms.
        {
            let d_ref = display.clone();
            gtk::glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
                let actions: Vec<Action> = if let Ok(mut q) = hk_queue.lock() {
                    q.drain(..).collect()
                } else {
                    vec![]
                };
                for action in actions {
                    dispatch_action(action, &d_ref);
                }
                gtk::glib::ControlFlow::Continue
            });
        }

        let _tray = LinuxTray::install();
        let _hotkeys = hotkeys; // keep alive so Drop doesn't unregister early

        println!("Cindershift is running. Warmth and brightness follow the time of day.");
        println!("Check the system tray for the icon. Ctrl+C quits and restores.");

        gtk::main();

        // Take the display out of the Option to drop it immediately — that
        // triggers LinuxDisplay::drop() which restores the gamma ramps.
        drop(display.borrow_mut().take());
        println!("Cindershift stopped. Screen restored.");
    }

    fn dispatch_action(
        action: Action,
        display: &Rc<RefCell<Option<Box<dyn crate::display::Display>>>>,
    ) {
        match action {
            Action::BrightnessUp => {
                BRIGHT_TRIM.fetch_add(5, Ordering::Relaxed);
            }
            Action::BrightnessDown => {
                BRIGHT_TRIM.fetch_sub(5, Ordering::Relaxed);
            }
            Action::WarmerNow => {
                WARM_TRIM.fetch_add(250, Ordering::Relaxed);
            }
            Action::CoolerNow => {
                WARM_TRIM.fetch_sub(250, Ordering::Relaxed);
            }
            Action::ToggleRedMode => {
                // Red modes require Magnification API not available on Linux.
                // Approximate by toggling a strong brightness reduction.
                let current = BRIGHT_TRIM.load(Ordering::Relaxed);
                if current < -40 {
                    BRIGHT_TRIM.store(0, Ordering::Relaxed);
                } else {
                    BRIGHT_TRIM.store(-60, Ordering::Relaxed);
                }
            }
        }
        // Apply immediately so the change is felt at once (not on the next 60s tick).
        if let Some(ref mut d) = *display.borrow_mut() {
            let config = Config::load();
            let bt = BRIGHT_TRIM.load(Ordering::Relaxed);
            let wt = WARM_TRIM.load(Ordering::Relaxed);
            apply_cycle(d, &config, bt, wt);
        }
    }

    pub fn reset() {
        display::reset();
        println!("Screen restored.");
    }

    extern "C" fn quit_handler(_: i32) {
        QUIT.store(true, Ordering::SeqCst);
    }

    extern "C" {
        fn signal(signum: i32, handler: usize) -> usize;
    }

    fn libc_signal(signum: i32, handler: usize) {
        unsafe { signal(signum, handler) };
    }

    // Headless fallback when GTK is not available (e.g. server / Wayland-only).
    fn run_headless() {
        let mut display = display::active();
        println!("Cindershift is running (headless). Press Ctrl+C to quit.");
        while !QUIT.load(Ordering::SeqCst) {
            let config = Config::load();
            apply_cycle(&mut display, &config, 0, 0);
            for _ in 0..60 {
                if QUIT.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }
        drop(display);
        println!("Cindershift stopped. Screen restored.");
    }

    fn apply_cycle(
        display: &mut Box<dyn crate::display::Display>,
        config: &Config,
        bright_trim: i32,
        warm_trim: i32,
    ) {
        // Location sun curves apply only in Day cycle mode; Constant holds its value.
        let loc = if config.warmth.points().len() > 1 {
            location_sun_curves(config)
        } else {
            None
        };
        let warmth = loc.as_ref().map(|(w, _)| w).unwrap_or(&config.warmth);
        let brightness = loc.as_ref().map(|(_, b)| b).unwrap_or(&config.brightness);
        let mut target = target_at(warmth, brightness, local_hour());
        // Apply trim from hotkeys on top of the curve.
        target.brightness = (target.brightness + bright_trim as f32 / 100.0).clamp(0.01, 1.0);
        target.warmth_kelvin = (target.warmth_kelvin + warm_trim as f32).clamp(1000.0, 10000.0);
        display.apply(target);
    }

    fn location_sun_curves(config: &Config) -> Option<(Curve, Curve)> {
        let loc = config.location.as_ref()?;
        let now = unix_now_secs();
        let (y, m, d) = ymd_from_unix(now);
        let jd = sun::to_julian_day(y, m, d);
        let times = sun::sun_times(loc.latitude, loc.longitude, jd);
        let offset = utc_offset_hours();
        let rise = (times.sunrise_utc? + offset).rem_euclid(24.0) as f32;
        let set = (times.sunset_utc? + offset).rem_euclid(24.0) as f32;
        Some(location_curves(rise, set))
    }

    fn local_hour() -> f32 {
        let now = unix_now_secs();
        let offset = utc_offset_hours() as i64;
        let local = (now % 86400 + offset * 3600).rem_euclid(86400);
        local as f32 / 3600.0
    }

    fn utc_offset_hours() -> f64 {
        extern "C" {
            static timezone: i64;
        }
        extern "C" {
            fn tzset();
        }
        unsafe {
            tzset();
            -(timezone as f64) / 3600.0
        }
    }

    fn unix_now_secs() -> i64 {
        extern "C" {
            fn time(t: *mut i64) -> i64;
        }
        unsafe { time(std::ptr::null_mut()) }
    }

    fn ymd_from_unix(unix: i64) -> (i32, u32, u32) {
        let days = unix / 86400 + 2440588;
        let a = days + 32044;
        let b = (4 * a + 3) / 146097;
        let c = a - (146097 * b) / 4;
        let d = (4 * c + 3) / 1461;
        let e = c - (1461 * d) / 4;
        let m = (5 * e + 2) / 153;
        let day = e - (153 * m + 2) / 5 + 1;
        let month = m + 3 - 12 * (m / 10);
        let year = 100 * b + d - 4800 + m / 10;
        (year as i32, month as u32, day as u32)
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use crate::config::Config;
    use crate::display::{self, Display};
    use crate::hotkeys::{Action, MouseButton, Trigger};
    use crate::platform::{HotkeyAdapter, WindowsHotkeys, WindowsTray};
    use crate::redmode::RedMode;
    use crate::schedule::{target_at, Curve};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

    type Handle = *mut c_void;

    // The running app's message-loop thread, and its current red mode index. Both
    // are set while `run` is going so the settings window (a separate thread in the
    // same process) can post it a mode change and read back what is on right now.
    static RUNTIME_TID: AtomicU32 = AtomicU32::new(0);
    static CURRENT_MODE: AtomicU32 = AtomicU32::new(0);
    // The screen's current brightness (percent) and warmth (Kelvin), published so
    // the settings window can follow along when the hotkeys change them.
    static CURRENT_BRIGHT: AtomicU32 = AtomicU32::new(0);
    static CURRENT_WARMTH: AtomicU32 = AtomicU32::new(0);
    // Last warmth applied by the schedule cycle; used to detect significant shifts
    // that should trigger the transition overlay.
    static PREV_CYCLE_WARMTH: AtomicU32 = AtomicU32::new(0);
    // Handle for the low-level mouse hook, stored as usize (HHOOK is a pointer).
    static MOUSE_HOOK: AtomicUsize = AtomicUsize::new(0);
    // Set while the settings window is open so the 60s cycle tick does not
    // override the live preview the settings window is already driving.
    static SETTINGS_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    // Bitmask (bit per Action::all() index) of hotkeys that failed to register, so
    // Settings can flag them. Whether the red modes can actually take effect
    // (Magnification available). Whether to suppress mouse-button action dispatch
    // while the bindings panel is capturing a button.
    static HOTKEY_FAILED: AtomicU32 = AtomicU32::new(0);
    static RED_AVAILABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
    static SUPPRESS_MOUSE: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);

    // Private messages the settings window posts to the run loop. WM_APP is the
    // base for app-defined messages. SET_MODE carries a RedMode index in WPARAM;
    // SUSPEND drops the hotkeys so the bindings panel can capture any combo;
    // REBIND re-reads the config and re-registers them.
    // MOUSE_BUTTON carries a MouseButton::code() in WPARAM, posted by the hook.
    const WM_APP_SET_MODE: u32 = 0x8000 + 1;
    const WM_APP_SUSPEND: u32 = 0x8000 + 2;
    const WM_APP_REBIND: u32 = 0x8000 + 3;
    const WM_APP_MOUSE_BUTTON: u32 = 0x8000 + 4;
    const WM_APP_QUIT: u32 = 0x8000 + 5;
    const WM_APP_REVERT: u32 = 0x8000 + 6;

    // Set when the user launched Cindershift by clicking its icon (as opposed to
    // the silent autostart launch), so the run loop opens Settings once the tray
    // is up.
    static SHOW_SETTINGS_ON_START: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);

    const WH_MOUSE_LL: i32 = 14;
    const WM_MBUTTONDOWN: u32 = 0x0207;
    const WM_XBUTTONDOWN: u32 = 0x020B;

    /// Ask the running app to switch red mode by index. Posted from the settings
    /// window; picked up by the run loop below. Does nothing if nothing is running.
    pub fn request_red_mode(index: usize) {
        post(WM_APP_SET_MODE, index);
    }

    /// Suspend the global hotkeys so the bindings panel can capture any combo.
    pub fn request_suspend_hotkeys() {
        post(WM_APP_SUSPEND, 0);
    }

    /// Re-read the config and re-register the hotkeys (after a rebind or on the way
    /// out of the bindings panel).
    pub fn request_rebind() {
        post(WM_APP_REBIND, 0);
    }

    /// Ask the running app to quit and restore the screen. Posted by the Settings
    /// window's Quit button. No-op if nothing is running.
    pub fn request_quit() {
        post(WM_APP_QUIT, 0);
    }

    /// Ask the running app to restore the screen to its original state and turn the
    /// effect off. Posted by "Restore original screen". No-op if nothing is running.
    pub fn request_revert() {
        post(WM_APP_REVERT, 0);
    }

    /// Mark that Settings should open as soon as the run loop's tray is ready.
    /// Called before `run` when the user launched by clicking the icon.
    pub fn request_settings_on_start() {
        SHOW_SETTINGS_ON_START.store(true, Ordering::SeqCst);
    }

    /// Post a thread message to the run loop, if it is running.
    fn post(msg: u32, w_param: usize) {
        let tid = RUNTIME_TID.load(Ordering::SeqCst);
        if tid != 0 {
            // SAFETY: posting a thread message to our own process's run loop.
            unsafe { PostThreadMessageW(tid, msg, w_param, 0) };
        }
    }

    /// The red mode index the running app currently has on, or 0 (off).
    pub fn current_red_mode() -> usize {
        CURRENT_MODE.load(Ordering::SeqCst) as usize
    }

    /// The screen's current brightness as a percent (0–100).
    pub fn current_bright() -> i32 {
        CURRENT_BRIGHT.load(Ordering::SeqCst) as i32
    }

    /// The screen's current warmth in Kelvin.
    pub fn current_warmth() -> i32 {
        CURRENT_WARMTH.load(Ordering::SeqCst) as i32
    }

    /// Whether the background app is running (so the settings window knows whether
    /// its published values are meaningful).
    pub fn runtime_running() -> bool {
        RUNTIME_TID.load(Ordering::SeqCst) != 0
    }

    /// Called by the settings window to pause / resume the 60-second cycle tick
    /// so it cannot race against the live preview while settings is open.
    pub fn set_settings_open(open: bool) {
        SETTINGS_OPEN.store(open, Ordering::SeqCst);
    }

    /// Bitmask (bit per `Action::all()` index) of hotkeys whose registration
    /// failed, so the bindings panel can flag them. 0 when all registered.
    pub fn hotkey_failed_mask() -> u32 {
        HOTKEY_FAILED.load(Ordering::SeqCst)
    }

    /// Whether the on-demand red modes can actually take effect (the Magnification
    /// runtime loaded and initialized). The settings window reads this so it can
    /// tell the user when red modes are unavailable instead of implying success.
    pub fn red_modes_available() -> bool {
        RED_AVAILABLE.load(Ordering::SeqCst)
    }

    /// Suppress mouse-button action dispatch while the bindings panel captures a
    /// button, so binding a side button cannot also fire the action it is replacing.
    pub fn set_mouse_capture(on: bool) {
        SUPPRESS_MOUSE.store(on, Ordering::SeqCst);
    }

    /// Record which key-bound actions failed to register, for Settings and logs.
    fn publish_hotkey_failures(hotkeys: &WindowsHotkeys) {
        let mut mask = 0u32;
        for failed in hotkeys.failures() {
            if let Some(i) = Action::all().iter().position(|a| *a == *failed) {
                mask |= 1 << i;
            }
            eprintln!(
                "Cindershift: the shortcut for '{}' could not be registered (already in use or a duplicate).",
                failed.label()
            );
        }
        HOTKEY_FAILED.store(mask, Ordering::SeqCst);
    }

    // Quit is a fixed built-in hotkey (Ctrl+Alt+Q), not rebindable.
    const ID_QUIT: i32 = 1;

    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_NO_REPEAT: u32 = 0x4000;
    const VK_Q: u32 = 0x51;
    const WM_HOTKEY: u32 = 0x0312;
    const WM_TIMER: u32 = 0x0113;

    /// How much one brightness press moves the level (0.0–1.0).
    const STEP: f32 = 0.05;

    /// How much one warmth press moves the color temperature, in Kelvin, and the
    /// range it is kept within.
    const WARM_STEP: f32 = 250.0;
    const WARM_MIN: f32 = 1000.0;
    const WARM_MAX: f32 = 10000.0;

    /// How often the daily warmth and brightness are refreshed, in milliseconds.
    const CYCLE_MS: u32 = 60_000;
    /// Timer IDs for the two timers in the run loop.
    const TIMER_CYCLE: usize = 1;
    const TIMER_RAMP: usize = 2;
    /// How often the gamma ramp is silently re-applied to fight GPU driver resets.
    const RAMP_MS: u32 = 3_000;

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

    /// Matches Windows MSLLHOOKSTRUCT (low-level mouse hook extra info).
    #[repr(C)]
    #[allow(clippy::upper_case_acronyms)]
    struct MSLLHOOKSTRUCT {
        pt_x: i32,
        pt_y: i32,
        mouse_data: u32,
        flags: u32,
        time: u32,
        extra_info: usize,
    }

    #[link(name = "user32")]
    #[allow(clashing_extern_declarations)]
    extern "system" {
        fn RegisterHotKey(window: Handle, id: i32, modifiers: u32, key: u32) -> i32;
        fn GetMessageW(message: *mut Message, window: Handle, min: u32, max: u32) -> i32;
        fn TranslateMessage(message: *const Message) -> i32;
        fn DispatchMessageW(message: *const Message) -> isize;
        fn SetTimer(window: Handle, id: usize, elapse: u32, callback: *const c_void) -> usize;
        fn KillTimer(window: Handle, id: usize) -> i32;
        fn PostThreadMessageW(id: u32, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn UnregisterHotKey(window: Handle, id: i32) -> i32;
        fn SetWindowsHookExW(
            hook_type: i32,
            proc: unsafe extern "system" fn(i32, usize, isize) -> isize,
            module: Handle,
            thread_id: u32,
        ) -> Handle;
        fn UnhookWindowsHookEx(hook: Handle) -> i32;
        fn CallNextHookEx(hook: Handle, code: i32, w_param: usize, l_param: isize) -> isize;
    }

    /// Low-level mouse hook. Posts `WM_APP_MOUSE_BUTTON` with the button code to
    /// the runtime thread so the message loop can fire the bound action.
    unsafe extern "system" fn mouse_hook_proc(code: i32, w_param: usize, l_param: isize) -> isize {
        if code >= 0 {
            let msg = w_param as u32;
            let button_code = match msg {
                WM_XBUTTONDOWN => {
                    let ms = &*(l_param as *const MSLLHOOKSTRUCT);
                    let which = (ms.mouse_data >> 16) as u16;
                    if which == 2 {
                        Some(2u32)
                    } else {
                        Some(1)
                    } // X2=2, X1=1
                }
                WM_MBUTTONDOWN => Some(3),
                _ => None,
            };
            if let Some(code) = button_code {
                let tid = RUNTIME_TID.load(Ordering::SeqCst);
                if tid != 0 {
                    PostThreadMessageW(tid, WM_APP_MOUSE_BUTTON, code as usize, 0);
                }
            }
        }
        CallNextHookEx(
            MOUSE_HOOK.load(Ordering::SeqCst) as Handle,
            code,
            w_param,
            l_param,
        )
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(time: *mut SystemTime);
        fn GetSystemTime(time: *mut SystemTime);
        fn GetCurrentThreadId() -> u32;
    }

    /// Run Cindershift until the quit hotkey is pressed. Registers the hotkeys,
    /// starts the daily cycle, waits, and restores the screen on the way out.
    pub fn run() {
        let mut display = display::active();
        // Remember the screen exactly as the user has it right now, before we
        // touch anything, so quitting restores it precisely (see Display::drop).
        display.capture_baseline();
        // Publish whether red modes can take effect so Settings can say so plainly.
        RED_AVAILABLE.store(display.red_modes_available(), Ordering::SeqCst);
        let mut config = Config::load();
        // Quit is a fixed built-in; the action hotkeys come from the user's
        // bindings. SAFETY: registering a global hotkey against this thread's queue.
        unsafe {
            RegisterHotKey(
                std::ptr::null_mut(),
                ID_QUIT,
                MOD_CONTROL | MOD_ALT | MOD_NO_REPEAT,
                VK_Q,
            )
        };
        let mut hotkeys = WindowsHotkeys::new();
        hotkeys.register(&config.bindings);
        publish_hotkey_failures(&hotkeys);

        // Running nudges from the brightness and warmth hotkeys, folded into the
        // screen on top of the curve. These are the *same* warmth and brightness
        // the settings sliders control, so the keys and the sliders always agree.
        let mut bright_trim: f32 = 0.0;
        let mut warm_trim: f32 = 0.0;

        // Set the screen for right now only if the user has turned the effect on.
        // On a fresh install (engaged = false) the screen is left completely alone.
        if config.engaged {
            apply_cycle(&mut display, &config, bright_trim, warm_trim);
        }
        // SAFETY: two thread timers — TIMER_CYCLE reloads config every minute,
        // TIMER_RAMP silently re-applies the gamma ramp every 3 s to compensate
        // for GPU driver resets (NVIDIA resets SetDeviceGammaRamp after hotkey fires).
        unsafe {
            SetTimer(
                std::ptr::null_mut(),
                TIMER_CYCLE,
                CYCLE_MS,
                std::ptr::null(),
            )
        };
        unsafe { SetTimer(std::ptr::null_mut(), TIMER_RAMP, RAMP_MS, std::ptr::null()) };

        // Low-level mouse hook to receive side/middle button events for bindings.
        let hook =
            unsafe { SetWindowsHookExW(WH_MOUSE_LL, mouse_hook_proc, std::ptr::null_mut(), 0) };
        MOUSE_HOOK.store(hook as usize, Ordering::SeqCst);

        println!("Cindershift is running. Warmth and brightness follow the time of day.");
        println!("Shortcuts are set in the bindings panel (the gear in Settings).");
        println!("  Ctrl+Alt+Q          quit and restore");

        let _tray = WindowsTray::install();

        // Publish our thread id so the settings window can post us mode changes.
        RUNTIME_TID.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);

        // If the user started us by clicking the icon, open Settings now that the
        // tray exists. The silent autostart launch leaves this flag unset.
        if SHOW_SETTINGS_ON_START.load(Ordering::SeqCst) {
            crate::tray::open_settings();
        }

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
                WM_HOTKEY => {
                    let id = message.w_param as i32;
                    if id == ID_QUIT {
                        break;
                    }
                    if let Some(action) = hotkeys.action_for_id(id) {
                        dispatch(
                            action,
                            &mut display,
                            &mut config,
                            &mut mode,
                            &mut bright_trim,
                            &mut warm_trim,
                        );
                    }
                }
                // The settings window asked for a specific mode.
                WM_APP_SET_MODE => {
                    mode = RedMode::from_index(message.w_param);
                    display.set_red_mode(mode);
                    CURRENT_MODE.store(mode.index() as u32, Ordering::SeqCst);
                    println!("Red mode: {mode:?}");
                }
                // The Settings window's Quit button asked us to shut down.
                WM_APP_QUIT => break,
                // "Restore original screen": put the screen back exactly and turn
                // the effect off so nothing is applied until the user engages again.
                WM_APP_REVERT => {
                    display.restore_original();
                    mode = RedMode::Off;
                    CURRENT_MODE.store(0, Ordering::SeqCst);
                    config = Config::load();
                    config.engaged = false;
                    config.save();
                }
                // The bindings panel is open and wants every combo, so drop ours.
                WM_APP_SUSPEND => {
                    hotkeys.unregister();
                }
                // Rebind: re-read the config, re-register hotkeys, and immediately
                // apply the current cycle so the screen matches what was just saved
                // (without waiting up to 60 s for the next scheduled tick).
                WM_APP_REBIND => {
                    hotkeys.unregister();
                    config = Config::load();
                    hotkeys.register(&config.bindings);
                    publish_hotkey_failures(&hotkeys);
                    if config.engaged {
                        apply_cycle(&mut display, &config, bright_trim, warm_trim);
                    } else {
                        // Not engaged (e.g. the user closed Settings without saving):
                        // undo any live preview so the screen returns to original.
                        display.restore_original();
                    }
                }
                WM_APP_MOUSE_BUTTON => {
                    // While the bindings panel is capturing a button, do not fire
                    // the action currently bound to it — otherwise pressing a side
                    // button to rebind it would also trigger its old action.
                    if SUPPRESS_MOUSE.load(Ordering::SeqCst) {
                        // swallow: capture happens in the settings window itself
                    } else if let Some(btn) = MouseButton::from_code(message.w_param as u32) {
                        // Find any action bound to this mouse button and fire it.
                        if let Some(&(action, _)) = config
                            .bindings
                            .entries()
                            .iter()
                            .find(|(_, t)| *t == Trigger::Mouse(btn))
                        {
                            dispatch(
                                action,
                                &mut display,
                                &mut config,
                                &mut mode,
                                &mut bright_trim,
                                &mut warm_trim,
                            );
                        }
                    }
                }
                WM_TIMER => {
                    // Skip both timers while settings is open: the settings window
                    // drives the screen via push_preview; we would clobber it.
                    if SETTINGS_OPEN.load(Ordering::SeqCst) {
                        // nothing
                    } else if message.w_param == TIMER_CYCLE {
                        // Full cycle: reload config so schedule changes land. Only
                        // drive the screen when the user has turned the effect on.
                        config = Config::load();
                        if config.engaged {
                            apply_cycle(&mut display, &config, bright_trim, warm_trim);
                        }
                    } else if message.w_param == TIMER_RAMP && config.engaged {
                        // Quick refresh: just re-push the ramp without reloading.
                        apply_cycle(&mut display, &config, bright_trim, warm_trim);
                    }
                }
                _ => {}
            }
        }

        // We are leaving the loop; forget our thread id so nothing posts to it.
        RUNTIME_TID.store(0, Ordering::SeqCst);

        // SAFETY: stop the timers, release hotkeys, and remove the mouse hook.
        unsafe {
            KillTimer(std::ptr::null_mut(), TIMER_CYCLE);
            KillTimer(std::ptr::null_mut(), TIMER_RAMP);
            UnregisterHotKey(std::ptr::null_mut(), ID_QUIT);
            let hk = MOUSE_HOOK.swap(0, Ordering::SeqCst) as Handle;
            if !hk.is_null() {
                UnhookWindowsHookEx(hk);
            }
        }
        hotkeys.unregister();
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
    /// with the running warmth and brightness nudges folded in.
    fn apply_cycle(
        display: &mut Box<dyn Display>,
        config: &Config,
        bright_trim: f32,
        warm_trim: f32,
    ) {
        // Day cycle (a multi-point curve) follows the location's sunrise/sunset via
        // the shared day_curves_for, so the runtime applies exactly what the
        // settings preview showed. Constant mode holds the single value the user
        // set and is never overridden by the location day cycle.
        let day_cycle = config.warmth.points().len() > 1;
        let day = if day_cycle {
            let (y, m, d) = local_date();
            Some(crate::config::day_curves_for(
                config.location.as_ref().map(|l| (l.latitude, l.longitude)),
                y as i32,
                m as u32,
                d as u32,
                utc_offset_hours(),
            ))
        } else {
            None
        };
        let warmth = day.as_ref().map(|(w, _)| w).unwrap_or(&config.warmth);
        let brightness = day.as_ref().map(|(_, b)| b).unwrap_or(&config.brightness);
        let mut target = target_at(warmth, brightness, local_hour());
        target.warmth_kelvin = (target.warmth_kelvin + warm_trim).clamp(WARM_MIN, WARM_MAX);
        target.brightness = (target.brightness + bright_trim).clamp(0.0, 1.0);
        display.apply(target);
        // Publish the applied values for the settings window to follow.
        CURRENT_BRIGHT.store((target.brightness * 100.0).round() as u32, Ordering::SeqCst);
        CURRENT_WARMTH.store(target.warmth_kelvin as u32, Ordering::SeqCst);

        // Trigger the transition overlay when the schedule makes a large warmth
        // shift (sunrise / sunset transitions). Skip on the very first cycle
        // (prev = 0) since that is not a transition, just the initial apply.
        let prev = PREV_CYCLE_WARMTH.swap(target.warmth_kelvin as u32, Ordering::SeqCst);
        if prev != 0 {
            let delta = target.warmth_kelvin - prev as f32;
            crate::overlay::maybe_show_transition(config, delta);
        }
    }

    /// Today's local date as (year, month, day).
    fn local_date() -> (u16, u16, u16) {
        let mut now = blank_systemtime();
        unsafe { GetLocalTime(&mut now) };
        (now.year, now.month, now.day)
    }

    /// UTC offset in fractional hours for the current local timezone.
    fn utc_offset_hours() -> f64 {
        let mut local = blank_systemtime();
        let mut utc = blank_systemtime();
        unsafe {
            GetLocalTime(&mut local);
            GetSystemTime(&mut utc);
        }
        let local_min = local.hour as f64 * 60.0 + local.minute as f64;
        let utc_min = utc.hour as f64 * 60.0 + utc.minute as f64;
        let mut diff = local_min - utc_min;
        if diff > 720.0 {
            diff -= 1440.0;
        }
        if diff < -720.0 {
            diff += 1440.0;
        }
        diff / 60.0
    }

    fn blank_systemtime() -> SystemTime {
        SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        }
    }

    /// Carry out a bound action. Red mode cycles; the brightness and warmth actions
    /// nudge the one screen brightness / warmth the settings sliders also control.
    fn dispatch(
        action: Action,
        display: &mut Box<dyn Display>,
        config: &mut Config,
        mode: &mut RedMode,
        bright_trim: &mut f32,
        warm_trim: &mut f32,
    ) {
        // Using a warmth or brightness hotkey turns the effect on if it was off, so
        // the change sticks and keeps being applied. Red mode is transient and does
        // not need this. The nudges below persist the values themselves.
        if !matches!(action, Action::ToggleRedMode) && !config.engaged {
            config.engaged = true;
            config.save();
        }
        match action {
            Action::ToggleRedMode => {
                *mode = mode.next();
                display.set_red_mode(*mode);
                CURRENT_MODE.store(mode.index() as u32, Ordering::SeqCst);
                println!("Red mode: {:?}", *mode);
            }
            Action::BrightnessUp => {
                nudge_brightness(display, config, bright_trim, *warm_trim, STEP)
            }
            Action::BrightnessDown => {
                nudge_brightness(display, config, bright_trim, *warm_trim, -STEP)
            }
            // Warmer means fewer Kelvin (more red), cooler means more.
            Action::WarmerNow => nudge_warmth(display, config, *bright_trim, warm_trim, -WARM_STEP),
            Action::CoolerNow => nudge_warmth(display, config, *bright_trim, warm_trim, WARM_STEP),
        }
    }

    /// Nudge the screen brightness. In Constant mode this edits and saves the single
    /// brightness the settings slider shows, so the keys and the slider stay in
    /// lockstep. In Day cycle mode there is no one number to move, so it rides a
    /// runtime trim on top of the curve instead.
    fn nudge_brightness(
        display: &mut Box<dyn Display>,
        config: &mut Config,
        trim: &mut f32,
        warm_trim: f32,
        step: f32,
    ) {
        if config.brightness.points().len() == 1 {
            let updated = (config.brightness.points()[0].value + step).clamp(0.0, 1.0);
            config.brightness = Curve::new(vec![(0.0, updated)]);
            config.const_bright = updated; // keep the remembered Constant value in step
            config.save();
            *trim = 0.0;
        } else {
            *trim = (*trim + step).clamp(-1.0, 1.0);
        }
        apply_cycle(display, config, *trim, warm_trim);
    }

    /// Nudge the screen warmth, the same way `nudge_brightness` handles brightness:
    /// edit-and-save in Constant mode, a runtime trim in Day cycle mode.
    fn nudge_warmth(
        display: &mut Box<dyn Display>,
        config: &mut Config,
        bright_trim: f32,
        trim: &mut f32,
        step: f32,
    ) {
        if config.warmth.points().len() == 1 {
            let updated = (config.warmth.points()[0].value + step).clamp(WARM_MIN, WARM_MAX);
            config.warmth = Curve::new(vec![(0.0, updated)]);
            config.const_warmth = updated; // keep the remembered Constant value in step
            config.save();
            *trim = 0.0;
        } else {
            *trim = (*trim + step).clamp(-(WARM_MAX - WARM_MIN), WARM_MAX - WARM_MIN);
        }
        apply_cycle(display, config, bright_trim, *trim);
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
