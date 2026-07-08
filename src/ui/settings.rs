//! Slider-based settings window with live screen preview.
//!
//! Two sliders — warmth (color temperature) and brightness — update the screen
//! in real time as you drag them, so you always see exactly what you are
//! choosing before you commit. Save writes the values as a flat all-day curve.
//! Cancel puts the screen back the way it was when you opened the window.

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
const SS_RIGHT:      u32 = 0x00000002;
const TBS_AUTOTICKS: u32 = 0x00000001;

const GWLP_USERDATA: i32 = -21;
const DEFAULT_GUI_FONT: i32 = 17;
const ICC_BAR_CLASSES:  u32 = 0x00000004;

// Control IDs
const ID_SAVE:   usize = 101;
const ID_CANCEL: usize = 102;
const ID_SW:     usize = 103; // slider warmth
const ID_SB:     usize = 104; // slider brightness
const ID_SC:     usize = 107; // slider cursor
const ID_VW:     usize = 105; // value label warmth
const ID_VB:     usize = 106; // value label brightness
const ID_VC:     usize = 108; // value label cursor

// Slider ranges
const WARMTH_MIN:  i32 = 1800;
const WARMTH_MAX:  i32 = 6500;
const BRIGHT_MIN:  i32 = 5;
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
    restore: ScreenTarget, // screen values at open time, put back on cancel
    saved: bool,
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

        // Size the window to a fixed 460×280 client area.
        let mut rc = Rect { left: 0, top: 0, right: 460, bottom: 280 };
        AdjustWindowRectEx(&mut rc, style, 0, 0);
        let (ww, wh) = (rc.right - rc.left, rc.bottom - rc.top);

        // Pass the initial slider values through lpParam; WM_CREATE reads and frees them.
        let init = Box::into_raw(Box::new([warmth_k, bright_pct, cursor_pct]));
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
        WM_HSCROLL => { apply_preview(hwnd); 0 }
        WM_COMMAND => on_command(hwnd, wp & 0xFFFF),
        WM_CLOSE   => { DestroyWindow(hwnd); 0 }
        WM_DESTROY => on_destroy(hwnd),
        _          => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn on_create(hwnd: HWND, lp: LPARAM) -> LRESULT {
    let cs   = &*(lp as *const CreateStructW);
    let init = &*(cs.lp_create_params as *const [i32; 3]);
    let warmth_k   = init[0];
    let bright_pct = init[1];
    let cursor_pct = init[2];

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

    // ── Warmth ────────────────────────────────────────────────────────────────
    lbl!("Warmth", 20, 20, 200, 20);
    let vw = val!(ID_VW, 340, 20, 100, 20);
    let sw = slider!(ID_SW, 20, 47, 420);
    SendMessageW(sw, TBM_SETRANGE, 1,
        WARMTH_MIN as LPARAM | ((WARMTH_MAX as LPARAM) << 16));
    SendMessageW(sw, TBM_SETPOS, 1, warmth_k as LPARAM);
    SendMessageW(sw, TBM_SETLINESIZE, 0, 100);
    SendMessageW(sw, TBM_SETPAGESIZE, 0, 500);

    // ── Brightness ────────────────────────────────────────────────────────────
    lbl!("Brightness", 20, 100, 200, 20);
    let vb = val!(ID_VB, 340, 100, 100, 20);
    let sb = slider!(ID_SB, 20, 127, 420);
    SendMessageW(sb, TBM_SETRANGE, 1,
        BRIGHT_MIN as LPARAM | ((BRIGHT_MAX as LPARAM) << 16));
    SendMessageW(sb, TBM_SETPOS, 1, bright_pct as LPARAM);
    SendMessageW(sb, TBM_SETLINESIZE, 0, 1);
    SendMessageW(sb, TBM_SETPAGESIZE, 0, 10);

    // ── Cursor brightness ─────────────────────────────────────────────────────
    lbl!("Cursor  (red mode)", 20, 183, 200, 20);
    let vc = val!(ID_VC, 340, 183, 100, 20);
    let sc = slider!(ID_SC, 20, 210, 420);
    SendMessageW(sc, TBM_SETRANGE, 1,
        CURSOR_MIN as LPARAM | ((CURSOR_MAX as LPARAM) << 16));
    SendMessageW(sc, TBM_SETPOS, 1, cursor_pct as LPARAM);
    SendMessageW(sc, TBM_SETLINESIZE, 0, 1);
    SendMessageW(sc, TBM_SETPAGESIZE, 0, 10);

    // ── Buttons ───────────────────────────────────────────────────────────────
    btn!(ID_SAVE,   "Save",   280, 245, 75);
    btn!(ID_CANCEL, "Cancel", 363, 245, 77);

    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(State {
        sw, sb, sc, vw, vb, vc,
        restore: ScreenTarget {
            warmth_kelvin: warmth_k as f32,
            brightness: bright_pct as f32 / 100.0,
        },
        saved: false,
    })) as isize);

    apply_preview(hwnd);
    0
}

unsafe fn on_command(hwnd: HWND, id: usize) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() { return 0; }
    let state = &mut *ptr;
    match id {
        ID_SAVE => {
            let warmth  = SendMessageW(state.sw, TBM_GETPOS, 0, 0) as f32;
            let bright  = SendMessageW(state.sb, TBM_GETPOS, 0, 0) as f32 / 100.0;
            let cursor  = SendMessageW(state.sc, TBM_GETPOS, 0, 0) as f32 / 100.0;
            state.saved = true;
            let mut config = Config::load();
            config.warmth        = Curve::new(vec![(0.0, warmth)]);
            config.brightness    = Curve::new(vec![(0.0, bright)]);
            config.cursor_level  = cursor;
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
    }
    PostQuitMessage(0);
    0
}

/// Read both sliders, update the value labels next to them, and push the
/// current warmth + brightness to the screen so the preview is always live.
unsafe fn apply_preview(hwnd: HWND) {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
    if ptr.is_null() { return; }
    let state = &*ptr;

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
}

fn local_hour() -> f32 {
    let mut t: SystemTime = unsafe { mem::zeroed() };
    unsafe { GetLocalTime(&mut t); }
    t.hour as f32 + t.min as f32 / 60.0
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
