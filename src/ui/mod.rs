#[cfg(target_os = "windows")]
pub mod settings;

#[cfg(not(target_os = "windows"))]
pub mod settings {
    pub fn open() {
        println!("Settings window is Windows only for now.");
    }
}
