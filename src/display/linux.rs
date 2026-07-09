//! The Linux color pipeline.
//!
//! Warmth and brightness are applied through XRandR's per-CRTC gamma ramps on
//! every active output. Each CRTC's 16-bit LUT is replaced with a warmth-
//! adjusted curve on every call to `apply`. On drop the ramps are reset to
//! linear (neutral) so the screen returns to normal.
//!
//! Wayland does not expose per-CRTC gamma through a stable protocol in all
//! compositors; that path is a TODO for a later pass.
//!
//! Not smoke-tested — implemented for Linux but built and verified on Windows.

use super::Display;
use crate::color::kelvin_to_rgb;
use crate::redmode::RedMode;
use crate::schedule::ScreenTarget;
use std::ffi::c_void;

// X11 handle types.
type XDisplay = *mut c_void;
type XWindow = usize;
type RRCrtc = usize;
type Time = usize;

// Partial XRRScreenResources — only the fields we read.
#[repr(C)]
struct XRRScreenResources {
    timestamp: Time,
    config_timestamp: Time,
    ncrtc: i32,
    crtcs: *mut RRCrtc,
    noutput: i32,
    outputs: *mut usize,
    nmode: i32,
    modes: *mut c_void,
}

// XRRCrtcGamma holds a per-channel 16-bit LUT.
#[repr(C)]
struct XRRCrtcGamma {
    size: i32,
    red: *mut u16,
    green: *mut u16,
    blue: *mut u16,
}

#[link(name = "X11")]
extern "C" {
    fn XOpenDisplay(display_name: *const u8) -> XDisplay;
    fn XCloseDisplay(display: XDisplay) -> i32;
    fn XDefaultRootWindow(display: XDisplay) -> XWindow;
}

#[link(name = "Xrandr")]
extern "C" {
    fn XRRGetScreenResources(display: XDisplay, window: XWindow) -> *mut XRRScreenResources;
    fn XRRFreeScreenResources(resources: *mut XRRScreenResources);
    fn XRRGetCrtcGammaSize(display: XDisplay, crtc: RRCrtc) -> i32;
    fn XRRAllocGamma(size: i32) -> *mut XRRCrtcGamma;
    fn XRRSetCrtcGamma(display: XDisplay, crtc: RRCrtc, gamma: *mut XRRCrtcGamma);
    fn XRRFreeGamma(gamma: *mut XRRCrtcGamma);
}

pub struct LinuxDisplay {
    red_mode: RedMode,
    last_target: Option<ScreenTarget>,
    xdpy: XDisplay,
}

impl LinuxDisplay {
    pub fn new() -> Self {
        // Try to open the X display; null if not available (e.g. Wayland-only).
        // SAFETY: XOpenDisplay is safe to call with a null name (uses $DISPLAY).
        let xdpy = unsafe { XOpenDisplay(std::ptr::null()) };
        LinuxDisplay {
            red_mode: RedMode::Off,
            last_target: None,
            xdpy,
        }
    }

    fn reapply(&self) {
        if self.xdpy.is_null() {
            return;
        }
        let Some(ref target) = self.last_target else {
            return;
        };
        let (rm, gm, bm) = kelvin_to_rgb(target.warmth_kelvin);
        let b = target.brightness;

        // SAFETY: display is valid (non-null checked above).
        unsafe {
            let root = XDefaultRootWindow(self.xdpy);
            let res = XRRGetScreenResources(self.xdpy, root);
            if res.is_null() {
                return;
            }
            let ncrtc = (*res).ncrtc;
            let crtcs = std::slice::from_raw_parts((*res).crtcs, ncrtc as usize);

            for &crtc in crtcs {
                let size = XRRGetCrtcGammaSize(self.xdpy, crtc);
                if size <= 0 {
                    continue;
                }
                let gamma = XRRAllocGamma(size);
                if gamma.is_null() {
                    continue;
                }
                let n = size as usize;
                let red = std::slice::from_raw_parts_mut((*gamma).red, n);
                let green = std::slice::from_raw_parts_mut((*gamma).green, n);
                let blue = std::slice::from_raw_parts_mut((*gamma).blue, n);

                for i in 0..n {
                    let v = i as f32 / (n - 1) as f32;
                    let entry = |m: f32| ((v * m * b).clamp(0.0, 1.0) * 65535.0) as u16;

                    match self.red_mode {
                        RedMode::Off => {
                            red[i] = entry(rm);
                            green[i] = entry(gm);
                            blue[i] = entry(bm);
                        }
                        RedMode::Pure => {
                            red[i] = entry(rm);
                            green[i] = 0;
                            blue[i] = 0;
                        }
                        RedMode::Monochrome => {
                            // Luminance through the red channel only.
                            let lum = (0.2126 * v * rm + 0.7152 * v * gm + 0.0722 * v * bm) * b;
                            red[i] = (lum.clamp(0.0, 1.0) * 65535.0) as u16;
                            green[i] = 0;
                            blue[i] = 0;
                        }
                        RedMode::Amber => {
                            red[i] = entry(rm);
                            green[i] = ((v * gm * 0.40 * b).clamp(0.0, 1.0) * 65535.0) as u16;
                            blue[i] = 0;
                        }
                    }
                }

                XRRSetCrtcGamma(self.xdpy, crtc, gamma);
                XRRFreeGamma(gamma);
            }

            XRRFreeScreenResources(res);
        }
    }

    fn restore_linear(&self) {
        if self.xdpy.is_null() {
            return;
        }
        // SAFETY: display is valid.
        unsafe {
            let root = XDefaultRootWindow(self.xdpy);
            let res = XRRGetScreenResources(self.xdpy, root);
            if res.is_null() {
                return;
            }
            let ncrtc = (*res).ncrtc;
            let crtcs = std::slice::from_raw_parts((*res).crtcs, ncrtc as usize);

            for &crtc in crtcs {
                let size = XRRGetCrtcGammaSize(self.xdpy, crtc);
                if size <= 0 {
                    continue;
                }
                let gamma = XRRAllocGamma(size);
                if gamma.is_null() {
                    continue;
                }
                let n = size as usize;
                let red = std::slice::from_raw_parts_mut((*gamma).red, n);
                let green = std::slice::from_raw_parts_mut((*gamma).green, n);
                let blue = std::slice::from_raw_parts_mut((*gamma).blue, n);

                for i in 0..n {
                    let v = (i as f32 / (n - 1) as f32 * 65535.0) as u16;
                    red[i] = v;
                    green[i] = v;
                    blue[i] = v;
                }

                XRRSetCrtcGamma(self.xdpy, crtc, gamma);
                XRRFreeGamma(gamma);
            }

            XRRFreeScreenResources(res);
        }
    }
}

impl Display for LinuxDisplay {
    fn apply(&mut self, target: ScreenTarget) {
        self.last_target = Some(target);
        self.reapply();
    }

    fn set_red_mode(&mut self, mode: RedMode) {
        self.red_mode = mode;
        self.reapply();
    }
}

impl Drop for LinuxDisplay {
    fn drop(&mut self) {
        self.restore_linear();
        if !self.xdpy.is_null() {
            // SAFETY: display was opened by us and not used after this point.
            unsafe { XCloseDisplay(self.xdpy) };
        }
    }
}
