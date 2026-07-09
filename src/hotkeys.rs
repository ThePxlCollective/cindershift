//! What the user can bind keys to, and what counts as a key.
//!
//! Cindershift lets you rebind every action to any keyboard combo. This file
//! defines the shape of a binding (an action plus the key combo that triggers it)
//! so the settings window, the config file, and the runtime can all talk about
//! them the same way. The global listening itself is Windows' `RegisterHotKey`,
//! wired up in the runtime. Mouse-button triggers are a later pass.

/// A single thing the user can trigger with a key combo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ToggleRedMode,
    BrightnessUp,
    BrightnessDown,
    WarmerNow,
    CoolerNow,
}

impl Action {
    /// Every action, in the order they are shown in the bindings panel.
    pub fn all() -> [Action; 5] {
        [
            Action::ToggleRedMode,
            Action::BrightnessUp,
            Action::BrightnessDown,
            Action::WarmerNow,
            Action::CoolerNow,
        ]
    }

    /// A stable short id used as the key in the config file.
    pub fn id(self) -> &'static str {
        match self {
            Action::ToggleRedMode => "toggle_red",
            Action::BrightnessUp => "brighter",
            Action::BrightnessDown => "dimmer",
            Action::WarmerNow => "warmer",
            Action::CoolerNow => "cooler",
        }
    }

    /// Parse the config id back into an action.
    pub fn from_id(id: &str) -> Option<Action> {
        Action::all().into_iter().find(|a| a.id() == id)
    }

    /// The human label shown in the bindings panel.
    pub fn label(self) -> &'static str {
        match self {
            Action::ToggleRedMode => "Red mode",
            Action::BrightnessUp => "Brighter",
            Action::BrightnessDown => "Dimmer",
            Action::WarmerNow => "Warmer",
            Action::CoolerNow => "Cooler",
        }
    }
}

/// A keyboard combo: any number of Ctrl / Alt / Shift plus one main key, held by
/// its Windows virtual-key code so any key can be bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyCombo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub vk: u32,
}

impl KeyCombo {
    /// The modifier flags `RegisterHotKey` wants (MOD_ALT/CONTROL/SHIFT), plus
    /// MOD_NOREPEAT so a held combo fires once rather than spamming.
    pub fn register_modifiers(self) -> u32 {
        const MOD_ALT: u32 = 0x0001;
        const MOD_CONTROL: u32 = 0x0002;
        const MOD_SHIFT: u32 = 0x0004;
        const MOD_NOREPEAT: u32 = 0x4000;
        let mut m = MOD_NOREPEAT;
        if self.alt {
            m |= MOD_ALT;
        }
        if self.ctrl {
            m |= MOD_CONTROL;
        }
        if self.shift {
            m |= MOD_SHIFT;
        }
        m
    }

    /// A readable label like "Ctrl+Alt+R" for the bindings panel.
    pub fn label(self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push_str("Ctrl+");
        }
        if self.alt {
            s.push_str("Alt+");
        }
        if self.shift {
            s.push_str("Shift+");
        }
        s.push_str(&vk_label(self.vk));
        s
    }
}

/// The user's chosen combo for each action. Only bound actions appear; an action
/// with no entry is unbound and does nothing.
#[derive(Clone, Debug)]
pub struct Bindings {
    entries: Vec<(Action, KeyCombo)>,
}

impl Bindings {
    pub fn empty() -> Self {
        Bindings {
            entries: Vec::new(),
        }
    }

    /// The combo bound to an action, if any.
    pub fn get(&self, action: Action) -> Option<KeyCombo> {
        self.entries
            .iter()
            .find(|(a, _)| *a == action)
            .map(|(_, c)| *c)
    }

    /// Bind an action to a combo, replacing any existing binding for it.
    pub fn set(&mut self, action: Action, combo: KeyCombo) {
        self.clear(action);
        self.entries.push((action, combo));
    }

    /// Remove an action's binding.
    pub fn clear(&mut self, action: Action) {
        self.entries.retain(|(a, _)| *a != action);
    }

    /// All bound (action, combo) pairs, for registering and saving.
    pub fn entries(&self) -> &[(Action, KeyCombo)] {
        &self.entries
    }
}

impl Default for Bindings {
    fn default() -> Self {
        // The shortcuts Cindershift has always shipped with, now rebindable.
        const VK_R: u32 = 0x52;
        const VK_UP: u32 = 0x26;
        const VK_DOWN: u32 = 0x28;
        let mut b = Bindings::empty();
        b.set(
            Action::ToggleRedMode,
            KeyCombo {
                ctrl: true,
                alt: true,
                shift: false,
                vk: VK_R,
            },
        );
        b.set(
            Action::BrightnessUp,
            KeyCombo {
                ctrl: true,
                alt: true,
                shift: false,
                vk: VK_UP,
            },
        );
        b.set(
            Action::BrightnessDown,
            KeyCombo {
                ctrl: true,
                alt: true,
                shift: false,
                vk: VK_DOWN,
            },
        );
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_id_round_trips() {
        for action in Action::all() {
            assert_eq!(Action::from_id(action.id()), Some(action));
        }
    }

    #[test]
    fn unknown_action_id_returns_none() {
        assert_eq!(Action::from_id("not_an_action"), None);
    }

    #[test]
    fn bindings_set_and_get() {
        let mut b = Bindings::empty();
        let combo = KeyCombo {
            ctrl: true,
            alt: false,
            shift: false,
            vk: 0x41,
        };
        b.set(Action::BrightnessUp, combo);
        assert_eq!(b.get(Action::BrightnessUp), Some(combo));
        assert_eq!(b.get(Action::BrightnessDown), None);
    }

    #[test]
    fn bindings_set_replaces_existing() {
        let mut b = Bindings::empty();
        let combo1 = KeyCombo {
            ctrl: true,
            alt: false,
            shift: false,
            vk: 0x41,
        };
        let combo2 = KeyCombo {
            ctrl: false,
            alt: true,
            shift: false,
            vk: 0x42,
        };
        b.set(Action::ToggleRedMode, combo1);
        b.set(Action::ToggleRedMode, combo2);
        assert_eq!(b.get(Action::ToggleRedMode), Some(combo2));
        assert_eq!(b.entries().len(), 1);
    }

    #[test]
    fn bindings_clear_removes_binding() {
        let mut b = Bindings::default();
        assert!(b.get(Action::ToggleRedMode).is_some());
        b.clear(Action::ToggleRedMode);
        assert_eq!(b.get(Action::ToggleRedMode), None);
    }

    #[test]
    fn key_combo_label_formats_modifiers() {
        let combo = KeyCombo {
            ctrl: true,
            alt: true,
            shift: false,
            vk: 0x52,
        };
        assert_eq!(combo.label(), "Ctrl+Alt+R");
    }

    #[test]
    fn key_combo_label_includes_shift() {
        let combo = KeyCombo {
            ctrl: false,
            alt: false,
            shift: true,
            vk: 0x46,
        };
        assert_eq!(combo.label(), "Shift+F");
    }
}

/// A readable name for a Windows virtual-key code, for showing a combo.
pub fn vk_label(vk: u32) -> String {
    match vk {
        0x08 => "Backspace".into(),
        0x09 => "Tab".into(),
        0x0D => "Enter".into(),
        0x1B => "Esc".into(),
        0x20 => "Space".into(),
        0x21 => "PgUp".into(),
        0x22 => "PgDn".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x30..=0x39 => ((b'0' + (vk - 0x30) as u8) as char).to_string(), // 0-9
        0x41..=0x5A => ((b'A' + (vk - 0x41) as u8) as char).to_string(), // A-Z
        0x70..=0x87 => format!("F{}", vk - 0x6F),                        // F1-F24
        0xBA => ";".into(),
        0xBB => "=".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xC0 => "`".into(),
        0xDB => "[".into(),
        0xDC => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        other => format!("Key {:#04X}", other),
    }
}
