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
        Some("open") => open_command(),
        _ => run_or_setup(),
    }
}

/// The default launch (used by autostart at login and by the very first run of a
/// downloaded binary). Shows the setup wizard when not yet installed, otherwise
/// runs quietly in the tray. Stays a single instance: if Cindershift is already
/// running, this launch just exits.
fn run_or_setup() {
    #[cfg(target_os = "windows")]
    {
        if tray::instance_running() {
            return;
        }
        if !is_installed() {
            let choice = ui::wizard::run();
            if choice.install {
                wizard_install(choice);
            }
        }
    }
    runtime::run();
}

/// Launched by clicking the desktop / Start Menu icon (the shortcuts pass the
/// `open` argument). If Cindershift is already running in the tray, bring up its
/// Settings window; otherwise start it and open Settings once the tray is ready.
fn open_command() {
    #[cfg(target_os = "windows")]
    {
        if tray::signal_open_settings() {
            return;
        }
        if !is_installed() {
            let choice = ui::wizard::run();
            if choice.install {
                wizard_install(choice);
            }
        }
        runtime::request_settings_on_start();
    }
    runtime::run();
}

/// Returns true when this binary IS the installed copy.
#[cfg(target_os = "windows")]
fn is_installed() -> bool {
    let Ok(local) = std::env::var("LOCALAPPDATA") else {
        return false;
    };
    let install = std::path::Path::new(&local)
        .join("Cindershift")
        .join("cindershift.exe");
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    exe.canonicalize().ok() == install.canonicalize().ok()
}

/// Perform the install using choices from the wizard.
#[cfg(target_os = "windows")]
fn wizard_install(choice: ui::wizard::WizardResult) {
    let Ok(local) = std::env::var("LOCALAPPDATA") else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };

    let install_dir = std::path::Path::new(&local).join("Cindershift");
    let install_path = install_dir.join("cindershift.exe");

    let _ = std::fs::create_dir_all(&install_dir);

    // Copy this binary into the install location. If the destination is locked
    // (an older copy is already running from there), the copy fails — fall back
    // to whatever is already installed, or to this running binary, so we still
    // finish autostart and shortcuts instead of silently doing nothing.
    let already_there = exe.canonicalize().ok() == install_path.canonicalize().ok();
    let use_installed =
        already_there || std::fs::copy(&exe, &install_path).is_ok() || install_path.exists();
    let target = if use_installed { install_path } else { exe };

    let path_str = target.to_string_lossy().into_owned();

    if choice.autostart {
        active_autostart().enable_path(&path_str);
    }

    create_wizard_shortcuts(&path_str, &choice);
}

#[cfg(target_os = "windows")]
fn create_wizard_shortcuts(exe_path: &str, choice: &ui::wizard::WizardResult) {
    if choice.desktop {
        write_shortcut("Desktop", exe_path);
    }
    if choice.start_menu {
        write_shortcut("Programs", exe_path);
    }
    if choice.taskbar {
        pin_to_taskbar(exe_path);
    }
}

/// Create a Cindershift.lnk in a known folder, pointing at the exe and using the
/// exe's embedded icon. The folder is resolved through .NET's SpecialFolder so it
/// follows OneDrive Desktop redirection — building the path from %USERPROFILE%
/// lands the shortcut in the wrong (hidden) folder on OneDrive-backed machines.
/// `folder` is a System.Environment.SpecialFolder name, e.g. "Desktop" or
/// "Programs" (Start Menu > Programs).
#[cfg(target_os = "windows")]
fn write_shortcut(folder: &str, exe_path: &str) {
    let work_dir = std::path::Path::new(exe_path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let script = format!(
        "$dir = [Environment]::GetFolderPath('{folder}'); \
         if (-not (Test-Path $dir)) {{ New-Item -ItemType Directory -Path $dir -Force | Out-Null }}; \
         $lnk = Join-Path $dir 'Cindershift.lnk'; \
         $ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut($lnk); \
         $s.TargetPath = '{exe}'; \
         $s.Arguments = 'open'; \
         $s.WorkingDirectory = '{work}'; \
         $s.IconLocation = '{exe},0'; \
         $s.Description = 'Cindershift - daily screen warmth and brightness'; \
         $s.Save()",
        folder = folder,
        exe = exe_path,
        work = work_dir,
    );
    run_powershell_hidden(&script);
}

/// Run a PowerShell one-liner without flashing a console window. Cindershift is a
/// windowless GUI app, so a plain `Command::new("powershell")` pops a black
/// console window for a moment — several of them during install. CREATE_NO_WINDOW
/// keeps the helper invisible.
#[cfg(target_os = "windows")]
fn run_powershell_hidden(script: &str) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

/// Best-effort taskbar pin. Windows 11 blocks programmatic taskbar pinning for
/// third-party apps, so this tries the shell's own "Pin to taskbar" verb and
/// quietly does nothing if the OS has removed it. The desktop and Start Menu
/// shortcuts (with the real icon) are the reliable route; a user can pin from
/// there with one right-click.
#[cfg(target_os = "windows")]
fn pin_to_taskbar(exe_path: &str) {
    let script = format!(
        "$exe = '{exe}'; \
         $shell = New-Object -ComObject Shell.Application; \
         $folder = $shell.Namespace((Split-Path $exe)); \
         $item = $folder.ParseName((Split-Path $exe -Leaf)); \
         $verb = $item.Verbs() | Where-Object {{ ($_.Name -replace '&','') -match 'taskbar' }} | Select-Object -First 1; \
         if ($verb) {{ $verb.DoIt() }}",
        exe = exe_path,
    );
    run_powershell_hidden(&script);
}

/// `cindershift settings` — open the Settings window. Routed through the same
/// single-instance/runtime path as `open` so Settings is never shown without a
/// running instance that owns the display baseline and can restore it. Opening
/// Settings directly here would drive a live preview with no owner to put the
/// screen back on Cancel/close, which is exactly the bug this avoids.
fn settings_command() {
    open_command();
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
    let already_installed = exe.canonicalize().ok() == install_path.canonicalize().ok();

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

/// Create a desktop and Start Menu shortcut (with the app's icon) and attempt a
/// taskbar pin, so the user can launch without going through the tray.
#[cfg(target_os = "windows")]
fn create_shortcuts(exe_path: &str) {
    write_shortcut("Desktop", exe_path);
    write_shortcut("Programs", exe_path);
    pin_to_taskbar(exe_path);

    println!();
    println!("Shortcuts created: Desktop and Start Menu.");
    println!("Taskbar: Windows 11 blocks auto-pinning, so right-click the desktop");
    println!("shortcut and choose 'Pin to taskbar' if you want it there.");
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

/// Format a latitude/longitude for display with the correct hemisphere labels,
/// using absolute values. Latitude reads N when non-negative and S when negative;
/// longitude reads E when non-negative and W when negative. Zero (and negative
/// zero) uses the non-negative label by convention: `0.0000°N, 0.0000°E`.
fn format_coords(lat: f64, lon: f64) -> String {
    format!(
        "{:.4}°{}, {:.4}°{}",
        lat.abs(),
        if lat < 0.0 { "S" } else { "N" },
        lon.abs(),
        if lon < 0.0 { "W" } else { "E" },
    )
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
                    "Location: {} — Day cycle follows real sunrise/sunset.",
                    format_coords(loc.latitude, loc.longitude)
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
                        println!("Location set to {}.", format_coords(lat, lon));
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
    let (warmth, brightness) = config::default_day_curves();
    println!("How the screen would shift across the day in Day cycle mode:");
    for hour in [7.0, 12.0, 20.0, 23.0, 2.0] {
        let target = target_at(&warmth, &brightness, hour);
        println!(
            "  {:>2}:00   {:>5.0}K   brightness {:>3.0}%",
            hour as u32,
            target.warmth_kelvin,
            target.brightness * 100.0
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coords_north_east() {
        assert_eq!(format_coords(51.5, 0.13), "51.5000°N, 0.1300°E");
    }

    #[test]
    fn coords_north_west() {
        // The bug this fixes: a negative longitude must read W, not E.
        assert_eq!(format_coords(51.5, -0.13), "51.5000°N, 0.1300°W");
    }

    #[test]
    fn coords_south_east() {
        assert_eq!(format_coords(-33.8688, 151.2093), "33.8688°S, 151.2093°E");
    }

    #[test]
    fn coords_south_west() {
        assert_eq!(format_coords(-33.8688, -70.6693), "33.8688°S, 70.6693°W");
    }

    #[test]
    fn coords_zero_uses_positive_labels() {
        assert_eq!(format_coords(0.0, 0.0), "0.0000°N, 0.0000°E");
    }

    #[test]
    fn coords_negative_zero_treated_as_positive() {
        assert_eq!(format_coords(-0.0, -0.0), "0.0000°N, 0.0000°E");
    }
}
