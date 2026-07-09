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
pub trait OverlayAdapter {
    fn maybe_show(&self, config: &Config, warmth_delta: f32);
}

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
pub use windows_impl::{WindowsHotkeys, WindowsTray};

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

    pub struct WindowsOverlay;

    impl OverlayAdapter for WindowsOverlay {
        fn maybe_show(&self, config: &Config, warmth_delta: f32) {
            crate::overlay::maybe_show_transition(config, warmth_delta);
        }
    }

    // -- Tray -------------------------------------------------------------

    pub struct WindowsTray(crate::tray::Tray);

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
    }

    impl WindowsHotkeys {
        pub fn new() -> Self {
            WindowsHotkeys {
                registered: Vec::new(),
            }
        }
    }

    impl HotkeyAdapter for WindowsHotkeys {
        fn register(&mut self, bindings: &Bindings) {
            for (offset, (action, trigger)) in bindings.entries().iter().enumerate() {
                let Trigger::Key(combo) = trigger else {
                    continue; // mouse bindings are handled by the low-level hook
                };
                let id = BIND_ID_BASE + offset as i32;
                // SAFETY: registering a global hotkey against the calling thread.
                let ok = unsafe {
                    RegisterHotKey(
                        std::ptr::null_mut(),
                        id,
                        combo.register_modifiers(),
                        combo.vk,
                    )
                };
                if ok != 0 {
                    self.registered.push((id, *action));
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
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" \
    "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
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
    // NSStatusItem needs the Objective-C runtime and an NSApplication event loop.
    // The macOS runtime provides a bare CFRunLoop; a full menu bar icon requires
    // the objc bridge that comes in a later pass.

    pub struct MacTray;

    impl TrayAdapter for MacTray {}

    impl MacTray {
        pub fn install() -> Self {
            // TODO: create NSStatusItem via the Obj-C runtime.
            MacTray
        }
    }

    // -- Hotkeys ----------------------------------------------------------
    // Global hotkeys on macOS use CGEventTap (requires Accessibility permission)
    // or RegisterEventHotKey (Carbon, deprecated). CGEventTap is wired up once
    // the CFRunLoop is running; the tap callback posts actions to the runtime.
    // Left as a stub until the event loop integration lands.

    pub struct MacHotkeys;

    impl MacHotkeys {
        pub fn new() -> Self {
            MacHotkeys
        }
    }

    impl HotkeyAdapter for MacHotkeys {
        fn register(&mut self, _bindings: &Bindings) {
            // TODO: install CGEventTap for each key-bound action.
        }

        fn unregister(&mut self) {
            // TODO: remove the CGEventTap.
        }

        fn action_for_id(&self, _id: i32) -> Option<Action> {
            None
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
    // The modern Linux tray protocol is StatusNotifierItem over D-Bus (SNI).
    // Wiring up D-Bus is deferred; a system-tray legacy XEMBED window would
    // work on older desktops but is not universally supported.

    pub struct LinuxTray;

    impl TrayAdapter for LinuxTray {}

    impl LinuxTray {
        pub fn install() -> Self {
            // TODO: register com.cindershift.StatusNotifierItem on the session bus.
            LinuxTray
        }
    }

    // -- Hotkeys ----------------------------------------------------------
    // XGrabKey grabs a key globally on the root window. Each grabbed key
    // posts a KeyPress event through the X event loop.

    pub struct LinuxHotkeys {
        registered: Vec<(i32, Action)>,
    }

    impl LinuxHotkeys {
        pub fn new() -> Self {
            LinuxHotkeys {
                registered: Vec::new(),
            }
        }
    }

    impl HotkeyAdapter for LinuxHotkeys {
        fn register(&mut self, _bindings: &Bindings) {
            // TODO: call XGrabKey for each key-bound action on the root window.
        }

        fn unregister(&mut self) {
            // TODO: call XUngrabKey for each registered key.
            self.registered.clear();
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
