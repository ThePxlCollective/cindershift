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
use std::sync::{Arc, Mutex};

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
const PREVIEW_TIMER: usize = 2; // throttles SetDeviceGammaRamp calls while dragging

// Signal (no payload) posted to the settings window by a geocode worker thread
// when a location lookup finishes. The result itself is handed over through the
// window's owned `geocode_slot`; this message only wakes the UI to drain it.
// WM_APP is the base for app-defined messages.
const WM_APP_GEOCODE_DONE: u32 = 0x8000 + 20;
// Posted by the location text field's subclass when the user presses Enter, so
// Enter submits the lookup just like clicking Set (and the field does not beep).
const WM_APP_LOC_SUBMIT: u32 = 0x8000 + 21;

const WM_CHAR: u32 = 0x0102;
const VK_RETURN_CHAR: usize = 0x0D;
const GWLP_WNDPROC: i32 = -4;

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
const DT_WORDBREAK: u32 = 0x0010;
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
const HIT_QUIT: u8 = 10;
const HIT_TUT: u8 = 11; // "Tutorial" button in the header
const HIT_TUT_NEXT: u8 = 12;
const HIT_TUT_BACK: u8 = 13;
const HIT_TUT_SKIP: u8 = 14;
const HIT_TUT_SETLOC: u8 = 15; // "Set" button on the tutorial location step
const HIT_TUT_SKIPLOC: u8 = 16; // "Skip for now" link, shown only after a failed lookup
const HIT_GEAR: u8 = 9;
const HIT_BACK: u8 = 20;
const HIT_SWATCH0: u8 = 30; // + index (0..3)
const HIT_BIND0: u8 = 40; // + index (0..4), the combo cell
const HIT_CLEAR0: u8 = 50; // + index (0..4), the clear x
const HIT_LOC_CHANGE: u8 = 60; // "Set..." link on location row
const HIT_SET_LOC: u8 = 62; // Set button on location page
const HIT_CLEAR_LOC: u8 = 63; // Clear button on location page

// Bindings page geometry.
const BIND_TOP: i32 = 68;
const BIND_ROW_H: i32 = 54;

/// Which page of the card is showing.
const PAGE_MAIN: u8 = 0;
const PAGE_BINDINGS: u8 = 1;
const PAGE_LOCATION: u8 = 2;
const PAGE_TUTORIAL: u8 = 3;

/// The first-run tutorial, shown one card at a time. Kept short and plain: a
/// title and a couple of sentences each, matching the campfire look of the rest.
const TUTORIAL_SLIDES: [(&str, &str); 7] = [
    (
        "Welcome to Cindershift",
        "Cindershift warms and dims your screen through the day, and gives you a true red light at night to ease eye strain and protect your sleep. Here is a quick tour.",
    ),
    (
        "Day cycle or Constant",
        "Day cycle shifts warmth and brightness on its own as the day goes on. Constant holds one warmth and brightness that you choose. Switch between them with the toggle at the top.",
    ),
    (
        "Warmth and brightness",
        "The two sliders set how warm and how bright the screen is. Brightness can go dimmer than your monitor normally allows, which helps with strain late at night.",
    ),
    (
        "Red light modes",
        "The swatches turn on a true red light mode: monochrome, pure red, or amber. Cycle them anytime with Ctrl+Alt+R. Try each and keep whichever is easiest on your eyes.",
    ),
    (
        "It lives in the tray",
        "Cindershift runs quietly in the system tray and starts with Windows. Click its icon whenever you want to open these settings. It only changes your screen while it is running.",
    ),
    (
        "Set your location (optional)",
        "Day cycle can follow your local sunrise and sunset. Type latitude, longitude and press Set to stay fully offline. Or enter a postal code or place name: pressing Set then sends only what you typed to OpenStreetMap over HTTPS to find its coordinates, and only when you press it. You can skip this and set it later.",
    ),
    (
        "Your screen is safe",
        "Whenever you quit, using the Restore original screen option, the tray menu, or Ctrl+Alt+Q, your screen returns exactly to how it was before. Nothing is left behind.",
    ),
];

/// Index of the interactive location step inside `TUTORIAL_SLIDES`.
const TUT_LOC_STEP: usize = 5;

struct State {
    day_cycle: bool,
    warmth: i32,
    bright: i32,
    active_mode: usize,
    drag: u8, // HIT_WARMTH / HIT_BRIGHT while dragging, else HIT_NONE
    hovered: u8,
    page: u8,                 // PAGE_MAIN, PAGE_BINDINGS, PAGE_LOCATION, or PAGE_TUTORIAL
    tutorial_step: usize,     // which tutorial slide is showing
    tutorial_can_skip: bool,  // true on replay (Skip/close allowed), false on first run
    bindings: Bindings,       // working copy, saved as it changes
    capturing: Option<usize>, // index into Action::all() waiting for a key press
    bind_conflict: Option<Action>, // the action already using a just-attempted trigger
    last_bright: i32,         // last brightness seen from the runtime (to spot hotkey changes)
    last_warmth: i32,         // last warmth seen from the runtime
    location_lat: Option<f64>,
    location_lon: Option<f64>,
    location_city: Option<String>, // display name from geocoding
    geocode_failed: bool,          // true after a failed city lookup
    geocode_error: Option<crate::geocode::GeocodeError>, // why the last lookup failed
    looking_up: bool,              // a geocode worker is in flight
    // Owned hand-off slot for the geocode worker's result. The worker holds a
    // clone of this Arc and writes into it; the window drains it on the signal
    // message. Ownership is the Arc itself, so the result is freed deterministically
    // when both sides drop their clone — no raw pointers cross the thread boundary.
    geocode_slot: Arc<Mutex<Option<GeocodeOutcome>>>,
    edit_city: HWND,  // null except when PAGE_LOCATION is showing
    hbr_edit: Handle, // background brush for EDIT controls (campfire palette)
    f_title: Handle,
    f_label: Handle,
    f_value: Handle,
    f_small: Handle,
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
    fn PostMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> BOOL;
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
    fn GetParent(hwnd: HWND) -> HWND;
    fn CallWindowProcW(prev: isize, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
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
    fn GetSystemTime(t: *mut SystemTime);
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
            match wp {
                SYNC_TIMER => on_timer(hwnd),
                PREVIEW_TIMER => push_preview(hwnd),
                _ => {}
            }
            0
        }
        WM_APP_GEOCODE_DONE => {
            on_geocode_done(hwnd);
            0
        }
        WM_APP_LOC_SUBMIT => {
            on_location_submit(hwnd);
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

    let config = Config::load();
    let engaged = config.engaged;

    let state = Box::new(State {
        day_cycle: init[2] != 0,
        warmth: init[0],
        bright: init[1],
        active_mode: crate::runtime::current_red_mode(),
        drag: HIT_NONE,
        hovered: HIT_NONE,
        // On a fresh install the tutorial has not been seen, so open straight onto
        // it with no way to skip. Once seen, open normally on the main page.
        page: if config.tutorial_seen {
            PAGE_MAIN
        } else {
            PAGE_TUTORIAL
        },
        tutorial_step: 0,
        tutorial_can_skip: config.tutorial_seen,
        bindings: config.bindings,
        capturing: None,
        bind_conflict: None,
        last_bright: crate::runtime::current_bright(),
        last_warmth: crate::runtime::current_warmth(),
        location_lat: config.location.as_ref().map(|l| l.latitude),
        location_lon: config.location.as_ref().map(|l| l.longitude),
        location_city: config.location.as_ref().and_then(|l| l.city_name.clone()),
        geocode_failed: false,
        geocode_error: None,
        looking_up: false,
        geocode_slot: Arc::new(Mutex::new(None)),
        edit_city: std::ptr::null_mut(),
        hbr_edit: CreateSolidBrush(SURFACE),
        f_title: mkfont(-22, 600),
        f_label: mkfont(-16, 500),
        f_value: mkfont(-16, 600),
        f_small: mkfont(-13, 400),
        saved: false,
    });
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);

    // Poll the runtime a few times a second so the card follows the hotkeys.
    SetTimer(hwnd, SYNC_TIMER, 150, std::ptr::null());

    // Pause the runtime's 60-second cycle tick so it cannot race the live preview.
    if crate::runtime::runtime_running() {
        crate::runtime::set_settings_open(true);
    }
    // Only start previewing on the screen if the effect is already on. On a fresh
    // install (not engaged) the screen stays untouched until the user adjusts it.
    if engaged {
        push_preview(hwnd);
    }
    0
}

unsafe fn on_destroy(hwnd: HWND) -> LRESULT {
    crate::runtime::set_settings_open(false);
    KillTimer(hwnd, SYNC_TIMER);
    KillTimer(hwnd, PREVIEW_TIMER);
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if !ptr.is_null() {
        let state = Box::from_raw(ptr);
        if !state.edit_city.is_null() {
            DestroyWindow(state.edit_city);
        }
        DeleteObject(state.hbr_edit);
        for f in [state.f_title, state.f_label, state.f_value, state.f_small] {
            DeleteObject(f);
        }
    }
    // Lift any mouse-capture suppression (set while the bindings panel is open),
    // then bring the global hotkeys back in line with whatever is now saved (the
    // bindings panel suspends them while it is open to capture combos).
    crate::runtime::set_mouse_capture(false);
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
fn r_quit() -> Rect {
    rect(24, 418, 128, 450)
}
// "Tutorial" button in the header, sitting just left of the "Keys" button.
fn r_tutorial() -> Rect {
    rect(W - 208, 12, W - 112, 42)
}
// Tutorial page navigation.
fn r_tut_back() -> Rect {
    rect(32, 418, 132, 450)
}
fn r_tut_next() -> Rect {
    rect(W - 148, 418, W - 32, 450)
}
fn r_tut_skip() -> Rect {
    rect(166, 420, 274, 448)
}
// Location step: postal-code input, a Set button, and a skip-after-failure link.
fn r_tut_loc_edit() -> Rect {
    rect(40, 236, 300, 270)
}
fn r_tut_loc_set() -> Rect {
    rect(312, 236, 400, 270)
}
fn r_tut_loc_skip() -> Rect {
    rect(150, 344, 290, 366)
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
fn r_bind_combo(i: i32) -> Rect {
    let top = BIND_TOP + i * BIND_ROW_H;
    rect(176, top, 388, top + 40)
}
fn r_bind_clear(i: i32) -> Rect {
    let top = BIND_TOP + i * BIND_ROW_H;
    rect(392, top + 8, 416, top + 32)
}

fn hit_test(x: i32, y: i32) -> u8 {
    if r_close().contains(x, y) {
        return HIT_CLOSE;
    }
    if r_gear().contains(x, y) {
        return HIT_GEAR;
    }
    if r_tutorial().contains(x, y) {
        return HIT_TUT;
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
    if r_quit().contains(x, y) {
        return HIT_QUIT;
    }
    // The slider rows are hit-testable in both modes. In Day cycle they are
    // visually locked, but clicking one switches to Constant so the slider comes
    // alive instead of feeling dead (handled in on_click).
    if r_warmth_row().contains(x, y) {
        return HIT_WARMTH;
    }
    if r_bright_row().contains(x, y) {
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

fn hit_test_tutorial(x: i32, y: i32, step: usize, can_skip: bool, _loc_failed: bool) -> u8 {
    // Close and Skip-tour are only offered on a replay, never on the forced first
    // run — but "Skip location" (below) is always available on the location step.
    if can_skip && r_close().contains(x, y) {
        return HIT_CLOSE;
    }
    if step == TUT_LOC_STEP {
        if r_tut_loc_set().contains(x, y) {
            return HIT_TUT_SETLOC;
        }
        // Always offer to skip the location step, so onboarding never requires a
        // location or any network access to complete.
        if r_tut_loc_skip().contains(x, y) {
            return HIT_TUT_SKIPLOC;
        }
    } else if can_skip && r_tut_skip().contains(x, y) {
        return HIT_TUT_SKIP;
    }
    if step > 0 && r_tut_back().contains(x, y) {
        return HIT_TUT_BACK;
    }
    if r_tut_next().contains(x, y) {
        return HIT_TUT_NEXT;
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
    if state.page == PAGE_TUTORIAL {
        on_tutorial_click(hwnd, state, x, y);
        return;
    }

    match hit_test(x, y) {
        HIT_CLOSE => {
            DestroyWindow(hwnd);
        }
        HIT_TUT => {
            // Replay the tutorial. Skip/close are allowed this time.
            state.page = PAGE_TUTORIAL;
            state.tutorial_step = 0;
            state.tutorial_can_skip = true;
            repaint(hwnd);
        }
        HIT_GEAR => {
            // Open the bindings panel and drop the global hotkeys so every combo
            // reaches this window for capture. Also suppress mouse-button dispatch
            // in the runtime so pressing a side button to bind it cannot also fire
            // that button's existing action.
            state.page = PAGE_BINDINGS;
            state.capturing = None;
            state.bind_conflict = None;
            crate::runtime::request_suspend_hotkeys();
            crate::runtime::set_mouse_capture(true);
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
            // Touching a slider in Day cycle switches to Constant so it comes alive.
            state.day_cycle = false;
            state.drag = HIT_WARMTH;
            SetCapture(hwnd);
            state.warmth = value_from_x(x, WARMTH_MIN, WARMTH_MAX);
            SetTimer(hwnd, PREVIEW_TIMER, 16, std::ptr::null());
            push_preview(hwnd);
            repaint(hwnd);
        }
        HIT_BRIGHT => {
            state.day_cycle = false;
            state.drag = HIT_BRIGHT;
            SetCapture(hwnd);
            state.bright = value_from_x(x, BRIGHT_MIN, BRIGHT_MAX);
            SetTimer(hwnd, PREVIEW_TIMER, 16, std::ptr::null());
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
        HIT_QUIT => {
            // Shut Cindershift down entirely: tell the running app to quit (which
            // restores the screen), then close this window.
            crate::runtime::request_quit();
            DestroyWindow(hwnd);
        }
        h if (HIT_SWATCH0..HIT_SWATCH0 + 4).contains(&h) => {
            // Ignore swatch clicks when red modes cannot take effect, so the UI
            // never implies a change that did not happen.
            if crate::runtime::red_modes_available() {
                let index = (h - HIT_SWATCH0) as usize;
                state.active_mode = index;
                crate::runtime::request_red_mode(index);
                repaint(hwnd);
            }
        }
        HIT_LOC_CHANGE => {
            navigate_to_location(hwnd, state);
        }
        _ => {}
    }
}

/// A click while the first-run tutorial is showing.
unsafe fn on_tutorial_click(hwnd: HWND, state: &mut State, x: i32, y: i32) {
    match hit_test_tutorial(
        x,
        y,
        state.tutorial_step,
        state.tutorial_can_skip,
        state.geocode_failed,
    ) {
        HIT_TUT_BACK => {
            if state.tutorial_step > 0 {
                tutorial_leave_step(state);
                state.tutorial_step -= 1;
                tutorial_enter_step(hwnd, state);
                repaint(hwnd);
            }
        }
        HIT_TUT_NEXT => {
            // The location step must have a location before it lets you continue.
            if state.tutorial_step == TUT_LOC_STEP && state.location_lat.is_none() {
                return;
            }
            if state.tutorial_step + 1 < TUTORIAL_SLIDES.len() {
                tutorial_leave_step(state);
                state.tutorial_step += 1;
                tutorial_enter_step(hwnd, state);
                repaint(hwnd);
            } else {
                finish_tutorial(state);
                state.page = PAGE_MAIN;
                repaint(hwnd);
            }
        }
        HIT_TUT_SETLOC => {
            // Resolve the entered text: coordinates are set offline; a place name
            // is looked up on a worker thread (disclosed beside the button).
            if let Some(text) = read_edit_str(state.edit_city) {
                start_geocode(hwnd, state, &text);
            }
        }
        // "Skip location" — always available on the location step so nobody is
        // ever forced to set a location or go online to finish onboarding.
        HIT_TUT_SKIPLOC => {
            if state.tutorial_step + 1 < TUTORIAL_SLIDES.len() {
                tutorial_leave_step(state);
                state.tutorial_step += 1;
                tutorial_enter_step(hwnd, state);
                repaint(hwnd);
            }
        }
        // Skip and close are only reachable on a replay, never on first run.
        HIT_TUT_SKIP => {
            tutorial_leave_step(state);
            state.page = PAGE_MAIN;
            repaint(hwnd);
        }
        HIT_CLOSE => {
            DestroyWindow(hwnd);
        }
        _ => {}
    }
}

/// Set up whatever a tutorial step needs when it becomes visible. Only the
/// location step needs anything: a postal-code text box.
unsafe fn tutorial_enter_step(hwnd: HWND, state: &mut State) {
    if state.tutorial_step == TUT_LOC_STEP {
        state.geocode_failed = false;
        let inst = GetModuleHandleW(std::ptr::null());
        let rc = r_tut_loc_edit();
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
        subclass_location_edit(state.edit_city);
        SetFocus(state.edit_city);
    }
}

/// Tear down whatever a tutorial step created before leaving it.
unsafe fn tutorial_leave_step(state: &mut State) {
    if state.tutorial_step == TUT_LOC_STEP && !state.edit_city.is_null() {
        DestroyWindow(state.edit_city);
        state.edit_city = std::ptr::null_mut();
    }
}

/// Record that the tutorial has been completed so it never auto-plays again. Saved
/// on its own so it sticks whether or not the user later saves other settings.
fn finish_tutorial(state: &mut State) {
    state.tutorial_can_skip = true;
    let mut config = Config::load();
    if !config.tutorial_seen {
        config.tutorial_seen = true;
        config.save();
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
            state.bind_conflict = None;
            crate::runtime::set_mouse_capture(false);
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
            state.bind_conflict = None;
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
            // Coordinates resolve offline; a place name is looked up on a worker
            // thread. Either way we stay on the page so the user can see the
            // resolved location before going back.
            if let Some(text) = read_edit_str(state.edit_city) {
                start_geocode(hwnd, state, &text);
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

    subclass_location_edit(state.edit_city);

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

/// Subclass a location EDIT control so pressing Enter submits the lookup (like
/// clicking Set) instead of the control beeping. The control's original window
/// procedure is stashed in its own `GWLP_USERDATA` (free on a plain EDIT) and
/// chained for every other message.
unsafe fn subclass_location_edit(edit: HWND) {
    // Install our WNDPROC and stash the original in the edit's own USERDATA. The
    // WNDPROC is handed to SetWindowLongPtrW as the raw pointer it expects: coerce
    // the fn item to a data pointer, then to the isize the API takes.
    let proc = location_edit_proc as *const c_void as isize;
    let orig = SetWindowLongPtrW(edit, GWLP_WNDPROC, proc);
    SetWindowLongPtrW(edit, GWLP_USERDATA, orig);
}

unsafe extern "system" fn location_edit_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    let orig = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    // Enter arrives as WM_CHAR with the carriage-return code. Swallow it (so the
    // single-line edit does not beep) and ask the parent window to submit.
    if msg == WM_CHAR && wp == VK_RETURN_CHAR {
        let parent = GetParent(hwnd);
        if !parent.is_null() {
            PostMessageW(parent, WM_APP_LOC_SUBMIT, 0, 0);
        }
        return 0;
    }
    CallWindowProcW(orig, hwnd, msg, wp, lp)
}

/// Submit the location field's current text (from Enter or the Set button).
unsafe fn on_location_submit(hwnd: HWND) {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return;
    }
    let state = &mut *ptr;
    if state.edit_city.is_null() {
        return; // not on a page with a location field
    }
    if let Some(text) = read_edit_str(state.edit_city) {
        start_geocode(hwnd, state, &text);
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

/// A short human-readable summary of the current location: its place name if one
/// was resolved by lookup, otherwise the coordinates (the manual-entry case).
fn location_summary(state: &State) -> String {
    if let Some(ref city) = state.location_city {
        city.split(',')
            .take(2)
            .collect::<Vec<_>>()
            .join(",")
            .trim()
            .to_string()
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
    }
}

/// The result of a geocode lookup, handed from a worker thread back to the
/// settings window as an owned, heap-allocated value (see `start_geocode`).
enum GeocodeOutcome {
    Found(f64, f64, String),
    Failed(crate::geocode::GeocodeError),
}

/// Parse a manually typed "lat, lon" (comma- or whitespace-separated) into valid
/// coordinates. This path makes no network request at all — it is the offline,
/// manual location entry. Returns None when the text is not a coordinate pair.
fn parse_coords(text: &str) -> Option<(f64, f64)> {
    let cleaned = text.replace(',', " ");
    let mut parts = cleaned.split_whitespace();
    let lat: f64 = parts.next()?.parse().ok()?;
    let lon: f64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None; // more than two numbers — not a coordinate pair
    }
    if crate::geocode::valid_coords(lat, lon) {
        Some((lat, lon))
    } else {
        None
    }
}

/// Act on the text the user entered for a location.
///
/// If it parses as a coordinate pair we set it directly with no network access
/// (the manual path). Otherwise we treat it as a place / postal query and hand it
/// to a background worker so the window thread never blocks on the HTTPS request.
/// The disclosure that a place lookup goes to OpenStreetMap is shown next to the
/// button, so pressing it is the user's explicit, informed action.
unsafe fn start_geocode(hwnd: HWND, state: &mut State, query: &str) {
    let query = query.trim();
    if query.is_empty() || state.looking_up {
        return;
    }

    // Manual coordinate entry: no request, resolved immediately.
    if let Some((lat, lon)) = parse_coords(query) {
        state.location_lat = Some(lat);
        state.location_lon = Some(lon);
        state.location_city = None; // manual coords have no place name
        state.geocode_failed = false;
        state.geocode_error = None;
        save_location(state);
        repaint(hwnd);
        return;
    }

    // Place / postal lookup: dispatch to a worker thread.
    state.looking_up = true;
    state.geocode_failed = false;
    state.geocode_error = None;
    repaint(hwnd);

    // Ownership / lifetime: the worker owns its copy of `query` and a clone of the
    // result slot (`Arc<Mutex<Option<GeocodeOutcome>>>`). When the lookup finishes
    // it writes the owned outcome into the slot and posts a *signal-only* message
    // (no pointer, no data in WPARAM/LPARAM) to wake the window. The result is owned
    // by the Arc, so it is freed deterministically when the last clone drops —
    // whether that is the window (on close) or the worker (after it writes). This
    // removes every hazard of the old raw-pointer hand-off:
    //   * Window closes before the message is processed: the signal is dropped,
    //     and the outcome is freed when the Arc clones drop. No leak.
    //   * HWND is reused by a new window: the signal reaches a *different* State
    //     with its *own* slot, which is empty, so it is a harmless no-op. The old
    //     outcome is still freed via its own Arc. No stale pointer is ever read.
    // The HWND is moved as a `usize` so the closure is `Send`; it is used only to
    // post the wakeup and is never dereferenced by the worker.
    let hwnd_bits = hwnd as usize;
    let owned_query = query.to_string();
    let slot = Arc::clone(&state.geocode_slot);
    std::thread::spawn(move || {
        let outcome = match crate::geocode::lookup_postal(&owned_query) {
            Ok((lat, lon, name)) => GeocodeOutcome::Found(lat, lon, name),
            Err(e) => GeocodeOutcome::Failed(e),
        };
        if let Ok(mut guard) = slot.lock() {
            *guard = Some(outcome);
        }
        // SAFETY: posting a data-free thread message to our own process. If the
        // window is gone the post simply fails and the slot is freed with the Arc.
        unsafe {
            PostMessageW(hwnd_bits as HWND, WM_APP_GEOCODE_DONE, 0, 0);
        }
    });
}

/// Handle a finished geocode lookup signalled by the worker thread. Drains the
/// owned result slot and updates the location state. Carries no pointer, so a
/// signal delivered to a stale or reused window simply finds an empty slot.
unsafe fn on_geocode_done(hwnd: HWND) {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return;
    }
    let state = &mut *ptr;
    let Some(outcome) = state.geocode_slot.lock().ok().and_then(|mut g| g.take()) else {
        return; // no result waiting (e.g. a signal to a reused window)
    };
    state.looking_up = false;
    match outcome {
        GeocodeOutcome::Found(lat, lon, name) => {
            state.location_lat = Some(lat);
            state.location_lon = Some(lon);
            state.location_city = Some(name);
            state.geocode_failed = false;
            state.geocode_error = None;
            save_location(state);
        }
        GeocodeOutcome::Failed(err) => {
            state.geocode_failed = true;
            state.geocode_error = Some(err);
        }
    }
    repaint(hwnd);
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
    assign_binding(hwnd, state, index, Trigger::Key(combo));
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
    assign_binding(hwnd, state, index, Trigger::Mouse(btn));
}

/// Assign a captured trigger to the action at `index`, unless it duplicates
/// another action's binding. On a conflict nothing is changed and the clashing
/// action is remembered so the panel can say which one already uses it — the
/// duplicate is caught here, before it would ever reach `RegisterHotKey`.
unsafe fn assign_binding(hwnd: HWND, state: &mut State, index: usize, trigger: Trigger) {
    let action = Action::all()[index];
    if let Some(other) = state.bindings.action_using(trigger, action) {
        state.bind_conflict = Some(other);
        // Stay armed so the user can immediately try a different key or button.
        repaint(hwnd);
        return;
    }
    state.bindings.set(action, trigger);
    state.bind_conflict = None;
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
            changed = true;
        }
        let rw = crate::runtime::current_warmth();
        if rw != state.last_warmth {
            state.last_warmth = rw;
            state.warmth = rw.clamp(WARMTH_MIN, WARMTH_MAX);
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
        repaint(hwnd);
    } else if state.drag == HIT_BRIGHT {
        state.bright = value_from_x(x, BRIGHT_MIN, BRIGHT_MAX);
        repaint(hwnd);
    } else {
        let h = match state.page {
            PAGE_BINDINGS => hit_test_bindings(x, y),
            PAGE_LOCATION => hit_test_location(x, y),
            PAGE_TUTORIAL => hit_test_tutorial(
                x,
                y,
                state.tutorial_step,
                state.tutorial_can_skip,
                state.geocode_failed,
            ),
            _ => hit_test(x, y),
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
        KillTimer(hwnd, PREVIEW_TIMER);
        push_preview(hwnd);
        ReleaseCapture();
    }
}

unsafe fn save(state: &mut State) {
    let mut config = Config::load();
    // Always remember the Constant values so they survive Day cycle.
    config.const_warmth = state.warmth as f32;
    config.const_bright = state.bright as f32 / 100.0;
    if state.day_cycle {
        let (w, b) = crate::config::default_day_curves();
        config.warmth = w;
        config.brightness = b;
    } else {
        config.warmth = Curve::new(vec![(0.0, state.warmth as f32)]);
        config.brightness = Curve::new(vec![(0.0, state.bright as f32 / 100.0)]);
    }
    // Saving turns the effect on: from here the runtime drives the screen.
    config.engaged = true;
    config.save();
    state.saved = true;
}

/// The warmth and brightness to show right now: the day curve's current value in
/// Day cycle mode, or the held constant values otherwise. Day cycle never mutates
/// the constant values, so switching back to Constant restores them intact.
fn shown_values(state: &State) -> (i32, i32) {
    if state.day_cycle {
        // Use the same location-aware day curves the running app applies, so the
        // preview matches exactly what happens after saving.
        let location = state.location_lat.zip(state.location_lon);
        let (y, m, d) = local_date();
        let (wc, bc) = crate::config::day_curves_for(location, y, m, d, utc_offset_hours());
        let t = target_at(&wc, &bc, local_hour());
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
    if state.page == PAGE_TUTORIAL {
        draw_tutorial_page(dc, state);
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
    let tut_color = if state.hovered == HIT_TUT {
        EMBER
    } else {
        TEXT_MUTED
    };
    text(
        dc,
        "Tutorial",
        &r_tutorial(),
        CENTER,
        tut_color,
        state.f_small,
    );
    let keys_color = if state.hovered == HIT_GEAR {
        EMBER
    } else {
        TEXT_MUTED
    };
    text(dc, "Keys", &r_gear(), CENTER, keys_color, state.f_small);
    draw_close(dc, state.hovered == HIT_CLOSE);

    // Segmented mode toggle.
    draw_segments(dc, state);

    // Hint line that explains the current mode.
    let hint_day_loc;
    let hint = if state.day_cycle {
        let location = state.location_lat.zip(state.location_lon);
        let (y, m, d) = local_date();
        if let Some(set) = crate::config::sunset_hour(location, y, m, d, utc_offset_hours()) {
            // Show the sunset so it is clear the day cycle is neutral by day and
            // only warms and dims around sunset — not just because it is "evening".
            hint_day_loc = format!(
                "Day cycle: neutral by day, warms and dims around sunset ({}).",
                fmt_hour(set)
            );
            hint_day_loc.as_str()
        } else {
            "Day cycle follows the built-in curve. Tap a slider to switch to Constant."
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

    // Red-mode swatches. When the Magnification color transform is unavailable,
    // the modes cannot take effect, so say so plainly and show them inert rather
    // than letting a click imply the screen changed.
    let red_ok = crate::runtime::red_modes_available();
    text(
        dc,
        "Red mode",
        &rect(24, 270, 220, 290),
        LEFT,
        TEXT,
        state.f_label,
    );
    if !red_ok {
        text(
            dc,
            "Unavailable on this PC",
            &rect(150, 270, 416, 290),
            RIGHT,
            TEXT_MUTED,
            state.f_small,
        );
    }
    for i in 0..4 {
        let rc = r_swatch(i);
        let cx = (rc.left + rc.right) / 2;
        let cy = (rc.top + rc.bottom) / 2;
        let active = red_ok && state.active_mode == i as usize;
        let hover = red_ok && state.hovered == HIT_SWATCH0 + i as u8;
        let (ring, ring_w) = if active {
            (EMBER_HI, 3)
        } else if hover {
            (SURFACE_HI, 2)
        } else {
            (RING_IDLE, 2)
        };
        // Grey the swatch fills out when red modes cannot be applied.
        let fill = if red_ok {
            SWATCH_COLORS[i as usize]
        } else {
            rgb(70, 66, 62)
        };
        fill_circle(dc, cx, cy, 18, fill, ring, ring_w);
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

    // Quit button (bottom-left): shuts Cindershift down entirely.
    let quit = r_quit();
    if state.hovered == HIT_QUIT {
        solid_round(dc, &quit, 9, rgb(140, 54, 50));
    }
    outline_round(dc, &quit, 9, SURFACE_HI, 1);
    let quit_color = if state.hovered == HIT_QUIT {
        TEXT
    } else {
        TEXT_MUTED
    };
    text(dc, "Quit", &quit, CENTER, quit_color, state.f_label);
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

unsafe fn draw_tutorial_page(dc: Handle, state: &State) {
    let step = state.tutorial_step.min(TUTORIAL_SLIDES.len() - 1);
    let (title, body) = TUTORIAL_SLIDES[step];
    let last = step + 1 == TUTORIAL_SLIDES.len();

    // The close ✕ is only offered on a replay, never on the forced first run.
    if state.tutorial_can_skip {
        draw_close(dc, state.hovered == HIT_CLOSE);
    }

    let on_location = step == TUT_LOC_STEP;
    let loc_set = state.location_lat.is_some();

    // Title.
    text(
        dc,
        title,
        &rect(32, 84, W - 32, 128),
        CENTER,
        TEXT,
        state.f_title,
    );

    if on_location {
        // Privacy explanation, kept small to leave room for the input below.
        text(
            dc,
            body,
            &rect(40, 132, W - 40, 232),
            DT_LEFT | DT_WORDBREAK,
            TEXT,
            state.f_small,
        );
        // The postal-code EDIT control paints itself; draw its Set button. While a
        // lookup is in flight the button dims so it reads as busy.
        let setb = r_tut_loc_set();
        let fill = if state.looking_up {
            SURFACE
        } else if state.hovered == HIT_TUT_SETLOC {
            EMBER_HI
        } else {
            EMBER
        };
        solid_round(dc, &setb, 9, fill);
        let set_color = if state.looking_up { TEXT_MUTED } else { INK };
        text(dc, "Set", &setb, CENTER, set_color, state.f_value);

        // Status under the input: looking-up, an error, or the resolved place.
        let status_rc = rect(40, 288, W - 40, 330);
        if state.looking_up {
            text(
                dc,
                "Looking up that place with OpenStreetMap...",
                &status_rc,
                DT_LEFT | DT_WORDBREAK,
                EMBER,
                state.f_small,
            );
        } else if state.geocode_failed {
            let msg = state
                .geocode_error
                .map(|e| e.message())
                .unwrap_or("Couldn't find that place. Check it, or enter coordinates.");
            text(
                dc,
                msg,
                &status_rc,
                DT_LEFT | DT_WORDBREAK,
                TEXT_MUTED,
                state.f_small,
            );
        } else if loc_set {
            let msg = format!("Location set: {}", location_summary(state));
            text(
                dc,
                &msg,
                &status_rc,
                DT_LEFT | DT_WORDBREAK,
                EMBER,
                state.f_small,
            );
        }

        // "Skip location" is always available so onboarding never requires a
        // location or any network access.
        let skip = r_tut_loc_skip();
        let color = if state.hovered == HIT_TUT_SKIPLOC {
            TEXT
        } else {
            TEXT_MUTED
        };
        text(dc, "Skip location", &skip, CENTER, color, state.f_small);
    } else {
        text(
            dc,
            body,
            &rect(40, 150, W - 40, 344),
            DT_LEFT | DT_WORDBREAK,
            TEXT,
            state.f_label,
        );
    }

    // Progress dots, one per slide, the current one lit.
    let n = TUTORIAL_SLIDES.len() as i32;
    let spacing = 20;
    let start_x = W / 2 - (n - 1) * spacing / 2;
    let dot_y = 380;
    for i in 0..n {
        let cx = start_x + i * spacing;
        let color = if i as usize == step {
            EMBER
        } else {
            SURFACE_HI
        };
        solid_round(dc, &rect(cx - 3, dot_y - 3, cx + 3, dot_y + 3), 3, color);
    }

    // Back (hidden on the first slide).
    if step > 0 {
        let back = r_tut_back();
        if state.hovered == HIT_TUT_BACK {
            solid_round(dc, &back, 9, SURFACE);
        }
        outline_round(dc, &back, 9, SURFACE_HI, 1);
        text(dc, "Back", &back, CENTER, TEXT, state.f_label);
    }

    // Next / Got it. On the location step it stays disabled until a location is set.
    let next = r_tut_next();
    let enabled = !on_location || loc_set;
    let fill = if !enabled {
        SURFACE
    } else if state.hovered == HIT_TUT_NEXT {
        EMBER_HI
    } else {
        EMBER
    };
    solid_round(dc, &next, 9, fill);
    let label = if last { "Got it" } else { "Next \u{25b8}" };
    let label_color = if enabled { INK } else { TEXT_MUTED };
    text(dc, label, &next, CENTER, label_color, state.f_value);

    // Skip-tour link (replay only, and not on the location step).
    if state.tutorial_can_skip && !on_location {
        let skip = r_tut_skip();
        let color = if state.hovered == HIT_TUT_SKIP {
            TEXT
        } else {
            TEXT_MUTED
        };
        text(dc, "Skip tour", &skip, CENTER, color, state.f_small);
    }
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

        // Flag a key binding the OS refused to register (in use by another app
        // or a duplicate), so a silently-dead shortcut is visible here.
        let failed = crate::runtime::hotkey_failed_mask() & (1 << i) != 0;
        if failed && bound.is_some() && !capturing {
            text(
                dc,
                "not registered",
                &rect(176, top + 34, 388, top + 50),
                LEFT,
                rgb(220, 110, 90),
                state.f_small,
            );
        }
    }

    let hint_y = BIND_TOP + 5 * BIND_ROW_H + 4;
    // A conflict from the last capture attempt takes priority over the generic hint.
    if let Some(other) = state.bind_conflict {
        text(
            dc,
            &format!(
                "That shortcut is already used by \"{}\". Pick another.",
                other.label()
            ),
            &rect(24, hint_y, 416, hint_y + 18),
            LEFT,
            rgb(230, 150, 90),
            state.f_small,
        );
    } else {
        text(
            dc,
            "Click a shortcut, then press a key combo or a side/middle mouse button. Esc cancels.",
            &rect(24, hint_y, 416, hint_y + 18),
            LEFT,
            TEXT_MUTED,
            state.f_small,
        );
    }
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
        "Enter latitude, longitude (offline), or a postal code / place name.",
        &rect(24, 56, 416, 76),
        LEFT,
        TEXT_MUTED,
        state.f_small,
    );

    text(
        dc,
        "Location",
        &rect(24, 98, 260, 116),
        LEFT,
        TEXT,
        state.f_label,
    );
    // The EDIT control paints itself — just draw the label and status text.

    // Disclosure sits right beside the input and Set button, so a place lookup is
    // always an informed, explicit choice.
    text(
        dc,
        "A place name is sent to OpenStreetMap over HTTPS when you press Set. Coordinates stay on your machine.",
        &rect(24, 196, 416, 236),
        DT_LEFT | DT_WORDBREAK,
        TEXT_MUTED,
        state.f_small,
    );

    let status_rc = rect(24, 158, 416, 178);
    if state.looking_up {
        text(dc, "Looking up...", &status_rc, LEFT, EMBER, state.f_small);
    } else if state.geocode_failed {
        let msg = state
            .geocode_error
            .map(|e| e.message())
            .unwrap_or("Couldn't find that place. Check it, or enter coordinates.");
        text(dc, msg, &status_rc, LEFT, EMBER, state.f_small);
    } else if state.location_lat.is_some() {
        text(
            dc,
            &location_summary(state),
            &status_rc,
            LEFT,
            TEXT_MUTED,
            state.f_small,
        );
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

/// Today's local date as (year, month, day).
fn local_date() -> (i32, u32, u32) {
    let mut t: SystemTime = unsafe { mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    (t.year as i32, t.month as u32, t.day as u32)
}

/// Format a 0.0–24.0 hour as a 12-hour clock time like "8:29 PM".
fn fmt_hour(h: f32) -> String {
    let total_min = (h * 60.0).round() as i32;
    let mut hour = (total_min / 60) % 24;
    let min = total_min % 60;
    let suffix = if hour < 12 { "AM" } else { "PM" };
    if hour == 0 {
        hour = 12;
    } else if hour > 12 {
        hour -= 12;
    }
    format!("{hour}:{min:02} {suffix}")
}

/// UTC offset in fractional hours, from the difference between local and UTC time.
fn utc_offset_hours() -> f64 {
    let mut local: SystemTime = unsafe { mem::zeroed() };
    let mut utc: SystemTime = unsafe { mem::zeroed() };
    unsafe {
        GetLocalTime(&mut local);
        GetSystemTime(&mut utc);
    }
    let local_min = local.hour as f64 * 60.0 + local.min as f64;
    let utc_min = utc.hour as f64 * 60.0 + utc.min as f64;
    let mut diff = local_min - utc_min;
    if diff > 720.0 {
        diff -= 1440.0;
    }
    if diff < -720.0 {
        diff += 1440.0;
    }
    diff / 60.0
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
