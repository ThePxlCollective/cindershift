//! Transition overlay: a brief calming card that fades in and out when the
//! daily curve makes a significant warmth shift. Windows only; stubs elsewhere.
//!
//! The overlay is a small layered popup — same campfire palette as the rest of
//! the app — that holds for about two seconds then fades out. A click dismisses
//! it immediately. It is rate-limited (at most once per 20 minutes) and skipped
//! entirely when the user has been idle for five minutes or more.

#[cfg(not(target_os = "windows"))]
pub fn maybe_show_transition(_config: &crate::config::Config, _warmth_delta: f32) {}

#[cfg(target_os = "windows")]
pub use windows_impl::maybe_show_transition;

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

    const WM_CREATE: u32 = 0x0001;
    const WM_DESTROY: u32 = 0x0002;
    const WM_PAINT: u32 = 0x000F;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_TIMER: u32 = 0x0113;

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const LWA_ALPHA: u32 = 0x0000_0002;

    const SW_SHOWNOACTIVATE: i32 = 4;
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
    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;

    const W_OVL: i32 = 380;
    const H_OVL: i32 = 72;
    const TIMER_ID: usize = 1;
    const TIMER_MS: u32 = 50;
    const FADE_STEP: u8 = 22;
    const ALPHA_MAX: u8 = 218;
    const HOLD_TICKS: u32 = 44; // ~2.2 s

    const PHASE_FADE_IN: u8 = 0;
    const PHASE_HOLD: u8 = 1;
    const PHASE_FADE_OUT: u8 = 2;

    const RATE_LIMIT_MS: u32 = 20 * 60 * 1000;
    const IDLE_SKIP_MS: u32 = 5 * 60 * 1000;
    /// Minimum absolute warmth shift (Kelvin) before the overlay is considered.
    pub const WARMTH_THRESHOLD: f32 = 350.0;

    const BG_TOP: (u8, u8, u8) = (20, 22, 30);
    const BG_BOTTOM: (u8, u8, u8) = (52, 30, 17);
    const TEXT: u32 = rgb(240, 231, 217);
    const EMBER: u32 = rgb(230, 126, 58);

    const fn rgb(r: u8, g: u8, b: u8) -> u32 {
        (b as u32) << 16 | (g as u32) << 8 | r as u32
    }

    // Phrases shown when warmth decreases (going warmer/more orange: sunset/evening).
    const PHRASES_WARMING: &[&str] = &[
        "Easing into evening.",
        "The day is winding down.",
        "Shifting to evening warmth.",
        "Time to wind down.",
    ];
    // Phrases shown when warmth increases (going cooler/bluer: sunrise/morning).
    const PHRASES_COOLING: &[&str] = &[
        "Morning is here.",
        "Rising with the sun.",
        "Good morning.",
        "Starting the day.",
    ];

    static LAST_SHOWN_TICK: AtomicU32 = AtomicU32::new(0);
    static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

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

    struct OverlayState {
        phrase: Vec<u16>,
        phase: u8,
        ticks: u32,
        alpha: u8,
        font: Handle,
    }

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
        fn SetWindowRgn(hwnd: HWND, rgn: Handle, redraw: BOOL) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
        fn GetLastInputInfo(info: *mut LastInputInfo) -> BOOL;
        fn DrawTextW(dc: Handle, text: *const u16, count: i32, rc: *mut Rect, format: u32) -> i32;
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
        fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, ew: i32, eh: i32) -> Handle;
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

    // ── Public entry point ───────────────────────────────────────────────────

    /// Show the transition overlay if animations are on, the rate limit allows
    /// it, and the user has been active recently. `warmth_delta` is the change
    /// in Kelvin since the last cycle tick (negative = getting warmer/more orange).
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

        let phrases = if warmth_delta < 0.0 {
            PHRASES_WARMING
        } else {
            PHRASES_COOLING
        };
        let phrase = phrases[(tick as usize) % phrases.len()].to_string();
        std::thread::spawn(move || show_overlay(phrase));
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

    fn show_overlay(phrase: String) {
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

            let font = CreateFontW(
                -18,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                wide("Segoe UI").as_ptr(),
            );

            let state = Box::new(OverlayState {
                phrase: wide(&phrase),
                phase: PHASE_FADE_IN,
                ticks: 0,
                alpha: 0,
                font,
            });
            let param = Box::into_raw(state) as *mut c_void;

            let sw = GetSystemMetrics(SM_CXSCREEN);
            let sh = GetSystemMetrics(SM_CYSCREEN);
            let wx = (sw - W_OVL) / 2;
            let wy = sh / 5;

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                wx,
                wy,
                W_OVL,
                H_OVL,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                inst,
                param,
            );

            if hwnd.is_null() {
                drop(Box::from_raw(param as *mut OverlayState));
                return;
            }

            SetWindowRgn(
                hwnd,
                CreateRoundRectRgn(0, 0, W_OVL + 1, H_OVL + 1, 18, 18),
                1,
            );
            SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);

            let mut msg: Msg = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_CREATE => {
                let cs = &*(lp as *const CreateStructW);
                let state_ptr = cs.lp_create_params as *mut OverlayState;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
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
                // Click to dismiss.
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                KillTimer(hwnd, TIMER_ID);
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;
                if !ptr.is_null() {
                    let state = Box::from_raw(ptr);
                    DeleteObject(state.font);
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    unsafe fn on_timer(hwnd: HWND) {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;
        if ptr.is_null() {
            return;
        }
        let state = &mut *ptr;

        match state.phase {
            PHASE_FADE_IN => {
                let new_alpha = state.alpha.saturating_add(FADE_STEP).min(ALPHA_MAX);
                state.alpha = new_alpha;
                SetLayeredWindowAttributes(hwnd, 0, state.alpha, LWA_ALPHA);
                if state.alpha >= ALPHA_MAX {
                    state.phase = PHASE_HOLD;
                    state.ticks = 0;
                }
            }
            PHASE_HOLD => {
                state.ticks += 1;
                if state.ticks >= HOLD_TICKS {
                    state.phase = PHASE_FADE_OUT;
                }
            }
            PHASE_FADE_OUT => {
                if state.alpha < FADE_STEP {
                    DestroyWindow(hwnd);
                } else {
                    state.alpha -= FADE_STEP;
                    SetLayeredWindowAttributes(hwnd, 0, state.alpha, LWA_ALPHA);
                }
            }
            _ => {}
        }
    }

    unsafe fn on_paint(hwnd: HWND) {
        let mut ps: PaintStruct = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const OverlayState;
        if !ptr.is_null() {
            let state = &*ptr;
            let mem_dc = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, W_OVL, H_OVL);
            let old_bmp = SelectObject(mem_dc, bmp);
            draw_card(mem_dc, state);
            BitBlt(hdc, 0, 0, W_OVL, H_OVL, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            DeleteObject(bmp);
            DeleteDC(mem_dc);
        }
        EndPaint(hwnd, &ps);
    }

    unsafe fn draw_card(dc: Handle, state: &OverlayState) {
        // Solid base to avoid any transparent gaps.
        let base = CreateSolidBrush(rgb(BG_TOP.0, BG_TOP.1, BG_TOP.2));
        FillRect(
            dc,
            &Rect {
                left: 0,
                top: 0,
                right: W_OVL,
                bottom: H_OVL,
            },
            base,
        );
        DeleteObject(base);

        // Night-sky to ember gradient.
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
                x: W_OVL,
                y: H_OVL,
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

        // Ember dot — same campfire accent as the wordmark in the settings window.
        let dot = CreateSolidBrush(EMBER);
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
        let old_brush = SelectObject(dc, dot);
        let cy = H_OVL / 2;
        Ellipse(dc, 18, cy - 5, 28, cy + 5);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(dot);

        // Phrase text.
        SetBkMode(dc, TRANSPARENT_BK);
        SetTextColor(dc, TEXT);
        SelectObject(dc, state.font);
        let mut text_rc = Rect {
            left: 36,
            top: 0,
            right: W_OVL - 12,
            bottom: H_OVL,
        };
        DrawTextW(
            dc,
            state.phrase.as_ptr(),
            -1,
            &mut text_rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
}
