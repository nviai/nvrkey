//! Keyboard shortcuts in OpenKey's encoding (`vSwitchKeyStatus`, `convertToolHotKey`).

use nvrkey_engine::keys::{char_for_key, KEY_SPACE, KEY_Z};

use crate::modifiers;

/// A shortcut: modifiers, plus a key or none (modifiers alone, triggered on release).
///
/// Bits as OpenKey stores them: the key code in the low byte (`0xFE` for none), `0x100`
/// control, `0x200` option, `0x400` command, `0x800` shift, and the key's character in the high
/// byte (for display).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hotkey(pub u32);

const NO_KEY: u32 = 0xFE;

impl Hotkey {
    /// No shortcut.
    pub const NONE: Hotkey = Hotkey(0xFE00_00FE);
    /// OpenKey's default language switch: option + Z.
    pub const DEFAULT_SWITCH: Hotkey = Hotkey(0x7A00_0206);

    /// A shortcut from its parts; `key` is a macOS key code, `None` for modifiers alone.
    pub fn new(control: bool, option: bool, command: bool, shift: bool, key: Option<u32>) -> Self {
        let mut bits = key.map_or(NO_KEY, |k| k & 0xFF);
        let display = key.and_then(char_for_key).map_or(0, |c| c as u32 & 0xFF);
        bits |= display << 24;
        for (on, bit) in [
            (control, 0x100),
            (option, 0x200),
            (command, 0x400),
            (shift, 0x800),
        ] {
            if on {
                bits |= bit;
            }
        }
        Hotkey(bits)
    }

    /// The shortcuts offered in the settings window.
    pub fn presets() -> [Hotkey; 5] {
        [
            Hotkey::new(false, true, false, false, Some(KEY_Z)),
            Hotkey::new(true, false, false, false, Some(KEY_SPACE)),
            Hotkey::new(true, false, false, true, None),
            Hotkey::new(true, true, false, false, None),
            Hotkey::new(false, false, true, true, None),
        ]
    }

    pub fn is_none(self) -> bool {
        self == Self::NONE
    }

    /// The key code, or `None` for modifiers alone.
    pub fn key(self) -> Option<u32> {
        let key = self.0 & 0xFF;
        (key != NO_KEY).then_some(key)
    }

    pub fn control(self) -> bool {
        self.0 & 0x100 != 0
    }
    pub fn option(self) -> bool {
        self.0 & 0x200 != 0
    }
    pub fn command(self) -> bool {
        self.0 & 0x400 != 0
    }
    pub fn shift(self) -> bool {
        self.0 & 0x800 != 0
    }

    /// OpenKey's `checkHotKey`: do the modifiers held (and the key, if `check_key`) match?
    pub(crate) fn matches(self, held: u32, key: u32, check_key: bool) -> bool {
        if self.is_none() {
            return false;
        }
        let pairs = [
            (self.control(), modifiers::CONTROL),
            (self.option(), modifiers::OPTION),
            (self.command(), modifiers::COMMAND),
            (self.shift(), modifiers::SHIFT),
        ];
        if pairs.iter().any(|&(want, bit)| want != (held & bit != 0)) {
            return false;
        }
        !check_key || self.0 & 0xFF == key
    }

    /// For menus: "⌃ ⇧", "⌥ Z", "⌘ ␣".
    pub fn label(self) -> String {
        if self.is_none() {
            return String::new();
        }
        let mut parts = Vec::new();
        for (on, symbol) in [
            (self.control(), "⌃"),
            (self.option(), "⌥"),
            (self.command(), "⌘"),
            (self.shift(), "⇧"),
        ] {
            if on {
                parts.push(symbol.to_owned());
            }
        }
        match self.key() {
            Some(KEY_SPACE) => parts.push("␣".to_owned()),
            Some(key) => parts.push(
                char_for_key(key).map_or(format!("#{key}"), |c| c.to_uppercase().to_string()),
            ),
            None => {}
        }
        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding() {
        assert_eq!(
            Hotkey::new(false, true, false, false, Some(KEY_Z)),
            Hotkey::DEFAULT_SWITCH
        );
        assert_eq!(Hotkey::DEFAULT_SWITCH.label(), "⌥ Z");
        let ctrl_shift = Hotkey::new(true, false, false, true, None);
        assert_eq!(ctrl_shift.key(), None);
        assert_eq!(ctrl_shift.label(), "⌃ ⇧");
        assert!(Hotkey::NONE.is_none());
        assert_eq!(Hotkey::presets()[0], Hotkey::DEFAULT_SWITCH);
    }
}
