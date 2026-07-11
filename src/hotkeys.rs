//! What the user can bind keys (or mouse buttons) to, and what counts as a trigger.
//!
//! Cindershift lets you rebind every action to any keyboard combo or mouse
//! side button. This file defines the shape of a binding so the settings
//! window, the config file, and the runtime can all talk about them the
//! same way. Global listening is handled by `RegisterHotKey` (keyboard) and
//! `WH_MOUSE_LL` (mouse), both wired up in the runtime.

/// A single thing the user can trigger.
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
    /// The modifier flags `RegisterHotKey` wants (MOD_ALT/CONTROL/SHIFT).
    pub fn register_modifiers(self) -> u32 {
        const MOD_ALT: u32 = 0x0001;
        const MOD_CONTROL: u32 = 0x0002;
        const MOD_SHIFT: u32 = 0x0004;
        let mut m = 0;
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

/// A mouse button that can trigger an action. Only the extra / side buttons are
/// supported since the left and right buttons are too fundamental to rebind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    /// The scroll wheel click.
    Middle,
    /// The first extra button (Back / side button 1).
    X1,
    /// The second extra button (Forward / side button 2).
    X2,
}

impl MouseButton {
    /// A stable short id used in the config file.
    pub fn id(self) -> &'static str {
        match self {
            MouseButton::Middle => "middle",
            MouseButton::X1 => "x1",
            MouseButton::X2 => "x2",
        }
    }

    /// Parse from the config id.
    pub fn from_id(id: &str) -> Option<MouseButton> {
        match id {
            "middle" => Some(MouseButton::Middle),
            "x1" => Some(MouseButton::X1),
            "x2" => Some(MouseButton::X2),
            _ => None,
        }
    }

    /// A readable label for the bindings panel.
    pub fn label(self) -> &'static str {
        match self {
            MouseButton::Middle => "Middle click",
            MouseButton::X1 => "Side button 1 (Back)",
            MouseButton::X2 => "Side button 2 (Fwd)",
        }
    }

    /// The numeric code used internally: Middle=3, X1=1, X2=2. These match the
    /// values the runtime posts via WM_APP_MOUSE_BUTTON. The inverse of
    /// `from_code`; kept as the documented source of that mapping and exercised
    /// by the round-trip test.
    #[allow(dead_code)]
    pub fn code(self) -> u32 {
        match self {
            MouseButton::X1 => 1,
            MouseButton::X2 => 2,
            MouseButton::Middle => 3,
        }
    }

    /// Recover a `MouseButton` from the code posted by the mouse hook.
    pub fn from_code(code: u32) -> Option<MouseButton> {
        match code {
            1 => Some(MouseButton::X1),
            2 => Some(MouseButton::X2),
            3 => Some(MouseButton::Middle),
            _ => None,
        }
    }
}

/// Something that fires an action: a keyboard combo or a mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Key(KeyCombo),
    Mouse(MouseButton),
}

impl Trigger {
    /// A readable label for the bindings panel.
    pub fn label(self) -> String {
        match self {
            Trigger::Key(c) => c.label(),
            Trigger::Mouse(b) => b.label().to_string(),
        }
    }
}

/// The user's chosen trigger for each action. Only bound actions appear; an
/// action with no entry is unbound and does nothing.
#[derive(Clone, Debug)]
pub struct Bindings {
    entries: Vec<(Action, Trigger)>,
}

impl Bindings {
    pub fn empty() -> Self {
        Bindings {
            entries: Vec::new(),
        }
    }

    /// The trigger bound to an action, if any.
    pub fn get(&self, action: Action) -> Option<Trigger> {
        self.entries
            .iter()
            .find(|(a, _)| *a == action)
            .map(|(_, t)| *t)
    }

    /// Bind an action to a trigger, replacing any existing binding for it.
    pub fn set(&mut self, action: Action, trigger: Trigger) {
        self.clear(action);
        self.entries.push((action, trigger));
    }

    /// Remove an action's binding.
    pub fn clear(&mut self, action: Action) {
        self.entries.retain(|(a, _)| *a != action);
    }

    /// All bound (action, trigger) pairs, for registering hotkeys and saving.
    pub fn entries(&self) -> &[(Action, Trigger)] {
        &self.entries
    }

    /// The action, other than `except`, already bound to `trigger`, if any. Used
    /// by the bindings panel to catch a duplicate before it is assigned, since two
    /// actions on the same key or button would collide (the OS refuses to register
    /// the same global hotkey twice, and one mouse button can only do one thing).
    pub fn action_using(&self, trigger: Trigger, except: Action) -> Option<Action> {
        self.entries
            .iter()
            .find(|(a, t)| *a != except && *t == trigger)
            .map(|(a, _)| *a)
    }
}

impl Default for Bindings {
    fn default() -> Self {
        const VK_R: u32 = 0x52;
        const VK_UP: u32 = 0x26;
        const VK_DOWN: u32 = 0x28;
        let mut b = Bindings::empty();
        b.set(
            Action::ToggleRedMode,
            Trigger::Key(KeyCombo {
                ctrl: true,
                alt: true,
                shift: false,
                vk: VK_R,
            }),
        );
        b.set(
            Action::BrightnessUp,
            Trigger::Key(KeyCombo {
                ctrl: true,
                alt: true,
                shift: false,
                vk: VK_UP,
            }),
        );
        b.set(
            Action::BrightnessDown,
            Trigger::Key(KeyCombo {
                ctrl: true,
                alt: true,
                shift: false,
                vk: VK_DOWN,
            }),
        );
        b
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
        0x30..=0x39 => ((b'0' + (vk - 0x30) as u8) as char).to_string(),
        0x41..=0x5A => ((b'A' + (vk - 0x41) as u8) as char).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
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
        let t = Trigger::Key(KeyCombo {
            ctrl: true,
            alt: false,
            shift: false,
            vk: 0x41,
        });
        b.set(Action::BrightnessUp, t);
        assert_eq!(b.get(Action::BrightnessUp), Some(t));
        assert_eq!(b.get(Action::BrightnessDown), None);
    }

    #[test]
    fn bindings_set_replaces_existing() {
        let mut b = Bindings::empty();
        let t1 = Trigger::Key(KeyCombo {
            ctrl: true,
            alt: false,
            shift: false,
            vk: 0x41,
        });
        let t2 = Trigger::Mouse(MouseButton::X1);
        b.set(Action::ToggleRedMode, t1);
        b.set(Action::ToggleRedMode, t2);
        assert_eq!(b.get(Action::ToggleRedMode), Some(t2));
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

    #[test]
    fn mouse_button_round_trips() {
        for btn in [MouseButton::Middle, MouseButton::X1, MouseButton::X2] {
            assert_eq!(MouseButton::from_id(btn.id()), Some(btn));
            assert_eq!(MouseButton::from_code(btn.code()), Some(btn));
        }
    }

    #[test]
    fn trigger_label_mouse() {
        assert_eq!(
            Trigger::Mouse(MouseButton::X1).label(),
            "Side button 1 (Back)"
        );
    }

    #[test]
    fn action_using_finds_a_conflicting_action() {
        let combo = Trigger::Key(KeyCombo {
            ctrl: true,
            alt: true,
            shift: false,
            vk: 0x52,
        });
        let mut b = Bindings::empty();
        b.set(Action::ToggleRedMode, combo);
        // The same combo is used by ToggleRedMode; a different action sees it.
        assert_eq!(
            b.action_using(combo, Action::BrightnessUp),
            Some(Action::ToggleRedMode)
        );
        // Excluding the action that owns it reports no conflict.
        assert_eq!(b.action_using(combo, Action::ToggleRedMode), None);
    }

    #[test]
    fn action_using_ignores_unrelated_triggers() {
        let btn = Trigger::Mouse(MouseButton::X1);
        let other = Trigger::Mouse(MouseButton::X2);
        let mut b = Bindings::empty();
        b.set(Action::WarmerNow, btn);
        // A different button is not a conflict.
        assert_eq!(b.action_using(other, Action::CoolerNow), None);
    }
}
