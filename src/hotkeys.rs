//! What the user can bind keys to, and what counts as a key.
//!
//! Cindershift lets you bind actions to just about anything, including the extra
//! buttons on a mouse. The actual global listening is handled per operating
//! system and gets wired up in a later pass. This file defines the shape of a
//! binding so the rest of the app can talk about them cleanly.

/// A single thing the user can trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    BrightnessUp,
    BrightnessDown,
    WarmerNow,
    CoolerNow,
    ToggleRedMode,
}

/// Something the user can press. A keyboard key is held by its name so any key
/// can be bound. A mouse button is held by its number, where 3 and up are the
/// extra side buttons.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trigger {
    Key(String),
    MouseButton(u8),
}

/// The user's chosen trigger for each action.
#[derive(Clone, Debug)]
pub struct Bindings {
    pub entries: Vec<(Trigger, Action)>,
}

impl Default for Bindings {
    fn default() -> Self {
        Bindings {
            entries: vec![
                (Trigger::MouseButton(4), Action::BrightnessUp),
                (Trigger::MouseButton(3), Action::BrightnessDown),
                (Trigger::Key("F9".to_string()), Action::ToggleRedMode),
            ],
        }
    }
}
