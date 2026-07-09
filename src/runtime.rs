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
pub use windows::{
    current_bright, current_red_mode, current_warmth, request_rebind, request_red_mode,
    request_suspend_hotkeys, reset, run, runtime_running,
};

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
pub fn current_red_mode() -> usize {
    0
}

/// The running app's current screen brightness (percent) and warmth (Kelvin), and
/// whether it is running at all. Used by the settings window to stay in sync with
/// the hotkeys. All no-ops off Windows.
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

/// Suspend the global hotkeys so the bindings panel can capture any combo. No-op
/// off Windows or when nothing is running.
#[cfg(not(target_os = "windows"))]
pub fn request_suspend_hotkeys() {}

/// Re-read the config and re-register the hotkeys. No-op off Windows or idle.
#[cfg(not(target_os = "windows"))]
pub fn request_rebind() {}

#[cfg(target_os = "windows")]
mod windows {
    use crate::config::Config;
    use crate::display::{self, Display};
    use crate::hotkeys::{Action, MouseButton, Trigger};
    use crate::redmode::RedMode;
    use crate::schedule::{location_curves, target_at, Curve};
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

    // Private messages the settings window posts to the run loop. WM_APP is the
    // base for app-defined messages. SET_MODE carries a RedMode index in WPARAM;
    // SUSPEND drops the hotkeys so the bindings panel can capture any combo;
    // REBIND re-reads the config and re-registers them.
    // MOUSE_BUTTON carries a MouseButton::code() in WPARAM, posted by the hook.
    const WM_APP_SET_MODE: u32 = 0x8000 + 1;
    const WM_APP_SUSPEND: u32 = 0x8000 + 2;
    const WM_APP_REBIND: u32 = 0x8000 + 3;
    const WM_APP_MOUSE_BUTTON: u32 = 0x8000 + 4;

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

    // Quit is a fixed built-in hotkey (Ctrl+Alt+Q), not rebindable, so there is
    // always a way out. The rebindable action hotkeys get ids from BIND_ID_BASE up.
    const ID_QUIT: i32 = 1;
    const BIND_ID_BASE: i32 = 100;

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
        fn UnregisterHotKey(window: Handle, id: i32) -> i32;
        fn GetMessageW(message: *mut Message, window: Handle, min: u32, max: u32) -> i32;
        fn TranslateMessage(message: *const Message) -> i32;
        fn DispatchMessageW(message: *const Message) -> isize;
        fn SetTimer(window: Handle, id: usize, elapse: u32, callback: *const c_void) -> usize;
        fn KillTimer(window: Handle, id: usize) -> i32;
        fn PostThreadMessageW(id: u32, msg: u32, w_param: usize, l_param: isize) -> i32;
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
        let mut hotkeys = register_bindings(&config);

        // Running nudges from the brightness and warmth hotkeys, folded into the
        // screen on top of the curve. These are the *same* warmth and brightness
        // the settings sliders control, so the keys and the sliders always agree.
        let mut bright_trim: f32 = 0.0;
        let mut warm_trim: f32 = 0.0;

        // Set the screen for right now, then keep it current on a one minute timer.
        apply_cycle(&mut display, &config, bright_trim, warm_trim);
        // SAFETY: a thread timer that posts WM_TIMER onto this queue every minute.
        let timer = unsafe { SetTimer(std::ptr::null_mut(), 0, CYCLE_MS, std::ptr::null()) };

        // Low-level mouse hook to receive side/middle button events for bindings.
        let hook =
            unsafe { SetWindowsHookExW(WH_MOUSE_LL, mouse_hook_proc, std::ptr::null_mut(), 0) };
        MOUSE_HOOK.store(hook as usize, Ordering::SeqCst);

        println!("Cindershift is running. Warmth and brightness follow the time of day.");
        println!("Shortcuts are set in the bindings panel (the gear in Settings).");
        println!("  Ctrl+Alt+Q          quit and restore");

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
                WM_HOTKEY => {
                    let id = message.w_param as i32;
                    if id == ID_QUIT {
                        break;
                    }
                    if let Some(&(_, action)) = hotkeys.iter().find(|(i, _)| *i == id) {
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
                // The bindings panel is open and wants every combo, so drop ours.
                WM_APP_SUSPEND => {
                    unregister_bindings(&hotkeys);
                    hotkeys.clear();
                }
                // Rebind: re-read the config and re-register from it.
                WM_APP_REBIND => {
                    unregister_bindings(&hotkeys);
                    config = Config::load();
                    hotkeys = register_bindings(&config);
                }
                WM_APP_MOUSE_BUTTON => {
                    if let Some(btn) = MouseButton::from_code(message.w_param as u32) {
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
                    config = Config::load();
                    apply_cycle(&mut display, &config, bright_trim, warm_trim);
                }
                _ => {}
            }
        }

        // We are leaving the loop; forget our thread id so nothing posts to it.
        RUNTIME_TID.store(0, Ordering::SeqCst);

        // SAFETY: stop the timer, release hotkeys, and remove the mouse hook.
        unsafe {
            KillTimer(std::ptr::null_mut(), timer);
            UnregisterHotKey(std::ptr::null_mut(), ID_QUIT);
            let hk = MOUSE_HOOK.swap(0, Ordering::SeqCst) as Handle;
            if !hk.is_null() {
                UnhookWindowsHookEx(hk);
            }
        }
        unregister_bindings(&hotkeys);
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
        let loc = location_sun_curves(config);
        let warmth = loc.as_ref().map(|(w, _)| w).unwrap_or(&config.warmth);
        let brightness = loc.as_ref().map(|(_, b)| b).unwrap_or(&config.brightness);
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

    /// Compute warmth and brightness curves from the config's location and today's
    /// sun times. Returns None when no location is set or on polar day/night.
    fn location_sun_curves(config: &Config) -> Option<(Curve, Curve)> {
        let loc = config.location.as_ref()?;
        let (y, m, d) = local_date();
        let jd = crate::sun::to_julian_day(y as i32, m as u32, d as u32);
        let times = crate::sun::sun_times(loc.latitude, loc.longitude, jd);
        let offset = utc_offset_hours();
        let rise_h = (times.sunrise_utc? + offset).rem_euclid(24.0) as f32;
        let set_h = (times.sunset_utc? + offset).rem_euclid(24.0) as f32;
        Some(location_curves(rise_h, set_h))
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

    /// Register a global hotkey for each key-bound action, returning the id→action
    /// map so the run loop can tell which action a hotkey message stands for.
    /// Mouse-bound actions are handled by the low-level hook, not registered here.
    fn register_bindings(config: &Config) -> Vec<(i32, Action)> {
        let mut map = Vec::new();
        for (offset, (action, trigger)) in config.bindings.entries().iter().enumerate() {
            let Trigger::Key(combo) = trigger else {
                continue; // mouse bindings go through the hook
            };
            let id = BIND_ID_BASE + offset as i32;
            // SAFETY: registering a global hotkey against this thread's queue.
            let ok = unsafe {
                RegisterHotKey(
                    std::ptr::null_mut(),
                    id,
                    combo.register_modifiers(),
                    combo.vk,
                ) != 0
            };
            if ok {
                map.push((id, *action));
            }
        }
        map
    }

    /// Release the hotkeys in a map built by `register_bindings`.
    fn unregister_bindings(map: &[(i32, Action)]) {
        for (id, _) in map {
            // SAFETY: releasing a hotkey we registered on this thread.
            unsafe { UnregisterHotKey(std::ptr::null_mut(), *id) };
        }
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
