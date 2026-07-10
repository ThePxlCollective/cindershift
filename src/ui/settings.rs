//! The Cindershift settings window.
//!
//! A small frameless card, painted entirely by hand so it can carry the app's
//! own look: a night-sky-to-ember gradient, warm cream text, and amber accents —
//! a mountain-campfire feel rather than a grey system dialog. There are no child
//! controls; everything (the mode toggle, the two sliders, the red-mode swatches,
//! and the buttons) is drawn in one paint pass and driven by mouse hit-testing.
//!
//! The mode toggle picks between "Day cycle" (the screen follows the day curve and
//! the sliders are locked) and "Constant" (hold one warmth and brightness). The

#![allow(clippy::upper_case_acronyms)]
//! red-mode swatches turn a red mode on in the running app with a click.

use crate::config::Config;
use crate::hotkeys::{Action, Bindings, KeyCombo, MouseButton, Trigger};
use crate::schedule::{target_at, Curve, ScreenTarget};
use std::ffi::c_void;
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};

type Handle = *mut c_void;
type HWND = Handle;
type HMENU = Handle;
type HINS = Handle;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type BOOL = i32;

// Window messages.
const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MBUTTONDOWN: u32 = 0x0207;
const WM_XBUTTONDOWN: u32 = 0x020B;
const WM_NCLBUTTONDOWN: u32 = 0x00A1;
const WM_KEYDOWN: u32 = 0x0100;
const WM_TIMER: u32 = 0x0113;
const SYNC_TIMER: usize = 1; // polls the runtime so the card follows the hotkeys

// Virtual-key codes used while capturing a binding.
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_MENU: i32 = 0x12;
const VK_ESCAPE: u32 = 0x1B;
const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;

// Window styles.
const WS_POPUP: u32 = 0x8000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
const CS_DROPSHADOW: u32 = 0x0002_0000;
const ES_AUTOHSCROLL: u32 = 0x0080;
const WM_CTLCOLOREDIT: u32 = 0x0133;

// GDI odds and ends.
const NULL_PEN: i32 = 8;
const NULL_BRUSH: i32 = 5;
const TRANSPARENT: i32 = 1;
const SRCCOPY: u32 = 0x00CC_0020;
const CLEARTYPE_QUALITY: u32 = 5;
const DEFAULT_CHARSET: u32 = 1;
const GRADIENT_FILL_RECT_V: u32 = 1;
const SW_SHOW: i32 = 5;
const HTCAPTION: usize = 2;

// DrawText flags.
const DT_LEFT: u32 = 0x0000;
const DT_CENTER: u32 = 0x0001;
const DT_RIGHT: u32 = 0x0002;
const DT_VCENTER: u32 = 0x0004;
const DT_SINGLELINE: u32 = 0x0020;
const LEFT: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE;
const RIGHT: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE;
const CENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE;

const GWLP_USERDATA: i32 = -21;
const IDC_ARROW: usize = 32512;

// The window class only needs registering once per process; the settings window
// is opened repeatedly from the long-running tray, so guard against re-register.
static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

// ── Campfire palette (COLORREF is 0x00BBGGRR) ────────────────────────────────
const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (b as u32) << 16 | (g as u32) << 8 | r as u32
}
const BG_TOP: (u8, u8, u8) = (20, 22, 30); // cool night sky
const BG_BOTTOM: (u8, u8, u8) = (52, 30, 17); // warm ember at the base
const SURFACE: u32 = rgb(52, 44, 38); // raised warm-dark panels
const SURFACE_HI: u32 = rgb(74, 62, 52); // hover
const TEXT: u32 = rgb(240, 231, 217); // warm cream
const TEXT_MUTED: u32 = rgb(150, 138, 124); // secondary
const EMBER: u32 = rgb(230, 126, 58); // primary amber accent
const EMBER_HI: u32 = rgb(255, 160, 84); // brighter amber (knobs/hover)
const INK: u32 = rgb(28, 20, 14); // dark text on amber
const TRACK: u32 = rgb(58, 50, 44); // slider groove
const TRACK_FILL_OFF: u32 = rgb(96, 82, 68); // filled groove when locked
const KNOB_OFF: u32 = rgb(120, 110, 100); // knob when locked
const RING_IDLE: u32 = rgb(74, 64, 56); // swatch ring, inactive

// The red-mode swatches, in RedMode-index order (0 off, 1 mono, 2 pure, 3 amber).
const SWATCH_LABELS: [&str; 4] = ["Off", "Red", "Pure", "Amber"];
const SWATCH_COLORS: [u32; 4] = [
    rgb(120, 120, 120),
    rgb(200, 60, 55),
    rgb(235, 32, 32),
    rgb(255, 150, 40),
];

// Slider ranges.
const WARMTH_MIN: i32 = 1000;
const WARMTH_MAX: i32 = 10000;
const BRIGHT_MIN: i32 = 1;
const BRIGHT_MAX: i32 = 100;

// ── Fixed card geometry ──────────────────────────────────────────────────────
const W: i32 = 440;
const H: i32 = 462;
const TRACK_L: i32 = 24;
const TRACK_R: i32 = 416;
const TRACK_W: i32 = TRACK_R - TRACK_L;
const WARMTH_CY: i32 = 176;
const BRIGHT_CY: i32 = 242;

// Hit-test / hover ids.
const HIT_NONE: u8 = 0;
const HIT_CLOSE: u8 = 1;
const HIT_HEADER: u8 = 2;
const HIT_SEG_DAY: u8 = 3;
const HIT_SEG_CONST: u8 = 4;
const HIT_WARMTH: u8 = 5;
const HIT_BRIGHT: u8 = 6;
const HIT_SAVE: u8 = 7;
const HIT_CANCEL: u8 = 8;
const HIT_GEAR: u8 = 9;
const HIT_BACK: u8 = 20;
const HIT_SWATCH0: u8 = 30; // + index (0..3)
const HIT_BIND0: u8 = 40; // + index (0..4), the combo cell
const HIT_CLEAR0: u8 = 50; // + index (0..4), the clear x
const HIT_LOC_CHANGE: u8 = 60; // "Set..." link on location row
const HIT_SET_LOC: u8 = 62; // Set button on location page
const HIT_CLEAR_LOC: u8 = 63; // Clear button on location page
const HIT_CURVE: u8 = 64;        // "Curve" button on main page → opens editor
const HIT_CURVE_TAB_W: u8 = 70;  // Warmth tab on curve editor
const HIT_CURVE_TAB_B: u8 = 71;  // Brightness tab on curve editor
const HIT_CURVE_RESET: u8 = 72;  // Reset to default on curve editor
const HIT_CURVE_SAVE: u8 = 73;   // Save on curve editor
const HIT_CURVE_GRAPH: u8 = 74;  // Empty graph area (add a point on click)
const HIT_CURVE_PT: u8 = 80;     // + index (up to 16 points max)

// Bindings page geometry.
const BIND_TOP: i32 = 68;
const BIND_ROW_H: i32 = 54;

/// Which page of the card is showing.
const PAGE_MAIN: u8 = 0;
const PAGE_BINDINGS: u8 = 1;
const PAGE_LOCATION: u8 = 2;
const PAGE_CURVE: u8 = 3;

// Curve editor graph area in client coordinates.
const CG_L: i32 = 24;
const CG_R: i32 = 416;
const CG_T: i32 = 130;
const CG_B: i32 = 340;
const CG_W: i32 = CG_R - CG_L;
const CG_H: i32 = CG_B - CG_T;
// Radius (px) within which a click selects/drags a curve point.
const PT_HIT_R: i32 = 12;

struct State {
    day_cycle: bool,
    warmth: i32,
    bright: i32,
    active_mode: usize,
    drag: u8, // HIT_WARMTH / HIT_BRIGHT while dragging, else HIT_NONE
    hovered: u8,
    page: u8,                 // PAGE_MAIN, PAGE_BINDINGS, or PAGE_LOCATION
    bindings: Bindings,       // working copy, saved as it changes
    capturing: Option<usize>, // index into Action::all() waiting for a key press
    last_bright: i32,         // last brightness seen from the runtime (to spot hotkey changes)
    last_warmth: i32,         // last warmth seen from the runtime
    location_lat: Option<f64>,
    location_lon: Option<f64>,
    location_city: Option<String>, // display name from geocoding
    geocode_failed: bool,          // true after a failed city lookup
    edit_city: HWND,               // null except when PAGE_LOCATION is showing
    hbr_edit: Handle,              // background brush for EDIT controls (campfire palette)
    curve_warmth: Curve,           // working copy of warmth curve for the editor
    curve_bright: Curve,           // working copy of brightness curve for the editor
    curve_tab: u8,                 // 0 = warmth, 1 = brightness
    curve_drag: Option<usize>,     // index of point being dragged, or None
    f_title: Handle,
    f_label: Handle,
    f_value: Handle,
    f_small: Handle,
    restore: ScreenTarget,
    saved: bool,
}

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

impl Rect {
    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

fn rect(l: i32, t: i32, r: i32, b: i32) -> Rect {
    Rect {
        left: l,
        top: t,
        right: r,
        bottom: b,
    }
}

#[repr(C)]
struct MonitorInfo {
    cb_size: u32,
    rc_monitor: Rect,
    rc_work: Rect,
    dw_flags: u32,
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
struct SystemTime {
    year: u16,
    month: u16,
    dow: u16,
    day: u16,
    hour: u16,
    min: u16,
    sec: u16,
    ms: u16,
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

#[link(name = "user32")]
#[allow(clashing_extern_declarations)]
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
        menu: HMENU,
        inst: HINS,
        param: *mut c_void,
    ) -> HWND;
    fn ShowWindow(hwnd: HWND, cmd: i32) -> BOOL;
    fn SetForegroundWindow(hwnd: HWND) -> BOOL;
    fn SetFocus(hwnd: HWND) -> HWND;
    fn SetTimer(hwnd: HWND, id: usize, elapse: u32, cb: *const c_void) -> usize;
    fn KillTimer(hwnd: HWND, id: usize) -> BOOL;
    fn DefWindowProcW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    fn GetMessageW(msg: *mut Msg, hwnd: HWND, min: u32, max: u32) -> BOOL;
    fn TranslateMessage(msg: *const Msg) -> BOOL;
    fn DispatchMessageW(msg: *const Msg) -> LRESULT;
    fn PostQuitMessage(code: i32);
    fn DestroyWindow(hwnd: HWND) -> BOOL;
    fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    fn SendMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    fn MonitorFromWindow(hwnd: HWND, flags: u32) -> Handle;
    fn GetMonitorInfoW(monitor: Handle, info: *mut MonitorInfo) -> BOOL;
    fn SetWindowPos(hwnd: HWND, after: HWND, x: i32, y: i32, w: i32, h: i32, flags: u32) -> BOOL;
    fn InvalidateRect(hwnd: HWND, rect: *const Rect, erase: BOOL) -> BOOL;
    fn BeginPaint(hwnd: HWND, ps: *mut PaintStruct) -> Handle;
    fn EndPaint(hwnd: HWND, ps: *const PaintStruct) -> BOOL;
    fn FillRect(dc: Handle, rc: *const Rect, brush: Handle) -> i32;
    fn SetCapture(hwnd: HWND) -> HWND;
    fn ReleaseCapture() -> BOOL;
    fn SetWindowRgn(hwnd: HWND, rgn: Handle, redraw: BOOL) -> i32;
    fn DrawTextW(dc: Handle, text: *const u16, count: i32, rc: *mut Rect, format: u32) -> i32;
    fn BringWindowToTop(hwnd: HWND) -> BOOL;
}

#[link(name = "gdi32")]
extern "system" {
    fn GetStockObject(obj: i32) -> Handle;
    fn CreateSolidBrush(color: u32) -> Handle;
    fn CreatePen(style: i32, width: i32, color: u32) -> Handle;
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
    fn RoundRect(dc: Handle, l: i32, t: i32, r: i32, b: i32, ew: i32, eh: i32) -> BOOL;
    fn Ellipse(dc: Handle, l: i32, t: i32, r: i32, b: i32) -> BOOL;
    fn SelectObject(dc: Handle, obj: Handle) -> Handle;
    fn DeleteObject(obj: Handle) -> BOOL;
    fn CreateCompatibleDC(dc: Handle) -> Handle;
    fn CreateCompatibleBitmap(dc: Handle, w: i32, h: i32) -> Handle;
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
    fn DeleteDC(dc: Handle) -> BOOL;
    fn SetBkMode(dc: Handle, mode: i32) -> i32;
    fn SetBkColor(dc: Handle, color: u32) -> u32;
    fn SetTextColor(dc: Handle, color: u32) -> u32;
    fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, ew: i32, eh: i32) -> Handle;
    fn MoveToEx(dc: Handle, x: i32, y: i32, prev: *mut c_void) -> BOOL;
    fn LineTo(dc: Handle, x: i32, y: i32) -> BOOL;
    fn Polygon(dc: Handle, pts: *const GdiPoint, count: i32) -> BOOL;
}

#[repr(C)]
#[derive(Clone, Copy)]
struct GdiPoint {
    x: i32,
    y: i32,
}

#[link(name = "user32")]
extern "system" {
    fn LoadCursorW(inst: HINS, name: *const u16) -> Handle;
    fn GetKeyState(vk: i32) -> i16;
    fn GetWindowTextW(hwnd: HWND, buf: *mut u16, max: i32) -> i32;
    fn SetWindowTextW(hwnd: HWND, text: *const u16) -> BOOL;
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
    fn GetLocalTime(t: *mut SystemTime);
}

pub fn open() {
    let config = Config::load();
    // Seed the sliders from the remembered Constant values, so switching to
    // Constant always shows what was last set there (not the day curve).
    let warmth = (config.const_warmth as i32).clamp(WARMTH_MIN, WARMTH_MAX);
    let bright = ((config.const_bright * 100.0) as i32).clamp(BRIGHT_MIN, BRIGHT_MAX);
    // A multi-point curve is a live day cycle; a single point is a held constant.
    let day_cycle = (config.warmth.points().len() > 1) as i32;

    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let class = wide("CinderSettings");

        if !CLASS_REGISTERED.swap(true, Ordering::SeqCst) {
            RegisterClassExW(&WndClassExW {
                cb_size: mem::size_of::<WndClassExW>() as u32,
                style: CS_DROPSHADOW,
                lpfn_wnd_proc: wnd_proc,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: inst,
                h_icon: std::ptr::null_mut(),
                // A real arrow, so the client area never falls back to the busy cursor.
                h_cursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW as *const u16),
                hbr_background: std::ptr::null_mut(), // we paint every pixel ourselves
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: class.as_ptr(),
                h_icon_sm: std::ptr::null_mut(),
            });
        }

        // Pass the opening values through lpParam; WM_CREATE reads and frees them.
        let init = Box::into_raw(Box::new([warmth, bright, day_cycle]));
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            wide("Cindershift").as_ptr(),
            WS_POPUP,
            i32::MIN,
            i32::MIN,
            W,
            H,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            inst,
            init as *mut c_void,
        );
        drop(Box::from_raw(init));

        // If the window failed to create (e.g. system resource exhaustion), bail
        // out now — entering the message loop with a null hwnd would block forever
        // because WM_DESTROY would never fire and PostQuitMessage would never run.
        if hwnd.is_null() {
            return;
        }

        // Rounded corners for the whole card.
        SetWindowRgn(hwnd, CreateRoundRectRgn(0, 0, W + 1, H + 1, 22, 22), 1);

        // Center on the monitor nearest the foreground window.
        let monitor = MonitorFromWindow(hwnd, 2); // MONITOR_DEFAULTTONEAREST
        let mut mi: MonitorInfo = mem::zeroed();
        mi.cb_size = mem::size_of::<MonitorInfo>() as u32;
        GetMonitorInfoW(monitor, &mut mi);
        let cx = (mi.rc_work.left + mi.rc_work.right - W) / 2;
        let cy = (mi.rc_work.top + mi.rc_work.bottom - H) / 2;
        SetWindowPos(hwnd, std::ptr::null_mut(), cx, cy, 0, 0, 0x0001 | 0x0004);

        ShowWindow(hwnd, SW_SHOW);
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd); // so the bindings panel can read key presses

        let mut msg: Msg = mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => on_create(hwnd, lp),
        WM_ERASEBKGND => 1, // handled: WM_PAINT fills every pixel of the card
        WM_CTLCOLOREDIT => {
            // Style child EDIT controls to match the campfire palette.
            let dc = wp as Handle;
            SetTextColor(dc, TEXT);
            SetBkColor(dc, SURFACE);
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
            if ptr.is_null() {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            (*ptr).hbr_edit as LRESULT
        }
        WM_PAINT => {
            on_paint(hwnd);
            0
        }
        WM_LBUTTONDOWN => {
            on_lbutton_down(hwnd, lp);
            0
        }
        WM_MOUSEMOVE => {
            on_mouse_move(hwnd, lp);
            0
        }
        WM_LBUTTONUP => {
            on_lbutton_up(hwnd);
            0
        }
        0x0204 /* WM_RBUTTONDOWN */ => {
            on_rbutton_down(hwnd, lp);
            0
        }
        WM_KEYDOWN => {
            on_key_down(hwnd, wp as u32);
            0
        }
        WM_MBUTTONDOWN => {
            on_mouse_button_capture(hwnd, MouseButton::Middle);
            0
        }
        WM_XBUTTONDOWN => {
            // High word of WPARAM carries the X button index (1 = X1, 2 = X2).
            let which = (wp >> 16) as u16;
            let btn = if which == 2 {
                MouseButton::X2
            } else {
                MouseButton::X1
            };
            on_mouse_button_capture(hwnd, btn);
            0
        }
        WM_TIMER => {
            on_timer(hwnd);
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => on_destroy(hwnd),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn on_create(hwnd: HWND, lp: LPARAM) -> LRESULT {
    let cs = &*(lp as *const CreateStructW);
    let init = &*(cs.lp_create_params as *const [i32; 3]);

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

    // Restore-on-cancel is the value on screen right now (the day curve or the held
    // constant), which is not the same as the Constant slider seed in Day cycle.
    let config = Config::load();
    let now = target_at(&config.warmth, &config.brightness, local_hour());

    let state = Box::new(State {
        day_cycle: init[2] != 0,
        warmth: init[0],
        bright: init[1],
        active_mode: crate::runtime::current_red_mode(),
        drag: HIT_NONE,
        hovered: HIT_NONE,
        page: PAGE_MAIN,
        bindings: config.bindings.clone(),
        capturing: None,
        last_bright: crate::runtime::current_bright(),
        last_warmth: crate::runtime::current_warmth(),
        location_lat: config.location.as_ref().map(|l| l.latitude),
        location_lon: config.location.as_ref().map(|l| l.longitude),
        location_city: config.location.as_ref().and_then(|l| l.city_name.clone()),
        geocode_failed: false,
        edit_city: std::ptr::null_mut(),
        hbr_edit: CreateSolidBrush(SURFACE),
        curve_warmth: config.warmth.clone(),
        curve_bright: config.brightness.clone(),
        curve_tab: 0,
        curve_drag: None,
        f_title: mkfont(-22, 600),
        f_label: mkfont(-16, 500),
        f_value: mkfont(-16, 600),
        f_small: mkfont(-13, 400),
        restore: ScreenTarget {
            warmth_kelvin: now.warmth_kelvin,
            brightness: now.brightness,
        },
        saved: false,
    });
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);

    // Poll the runtime a few times a second so the card follows the hotkeys.
    SetTimer(hwnd, SYNC_TIMER, 150, std::ptr::null());

    // Pause the runtime's 60-second cycle tick so it cannot race the live preview.
    if crate::runtime::runtime_running() {
        crate::runtime::set_settings_open(true);
    }
    push_preview(hwnd);
    0
}

unsafe fn on_destroy(hwnd: HWND) -> LRESULT {
    crate::runtime::set_settings_open(false);
    KillTimer(hwnd, SYNC_TIMER);
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if !ptr.is_null() {
        let state = Box::from_raw(ptr);
        if !state.saved {
            crate::display::preview(state.restore);
        }
        if !state.edit_city.is_null() {
            DestroyWindow(state.edit_city);
        }
        DeleteObject(state.hbr_edit);
        for f in [state.f_title, state.f_label, state.f_value, state.f_small] {
            DeleteObject(f);
        }
    }
    // Bring the global hotkeys back in line with whatever is now saved (the
    // bindings panel suspends them while it is open to capture combos).
    crate::runtime::request_rebind();
    PostQuitMessage(0);
    0
}

// ── Layout ───────────────────────────────────────────────────────────────────
fn r_close() -> Rect {
    rect(W - 42, 14, W - 16, 40)
}
fn r_gear() -> Rect {
    rect(W - 104, 12, W - 52, 42)
}
fn r_back() -> Rect {
    rect(16, 12, 48, 42)
}
fn r_seg_day() -> Rect {
    rect(24, 62, 220, 96)
}
fn r_seg_const() -> Rect {
    rect(220, 62, 416, 96)
}
fn r_warmth_row() -> Rect {
    rect(24, WARMTH_CY - 18, 416, WARMTH_CY + 18)
}
fn r_bright_row() -> Rect {
    rect(24, BRIGHT_CY - 18, 416, BRIGHT_CY + 18)
}
fn r_swatch(i: i32) -> Rect {
    let cx = 24 + 98 * i + 49;
    rect(cx - 20, 296, cx + 20, 336)
}
fn r_save() -> Rect {
    rect(196, 418, 300, 450)
}
fn r_cancel() -> Rect {
    rect(312, 418, 416, 450)
}
fn r_loc_row() -> Rect {
    rect(24, 362, 416, 386)
}
fn r_loc_change_btn() -> Rect {
    rect(310, 362, 416, 386)
}
// Location page layout.
fn r_loc_city_edit() -> Rect {
    rect(24, 116, 416, 148)
}
fn r_loc_set_btn() -> Rect {
    rect(196, 252, 310, 284)
}
fn r_loc_clear_btn() -> Rect {
    rect(318, 252, 416, 284)
}
fn r_header() -> Rect {
    rect(0, 0, W, 52)
}
// "Curve" button, left of "Keys" in the main-page header.
fn r_curve_btn() -> Rect {
    rect(W - 168, 12, W - 108, 42)
}
// Curve editor tab pill and individual tabs.
fn r_curve_tab_pill() -> Rect {
    rect(24, 62, 416, 96)
}
fn r_curve_tab_w() -> Rect {
    rect(24, 62, 220, 96)
}
fn r_curve_tab_b() -> Rect {
    rect(220, 62, 416, 96)
}
fn r_curve_reset() -> Rect {
    rect(84, 358, 196, 390)
}
fn r_curve_save() -> Rect {
    rect(196, 358, 416, 390)
}
fn r_bind_combo(i: i32) -> Rect {
    let top = BIND_TOP + i * BIND_ROW_H;
    rect(176, top, 388, top + 40)
}
fn r_bind_clear(i: i32) -> Rect {
    let top = BIND_TOP + i * BIND_ROW_H;
    rect(392, top + 8, 416, top + 32)
}

fn hit_test(x: i32, y: i32, day_cycle: bool) -> u8 {
    if r_close().contains(x, y) {
        return HIT_CLOSE;
    }
    if r_gear().contains(x, y) {
        return HIT_GEAR;
    }
    if r_curve_btn().contains(x, y) {
        return HIT_CURVE;
    }
    for i in 0..4 {
        if r_swatch(i).contains(x, y) {
            return HIT_SWATCH0 + i as u8;
        }
    }
    if r_seg_day().contains(x, y) {
        return HIT_SEG_DAY;
    }
    if r_seg_const().contains(x, y) {
        return HIT_SEG_CONST;
    }
    if r_loc_change_btn().contains(x, y) {
        return HIT_LOC_CHANGE;
    }
    if r_save().contains(x, y) {
        return HIT_SAVE;
    }
    if r_cancel().contains(x, y) {
        return HIT_CANCEL;
    }
    if !day_cycle && r_warmth_row().contains(x, y) {
        return HIT_WARMTH;
    }
    if !day_cycle && r_bright_row().contains(x, y) {
        return HIT_BRIGHT;
    }
    if r_header().contains(x, y) {
        return HIT_HEADER;
    }
    HIT_NONE
}

fn hit_test_location(x: i32, y: i32) -> u8 {
    if r_close().contains(x, y) {
        return HIT_CLOSE;
    }
    if r_back().contains(x, y) {
        return HIT_BACK;
    }
    if r_loc_set_btn().contains(x, y) {
        return HIT_SET_LOC;
    }
    if r_loc_clear_btn().contains(x, y) {
        return HIT_CLEAR_LOC;
    }
    HIT_NONE
}

fn hit_test_bindings(x: i32, y: i32) -> u8 {
    if r_close().contains(x, y) {
        return HIT_CLOSE;
    }
    if r_back().contains(x, y) {
        return HIT_BACK;
    }
    for i in 0..5 {
        if r_bind_clear(i).contains(x, y) {
            return HIT_CLEAR0 + i as u8;
        }
        if r_bind_combo(i).contains(x, y) {
            return HIT_BIND0 + i as u8;
        }
    }
    HIT_NONE
}

fn hit_test_curve(x: i32, y: i32, state: &State) -> u8 {
    if r_close().contains(x, y) {
        return HIT_CLOSE;
    }
    if r_back().contains(x, y) {
        return HIT_BACK;
    }
    if r_curve_tab_w().contains(x, y) {
        return HIT_CURVE_TAB_W;
    }
    if r_curve_tab_b().contains(x, y) {
        return HIT_CURVE_TAB_B;
    }
    if r_curve_reset().contains(x, y) {
        return HIT_CURVE_RESET;
    }
    if r_curve_save().contains(x, y) {
        return HIT_CURVE_SAVE;
    }
    // Check control points first — they take priority over the graph background.
    let curve = if state.curve_tab == 0 {
        &state.curve_warmth
    } else {
        &state.curve_bright
    };
    for (i, pt) in curve.points().iter().enumerate() {
        let (px, py) = curve_to_screen(pt.hour, pt.value, state.curve_tab);
        let dx = x - px;
        let dy = y - py;
        if dx * dx + dy * dy <= PT_HIT_R * PT_HIT_R {
            return HIT_CURVE_PT + i as u8;
        }
    }
    if x >= CG_L && x <= CG_R && y >= CG_T && y <= CG_B {
        return HIT_CURVE_GRAPH;
    }
    HIT_NONE
}

/// Map a curve point (hour 0-24, value in curve units) to card coordinates.
fn curve_to_screen(hour: f32, value: f32, tab: u8) -> (i32, i32) {
    let px = CG_L + ((hour / 24.0) * CG_W as f32) as i32;
    let (min, max) = if tab == 0 {
        (1000.0f32, 10000.0)
    } else {
        (0.0f32, 1.0)
    };
    let t = ((value - min) / (max - min)).clamp(0.0, 1.0);
    let py = CG_B - (t * CG_H as f32) as i32;
    (px, py)
}

/// Map card coordinates back to curve units.
fn screen_to_curve(px: i32, py: i32, tab: u8) -> (f32, f32) {
    let hour = ((px - CG_L) as f32 / CG_W as f32 * 24.0).clamp(0.0, 24.0);
    let t = (1.0 - (py - CG_T) as f32 / CG_H as f32).clamp(0.0, 1.0);
    let (min, max) = if tab == 0 {
        (1000.0f32, 10000.0)
    } else {
        (0.0f32, 1.0)
    };
    (hour, min + t * (max - min))
}

fn knob_x(value: i32, min: i32, max: i32) -> i32 {
    let t = (value - min) as f32 / (max - min) as f32;
    TRACK_L + (t.clamp(0.0, 1.0) * TRACK_W as f32) as i32
}

fn value_from_x(x: i32, min: i32, max: i32) -> i32 {
    let t = ((x - TRACK_L) as f32 / TRACK_W as f32).clamp(0.0, 1.0);
    (min as f32 + t * (max - min) as f32).round() as i32
}

// ── Input ────────────────────────────────────────────────────────────────────
unsafe fn on_lbutton_down(hwnd: HWND, lp: LPARAM) {
    let (x, y) = lparam_xy(lp);
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return;
    }
    let state = &mut *ptr;

    if state.page == PAGE_BINDINGS {
        on_bindings_click(hwnd, state, x, y);
        return;
    }
    if state.page == PAGE_LOCATION {
        on_location_click(hwnd, state, x, y);
        return;
    }
    if state.page == PAGE_CURVE {
        on_curve_click(hwnd, state, x, y);
        return;
    }

    match hit_test(x, y, state.day_cycle) {
        HIT_CLOSE => {
            DestroyWindow(hwnd);
        }
        HIT_GEAR => {
            // Open the bindings panel and drop the global hotkeys so every combo
            // reaches this window for capture.
            state.page = PAGE_BINDINGS;
            state.capturing = None;
            crate::runtime::request_suspend_hotkeys();
            repaint(hwnd);
        }
        HIT_CURVE => {
            // Load a fresh copy of the curves so the editor starts from what is
            // actually saved, not from whatever the runtime is currently running.
            let fresh = Config::load();
            state.curve_warmth = fresh.warmth;
            state.curve_bright = fresh.brightness;
            state.curve_tab = 0;
            state.curve_drag = None;
            state.page = PAGE_CURVE;
            repaint(hwnd);
        }
        HIT_HEADER => {
            // Let the user drag the frameless card by its header.
            ReleaseCapture();
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
        }
        HIT_SEG_DAY => {
            if !state.day_cycle {
                // Keep the constant values untouched so returning to Constant
                // restores exactly what was set; Day cycle only *shows* the curve.
                state.day_cycle = true;
                push_preview(hwnd);
                repaint(hwnd);
            }
        }
        HIT_SEG_CONST => {
            if state.day_cycle {
                state.day_cycle = false;
                push_preview(hwnd);
                repaint(hwnd);
            }
        }
        HIT_WARMTH => {
            state.drag = HIT_WARMTH;
            SetCapture(hwnd);
            state.warmth = value_from_x(x, WARMTH_MIN, WARMTH_MAX);
            push_preview(hwnd);
            repaint(hwnd);
        }
        HIT_BRIGHT => {
            state.drag = HIT_BRIGHT;
            SetCapture(hwnd);
            state.bright = value_from_x(x, BRIGHT_MIN, BRIGHT_MAX);
            push_preview(hwnd);
            repaint(hwnd);
        }
        HIT_SAVE => {
            save(state);
            DestroyWindow(hwnd);
        }
        HIT_CANCEL => {
            DestroyWindow(hwnd);
        }
        h if (HIT_SWATCH0..HIT_SWATCH0 + 4).contains(&h) => {
            let index = (h - HIT_SWATCH0) as usize;
            state.active_mode = index;
            crate::runtime::request_red_mode(index);
            repaint(hwnd);
        }
        HIT_LOC_CHANGE => {
            navigate_to_location(hwnd, state);
        }
        _ => {}
    }
}

/// A click while the bindings panel is showing.
unsafe fn on_bindings_click(hwnd: HWND, state: &mut State, x: i32, y: i32) {
    match hit_test_bindings(x, y) {
        HIT_CLOSE => {
            DestroyWindow(hwnd);
        }
        HIT_BACK => {
            state.page = PAGE_MAIN;
            state.capturing = None;
            crate::runtime::request_rebind();
            repaint(hwnd);
        }
        h if (HIT_CLEAR0..HIT_CLEAR0 + 5).contains(&h) => {
            let action = Action::all()[(h - HIT_CLEAR0) as usize];
            state.bindings.clear(action);
            save_bindings(state);
            state.capturing = None;
            repaint(hwnd);
        }
        h if (HIT_BIND0..HIT_BIND0 + 5).contains(&h) => {
            // Arm capture for this action; the next key press becomes its combo.
            state.capturing = Some((h - HIT_BIND0) as usize);
            repaint(hwnd);
        }
        _ => {}
    }
}

/// A click while the location page is showing.
unsafe fn on_location_click(hwnd: HWND, state: &mut State, x: i32, y: i32) {
    match hit_test_location(x, y) {
        HIT_CLOSE => {
            DestroyWindow(hwnd);
        }
        HIT_BACK => {
            navigate_from_location(state);
            state.page = PAGE_MAIN;
            repaint(hwnd);
        }
        HIT_SET_LOC => {
            if let Some(city) = read_edit_str(state.edit_city) {
                let city = city.trim().to_string();
                if !city.is_empty() {
                    match crate::geocode::lookup(&city) {
                        Some((lat, lon, display)) => {
                            state.location_lat = Some(lat);
                            state.location_lon = Some(lon);
                            state.location_city = Some(display);
                            state.geocode_failed = false;
                            save_location(state);
                            // Stay on the location page so the user can see the
                            // resolved coordinates before going back.
                            repaint(hwnd);
                        }
                        None => {
                            state.geocode_failed = true;
                            repaint(hwnd);
                        }
                    }
                }
            }
        }
        HIT_CLEAR_LOC => {
            state.location_lat = None;
            state.location_lon = None;
            save_location(state);
            navigate_from_location(state);
            state.page = PAGE_MAIN;
            repaint(hwnd);
        }
        _ => {}
    }
}

/// A click while the curve editor is showing.
unsafe fn on_curve_click(hwnd: HWND, state: &mut State, x: i32, y: i32) {
    match hit_test_curve(x, y, state) {
        HIT_CLOSE => {
            DestroyWindow(hwnd);
        }
        HIT_BACK => {
            state.page = PAGE_MAIN;
            state.curve_drag = None;
            repaint(hwnd);
        }
        HIT_CURVE_TAB_W => {
            state.curve_tab = 0;
            state.curve_drag = None;
            repaint(hwnd);
        }
        HIT_CURVE_TAB_B => {
            state.curve_tab = 1;
            state.curve_drag = None;
            repaint(hwnd);
        }
        HIT_CURVE_RESET => {
            let d = Config::default();
            if state.curve_tab == 0 {
                state.curve_warmth = d.warmth;
            } else {
                state.curve_bright = d.brightness;
            }
            state.curve_drag = None;
            repaint(hwnd);
        }
        HIT_CURVE_SAVE => {
            save_curves(state);
            state.page = PAGE_MAIN;
            repaint(hwnd);
        }
        HIT_CURVE_GRAPH => {
            // Add a point where the user clicked.
            let (hour, value) = screen_to_curve(x, y, state.curve_tab);
            if state.curve_tab == 0 {
                state.curve_warmth.add_point(hour, value);
            } else {
                state.curve_bright.add_point(hour, value);
            }
            repaint(hwnd);
        }
        h if h >= HIT_CURVE_PT && (h - HIT_CURVE_PT) < 16 => {
            // Start dragging this point.
            let idx = (h - HIT_CURVE_PT) as usize;
            state.curve_drag = Some(idx);
            SetCapture(hwnd);
        }
        _ => {}
    }
}

/// Write the working curves to the config file. The runtime will pick them up
/// on its next 60-second tick (it's paused while settings is open anyway).
fn save_curves(state: &State) {
    let mut config = Config::load();
    config.warmth = state.curve_warmth.clone();
    config.brightness = state.curve_bright.clone();
    config.save();
}

/// Navigate to the location page: create a single city-name EDIT control.
unsafe fn navigate_to_location(hwnd: HWND, state: &mut State) {
    let inst = GetModuleHandleW(std::ptr::null());
    let rc = r_loc_city_edit();

    state.edit_city = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        wide("EDIT").as_ptr(),
        std::ptr::null(),
        WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL,
        rc.left,
        rc.top,
        rc.right - rc.left,
        rc.bottom - rc.top,
        hwnd,
        std::ptr::null_mut(),
        inst,
        std::ptr::null_mut(),
    );

    // Pre-fill with the saved city name (or leave blank).
    if let Some(ref city) = state.location_city {
        SetWindowTextW(state.edit_city, wide(city).as_ptr());
    }

    state.geocode_failed = false;
    state.page = PAGE_LOCATION;
    SetFocus(state.edit_city);
    repaint(hwnd);
}

/// Destroy the city EDIT control and clear its handle.
unsafe fn navigate_from_location(state: &mut State) {
    if !state.edit_city.is_null() {
        DestroyWindow(state.edit_city);
        state.edit_city = std::ptr::null_mut();
    }
}

/// Read text from a Win32 EDIT control. Returns None if empty or null.
unsafe fn read_edit_str(edit: HWND) -> Option<String> {
    if edit.is_null() {
        return None;
    }
    let mut buf = [0u16; 256];
    let len = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32);
    if len <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

/// Persist the current location from State to the config file.
fn save_location(state: &State) {
    use crate::config::Location;
    let mut config = crate::config::Config::load();
    config.location = match (state.location_lat, state.location_lon) {
        (Some(lat), Some(lon)) => Some(Location {
            latitude: lat,
            longitude: lon,
            city_name: state.location_city.clone(),
        }),
        _ => None,
    };
    config.save();
}

/// A key press while a binding cell is armed becomes that action's new combo.
unsafe fn on_key_down(hwnd: HWND, vk: u32) {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return;
    }
    let state = &mut *ptr;
    let Some(index) = state.capturing else {
        return;
    };

    if vk == VK_ESCAPE {
        state.capturing = None;
        repaint(hwnd);
        return;
    }
    // Wait for a real key; a lone modifier is not a binding on its own.
    if vk == VK_CONTROL as u32
        || vk == VK_MENU as u32
        || vk == VK_SHIFT as u32
        || vk == VK_LWIN
        || vk == VK_RWIN
    {
        return;
    }

    let combo = KeyCombo {
        ctrl: GetKeyState(VK_CONTROL) < 0,
        alt: GetKeyState(VK_MENU) < 0,
        shift: GetKeyState(VK_SHIFT) < 0,
        vk,
    };
    state
        .bindings
        .set(Action::all()[index], Trigger::Key(combo));
    save_bindings(state);
    state.capturing = None;
    repaint(hwnd);
}

/// A mouse-button press while a binding cell is armed sets a mouse trigger.
/// Only fires for Middle / X1 / X2 (the side/extra buttons).
unsafe fn on_mouse_button_capture(hwnd: HWND, btn: MouseButton) {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return;
    }
    let state = &mut *ptr;
    let Some(index) = state.capturing else {
        return;
    };
    state
        .bindings
        .set(Action::all()[index], Trigger::Mouse(btn));
    save_bindings(state);
    state.capturing = None;
    repaint(hwnd);
}

/// Write the working bindings to the config, keeping the rest of it intact.
fn save_bindings(state: &State) {
    let mut config = Config::load();
    config.bindings = state.bindings.clone();
    config.save();
}

/// Poll the runtime so the card follows changes made by the hotkeys: the active
/// red-mode ring, and the warmth/brightness values. We only adopt a warmth or
/// brightness change when the runtime's value actually moved (a hotkey), and never
/// while the user is dragging a slider here, so a live drag is not fought.
unsafe fn on_timer(hwnd: HWND) {
    if !crate::runtime::runtime_running() {
        return;
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return;
    }
    let state = &mut *ptr;

    let mut changed = false;

    let mode = crate::runtime::current_red_mode();
    if mode != state.active_mode {
        state.active_mode = mode;
        changed = true;
    }

    // Only sync the sliders in Constant mode. In Day cycle the runtime's values are
    // the day curve (and would clobber the remembered Constant values), and the
    // sliders are locked anyway. Never sync while dragging a slider here.
    if state.drag == HIT_NONE && !state.day_cycle {
        let rb = crate::runtime::current_bright();
        if rb != state.last_bright {
            state.last_bright = rb;
            state.bright = rb.clamp(BRIGHT_MIN, BRIGHT_MAX);
            state.restore.brightness = rb as f32 / 100.0;
            changed = true;
        }
        let rw = crate::runtime::current_warmth();
        if rw != state.last_warmth {
            state.last_warmth = rw;
            state.warmth = rw.clamp(WARMTH_MIN, WARMTH_MAX);
            state.restore.warmth_kelvin = rw as f32;
            changed = true;
        }
    }

    if changed {
        repaint(hwnd);
    }
}

unsafe fn on_mouse_move(hwnd: HWND, lp: LPARAM) {
    let (x, y) = lparam_xy(lp);
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return;
    }
    let state = &mut *ptr;

    if state.drag == HIT_WARMTH {
        state.warmth = value_from_x(x, WARMTH_MIN, WARMTH_MAX);
        push_preview(hwnd);
        repaint(hwnd);
    } else if state.drag == HIT_BRIGHT {
        state.bright = value_from_x(x, BRIGHT_MIN, BRIGHT_MAX);
        push_preview(hwnd);
        repaint(hwnd);
    } else if state.page == PAGE_CURVE {
        if let Some(idx) = state.curve_drag {
            let (hour, value) = screen_to_curve(x, y, state.curve_tab);
            if state.curve_tab == 0 {
                state.curve_warmth.drag_point(idx, hour, value);
            } else {
                state.curve_bright.drag_point(idx, hour, value);
            }
            repaint(hwnd);
        } else {
            let h = hit_test_curve(x, y, state);
            if h != state.hovered {
                state.hovered = h;
                repaint(hwnd);
            }
        }
    } else {
        let h = match state.page {
            PAGE_BINDINGS => hit_test_bindings(x, y),
            PAGE_LOCATION => hit_test_location(x, y),
            _ => hit_test(x, y, state.day_cycle),
        };
        if h != state.hovered {
            state.hovered = h;
            repaint(hwnd);
        }
    }
}

unsafe fn on_lbutton_up(hwnd: HWND) {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return;
    }
    let state = &mut *ptr;
    if state.drag != HIT_NONE {
        state.drag = HIT_NONE;
        ReleaseCapture();
    }
    if state.curve_drag.is_some() {
        state.curve_drag = None;
        ReleaseCapture();
    }
}

unsafe fn on_rbutton_down(hwnd: HWND, lp: LPARAM) {
    let (x, y) = lparam_xy(lp);
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return;
    }
    let state = &mut *ptr;
    if state.page != PAGE_CURVE {
        return;
    }
    // Right-click on a curve point removes it (the Curve type guards against < 2).
    let h = hit_test_curve(x, y, state);
    if h >= HIT_CURVE_PT && (h - HIT_CURVE_PT) < 16 {
        let idx = (h - HIT_CURVE_PT) as usize;
        if state.curve_tab == 0 {
            state.curve_warmth.remove_point(idx);
        } else {
            state.curve_bright.remove_point(idx);
        }
        repaint(hwnd);
    }
}

unsafe fn save(state: &mut State) {
    let mut config = Config::load();
    // Always remember the Constant values so they survive Day cycle.
    config.const_warmth = state.warmth as f32;
    config.const_bright = state.bright as f32 / 100.0;
    if state.day_cycle {
        // Keep whatever curve is saved — the curve editor owns this. If the
        // config somehow has a flat single-point curve (e.g. first install),
        // seed from the default so the day cycle has something sensible to run.
        if config.warmth.points().len() <= 1 {
            let d = Config::default();
            config.warmth = d.warmth;
            config.brightness = d.brightness;
        }
    } else {
        config.warmth = Curve::new(vec![(0.0, state.warmth as f32)]);
        config.brightness = Curve::new(vec![(0.0, state.bright as f32 / 100.0)]);
    }
    config.save();
    state.saved = true;
}

/// The warmth and brightness to show right now: the day curve's current value in
/// Day cycle mode, or the held constant values otherwise. Day cycle never mutates
/// the constant values, so switching back to Constant restores them intact.
fn shown_values(state: &State) -> (i32, i32) {
    if state.day_cycle {
        let d = Config::default();
        let t = target_at(&d.warmth, &d.brightness, local_hour());
        let w = (t.warmth_kelvin as i32).clamp(WARMTH_MIN, WARMTH_MAX);
        let b = ((t.brightness * 100.0) as i32).clamp(BRIGHT_MIN, BRIGHT_MAX);
        (w, b)
    } else {
        (state.warmth, state.bright)
    }
}

/// Push the currently shown warmth + brightness to the screen for the live preview.
unsafe fn push_preview(hwnd: HWND) {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
    if ptr.is_null() {
        return;
    }
    let (w, b) = shown_values(&*ptr);
    crate::display::preview(ScreenTarget {
        warmth_kelvin: w as f32,
        brightness: b as f32 / 100.0,
    });
}

fn repaint(hwnd: HWND) {
    unsafe {
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

fn lparam_xy(lp: LPARAM) -> (i32, i32) {
    (
        (lp & 0xFFFF) as i16 as i32,
        ((lp >> 16) & 0xFFFF) as i16 as i32,
    )
}

// ── Painting ─────────────────────────────────────────────────────────────────
unsafe fn on_paint(hwnd: HWND) {
    let mut ps: PaintStruct = mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
    if !ptr.is_null() {
        // Draw into an off-screen buffer, then blit, so dragging a slider never flickers.
        let mem_dc = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, W, H);
        let old_bmp = SelectObject(mem_dc, bmp);
        draw_card(mem_dc, &*ptr);
        BitBlt(hdc, 0, 0, W, H, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(bmp);
        DeleteDC(mem_dc);
    }
    EndPaint(hwnd, &ps);
}

unsafe fn draw_card(dc: Handle, state: &State) {
    // Solid base first, so the card is never bare even if the gradient is a no-op.
    let base = CreateSolidBrush(rgb(BG_TOP.0, BG_TOP.1, BG_TOP.2));
    FillRect(dc, &rect(0, 0, W, H), base);
    DeleteObject(base);

    // Background: night-sky to ember, top to bottom.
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
            x: W,
            y: H,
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

    // Mountain silhouette in the header — drawn on every page.
    draw_header_mountains(dc);

    // Secondary pages sit over the same card background.
    if state.page == PAGE_BINDINGS {
        draw_bindings(dc, state);
        return;
    }
    if state.page == PAGE_LOCATION {
        draw_location_page(dc, state);
        return;
    }
    if state.page == PAGE_CURVE {
        draw_curve_page(dc, state);
        return;
    }

    // Header: wordmark, gear, and close ✕.
    text(
        dc,
        "Cindershift",
        &rect(24, 12, 300, 42),
        LEFT,
        TEXT,
        state.f_title,
    );
    let curve_color = if state.hovered == HIT_CURVE { EMBER } else { TEXT_MUTED };
    text(dc, "Curve", &r_curve_btn(), CENTER, curve_color, state.f_small);
    let keys_color = if state.hovered == HIT_GEAR { EMBER } else { TEXT_MUTED };
    text(dc, "Keys", &r_gear(), CENTER, keys_color, state.f_small);
    draw_close(dc, state.hovered == HIT_CLOSE);

    // Segmented mode toggle.
    draw_segments(dc, state);

    // Hint line that explains the current mode.
    let hint_day_loc;
    let hint = if state.day_cycle {
        if let Some(ref city) = state.location_city {
            hint_day_loc = format!("Day cycle follows real sunrise/sunset in {}.", city);
            hint_day_loc.as_str()
        } else if let (Some(lat), Some(lon)) = (state.location_lat, state.location_lon) {
            hint_day_loc = format!(
                "Day cycle follows real sunrise/sunset at {:.2}\u{00B0}{}, {:.2}\u{00B0}{}.",
                lat.abs(),
                if lat >= 0.0 { "N" } else { "S" },
                lon.abs(),
                if lon >= 0.0 { "E" } else { "W" },
            );
            hint_day_loc.as_str()
        } else {
            "Day cycle follows the built-in curve. The sliders are locked."
        }
    } else {
        "Constant holds this warmth and brightness all day."
    };
    text(
        dc,
        hint,
        &rect(24, 102, 416, 122),
        LEFT,
        TEXT_MUTED,
        state.f_small,
    );

    // Sliders. Their values read muted when locked by day cycle.
    let (show_w, show_b) = shown_values(state);
    let val_color = if state.day_cycle { TEXT_MUTED } else { EMBER };
    text(
        dc,
        "Warmth",
        &rect(24, WARMTH_CY - 42, 220, WARMTH_CY - 22),
        LEFT,
        TEXT,
        state.f_label,
    );
    text(
        dc,
        &format!("{} K", show_w),
        &rect(200, WARMTH_CY - 42, 416, WARMTH_CY - 22),
        RIGHT,
        val_color,
        state.f_value,
    );
    draw_slider(
        dc,
        WARMTH_CY,
        show_w,
        WARMTH_MIN,
        WARMTH_MAX,
        state.day_cycle,
    );

    text(
        dc,
        "Brightness",
        &rect(24, BRIGHT_CY - 42, 220, BRIGHT_CY - 22),
        LEFT,
        TEXT,
        state.f_label,
    );
    text(
        dc,
        &format!("{}%", show_b),
        &rect(200, BRIGHT_CY - 42, 416, BRIGHT_CY - 22),
        RIGHT,
        val_color,
        state.f_value,
    );
    draw_slider(
        dc,
        BRIGHT_CY,
        show_b,
        BRIGHT_MIN,
        BRIGHT_MAX,
        state.day_cycle,
    );

    // Red-mode swatches.
    text(
        dc,
        "Red mode",
        &rect(24, 270, 220, 290),
        LEFT,
        TEXT,
        state.f_label,
    );
    for i in 0..4 {
        let rc = r_swatch(i);
        let cx = (rc.left + rc.right) / 2;
        let cy = (rc.top + rc.bottom) / 2;
        let active = state.active_mode == i as usize;
        let hover = state.hovered == HIT_SWATCH0 + i as u8;
        let (ring, ring_w) = if active {
            (EMBER_HI, 3)
        } else if hover {
            (SURFACE_HI, 2)
        } else {
            (RING_IDLE, 2)
        };
        fill_circle(dc, cx, cy, 18, SWATCH_COLORS[i as usize], ring, ring_w);
        let caption = if active { TEXT } else { TEXT_MUTED };
        text(
            dc,
            SWATCH_LABELS[i as usize],
            &rect(rc.left - 12, 338, rc.right + 12, 358),
            CENTER,
            caption,
            state.f_small,
        );
    }

    // Location row.
    text(
        dc,
        "Location",
        &rect(24, 362, 200, 386),
        LEFT,
        TEXT,
        state.f_label,
    );
    let loc_val = if let Some(ref city) = state.location_city {
        city.clone()
    } else if let (Some(lat), Some(lon)) = (state.location_lat, state.location_lon) {
        format!(
            "{:.4}\u{00B0}{}, {:.4}\u{00B0}{}",
            lat.abs(),
            if lat >= 0.0 { "N" } else { "S" },
            lon.abs(),
            if lon >= 0.0 { "E" } else { "W" },
        )
    } else {
        "Not set".to_string()
    };
    text(
        dc,
        &loc_val,
        &rect(180, 362, 305, 386),
        LEFT,
        TEXT_MUTED,
        state.f_small,
    );
    let change_rc = r_loc_change_btn();
    let change_hover = state.hovered == HIT_LOC_CHANGE;
    if change_hover {
        solid_round(dc, &change_rc, 7, SURFACE_HI);
    }
    let change_label = if state.location_lat.is_some() {
        "Change"
    } else {
        "Set location"
    };
    text(
        dc,
        change_label,
        &change_rc,
        CENTER,
        if change_hover { EMBER_HI } else { EMBER },
        state.f_small,
    );

    // Buttons.
    let save = r_save();
    solid_round(
        dc,
        &save,
        9,
        if state.hovered == HIT_SAVE {
            EMBER_HI
        } else {
            EMBER
        },
    );
    text(dc, "Save", &save, CENTER, INK, state.f_value);

    let cancel = r_cancel();
    if state.hovered == HIT_CANCEL {
        solid_round(dc, &cancel, 9, SURFACE);
    }
    outline_round(dc, &cancel, 9, SURFACE_HI, 1);
    text(dc, "Cancel", &cancel, CENTER, TEXT, state.f_label);
}

unsafe fn draw_curve_page(dc: Handle, state: &State) {
    draw_back(dc, state.hovered == HIT_BACK);
    text(dc, "Curve editor", &rect(52, 12, 320, 42), LEFT, TEXT, state.f_title);
    draw_close(dc, state.hovered == HIT_CLOSE);

    // Tab pill: Warmth / Brightness.
    solid_round(dc, &r_curve_tab_pill(), 17, SURFACE);
    let active_tab = if state.curve_tab == 0 {
        r_curve_tab_w()
    } else {
        r_curve_tab_b()
    };
    let inset = rect(
        active_tab.left + 3,
        active_tab.top + 3,
        active_tab.right - 3,
        active_tab.bottom - 3,
    );
    solid_round(dc, &inset, 14, EMBER);
    text(
        dc,
        "Warmth",
        &r_curve_tab_w(),
        CENTER,
        if state.curve_tab == 0 { INK } else { TEXT_MUTED },
        state.f_value,
    );
    text(
        dc,
        "Brightness",
        &r_curve_tab_b(),
        CENTER,
        if state.curve_tab == 1 { INK } else { TEXT_MUTED },
        state.f_value,
    );

    // Axis hint labels.
    let (min_label, max_label) = if state.curve_tab == 0 {
        ("1000 K", "10000 K")
    } else {
        ("0%", "100%")
    };
    text(dc, min_label, &rect(CG_L, CG_B + 4, CG_L + 80, CG_B + 20), LEFT, TEXT_MUTED, state.f_small);
    text(dc, max_label, &rect(CG_L, CG_T - 18, CG_L + 80, CG_T - 2), LEFT, TEXT_MUTED, state.f_small);
    // Hour labels along the bottom.
    for h in [0i32, 6, 12, 18, 24] {
        let px = CG_L + (h as f32 / 24.0 * CG_W as f32) as i32;
        let label = format!("{:02}:00", h % 24);
        let lw = 36i32;
        text(dc, &label, &rect(px - lw / 2, CG_B + 4, px + lw / 2, CG_B + 20), CENTER, TEXT_MUTED, state.f_small);
    }

    // Graph background.
    solid_round(dc, &rect(CG_L, CG_T, CG_R, CG_B), 6, SURFACE);

    // Subtle grid lines at hour marks and at 25%/50%/75% of value range.
    let grid_pen = CreatePen(0, 1, rgb(60, 54, 48));
    let old_pen = SelectObject(dc, grid_pen);
    for h in [6i32, 12, 18] {
        let px = CG_L + (h as f32 / 24.0 * CG_W as f32) as i32;
        MoveToEx(dc, px, CG_T, std::ptr::null_mut());
        LineTo(dc, px, CG_B);
    }
    for q in [1i32, 2, 3] {
        let py = CG_B - (q * CG_H / 4);
        MoveToEx(dc, CG_L, py, std::ptr::null_mut());
        LineTo(dc, CG_R, py);
    }
    SelectObject(dc, old_pen);
    DeleteObject(grid_pen);

    // Draw the curve as a polyline between sorted control points.
    let curve = if state.curve_tab == 0 {
        &state.curve_warmth
    } else {
        &state.curve_bright
    };
    let pts = curve.points();
    if pts.len() >= 2 {
        let curve_pen = CreatePen(0, 2, EMBER);
        let old_pen = SelectObject(dc, curve_pen);
        // Extend a flat line to the left and right edges so the curve fills the graph.
        let (x0, y0) = curve_to_screen(0.0, pts[0].value, state.curve_tab);
        MoveToEx(dc, CG_L, y0, std::ptr::null_mut());
        LineTo(dc, x0, y0);
        for pt in pts {
            let (px, py) = curve_to_screen(pt.hour, pt.value, state.curve_tab);
            LineTo(dc, px, py);
        }
        let last = &pts[pts.len() - 1];
        let (xl, yl) = curve_to_screen(last.hour, last.value, state.curve_tab);
        MoveToEx(dc, xl, yl, std::ptr::null_mut());
        LineTo(dc, CG_R, yl);
        SelectObject(dc, old_pen);
        DeleteObject(curve_pen);
    }

    // Draw control points as circles.
    for (i, pt) in pts.iter().enumerate() {
        let (px, py) = curve_to_screen(pt.hour, pt.value, state.curve_tab);
        let hovering = state.hovered == HIT_CURVE_PT + i as u8;
        let dragging = state.curve_drag == Some(i);
        let (fill, ring, ring_w) = if dragging || hovering {
            (EMBER_HI, TEXT, 2)
        } else {
            (EMBER, RING_IDLE, 1)
        };
        fill_circle(dc, px, py, 7, fill, ring, ring_w);
    }

    // Reset and Save buttons.
    let reset_hover = state.hovered == HIT_CURVE_RESET;
    if reset_hover {
        solid_round(dc, &r_curve_reset(), 9, SURFACE_HI);
    }
    outline_round(dc, &r_curve_reset(), 9, SURFACE_HI, 1);
    text(dc, "Reset", &r_curve_reset(), CENTER, if reset_hover { EMBER_HI } else { TEXT }, state.f_label);

    solid_round(
        dc,
        &r_curve_save(),
        9,
        if state.hovered == HIT_CURVE_SAVE { EMBER_HI } else { EMBER },
    );
    text(dc, "Save", &r_curve_save(), CENTER, INK, state.f_value);

    // Instruction hint.
    text(
        dc,
        "Click graph to add \u{00B7} drag to move \u{00B7} right-click to remove",
        &rect(24, 400, 416, 418),
        CENTER,
        TEXT_MUTED,
        state.f_small,
    );
}

unsafe fn draw_segments(dc: Handle, state: &State) {
    let pill = rect(24, 62, 416, 96);
    solid_round(dc, &pill, 17, SURFACE);
    let active = if state.day_cycle {
        r_seg_day()
    } else {
        r_seg_const()
    };
    let inset = rect(
        active.left + 3,
        active.top + 3,
        active.right - 3,
        active.bottom - 3,
    );
    solid_round(dc, &inset, 14, EMBER);

    let day_color = if state.day_cycle { INK } else { TEXT_MUTED };
    let const_color = if state.day_cycle { TEXT_MUTED } else { INK };
    text(
        dc,
        "Day cycle",
        &r_seg_day(),
        CENTER,
        day_color,
        state.f_value,
    );
    text(
        dc,
        "Constant",
        &r_seg_const(),
        CENTER,
        const_color,
        state.f_value,
    );
}

unsafe fn draw_slider(dc: Handle, cy: i32, value: i32, min: i32, max: i32, locked: bool) {
    let groove = rect(TRACK_L, cy - 3, TRACK_R, cy + 3);
    solid_round(dc, &groove, 3, TRACK);

    let kx = knob_x(value, min, max);
    if kx > TRACK_L + 3 {
        let fill = rect(TRACK_L, cy - 3, kx, cy + 3);
        solid_round(dc, &fill, 3, if locked { TRACK_FILL_OFF } else { EMBER });
    }
    let (knob, ring) = if locked {
        (KNOB_OFF, TRACK)
    } else {
        (EMBER_HI, EMBER)
    };
    fill_circle(dc, kx, cy, 10, knob, ring, 2);
}

unsafe fn draw_close(dc: Handle, hover: bool) {
    draw_cross(dc, &r_close(), 7, 2, if hover { EMBER } else { TEXT_MUTED });
}

/// An X inside a rect, inset from the edges. Used for the close button and the
/// per-binding clear buttons.
unsafe fn draw_cross(dc: Handle, rc: &Rect, inset: i32, width: i32, color: u32) {
    let pen = CreatePen(0, width, color);
    let old = SelectObject(dc, pen);
    let (l, t, r, b) = (
        rc.left + inset,
        rc.top + inset,
        rc.right - inset,
        rc.bottom - inset,
    );
    MoveToEx(dc, l, t, std::ptr::null_mut());
    LineTo(dc, r, b);
    MoveToEx(dc, r, t, std::ptr::null_mut());
    LineTo(dc, l, b);
    SelectObject(dc, old);
    DeleteObject(pen);
}


/// A left chevron that returns from the bindings panel to the main page.
unsafe fn draw_back(dc: Handle, hover: bool) {
    let rc = r_back();
    let color = if hover { EMBER } else { TEXT };
    let pen = CreatePen(0, 2, color);
    let old = SelectObject(dc, pen);
    let cx = (rc.left + rc.right) / 2 + 2;
    let cy = (rc.top + rc.bottom) / 2;
    MoveToEx(dc, cx + 4, cy - 8, std::ptr::null_mut());
    LineTo(dc, cx - 4, cy);
    LineTo(dc, cx + 4, cy + 8);
    SelectObject(dc, old);
    DeleteObject(pen);
}

/// The bindings page: a back chevron, a title, and one row per action with its
/// current combo (or "Click to set") and a clear button.
unsafe fn draw_bindings(dc: Handle, state: &State) {
    draw_back(dc, state.hovered == HIT_BACK);
    text(
        dc,
        "Bindings",
        &rect(52, 12, 300, 42),
        LEFT,
        TEXT,
        state.f_title,
    );
    draw_close(dc, state.hovered == HIT_CLOSE);

    for (i, action) in Action::all().into_iter().enumerate() {
        let i = i as i32;
        let top = BIND_TOP + i * BIND_ROW_H;
        text(
            dc,
            action.label(),
            &rect(24, top, 176, top + 40),
            LEFT,
            TEXT,
            state.f_label,
        );

        let cell = r_bind_combo(i);
        let capturing = state.capturing == Some(i as usize);
        let bound = state.bindings.get(action);
        let hover = state.hovered == HIT_BIND0 + i as u8;
        let bg = if capturing {
            EMBER
        } else if hover {
            SURFACE_HI
        } else {
            SURFACE
        };
        solid_round(dc, &cell, 8, bg);

        let (label, color) = if capturing {
            ("Key or side button...".to_string(), INK)
        } else if let Some(trigger) = bound {
            (trigger.label(), TEXT)
        } else {
            ("Click to set".to_string(), TEXT_MUTED)
        };
        text(dc, &label, &cell, CENTER, color, state.f_value);

        if bound.is_some() && !capturing {
            let clear = r_bind_clear(i);
            let ch = state.hovered == HIT_CLEAR0 + i as u8;
            draw_cross(dc, &clear, 5, 2, if ch { EMBER } else { TEXT_MUTED });
        }
    }

    let hint_y = BIND_TOP + 5 * BIND_ROW_H + 4;
    text(
        dc,
        "Click a shortcut, then press a key combo or a side/middle mouse button. Esc cancels.",
        &rect(24, hint_y, 416, hint_y + 18),
        LEFT,
        TEXT_MUTED,
        state.f_small,
    );
}

/// The location page: back button, title, a city-name EDIT control,
/// and Set / Clear buttons.
unsafe fn draw_location_page(dc: Handle, state: &State) {
    draw_back(dc, state.hovered == HIT_BACK);
    text(
        dc,
        "Location",
        &rect(52, 12, 360, 42),
        LEFT,
        TEXT,
        state.f_title,
    );
    draw_close(dc, state.hovered == HIT_CLOSE);

    text(
        dc,
        "Type your city and Cindershift will look up your sunrise and sunset times.",
        &rect(24, 56, 416, 76),
        LEFT,
        TEXT_MUTED,
        state.f_small,
    );

    text(
        dc,
        "City",
        &rect(24, 98, 200, 116),
        LEFT,
        TEXT,
        state.f_label,
    );
    // The EDIT control paints itself — just draw the label and status text.

    if state.geocode_failed {
        text(
            dc,
            "City not found. Check the spelling and try again.",
            &rect(24, 158, 416, 176),
            LEFT,
            EMBER,
            state.f_small,
        );
    } else if let Some(ref city) = state.location_city {
        text(dc, city, &rect(24, 158, 416, 176), LEFT, TEXT_MUTED, state.f_small);
        if let (Some(lat), Some(lon)) = (state.location_lat, state.location_lon) {
            let coord_str = format!(
                "{:.4}\u{00B0}{},  {:.4}\u{00B0}{}",
                lat.abs(),
                if lat >= 0.0 { "N" } else { "S" },
                lon.abs(),
                if lon >= 0.0 { "E" } else { "W" },
            );
            text(dc, &coord_str, &rect(24, 178, 416, 196), LEFT, TEXT_MUTED, state.f_small);
        }
    }

    let set_rc = r_loc_set_btn();
    solid_round(
        dc,
        &set_rc,
        9,
        if state.hovered == HIT_SET_LOC {
            EMBER_HI
        } else {
            EMBER
        },
    );
    text(dc, "Set location", &set_rc, CENTER, INK, state.f_value);

    let clear_rc = r_loc_clear_btn();
    if state.location_lat.is_some() {
        if state.hovered == HIT_CLEAR_LOC {
            solid_round(dc, &clear_rc, 9, SURFACE);
        }
        outline_round(dc, &clear_rc, 9, SURFACE_HI, 1);
        text(dc, "Clear", &clear_rc, CENTER, TEXT, state.f_label);
    } else {
        // Dim the Clear button when there is nothing to clear.
        solid_round(dc, &clear_rc, 9, rgb(BG_TOP.0, BG_TOP.1, BG_TOP.2));
        text(dc, "Clear", &clear_rc, CENTER, TEXT_MUTED, state.f_label);
    }
}

// ── Draw helpers ─────────────────────────────────────────────────────────────

// Mountain silhouette layers drawn at the bottom of the header area (y=0..52).
// Two layers give a sense of depth: a lighter distant range and a darker
// near range. Both sit between y≈28 and y=52, well below the title text.
unsafe fn draw_header_mountains(dc: Handle) {
    let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));

    // Far range — slightly lighter, more blue-tinted
    let far_pts = [
        GdiPoint { x: 0, y: 52 },
        GdiPoint { x: 0, y: 46 },
        GdiPoint { x: 52, y: 39 },
        GdiPoint { x: 94, y: 33 },
        GdiPoint { x: 134, y: 40 },
        GdiPoint { x: 174, y: 30 },
        GdiPoint { x: 218, y: 37 },
        GdiPoint { x: 262, y: 28 },
        GdiPoint { x: 308, y: 35 },
        GdiPoint { x: 354, y: 41 },
        GdiPoint { x: 402, y: 44 },
        GdiPoint { x: 440, y: 47 },
        GdiPoint { x: 440, y: 52 },
    ];
    let far_brush = CreateSolidBrush(rgb(23, 27, 44));
    let old_brush = SelectObject(dc, far_brush);
    Polygon(dc, far_pts.as_ptr(), far_pts.len() as i32);
    SelectObject(dc, old_brush);
    DeleteObject(far_brush);

    // Near range — darker, more prominent foreground
    let near_pts = [
        GdiPoint { x: 0, y: 52 },
        GdiPoint { x: 0, y: 50 },
        GdiPoint { x: 44, y: 46 },
        GdiPoint { x: 88, y: 41 },
        GdiPoint { x: 128, y: 47 },
        GdiPoint { x: 164, y: 38 },
        GdiPoint { x: 204, y: 43 },
        GdiPoint { x: 248, y: 35 },
        GdiPoint { x: 292, y: 42 },
        GdiPoint { x: 338, y: 47 },
        GdiPoint { x: 384, y: 49 },
        GdiPoint { x: 440, y: 51 },
        GdiPoint { x: 440, y: 52 },
    ];
    let near_brush = CreateSolidBrush(rgb(14, 16, 26));
    let old_brush = SelectObject(dc, near_brush);
    Polygon(dc, near_pts.as_ptr(), near_pts.len() as i32);
    SelectObject(dc, old_brush);
    DeleteObject(near_brush);

    SelectObject(dc, old_pen);
}

unsafe fn solid_round(dc: Handle, rc: &Rect, radius: i32, color: u32) {
    let brush = CreateSolidBrush(color);
    let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
    let old_brush = SelectObject(dc, brush);
    RoundRect(dc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    DeleteObject(brush);
}

unsafe fn outline_round(dc: Handle, rc: &Rect, radius: i32, color: u32, width: i32) {
    let pen = CreatePen(0, width, color);
    let old_pen = SelectObject(dc, pen);
    let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
    RoundRect(dc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    DeleteObject(pen);
}

unsafe fn fill_circle(dc: Handle, cx: i32, cy: i32, r: i32, fill: u32, ring: u32, ring_w: i32) {
    let pen = if ring_w > 0 {
        CreatePen(0, ring_w, ring)
    } else {
        GetStockObject(NULL_PEN)
    };
    let brush = CreateSolidBrush(fill);
    let old_pen = SelectObject(dc, pen);
    let old_brush = SelectObject(dc, brush);
    Ellipse(dc, cx - r, cy - r, cx + r, cy + r);
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    DeleteObject(brush);
    if ring_w > 0 {
        DeleteObject(pen);
    }
}

unsafe fn text(dc: Handle, s: &str, rc: &Rect, flags: u32, color: u32, font: Handle) {
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, color);
    SelectObject(dc, font);
    let mut r = *rc;
    let w = wide(s);
    DrawTextW(dc, w.as_ptr(), -1, &mut r, flags);
}

fn local_hour() -> f32 {
    let mut t: SystemTime = unsafe { mem::zeroed() };
    unsafe {
        GetLocalTime(&mut t);
    }
    t.hour as f32 + t.min as f32 / 60.0
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
