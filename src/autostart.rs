//! Starting Cindershift automatically when you log in.
//!
//! Windows only launches a normal app once you are logged in, since the app needs
//! your desktop to change the screen, so "on startup" here means right after
//! login rather than at the moment the machine powers on. It works by adding
//! Cindershift to the per user Run list, the same list most tray apps use, and
//! removing it turns autostart back off.

#[cfg(target_os = "windows")]
pub use windows::{disable, enable, enable_path, is_enabled};

#[cfg(not(target_os = "windows"))]
pub fn enable() -> bool {
    false
}

#[cfg(not(target_os = "windows"))]
pub fn enable_path(_path: &str) -> bool {
    false
}

#[cfg(not(target_os = "windows"))]
pub fn disable() -> bool {
    false
}

#[cfg(not(target_os = "windows"))]
pub fn is_enabled() -> bool {
    false
}

#[cfg(target_os = "windows")]
mod windows {
    use std::ffi::c_void;

    type Handle = *mut c_void;
    type Status = i32;

    // The per user "run at login" list, and our entry in it.
    const HKEY_CURRENT_USER: Handle = 0x8000_0001usize as Handle;
    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "Cindershift";
    const REG_SZ: u32 = 1;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;
    const ERROR_SUCCESS: Status = 0;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegSetKeyValueW(
            key: Handle,
            subkey: *const u16,
            value: *const u16,
            kind: u32,
            data: *const c_void,
            bytes: u32,
        ) -> Status;
        fn RegDeleteKeyValueW(key: Handle, subkey: *const u16, value: *const u16) -> Status;
        fn RegGetValueW(
            key: Handle,
            subkey: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut c_void,
            bytes: *mut u32,
        ) -> Status;
    }

    /// Add Cindershift to the login startup list, pointing at the current binary.
    /// Returns whether it worked.
    pub fn enable() -> bool {
        let exe = match std::env::current_exe() {
            Ok(path) => path,
            Err(_) => return false,
        };
        enable_path(&exe.to_string_lossy())
    }

    /// Add Cindershift to the login startup list, pointing at an explicit path.
    /// Used by the install command to register the stable release binary.
    pub fn enable_path(path: &str) -> bool {
        // Quote the path so a space in it does not split the command.
        let command = wide(&format!("\"{}\"", path));
        let subkey = wide(RUN_KEY);
        let value = wide(VALUE_NAME);
        let bytes = (command.len() * 2) as u32;
        // SAFETY: every pointer is a valid null terminated buffer, and `bytes` is
        // the data length in bytes including its terminator.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                value.as_ptr(),
                REG_SZ,
                command.as_ptr() as *const c_void,
                bytes,
            )
        };
        status == ERROR_SUCCESS
    }

    /// Remove Cindershift from the login startup list. Returns whether it worked.
    pub fn disable() -> bool {
        let subkey = wide(RUN_KEY);
        let value = wide(VALUE_NAME);
        // SAFETY: both pointers are valid null terminated buffers.
        let status =
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, subkey.as_ptr(), value.as_ptr()) };
        status == ERROR_SUCCESS
    }

    /// Whether Cindershift is currently set to start at login.
    pub fn is_enabled() -> bool {
        let subkey = wide(RUN_KEY);
        let value = wide(VALUE_NAME);
        let mut size: u32 = 0;
        // Asking for the value's size with no buffer just reports whether it is
        // there.
        // SAFETY: the name pointers are valid; the data pointer is null and only
        // the size is written back.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            )
        };
        status == ERROR_SUCCESS
    }

    /// Turn a string into the null terminated wide form Windows expects.
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }
}
