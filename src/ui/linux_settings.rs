//! GTK3 settings window for Linux.
//!
//! Works in two modes:
//! - Standalone (`cindershift settings`): initialises GTK, builds the window,
//!   runs gtk::main(), and returns when the window is closed.
//! - In-loop (called from the tray "Settings" item): GTK is already running;
//!   just build and show the window without starting a new event loop.
//!
//! Mode is detected via `gtk::main_level()`: level > 0 means already running.
//!
//! Not smoke-tested — compiled and verified against the GTK 0.18 / gdk 0.15 API.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use gtk::gdk;
use gtk::glib::translate::IntoGlib;
use gtk::prelude::*;

use crate::config::{Config, Location};
use crate::hotkeys::{Action, Bindings, KeyCombo, Trigger};
use crate::schedule::Curve;

// ── Dark CSS ──────────────────────────────────────────────────────────────────
const CSS: &[u8] = b"
window, .background { background-color: #14161e; color: #f0e7d9; }
.header { background-color: #1a1c28; padding: 10px 16px; border-bottom: 1px solid #2a2420; }
.app-title { font-weight: bold; font-size: 15px; color: #f0e7d9; }
.lbl-muted { color: #968a7c; font-size: 12px; }
.ember { color: #e67e3a; font-weight: bold; }
radiobutton label { color: #f0e7d9; }
entry {
    background-color: #2c2520;
    color: #f0e7d9;
    border: 1px solid #4a4038;
    border-radius: 6px;
    caret-color: #e67e3a;
}
entry:focus { border-color: #e67e3a; }
scale trough { background-color: #3a322c; min-height: 6px; }
scale highlight { background-color: #e67e3a; }
scale slider { background-color: #ffa054; min-width: 18px; min-height: 18px; }
scale:disabled trough { background-color: #2a2420; }
scale:disabled slider { background-color: #786a60; }
separator { background-color: #2a2420; min-height: 1px; }
button.action-btn {
    background-color: #e67e3a;
    color: #1c140e;
    font-weight: bold;
    border-radius: 6px;
    border: none;
    padding: 7px 20px;
}
button.action-btn:hover { background-color: #ffa054; }
button.flat-btn {
    background: transparent;
    color: #f0e7d9;
    border: 1px solid #4a4038;
    border-radius: 6px;
    padding: 7px 16px;
}
button.flat-btn:hover { background-color: #2c2520; }
button.link-btn { background: transparent; color: #e67e3a; border: none; }
button.link-btn:hover { color: #ffa054; }
button.icon-btn { background: transparent; color: #968a7c; border: none; padding: 4px 8px; }
button.icon-btn:hover { color: #f0e7d9; }
.binding-key {
    background-color: #2c2520;
    color: #f0e7d9;
    border-radius: 6px;
    border: 1px solid #3a3028;
    padding: 5px 12px;
    font-size: 12px;
}
";

// ── CSS guard ─────────────────────────────────────────────────────────────────
static CSS_APPLIED: AtomicBool = AtomicBool::new(false);

fn apply_css_once() {
    if CSS_APPLIED.swap(true, Ordering::SeqCst) {
        return;
    }
    let provider = gtk::CssProvider::new();
    if provider.load_from_data(CSS).is_err() {
        return;
    }
    if let Some(screen) = gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

// ── App state ─────────────────────────────────────────────────────────────────
struct State {
    day_cycle: bool,
    warmth: f64,
    bright: f64,
    location_lat: Option<f64>,
    location_lon: Option<f64>,
    location_city: Option<String>,
    bindings: Bindings,
}

impl State {
    fn from_config(c: &Config) -> Self {
        State {
            day_cycle: c.warmth.points().len() > 1,
            warmth: c.const_warmth as f64,
            bright: c.const_bright as f64 * 100.0,
            location_lat: c.location.as_ref().map(|l| l.latitude),
            location_lon: c.location.as_ref().map(|l| l.longitude),
            location_city: c.location.as_ref().and_then(|l| l.city_name.clone()),
            bindings: c.bindings.clone(),
        }
    }

    fn commit(&self) {
        let mut config = Config::load();
        config.const_warmth = self.warmth as f32;
        config.const_bright = self.bright as f32 / 100.0;
        if self.day_cycle {
            let d = Config::default();
            config.warmth = d.warmth;
            config.brightness = d.brightness;
        } else {
            config.warmth = Curve::new(vec![(0.0, self.warmth as f32)]);
            config.brightness = Curve::new(vec![(0.0, self.bright as f32 / 100.0)]);
        }
        config.location = match (self.location_lat, self.location_lon) {
            (Some(lat), Some(lon)) => Some(Location {
                latitude: lat,
                longitude: lon,
                city_name: self.location_city.clone(),
            }),
            _ => None,
        };
        config.bindings = self.bindings.clone();
        config.save();
    }

    fn loc_display(&self) -> String {
        if let Some(ref city) = self.location_city {
            return city.clone();
        }
        if let (Some(lat), Some(lon)) = (self.location_lat, self.location_lon) {
            return format!(
                "{:.3}\u{00b0}{}, {:.3}\u{00b0}{}",
                lat.abs(),
                if lat >= 0.0 { "N" } else { "S" },
                lon.abs(),
                if lon >= 0.0 { "E" } else { "W" }
            );
        }
        "Not set".to_string()
    }
}

// ── Public entry point ────────────────────────────────────────────────────────
pub fn open() {
    if gtk::init().is_err() {
        eprintln!("cindershift: GTK init failed — cannot open settings.");
        return;
    }
    apply_css_once();

    let config = Config::load();
    let state = Rc::new(RefCell::new(State::from_config(&config)));
    let standalone = gtk::main_level() == 0;

    build_window(state, standalone);

    if standalone {
        gtk::main();
    }
}

// ── Window builder ────────────────────────────────────────────────────────────
fn build_window(state: Rc<RefCell<State>>, standalone: bool) {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("Cindershift");
    window.set_default_size(420, 500);
    window.set_resizable(false);
    window.set_position(gtk::WindowPosition::Center);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

    // ── Header ───────────────────────────────────────────────────────────────
    {
        let hdr = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        hdr.style_context().add_class("header");

        let title = gtk::Label::new(Some("Cindershift"));
        title.style_context().add_class("app-title");
        title.set_hexpand(true);
        title.set_halign(gtk::Align::Start);

        let gear_btn = gtk::Button::with_label("\u{2699}");
        gear_btn.style_context().add_class("icon-btn");

        let close_btn = gtk::Button::with_label("\u{2715}");
        close_btn.style_context().add_class("icon-btn");

        hdr.pack_start(&title, true, true, 0);
        hdr.pack_end(&close_btn, false, false, 0);
        hdr.pack_end(&gear_btn, false, false, 0);
        root.pack_start(&hdr, false, false, 0);

        {
            let win_ref = window.downgrade();
            let s = state.clone();
            gear_btn.connect_clicked(move |_| {
                if let Some(w) = win_ref.upgrade() {
                    show_bindings_dialog(&w, s.clone());
                }
            });
        }
        {
            let win = window.clone();
            let s2 = standalone;
            close_btn.connect_clicked(move |_| {
                unsafe { win.destroy() };
                if s2 {
                    gtk::main_quit();
                }
            });
        }
    }

    // ── Content ───────────────────────────────────────────────────────────────
    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    content.set_margin_start(18);
    content.set_margin_end(18);
    content.set_margin_top(12);
    content.set_margin_bottom(10);

    // Mode toggle
    let mode_lbl = gtk::Label::new(Some("Mode"));
    mode_lbl.set_halign(gtk::Align::Start);
    content.pack_start(&mode_lbl, false, false, 0);

    let mode_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let day_radio = gtk::RadioButton::with_label("Day cycle");
    let const_radio = gtk::RadioButton::with_label_from_widget(&day_radio, "Constant");
    if state.borrow().day_cycle {
        day_radio.set_active(true);
    } else {
        const_radio.set_active(true);
    }
    mode_row.pack_start(&day_radio, false, false, 0);
    mode_row.pack_start(&const_radio, false, false, 0);
    content.pack_start(&mode_row, false, false, 0);

    // Warmth slider
    let warmth_val_lbl = gtk::Label::new(Some(&format!("{} K", state.borrow().warmth as i32)));
    warmth_val_lbl.style_context().add_class("ember");
    warmth_val_lbl.set_halign(gtk::Align::End);
    let wrow = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let wl = gtk::Label::new(Some("Warmth"));
    wl.set_hexpand(true);
    wl.set_halign(gtk::Align::Start);
    wrow.pack_start(&wl, true, true, 0);
    wrow.pack_end(&warmth_val_lbl, false, false, 0);
    content.pack_start(&wrow, false, false, 0);

    let warmth_adj = gtk::Adjustment::new(state.borrow().warmth, 1000.0, 10000.0, 50.0, 500.0, 0.0);
    let warmth_scale = gtk::Scale::new(gtk::Orientation::Horizontal, Some(&warmth_adj));
    warmth_scale.set_draw_value(false);
    warmth_scale.set_hexpand(true);
    warmth_scale.set_sensitive(!state.borrow().day_cycle);
    content.pack_start(&warmth_scale, false, false, 0);

    // Brightness slider
    let bright_val_lbl = gtk::Label::new(Some(&format!("{}%", state.borrow().bright as i32)));
    bright_val_lbl.style_context().add_class("ember");
    bright_val_lbl.set_halign(gtk::Align::End);
    let brow = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let bl = gtk::Label::new(Some("Brightness"));
    bl.set_hexpand(true);
    bl.set_halign(gtk::Align::Start);
    brow.pack_start(&bl, true, true, 0);
    brow.pack_end(&bright_val_lbl, false, false, 0);
    content.pack_start(&brow, false, false, 0);

    let bright_adj = gtk::Adjustment::new(state.borrow().bright, 1.0, 100.0, 1.0, 10.0, 0.0);
    let bright_scale = gtk::Scale::new(gtk::Orientation::Horizontal, Some(&bright_adj));
    bright_scale.set_draw_value(false);
    bright_scale.set_hexpand(true);
    bright_scale.set_sensitive(!state.borrow().day_cycle);
    content.pack_start(&bright_scale, false, false, 0);

    // Wire mode toggles
    {
        let s = state.clone();
        let ws = warmth_scale.clone();
        let bs = bright_scale.clone();
        day_radio.connect_toggled(move |btn| {
            if btn.is_active() {
                s.borrow_mut().day_cycle = true;
                ws.set_sensitive(false);
                bs.set_sensitive(false);
            }
        });
    }
    {
        let s = state.clone();
        let ws = warmth_scale.clone();
        let bs = bright_scale.clone();
        const_radio.connect_toggled(move |btn| {
            if btn.is_active() {
                s.borrow_mut().day_cycle = false;
                ws.set_sensitive(true);
                bs.set_sensitive(true);
            }
        });
    }

    // Wire sliders
    {
        let s = state.clone();
        let lbl = warmth_val_lbl;
        warmth_adj.connect_value_changed(move |adj| {
            let v = adj.value() as i32;
            s.borrow_mut().warmth = adj.value();
            lbl.set_text(&format!("{} K", v));
        });
    }
    {
        let s = state.clone();
        let lbl = bright_val_lbl;
        bright_adj.connect_value_changed(move |adj| {
            let v = adj.value() as i32;
            s.borrow_mut().bright = adj.value();
            lbl.set_text(&format!("{}%", v));
        });
    }

    content.pack_start(
        &gtk::Separator::new(gtk::Orientation::Horizontal),
        false,
        false,
        2,
    );

    // Red mode row
    {
        let rm_lbl = gtk::Label::new(Some("Red mode"));
        rm_lbl.set_halign(gtk::Align::Start);
        content.pack_start(&rm_lbl, false, false, 0);

        const NAMES: [&str; 4] = ["Off", "Red", "Pure", "Amber"];
        const COLORS: [(f64, f64, f64); 4] = [
            (0.47, 0.47, 0.47),
            (0.78, 0.24, 0.22),
            (0.92, 0.13, 0.13),
            (1.0, 0.59, 0.16),
        ];

        let active = crate::runtime::current_red_mode();
        let rm_row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        rm_row.set_halign(gtk::Align::Start);

        let mut first_radio: Option<gtk::RadioButton> = None;

        for (i, (name, &color)) in NAMES.iter().zip(COLORS.iter()).enumerate() {
            let radio = match &first_radio {
                None => gtk::RadioButton::with_label(name),
                Some(r) => gtk::RadioButton::with_label_from_widget(r, name),
            };
            if first_radio.is_none() {
                first_radio = Some(radio.clone());
            }
            radio.set_active(i == active);

            let canvas = gtk::DrawingArea::new();
            canvas.set_size_request(20, 20);
            let (r, g, b) = color;
            canvas.connect_draw(move |_, cr| {
                cr.set_source_rgb(r, g, b);
                cr.arc(10.0, 10.0, 8.0, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
                gtk::glib::Propagation::Proceed
            });

            let vbox = gtk::Box::new(gtk::Orientation::Vertical, 2);
            vbox.pack_start(&canvas, false, false, 0);
            vbox.pack_start(&radio, false, false, 0);
            rm_row.pack_start(&vbox, false, false, 0);

            {
                radio.connect_toggled(move |btn| {
                    if btn.is_active() {
                        crate::runtime::request_red_mode(i);
                    }
                });
            }
        }

        content.pack_start(&rm_row, false, false, 0);
    }

    content.pack_start(
        &gtk::Separator::new(gtk::Orientation::Horizontal),
        false,
        false,
        2,
    );

    // Location row
    {
        let loc_val_lbl = gtk::Label::new(Some(&state.borrow().loc_display()));
        loc_val_lbl.style_context().add_class("lbl-muted");
        loc_val_lbl.set_halign(gtk::Align::Start);
        loc_val_lbl.set_hexpand(true);

        let change_label = if state.borrow().location_lat.is_some() {
            "Change"
        } else {
            "Set location"
        };
        let change_btn = gtk::Button::with_label(change_label);
        change_btn.style_context().add_class("link-btn");

        let loc_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let loc_hdr = gtk::Label::new(Some("Location"));
        loc_hdr.set_halign(gtk::Align::Start);
        loc_row.pack_start(&loc_hdr, false, false, 0);
        loc_row.pack_start(&loc_val_lbl, true, true, 8);
        loc_row.pack_end(&change_btn, false, false, 0);
        content.pack_start(&loc_row, false, false, 0);

        {
            let win_ref = window.downgrade();
            let s = state.clone();
            let lbl = loc_val_lbl;
            let btn = change_btn;
            btn.connect_clicked(move |b| {
                if let Some(w) = win_ref.upgrade() {
                    show_location_dialog(&w, s.clone(), lbl.clone(), b.clone());
                }
            });
        }
    }

    content.pack_start(
        &gtk::Separator::new(gtk::Orientation::Horizontal),
        false,
        false,
        4,
    );

    // Save / Cancel
    let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    btn_row.set_halign(gtk::Align::End);
    let save_btn = gtk::Button::with_label("Save");
    save_btn.style_context().add_class("action-btn");
    let cancel_btn = gtk::Button::with_label("Cancel");
    cancel_btn.style_context().add_class("flat-btn");
    btn_row.pack_end(&save_btn, false, false, 0);
    btn_row.pack_end(&cancel_btn, false, false, 0);
    content.pack_end(&btn_row, false, false, 0);

    root.pack_start(&content, true, true, 0);
    window.add(&root);
    window.show_all();

    {
        let win = window.clone();
        let s = state.clone();
        let s2 = standalone;
        save_btn.connect_clicked(move |_| {
            s.borrow().commit();
            unsafe { win.destroy() };
            if s2 {
                gtk::main_quit();
            }
        });
    }
    {
        let win = window.clone();
        let s2 = standalone;
        cancel_btn.connect_clicked(move |_| {
            unsafe { win.destroy() };
            if s2 {
                gtk::main_quit();
            }
        });
    }
    {
        let s2 = standalone;
        window.connect_delete_event(move |_, _| {
            if s2 {
                gtk::main_quit();
            }
            gtk::glib::Propagation::Proceed
        });
    }
}

// ── Location dialog ───────────────────────────────────────────────────────────
fn show_location_dialog(
    parent: &gtk::Window,
    state: Rc<RefCell<State>>,
    loc_lbl: gtk::Label,
    change_btn: gtk::Button,
) {
    let dialog = gtk::Dialog::with_buttons(
        Some("Set Location"),
        Some(parent),
        gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
        &[
            ("Set", gtk::ResponseType::Accept),
            ("Clear", gtk::ResponseType::Reject),
            ("Cancel", gtk::ResponseType::Cancel),
        ],
    );
    dialog.set_default_size(380, -1);

    let area = dialog.content_area();
    area.set_spacing(8);
    area.set_margin_start(16);
    area.set_margin_end(16);
    area.set_margin_top(12);
    area.set_margin_bottom(8);

    let hint = gtk::Label::new(Some(
        "Type your city name. Cindershift will look up sunrise and sunset times.",
    ));
    hint.set_line_wrap(true);
    hint.set_xalign(0.0);
    area.pack_start(&hint, false, false, 0);

    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("e.g. London, Tokyo, New York\u{2026}"));
    if let Some(ref city) = state.borrow().location_city {
        entry.set_text(city);
    }
    area.pack_start(&entry, false, false, 0);
    dialog.show_all();

    {
        let dlg = dialog.downgrade();
        entry.connect_activate(move |_| {
            if let Some(d) = dlg.upgrade() {
                d.response(gtk::ResponseType::Accept);
            }
        });
    }

    let resp = dialog.run();
    let text = entry.text().to_string();
    unsafe { dialog.destroy() };

    match resp {
        gtk::ResponseType::Accept => {
            let city = text.trim().to_string();
            if !city.is_empty() {
                match crate::geocode::lookup(&city) {
                    Some((lat, lon, display)) => {
                        {
                            let mut s = state.borrow_mut();
                            s.location_lat = Some(lat);
                            s.location_lon = Some(lon);
                            s.location_city = Some(display.clone());
                        }
                        loc_lbl.set_text(&display);
                        change_btn.set_label("Change");
                    }
                    None => {
                        let err = gtk::MessageDialog::new(
                            Some(parent),
                            gtk::DialogFlags::MODAL,
                            gtk::MessageType::Error,
                            gtk::ButtonsType::Close,
                            &format!(
                                "\"{city}\" not found. Check spelling and try again.",
                                city = city
                            ),
                        );
                        err.run();
                        unsafe { err.destroy() };
                    }
                }
            }
        }
        gtk::ResponseType::Reject => {
            {
                let mut s = state.borrow_mut();
                s.location_lat = None;
                s.location_lon = None;
                s.location_city = None;
            }
            loc_lbl.set_text("Not set");
            change_btn.set_label("Set location");
        }
        _ => {}
    }
}

// ── Bindings dialog ───────────────────────────────────────────────────────────
fn show_bindings_dialog(parent: &gtk::Window, state: Rc<RefCell<State>>) {
    let dialog = gtk::Dialog::with_buttons(
        Some("Bindings"),
        Some(parent),
        gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
        &[("Close", gtk::ResponseType::Close)],
    );
    dialog.set_default_size(440, -1);

    let area = dialog.content_area();
    area.set_spacing(8);
    area.set_margin_start(16);
    area.set_margin_end(16);
    area.set_margin_top(12);
    area.set_margin_bottom(8);

    let hint = gtk::Label::new(Some(
        "Click \"Set\u{2026}\" to bind a key combo. Esc cancels capture.",
    ));
    hint.set_line_wrap(true);
    hint.set_xalign(0.0);
    area.pack_start(&hint, false, false, 0);

    let grid = gtk::Grid::new();
    grid.set_row_spacing(10);
    grid.set_column_spacing(10);

    for (row, action) in Action::all().into_iter().enumerate() {
        let row = row as i32;

        let name_lbl = gtk::Label::new(Some(action.label()));
        name_lbl.set_halign(gtk::Align::Start);
        grid.attach(&name_lbl, 0, row, 1, 1);

        let current_label = state
            .borrow()
            .bindings
            .get(action)
            .map(|t| t.label())
            .unwrap_or_else(|| "Unbound".to_string());

        let key_lbl = gtk::Label::new(Some(&current_label));
        key_lbl.style_context().add_class("binding-key");
        key_lbl.set_hexpand(true);
        key_lbl.set_halign(gtk::Align::Fill);
        grid.attach(&key_lbl, 1, row, 1, 1);

        let set_btn = gtk::Button::with_label("Set\u{2026}");
        set_btn.style_context().add_class("flat-btn");
        grid.attach(&set_btn, 2, row, 1, 1);

        let clear_btn = gtk::Button::with_label("Clear");
        clear_btn.style_context().add_class("flat-btn");
        grid.attach(&clear_btn, 3, row, 1, 1);

        {
            let dlg_ref = dialog.downgrade();
            let s = state.clone();
            let lbl = key_lbl.clone();
            set_btn.connect_clicked(move |_| {
                if let Some(d) = dlg_ref.upgrade() {
                    if let Some(trigger) = capture_combo(&d) {
                        s.borrow_mut().bindings.set(action, trigger);
                        lbl.set_text(&trigger.label());
                        s.borrow().commit();
                    }
                }
            });
        }
        {
            let s = state.clone();
            let lbl = key_lbl;
            clear_btn.connect_clicked(move |_| {
                s.borrow_mut().bindings.clear(action);
                lbl.set_text("Unbound");
                s.borrow().commit();
            });
        }
    }

    area.pack_start(&grid, true, true, 0);
    dialog.show_all();
    dialog.run();
    unsafe { dialog.destroy() };
}

// ── Key combo capture dialog ──────────────────────────────────────────────────
fn capture_combo(parent: &gtk::Dialog) -> Option<Trigger> {
    let dlg = gtk::Dialog::new();
    dlg.set_title("Press a key combo");
    dlg.set_modal(true);
    if let Some(w) = parent.transient_for() {
        dlg.set_transient_for(Some(&w));
    }
    dlg.set_destroy_with_parent(true);
    dlg.set_default_size(300, -1);

    let area = dlg.content_area();
    let lbl = gtk::Label::new(Some("Press any key combo. Esc cancels."));
    lbl.set_margin_start(16);
    lbl.set_margin_end(16);
    lbl.set_margin_top(20);
    lbl.set_margin_bottom(20);
    area.pack_start(&lbl, false, false, 0);

    dlg.add_button("Cancel", gtk::ResponseType::Cancel);
    dlg.show_all();

    let captured: Rc<RefCell<Option<Trigger>>> = Rc::new(RefCell::new(None));
    let captured_ref = captured.clone();
    let dlg_weak = dlg.downgrade();

    dlg.connect_key_press_event(move |_, event| {
        let kv = event.keyval().into_glib();

        // Bare modifier keys — ignore
        const MODIFIERS: &[u32] = &[
            0xffe1, 0xffe2, // Shift_L, Shift_R
            0xffe3, 0xffe4, // Control_L, Control_R
            0xffe7, 0xffe8, // Meta_L, Meta_R
            0xffe9, 0xffea, // Alt_L, Alt_R
            0xffeb, 0xffec, // Super_L, Super_R
        ];

        if kv == 0xff1b {
            // Escape
            if let Some(d) = dlg_weak.upgrade() {
                d.response(gtk::ResponseType::Cancel);
            }
            return gtk::glib::Propagation::Stop;
        }

        if MODIFIERS.contains(&kv) {
            return gtk::glib::Propagation::Proceed;
        }

        let mods = event.state();
        let combo = KeyCombo {
            ctrl: mods.contains(gdk::ModifierType::CONTROL_MASK),
            alt: mods.contains(gdk::ModifierType::MOD1_MASK),
            shift: mods.contains(gdk::ModifierType::SHIFT_MASK),
            vk: kv,
        };
        *captured_ref.borrow_mut() = Some(Trigger::Key(combo));

        if let Some(d) = dlg_weak.upgrade() {
            d.response(gtk::ResponseType::Accept);
        }
        gtk::glib::Propagation::Stop
    });

    let resp = dlg.run();
    unsafe { dlg.destroy() };

    if resp == gtk::ResponseType::Accept {
        captured.borrow().clone()
    } else {
        None
    }
}
