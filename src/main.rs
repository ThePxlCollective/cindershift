//! Cindershift entry point.
//!
//! With no arguments Cindershift starts running: it registers its hotkeys and
//! holds the screen in whatever mode you pick until you quit. Two small
//! subcommands help alongside it: `schedule` prints how the day's warmth and
//! brightness curve would look, and `reset` forces the screen and cursor back to
//! normal in the rare case anything was left in a mode.

// The app is still being wired up one module at a time. Some of the scaffolding
// is defined a step ahead of being called, so we quiet the unused warnings until
// those pieces are connected.
#![allow(dead_code)]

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
    match std::env::args().nth(1).as_deref() {
        Some("schedule") => print_schedule(),
        Some("reset") => runtime::reset(),
        _ => runtime::run(),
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
