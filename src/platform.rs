//! Platform adapter traits — the interface every OS backend must implement.
//!
//! Each adapter trait defines what Cindershift needs from the operating system.
//! The Windows implementations live inline below; macOS and Linux fill them in
//! during their own milestones. Non-Windows builds get no-op stubs so the project
//! compiles and links everywhere without breaking Windows.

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
// Non-Windows stubs — compile-only, all no-ops
// ---------------------------------------------------------------------------

#[cfg(not(target_os = "windows"))]
pub use stub_impl::{StubAutostart, StubHotkeys, StubOverlay, StubTray};

#[cfg(not(target_os = "windows"))]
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
#[cfg(not(target_os = "windows"))]
pub fn active_autostart() -> impl AutostartAdapter {
    stub_impl::StubAutostart
}
