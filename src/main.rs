//! Cindershift entry point.
//!
//! With no arguments Cindershift starts running: it shifts the screen's warmth
//! and brightness through the day, registers its hotkeys, and holds whatever mode
//! you pick until you quit. A few small subcommands help alongside it:
//!   schedule       print how the day's warmth and brightness curve would look
//!   autostart ...  turn launch-at-login on, off, or show its status
//!   reset          force the screen and cursor back to normal

// The app is still being wired up one module at a time. Some of the scaffolding
// is defined a step ahead of being called, so we quiet the unused warnings until
// those pieces are connected.
#![allow(dead_code)]

mod autostart;
mod config;
mod display;
mod hotkeys;
mod redmode;
mod runtime;
mod schedule;
mod tray;

use config::Config;
use schedule::target_at;

fn main() {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("schedule") => print_schedule(),
        Some("reset") => runtime::reset(),
        Some("autostart") => autostart_command(args.next().as_deref()),
        _ => runtime::run(),
    }
}

/// Handle `cindershift autostart on|off|status`.
fn autostart_command(action: Option<&str>) {
    match action {
        Some("on") => {
            if autostart::enable() {
                println!("Autostart is on. Cindershift will launch when you log in.");
            } else {
                println!("Could not turn autostart on.");
            }
        }
        Some("off") => {
            if autostart::disable() {
                println!("Autostart is off.");
            } else {
                println!("Could not turn autostart off. It may already be off.");
            }
        }
        Some("status") | None => {
            let state = if autostart::is_enabled() { "on" } else { "off" };
            println!("Autostart is {state}.");
        }
        Some(other) => {
            println!("Unknown autostart option '{other}'. Use on, off, or status.");
        }
    }
}

/// Print how the screen would shift across the day with the default settings.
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
