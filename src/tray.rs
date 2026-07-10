//! System tray icon with a right-click menu.
//!
//! Cindershift lives in the notification area while it runs. Right-clicking pops
//! a small menu with Settings and Tray visibility. Double-clicking the icon
//! opens settings. Dropping the Tray removes the icon cleanly.

#![allow(clippy::upper_case_acronyms)]

use crate::ui;
use std::ffi::c_void;
use std::mem;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};

type Handle = *mut c_void;
type HWND = Handle;
type HICON = Handle;
type HMENU = Handle;
type HINSTANCE = Handle;
type LRESULT = isize;
type WPARAM = usize;
type LPARAM = isize;

const WM_COMMAND: u32 = 0x0111;
const WM_NULL: u32 = 0x0000;
const WM_TRAY: u32 = 0x0401; // WM_USER + 1
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_CONTEXTMENU: u32 = 0x007B;

const NIF_MESSAGE: u32 = 0x00000001;
const NIF_ICON: u32 = 0x00000002;
const NIF_TIP: u32 = 0x00000004;
const NIF_INFO: u32 = 0x00000010;
const NIF_GUID: u32 = 0x00000020;
const NIM_ADD: u32 = 0x00000000;
const NIM_MODIFY: u32 = 0x00000001;
const NIM_DELETE: u32 = 0x00000002;
const NIM_SETVERSION: u32 = 0x00000004;
const NOTIFYICON_VERSION_4: u32 = 4;
const NIIF_INFO: u32 = 0x00000001;

// A stable GUID so Windows remembers the icon's tray position after the user
// drags it once. Do not change this — a new GUID = the position is forgotten.
// {B3C7A21E-9F4D-4B1A-8E2D-5F6A7C8D9E0F}
const CINDERSHIFT_GUID: [u8; 16] = [
    0x1E, 0xA2, 0xC7, 0xB3, // Data1 LE
    0x4D, 0x9F,             // Data2 LE
    0x1A, 0x4B,             // Data3 LE
    0x8E, 0x2D, 0x5F, 0x6A, 0x7C, 0x8D, 0x9E, 0x0F,
];

// Keeps the hidden host window off the taskbar and out of Alt+Tab. Unlike a
// message-only window it is still a real top-level window, so it receives the
// TaskbarCreated broadcast that lets us re-add the icon after Explorer starts.
const WS_EX_TOOLWINDOW: u32 = 0x00000080;

const MF_STRING: u32 = 0x00000000;
const MF_SEPARATOR: u32 = 0x00000800;
const TPM_BOTTOMALIGN: u32 = 0x0020;
const TPM_RIGHTALIGN: u32 = 0x0008;

const ID_SETTINGS: usize = 1001;
const ID_QUIT: usize = 1002;
const ID_TRAY_VISIBILITY: usize = 1003;
const TRAY_UID: u32 = 1;

static SETTINGS_OPEN: AtomicBool = AtomicBool::new(false);
// Show the "how to pin" balloon tip only once per process lifetime.
static BALLOON_SHOWN: AtomicBool = AtomicBool::new(false);

// The icon handle and host window are stashed so the WndProc can re-add the
// notification-area icon when Explorer broadcasts TaskbarCreated (at login the
// taskbar often isn't ready when we first try, and on an Explorer restart the
// icon is dropped). TASKBAR_CREATED holds the dynamically registered message id.
static ICON: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

// Full NOTIFYICONDATAW (976 bytes on 64-bit). The layout is carefully matched to
// the Windows SDK struct — do not reorder or add fields without checking alignment.
#[repr(C)]
struct NotifyIconData {
    cb_size: u32,
    hwnd: HWND,               // aligned to 8, so 4 bytes implicit pad before this
    uid: u32,
    u_flags: u32,
    u_callback_message: u32,
    h_icon: HICON,            // aligned to 8, so 4 bytes implicit pad before this
    sz_tip: [u16; 128],
    dw_state: u32,
    dw_state_mask: u32,
    sz_info: [u16; 256],
    u_version: u32,
    sz_info_title: [u16; 64],
    dw_info_flags: u32,
    guid_item: [u8; 16],      // GUID — 1-byte aligned, no pad needed here
    h_balloon_icon: HICON,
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
struct Pos {
    x: i32,
    y: i32,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(cls: *const WndClassExW) -> u16;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: HMENU,
        instance: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    fn DestroyWindow(hwnd: HWND) -> i32;
    fn DefWindowProcW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    fn PostQuitMessage(code: i32);
    fn CreatePopupMenu() -> HMENU;
    fn AppendMenuW(hmenu: HMENU, flags: u32, id: usize, text: *const u16) -> i32;
    fn GetCursorPos(point: *mut Pos) -> i32;
    fn SetForegroundWindow(hwnd: HWND) -> i32;
    fn TrackPopupMenu(
        hmenu: HMENU,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: HWND,
        rect: *const c_void,
    ) -> i32;
    fn PostMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> i32;
    fn DestroyMenu(hmenu: HMENU) -> i32;
    fn CreateIcon(
        instance: HINSTANCE,
        width: i32,
        height: i32,
        planes: u8,
        bits_per_pixel: u8,
        and_bits: *const u8,
        xor_bits: *const u8,
    ) -> HICON;
    fn DestroyIcon(icon: HICON) -> i32;
    fn FindWindowW(class: *const u16, name: *const u16) -> HWND;
    fn BringWindowToTop(hwnd: HWND) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
}

#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(msg: u32, data: *mut NotifyIconData) -> i32;
    fn ShellExecuteW(
        hwnd: HWND,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

/// The tray icon. Dropping it removes the icon from the notification area.
pub struct Tray {
    hwnd: HWND,
    icon: HICON,
}

impl Tray {
    /// Add the tray icon to the notification area. Call once from the main thread.
    pub fn install() -> Self {
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let class_name = wide("CinderTray");

            let cls = WndClassExW {
                cb_size: mem::size_of::<WndClassExW>() as u32,
                style: 0,
                lpfn_wnd_proc: tray_wnd_proc,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: instance,
                h_icon: std::ptr::null_mut(),
                h_cursor: std::ptr::null_mut(),
                hbr_background: std::ptr::null_mut(),
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: class_name.as_ptr(),
                h_icon_sm: std::ptr::null_mut(),
            };
            RegisterClassExW(&cls);

            // A hidden, tool-window top-level window (never shown, so no taskbar
            // button). It must be a real top-level window rather than a message-only
            // one so it receives the TaskbarCreated broadcast used to recover the
            // icon when Explorer starts late at login or restarts.
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class_name.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null_mut(),
            );

            let icon = make_icon(instance);
            ICON.store(icon, Ordering::SeqCst);

            // Register the broadcast Explorer sends when the taskbar is (re)created.
            // The id is dynamic, so it has to be looked up rather than hardcoded.
            TASKBAR_CREATED.store(
                RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
                Ordering::SeqCst,
            );

            // The first add can fail silently at login before the taskbar exists;
            // the TaskbarCreated handler re-adds the icon once Explorer is ready.
            add_icon(hwnd);

            Tray { hwnd, icon }
        }
    }
}

/// Build the notification-area data and add the icon. Called on install and again
/// whenever Explorer broadcasts TaskbarCreated. Returns whether the add succeeded.
unsafe fn add_icon(hwnd: HWND) -> bool {
    let mut tip = [0u16; 128];
    for (i, c) in "Cindershift".encode_utf16().enumerate() {
        tip[i] = c;
    }

    let mut data: NotifyIconData = mem::zeroed();
    data.cb_size = mem::size_of::<NotifyIconData>() as u32;
    data.hwnd = hwnd;
    data.uid = TRAY_UID;
    data.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_GUID;
    data.u_callback_message = WM_TRAY;
    data.h_icon = ICON.load(Ordering::SeqCst);
    data.sz_tip = tip;
    data.guid_item = CINDERSHIFT_GUID;

    if Shell_NotifyIconW(NIM_ADD, &mut data) == 0 {
        return false;
    }

    // NOTIFYICON_VERSION_4: right-click arrives as WM_CONTEXTMENU so popup menus
    // work correctly, and Windows remembers the icon's tray position via the GUID.
    let mut ver: NotifyIconData = mem::zeroed();
    ver.cb_size = mem::size_of::<NotifyIconData>() as u32;
    ver.hwnd = hwnd;
    ver.uid = TRAY_UID;
    ver.guid_item = CINDERSHIFT_GUID;
    ver.u_version = NOTIFYICON_VERSION_4;
    Shell_NotifyIconW(NIM_SETVERSION, &mut ver);

    // On the very first startup show a balloon tip explaining how to pin the icon.
    // Windows 11 22H2+ removed tray-icon dragging; the only way to make the icon
    // permanently visible is Settings > Personalization > Taskbar > Other system
    // tray icons, or right-clicking this icon and choosing "Tray visibility".
    if !BALLOON_SHOWN.swap(true, Ordering::SeqCst) {
        let mut b: NotifyIconData = mem::zeroed();
        b.cb_size = mem::size_of::<NotifyIconData>() as u32;
        b.hwnd = hwnd;
        b.uid = TRAY_UID;
        b.u_flags = NIF_INFO | NIF_GUID;
        b.guid_item = CINDERSHIFT_GUID;
        b.dw_info_flags = NIIF_INFO;
        encode_utf16(
            "Cindershift",
            &mut b.sz_info_title,
        );
        encode_utf16(
            "Running in the system tray. Right-click the icon and choose \
             \"Tray visibility\" to pin it permanently.",
            &mut b.sz_info,
        );
        Shell_NotifyIconW(NIM_MODIFY, &mut b);
    }

    true
}

fn encode_utf16(s: &str, buf: &mut [u16]) {
    let max = buf.len() - 1;
    for (i, c) in s.encode_utf16().enumerate() {
        if i >= max {
            break;
        }
        buf[i] = c;
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let mut data: NotifyIconData = mem::zeroed();
            data.cb_size = mem::size_of::<NotifyIconData>() as u32;
            data.hwnd = self.hwnd;
            data.uid = TRAY_UID;
            data.guid_item = CINDERSHIFT_GUID;
            Shell_NotifyIconW(NIM_DELETE, &mut data);
            DestroyWindow(self.hwnd);
            DestroyIcon(self.icon);
        }
    }
}

unsafe extern "system" fn tray_wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Explorer broadcasts this after (re)creating the taskbar. Re-adding the icon
    // here is what makes it appear reliably at login and survive an Explorer crash.
    let taskbar_created = TASKBAR_CREATED.load(Ordering::SeqCst);
    if taskbar_created != 0 && msg == taskbar_created {
        add_icon(hwnd);
        return 0;
    }

    match msg {
        WM_TRAY => {
            match (lp & 0xFFFF) as u32 {
                // Version 4 sends WM_CONTEXTMENU for right-click; older shells
                // send WM_RBUTTONUP. Handle both so the menu always appears.
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                WM_LBUTTONDBLCLK => open_settings(),
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            match wp & 0xFFFF {
                ID_SETTINGS => open_settings(),
                ID_TRAY_VISIBILITY => {
                    ShellExecuteW(
                        std::ptr::null_mut(),
                        wide("open").as_ptr(),
                        wide("ms-settings:taskbar").as_ptr(),
                        std::ptr::null(),
                        std::ptr::null(),
                        1,
                    );
                }
                ID_QUIT => PostQuitMessage(0),
                _ => {}
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn open_settings() {
    // If there's an existing settings window, surface it rather than
    // ignoring the click or trying to open a second one.
    if SETTINGS_OPEN.load(Ordering::SeqCst) {
        unsafe {
            let hwnd = FindWindowW(wide("CinderSettings").as_ptr(), std::ptr::null());
            if !hwnd.is_null() {
                SetForegroundWindow(hwnd);
                BringWindowToTop(hwnd);
                return;
            }
            // Flag is true but no window exists — the settings thread died
            // without clearing it. Reset so we can open fresh.
            SETTINGS_OPEN.store(false, Ordering::SeqCst);
        }
    }
    if SETTINGS_OPEN.swap(true, Ordering::SeqCst) {
        return; // Another thread claimed the slot between our check and swap.
    }
    std::thread::spawn(|| {
        struct Guard;
        impl Drop for Guard {
            fn drop(&mut self) {
                SETTINGS_OPEN.store(false, Ordering::SeqCst);
            }
        }
        let _guard = Guard;
        ui::settings::open();
    });
}

unsafe fn show_menu(hwnd: HWND) {
    let hmenu = CreatePopupMenu();
    AppendMenuW(hmenu, MF_STRING, ID_SETTINGS, wide("Settings").as_ptr());
    AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(hmenu, MF_STRING, ID_TRAY_VISIBILITY, wide("Tray visibility...").as_ptr());

    let mut pos = Pos { x: 0, y: 0 };
    GetCursorPos(&mut pos);

    // SetForegroundWindow + PostMessage(WM_NULL) are a documented Windows
    // requirement so the popup dismisses cleanly when the user clicks outside it.
    SetForegroundWindow(hwnd);
    TrackPopupMenu(
        hmenu,
        TPM_BOTTOMALIGN | TPM_RIGHTALIGN,
        pos.x,
        pos.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(hmenu);
}

/// Mountain-range silhouette with a sun peeking above the centre peak.
/// 32×32 fully-opaque (AND mask all zero). Sky fades from deep night-blue at
/// the top to warm amber near the horizon; a warm glow radiates from the sun.
unsafe fn make_icon(instance: HINSTANCE) -> HICON {
    const S: i32 = 32;
    // AND mask all 0 = fully opaque (4 bytes per row × 32 rows = 128 bytes).
    let and_mask = [0u8; 128];
    let mut xor_mask = [0u8; (S * S * 4) as usize]; // BGRA

    // Mountain profile: for each x column (0..S), the y pixel where the
    // mountain silhouette begins (pixels at or below this are mountain).
    const PROFILE: [i32; 32] = [
        28, 26, 23, 20, 18, 15, 12, 9, 10, 12, 15, 18, 21, 18, 13, 8, 5, 8, 12, 15, 18, 19, 18, 15,
        12, 15, 19, 22, 25, 28, 31, 32,
    ];

    // Sun: centre (16.0, 4.5), radius 5.8
    let sun_cx: f32 = 16.0;
    let sun_cy: f32 = 4.5;
    let sun_r: f32 = 5.8;
    let glow_r: f32 = sun_r * 2.6;

    for y in 0..S {
        for x in 0..S {
            let mtn = PROFILE[x as usize];
            let dx = x as f32 + 0.5 - sun_cx;
            let dy = y as f32 + 0.5 - sun_cy;
            let dist = (dx * dx + dy * dy).sqrt();

            let (r, g, b) = if y >= mtn {
                // Mountain silhouette: dark blue-slate
                (18u8, 20u8, 34u8)
            } else if dist <= sun_r {
                // Sun disc: amber-gold, slightly cooler at the edge
                let e = dist / sun_r;
                (
                    (255.0 - e * 22.0) as u8,
                    (172.0 - e * 52.0) as u8,
                    (48.0 - e * 32.0) as u8,
                )
            } else {
                // Sky: deep night-blue at top → warm amber near the mountains
                let t = (y as f32 / S as f32).clamp(0.0, 1.0);
                let br = (14.0 + t * 66.0) as u8;
                let bg = (16.0 + t * 25.0) as u8;
                let bb = (36.0 - t * 14.0) as u8;
                // Add a warm glow halo around the sun
                let glow = ((1.0 - dist / glow_r).max(0.0)).powi(2);
                let r = (br as f32 * (1.0 - glow * 0.55) + 175.0 * glow * 0.55) as u8;
                let g = (bg as f32 * (1.0 - glow * 0.38) + 95.0 * glow * 0.38) as u8;
                let b = (bb as f32 * (1.0 - glow * 0.22) + 32.0 * glow * 0.22) as u8;
                (r, g, b)
            };

            let px = ((y * S + x) * 4) as usize;
            xor_mask[px] = b;
            xor_mask[px + 1] = g;
            xor_mask[px + 2] = r;
        }
    }

    CreateIcon(instance, S, S, 1, 32, and_mask.as_ptr(), xor_mask.as_ptr())
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
