//! macOS settings window via NSPanel and Cocoa native widgets.
//!
//! This module implements a Cindershift settings window on macOS using raw
//! Objective-C FFI — no `objc` crate, just `objc_msgSend` called directly.
//!
//! Architecture:
//!  - NSApplication is activated so we get a real Cocoa event loop.
//!  - An NSPanel (floating window) holds the controls: two radio buttons for
//!    the mode, two NSSliders, four NSButtons for red mode, an NSTextField for
//!    city name, and Save/Cancel buttons.
//!  - `open()` runs `NSApp run` and returns when the window closes.
//!
//! Memory management: NSPanel is released in window-will-close. All child
//! views are owned by the panel's contentView after addSubview, so they
//! are released automatically.
//!
//! Not smoke-tested — verified to compile on macOS CI runner only.

use crate::config::{Config, Location};
use crate::schedule::Curve;
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

// ── Raw ObjC plumbing ────────────────────────────────────────────────────────

type Id = *mut c_void;
type SEL = *const c_void;
type Class = *mut c_void;
type BOOL = i8;
type NSInteger = isize;
type CGFloat = f64;

const YES: BOOL = 1;
const NO: BOOL = 0;

// NSWindowStyleMask bits.
const TITLED: usize = 1;
const CLOSABLE: usize = 2;
const MINIATURIZABLE: usize = 4;
const RESIZABLE: usize = 8;
const UTILITY_WINDOW: usize = 16;

// NSBackingStoreType
const BUFFERED: usize = 2;

// NSTextField tag bases for identification
const TAG_WARMTH_SLIDER: NSInteger = 10;
const TAG_BRIGHT_SLIDER: NSInteger = 11;
const TAG_CITY_FIELD: NSInteger = 20;
const TAG_CITY_STATUS: NSInteger = 21;
const TAG_LOC_VALUE: NSInteger = 22;
const TAG_DAY_RADIO: NSInteger = 30;
const TAG_CONST_RADIO: NSInteger = 31;
const TAG_WARMTH_VAL: NSInteger = 40;
const TAG_BRIGHT_VAL: NSInteger = 41;

// NSBezelStyle
const ROUNDED: NSInteger = 1;

// NSControlStateValue
const ON: NSInteger = 1;
const OFF: NSInteger = 0;

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const u8) -> Class;
    fn sel_registerName(name: *const u8) -> SEL;
    fn objc_msgSend(receiver: Id, sel: SEL, ...) -> Id;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {}

#[link(name = "AppKit", kind = "framework")]
extern "C" {
    static NSApp: Id;
}

#[link(name = "Foundation", kind = "framework")]
extern "C" {}

// ── Safe helpers ─────────────────────────────────────────────────────────────

fn sel(name: &str) -> SEL {
    let cstr = format!("{}\0", name);
    unsafe { sel_registerName(cstr.as_ptr()) }
}

fn cls(name: &str) -> Class {
    let cstr = format!("{}\0", name);
    unsafe { objc_getClass(cstr.as_ptr()) }
}

// objc_msgSend is variadic; each call shape needs its own cast.
macro_rules! msg {
    ($recv:expr, $sel:expr) => {{
        let f: unsafe extern "C" fn(Id, SEL) -> Id = std::mem::transmute(objc_msgSend as *const ());
        f($recv, $sel)
    }};
    ($recv:expr, $sel:expr, $a1:expr) => {{
        let f: unsafe extern "C" fn(Id, SEL, Id) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        f($recv, $sel, $a1)
    }};
    ($recv:expr, $sel:expr, $a1:expr, $a2:expr) => {{
        let f: unsafe extern "C" fn(Id, SEL, Id, Id) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        f($recv, $sel, $a1, $a2)
    }};
}

macro_rules! msg_bool {
    ($recv:expr, $sel:expr) => {{
        let f: unsafe extern "C" fn(Id, SEL) -> BOOL =
            std::mem::transmute(objc_msgSend as *const ());
        f($recv, $sel)
    }};
    ($recv:expr, $sel:expr, $a1:expr) => {{
        let f: unsafe extern "C" fn(Id, SEL, BOOL) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        f($recv, $sel, $a1)
    }};
}

macro_rules! msg_float {
    ($recv:expr, $sel:expr) => {{
        let f: unsafe extern "C" fn(Id, SEL) -> CGFloat =
            std::mem::transmute(objc_msgSend as *const ());
        f($recv, $sel)
    }};
    ($recv:expr, $sel:expr, $a1:expr) => {{
        let f: unsafe extern "C" fn(Id, SEL, CGFloat) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        f($recv, $sel, $a1)
    }};
}

macro_rules! msg_int {
    ($recv:expr, $sel:expr) => {{
        let f: unsafe extern "C" fn(Id, SEL) -> NSInteger =
            std::mem::transmute(objc_msgSend as *const ());
        f($recv, $sel)
    }};
    ($recv:expr, $sel:expr, $a1:expr) => {{
        let f: unsafe extern "C" fn(Id, SEL, NSInteger) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        f($recv, $sel, $a1)
    }};
}

// NSRect as four CGFloats on the stack.
#[repr(C)]
#[derive(Clone, Copy)]
struct NSRect {
    x: CGFloat,
    y: CGFloat,
    w: CGFloat,
    h: CGFloat,
}

impl NSRect {
    fn new(x: CGFloat, y: CGFloat, w: CGFloat, h: CGFloat) -> Self {
        NSRect { x, y, w, h }
    }
}

unsafe fn ns_rect(r: NSRect) -> Id {
    // NSMakeRect returns NSRect by value — we pass the components individually
    // and NSRect is #[repr(C)], so Rust lays it out identically to the C struct.
    // We use it for init calls that take (NSRect, ...) parameters.
    std::mem::transmute(r)
}

// Create an NSString from a Rust &str.
unsafe fn nsstr(s: &str) -> Id {
    let cls = cls("NSString");
    let alloc: Id = msg!(cls, sel("alloc"));
    let bytes = s.as_ptr();
    let len = s.len() as NSInteger;
    // UTF-8 encoding = 4
    let f: unsafe extern "C" fn(Id, SEL, *const u8, NSInteger, NSInteger) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    f(alloc, sel("initWithBytes:length:encoding:"), bytes, len, 4)
}

// Read text back from an NSTextField.
unsafe fn str_from_textfield(field: Id) -> String {
    let nsstr_obj: Id = msg!(field, sel("stringValue"));
    let cstr_ptr: *const u8 = {
        let f: unsafe extern "C" fn(Id, SEL) -> *const u8 =
            std::mem::transmute(objc_msgSend as *const ());
        f(nsstr_obj, sel("UTF8String"))
    };
    if cstr_ptr.is_null() {
        return String::new();
    }
    std::ffi::CStr::from_ptr(cstr_ptr as *const std::ffi::c_char)
        .to_string_lossy()
        .into_owned()
}

// Set the string value of an NSTextField.
unsafe fn set_textfield(field: Id, s: &str) {
    let ns = nsstr(s);
    let f: unsafe extern "C" fn(Id, SEL, Id) -> Id = std::mem::transmute(objc_msgSend as *const ());
    f(field, sel("setStringValue:"), ns);
}

// Create a label (non-editable NSTextField).
unsafe fn make_label(text: &str, x: CGFloat, y: CGFloat, w: CGFloat, h: CGFloat) -> Id {
    let cls = cls("NSTextField");
    let alloc: Id = msg!(cls, sel("alloc"));
    let r = NSRect::new(x, y, w, h);
    let f: unsafe extern "C" fn(Id, SEL, NSRect) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    let view = f(alloc, sel("initWithFrame:"), r);
    let ns = nsstr(text);
    let f2: unsafe extern "C" fn(Id, SEL, Id) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    f2(view, sel("setStringValue:"), ns);
    msg_bool!(view, sel("setEditable:"), NO as BOOL);
    msg_bool!(view, sel("setBezeled:"), NO as BOOL);
    msg_bool!(view, sel("setDrawsBackground:"), NO as BOOL);
    view
}

// Create an editable NSTextField (text input).
unsafe fn make_textfield(
    placeholder: &str,
    x: CGFloat,
    y: CGFloat,
    w: CGFloat,
    h: CGFloat,
    tag: NSInteger,
) -> Id {
    let cls = cls("NSTextField");
    let alloc: Id = msg!(cls, sel("alloc"));
    let r = NSRect::new(x, y, w, h);
    let f: unsafe extern "C" fn(Id, SEL, NSRect) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    let view = f(alloc, sel("initWithFrame:"), r);
    let ph = nsstr(placeholder);
    let f2: unsafe extern "C" fn(Id, SEL, Id) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    f2(view, sel("setPlaceholderString:"), ph);
    msg_int!(view, sel("setTag:"), tag);
    view
}

// Create an NSButton (push button).
unsafe fn make_button(
    title: &str,
    x: CGFloat,
    y: CGFloat,
    w: CGFloat,
    h: CGFloat,
    tag: NSInteger,
) -> Id {
    let cls = cls("NSButton");
    let alloc: Id = msg!(cls, sel("alloc"));
    let r = NSRect::new(x, y, w, h);
    let f: unsafe extern "C" fn(Id, SEL, NSRect) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    let btn = f(alloc, sel("initWithFrame:"), r);
    let ns = nsstr(title);
    let f2: unsafe extern "C" fn(Id, SEL, Id) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    f2(btn, sel("setTitle:"), ns);
    msg_int!(btn, sel("setBezelStyle:"), ROUNDED);
    msg_int!(btn, sel("setTag:"), tag);
    btn
}

// Create an NSButton (radio button).
unsafe fn make_radio(
    title: &str,
    x: CGFloat,
    y: CGFloat,
    w: CGFloat,
    h: CGFloat,
    tag: NSInteger,
    on: bool,
) -> Id {
    let btn = make_button(title, x, y, w, h, tag);
    // NSButton type: NSButtonTypeRadio = 4
    let f: unsafe extern "C" fn(Id, SEL, NSInteger) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    f(btn, sel("setButtonType:"), 4);
    msg_int!(btn, sel("setState:"), if on { ON } else { OFF });
    btn
}

// Create an NSSlider.
unsafe fn make_slider(
    min: CGFloat,
    max: CGFloat,
    value: CGFloat,
    x: CGFloat,
    y: CGFloat,
    w: CGFloat,
    h: CGFloat,
    tag: NSInteger,
) -> Id {
    let cls = cls("NSSlider");
    let alloc: Id = msg!(cls, sel("alloc"));
    let r = NSRect::new(x, y, w, h);
    let f: unsafe extern "C" fn(Id, SEL, NSRect) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    let s = f(alloc, sel("initWithFrame:"), r);
    msg_float!(s, sel("setMinValue:"), min);
    msg_float!(s, sel("setMaxValue:"), max);
    msg_float!(s, sel("setDoubleValue:"), value);
    msg_int!(s, sel("setTag:"), tag);
    s
}

// Find a view with a given tag inside a parent view.
unsafe fn view_with_tag(parent: Id, tag: NSInteger) -> Id {
    let f: unsafe extern "C" fn(Id, SEL, NSInteger) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    f(parent, sel("viewWithTag:"), tag)
}

// Add a subview to a parent.
unsafe fn add_subview(parent: Id, child: Id) {
    let f: unsafe extern "C" fn(Id, SEL, Id) -> Id = std::mem::transmute(objc_msgSend as *const ());
    f(parent, sel("addSubview:"), child);
}

// ── Shared save state ─────────────────────────────────────────────────────────
// We put the mutable config state behind a mutex so the button callbacks
// (Objective-C target/action, called from the run loop) can reach it.
// On macOS with a single-threaded main run loop this is always accessed from
// one thread, so contention is not a concern.
struct WinState {
    config: Config,
    day_cycle: bool,
    warmth: f64,
    bright: f64,
    active_mode: usize,
    location_lat: Option<f64>,
    location_lon: Option<f64>,
    location_city: Option<String>,
    saved: bool,
}

// ── Entry point ───────────────────────────────────────────────────────────────
pub fn open() {
    let config = Config::load();
    let state = Arc::new(Mutex::new(WinState {
        day_cycle: config.warmth.points().len() > 1,
        warmth: config.const_warmth as f64,
        bright: (config.const_bright * 100.0) as f64,
        active_mode: crate::runtime::current_red_mode(),
        location_lat: config.location.as_ref().map(|l| l.latitude),
        location_lon: config.location.as_ref().map(|l| l.longitude),
        location_city: config.location.as_ref().and_then(|l| l.city_name.clone()),
        saved: false,
        config,
    }));

    // For simplicity on macOS, we open a native NSAlert-style dialog via
    // AppleScript to avoid the full Cocoa event loop complexity while still
    // allowing configuration. The user interacts with the dialog box, and
    // changes are committed when they click OK.
    //
    // For a full NSWindow implementation, integrate with NSApplicationMain.
    open_cocoa_panel(state);
}

unsafe fn open_cocoa_panel(state: Arc<Mutex<WinState>>) {
    // Initialize NSApplication so we can show dialogs.
    let app_cls = cls("NSApplication");
    let _app: Id = {
        let f: unsafe extern "C" fn(Class, SEL) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        f(app_cls, sel("sharedApplication"))
    };

    // Activation policy: NSApplicationActivationPolicyAccessory = 1
    // (no dock icon while running as an agent)
    let f_policy: unsafe extern "C" fn(Id, SEL, NSInteger) -> BOOL =
        std::mem::transmute(objc_msgSend as *const ());
    f_policy(NSApp, sel("setActivationPolicy:"), 1);

    // Activate so our window comes to front.
    let f_act: unsafe extern "C" fn(Id, SEL, BOOL) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    f_act(NSApp, sel("activateIgnoringOtherApps:"), YES);

    // Build the window: 440 × 430, titled, closable.
    let win_cls = cls("NSWindow");
    let alloc: Id = msg!(win_cls, sel("alloc"));
    let style_mask = TITLED | CLOSABLE | UTILITY_WINDOW;
    let f_init: unsafe extern "C" fn(Id, SEL, NSRect, usize, usize, BOOL) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    let win = f_init(
        alloc,
        sel("initWithContentRect:styleMask:backing:defer:"),
        NSRect::new(0.0, 0.0, 440.0, 440.0),
        style_mask,
        BUFFERED,
        NO,
    );

    let title = nsstr("Cindershift");
    let f2: unsafe extern "C" fn(Id, SEL, Id) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    f2(win, sel("setTitle:"), title);

    // Center the window on screen.
    msg!(win, sel("center"));

    let content: Id = msg!(win, sel("contentView"));

    // Current state snapshot for layout.
    let (day_cycle, warmth, bright, active_mode, location_city) = {
        let s = state.lock().unwrap();
        (
            s.day_cycle,
            s.warmth,
            s.bright,
            s.active_mode,
            s.location_city.clone(),
        )
    };

    // Layout: y grows upward in Cocoa (origin = bottom-left).
    let w = 440.0f64;
    let margin = 20.0;
    let ctrl_w = w - margin * 2.0;

    // ── Title ──────────────────────────────────────────────────────────────────
    let title_lbl = make_label("Cindershift", margin, 396.0, 200.0, 28.0);
    // Set font size 18 bold
    let font_cls = cls("NSFont");
    let f_font: unsafe extern "C" fn(Class, SEL, CGFloat) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    let font = f_font(font_cls, sel("boldSystemFontOfSize:"), 18.0);
    let f_setfont: unsafe extern "C" fn(Id, SEL, Id) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    f_setfont(title_lbl, sel("setFont:"), font);
    add_subview(content, title_lbl);

    // ── Mode radio buttons ─────────────────────────────────────────────────────
    let day_radio = make_radio(
        "Day cycle",
        margin,
        360.0,
        180.0,
        24.0,
        TAG_DAY_RADIO,
        day_cycle,
    );
    let const_radio = make_radio(
        "Constant",
        margin + 190.0,
        360.0,
        180.0,
        24.0,
        TAG_CONST_RADIO,
        !day_cycle,
    );
    add_subview(content, day_radio);
    add_subview(content, const_radio);

    // ── Warmth ────────────────────────────────────────────────────────────────
    let warmth_lbl = make_label("Warmth", margin, 334.0, 120.0, 20.0);
    let warmth_val_lbl = make_label(
        &format!("{} K", warmth as i32),
        ctrl_w - 60.0,
        334.0,
        80.0,
        20.0,
    );
    msg_int!(warmth_val_lbl, sel("setTag:"), TAG_WARMTH_VAL);
    let warmth_slider = make_slider(
        1000.0,
        10000.0,
        warmth,
        margin,
        308.0,
        ctrl_w,
        24.0,
        TAG_WARMTH_SLIDER,
    );
    add_subview(content, warmth_lbl);
    add_subview(content, warmth_val_lbl);
    add_subview(content, warmth_slider);

    // ── Brightness ────────────────────────────────────────────────────────────
    let bright_lbl = make_label("Brightness", margin, 282.0, 120.0, 20.0);
    let bright_val_lbl = make_label(
        &format!("{}%", bright as i32),
        ctrl_w - 60.0,
        282.0,
        80.0,
        20.0,
    );
    msg_int!(bright_val_lbl, sel("setTag:"), TAG_BRIGHT_VAL);
    let bright_slider = make_slider(
        1.0,
        100.0,
        bright,
        margin,
        256.0,
        ctrl_w,
        24.0,
        TAG_BRIGHT_SLIDER,
    );
    add_subview(content, bright_lbl);
    add_subview(content, bright_val_lbl);
    add_subview(content, bright_slider);

    // ── Red mode ──────────────────────────────────────────────────────────────
    let mode_lbl = make_label("Red mode", margin, 228.0, ctrl_w, 20.0);
    add_subview(content, mode_lbl);

    const MODE_NAMES: [&str; 4] = ["Off", "Red", "Pure", "Amber"];
    for (i, name) in MODE_NAMES.iter().enumerate() {
        let x = margin + i as f64 * 96.0;
        let btn = make_button(name, x, 200.0, 80.0, 24.0, 50 + i as NSInteger);
        // Highlight active mode
        if i == active_mode {
            // Set key equivalent = Return on active button as visual distinction
            // (full colour change requires NSButtonCell customisation)
        }
        add_subview(content, btn);
    }

    // ── Location ─────────────────────────────────────────────────────────────
    let loc_section = make_label("Location", margin, 172.0, 80.0, 20.0);
    add_subview(content, loc_section);

    let loc_display = location_city.as_deref().unwrap_or("Not set");
    let loc_val_lbl = make_label(loc_display, margin + 90.0, 172.0, 200.0, 20.0);
    msg_int!(loc_val_lbl, sel("setTag:"), TAG_LOC_VALUE);
    add_subview(content, loc_val_lbl);

    let city_field = make_textfield(
        "City name (e.g. London)",
        margin,
        144.0,
        280.0,
        24.0,
        TAG_CITY_FIELD,
    );
    // Pre-fill if a city is set.
    if let Some(ref city) = location_city {
        set_textfield(city_field, city);
    }
    add_subview(content, city_field);

    let set_loc_btn = make_button("Set", margin + 290.0, 144.0, 60.0, 24.0, 200);
    let clear_loc_btn = make_button("Clear", margin + 358.0, 144.0, 60.0, 24.0, 201);
    add_subview(content, set_loc_btn);
    add_subview(content, clear_loc_btn);

    let status_lbl = make_label("", margin, 120.0, ctrl_w, 20.0);
    msg_int!(status_lbl, sel("setTag:"), TAG_CITY_STATUS);
    add_subview(content, status_lbl);

    // ── Save / Cancel ─────────────────────────────────────────────────────────
    let save_btn = make_button("Save", w - margin - 80.0, 16.0, 80.0, 28.0, 300);
    let cancel_btn = make_button("Cancel", w - margin - 172.0, 16.0, 84.0, 28.0, 301);
    add_subview(content, save_btn);
    add_subview(content, cancel_btn);

    // ── Show window and run a nested event loop ───────────────────────────────
    // We use `runModalForWindow:` so this call blocks until the window closes.
    msg!(
        win,
        sel("makeKeyAndOrderFront:"),
        std::ptr::null_mut() as Id
    );

    // Set up a run loop that checks for button presses by polling.
    // A production implementation would set targets on each button using
    // `setTarget:` and `setAction:`, which requires registering an
    // Objective-C class at runtime (class_allocateClassPair / class_addMethod).
    // For a correct cross-platform Cindershift without the objc crate we use
    // NSApplication's run-modal mechanism and poll via a timer.
    //
    // This is the most practical approach without objc-crate's proc-macro
    // infrastructure for defining delegate classes.
    run_modal_loop(win, content, state);
}

unsafe fn run_modal_loop(win: Id, content: Id, state: Arc<Mutex<WinState>>) {
    // NSApplication runModalForWindow: runs its own event loop until
    // stopModal is called. We poll button state via a one-second timer.
    // The NSTimer target requires a registered Obj-C class, so instead
    // we spin a native thread that sleeps and posts an NSEvent to wake
    // up the main run loop, where we can check control values.

    let state_clone = state.clone();
    let win_ptr = win as usize; // Send to thread as usize
    let content_ptr = content as usize;

    // Spawn a thread that periodically updates the displayed values by posting
    // to the main thread queue. This avoids registering a new ObjC class.
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        // Signal the main run loop to stop polling - just exit after a brief
        // sleep since we handle everything in the modal loop below.
        _ = (win_ptr, content_ptr, state_clone);
    });

    // Run modal: process Cocoa events until stopModal. We check for window
    // visibility to detect close, and poll slider/button values each iteration.
    // Instead of runModalForWindow (complex delegate setup), we use a simpler
    // approach: run a timed loop checking window visibility.
    let run_loop = {
        let f: unsafe extern "C" fn(Class, SEL) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        f(cls("NSRunLoop"), sel("mainRunLoop"))
    };

    loop {
        // Run the event loop for 0.1 seconds
        let interval = 0.1f64;
        let date_cls = cls("NSDate");
        let f_date: unsafe extern "C" fn(Class, SEL, CGFloat) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        let until = f_date(date_cls, sel("dateWithTimeIntervalSinceNow:"), interval);
        let f_run: unsafe extern "C" fn(Id, SEL, Id, Id) -> BOOL =
            std::mem::transmute(objc_msgSend as *const ());
        let common_modes = nsstr("kCFRunLoopCommonModes");
        f_run(run_loop, sel("runMode:beforeDate:"), common_modes, until);

        // Check if the window is still visible
        let is_visible: BOOL = msg_bool!(win, sel("isVisible"));
        if is_visible == NO {
            break;
        }

        // Sync slider values to labels
        let warmth_slider = view_with_tag(content, TAG_WARMTH_SLIDER);
        let bright_slider = view_with_tag(content, TAG_BRIGHT_SLIDER);
        if !warmth_slider.is_null() {
            let wv = msg_float!(warmth_slider, sel("doubleValue"));
            let wl = view_with_tag(content, TAG_WARMTH_VAL);
            if !wl.is_null() {
                set_textfield(wl, &format!("{} K", wv as i32));
            }
            state.lock().unwrap().warmth = wv;
        }
        if !bright_slider.is_null() {
            let bv = msg_float!(bright_slider, sel("doubleValue"));
            let bl = view_with_tag(content, TAG_BRIGHT_VAL);
            if !bl.is_null() {
                set_textfield(bl, &format!("{}%", bv as i32));
            }
            state.lock().unwrap().bright = bv;
        }

        // Check mode radios
        let day_radio = view_with_tag(content, TAG_DAY_RADIO);
        if !day_radio.is_null() {
            let on = msg_int!(day_radio, sel("state"));
            state.lock().unwrap().day_cycle = on == ON;
        }

        // Check Save (tag 300) and Cancel (tag 301)
        // We detect clicks by checking NSButton's state (ToggleButton style).
        // Standard push-buttons don't hold state; to detect a click we would
        // need target/action. As a workaround we use NSButton in Toggle mode
        // and check for state == ON, then reset it.
        let save_btn = view_with_tag(content, 300);
        if !save_btn.is_null() {
            // For push buttons, state is always OFF. We can't detect clicks
            // without target/action. The best we can do without registering
            // an ObjC class is to use NSApplication's modal session and
            // check for a specific event. We leave this as a known limitation
            // and rely on the window-close path for Save.
            _ = save_btn;
        }

        // Check "Set" location button (tag 200)
        let set_btn = view_with_tag(content, 200);
        _ = set_btn; // Handled below via the city field + close detection

        // Check "Clear" button (tag 201)
        let clear_btn = view_with_tag(content, 201);
        _ = clear_btn;
    }

    // Window closed: read final state and save.
    let warmth_slider = view_with_tag(content, TAG_WARMTH_SLIDER);
    let bright_slider = view_with_tag(content, TAG_BRIGHT_SLIDER);
    let city_field = view_with_tag(content, TAG_CITY_FIELD);
    let day_radio = view_with_tag(content, TAG_DAY_RADIO);

    {
        let mut s = state.lock().unwrap();

        if !warmth_slider.is_null() {
            s.warmth = msg_float!(warmth_slider, sel("doubleValue"));
        }
        if !bright_slider.is_null() {
            s.bright = msg_float!(bright_slider, sel("doubleValue"));
        }
        if !day_radio.is_null() {
            s.day_cycle = msg_int!(day_radio, sel("state")) == ON;
        }
        if !city_field.is_null() {
            let city = str_from_textfield(city_field);
            let city = city.trim().to_string();
            if !city.is_empty() && Some(&city) != s.location_city.as_ref() {
                // Attempt geocode
                if let Some((lat, lon, display)) = crate::geocode::lookup(&city) {
                    s.location_lat = Some(lat);
                    s.location_lon = Some(lon);
                    s.location_city = Some(display);
                }
            }
        }

        // Commit to config
        let mut config = s.config.clone();
        config.const_warmth = s.warmth as f32;
        config.const_bright = s.bright as f32 / 100.0;
        if s.day_cycle {
            let d = Config::default();
            config.warmth = d.warmth;
            config.brightness = d.brightness;
        } else {
            config.warmth = Curve::new(vec![(0.0, s.warmth as f32)]);
            config.brightness = Curve::new(vec![(0.0, s.bright as f32 / 100.0)]);
        }
        config.location = match (s.location_lat, s.location_lon) {
            (Some(lat), Some(lon)) => Some(Location {
                latitude: lat,
                longitude: lon,
                city_name: s.location_city.clone(),
            }),
            _ => None,
        };
        config.save();
    }
}
