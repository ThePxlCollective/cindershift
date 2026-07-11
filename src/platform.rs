//! Platform adapter traits — the interface every OS backend must implement.
//!
//! Each adapter trait defines what Cindershift needs from the operating system.
//! Windows has full implementations; macOS has real code that is not smoke-tested
//! on this machine; Linux fills in the stubs in the next milestone.

use crate::config::Config;
use crate::hotkeys::{Action, Bindings};

// The display adapter lives in `crate::display::Display`; see that module for
// how to implement it on a new platform.

/// Controls the system-tray or menu-bar icon for the lifetime of the running app.
///
/// A marker trait kept for cross-platform adapter symmetry; each platform's tray
/// type implements it. The Windows runtime holds the tray directly for its RAII
/// lifetime rather than dispatching through the trait.
#[allow(dead_code)]
pub trait TrayAdapter {}

/// Registers and unregisters global hotkeys for key-triggered actions.
pub trait HotkeyAdapter {
    /// Register every key-bound action from `bindings`. Mouse-bound actions are
    /// handled by a separate hook and do not go through this method.
    fn register(&mut self, bindings: &Bindings);
    /// Unregister everything previously registered by `register`.
    fn unregister(&mut self);
    /// Look up which action a hotkey id belongs to, if any.
    fn action_for_id(&self, id: i32) -> Option<Action>;
}

/// Manages launch-at-login registration for the current platform.
pub trait AutostartAdapter {
    fn enable_path(&self, path: &str) -> bool;
    fn enable(&self) -> bool;
    fn disable(&self) -> bool;
    fn is_enabled(&self) -> bool;
}

/// Shows an animated transition overlay when the schedule makes a large warmth
/// shift (e.g. sunrise or sunset).
///
/// Overlay animations were removed; this trait and its per-platform impls are
/// retained as inert scaffolding for cross-platform symmetry. The runtime calls
/// `overlay::maybe_show_transition` (a no-op) directly.
#[allow(dead_code)]
pub trait OverlayAdapter {
    fn maybe_show(&self, config: &Config, warmth_delta: f32);
}

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
pub use windows_impl::{WindowsHotkeys, WindowsTray};

#[cfg(target_os = "linux")]
pub use linux_impl::{LinuxHotkeys, LinuxTray};

#[cfg(target_os = "macos")]
pub use macos_impl::{MacHotkeys, MacTray};

#[cfg(target_os = "windows")]
mod windows_impl {
    use super::{Action, AutostartAdapter, Bindings, HotkeyAdapter, OverlayAdapter, TrayAdapter};
    use crate::config::Config;
    use crate::hotkeys::Trigger;
    use std::ffi::c_void;

    type Handle = *mut c_void;

    // -- Autostart --------------------------------------------------------

    pub struct WindowsAutostart;

    impl AutostartAdapter for WindowsAutostart {
        fn enable_path(&self, path: &str) -> bool {
            crate::autostart::enable_path(path)
        }
        fn enable(&self) -> bool {
            crate::autostart::enable()
        }
        fn disable(&self) -> bool {
            crate::autostart::disable()
        }
        fn is_enabled(&self) -> bool {
            crate::autostart::is_enabled()
        }
    }

    // -- Overlay ----------------------------------------------------------

    #[allow(dead_code)] // inert overlay scaffolding; see OverlayAdapter
    pub struct WindowsOverlay;

    impl OverlayAdapter for WindowsOverlay {
        fn maybe_show(&self, config: &Config, warmth_delta: f32) {
            crate::overlay::maybe_show_transition(config, warmth_delta);
        }
    }

    // -- Tray -------------------------------------------------------------

    // The inner Tray is held only for its RAII lifetime: dropping WindowsTray
    // removes the notification-area icon. The field is never read directly.
    pub struct WindowsTray(#[allow(dead_code)] crate::tray::Tray);

    impl TrayAdapter for WindowsTray {}

    impl WindowsTray {
        pub fn install() -> Self {
            WindowsTray(crate::tray::Tray::install())
        }
    }

    // -- Hotkeys ----------------------------------------------------------

    const BIND_ID_BASE: i32 = 100;

    #[link(name = "user32")]
    #[allow(clashing_extern_declarations)]
    extern "system" {
        fn RegisterHotKey(window: Handle, id: i32, modifiers: u32, key: u32) -> i32;
        fn UnregisterHotKey(window: Handle, id: i32) -> i32;
    }

    pub struct WindowsHotkeys {
        registered: Vec<(i32, Action)>,
        /// Key-bound actions whose `RegisterHotKey` did not succeed — either a
        /// duplicate of another Cindershift binding, or a combo the OS refused
        /// (already owned by another app). Surfaced by the runtime and Settings.
        failed: Vec<Action>,
    }

    impl WindowsHotkeys {
        pub fn new() -> Self {
            WindowsHotkeys {
                registered: Vec::new(),
                failed: Vec::new(),
            }
        }

        /// The key-bound actions that could not be registered on the last
        /// `register` call.
        pub fn failures(&self) -> &[Action] {
            &self.failed
        }
    }

    impl HotkeyAdapter for WindowsHotkeys {
        fn register(&mut self, bindings: &Bindings) {
            self.failed.clear();
            // Track combos we have already claimed so a duplicate binding inside
            // Cindershift is caught here rather than silently losing the second
            // one to the OS (RegisterHotKey refuses the same combo twice).
            let mut claimed: Vec<(u32, u32)> = Vec::new();
            for (offset, (action, trigger)) in bindings.entries().iter().enumerate() {
                let Trigger::Key(combo) = trigger else {
                    continue; // mouse bindings are handled by the low-level hook
                };
                let key = (combo.register_modifiers(), combo.vk);
                if claimed.contains(&key) {
                    self.failed.push(*action); // duplicate of an earlier binding
                    continue;
                }
                let id = BIND_ID_BASE + offset as i32;
                // SAFETY: registering a global hotkey against the calling thread.
                let ok = unsafe { RegisterHotKey(std::ptr::null_mut(), id, key.0, combo.vk) };
                if ok != 0 {
                    claimed.push(key);
                    self.registered.push((id, *action));
                } else {
                    self.failed.push(*action);
                }
            }
        }

        fn unregister(&mut self) {
            for (id, _) in self.registered.drain(..) {
                // SAFETY: releasing a hotkey we previously registered.
                unsafe { UnregisterHotKey(std::ptr::null_mut(), id) };
            }
        }

        fn action_for_id(&self, id: i32) -> Option<Action> {
            self.registered
                .iter()
                .find(|(i, _)| *i == id)
                .map(|(_, a)| *a)
        }
    }
}

// ---------------------------------------------------------------------------
// macOS — implemented, not smoke-tested
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod macos_impl {
    use super::{Action, AutostartAdapter, Bindings, HotkeyAdapter, OverlayAdapter, TrayAdapter};
    use crate::config::Config;
    use std::path::PathBuf;

    // -- Autostart --------------------------------------------------------
    // Writes a LaunchAgent plist to ~/Library/LaunchAgents/ so macOS launches
    // Cindershift when the user logs in.

    pub struct MacAutostart;

    impl AutostartAdapter for MacAutostart {
        fn enable_path(&self, path: &str) -> bool {
            write_launch_agent(path)
        }

        fn enable(&self) -> bool {
            match std::env::current_exe() {
                Ok(p) => write_launch_agent(&p.to_string_lossy()),
                Err(_) => false,
            }
        }

        fn disable(&self) -> bool {
            let p = agent_path();
            if p.exists() {
                std::fs::remove_file(p).is_ok()
            } else {
                false
            }
        }

        fn is_enabled(&self) -> bool {
            agent_path().exists()
        }
    }

    fn agent_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_default();
        PathBuf::from(home).join("Library/LaunchAgents/com.cindershift.app.plist")
    }

    fn write_launch_agent(exe_path: &str) -> bool {
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>com.cindershift.app</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe_path}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <false/>
</dict>
</plist>
"#
        );
        let path = agent_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(path, plist).is_ok()
    }

    // -- Overlay ----------------------------------------------------------
    // A proper animated overlay requires NSWindow, which needs the Objective-C
    // runtime. Skipped for now; the schedule still runs without it.

    pub struct MacOverlay;

    impl OverlayAdapter for MacOverlay {
        fn maybe_show(&self, _config: &Config, _warmth_delta: f32) {
            // TODO: implement via NSWindow + Core Animation when the Obj-C
            // runtime bridge lands.
        }
    }

    // -- Tray -------------------------------------------------------------
    // NSStatusItem via the Objective-C runtime. The macOS runtime uses SIGINT and
    // a tight sleep loop; it does not spin an NSApplication event loop, which
    // NSStatusItem requires for menu interactions. We create the item and set its
    // title/tooltip, but clicking the menu bar icon won't dispatch events until
    // the runtime is migrated to an NSRunLoop or CFRunLoop that processes NSEvents.
    // The icon itself does appear in the menu bar.

    use std::ffi::c_void;

    type Id = *mut c_void;
    type Sel = *const c_void;
    type Class = *const c_void;

    extern "C" {
        fn objc_getClass(name: *const u8) -> Class;
        fn sel_registerName(name: *const u8) -> Sel;
        fn objc_msgSend(recv: Id, sel: Sel, ...) -> Id;
    }

    pub struct MacTray {
        _item: Id,
    }

    unsafe impl Send for MacTray {}

    impl TrayAdapter for MacTray {}

    impl MacTray {
        pub fn install() -> Self {
            unsafe {
                // NSStatusBar *bar = [NSStatusBar systemStatusBar];
                let nsstatusbar = objc_getClass(b"NSStatusBar\0".as_ptr());
                let bar: Id = objc_msgSend(
                    nsstatusbar as Id,
                    sel_registerName(b"systemStatusBar\0".as_ptr()),
                );
                // NSStatusItem *item = [bar statusItemWithLength: NSVariableStatusItemLength];
                // NSVariableStatusItemLength = -1.0
                let item: Id = {
                    // Use a raw f64 arg for the length.
                    type MsgSendF64 = unsafe extern "C" fn(Id, Sel, f64) -> Id;
                    let f: MsgSendF64 = std::mem::transmute(objc_msgSend as usize);
                    f(
                        bar,
                        sel_registerName(b"statusItemWithLength:\0".as_ptr()),
                        -1.0,
                    )
                };
                // [item setTitle: @"🌅"];  — use a plain ASCII title to avoid NSString alloc
                let nsstring = objc_getClass(b"NSString\0".as_ptr());
                let title_str: Id = objc_msgSend(
                    nsstring as Id,
                    sel_registerName(b"stringWithUTF8String:\0".as_ptr()),
                    b"[C]\0".as_ptr(),
                );
                objc_msgSend(item, sel_registerName(b"setTitle:\0".as_ptr()), title_str);
                // Set tooltip.
                let tooltip: Id = objc_msgSend(
                    nsstring as Id,
                    sel_registerName(b"stringWithUTF8String:\0".as_ptr()),
                    b"Cindershift\0".as_ptr(),
                );
                objc_msgSend(item, sel_registerName(b"setToolTip:\0".as_ptr()), tooltip);

                MacTray { _item: item }
            }
        }
    }

    // -- Hotkeys ----------------------------------------------------------
    // Carbon RegisterEventHotKey registers a process-wide global hotkey without
    // requiring Accessibility permission (unlike CGEventTap). It dispatches
    // kEventHotKeyPressed events through the Carbon event loop, which is available
    // even without an NSApplication. We pump the Carbon event loop from a
    // background thread so the SIGINT-based runtime loop is not blocked.

    type EventHotKeyRef = *mut c_void;
    type EventHandlerRef = *mut c_void;
    type OSStatus = i32;

    #[repr(C)]
    struct EventHotKeyID {
        signature: u32,
        id: u32,
    }

    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn RegisterEventHotKey(
            vk_code: u32,
            modifiers: u32,
            hot_key_id: EventHotKeyID,
            target: *mut c_void,
            options: u32,
            out_ref: *mut EventHotKeyRef,
        ) -> OSStatus;
        fn UnregisterEventHotKey(hot_key_ref: EventHotKeyRef) -> OSStatus;
        fn GetApplicationEventTarget() -> *mut c_void;
        fn ReceiveNextEvent(
            n: u32,
            list: *const c_void,
            timeout: f64,
            pull: u8,
            event: *mut *mut c_void,
        ) -> OSStatus;
        fn ReleaseEvent(event: *mut c_void);
        fn InstallApplicationEventHandler(
            handler: *const c_void,
            n: u32,
            list: *const c_void,
            user_data: *mut c_void,
            out: *mut EventHandlerRef,
        ) -> OSStatus;
        fn GetEventKind(event: *mut c_void) -> u32;
        fn GetEventParameter(
            event: *mut c_void,
            name: u32,
            desired_type: u32,
            actual_type: *mut u32,
            buf_size: usize,
            actual_size: *mut usize,
            data: *mut c_void,
        ) -> OSStatus;
    }

    // Carbon modifier masks.
    const CMD_KEY: u32 = 1 << 8;
    const SHIFT_KEY: u32 = 1 << 9;
    const OPT_KEY: u32 = 1 << 11; // Option = Alt
    const CTRL_KEY: u32 = 1 << 12;

    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    pub struct MacHotkeys {
        refs: Vec<(EventHotKeyRef, Action)>,
        pub queue: Arc<Mutex<VecDeque<Action>>>,
    }

    unsafe impl Send for MacHotkeys {}

    impl MacHotkeys {
        pub fn new() -> Self {
            MacHotkeys {
                refs: Vec::new(),
                queue: Arc::new(Mutex::new(VecDeque::new())),
            }
        }

        pub fn drain(&self) -> Vec<Action> {
            if let Ok(mut q) = self.queue.lock() {
                q.drain(..).collect()
            } else {
                vec![]
            }
        }
    }

    impl HotkeyAdapter for MacHotkeys {
        fn register(&mut self, bindings: &Bindings) {
            self.unregister();

            for (offset, (action, trigger)) in bindings.entries().iter().enumerate() {
                let crate::hotkeys::Trigger::Key(combo) = trigger else {
                    continue;
                };
                let mac_vk = vk_to_mac_keycode(combo.vk);
                if mac_vk > 127 {
                    continue;
                }
                let mut mods = 0u32;
                if combo.ctrl {
                    mods |= CTRL_KEY;
                }
                if combo.alt {
                    mods |= OPT_KEY;
                }
                if combo.shift {
                    mods |= SHIFT_KEY;
                }

                let hot_id = EventHotKeyID {
                    signature: u32::from_be_bytes(*b"Cndr"),
                    id: offset as u32,
                };
                let mut hot_ref: EventHotKeyRef = std::ptr::null_mut();
                let ok = unsafe {
                    RegisterEventHotKey(
                        mac_vk as u32,
                        mods,
                        hot_id,
                        GetApplicationEventTarget(),
                        0,
                        &mut hot_ref,
                    )
                };
                if ok == 0 && !hot_ref.is_null() {
                    self.refs.push((hot_ref, *action));
                }
            }

            // Pump the Carbon event loop on a background thread. kEventHotKeyPressed
            // is kEventClassKeyboard(2) / kind 5.
            let queue = self.queue.clone();
            let action_ids: Vec<(u32, Action)> = bindings
                .entries()
                .iter()
                .enumerate()
                .map(|(i, (a, _))| (i as u32, *a))
                .collect();
            std::thread::spawn(move || {
                loop {
                    let mut ev: *mut c_void = std::ptr::null_mut();
                    // Wait up to 1 second for a hotkey event.
                    let status = unsafe { ReceiveNextEvent(0, std::ptr::null(), 1.0, 1, &mut ev) };
                    if status == 0 && !ev.is_null() {
                        let kind = unsafe { GetEventKind(ev) };
                        if kind == 5 {
                            // kEventHotKeyPressed
                            let mut hot_id = EventHotKeyID {
                                signature: 0,
                                id: 0,
                            };
                            unsafe {
                                GetEventParameter(
                                    ev,
                                    // kEventParamDirectObject = 'dobj' = 0x646F626A
                                    0x646F626A,
                                    // typeEventHotKeyID = 'hkid' = 0x686B6964
                                    0x686B6964,
                                    std::ptr::null_mut(),
                                    std::mem::size_of::<EventHotKeyID>(),
                                    std::ptr::null_mut(),
                                    &mut hot_id as *mut _ as *mut c_void,
                                )
                            };
                            if let Some((_, action)) =
                                action_ids.iter().find(|(id, _)| *id == hot_id.id)
                            {
                                if let Ok(mut q) = queue.lock() {
                                    q.push_back(*action);
                                }
                            }
                        }
                        unsafe { ReleaseEvent(ev) };
                    }
                }
            });
        }

        fn unregister(&mut self) {
            for (r, _) in self.refs.drain(..) {
                unsafe { UnregisterEventHotKey(r) };
            }
        }

        fn action_for_id(&self, _id: i32) -> Option<Action> {
            None
        }
    }

    /// Map a Windows Virtual Key code to a macOS Carbon/CGEvent key code.
    /// Reference: HIToolbox/Events.h
    fn vk_to_mac_keycode(vk: u32) -> u8 {
        match vk {
            0x41 => 0x00, // A
            0x53 => 0x01, // S
            0x44 => 0x02, // D
            0x46 => 0x03, // F
            0x48 => 0x04, // H
            0x47 => 0x05, // G
            0x5A => 0x06, // Z
            0x58 => 0x07, // X
            0x43 => 0x08, // C
            0x56 => 0x09, // V
            0x42 => 0x0B, // B
            0x51 => 0x0C, // Q
            0x57 => 0x0D, // W
            0x45 => 0x0E, // E
            0x52 => 0x0F, // R
            0x59 => 0x10, // Y
            0x54 => 0x11, // T
            0x31 => 0x12, // 1
            0x32 => 0x13, // 2
            0x33 => 0x14, // 3
            0x34 => 0x15, // 4
            0x36 => 0x16, // 6
            0x35 => 0x17, // 5
            0xBB => 0x18, // OEM_PLUS / =
            0x39 => 0x19, // 9
            0x37 => 0x1A, // 7
            0xBD => 0x1B, // OEM_MINUS / -
            0x38 => 0x1C, // 8
            0x30 => 0x1D, // 0
            0x4F => 0x1F, // O
            0x55 => 0x20, // U
            0x49 => 0x22, // I
            0x50 => 0x23, // P
            0x4C => 0x25, // L
            0x4A => 0x26, // J
            0x4B => 0x28, // K
            0x4E => 0x2D, // N
            0x4D => 0x2E, // M
            0x26 => 0x7E, // VK_UP
            0x28 => 0x7D, // VK_DOWN
            0x25 => 0x7B, // VK_LEFT
            0x27 => 0x7C, // VK_RIGHT
            _ => 0xFF,    // unmapped
        }
    }
}

// ---------------------------------------------------------------------------
// Linux — implemented, not smoke-tested
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
mod linux_impl {
    use super::{Action, AutostartAdapter, Bindings, HotkeyAdapter, OverlayAdapter, TrayAdapter};
    use crate::config::Config;
    use std::path::PathBuf;

    // -- Autostart --------------------------------------------------------
    // Writes an XDG autostart .desktop file to ~/.config/autostart/ so X11
    // session managers launch Cindershift at login.

    pub struct LinuxAutostart;

    impl AutostartAdapter for LinuxAutostart {
        fn enable_path(&self, path: &str) -> bool {
            write_desktop_entry(path)
        }

        fn enable(&self) -> bool {
            match std::env::current_exe() {
                Ok(p) => write_desktop_entry(&p.to_string_lossy()),
                Err(_) => false,
            }
        }

        fn disable(&self) -> bool {
            let p = desktop_path();
            if p.exists() {
                std::fs::remove_file(p).is_ok()
            } else {
                false
            }
        }

        fn is_enabled(&self) -> bool {
            desktop_path().exists()
        }
    }

    fn desktop_path() -> PathBuf {
        let config = std::env::var("XDG_CONFIG_HOME")
            .unwrap_or_else(|_| format!("{}/.config", std::env::var("HOME").unwrap_or_default()));
        PathBuf::from(config).join("autostart/cindershift.desktop")
    }

    fn write_desktop_entry(exe_path: &str) -> bool {
        let entry = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Cindershift\n\
             Exec={exe_path}\n\
             Hidden=false\n\
             NoDisplay=false\n\
             X-GNOME-Autostart-enabled=true\n"
        );
        let path = desktop_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(path, entry).is_ok()
    }

    // -- Overlay ----------------------------------------------------------
    // Requires a composited window with ARGB visual; skipped until the X11
    // bridge is in place.

    pub struct LinuxOverlay;

    impl OverlayAdapter for LinuxOverlay {
        fn maybe_show(&self, _config: &Config, _warmth_delta: f32) {
            // TODO: implement via a composited ARGB X11 window.
        }
    }

    // -- Tray -------------------------------------------------------------
    // GtkStatusIcon is deprecated in GTK 3 and removed from gtk-rs 0.18, but the
    // underlying C symbol still ships with libgtk-3. We call it via raw FFI so we
    // don't need a crate binding. On desktops that have removed the legacy
    // notification area (some GNOME shells) the icon simply won't appear, which is
    // acceptable until a D-Bus StatusNotifierItem implementation lands.

    use std::ffi::c_void;

    type GtkStatusIcon = *mut c_void;
    type GtkMenu = *mut c_void;
    type GCallback = *const c_void;

    #[link(name = "gtk-3")]
    extern "C" {
        fn gtk_status_icon_new() -> GtkStatusIcon;
        fn gtk_status_icon_set_tooltip_text(icon: GtkStatusIcon, text: *const u8);
        fn gtk_status_icon_set_visible(icon: GtkStatusIcon, visible: i32);
        fn g_signal_connect_data(
            instance: *mut c_void,
            signal: *const u8,
            handler: GCallback,
            data: *mut c_void,
            destroy: *const c_void,
            flags: u32,
        ) -> u64;
        fn gtk_menu_new() -> GtkMenu;
        fn gtk_menu_item_new_with_label(label: *const u8) -> *mut c_void;
        fn gtk_menu_shell_append(shell: *mut c_void, child: *mut c_void);
        fn gtk_widget_show_all(widget: *mut c_void);
        fn gtk_menu_popup_at_pointer(menu: GtkMenu, event: *const c_void);
        fn g_object_ref_sink(obj: *mut c_void) -> *mut c_void;
    }

    pub struct LinuxTray {
        icon: GtkStatusIcon,
    }

    // GtkStatusIcon is reference-counted so Send is safe here.
    unsafe impl Send for LinuxTray {}

    impl TrayAdapter for LinuxTray {}

    impl LinuxTray {
        pub fn install() -> Self {
            unsafe {
                let icon = gtk_status_icon_new();
                let tip = b"Cindershift\0".as_ptr();
                gtk_status_icon_set_tooltip_text(icon, tip);
                gtk_status_icon_set_visible(icon, 1);

                // "popup-menu" fires on right-click; "activate" on left-click.
                g_signal_connect_data(
                    icon as *mut c_void,
                    b"activate\0".as_ptr(),
                    on_tray_activate as GCallback,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    0,
                );
                g_signal_connect_data(
                    icon as *mut c_void,
                    b"popup-menu\0".as_ptr(),
                    on_tray_popup as GCallback,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    0,
                );

                LinuxTray { icon }
            }
        }
    }

    extern "C" fn on_tray_activate(_icon: GtkStatusIcon, _data: *mut c_void) {
        // TODO: open a settings window on Linux.
    }

    extern "C" fn on_tray_popup(
        _icon: GtkStatusIcon,
        _button: u32,
        _time: u32,
        _data: *mut c_void,
    ) {
        // TODO: show a right-click menu with Settings and Quit.
    }

    // -- Hotkeys ----------------------------------------------------------
    // XGrabKey grabs a key globally on the root window. A background thread
    // reads KeyPress events and posts them to a shared queue; the GTK main loop
    // drains the queue via a timeout callback.

    type XDisplay = *mut c_void;
    type XWindow = usize;

    // XEvent is a C union; 192 bytes on 64-bit Linux.
    #[repr(C)]
    struct XEvent {
        pad: [i64; 24],
    }

    impl XEvent {
        fn type_(&self) -> i32 {
            unsafe { *(self.pad.as_ptr() as *const i32) }
        }
        // state (modifier mask) lives at byte offset 28 in XKeyEvent.
        fn key_state(&self) -> u32 {
            unsafe {
                *((self.pad.as_ptr() as *const u8).add(28 + 4 * std::mem::size_of::<usize>())
                    as *const u32)
            }
        }
        // keycode lives immediately after state.
        fn key_keycode(&self) -> u32 {
            unsafe {
                *((self.pad.as_ptr() as *const u8).add(32 + 4 * std::mem::size_of::<usize>())
                    as *const u32)
            }
        }
    }

    const X_KEY_PRESS: i32 = 2;
    const CONTROL_MASK: u32 = 1 << 2;
    const SHIFT_MASK: u32 = 1 << 0;
    const MOD1_MASK: u32 = 1 << 3; // Alt

    #[link(name = "X11")]
    extern "C" {
        fn XOpenDisplay(name: *const u8) -> XDisplay;
        fn XCloseDisplay(dpy: XDisplay) -> i32;
        fn XDefaultRootWindow(dpy: XDisplay) -> XWindow;
        fn XKeysymToKeycode(dpy: XDisplay, keysym: u64) -> u8;
        fn XGrabKey(
            dpy: XDisplay,
            keycode: i32,
            modifiers: u32,
            grab_window: XWindow,
            owner_events: i32,
            pointer_mode: i32,
            keyboard_mode: i32,
        ) -> i32;
        fn XUngrabKey(dpy: XDisplay, keycode: i32, modifiers: u32, grab_window: XWindow) -> i32;
        fn XSelectInput(dpy: XDisplay, window: XWindow, event_mask: i64) -> i32;
        fn XNextEvent(dpy: XDisplay, event: *mut XEvent) -> i32;
        fn XFlush(dpy: XDisplay) -> i32;
    }

    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    pub struct LinuxHotkeys {
        // The display used for grabbing (separate from display/linux.rs).
        dpy: XDisplay,
        root: XWindow,
        // keycode + x11 modifier mask → action
        grabs: Vec<(u8, u32, Action)>,
        // Actions dispatched by the background event thread.
        pub queue: Arc<Mutex<VecDeque<Action>>>,
    }

    // XDisplay is a raw pointer but we only access it from `register`/`unregister`
    // on one thread, and the background thread uses a separately opened display.
    unsafe impl Send for LinuxHotkeys {}

    impl LinuxHotkeys {
        pub fn new() -> Self {
            let dpy = unsafe { XOpenDisplay(std::ptr::null()) };
            let root = if dpy.is_null() {
                0
            } else {
                unsafe { XDefaultRootWindow(dpy) }
            };
            LinuxHotkeys {
                dpy,
                root,
                grabs: Vec::new(),
                queue: Arc::new(Mutex::new(VecDeque::new())),
            }
        }

        /// Drain all queued actions (called from the GTK timeout callback).
        pub fn drain(&self) -> Vec<Action> {
            if let Ok(mut q) = self.queue.lock() {
                q.drain(..).collect()
            } else {
                vec![]
            }
        }
    }

    impl Drop for LinuxHotkeys {
        fn drop(&mut self) {
            self.unregister();
            if !self.dpy.is_null() {
                unsafe { XCloseDisplay(self.dpy) };
            }
        }
    }

    impl HotkeyAdapter for LinuxHotkeys {
        fn register(&mut self, bindings: &Bindings) {
            if self.dpy.is_null() {
                return;
            }
            self.unregister();

            // Tell X to deliver key events on the root window.
            unsafe { XSelectInput(self.dpy, self.root, 1) }; // KeyPressMask = 1

            for (action, trigger) in bindings.entries() {
                let crate::hotkeys::Trigger::Key(combo) = trigger else {
                    continue;
                };
                let keysym = vk_to_keysym(combo.vk);
                if keysym == 0 {
                    continue;
                }
                let kc = unsafe { XKeysymToKeycode(self.dpy, keysym) };
                if kc == 0 {
                    continue;
                }
                let mut mods = 0u32;
                if combo.ctrl {
                    mods |= CONTROL_MASK;
                }
                if combo.alt {
                    mods |= MOD1_MASK;
                }
                if combo.shift {
                    mods |= SHIFT_MASK;
                }

                // Grab with and without NumLock (Mod2Mask) and CapsLock (LockMask)
                // so those modifier states don't swallow the hotkey.
                for extra in [0u32, 2, 16, 2 | 16] {
                    unsafe {
                        XGrabKey(
                            self.dpy,
                            kc as i32,
                            mods | extra,
                            self.root,
                            0,
                            1, // GrabModeAsync
                            1, // GrabModeAsync
                        )
                    };
                }
                self.grabs.push((kc, mods, *action));
            }
            unsafe { XFlush(self.dpy) };

            // Spawn an event-reading thread that pushes actions to the queue.
            // Open a new display connection for the thread (connections are not
            // thread-safe to share without locking).
            let queue = self.queue.clone();
            let grabs = self.grabs.clone();
            std::thread::spawn(move || {
                let tdpy = unsafe { XOpenDisplay(std::ptr::null()) };
                if tdpy.is_null() {
                    return;
                }
                let troot = unsafe { XDefaultRootWindow(tdpy) };
                unsafe { XSelectInput(tdpy, troot, 1) };
                loop {
                    let mut ev = XEvent { pad: [0; 24] };
                    unsafe { XNextEvent(tdpy, &mut ev) };
                    if ev.type_() != X_KEY_PRESS {
                        continue;
                    }
                    let kc = ev.key_keycode() as u8;
                    // Strip NumLock and CapsLock from state before comparing.
                    let state = ev.key_state() & !(2 | 16);
                    if let Some((_, _, action)) = grabs
                        .iter()
                        .find(|(g_kc, g_mods, _)| *g_kc == kc && *g_mods == state)
                    {
                        if let Ok(mut q) = queue.lock() {
                            q.push_back(*action);
                        }
                    }
                }
                // Display closed externally when the process exits.
            });
        }

        fn unregister(&mut self) {
            if self.dpy.is_null() {
                return;
            }
            for (kc, mods, _) in self.grabs.drain(..) {
                for extra in [0u32, 2, 16, 2 | 16] {
                    unsafe { XUngrabKey(self.dpy, kc as i32, mods | extra, self.root) };
                }
            }
            unsafe { XFlush(self.dpy) };
        }

        fn action_for_id(&self, _id: i32) -> Option<Action> {
            None // Linux dispatches via the queue, not via id
        }
    }

    /// Map a Windows Virtual Key code to an X11 KeySym.
    fn vk_to_keysym(vk: u32) -> u64 {
        match vk {
            0x41..=0x5A => (vk - 0x41 + 0x61) as u64, // A-Z → a-z keysyms
            0x30..=0x39 => vk as u64,                 // 0-9 digits
            0x70..=0x7B => (0xFFBE + vk - 0x70) as u64, // F1-F12
            0x08 => 0xFF08,                           // Backspace
            0x09 => 0xFF09,                           // Tab
            0x0D => 0xFF0D,                           // Return
            0x1B => 0xFF1B,                           // Escape
            0x20 => 0x0020,                           // Space
            0x21 => 0xFF55,                           // Page Up
            0x22 => 0xFF56,                           // Page Down
            0x23 => 0xFF57,                           // End
            0x24 => 0xFF50,                           // Home
            0x25 => 0xFF51,                           // Left
            0x26 => 0xFF52,                           // Up
            0x27 => 0xFF53,                           // Right
            0x28 => 0xFF54,                           // Down
            0x2E => 0xFFFF,                           // Delete
            0xBB => 0x3D,                             // OEM_PLUS (=)
            0xBD => 0x2D,                             // OEM_MINUS (-)
            0xBC => 0x2C,                             // OEM_COMMA
            0xBE => 0x2E,                             // OEM_PERIOD
            _ => 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Stubs for any platform not explicitly handled above
// ---------------------------------------------------------------------------

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
mod stub_impl {
    use super::{Action, AutostartAdapter, Bindings, HotkeyAdapter, OverlayAdapter, TrayAdapter};
    use crate::config::Config;

    pub struct StubAutostart;
    impl AutostartAdapter for StubAutostart {
        fn enable_path(&self, _path: &str) -> bool {
            false
        }
        fn enable(&self) -> bool {
            false
        }
        fn disable(&self) -> bool {
            false
        }
        fn is_enabled(&self) -> bool {
            false
        }
    }

    pub struct StubOverlay;
    impl OverlayAdapter for StubOverlay {
        fn maybe_show(&self, _config: &Config, _warmth_delta: f32) {}
    }

    pub struct StubTray;
    impl TrayAdapter for StubTray {}

    pub struct StubHotkeys;
    impl HotkeyAdapter for StubHotkeys {
        fn register(&mut self, _bindings: &Bindings) {}
        fn unregister(&mut self) {}
        fn action_for_id(&self, _id: i32) -> Option<Action> {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Factory functions
// ---------------------------------------------------------------------------

/// The autostart adapter for the current platform.
#[cfg(target_os = "windows")]
pub fn active_autostart() -> impl AutostartAdapter {
    windows_impl::WindowsAutostart
}

/// The autostart adapter for the current platform.
#[cfg(target_os = "macos")]
pub fn active_autostart() -> impl AutostartAdapter {
    macos_impl::MacAutostart
}

/// The autostart adapter for the current platform.
#[cfg(target_os = "linux")]
pub fn active_autostart() -> impl AutostartAdapter {
    linux_impl::LinuxAutostart
}

/// The autostart adapter for the current platform.
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub fn active_autostart() -> impl AutostartAdapter {
    stub_impl::StubAutostart
}
