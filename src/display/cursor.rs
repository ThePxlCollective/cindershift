//! Recoloring the Windows mouse cursor.
//!
//! The screen color effect cannot reach the mouse cursor, because Windows draws
//! the cursor on a separate layer that sits above everything else. So when a red
//! mode turns on we swap the system cursor for a dim red copy of itself, and put
//! the normal one back when it turns off. The copy keeps the real cursor's shape
//! and hotspot, and only changes the color.
//!
//! The trick for keeping the shape is to paint a canvas a color nothing uses,
//! draw the real cursor over it, and then treat whatever still holds that color
//! as the see through part. Everything else becomes dim red.

use std::ffi::c_void;
use std::mem::size_of;

/// An opaque Windows handle, here a cursor, bitmap, or device context.
type Handle = *mut c_void;

// The system cursors we recolor. These cover the shapes people actually see day
// to day: the arrow, the text beam, the link hand, the resize arrows, and so on.
// The animated busy cursors are left alone, since recoloring a single frame of an
// animation looks worse than leaving it.
const OCR_NORMAL: u16 = 32512; // arrow
const OCR_IBEAM: u16 = 32513; // text
const OCR_CROSS: u16 = 32515; // crosshair
const OCR_UP: u16 = 32516; // vertical arrow
const OCR_SIZE_NWSE: u16 = 32642; // resize, top left to bottom right
const OCR_SIZE_NESW: u16 = 32643; // resize, top right to bottom left
const OCR_SIZE_WE: u16 = 32644; // resize, left and right
const OCR_SIZE_NS: u16 = 32645; // resize, up and down
const OCR_SIZE_ALL: u16 = 32646; // move
const OCR_NO: u16 = 32648; // not allowed
const OCR_HAND: u16 = 32649; // link hand
const OCR_HELP: u16 = 32651; // arrow with question mark
const RECOLORED: [u16; 12] = [
    OCR_NORMAL,
    OCR_IBEAM,
    OCR_CROSS,
    OCR_UP,
    OCR_SIZE_NWSE,
    OCR_SIZE_NESW,
    OCR_SIZE_WE,
    OCR_SIZE_NS,
    OCR_SIZE_ALL,
    OCR_NO,
    OCR_HAND,
    OCR_HELP,
];

// The red channel is always full for the cursor. Green and blue are passed in
// by the caller so each mode can tune the tint independently — monochrome needs
// a warmer red to pop against a red-toned screen, pure needs near-zero green
// and blue so it does not look grey against a red-only background.
const CURSOR_R: f32 = 255.0;

// Values from the Windows headers, named here so the calls below read clearly.
const IMAGE_CURSOR: u32 = 2;
const LR_DEFAULTSIZE: u32 = 0x0000_0040;
const LR_SHARED: u32 = 0x0000_8000;
const DI_NORMAL: u32 = 0x0003;
const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;
const SM_CXCURSOR: i32 = 13;
const SM_CYCURSOR: i32 = 14;
const SPI_SETCURSORS: u32 = 0x0057;

/// Matches the Windows ICONINFO struct. Field order and sizes must stay exact.
#[repr(C)]
struct IconInfo {
    is_icon: i32,
    hotspot_x: u32,
    hotspot_y: u32,
    mask: Handle,
    color: Handle,
}

/// Matches the Windows BITMAPINFOHEADER struct. Field order and sizes must stay
/// exact.
#[repr(C)]
struct BitmapHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_pixels_per_meter: i32,
    y_pixels_per_meter: i32,
    colors_used: u32,
    colors_important: u32,
}

impl BitmapHeader {
    /// A top down (negative height) 32 bit canvas we can read back pixel by pixel.
    fn canvas(width: i32, height: i32) -> Self {
        BitmapHeader {
            size: size_of::<BitmapHeader>() as u32,
            width,
            height: -height,
            planes: 1,
            bit_count: 32,
            compression: BI_RGB,
            size_image: 0,
            x_pixels_per_meter: 0,
            y_pixels_per_meter: 0,
            colors_used: 0,
            colors_important: 0,
        }
    }
}

#[link(name = "user32")]
extern "system" {
    fn LoadImageW(instance: Handle, name: *const u16, kind: u32, cx: i32, cy: i32, load: u32) -> Handle;
    fn GetIconInfo(icon: Handle, info: *mut IconInfo) -> i32;
    fn CreateIconIndirect(info: *const IconInfo) -> Handle;
    fn SetSystemCursor(cursor: Handle, id: u32) -> i32;
    fn SystemParametersInfoW(action: u32, param: u32, value: *mut c_void, notify: u32) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn DrawIconEx(dc: Handle, x: i32, y: i32, icon: Handle, cx: i32, cy: i32, step: u32, brush: Handle, flags: u32) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: Handle) -> Handle;
    fn CreateDIBSection(dc: Handle, header: *const BitmapHeader, usage: u32, bits: *mut *mut c_void, section: Handle, offset: u32) -> Handle;
    fn CreateBitmap(width: i32, height: i32, planes: u32, bit_count: u32, bits: *const c_void) -> Handle;
    fn SelectObject(dc: Handle, object: Handle) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
    fn DeleteDC(dc: Handle) -> i32;
    fn GdiFlush() -> i32;
}

/// Swap the recolored cursors in for every mode that uses one. `brightness` is
/// the cursor's own setting. `tint_g` and `tint_b` control how much green and
/// blue the bright parts carry: lower values mean a purer, more saturated red.
pub(super) fn swap_red(brightness: f32, tint_g: f32, tint_b: f32) {
    for &id in &RECOLORED {
        // SAFETY: each call builds one red cursor and hands it to Windows, which
        // then owns it.
        unsafe {
            if let Some(cursor) = red_copy(id, brightness, tint_g, tint_b) {
                SetSystemCursor(cursor, id as u32);
            }
        }
    }
}

/// Put the user's normal cursors back by reloading them from their settings.
pub(super) fn restore() {
    // SAFETY: this reads no memory of ours and only asks Windows to reload.
    unsafe {
        SystemParametersInfoW(SPI_SETCURSORS, 0, std::ptr::null_mut(), 0);
    }
}

/// Build a red copy of a system cursor, keeping its shape and hotspot. Bright
/// parts of the cursor become bright red and the dark outline stays dark, so the
/// pointer reads clearly against a red screen. The returned handle is the
/// caller's to hand to Windows.
///
/// SAFETY: calls a chain of Windows drawing functions. Every handle is checked
/// before use and every temporary object we make is freed before returning.
unsafe fn red_copy(system_id: u16, brightness: f32, tint_g: f32, tint_b: f32) -> Option<Handle> {
    let width = GetSystemMetrics(SM_CXCURSOR);
    let height = GetSystemMetrics(SM_CYCURSOR);
    if width <= 0 || height <= 0 {
        return None;
    }

    // Load the live system cursor. LR_SHARED means we must not free this handle.
    let source = LoadImageW(
        std::ptr::null_mut(),
        system_id as usize as *const u16,
        IMAGE_CURSOR,
        0,
        0,
        LR_DEFAULTSIZE | LR_SHARED,
    );
    if source.is_null() {
        return None;
    }

    // Pull the hotspot from the original so the red copy points at the same spot.
    let mut info = IconInfo {
        is_icon: 0,
        hotspot_x: 0,
        hotspot_y: 0,
        mask: std::ptr::null_mut(),
        color: std::ptr::null_mut(),
    };
    if GetIconInfo(source, &mut info) == 0 {
        return None;
    }
    // GetIconInfo hands back bitmaps that are ours to free.
    if !info.mask.is_null() {
        DeleteObject(info.mask);
    }
    if !info.color.is_null() {
        DeleteObject(info.color);
    }

    let memory_dc = CreateCompatibleDC(std::ptr::null_mut());
    let header = BitmapHeader::canvas(width, height);
    let mut pixels: *mut c_void = std::ptr::null_mut();
    let canvas = CreateDIBSection(memory_dc, &header, DIB_RGB_COLORS, &mut pixels, std::ptr::null_mut(), 0);
    if canvas.is_null() || pixels.is_null() {
        DeleteDC(memory_dc);
        return None;
    }
    let previous = SelectObject(memory_dc, canvas);

    // Paint the sentinel, draw the cursor, then read the shape back. A 32 bit DIB
    // stores each pixel as 0xAARRGGBB, so magenta with no alpha is 0x00FF00FF.
    const SENTINEL: u32 = 0x00FF_00FF;
    let count = (width * height) as usize;
    let canvas_pixels = pixels as *mut u32;
    for i in 0..count {
        *canvas_pixels.add(i) = SENTINEL;
    }
    DrawIconEx(memory_dc, 0, 0, source, width, height, 0, std::ptr::null_mut(), DI_NORMAL);
    GdiFlush();

    // Whatever still holds the sentinel is see through. Everything else keeps its
    // own light and dark shape, but in red: a pixel's brightness sets how much red
    // it gets, so the light body turns bright red and the dark outline stays dark.
    // `brightness` scales how bright the light parts are allowed to go.
    for i in 0..count {
        let pixel = *canvas_pixels.add(i);
        let r = ((pixel >> 16) & 0xFF) as f32;
        let g = ((pixel >> 8) & 0xFF) as f32;
        let b = (pixel & 0xFF) as f32;
        // The magenta sentinel and its anti-aliased fringe are the see-through
        // part. Fringe pixels are a blend of cursor and magenta, so they read
        // magenta-dominant: red and blue both well above green. Dropping them
        // (not just the exact sentinel) keeps the cursor from gaining a fat opaque
        // halo of half-transparent edge pixels, which is what made the black
        // border look too thick.
        if b - g > 40.0 && r - g > 40.0 {
            *canvas_pixels.add(i) = 0x0000_0000;
            continue;
        }
        // How light this part of the cursor is, from 0 (the dark outline) up to 1
        // (the bright body), scaled by the cursor's own brightness setting.
        let strength = ((0.299 * r + 0.587 * g + 0.114 * b) / 255.0 * brightness).clamp(0.0, 1.0);
        let red = (CURSOR_R * strength) as u32;
        let green = (tint_g * strength) as u32;
        let blue = (tint_b * strength) as u32;
        *canvas_pixels.add(i) = 0xFF00_0000 | (red << 16) | (green << 8) | blue;
    }

    // Ring the whole cursor with a one pixel black halo. A red body alone blends
    // into a red screen, but a dark edge around it separates the shape cleanly
    // against any background. We work from a snapshot of what was solid so the
    // halo grows once rather than feeding on itself.
    let mut was_solid = vec![false; count];
    for (i, slot) in was_solid.iter_mut().enumerate() {
        *slot = (*canvas_pixels.add(i) >> 24) != 0;
    }
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            if !was_solid[index] && touches_solid(&was_solid, width, height, x, y) {
                *canvas_pixels.add(index) = 0xFF00_0000; // opaque black
            }
        }
    }

    // A color cursor carries its own alpha, so an all zero mask lets the alpha
    // channel decide what shows.
    let mask_row_bytes = (((width + 15) / 16) * 2) as usize;
    let mask_bits = vec![0u8; mask_row_bytes * height as usize];
    let mask = CreateBitmap(width, height, 1, 1, mask_bits.as_ptr() as *const c_void);

    let red_info = IconInfo {
        is_icon: 0, // FALSE marks this as a cursor rather than an icon
        hotspot_x: info.hotspot_x,
        hotspot_y: info.hotspot_y,
        mask,
        color: canvas,
    };
    let cursor = CreateIconIndirect(&red_info);

    // CreateIconIndirect copies the bitmaps, so our temporaries can go now.
    SelectObject(memory_dc, previous);
    DeleteObject(canvas);
    DeleteObject(mask);
    DeleteDC(memory_dc);

    if cursor.is_null() {
        None
    } else {
        Some(cursor)
    }
}

/// Whether any of the eight neighbors of `(x, y)` is solid in the given map. Used
/// to draw the halo one pixel outside the cursor's edge.
fn touches_solid(solid: &[bool], width: i32, height: i32, x: i32, y: i32) -> bool {
    for dy in -1..=1 {
        for dx in -1..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let (nx, ny) = (x + dx, y + dy);
            if nx >= 0 && nx < width && ny >= 0 && ny < height && solid[(ny * width + nx) as usize] {
                return true;
            }
        }
    }
    false
}
