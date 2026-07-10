//! Cindershift entry point.
//!
//! With no arguments Cindershift starts running: it shifts the screen's warmth
//! and brightness through the day, registers its hotkeys, and holds whatever mode
//! you pick until you quit. A few small subcommands help alongside it:
//!   settings       open the settings window to adjust warmth and brightness
//!   install        copy this binary to a stable location and enable autostart
//!   schedule       print how the day's warmth and brightness curve would look
//!   autostart ...  turn launch-at-login on, off, or show its status
//!   reset          force the screen and cursor back to normal

#![allow(dead_code)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod autostart;
mod color;
mod config;
mod display;
mod geocode;
mod hotkeys;
mod overlay;
mod platform;
mod redmode;
mod runtime;
mod schedule;
mod sun;
#[cfg(target_os = "windows")]
mod tray;
mod ui;

use config::{Config, Location};
use platform::{active_autostart, AutostartAdapter};
use schedule::target_at;

fn main() {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("settings") => settings_command(),
        Some("install") => install_command(),
        Some("schedule") => print_schedule(),
        Some("reset") => runtime::reset(),
        Some("autostart") => autostart_command(args.next().as_deref()),
        Some("location") => location_command(args),
        _ => run_or_setup(),
    }
}

/// On first launch (binary not in the install location) show the setup wizard.
/// If already installed, go straight to the runtime.
fn run_or_setup() {
    #[cfg(target_os = "windows")]
    {
        if !is_installed() {
            let choice = ui::wizard::run();
            if choice.install {
                wizard_install(choice);
            }
        }
    }
    runtime::run();
}

/// Returns true when this binary IS the installed copy.
#[cfg(target_os = "windows")]
fn is_installed() -> bool {
    let Ok(local) = std::env::var("LOCALAPPDATA") else { return false };
    let install = std::path::Path::new(&local).join("Cindershift").join("cindershift.exe");
    let Ok(exe) = std::env::current_exe() else { return false };
    exe.canonicalize().ok() == install.canonicalize().ok()
}

/// Perform the install using choices from the wizard.
#[cfg(target_os = "windows")]
fn wizard_install(choice: ui::wizard::WizardResult) {
    let Ok(local) = std::env::var("LOCALAPPDATA") else { return };
    let Ok(exe) = std::env::current_exe() else { return };

    let install_dir = std::path::Path::new(&local).join("Cindershift");
    let install_path = install_dir.join("cindershift.exe");

    if std::fs::create_dir_all(&install_dir).is_err() { return; }
    if std::fs::copy(&exe, &install_path).is_err() { return; }

    let path_str = install_path.to_string_lossy().into_owned();

    if choice.autostart {
        active_autostart().enable_path(&path_str);
    }

    create_wizard_shortcuts(&path_str, &choice);
}

#[cfg(target_os = "windows")]
fn create_wizard_shortcuts(exe_path: &str, choice: &ui::wizard::WizardResult) {
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    let userprofile = std::env::var("USERPROFILE").unwrap_or_default();

    let mut targets: Vec<String> = Vec::new();

    if choice.taskbar {
        targets.push(format!(
            r"{}\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\Cindershift.lnk",
            appdata
        ));
    }
    if choice.desktop {
        targets.push(format!(r"{}\Desktop\Cindershift.lnk", userprofile));
    }
    if choice.start_menu {
        targets.push(format!(
            r"{}\Microsoft\Windows\Start Menu\Programs\Cindershift.lnk",
            appdata
        ));
    }

    for lnk in &targets {
        let script = format!(
            "$ws = New-Object -ComObject WScript.Shell; \
             $s = $ws.CreateShortcut('{lnk}'); \
             $s.TargetPath = '{exe_path}'; \
             $s.Description = 'Cindershift - daily screen warmth and brightness'; \
             $s.Save()",
            lnk = lnk,
            exe_path = exe_path
        );
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script])
            .status();
    }
}

fn settings_command() {
    ui::settings::open();
}

/// Copy this binary to %LOCALAPPDATA%\Cindershift\ and register it for autostart.
/// Build with `cargo build --release` first for a small, fast binary.
fn install_command() {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => {
            println!("Could not find the current binary path.");
            return;
        }
    };

    #[cfg(debug_assertions)]
    println!("Note: this is a debug build. Run `cargo build --release` first for a smaller, faster install.");

    let local_appdata = match std::env::var("LOCALAPPDATA") {
        Ok(p) => p,
        Err(_) => {
            println!("Could not find %LOCALAPPDATA%.");
            return;
        }
    };

    let install_dir = std::path::Path::new(&local_appdata).join("Cindershift");
    let install_path = install_dir.join("cindershift.exe");

    if let Err(e) = std::fs::create_dir_all(&install_dir) {
        println!("Could not create install directory: {e}");
        return;
    }

    // Skip the copy when this binary IS the installed copy — running `cindershift
    // install` again to refresh shortcuts shouldn't fail because the exe is in use.
    let already_installed = exe.canonicalize().ok()
        == install_path.canonicalize().ok();

    if !already_installed {
        if let Err(e) = std::fs::copy(&exe, &install_path) {
            println!("Could not copy binary: {e}");
            return;
        }
    }

    let path_str = install_path.to_string_lossy().into_owned();
    if active_autostart().enable_path(&path_str) {
        println!("Installed to {}", install_path.display());
        println!("Cindershift will launch automatically when you log in.");
    } else {
        println!(
            "Installed to {} but could not set autostart.",
            install_path.display()
        );
        println!("Run `cindershift autostart on` manually if you want launch-at-login.");
    }

    #[cfg(target_os = "windows")]
    create_shortcuts(&path_str);
}

/// Create a desktop shortcut and a Start Menu shortcut using PowerShell's
/// WScript.Shell COM object, so the user can pin or launch without the tray.
#[cfg(target_os = "windows")]
fn create_shortcuts(exe_path: &str) {
    let appdata = match std::env::var("APPDATA") {
        Ok(p) => p,
        Err(_) => return,
    };
    let userprofile = match std::env::var("USERPROFILE") {
        Ok(p) => p,
        Err(_) => return,
    };

    let desktop = format!(r"{}\Desktop\Cindershift.lnk", userprofile);
    let start_menu = format!(
        r"{}\Microsoft\Windows\Start Menu\Programs\Cindershift.lnk",
        appdata
    );
    let taskbar = format!(
        r"{}\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\Cindershift.lnk",
        appdata
    );

    for lnk in &[desktop, start_menu, taskbar] {
        let script = format!(
            "$ws = New-Object -ComObject WScript.Shell; \
             $s = $ws.CreateShortcut('{lnk}'); \
             $s.TargetPath = '{exe_path}'; \
             $s.Description = 'Cindershift - daily screen warmth and brightness'; \
             $s.Save()",
            lnk = lnk,
            exe_path = exe_path
        );
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script])
            .status();
    }

    println!();
    println!("Shortcuts created: Desktop, Start Menu, and taskbar.");
}

fn autostart_command(action: Option<&str>) {
    let autostart = active_autostart();
    match action {
        Some("on") => {
            if autostart.enable() {
                println!("Autostart is on. Cindershift will launch when you log in.");
            } else {
                println!("Could not turn autostart on.");
            }
        }
        Some("off") => {
            if autostart.disable() {
                println!("Autostart is off.");
            } else {
                println!("Could not turn autostart off. It may already be off.");
            }
        }
        Some("status") | None => {
            let state = if autostart.is_enabled() { "on" } else { "off" };
            println!("Autostart is {state}.");
        }
        Some(other) => {
            println!("Unknown autostart option '{other}'. Use on, off, or status.");
        }
    }
}

fn location_command(mut args: impl Iterator<Item = String>) {
    match args.next().as_deref() {
        Some("clear") => {
            let mut config = Config::load();
            config.location = None;
            if config.save() {
                println!("Location cleared. Day cycle will use fixed clock times.");
            } else {
                println!("Could not save config.");
            }
        }
        Some("status") | None => {
            let config = Config::load();
            match &config.location {
                Some(loc) => println!(
                    "Location: {:.4}°N, {:.4}°E — Day cycle follows real sunrise/sunset.",
                    loc.latitude, loc.longitude
                ),
                None => {
                    println!("No location set. Day cycle uses fixed clock times.");
                    println!("Run: cindershift location <lat> <lon>");
                }
            }
        }
        Some(lat_str) => {
            let lat = lat_str.parse::<f64>();
            let lon = args.next().and_then(|s| s.parse::<f64>().ok());
            match (lat, lon) {
                (Ok(lat), Some(lon))
                    if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) =>
                {
                    let mut config = Config::load();
                    config.location = Some(Location {
                        latitude: lat,
                        longitude: lon,
                        city_name: None,
                    });
                    if config.save() {
                        println!("Location set to {lat:.4}°N, {lon:.4}°E.");
                        println!("Day cycle will now follow the real sunrise and sunset.");
                    } else {
                        println!("Could not save location.");
                    }
                }
                _ => {
                    println!("Usage: cindershift location <lat> <lon>");
                    println!("  lat: latitude  in degrees (-90 to 90,   positive = north)");
                    println!("  lon: longitude in degrees (-180 to 180, positive = east)");
                    println!();
                    println!("Examples:");
                    println!("  cindershift location 40.7128 -74.0060   # New York");
                    println!("  cindershift location 51.5074 -0.1278    # London");
                    println!("  cindershift location 35.6762 139.6503   # Tokyo");
                    println!();
                    println!("Other:");
                    println!("  cindershift location status   show the current location");
                    println!("  cindershift location clear    remove the location");
                }
            }
        }
    }
}

fn print_schedule() {
    let config = Config::default();
    println!("How the screen would shift across the day with the default settings:");
    for hour in [7.0, 12.0, 20.0, 23.0, 2.0] {
        let target = target_at(&config.warmth, &config.brightness, hour);
        println!(
            "  {:>2}:00   {:>5.0}K   brightness {:>3.0}%",
            hour as u32,
            target.warmth_kelvin,
            target.brightness * 100.0
        );
    }
}
