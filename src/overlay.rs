//! Full-screen transition overlay that plays across every connected monitor
//! when the circadian curve makes a meaningful shift (sunrise or sunset).
//!
//! Each monitor gets its own window in its own thread. Floating particles
//! drift across the screen — warm embers for evening, cool gold sparkles for
//! morning — while a calm phrase invites the user to breathe. Clicking any
//! monitor's overlay dismisses all of them simultaneously. The whole scene
//! fades in, animates live at ~60 fps, then fades back out automatically.

#[cfg(not(target_os = "windows"))]
pub fn maybe_show_transition(_config: &crate::config::Config, _warmth_delta: f32) {}

#[cfg(not(target_os = "windows"))]
pub fn force_show_overlay() {}

#[cfg(target_os = "windows")]
pub use windows_impl::maybe_show_transition;

#[cfg(target_os = "windows")]
pub use windows_impl::force_show_overlay;

#[cfg(target_os = "windows")]
mod windows_impl {
    #![allow(clippy::upper_case_acronyms)]
    use crate::config::Config;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    type Handle = *mut c_void;
    type HWND = Handle;
    type HINS = Handle;
    type WPARAM = usize;
    type LPARAM = isize;
    type LRESULT = isize;
    type BOOL = i32;

    // ── Window messages ──────────────────────────────────────────────────────
    const WM_CREATE: u32 = 0x0001;
    const WM_DESTROY: u32 = 0x0002;
    const WM_PAINT: u32 = 0x000F;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_TIMER: u32 = 0x0113;

    // ── Window styles ────────────────────────────────────────────────────────
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const LWA_ALPHA: u32 = 0x0000_0002;
    const SW_SHOWNOACTIVATE: i32 = 4;

    // ── GDI constants ────────────────────────────────────────────────────────
    const NULL_PEN: i32 = 8;
    const GRADIENT_FILL_RECT_V: u32 = 1;
    const GWLP_USERDATA: i32 = -21;
    const SRCCOPY: u32 = 0x00CC_0020;
    const CLEARTYPE_QUALITY: u32 = 5;
    const DEFAULT_CHARSET: u32 = 1;
    const TRANSPARENT_BK: i32 = 1;
    const DT_CENTER: u32 = 0x0001;
    const DT_VCENTER: u32 = 0x0004;
    const DT_SINGLELINE: u32 = 0x0020;
    const DT_WORDBREAK: u32 = 0x0010;
    const NULL_BRUSH: i32 = 5;
    const FW_LIGHT: i32 = 300;
    const FW_NORMAL: i32 = 400;

    // ── Timing ───────────────────────────────────────────────────────────────
    const TIMER_ID: usize = 1;
    const TIMER_MS: u32 = 16; // ~60 fps
    const FADE_STEP_IN: u8 = 10; // ~17 ticks to reach ALPHA_MAX
    const FADE_STEP_OUT: u8 = 5; // ~34 ticks to fully fade (slower, calmer)
    const ALPHA_MAX: u8 = 195; // 76 % peak opacity
    const HOLD_TICKS: u32 = 380; // ~6.3 seconds of animated hold

    // ── Rate limiting ────────────────────────────────────────────────────────
    const RATE_LIMIT_MS: u32 = 20 * 60 * 1000;
    const IDLE_SKIP_MS: u32 = 5 * 60 * 1000;
    /// Minimum absolute warmth shift (K) to trigger the overlay.
    pub const WARMTH_THRESHOLD: f32 = 350.0;

    // ── Campfire palette ─────────────────────────────────────────────────────
    const BG_TOP: (u8, u8, u8) = (16, 18, 28); // deep night-sky
    const BG_BOTTOM: (u8, u8, u8) = (48, 28, 14); // warm ember horizon

    const fn rgb(r: u8, g: u8, b: u8) -> u32 {
        (b as u32) << 16 | (g as u32) << 8 | r as u32
    }
    const TEXT_MAIN: u32 = rgb(242, 234, 220);
    const TEXT_SUB: u32 = rgb(170, 155, 138);
    const EMBER: u32 = rgb(230, 126, 58);

    // ── Phrases ──────────────────────────────────────────────────────────────
    const PHRASES_WARMING: &[&str] = &[
        "Evening is here.\nLet the day go.",
        "The light is shifting.\nTime to ease in.",
        "Sunset.\nBreathe out.",
        "The day is winding down.\nYou can rest now.",
    ];
    const PHRASES_COOLING: &[&str] = &[
        "Morning is here.\nA new beginning.",
        "The sun is rising.\nStart gently.",
        "Good morning.\nTake it slow.",
        "Dawn.\nBreathe in.",
    ];

    // ── Shared dismiss signal (any monitor click dismisses all) ──────────────
    static OVERLAY_DISMISSED: AtomicBool = AtomicBool::new(false);
    static LAST_SHOWN_TICK: AtomicU32 = AtomicU32::new(0);
    static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

    // ── Particle system ──────────────────────────────────────────────────────
    const PARTICLE_COUNT: usize = 72;

    struct Particle {
        x: f32,
        y: f32,
        vx: f32,
        vy: f32,
        life: f32, // 1.0 = fresh, 0.0 = dead → respawn
        size: f32, // radius in pixels
        hue: f32,  // 0.0 = warm-red/ember, 1.0 = cool-gold/white
    }

    fn lcg_next(rng: &mut u64) -> f32 {
        *rng = rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((*rng >> 33) as f32) / (u32::MAX as f32)
    }

    fn lerp_byte(a: u8, b: u8, t: f32) -> u8 {
        (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)) as u8
    }

    fn respawn(p: &mut Particle, rng: &mut u64, w: i32, h: i32, warming: bool) {
        p.x = lcg_next(rng) * w as f32;
        if warming {
            // Embers: spawn at bottom, drift upward
            p.y = h as f32 + lcg_next(rng) * 40.0;
            p.vy = -(0.3 + lcg_next(rng) * 0.8);
        } else {
            // Sparkles: spawn at top, drift downward
            p.y = -(lcg_next(rng) * 40.0);
            p.vy = 0.3 + lcg_next(rng) * 0.7;
        }
        p.vx = (lcg_next(rng) - 0.5) * 0.5;
        p.life = 0.65 + lcg_next(rng) * 0.35;
        p.size = 1.0 + lcg_next(rng) * 2.8;
        p.hue = lcg_next(rng);
    }

    // ── Win32 structs ────────────────────────────────────────────────────────
    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: HINS,
        h_icon: Handle,
        h_cursor: Handle,
        hbr_background: Handle,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: Handle,
    }

    #[repr(C)]
    struct CreateStructW {
        lp_create_params: *mut c_void,
        h_instance: HINS,
        h_menu: Handle,
        hwnd_parent: HWND,
        cy: i32,
        cx: i32,
        y: i32,
        x: i32,
        style: i32,
        lpsz_name: *const u16,
        lpsz_class: *const u16,
        dw_ex_style: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct PaintStruct {
        hdc: Handle,
        erase: BOOL,
        rc: Rect,
        restore: BOOL,
        inc_update: BOOL,
        reserved: [u8; 32],
    }

    #[repr(C)]
    struct TriVertex {
        x: i32,
        y: i32,
        red: u16,
        green: u16,
        blue: u16,
        alpha: u16,
    }

    #[repr(C)]
    struct GradientRect {
        upper_left: u32,
        lower_right: u32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: HWND,
        message: u32,
        wp: WPARAM,
        lp: LPARAM,
        time: u32,
        x: i32,
        y: i32,
        private: u32,
    }

    #[repr(C)]
    struct LastInputInfo {
        cb_size: u32,
        dw_time: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct GdiPoint {
        x: i32,
        y: i32,
    }

    // ── Overlay state (heap-allocated, stored in GWLP_USERDATA) ─────────────
    struct OverlayState {
        phrase: Vec<u16>,
        sub_phrase: Vec<u16>,
        phase: u8,
        ticks: u32,
        alpha: u8,
        font_large: Handle,
        font_sub: Handle,
        particles: Vec<Particle>,
        rng: u64,
        is_warming: bool,
        win_w: i32,
        win_h: i32,
    }

    const PHASE_FADE_IN: u8 = 0;
    const PHASE_HOLD: u8 = 1;
    const PHASE_FADE_OUT: u8 = 2;

    // ── Win32 externs ────────────────────────────────────────────────────────
    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(wc: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: HWND,
            menu: Handle,
            inst: HINS,
            param: *mut c_void,
        ) -> HWND;
        fn ShowWindow(hwnd: HWND, cmd: i32) -> BOOL;
        fn DestroyWindow(hwnd: HWND) -> BOOL;
        fn DefWindowProcW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
        fn GetMessageW(msg: *mut Msg, hwnd: HWND, min: u32, max: u32) -> BOOL;
        fn TranslateMessage(msg: *const Msg) -> BOOL;
        fn DispatchMessageW(msg: *const Msg) -> LRESULT;
        fn PostQuitMessage(code: i32);
        fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize;
        fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
        fn SetLayeredWindowAttributes(hwnd: HWND, key: u32, alpha: u8, flags: u32) -> BOOL;
        fn SetTimer(hwnd: HWND, id: usize, ms: u32, cb: *const c_void) -> usize;
        fn KillTimer(hwnd: HWND, id: usize) -> BOOL;
        fn BeginPaint(hwnd: HWND, ps: *mut PaintStruct) -> Handle;
        fn EndPaint(hwnd: HWND, ps: *const PaintStruct) -> BOOL;
        fn GetLastInputInfo(info: *mut LastInputInfo) -> BOOL;
        fn DrawTextW(dc: Handle, text: *const u16, count: i32, rc: *mut Rect, fmt: u32) -> i32;
        fn EnumDisplayMonitors(
            hdc: Handle,
            clip: *const Rect,
            callback: unsafe extern "system" fn(Handle, Handle, *const Rect, isize) -> BOOL,
            data: isize,
        ) -> BOOL;
        fn InvalidateRect(hwnd: HWND, rc: *const Rect, erase: BOOL) -> BOOL;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(dc: Handle) -> Handle;
        fn CreateCompatibleBitmap(dc: Handle, w: i32, h: i32) -> Handle;
        fn SelectObject(dc: Handle, obj: Handle) -> Handle;
        fn DeleteObject(obj: Handle) -> BOOL;
        fn DeleteDC(dc: Handle) -> BOOL;
        fn BitBlt(
            dst: Handle,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            src: Handle,
            sx: i32,
            sy: i32,
            rop: u32,
        ) -> BOOL;
        fn CreateSolidBrush(color: u32) -> Handle;
        fn FillRect(dc: Handle, rc: *const Rect, brush: Handle) -> i32;
        fn GetStockObject(obj: i32) -> Handle;
        fn Ellipse(dc: Handle, l: i32, t: i32, r: i32, b: i32) -> BOOL;
        fn SetBkMode(dc: Handle, mode: i32) -> i32;
        fn SetTextColor(dc: Handle, color: u32) -> u32;
        fn CreateFontW(
            h: i32,
            w: i32,
            esc: i32,
            orient: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike: u32,
            charset: u32,
            out_prec: u32,
            clip_prec: u32,
            quality: u32,
            pitch: u32,
            face: *const u16,
        ) -> Handle;
        fn Polygon(dc: Handle, pts: *const GdiPoint, count: i32) -> BOOL;
    }

    #[link(name = "msimg32")]
    extern "system" {
        fn GradientFill(
            dc: Handle,
            vertex: *const TriVertex,
            n_vertex: u32,
            mesh: *const c_void,
            n_mesh: u32,
            mode: u32,
        ) -> BOOL;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> HINS;
        fn GetTickCount() -> u32;
    }

    // ── Monitor enumeration callback ─────────────────────────────────────────
    unsafe extern "system" fn collect_monitor(
        _hmonitor: Handle,
        _hdc: Handle,
        lprect: *const Rect,
        data: isize,
    ) -> BOOL {
        if !lprect.is_null() {
            let vec = &mut *(data as *mut Vec<Rect>);
            vec.push(*lprect);
        }
        1
    }

    // ── Public entry point ───────────────────────────────────────────────────
    pub fn maybe_show_transition(config: &Config, warmth_delta: f32) {
        if !config.animations {
            return;
        }
        if warmth_delta.abs() < WARMTH_THRESHOLD {
            return;
        }

        let tick = unsafe { GetTickCount() };
        let last = LAST_SHOWN_TICK.load(Ordering::SeqCst);
        if last != 0 && tick.wrapping_sub(last) < RATE_LIMIT_MS {
            return;
        }
        if is_idle() {
            return;
        }

        LAST_SHOWN_TICK.store(tick, Ordering::SeqCst);
        OVERLAY_DISMISSED.store(false, Ordering::SeqCst);

        let is_warming = warmth_delta < 0.0; // negative delta = getting warmer = sunset
        let phrases = if is_warming {
            PHRASES_WARMING
        } else {
            PHRASES_COOLING
        };
        let phrase = phrases[(tick as usize) % phrases.len()].to_string();

        // Enumerate every connected monitor and spawn one overlay per display.
        let mut monitors: Vec<Rect> = Vec::new();
        unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                collect_monitor,
                &mut monitors as *mut _ as isize,
            );
        }

        // Fall back to primary screen if enumeration returns nothing.
        if monitors.is_empty() {
            monitors.push(Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            });
        }

        for mrc in monitors {
            let ph = phrase.clone();
            std::thread::spawn(move || show_overlay(ph, is_warming, mrc));
        }
    }

    /// Trigger the sunset animation immediately on all monitors, bypassing the
    /// rate limit, idle check, and warmth threshold. Used by the tray menu.
    pub fn force_show_overlay() {
        LAST_SHOWN_TICK.store(0, Ordering::SeqCst);
        OVERLAY_DISMISSED.store(false, Ordering::SeqCst);

        let tick = unsafe { GetTickCount() };
        let phrase = PHRASES_WARMING[(tick as usize) % PHRASES_WARMING.len()].to_string();

        let mut monitors: Vec<Rect> = Vec::new();
        unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                collect_monitor,
                &mut monitors as *mut _ as isize,
            );
        }
        if monitors.is_empty() {
            monitors.push(Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            });
        }
        LAST_SHOWN_TICK.store(tick, Ordering::SeqCst);
        for mrc in monitors {
            let ph = phrase.clone();
            std::thread::spawn(move || show_overlay(ph, true, mrc));
        }
    }

    fn is_idle() -> bool {
        let mut lii = LastInputInfo {
            cb_size: 8,
            dw_time: 0,
        };
        unsafe { GetLastInputInfo(&mut lii) };
        let now = unsafe { GetTickCount() };
        now.wrapping_sub(lii.dw_time) > IDLE_SKIP_MS
    }

    // ── Per-monitor overlay window ───────────────────────────────────────────
    fn show_overlay(phrase: String, is_warming: bool, mrc: Rect) {
        let win_w = mrc.right - mrc.left;
        let win_h = mrc.bottom - mrc.top;

        // Split phrase on '\n' into main line + subtitle.
        let (main_text, sub_text) = match phrase.find('\n') {
            Some(pos) => (phrase[..pos].to_string(), phrase[pos + 1..].to_string()),
            None => (phrase.clone(), String::new()),
        };

        unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            let class = wide("CinderOverlay");

            if !CLASS_REGISTERED.swap(true, Ordering::SeqCst) {
                RegisterClassExW(&WndClassExW {
                    cb_size: std::mem::size_of::<WndClassExW>() as u32,
                    style: 0,
                    lpfn_wnd_proc: wnd_proc,
                    cb_cls_extra: 0,
                    cb_wnd_extra: 0,
                    h_instance: inst,
                    h_icon: std::ptr::null_mut(),
                    h_cursor: std::ptr::null_mut(),
                    hbr_background: std::ptr::null_mut(),
                    lpsz_menu_name: std::ptr::null(),
                    lpsz_class_name: class.as_ptr(),
                    h_icon_sm: std::ptr::null_mut(),
                });
            }

            // Font sizes scale with monitor height so the text is readable on
            // any resolution (target ~3.5 % and ~1.8 % of screen height).
            let font_h_large = -(win_h * 35 / 1000).max(24);
            let font_h_sub = -(win_h * 18 / 1000).max(14);

            let mkfont = |h: i32, weight: i32| {
                CreateFontW(
                    h,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    0,
                    0,
                    CLEARTYPE_QUALITY,
                    0,
                    wide("Segoe UI").as_ptr(),
                )
            };

            // Initialise particle system.
            let seed =
                GetTickCount() as u64 ^ ((&phrase as *const _ as u64).wrapping_mul(0xDEAD_CAFE));
            let mut rng = seed ^ 0x9E37_79B9_7F4A_7C15;
            let mut particles: Vec<Particle> = Vec::with_capacity(PARTICLE_COUNT);
            for _ in 0..PARTICLE_COUNT {
                let mut p = Particle {
                    x: 0.0,
                    y: 0.0,
                    vx: 0.0,
                    vy: 0.0,
                    life: 0.0,
                    size: 1.5,
                    hue: 0.0,
                };
                respawn(&mut p, &mut rng, win_w, win_h, is_warming);
                // Scatter initial positions so the first frame isn't empty.
                p.y = lcg_next(&mut rng) * win_h as f32;
                p.life = lcg_next(&mut rng) * 0.9;
                particles.push(p);
            }

            let state = Box::new(OverlayState {
                phrase: wide(&main_text),
                sub_phrase: wide(&sub_text),
                phase: PHASE_FADE_IN,
                ticks: 0,
                alpha: 0,
                font_large: mkfont(font_h_large, FW_LIGHT),
                font_sub: mkfont(font_h_sub, FW_NORMAL),
                particles,
                rng,
                is_warming,
                win_w,
                win_h,
            });
            let param = Box::into_raw(state) as *mut c_void;

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                mrc.left,
                mrc.top,
                win_w,
                win_h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                inst,
                param,
            );

            if hwnd.is_null() {
                drop(Box::from_raw(param as *mut OverlayState));
                return;
            }

            SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);

            let mut msg: Msg = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    // ── Window procedure ─────────────────────────────────────────────────────
    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_CREATE => {
                let cs = &*(lp as *const CreateStructW);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lp_create_params as isize);
                SetTimer(hwnd, TIMER_ID, TIMER_MS, std::ptr::null());
                0
            }
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                on_paint(hwnd);
                0
            }
            WM_TIMER => {
                on_timer(hwnd);
                0
            }
            WM_LBUTTONDOWN => {
                // A click dismisses every monitor's overlay at once.
                OVERLAY_DISMISSED.store(true, Ordering::SeqCst);
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                KillTimer(hwnd, TIMER_ID);
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;
                if !ptr.is_null() {
                    let s = Box::from_raw(ptr);
                    DeleteObject(s.font_large);
                    DeleteObject(s.font_sub);
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    // ── Timer: update particles and drive fade phases ─────────────────────────
    unsafe fn on_timer(hwnd: HWND) {
        // Any monitor overlay was clicked — dismiss this one too.
        if OVERLAY_DISMISSED.load(Ordering::SeqCst) {
            DestroyWindow(hwnd);
            return;
        }

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;
        if ptr.is_null() {
            return;
        }
        let s = &mut *ptr;

        // Update particles.
        for p in &mut s.particles {
            p.x += p.vx;
            p.y += p.vy;
            p.life -= 0.005 + lcg_next(&mut s.rng) * 0.003;
            // Gentle horizontal wobble.
            p.vx += (lcg_next(&mut s.rng) - 0.5) * 0.04;
            p.vx = p.vx.clamp(-0.9, 0.9);

            let off_screen = if s.is_warming {
                p.y < -20.0
            } else {
                p.y > s.win_h as f32 + 20.0
            };
            if p.life <= 0.0 || off_screen {
                respawn(p, &mut s.rng, s.win_w, s.win_h, s.is_warming);
            }
        }

        // Drive fade phases.
        match s.phase {
            PHASE_FADE_IN => {
                let new_a = s.alpha.saturating_add(FADE_STEP_IN).min(ALPHA_MAX);
                s.alpha = new_a;
                SetLayeredWindowAttributes(hwnd, 0, s.alpha, LWA_ALPHA);
                if s.alpha >= ALPHA_MAX {
                    s.phase = PHASE_HOLD;
                    s.ticks = 0;
                }
            }
            PHASE_HOLD => {
                s.ticks += 1;
                if s.ticks >= HOLD_TICKS {
                    s.phase = PHASE_FADE_OUT;
                }
            }
            PHASE_FADE_OUT => {
                if s.alpha < FADE_STEP_OUT {
                    DestroyWindow(hwnd);
                    return;
                }
                s.alpha -= FADE_STEP_OUT;
                SetLayeredWindowAttributes(hwnd, 0, s.alpha, LWA_ALPHA);
            }
            _ => {}
        }

        InvalidateRect(hwnd, std::ptr::null(), 0);
    }

    // ── Painting ──────────────────────────────────────────────────────────────
    unsafe fn on_paint(hwnd: HWND) {
        let mut ps: PaintStruct = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const OverlayState;
        if !ptr.is_null() {
            let s = &*ptr;
            let mem_dc = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, s.win_w, s.win_h);
            let old = SelectObject(mem_dc, bmp);
            draw_frame(mem_dc, s);
            BitBlt(hdc, 0, 0, s.win_w, s.win_h, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old);
            DeleteObject(bmp);
            DeleteDC(mem_dc);
        }
        EndPaint(hwnd, &ps);
    }

    unsafe fn draw_frame(dc: Handle, s: &OverlayState) {
        let w = s.win_w;
        let h = s.win_h;

        // ── Background gradient ───────────────────────────────────────────
        let base = CreateSolidBrush(rgb(BG_TOP.0, BG_TOP.1, BG_TOP.2));
        FillRect(
            dc,
            &Rect {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            },
            base,
        );
        DeleteObject(base);

        let verts = [
            TriVertex {
                x: 0,
                y: 0,
                red: (BG_TOP.0 as u16) << 8,
                green: (BG_TOP.1 as u16) << 8,
                blue: (BG_TOP.2 as u16) << 8,
                alpha: 0,
            },
            TriVertex {
                x: w,
                y: h,
                red: (BG_BOTTOM.0 as u16) << 8,
                green: (BG_BOTTOM.1 as u16) << 8,
                blue: (BG_BOTTOM.2 as u16) << 8,
                alpha: 0,
            },
        ];
        let mesh = GradientRect {
            upper_left: 0,
            lower_right: 1,
        };
        GradientFill(
            dc,
            verts.as_ptr(),
            2,
            &mesh as *const _ as *const c_void,
            1,
            GRADIENT_FILL_RECT_V,
        );

        // ── Mountain silhouettes ──────────────────────────────────────────
        draw_mountains(dc, w, h);

        // ── Particles ─────────────────────────────────────────────────────
        draw_particles(dc, s, w, h);

        // ── Centered text block ───────────────────────────────────────────
        draw_text_block(dc, s, w, h);
    }

    // Two-layer mountain range that fills the bottom fifth of the overlay.
    unsafe fn draw_mountains(dc: Handle, w: i32, h: i32) {
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));

        // Far range: lighter, peaks 10–22 % from the bottom.
        {
            let rel: &[(f32, f32)] = &[
                (0.0, 1.0),
                (0.0, 0.90),
                (0.06, 0.83),
                (0.13, 0.78),
                (0.20, 0.84),
                (0.28, 0.76),
                (0.36, 0.81),
                (0.44, 0.73),
                (0.52, 0.79),
                (0.60, 0.84),
                (0.68, 0.77),
                (0.76, 0.82),
                (0.84, 0.87),
                (0.92, 0.90),
                (1.0, 0.92),
                (1.0, 1.0),
            ];
            let pts: Vec<GdiPoint> = rel
                .iter()
                .map(|&(rx, ry)| GdiPoint {
                    x: (rx * w as f32) as i32,
                    y: (ry * h as f32) as i32,
                })
                .collect();
            let br = CreateSolidBrush(rgb(22, 26, 42));
            let old_br = SelectObject(dc, br);
            Polygon(dc, pts.as_ptr(), pts.len() as i32);
            SelectObject(dc, old_br);
            DeleteObject(br);
        }

        // Near range: darker, peaks 4–16 % from the bottom.
        {
            let rel: &[(f32, f32)] = &[
                (0.0, 1.0),
                (0.0, 0.96),
                (0.07, 0.92),
                (0.15, 0.87),
                (0.23, 0.93),
                (0.31, 0.85),
                (0.39, 0.90),
                (0.48, 0.84),
                (0.57, 0.89),
                (0.65, 0.85),
                (0.74, 0.91),
                (0.83, 0.88),
                (0.91, 0.94),
                (1.0, 0.97),
                (1.0, 1.0),
            ];
            let pts: Vec<GdiPoint> = rel
                .iter()
                .map(|&(rx, ry)| GdiPoint {
                    x: (rx * w as f32) as i32,
                    y: (ry * h as f32) as i32,
                })
                .collect();
            let br = CreateSolidBrush(rgb(13, 15, 24));
            let old_br = SelectObject(dc, br);
            Polygon(dc, pts.as_ptr(), pts.len() as i32);
            SelectObject(dc, old_br);
            DeleteObject(br);
        }

        SelectObject(dc, old_pen);
    }

    // Particles blended with the approximate background colour at their y
    // position so they fade out naturally as their life decreases.
    unsafe fn draw_particles(dc: Handle, s: &OverlayState, _w: i32, h: i32) {
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));

        for p in &s.particles {
            if p.life <= 0.03 {
                continue;
            }

            // Particle colour: embers are red-orange→amber; sparkles are gold→pale-blue.
            let (er, eg, eb) = if s.is_warming {
                (255u8, lerp_byte(55, 185, p.hue), lerp_byte(10, 40, p.hue))
            } else {
                (
                    lerp_byte(220, 180, p.hue),
                    lerp_byte(210, 230, p.hue),
                    lerp_byte(90, 255, p.hue),
                )
            };

            // Approximate overlay background at this y for blending.
            let t_bg = (p.y / h as f32).clamp(0.0, 1.0);
            let bg_r = lerp_byte(BG_TOP.0, BG_BOTTOM.0, t_bg);
            let bg_g = lerp_byte(BG_TOP.1, BG_BOTTOM.1, t_bg);
            let bg_b = lerp_byte(BG_TOP.2, BG_BOTTOM.2, t_bg);

            let a = p.life.clamp(0.0, 1.0);
            let col = rgb(
                lerp_byte(bg_r, er, a),
                lerp_byte(bg_g, eg, a),
                lerp_byte(bg_b, eb, a),
            );

            let r = ((p.size * p.life).max(0.5) as i32).max(1);
            let cx = p.x as i32;
            let cy = p.y as i32;

            let br = CreateSolidBrush(col);
            let old_br = SelectObject(dc, br);
            Ellipse(dc, cx - r, cy - r, cx + r + 1, cy + r + 1);
            SelectObject(dc, old_br);
            DeleteObject(br);
        }

        SelectObject(dc, old_pen);
    }

    // Main phrase + sub-phrase centred in the upper-centre of the overlay.
    unsafe fn draw_text_block(dc: Handle, s: &OverlayState, w: i32, h: i32) {
        SetBkMode(dc, TRANSPARENT_BK);

        // Ember accent dot — a small circle to the left of the phrase.
        let text_cx = w / 2;
        let text_cy = h * 38 / 100; // centre of text block at 38 % from top

        // Dot
        let dot_r = (h * 5 / 1000).max(4);
        let dot_cx = text_cx - w * 14 / 100;
        let dot_cy = text_cy - (h * 17 / 1000).max(10);
        let dot_br = CreateSolidBrush(EMBER);
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
        let old_br = SelectObject(dc, dot_br);
        Ellipse(
            dc,
            dot_cx - dot_r,
            dot_cy - dot_r,
            dot_cx + dot_r,
            dot_cy + dot_r,
        );
        SelectObject(dc, old_br);
        SelectObject(dc, old_pen);
        DeleteObject(dot_br);

        // Main phrase
        let pad_x = w / 8;
        let line_h = (h * 42 / 1000).max(28);
        let mut rc_main = Rect {
            left: pad_x,
            top: text_cy - line_h * 2,
            right: w - pad_x,
            bottom: text_cy + line_h,
        };
        SelectObject(dc, s.font_large);
        SetTextColor(dc, TEXT_MAIN);
        DrawTextW(
            dc,
            s.phrase.as_ptr(),
            -1,
            &mut rc_main,
            DT_CENTER | DT_WORDBREAK,
        );

        // Sub-phrase
        if s.sub_phrase.len() > 1 {
            let gap = (h * 12 / 1000).max(8);
            let mut rc_sub = Rect {
                left: pad_x,
                top: rc_main.bottom + gap,
                right: w - pad_x,
                bottom: rc_main.bottom + gap + (h * 30 / 1000).max(20),
            };
            SelectObject(dc, s.font_sub);
            SetTextColor(dc, TEXT_SUB);
            DrawTextW(
                dc,
                s.sub_phrase.as_ptr(),
                -1,
                &mut rc_sub,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER,
            );
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
}
