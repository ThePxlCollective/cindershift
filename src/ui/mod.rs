#[cfg(target_os = "windows")]
pub mod settings;

#[cfg(target_os = "windows")]
pub mod wizard;

#[cfg(target_os = "linux")]
mod linux_settings;

#[cfg(target_os = "linux")]
pub mod settings {
    pub fn open() {
        super::linux_settings::open();
    }
}

#[cfg(target_os = "macos")]
mod macos_settings;

#[cfg(target_os = "macos")]
pub mod settings {
    pub fn open() {
        super::macos_settings::open();
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
pub mod settings {
    pub fn open() {
        println!("Settings window is not available on this platform.");
    }
}
