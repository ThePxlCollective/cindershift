//! The settings window — warmth and brightness curve editors with a color preview strip.
//!
//! Open with `cindershift settings`. Drag the orange dots to reshape the curves.
//! Click empty space on a curve to add a control point. Right-click a dot to remove it.
//! Save writes to %APPDATA%\Cindershift\config.toml and the running instance picks
//! it up on the next 60-second cycle tick.
//!
//! Built directly on Win32 so the binary stays small and dependency-free.

use crate::color::kelvin_to_rgb;
use crate::config::Config;
use crate::hotkeys::Bindings;
use crate::schedule::Curve;
use std::ffi::c_void;
use std::mem;

type Handle = *mut c_void;
type HWND = Handle;
type HDC = Handle;
type HBITMAP = Handle;
type HBRUSH = Handle;
type HPEN = Handle;
type HGDIOBJ = Handle;
type HINSTANCE = Handle;
type LRESULT = isize;
type WPARAM = usize;
type LPARAM = isize;
type COLORREF = u32;
type BOOL = i32;

// ── Window messages ───────────────────────────────────────────────────────────
const WM_DESTROY: u32   = 0x0002;
const WM_CREATE: u32    = 0x0001;
const WM_PAINT: u32     = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32   = 0x0202;
const WM_MOUSEMOVE: u32   = 0x0200;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_COMMAND: u32   = 0x0111;

// ── Window / GDI constants ────────────────────────────────────────────────────
const CS_HREDRAW: u32   = 0x0002;
const CS_VREDRAW: u32   = 0x0001;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_CHILD: u32     = 0x4000_0000;
const WS_VISIBLE: u32   = 0x1000_0000;
const WS_TABSTOP: u32   = 0x0001_0000;
const BS_PUSHBUTTON: u32 = 0;
const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;
const SW_SHOW: i32      = 5;
const GWLP_USERDATA: i32 = -21;
const TRANSPARENT: i32  = 1;
const SRCCOPY: u32      = 0x00CC_0020;
const PS_SOLID: i32     = 0;
const NULL_PEN: i32     = 8;
const IDC_ARROW: usize  = 32512;
const ID_SAVE: usize    = 1001;
const SWP_NOZORDER: u32  = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;

// ── Colors: Windows COLORREF = 0x00BBGGRR ────────────────────────────────────
const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | ((g as u32) << 8) | ((b as u32) << 16)
}
const BG:           COLORREF = rgb(14,  14,  20);
const CURVE_BG:     COLORREF = rgb(18,  18,  26);
const GRID_COL:     COLORREF = rgb(38,  38,  55);
const CURVE_LINE:   COLORREF = rgb(200, 100, 45);
const DOT_FILL:     COLORREF = rgb(220, 110, 50);
const DOT_ACTIVE:   COLORREF = rgb(255, 255, 255);
const DOT_BORDER:   COLORREF = rgb(16,  16,  16);
const TEXT_DIM:     COLORREF = rgb(85,  85,  105);
const TEXT_BRIGHT:  COLORREF = rgb(200, 200, 215);
const SAVE_GREEN:   COLORREF = rgb(80,  200, 80);

// ── Layout (pixels) ───────────────────────────────────────────────────────────
const M: i32         = 14;  // margin
const LABEL_H: i32   = 20;
const HINT_H: i32    = 16;
const CURVE_H: i32   = 150;
const PREVIEW_H: i32 = 22;
const GAP: i32       = 18;
const SAVE_W: i32    = 80;
const SAVE_H: i32    = 28;
const DOT_R: i32     = 6;
const HIT_R: i32     = DOT_R * 2 + 3;

// ── Structs ───────────────────────────────────────────────────────────────────
#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
    cb_cls_extra: i32, cb_wnd_extra: i32,
    h_instance: HINSTANCE,
    h_icon: Handle, h_cursor: Handle, hbr_background: HBRUSH,
    lpsz_menu_name: *const u16, lpsz_class_name: *const u16,
    h_icon_sm: Handle,
}

#[repr(C)]
struct PaintStruct {
    hdc: HDC, f_erase: BOOL, rc_paint: Rect,
    f_restore: BOOL, f_inc_update: BOOL, reserved: [u8; 32],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect { left: i32, top: i32, right: i32, bottom: i32 }

impl Rect {
    fn w(&self) -> i32 { self.right - self.left }
    fn h(&self) -> i32 { self.bottom - self.top }
    fn hit(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

#[repr(C)]
struct WinPoint { x: i32, y: i32 }

#[repr(C)]
struct Msg {
    hwnd: HWND, message: u32, w_param: WPARAM, l_param: LPARAM,
    time: u32, pt: WinPoint, private: u32,
}

#[repr(C)]
struct CreateStructW {
    lp_create_params: *mut c_void, h_instance: HINSTANCE, h_menu: Handle,
    hwnd_parent: HWND, cy: i32, cx: i32, y: i32, x: i32,
    style: i32, lpsz_name: *const u16, lpsz_class: *const u16, dw_ex_style: u32,
}

// ── Win32 imports ─────────────────────────────────────────────────────────────
#[link(name = "user32")]
#[allow(clashing_extern_declarations)] // WndClassExW layout matches tray.rs's identically
extern "system" {
    fn RegisterClassExW(wc: *const WndClassExW) -> u16;
    fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32,
        x: i32, y: i32, w: i32, h: i32, parent: HWND, menu: Handle,
        inst: HINSTANCE, param: *mut c_void) -> HWND;
    fn ShowWindow(hwnd: HWND, cmd: i32) -> BOOL;
    fn UpdateWindow(hwnd: HWND) -> BOOL;
    fn DefWindowProcW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    fn GetMessageW(msg: *mut Msg, hwnd: HWND, min: u32, max: u32) -> BOOL;
    fn TranslateMessage(msg: *const Msg) -> BOOL;
    fn DispatchMessageW(msg: *const Msg) -> LRESULT;
    fn PostQuitMessage(code: i32);
    fn BeginPaint(hwnd: HWND, ps: *mut PaintStruct) -> HDC;
    fn EndPaint(hwnd: HWND, ps: *const PaintStruct) -> BOOL;
    fn GetClientRect(hwnd: HWND, rc: *mut Rect) -> BOOL;
    fn InvalidateRect(hwnd: HWND, rc: *const Rect, erase: BOOL) -> BOOL;
    fn SetWindowLongPtrW(hwnd: HWND, idx: i32, val: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: HWND, idx: i32) -> isize;
    fn LoadCursorW(inst: HINSTANCE, name: usize) -> Handle;
    fn FillRect(hdc: HDC, rc: *const Rect, brush: HBRUSH) -> BOOL;
    fn SetTextColor(hdc: HDC, color: COLORREF) -> COLORREF;
    fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    fn TextOutW(hdc: HDC, x: i32, y: i32, s: *const u16, n: i32) -> BOOL;
    fn MoveToEx(hdc: HDC, x: i32, y: i32, pt: *mut WinPoint) -> BOOL;
    fn LineTo(hdc: HDC, x: i32, y: i32) -> BOOL;
    fn Ellipse(hdc: HDC, l: i32, t: i32, r: i32, b: i32) -> BOOL;
    fn SelectObject(hdc: HDC, obj: HGDIOBJ) -> HGDIOBJ;
    fn GetStockObject(obj: i32) -> HGDIOBJ;
    fn SetWindowPos(hwnd: HWND, after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> BOOL;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: HDC) -> HDC;
    fn CreateCompatibleBitmap(hdc: HDC, cx: i32, cy: i32) -> HBITMAP;
    fn BitBlt(dst: HDC, x: i32, y: i32, cx: i32, cy: i32, src: HDC, sx: i32, sy: i32, op: u32) -> BOOL;
    fn DeleteDC(hdc: HDC) -> BOOL;
    fn DeleteObject(obj: HGDIOBJ) -> BOOL;
    fn CreateSolidBrush(color: COLORREF) -> HBRUSH;
    fn CreatePen(style: i32, width: i32, color: COLORREF) -> HPEN;
}

// ── App state ─────────────────────────────────────────────────────────────────
#[derive(PartialEq, Copy, Clone)]
enum Which { Warmth, Brightness }

struct DragState { which: Which, index: usize }

struct AppState {
    warmth: Curve,
    brightness: Curve,
    drag: Option<DragState>,
    saved: bool,
    warmth_rect: Rect,
    preview_rect: Rect,
    brightness_rect: Rect,
    save_btn: HWND,
}

impl AppState {
    fn new(config: Config) -> Self {
        AppState {
            warmth: config.warmth,
            brightness: config.brightness,
            drag: None, saved: false,
            warmth_rect: Rect::default(), preview_rect: Rect::default(),
            brightness_rect: Rect::default(), save_btn: std::ptr::null_mut(),
        }
    }

    fn layout(&mut self, client: &Rect) {
        let w = client.right - M * 2;
        let mut y = M + LABEL_H + HINT_H + 4;
        self.warmth_rect = Rect { left: M, top: y, right: M + w, bottom: y + CURVE_H };
        y += CURVE_H;
        self.preview_rect = Rect { left: M, top: y, right: M + w, bottom: y + PREVIEW_H };
        y += PREVIEW_H + GAP + LABEL_H + HINT_H + 4;
        self.brightness_rect = Rect { left: M, top: y, right: M + w, bottom: y + CURVE_H };
    }
}

// ── Public entry point ────────────────────────────────────────────────────────
pub fn open() {
    unsafe { run_window(Config::load()) };
}

unsafe fn run_window(config: Config) {
    let ptr = Box::into_raw(Box::new(AppState::new(config)));
    let inst = GetModuleHandleW(std::ptr::null());
    let class = wide("CinderSettings");

    let wc = WndClassExW {
        cb_size: mem::size_of::<WndClassExW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfn_wnd_proc: Some(wnd_proc),
        cb_cls_extra: 0, cb_wnd_extra: 0, h_instance: inst,
        h_icon: std::ptr::null_mut(),
        h_cursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
        hbr_background: std::ptr::null_mut(),
        lpsz_menu_name: std::ptr::null(), lpsz_class_name: class.as_ptr(),
        h_icon_sm: std::ptr::null_mut(),
    };
    RegisterClassExW(&wc);

    let hwnd = CreateWindowExW(0, class.as_ptr(), wide("Cindershift Settings").as_ptr(),
        WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 750, 520,
        std::ptr::null_mut(), std::ptr::null_mut(), inst, ptr as *mut c_void);
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);

    let mut msg: Msg = mem::zeroed();
    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

// ── Window procedure ──────────────────────────────────────────────────────────
unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let cs = &*(lp as *const CreateStructW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lp_create_params as isize);
            let s = &mut *(cs.lp_create_params as *mut AppState);
            let inst = GetModuleHandleW(std::ptr::null());
            s.save_btn = CreateWindowExW(0, wide("BUTTON").as_ptr(), wide("Save").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
                M, 450, SAVE_W, SAVE_H, hwnd, ID_SAVE as Handle, inst, std::ptr::null_mut());
            0
        }

        WM_ERASEBKGND => 1,

        WM_PAINT => {
            let s = &mut *(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState);
            let mut ps: PaintStruct = mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut client = Rect::default();
            GetClientRect(hwnd, &mut client);
            s.layout(&client);

            // Move the Save button to its correct position each paint.
            let btn_y = s.brightness_rect.bottom + GAP;
            if !s.save_btn.is_null() {
                SetWindowPos(s.save_btn, std::ptr::null_mut(), M, btn_y, SAVE_W, SAVE_H, SWP_NOZORDER | SWP_NOACTIVATE);
            }

            // Off-screen buffer to avoid flicker.
            let mem_dc = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, client.w(), client.h());
            let old = SelectObject(mem_dc, bmp);

            fill(mem_dc, &client, BG);

            // Warmth section.
            label(mem_dc, M, M, "Warmth  (Kelvin)", TEXT_BRIGHT);
            label(mem_dc, M, M + LABEL_H, "Drag dots  ·  click to add  ·  right-click to remove", TEXT_DIM);
            draw_curve(mem_dc, &s.warmth_rect, &s.warmth, 1500.0, 6500.0,
                s.drag.as_ref().filter(|d| d.which == Which::Warmth).map(|d| d.index));
            draw_preview(mem_dc, &s.preview_rect, &s.warmth);

            // Brightness section.
            let bl_y = s.preview_rect.bottom + GAP;
            label(mem_dc, M, bl_y, "Brightness  (0 – 100%)", TEXT_BRIGHT);
            label(mem_dc, M, bl_y + LABEL_H, "Drag dots  ·  click to add  ·  right-click to remove", TEXT_DIM);
            draw_curve(mem_dc, &s.brightness_rect, &s.brightness, 0.0, 1.0,
                s.drag.as_ref().filter(|d| d.which == Which::Brightness).map(|d| d.index));

            if s.saved {
                label(mem_dc, M + SAVE_W + 12, btn_y + 7,
                    "Saved. Running app picks it up within 60 s.", SAVE_GREEN);
            }

            BitBlt(hdc, 0, 0, client.w(), client.h(), mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old);
            DeleteObject(bmp);
            DeleteDC(mem_dc);
            EndPaint(hwnd, &ps);
            0
        }

        WM_LBUTTONDOWN => {
            let s = &mut *(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState);
            let (mx, my) = mouse_pos(lp);
            if let Some(i) = pick(&s.warmth, &s.warmth_rect, mx, my, 1500.0, 6500.0) {
                s.drag = Some(DragState { which: Which::Warmth, index: i });
            } else if let Some(i) = pick(&s.brightness, &s.brightness_rect, mx, my, 0.0, 1.0) {
                s.drag = Some(DragState { which: Which::Brightness, index: i });
            } else if s.warmth_rect.hit(mx, my) {
                let (h, v) = to_data(&s.warmth_rect, mx, my, 1500.0, 6500.0);
                s.warmth.add_point(h, v);
                s.saved = false;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            } else if s.brightness_rect.hit(mx, my) {
                let (h, v) = to_data(&s.brightness_rect, mx, my, 0.0, 1.0);
                s.brightness.add_point(h, v);
                s.saved = false;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }

        WM_MOUSEMOVE => {
            let s = &mut *(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState);
            if wp & 0x0001 == 0 { s.drag = None; return 0; }
            let (mx, my) = mouse_pos(lp);
            if let Some(ref d) = s.drag {
                match d.which {
                    Which::Warmth => {
                        let i = d.index;
                        let (h, v) = to_data(&s.warmth_rect, mx, my, 1500.0, 6500.0);
                        s.warmth.drag_point(i, h, v);
                    }
                    Which::Brightness => {
                        let i = d.index;
                        let (h, v) = to_data(&s.brightness_rect, mx, my, 0.0, 1.0);
                        s.brightness.drag_point(i, h, v);
                    }
                }
                s.saved = false;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }

        WM_LBUTTONUP => {
            let s = &mut *(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState);
            s.drag = None;
            0
        }

        WM_RBUTTONDOWN => {
            let s = &mut *(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState);
            let (mx, my) = mouse_pos(lp);
            if let Some(i) = pick(&s.warmth, &s.warmth_rect, mx, my, 1500.0, 6500.0) {
                s.warmth.remove_point(i);
                s.saved = false;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            } else if let Some(i) = pick(&s.brightness, &s.brightness_rect, mx, my, 0.0, 1.0) {
                s.brightness.remove_point(i);
                s.saved = false;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }

        WM_COMMAND => {
            if wp & 0xFFFF == ID_SAVE {
                let s = &mut *(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState);
                let cfg = Config {
                    location: None,
                    warmth: s.warmth.clone(),
                    brightness: s.brightness.clone(),
                    bindings: Bindings::default(),
                };
                s.saved = cfg.save();
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }

        WM_DESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
            if !ptr.is_null() {
                drop(Box::from_raw(ptr));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            PostQuitMessage(0);
            0
        }

        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ── Drawing ───────────────────────────────────────────────────────────────────

unsafe fn fill(hdc: HDC, rc: &Rect, color: COLORREF) {
    let br = CreateSolidBrush(color);
    FillRect(hdc, rc, br);
    DeleteObject(br);
}

unsafe fn label(hdc: HDC, x: i32, y: i32, text: &str, color: COLORREF) {
    let w = wide(text);
    SetTextColor(hdc, color);
    SetBkMode(hdc, TRANSPARENT);
    TextOutW(hdc, x, y, w.as_ptr(), w.len() as i32 - 1);
}

unsafe fn draw_curve(hdc: HDC, rc: &Rect, curve: &Curve, y_min: f32, y_max: f32, active: Option<usize>) {
    fill(hdc, rc, CURVE_BG);

    // Grid + hour labels.
    let grid_pen = CreatePen(PS_SOLID, 1, GRID_COL);
    let old_pen = SelectObject(hdc, grid_pen);
    for h in [0u32, 4, 8, 12, 16, 20, 24] {
        let x = px_x(rc, h as f32);
        MoveToEx(hdc, x, rc.top, std::ptr::null_mut());
        LineTo(hdc, x, rc.bottom);
        label(hdc, x + 2, rc.bottom - 14, &format!("{}h", h), TEXT_DIM);
    }
    SelectObject(hdc, old_pen);
    DeleteObject(grid_pen);

    // Interpolated curve polyline.
    let line_pen = CreatePen(PS_SOLID, 2, CURVE_LINE);
    let old_pen = SelectObject(hdc, line_pen);
    let steps = rc.w();
    for px in 0..=steps {
        let h = px as f32 / steps as f32 * 24.0;
        let v = curve.value_at(h);
        let x = rc.left + px;
        let y = px_y(rc, v, y_min, y_max);
        if px == 0 { MoveToEx(hdc, x, y, std::ptr::null_mut()); } else { LineTo(hdc, x, y); }
    }
    SelectObject(hdc, old_pen);
    DeleteObject(line_pen);

    // Control point dots — halo then fill.
    let np = GetStockObject(NULL_PEN);
    for (i, p) in curve.points().iter().enumerate() {
        let cx = px_x(rc, p.hour);
        let cy = px_y(rc, p.value, y_min, y_max);
        let r = DOT_R;
        let fill_color = if active == Some(i) { DOT_ACTIVE } else { DOT_FILL };
        // Black halo.
        let halo = CreateSolidBrush(DOT_BORDER);
        SelectObject(hdc, np); SelectObject(hdc, halo);
        Ellipse(hdc, cx - r - 2, cy - r - 2, cx + r + 2, cy + r + 2);
        DeleteObject(halo);
        // Colored fill.
        let fill_br = CreateSolidBrush(fill_color);
        SelectObject(hdc, fill_br);
        Ellipse(hdc, cx - r, cy - r, cx + r + 1, cy + r + 1);
        DeleteObject(fill_br);
    }
}

unsafe fn draw_preview(hdc: HDC, rc: &Rect, curve: &Curve) {
    fill(hdc, rc, rgb(0, 0, 0));
    // One 1-pixel-wide column per pixel of width, same color top to bottom.
    for px in 0..rc.w() {
        let h = px as f32 / rc.w() as f32 * 24.0;
        let (r, g, b) = kelvin_to_rgb(curve.value_at(h));
        let col_rc = Rect { left: rc.left + px, top: rc.top, right: rc.left + px + 1, bottom: rc.bottom };
        let br = CreateSolidBrush(rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8));
        FillRect(hdc, &col_rc, br);
        DeleteObject(br);
    }
}

// ── Coordinate math ───────────────────────────────────────────────────────────

fn px_x(rc: &Rect, hour: f32) -> i32 {
    rc.left + ((hour / 24.0) * rc.w() as f32) as i32
}

fn px_y(rc: &Rect, value: f32, y_min: f32, y_max: f32) -> i32 {
    rc.bottom - (((value - y_min) / (y_max - y_min)) * rc.h() as f32) as i32
}

fn to_data(rc: &Rect, mx: i32, my: i32, y_min: f32, y_max: f32) -> (f32, f32) {
    let h = ((mx - rc.left) as f32 / rc.w() as f32 * 24.0).clamp(0.0, 24.0);
    let v = (y_max - (my - rc.top) as f32 / rc.h() as f32 * (y_max - y_min)).clamp(y_min, y_max);
    (h, v)
}

fn pick(curve: &Curve, rc: &Rect, mx: i32, my: i32, y_min: f32, y_max: f32) -> Option<usize> {
    curve.points().iter().enumerate().find_map(|(i, p)| {
        let dx = (mx - px_x(rc, p.hour)).abs();
        let dy = (my - px_y(rc, p.value, y_min, y_max)).abs();
        if dx <= HIT_R && dy <= HIT_R { Some(i) } else { None }
    })
}

fn mouse_pos(lp: LPARAM) -> (i32, i32) {
    ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
