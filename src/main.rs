//! Cindershift entry point.
//!
//! Right now this wires the core pieces together and prints how the screen would
//! look through the day, so the scheduling logic is easy to see and check. The
//! background loop, the settings window, and the real display hookup are the next
//! steps. Each already has its own module so the shape of the finished app is
//! visible from the very first commit.

// The app is being wired up one module at a time. Some of the scaffolding below
// is defined a step ahead of being called, so we quiet the unused warnings until
// those pieces are connected.
#![allow(dead_code)]

mod config;
mod display;
mod hotkeys;
mod redmode;
mod schedule;
mod tray;

use config::Config;
use schedule::target_at;

fn main() {
    let config = Config::default();

    println!("Cindershift");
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
