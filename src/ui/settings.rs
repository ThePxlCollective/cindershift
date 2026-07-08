//! Slider-based settings window with live screen preview.
//!
//! A mode toggle picks between "Day cycle" (the screen shifts through the day on
//! its curve) and "Constant" (it holds one warmth and brightness you set). Three
//! sliders — warmth, brightness, and cursor — update live as you drag them, so
//! you see exactly what you are choosing before you commit. Save writes the day
//! curve or a flat constant depending on the mode; Cancel puts the screen back
//! the way it was when you opened the window.

use crate::config::Config;
use crate::schedule::{Curve, ScreenTarget, target_at};
use std::ffi::c_void;
use std::mem;

type Handle = *mut c_void;
type HWND   = Handle;
type HMENU  = Handle;
type HINS   = Handle;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type BOOL   = i32;

// Window messages
const WM_CREATE:  u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE:   u32 = 0x0010;
const WM_SETFONT: u32 = 0x0030;
const WM_COMMAND: u32 = 0x0111;
const WM_HSCROLL: u32 = 0x0114;

// Trackbar messages (WM_USER + N)
const TBM_GETPOS:    u32 = 0x0400;
const TBM_SETPOS:    u32 = 0x0405;
const TBM_SETRANGE:  u32 = 0x0406;
const TBM_SETLINESIZE: u32 = 0x040B;
const TBM_SETPAGESIZE: u32 = 0x0415;

// Window styles
const WS_OVERLAPPED: u32 = 0x00000000;
const WS_CAPTION:    u32 = 0x00C00000;
const WS_SYSMENU:    u32 = 0x00080000;
const WS_CHILD:      u32 = 0x40000000;
const WS_VISIBLE:    u32 = 0x10000000;
const WS_TABSTOP:    u32 = 0x00010000;
const WS_GROUP:      u32 = 0x00020000;
const SS_RIGHT:      u32 = 0x00000002;
const TBS_AUTOTICKS: u32 = 0x00000001;
const BS_AUTORADIOBUTTON: u32 = 0x00000009;

// Button check messages/state, for the mode radio buttons.
const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;
const BST_CHECKED: usize = 1;

const GWLP_USERDATA: i32 = -21;
const DEFAULT_GUI_FONT: i32 = 17;
const ICC_BAR_CLASSES:  u32 = 0x00000004;

// Control IDs
const ID_SAVE:      usize = 101;
const ID_CANCEL:    usize = 102;
const ID_SW:        usize = 103; // slider warmth
const ID_SB:        usize = 104; // slider brightness
const ID_SC:        usize = 107; // slider cursor
const ID_VW:        usize = 105; // value label warmth
const ID_VB:        usize = 106; // value label brightness
const ID_VC:        usize = 108; // value label cursor
const ID_RB_FOLLOW: usize = 109; // radio: follow the day cycle
const ID_RB_HOLD:   usize = 110; // radio: hold steady

// Slider ranges. Warmth spans from a deep candle amber up past neutral to a cool
// cast; the color math backing it is valid well beyond this either way.
const WARMTH_MIN:  i32 = 1000;
const WARMTH_MAX:  i32 = 10000;
const BRIGHT_MIN:  i32 = 1;
const BRIGHT_MAX:  i32 = 100;
const CURSOR_MIN:  i32 = 5;
const CURSOR_MAX:  i32 = 100;

struct State {
    sw: HWND,              // warmth slider
    sb: HWND,              // brightness slider
    sc: HWND,              // cursor brightness slider
    vw: HWND,              // warmth value label
    vb: HWND,              // brightness value label
    vc: HWND,              // cursor value label
    rb_follow: HWND,       // radio: follow the day cycle
    rb_hold: HWND,         // radio: hold steady
    restore: ScreenTarget, // screen values at open time, put back on cancel
    saved: bool,
    cursor_touched: bool,  // whether the cursor slider was dragged (so we restore it)
}

#[repr(C)]
struct WndClassExW {
    cb_size: u32, style: u32,
    lpfn_wnd_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
    cb_cls_extra: i32, cb_wnd_extra: i32,
    h_instance: HINS,
    h_icon: Handle, h_cursor: Handle, hbr_background: Handle,
    lpsz_menu_name: *const u16, lpsz_class_name: *const u16, h_icon_sm: Handle,
}

#[repr(C)]
struct CreateStructW {
    lp_create_params: *mut c_void, h_instance: HINS, h_menu: Handle,
    hwnd_parent: HWND, cy: i32, cx: i32, y: i32, x: i32,
    style: i32, lpsz_name: *const u16, lpsz_class: *const u16, dw_ex_style: u32,
}

#[repr(C)]
struct Rect { left: i32, top: i32, right: i32, bottom: i32 }

#[repr(C)]
struct MonitorInfo {
    cb_size:    u32,
    rc_monitor: Rect,
    rc_work:    Rect,
    dw_flags:   u32,
}

#[repr(C)]
struct Msg {
    hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM,
    time: u32, x: i32, y: i32, private: u32,
}

#[repr(C)]
struct SystemTime {
    year: u16, month: u16, dow: u16, day: u16,
    hour: u16, min: u16, sec: u16, ms: u16,
}

#[repr(C)]
struct InitCCEx { dw_size: u32, dw_icc: u32 }

#[link(name = "user32")]
#[allow(clashing_extern_declarations)]
extern "system" {
    fn RegisterClassExW(wc: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex: u32, class: *const u16, name: *const u16, style: u32,
        x: i32, y: i32, w: i32, h: i32,
        parent: HWND, menu: HMENU, inst: HINS, param: *mut c_void,
    ) -> HWND;
    fn ShowWindow(hwnd: HWND, cmd: i32) -> BOOL;
    fn EnableWindow(hwnd: HWND, enable: BOOL) -> BOOL;
    fn UpdateWindow(hwnd: HWND) -> BOOL;
    fn DefWindowProcW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    fn GetMessageW(msg: *mut Msg, hwnd: HWND, min: u32, max: u32) -> BOOL;
    fn TranslateMessage(msg: *const Msg) -> BOOL;
    fn DispatchMessageW(msg: *const Msg) -> LRESULT;
    fn PostQuitMessage(code: i32);
    fn DestroyWindow(hwnd: HWND) -> BOOL;
    fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    fn SendMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    fn SetWindowTextW(hwnd: HWND, text: *const u16) -> BOOL;
    fn AdjustWindowRectEx(rc: *mut Rect, style: u32, menu: BOOL, ex: u32) -> BOOL;
    fn MonitorFromWindow(hwnd: HWND, flags: u32) -> Handle;
    fn GetMonitorInfoW(monitor: Handle, info: *mut MonitorInfo) -> BOOL;
    fn SetWindowPos(hwnd: HWND, after: HWND, x: i32, y: i32, w: i32, h: i32, flags: u32) -> BOOL;
}

#[link(name = "gdi32")]
extern "system" {
    fn GetStockObject(obj: i32) -> Handle;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> HINS;
    fn GetLocalTime(t: *mut SystemTime);
}

#[link(name = "comctl32")]
extern "system" {
    fn InitCommonControlsEx(icc: *const InitCCEx) -> BOOL;
}

pub fn open() {
    let config = Config::load();
    let hour   = local_hour();
    let target = target_at(&config.warmth, &config.brightness, hour);
    let warmth_k    = target.warmth_kelvin.clamp(WARMTH_MIN as f32, WARMTH_MAX as f32) as i32;
    let bright_pct  = (target.brightness * 100.0).clamp(BRIGHT_MIN as f32, BRIGHT_MAX as f32) as i32;
    let cursor_pct  = (config.cursor_level * 100.0).clamp(CURSOR_MIN as f32, CURSOR_MAX as f32) as i32;
    // A curve with more than one point is a real day cycle; a single point is a
    // held-steady setting. That is how we know which mode to open in.
    let following   = (config.warmth.points().len() > 1) as i32;

    unsafe {
        InitCommonControlsEx(&InitCCEx {
            dw_size: mem::size_of::<InitCCEx>() as u32,
            dw_icc: ICC_BAR_CLASSES,
        });

        let inst  = GetModuleHandleW(std::ptr::null());
        let class = wide("CinderSettings");

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        RegisterClassExW(&WndClassExW {
            cb_size: mem::size_of::<WndClassExW>() as u32,
            style: 0,
            lpfn_wnd_proc: wnd_proc,
            cb_cls_extra: 0, cb_wnd_extra: 0,
            h_instance: inst,
            h_icon: std::ptr::null_mut(),
            h_cursor: std::ptr::null_mut(),
            hbr_background: 6 as Handle, // COLOR_WINDOW + 1
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class.as_ptr(),
            h_icon_sm: std::ptr::null_mut(),
        });

        // Size the window to a fixed 460×320 client area (extra room for the mode row).
        let mut rc = Rect { left: 0, top: 0, right: 460, bottom: 320 };
        AdjustWindowRectEx(&mut rc, style, 0, 0);
        let (ww, wh) = (rc.right - rc.left, rc.bottom - rc.top);

        // Pass the initial slider values through lpParam; WM_CREATE reads and frees them.
        let init = Box::into_raw(Box::new([warmth_k, bright_pct, cursor_pct, following]));
        // Create at the default position; we will center it on the right monitor right after.
        let hwnd = CreateWindowExW(
            0, class.as_ptr(),
            wide("Cindershift Settings").as_ptr(),
            style, i32::MIN, i32::MIN, ww, wh,
            std::ptr::null_mut(), std::ptr::null_mut(), inst,
            init as *mut c_void,
        );
        drop(Box::from_raw(init)); // WM_CREATE has already read this by now

        // Center on the monitor Windows chose for us (nearest to the foreground window).
        let monitor = MonitorFromWindow(hwnd, 2); // MONITOR_DEFAULTTONEAREST
        let mut mi: MonitorInfo = mem::zeroed();
        mi.cb_size = mem::size_of::<MonitorInfo>() as u32;
        GetMonitorInfoW(monitor, &mut mi);
        let cx = (mi.rc_work.left + mi.rc_work.right  - ww) / 2;
        let cy = (mi.rc_work.top  + mi.rc_work.bottom - wh) / 2;
        SetWindowPos(hwnd, std::ptr::null_mut(), cx, cy, 0, 0, 0x0001 | 0x0004);

        ShowWindow(hwnd, 1);
        UpdateWindow(hwnd);

        let mut msg: Msg = mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE  => on_create(hwnd, lp),
        WM_HSCROLL => { apply_preview(hwnd, lp as HWND); 0 }
        WM_COMMAND => on_command(hwnd, wp & 0xFFFF),
        WM_CLOSE   => { DestroyWindow(hwnd); 0 }
        WM_DESTROY => on_destroy(hwnd),
        _          => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn on_create(hwnd: HWND, lp: LPARAM) -> LRESULT {
    let cs   = &*(lp as *const CreateStructW);
    let init = &*(cs.lp_create_params as *const [i32; 4]);
    let warmth_k   = init[0];
    let bright_pct = init[1];
    let cursor_pct = init[2];
    let following  = init[3] != 0;

    let inst  = GetModuleHandleW(std::ptr::null());
    let font  = GetStockObject(DEFAULT_GUI_FONT);
    let child = WS_CHILD | WS_VISIBLE;
    let mk    = |id: usize| id as isize as HMENU;

    let sc  = wide("Static");
    let btc = wide("Button");
    let tbc = wide("msctls_trackbar32");

    // Helper: create a static text label with the GUI font applied.
    macro_rules! lbl {
        ($text:expr, $x:expr, $y:expr, $w:expr, $h:expr) => {{
            let h = CreateWindowExW(0, sc.as_ptr(), wide($text).as_ptr(),
                child, $x, $y, $w, $h, hwnd, std::ptr::null_mut(), inst, std::ptr::null_mut());
            SendMessageW(h, WM_SETFONT, font as usize, 1);
        }};
    }
    // Helper: create a right-aligned value label.
    macro_rules! val {
        ($id:expr, $x:expr, $y:expr, $w:expr, $h:expr) => {{
            let h = CreateWindowExW(0, sc.as_ptr(), std::ptr::null(),
                child | SS_RIGHT, $x, $y, $w, $h, hwnd, mk($id), inst, std::ptr::null_mut());
            SendMessageW(h, WM_SETFONT, font as usize, 1);
            h
        }};
    }
    // Helper: create a horizontal trackbar.
    macro_rules! slider {
        ($id:expr, $x:expr, $y:expr, $w:expr) => {
            CreateWindowExW(0, tbc.as_ptr(), std::ptr::null(),
                child | WS_TABSTOP | TBS_AUTOTICKS,
                $x, $y, $w, 32, hwnd, mk($id), inst, std::ptr::null_mut())
        };
    }
    // Helper: create a push button.
    macro_rules! btn {
        ($id:expr, $text:expr, $x:expr, $y:expr, $w:expr) => {{
            let h = CreateWindowExW(0, btc.as_ptr(), wide($text).as_ptr(),
                child | WS_TABSTOP, $x, $y, $w, 28, hwnd, mk($id), inst, std::ptr::null_mut());
            SendMessageW(h, WM_SETFONT, font as usize, 1);
        }};
    }

    // ── Mode: follow the day cycle, or hold steady ──────────────────────────────
    // Two radios. "Day cycle" leaves the day curve in charge and greys the warmth
    // and brightness sliders; "Constant" flattens the day to whatever the sliders
    // say. WS_GROUP on the first one makes them an auto-managed radio pair.
    let rb_follow = CreateWindowExW(0, btc.as_ptr(), wide("Day cycle").as_ptr(),
        child | WS_TABSTOP | WS_GROUP | BS_AUTORADIOBUTTON,
        20, 18, 200, 22, hwnd, mk(ID_RB_FOLLOW), inst, std::ptr::null_mut());
    SendMessageW(rb_follow, WM_SETFONT, font as usize, 1);
    let rb_hold = CreateWindowExW(0, btc.as_ptr(), wide("Constant").as_ptr(),
        child | WS_TABSTOP | BS_AUTORADIOBUTTON,
        240, 18, 180, 22, hwnd, mk(ID_RB_HOLD), inst, std::ptr::null_mut());
    SendMessageW(rb_hold, WM_SETFONT, font as usize, 1);
    SendMessageW(if following { rb_follow } else { rb_hold }, BM_SETCHECK, BST_CHECKED, 0);

    // ── Warmth ────────────────────────────────────────────────────────────────
    lbl!("Warmth", 20, 60, 200, 20);
    let vw = val!(ID_VW, 340, 60, 100, 20);
    let sw = slider!(ID_SW, 20, 87, 420);
    SendMessageW(sw, TBM_SETRANGE, 1,
        WARMTH_MIN as LPARAM | ((WARMTH_MAX as LPARAM) << 16));
    SendMessageW(sw, TBM_SETPOS, 1, warmth_k as LPARAM);
    SendMessageW(sw, TBM_SETLINESIZE, 0, 100);
    SendMessageW(sw, TBM_SETPAGESIZE, 0, 500);

    // ── Brightness ────────────────────────────────────────────────────────────
    lbl!("Brightness", 20, 140, 200, 20);
    let vb = val!(ID_VB, 340, 140, 100, 20);
    let sb = slider!(ID_SB, 20, 167, 420);
    SendMessageW(sb, TBM_SETRANGE, 1,
        BRIGHT_MIN as LPARAM | ((BRIGHT_MAX as LPARAM) << 16));
    SendMessageW(sb, TBM_SETPOS, 1, bright_pct as LPARAM);
    SendMessageW(sb, TBM_SETLINESIZE, 0, 1);
    SendMessageW(sb, TBM_SETPAGESIZE, 0, 10);

    // Warmth and brightness are the day curve's job when following it, so grey
    // them out; the cursor slider stays live because the cursor is independent.
    if following {
        EnableWindow(sw, 0);
        EnableWindow(sb, 0);
    }

    // ── Cursor brightness ─────────────────────────────────────────────────────
    lbl!("Cursor  (red mode)", 20, 223, 200, 20);
    let vc = val!(ID_VC, 340, 223, 100, 20);
    let sc = slider!(ID_SC, 20, 250, 420);
    SendMessageW(sc, TBM_SETRANGE, 1,
        CURSOR_MIN as LPARAM | ((CURSOR_MAX as LPARAM) << 16));
    SendMessageW(sc, TBM_SETPOS, 1, cursor_pct as LPARAM);
    SendMessageW(sc, TBM_SETLINESIZE, 0, 1);
    SendMessageW(sc, TBM_SETPAGESIZE, 0, 10);

    // ── Buttons ───────────────────────────────────────────────────────────────
    btn!(ID_SAVE,   "Save",   280, 285, 75);
    btn!(ID_CANCEL, "Cancel", 363, 285, 77);

    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(State {
        sw, sb, sc, vw, vb, vc, rb_follow, rb_hold,
        restore: ScreenTarget {
            warmth_kelvin: warmth_k as f32,
            brightness: bright_pct as f32 / 100.0,
        },
        saved: false,
        cursor_touched: false,
    })) as isize);

    apply_preview(hwnd, std::ptr::null_mut());
    0
}

unsafe fn on_command(hwnd: HWND, id: usize) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() { return 0; }
    let state = &mut *ptr;
    match id {
        // Switching modes greys or wakes the warmth/brightness sliders. When
        // following, snap them to the day curve's value for the current time so
        // the preview and labels match what the running app will actually show.
        ID_RB_FOLLOW => {
            EnableWindow(state.sw, 0);
            EnableWindow(state.sb, 0);
            let defaults = Config::default();
            let t = target_at(&defaults.warmth, &defaults.brightness, local_hour());
            let warmth_k = t.warmth_kelvin.clamp(WARMTH_MIN as f32, WARMTH_MAX as f32) as i32;
            let bright_pct = (t.brightness * 100.0).clamp(BRIGHT_MIN as f32, BRIGHT_MAX as f32) as i32;
            SendMessageW(state.sw, TBM_SETPOS, 1, warmth_k as LPARAM);
            SendMessageW(state.sb, TBM_SETPOS, 1, bright_pct as LPARAM);
            apply_preview(hwnd, std::ptr::null_mut());
        }
        ID_RB_HOLD => {
            EnableWindow(state.sw, 1);
            EnableWindow(state.sb, 1);
            apply_preview(hwnd, std::ptr::null_mut());
        }
        ID_SAVE => {
            let following = SendMessageW(state.rb_follow, BM_GETCHECK, 0, 0) as usize == BST_CHECKED;
            let cursor    = SendMessageW(state.sc, TBM_GETPOS, 0, 0) as f32 / 100.0;
            state.saved = true;
            let mut config = Config::load();
            if following {
                // Follow the day: restore the built-in multi-point day curve so the
                // cycle runs, rather than flattening it to a single held value.
                let defaults = Config::default();
                config.warmth     = defaults.warmth;
                config.brightness = defaults.brightness;
            } else {
                let warmth = SendMessageW(state.sw, TBM_GETPOS, 0, 0) as f32;
                let bright = SendMessageW(state.sb, TBM_GETPOS, 0, 0) as f32 / 100.0;
                config.warmth     = Curve::new(vec![(0.0, warmth)]);
                config.brightness = Curve::new(vec![(0.0, bright)]);
            }
            config.cursor_level = cursor;
            config.save();
            DestroyWindow(hwnd);
        }
        ID_CANCEL => { DestroyWindow(hwnd); }
        _ => {}
    }
    0
}

unsafe fn on_destroy(hwnd: HWND) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if !ptr.is_null() {
        let state = Box::from_raw(ptr);
        if !state.saved {
            crate::display::preview(state.restore);
        }
        // If we previewed the cursor, put the normal one back. The running app
        // re-applies the saved cursor brightness on its next tick if red mode is on.
        if state.cursor_touched {
            crate::display::restore_cursor();
        }
    }
    PostQuitMessage(0);
    0
}

/// Read the sliders, update the value labels next to them, and push the current
/// warmth + brightness to the screen so the preview is always live. `scrolled` is
/// the control the user just dragged (or null for a programmatic refresh); when it
/// is the cursor slider we also swap the live cursor so its brightness is visible.
unsafe fn apply_preview(hwnd: HWND, scrolled: HWND) {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() { return; }
    let state = &mut *ptr;

    let warmth = SendMessageW(state.sw, TBM_GETPOS, 0, 0) as i32;
    let bright = SendMessageW(state.sb, TBM_GETPOS, 0, 0) as i32;
    let cursor = SendMessageW(state.sc, TBM_GETPOS, 0, 0) as i32;

    SetWindowTextW(state.vw, wide(&format!("{} K", warmth)).as_ptr());
    SetWindowTextW(state.vb, wide(&format!("{}%", bright)).as_ptr());
    SetWindowTextW(state.vc, wide(&format!("{}%", cursor)).as_ptr());

    crate::display::preview(ScreenTarget {
        warmth_kelvin: warmth as f32,
        brightness: bright as f32 / 100.0,
    });

    // Only touch the cursor when its own slider moved, so the pointer does not
    // flicker while dragging warmth or brightness. Once touched, we remember to
    // put the normal cursor back when the window closes.
    if !scrolled.is_null() && scrolled == state.sc {
        state.cursor_touched = true;
        crate::display::preview_cursor(cursor as f32 / 100.0);
    }
}

fn local_hour() -> f32 {
    let mut t: SystemTime = unsafe { mem::zeroed() };
    unsafe { GetLocalTime(&mut t); }
    t.hour as f32 + t.min as f32 / 60.0
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
