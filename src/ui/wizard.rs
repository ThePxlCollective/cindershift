//! First-run setup wizard.
//!
//! When Cindershift is launched from an uninstalled location it shows this
//! window instead of silently doing nothing. The user picks which shortcuts
//! they want, clicks Install, and Cindershift sets itself up and starts running.

#![allow(clippy::upper_case_acronyms)]
#![allow(clashing_extern_declarations)]

use std::ffi::c_void;
use std::mem;

type Handle = *mut c_void;
type HWND = Handle;
type HINSTANCE = Handle;
type HICON = Handle;
type LRESULT = isize;
type WPARAM = usize;
type LPARAM = isize;

// Window messages.
const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_NCLBUTTONDOWN: u32 = 0x00A1;
const WM_NCHITTEST: u32 = 0x0084;

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_APPWINDOW: u32 = 0x0004_0000;
const CS_DROPSHADOW: u32 = 0x0002_0000;
const HTCAPTION: usize = 2;
const DEFAULT_CHARSET: u32 = 1;
const CLEARTYPE_QUALITY: u32 = 5;

// Colors — same palette as settings.rs.
const BG_TOP: u32 = rgb(14, 12, 22);
const BG_BOT: u32 = rgb(44, 28, 14);
const EMBER: u32 = rgb(210, 120, 40);
const EMBER_HI: u32 = rgb(255, 165, 60);
const TEXT: u32 = rgb(230, 218, 196);
const TEXT_MUTED: u32 = rgb(140, 128, 108);
const INK: u32 = rgb(20, 14, 8);
const SURFACE: u32 = rgb(32, 26, 18);
const SURFACE_HI: u32 = rgb(52, 42, 28);
const CHECK_BG: u32 = rgb(24, 20, 14);

const W: i32 = 440;
const H: i32 = 436;

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (b as u32) << 16 | (g as u32) << 8 | r as u32
}

// Hit-test ids.
const HIT_NONE: u8 = 0;
const HIT_CHECK_TASKBAR: u8 = 1;
const HIT_CHECK_DESKTOP: u8 = 2;
const HIT_CHECK_STARTMENU: u8 = 3;
const HIT_CHECK_AUTOSTART: u8 = 4;
const HIT_INSTALL: u8 = 10;
const HIT_SKIP: u8 = 11;
const HIT_HEADER: u8 = 20;

#[repr(C)]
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

const fn rect(l: i32, t: i32, r: i32, b: i32) -> Rect {
    Rect {
        left: l,
        top: t,
        right: r,
        bottom: b,
    }
}

#[repr(C)]
struct PaintStruct {
    hdc: Handle,
    f_erase: i32,
    rc_paint: Rect,
    f_restore: i32,
    f_inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: HINSTANCE,
    h_icon: HICON,
    h_cursor: Handle,
    hbr_background: Handle,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: HICON,
}

#[repr(C)]
struct CreateStructW {
    lp_create_params: *mut c_void,
    h_instance: HINSTANCE,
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
struct GradientRect {
    upper_left: u32,
    lower_right: u32,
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

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(cls: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex: u32,
        cls: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: Handle,
        inst: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    fn DestroyWindow(hwnd: HWND) -> i32;
    fn DefWindowProcW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    fn PostQuitMessage(code: i32);
    fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const MSG) -> i32;
    fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    fn BeginPaint(hwnd: HWND, ps: *mut PaintStruct) -> Handle;
    fn EndPaint(hwnd: HWND, ps: *const PaintStruct) -> i32;
    fn InvalidateRect(hwnd: HWND, rect: *const Rect, erase: i32) -> i32;
    fn GetWindowLongPtrW(hwnd: HWND, idx: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: HWND, idx: i32, val: isize) -> isize;
    fn GetClientRect(hwnd: HWND, rc: *mut Rect) -> i32;
    fn SendMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    fn GetCursorPos(pt: *mut Point) -> i32;
    fn ScreenToClient(hwnd: HWND, pt: *mut Point) -> i32;
    fn SetCapture(hwnd: HWND) -> HWND;
    fn ReleaseCapture() -> i32;
    fn GetSystemMetrics(idx: i32) -> i32;
    fn SetWindowPos(
        hwnd: HWND,
        hwnd_after: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn SetWindowRgn(hwnd: HWND, hrgn: Handle, redraw: i32) -> i32;
    fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    fn SetForegroundWindow(hwnd: HWND) -> i32;
    fn LoadCursorW(inst: HINSTANCE, name: *const u16) -> Handle;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: Handle) -> Handle;
    fn CreateCompatibleBitmap(hdc: Handle, w: i32, h: i32) -> Handle;
    fn SelectObject(hdc: Handle, obj: Handle) -> Handle;
    fn DeleteDC(hdc: Handle) -> i32;
    fn DeleteObject(obj: Handle) -> i32;
    fn BitBlt(
        dst: Handle,
        dx: i32,
        dy: i32,
        w: i32,
        h: i32,
        src: Handle,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> i32;
    fn SetBkMode(hdc: Handle, mode: i32) -> i32;
    fn SetTextColor(hdc: Handle, color: u32) -> u32;
    fn CreateFontW(
        h: i32,
        w: i32,
        esc: i32,
        orient: i32,
        weight: i32,
        italic: u32,
        under: u32,
        strike: u32,
        charset: u32,
        out: u32,
        clip: u32,
        qual: u32,
        pitch: u32,
        face: *const u16,
    ) -> Handle;
    fn DrawTextW(hdc: Handle, text: *const u16, len: i32, rc: *mut Rect, fmt: u32) -> i32;
    fn CreateSolidBrush(color: u32) -> Handle;
    fn FillRect(hdc: Handle, rc: *const Rect, brush: Handle) -> i32;
    fn Ellipse(hdc: Handle, l: i32, t: i32, r: i32, b: i32) -> i32;
    fn CreatePen(style: i32, width: i32, color: u32) -> Handle;
    fn MoveToEx(hdc: Handle, x: i32, y: i32, old: *mut c_void) -> i32;
    fn LineTo(hdc: Handle, x: i32, y: i32) -> i32;
    fn RoundRect(hdc: Handle, l: i32, t: i32, r: i32, b: i32, ew: i32, eh: i32) -> i32;
}
#[link(name = "msimg32")]
extern "system" {
    fn GradientFill(
        hdc: Handle,
        vtx: *const TriVertex,
        nvtx: u32,
        mesh: *const c_void,
        nmesh: u32,
        mode: u32,
    ) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, ew: i32, eh: i32) -> Handle;
}

const GWLP_USERDATA: i32 = -21;
const IDC_ARROW: usize = 32512;
const TRANSPARENT: i32 = 1;
const DT_CENTER: u32 = 0x00000001;
const DT_LEFT: u32 = 0x00000000;
const DT_VCENTER: u32 = 0x00000004;
const DT_SINGLELINE: u32 = 0x00000020;
const GRADIENT_FILL_RECT_V: u32 = 0x00000001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_FRAMECHANGED: u32 = 0x0020;
const SM_CXSCREEN: i32 = 0;
const SM_CYSCREEN: i32 = 1;

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt: Point,
}

struct State {
    taskbar: bool,
    desktop: bool,
    start_menu: bool,
    autostart: bool,
    hovered: u8,
    result: Option<WizardResult>,
    f_title: Handle,
    f_label: Handle,
    f_body: Handle,
    f_small: Handle,
}

/// What the user chose.
pub struct WizardResult {
    pub taskbar: bool,
    pub desktop: bool,
    pub start_menu: bool,
    pub autostart: bool,
    pub install: bool,
}

pub fn run() -> WizardResult {
    unsafe { run_inner() }
}

unsafe fn run_inner() -> WizardResult {
    let inst = GetModuleHandleW(std::ptr::null());
    let class_name = wide("CinderWizard");

    let cls = WndClassExW {
        cb_size: mem::size_of::<WndClassExW>() as u32,
        style: CS_DROPSHADOW,
        lpfn_wnd_proc: wizard_wnd_proc,
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: inst,
        h_icon: std::ptr::null_mut(),
        h_cursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW as *const u16),
        hbr_background: std::ptr::null_mut(),
        lpsz_menu_name: std::ptr::null(),
        lpsz_class_name: class_name.as_ptr(),
        h_icon_sm: std::ptr::null_mut(),
    };
    RegisterClassExW(&cls);

    let cx = GetSystemMetrics(SM_CXSCREEN);
    let cy = GetSystemMetrics(SM_CYSCREEN);
    let x = (cx - W) / 2;
    let y = (cy - H) / 2;

    let hwnd = CreateWindowExW(
        WS_EX_APPWINDOW,
        class_name.as_ptr(),
        wide("Cindershift Setup").as_ptr(),
        WS_POPUP,
        x,
        y,
        W,
        H,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        inst,
        std::ptr::null_mut(),
    );

    // Rounded corners.
    let rgn = CreateRoundRectRgn(0, 0, W + 1, H + 1, 20, 20);
    SetWindowRgn(hwnd, rgn, 1);
    SetWindowPos(
        hwnd,
        std::ptr::null_mut(),
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
    );

    ShowWindow(hwnd, 5); // SW_SHOW
    SetForegroundWindow(hwnd);

    let mut msg: MSG = mem::zeroed();
    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    // Retrieve result from the now-destroyed state before the pointer is gone.
    // We stash it in a thread-local since the WM_DESTROY handler runs on this
    // same thread.
    WIZARD_RESULT.with(|cell| {
        cell.borrow_mut().take().unwrap_or(WizardResult {
            taskbar: true,
            desktop: true,
            start_menu: true,
            autostart: true,
            install: false,
        })
    })
}

std::thread_local! {
    static WIZARD_RESULT: std::cell::RefCell<Option<WizardResult>> =
        const { std::cell::RefCell::new(None) };
}

unsafe extern "system" fn wizard_wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            on_create(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            on_paint(hwnd);
            0
        }
        WM_MOUSEMOVE => {
            on_mouse_move(hwnd, lp);
            0
        }
        WM_LBUTTONDOWN => {
            on_click(hwnd, lp);
            0
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            0
        }
        WM_NCHITTEST => DefWindowProcW(hwnd, msg, wp, lp),
        WM_DESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
            if !ptr.is_null() {
                let mut state = Box::from_raw(ptr);
                let result = state.result.take().unwrap_or(WizardResult {
                    taskbar: state.taskbar,
                    desktop: state.desktop,
                    start_menu: state.start_menu,
                    autostart: state.autostart,
                    install: false,
                });
                WIZARD_RESULT.with(|cell| *cell.borrow_mut() = Some(result));
                for f in [state.f_title, state.f_label, state.f_body, state.f_small] {
                    DeleteObject(f);
                }
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn on_create(hwnd: HWND) {
    let mkfont = |h: i32, w: i32| {
        CreateFontW(
            h,
            0,
            0,
            0,
            w,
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
    let state = Box::new(State {
        taskbar: true,
        desktop: true,
        start_menu: true,
        autostart: true,
        hovered: HIT_NONE,
        result: None,
        f_title: mkfont(-26, 600),
        f_label: mkfont(-16, 500),
        f_body: mkfont(-15, 400),
        f_small: mkfont(-13, 400),
    });
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
}

unsafe fn on_mouse_move(hwnd: HWND, lp: LPARAM) {
    let (x, y) = lparam_xy(lp);
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return;
    }
    let state = &mut *ptr;
    let h = hit_test(x, y);
    if h != state.hovered {
        state.hovered = h;
        InvalidateRect(hwnd, std::ptr::null::<Rect>(), 0);
    }
}

unsafe fn on_click(hwnd: HWND, lp: LPARAM) {
    let (x, y) = lparam_xy(lp);
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return;
    }
    let state = &mut *ptr;

    match hit_test(x, y) {
        HIT_CHECK_TASKBAR => {
            state.taskbar = !state.taskbar;
            InvalidateRect(hwnd, std::ptr::null::<Rect>(), 0);
        }
        HIT_CHECK_DESKTOP => {
            state.desktop = !state.desktop;
            InvalidateRect(hwnd, std::ptr::null::<Rect>(), 0);
        }
        HIT_CHECK_STARTMENU => {
            state.start_menu = !state.start_menu;
            InvalidateRect(hwnd, std::ptr::null::<Rect>(), 0);
        }
        HIT_CHECK_AUTOSTART => {
            state.autostart = !state.autostart;
            InvalidateRect(hwnd, std::ptr::null::<Rect>(), 0);
        }
        HIT_INSTALL => {
            state.result = Some(WizardResult {
                taskbar: state.taskbar,
                desktop: state.desktop,
                start_menu: state.start_menu,
                autostart: state.autostart,
                install: true,
            });
            DestroyWindow(hwnd);
        }
        HIT_SKIP => {
            state.result = Some(WizardResult {
                taskbar: false,
                desktop: false,
                start_menu: false,
                autostart: false,
                install: false,
            });
            DestroyWindow(hwnd);
        }
        HIT_HEADER => {
            ReleaseCapture();
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
        }
        _ => {}
    }
}

// ── Layout ───────────────────────────────────────────────────────────────────

fn r_header() -> Rect {
    rect(0, 0, W, 104)
}
fn r_check(i: i32) -> Rect {
    let top = 120 + i * 58;
    rect(32, top, W - 32, top + 50)
}
fn r_install() -> Rect {
    rect(32, H - 62, 200, H - 22)
}
fn r_skip() -> Rect {
    rect(212, H - 62, W - 32, H - 22)
}

fn hit_test(x: i32, y: i32) -> u8 {
    if r_check(0).contains(x, y) {
        return HIT_CHECK_TASKBAR;
    }
    if r_check(1).contains(x, y) {
        return HIT_CHECK_DESKTOP;
    }
    if r_check(2).contains(x, y) {
        return HIT_CHECK_STARTMENU;
    }
    if r_check(3).contains(x, y) {
        return HIT_CHECK_AUTOSTART;
    }
    if r_install().contains(x, y) {
        return HIT_INSTALL;
    }
    if r_skip().contains(x, y) {
        return HIT_SKIP;
    }
    if r_header().contains(x, y) {
        return HIT_HEADER;
    }
    HIT_NONE
}

// ── Painting ─────────────────────────────────────────────────────────────────

unsafe fn on_paint(hwnd: HWND) {
    let mut ps: PaintStruct = mem::zeroed();
    let real_dc = BeginPaint(hwnd, &mut ps);

    let dc = CreateCompatibleDC(real_dc);
    let bmp = CreateCompatibleBitmap(real_dc, W, H);
    let old_bmp = SelectObject(dc, bmp);

    // Background gradient.
    let vtx = [
        TriVertex {
            x: 0,
            y: 0,
            red: 0x0E00,
            green: 0x0C00,
            blue: 0x1600,
            alpha: 0,
        },
        TriVertex {
            x: W,
            y: H,
            red: 0x2C00,
            green: 0x1C00,
            blue: 0x0E00,
            alpha: 0,
        },
    ];
    let mesh = GradientRect {
        upper_left: 0,
        lower_right: 1,
    };
    GradientFill(
        dc,
        vtx.as_ptr(),
        2,
        &mesh as *const GradientRect as *const c_void,
        1,
        GRADIENT_FILL_RECT_V,
    );

    SetBkMode(dc, TRANSPARENT);

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
    if ptr.is_null() {
        BitBlt(real_dc, 0, 0, W, H, dc, 0, 0, 0x00CC0020);
        SelectObject(dc, old_bmp);
        DeleteObject(bmp);
        DeleteDC(dc);
        EndPaint(hwnd, &ps);
        return;
    }
    let state = &*ptr;

    // Title.
    draw_text(
        dc,
        "Cindershift",
        &rect(32, 26, W - 32, 62),
        DT_LEFT | DT_SINGLELINE,
        TEXT,
        state.f_title,
    );
    draw_text(
        dc,
        "Choose where to put it. You can change this later.",
        &rect(32, 66, W - 32, 90),
        DT_LEFT | DT_SINGLELINE,
        TEXT_MUTED,
        state.f_small,
    );

    // Divider under header.
    {
        let pen = CreatePen(0, 1, rgb(50, 40, 28));
        let old = SelectObject(dc, pen);
        MoveToEx(dc, 32, 104, std::ptr::null_mut());
        LineTo(dc, W - 32, 104);
        SelectObject(dc, old);
        DeleteObject(pen);
    }

    // Checkbox rows.
    let checks: &[(&str, &str, bool)] = &[
        (
            "Pin to taskbar",
            "Accessible from the Windows taskbar",
            state.taskbar,
        ),
        (
            "Desktop shortcut",
            "Quick-launch from your desktop",
            state.desktop,
        ),
        (
            "Start Menu",
            "Find it in the Windows Start Menu",
            state.start_menu,
        ),
        (
            "Start with Windows",
            "Launch automatically when you log in",
            state.autostart,
        ),
    ];

    for (i, &(label, sub, checked)) in checks.iter().enumerate() {
        let r = r_check(i as i32);
        let mid_y = (r.top + r.bottom) / 2;
        let cx = r.left + 18;
        let cy = mid_y;

        // Checkbox background.
        let box_r = rect(cx - 10, cy - 10, cx + 10, cy + 10);
        {
            let br = CreateSolidBrush(CHECK_BG);
            FillRect(dc, &box_r, br);
            DeleteObject(br);
        }
        // Checkbox border.
        {
            let pen_color = if checked { EMBER } else { rgb(70, 60, 44) };
            let pen = CreatePen(0, 2, pen_color);
            let old = SelectObject(dc, pen);
            let br = CreateSolidBrush(CHECK_BG);
            let old_br = SelectObject(dc, br);
            RoundRect(dc, box_r.left, box_r.top, box_r.right, box_r.bottom, 4, 4);
            SelectObject(dc, old_br);
            SelectObject(dc, old);
            DeleteObject(pen);
            DeleteObject(br);
        }
        // Checkmark.
        if checked {
            let pen = CreatePen(0, 2, EMBER);
            let old = SelectObject(dc, pen);
            MoveToEx(dc, cx - 5, cy, std::ptr::null_mut());
            LineTo(dc, cx - 1, cy + 4);
            LineTo(dc, cx + 6, cy - 5);
            SelectObject(dc, old);
            DeleteObject(pen);
        }
        // Label text (top line) and subtitle (bottom line) in separate,
        // non-overlapping boxes, each vertically centred within its own box.
        let text_left = r.left + 40;
        draw_text(
            dc,
            label,
            &rect(text_left, r.top + 4, r.right, r.top + 26),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            TEXT,
            state.f_label,
        );
        draw_text(
            dc,
            sub,
            &rect(text_left, r.top + 27, r.right, r.top + 48),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            TEXT_MUTED,
            state.f_small,
        );
    }

    // Install button.
    {
        let r = r_install();
        let hovered = state.hovered == HIT_INSTALL;
        let fill = if hovered { EMBER_HI } else { EMBER };
        let br = CreateSolidBrush(fill);
        let pen = CreatePen(0, 0, fill);
        let old_br = SelectObject(dc, br);
        let old_pen = SelectObject(dc, pen);
        RoundRect(dc, r.left, r.top, r.right, r.bottom, 12, 12);
        SelectObject(dc, old_pen);
        SelectObject(dc, old_br);
        DeleteObject(br);
        DeleteObject(pen);
        draw_text(
            dc,
            "Install",
            &r,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            INK,
            state.f_label,
        );
    }

    // Skip link.
    {
        let r = r_skip();
        let hovered = state.hovered == HIT_SKIP;
        let color = if hovered { TEXT } else { TEXT_MUTED };
        draw_text(
            dc,
            "Run without installing",
            &r,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            color,
            state.f_small,
        );
    }

    BitBlt(real_dc, 0, 0, W, H, dc, 0, 0, 0x00CC0020);
    SelectObject(dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(dc);
    EndPaint(hwnd, &ps);
}

unsafe fn draw_text(dc: Handle, text: &str, r: &Rect, fmt: u32, color: u32, font: Handle) {
    let w: Vec<u16> = text.encode_utf16().collect();
    SetTextColor(dc, color);
    let old = SelectObject(dc, font);
    DrawTextW(
        dc,
        w.as_ptr(),
        w.len() as i32,
        r as *const Rect as *mut Rect,
        fmt,
    );
    SelectObject(dc, old);
}

fn lparam_xy(lp: LPARAM) -> (i32, i32) {
    (
        (lp & 0xFFFF) as i16 as i32,
        ((lp >> 16) & 0xFFFF) as i16 as i32,
    )
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
