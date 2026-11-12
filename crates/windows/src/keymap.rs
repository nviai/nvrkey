//! Windows virtual-key codes ↔ the macOS key codes the engine and driver work with, and the
//! modifier state the hook keeps (as macOS modifier bits). Pure, so it is tested on any OS.

use nvrkey_app::modifiers;
use nvrkey_engine::keys::*;

/// Windows virtual-key codes (`VK_…`), spelled out so this module builds on every OS.
pub mod vk {
    pub const BACK: u16 = 0x08;
    pub const TAB: u16 = 0x09;
    pub const CLEAR: u16 = 0x0C;
    pub const RETURN: u16 = 0x0D;
    pub const SHIFT: u16 = 0x10;
    pub const CONTROL: u16 = 0x11;
    pub const MENU: u16 = 0x12;
    pub const CAPITAL: u16 = 0x14;
    pub const ESCAPE: u16 = 0x1B;
    pub const SPACE: u16 = 0x20;
    pub const PRIOR: u16 = 0x21;
    pub const NEXT: u16 = 0x22;
    pub const END: u16 = 0x23;
    pub const HOME: u16 = 0x24;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const INSERT: u16 = 0x2D;
    pub const DELETE: u16 = 0x2E;
    pub const LWIN: u16 = 0x5B;
    pub const RWIN: u16 = 0x5C;
    pub const APPS: u16 = 0x5D;
    pub const NUMPAD0: u16 = 0x60;
    pub const MULTIPLY: u16 = 0x6A;
    pub const ADD: u16 = 0x6B;
    pub const SUBTRACT: u16 = 0x6D;
    pub const DECIMAL: u16 = 0x6E;
    pub const DIVIDE: u16 = 0x6F;
    pub const F1: u16 = 0x70;
    pub const LSHIFT: u16 = 0xA0;
    pub const RSHIFT: u16 = 0xA1;
    pub const LCONTROL: u16 = 0xA2;
    pub const RCONTROL: u16 = 0xA3;
    pub const LMENU: u16 = 0xA4;
    pub const RMENU: u16 = 0xA5;
    pub const OEM_1: u16 = 0xBA;
    pub const OEM_PLUS: u16 = 0xBB;
    pub const OEM_COMMA: u16 = 0xBC;
    pub const OEM_MINUS: u16 = 0xBD;
    pub const OEM_PERIOD: u16 = 0xBE;
    pub const OEM_2: u16 = 0xBF;
    pub const OEM_3: u16 = 0xC0;
    pub const OEM_4: u16 = 0xDB;
    pub const OEM_5: u16 = 0xDC;
    pub const OEM_6: u16 = 0xDD;
    pub const OEM_7: u16 = 0xDE;
    pub const OEM_102: u16 = 0xE2;
    /// Unassigned: sent around swallowed Alt/Win shortcuts so that releasing Alt doesn't open
    /// the menu bar, nor Win the Start menu (the "menu mask key" trick).
    pub const MASK: u16 = 0xE8;
}

/// macOS key codes (`kVK_…`) the engine doesn't name.
pub mod mac {
    pub const ISO_SECTION: u32 = 10;
    pub const RIGHT_COMMAND: u32 = 54;
    pub const COMMAND: u32 = 55;
    pub const SHIFT: u32 = 56;
    pub const CAPS_LOCK: u32 = 57;
    pub const OPTION: u32 = 58;
    pub const CONTROL: u32 = 59;
    pub const RIGHT_SHIFT: u32 = 60;
    pub const RIGHT_OPTION: u32 = 61;
    pub const RIGHT_CONTROL: u32 = 62;
    pub const KEYPAD_DECIMAL: u32 = 65;
    pub const KEYPAD_MULTIPLY: u32 = 67;
    pub const KEYPAD_PLUS: u32 = 69;
    pub const KEYPAD_CLEAR: u32 = 71;
    pub const KEYPAD_DIVIDE: u32 = 75;
    pub const KEYPAD_MINUS: u32 = 78;
    pub const HELP: u32 = 114;
    pub const HOME: u32 = 115;
    pub const PAGE_UP: u32 = 116;
    pub const FORWARD_DELETE: u32 = 117;
    pub const END: u32 = 119;
    pub const PAGE_DOWN: u32 = 121;
    /// F1…F20 in order.
    pub const F_KEYS: [u32; 20] = [
        122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90,
    ];
    /// Keypad 0…9 in order.
    pub const KEYPAD_DIGITS: [u32; 10] = [82, 83, 84, 85, 86, 87, 88, 89, 91, 92];
}

/// Keys with a fixed counterpart. Letters, digits, F-keys and the keypad digits are computed.
const TABLE: &[(u16, u32)] = &[
    (vk::BACK, KEY_DELETE),
    (vk::TAB, KEY_TAB),
    (vk::RETURN, KEY_RETURN),
    (vk::ESCAPE, KEY_ESC),
    (vk::SPACE, KEY_SPACE),
    (vk::LEFT, KEY_LEFT),
    (vk::RIGHT, KEY_RIGHT),
    (vk::UP, KEY_UP),
    (vk::DOWN, KEY_DOWN),
    (vk::HOME, mac::HOME),
    (vk::END, mac::END),
    (vk::PRIOR, mac::PAGE_UP),
    (vk::NEXT, mac::PAGE_DOWN),
    (vk::DELETE, mac::FORWARD_DELETE),
    (vk::INSERT, mac::HELP),
    (vk::CLEAR, mac::KEYPAD_CLEAR),
    (vk::MULTIPLY, mac::KEYPAD_MULTIPLY),
    (vk::ADD, mac::KEYPAD_PLUS),
    (vk::SUBTRACT, mac::KEYPAD_MINUS),
    (vk::DECIMAL, mac::KEYPAD_DECIMAL),
    (vk::DIVIDE, mac::KEYPAD_DIVIDE),
    (vk::OEM_1, KEY_SEMICOLON),
    (vk::OEM_PLUS, KEY_EQUALS),
    (vk::OEM_COMMA, KEY_COMMA),
    (vk::OEM_MINUS, KEY_MINUS),
    (vk::OEM_PERIOD, KEY_DOT),
    (vk::OEM_2, KEY_SLASH),
    (vk::OEM_3, KEY_BACKQUOTE),
    (vk::OEM_4, KEY_LEFT_BRACKET),
    (vk::OEM_5, KEY_BACK_SLASH),
    (vk::OEM_6, KEY_RIGHT_BRACKET),
    (vk::OEM_7, KEY_QUOTE),
    (vk::OEM_102, mac::ISO_SECTION),
    (vk::LSHIFT, mac::SHIFT),
    (vk::RSHIFT, mac::RIGHT_SHIFT),
    (vk::LCONTROL, mac::CONTROL),
    (vk::RCONTROL, mac::RIGHT_CONTROL),
    (vk::LMENU, mac::OPTION),
    (vk::RMENU, mac::RIGHT_OPTION),
    (vk::LWIN, mac::COMMAND),
    (vk::RWIN, mac::RIGHT_COMMAND),
    (vk::CAPITAL, mac::CAPS_LOCK),
];

const LETTERS: [u32; 26] = [
    KEY_A, KEY_B, KEY_C, KEY_D, KEY_E, KEY_F, KEY_G, KEY_H, KEY_I, KEY_J, KEY_K, KEY_L, KEY_M,
    KEY_N, KEY_O, KEY_P, KEY_Q, KEY_R, KEY_S, KEY_T, KEY_U, KEY_V, KEY_W, KEY_X, KEY_Y, KEY_Z,
];
const DIGITS: [u32; 10] = [
    KEY_0, KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_6, KEY_7, KEY_8, KEY_9,
];

/// Scan code of the right shift key (the low-level hook reports left/right shift by scan code
/// when another program injects plain `VK_SHIFT`).
const SCAN_RIGHT_SHIFT: u32 = 0x36;

/// The macOS key code for a key the low-level hook reports, `None` for keys the driver has no
/// use for (media keys, `VK_PACKET`…).
pub fn mac_key(vk: u16, scan: u32, extended: bool) -> Option<u32> {
    // the hook reports sided modifiers, except for events other programs inject
    let vk = match vk {
        vk::SHIFT if scan == SCAN_RIGHT_SHIFT => vk::RSHIFT,
        vk::SHIFT => vk::LSHIFT,
        vk::CONTROL if extended => vk::RCONTROL,
        vk::CONTROL => vk::LCONTROL,
        vk::MENU if extended => vk::RMENU,
        vk::MENU => vk::LMENU,
        _ => vk,
    };
    match vk {
        // the keypad's Enter is the extended Return
        vk::RETURN if extended => Some(KEY_ENTER),
        0x41..=0x5A => Some(LETTERS[usize::from(vk - 0x41)]),
        0x30..=0x39 => Some(DIGITS[usize::from(vk - 0x30)]),
        0x60..=0x69 => Some(mac::KEYPAD_DIGITS[usize::from(vk - vk::NUMPAD0)]),
        0x70..=0x83 => Some(mac::F_KEYS[usize::from(vk - vk::F1)]),
        _ => TABLE.iter().find(|&&(v, _)| v == vk).map(|&(_, m)| m),
    }
}

/// The virtual key to send for a macOS key code, and whether it is an extended key.
pub fn vk_for_mac(key: u32) -> Option<(u16, bool)> {
    let vk = if key == KEY_ENTER {
        vk::RETURN
    } else if let Some(i) = LETTERS.iter().position(|&k| k == key) {
        0x41 + i as u16
    } else if let Some(i) = DIGITS.iter().position(|&k| k == key) {
        0x30 + i as u16
    } else if let Some(i) = mac::KEYPAD_DIGITS.iter().position(|&k| k == key) {
        vk::NUMPAD0 + i as u16
    } else if let Some(i) = mac::F_KEYS.iter().position(|&k| k == key) {
        vk::F1 + i as u16
    } else {
        TABLE.iter().find(|&&(_, m)| m == key)?.0
    };
    Some((vk, key == KEY_ENTER || is_extended(vk)))
}

/// Keys whose scan code needs the extended prefix (`KEYEVENTF_EXTENDEDKEY`): without it,
/// Windows reads the arrows and the editing keys as the keypad's.
pub fn is_extended(vk: u16) -> bool {
    matches!(
        vk,
        vk::LEFT
            | vk::RIGHT
            | vk::UP
            | vk::DOWN
            | vk::HOME
            | vk::END
            | vk::PRIOR
            | vk::NEXT
            | vk::INSERT
            | vk::DELETE
            | vk::DIVIDE
            | vk::RCONTROL
            | vk::RMENU
            | vk::LWIN
            | vk::RWIN
            | vk::APPS
    )
}

/// Modifier bits macOS adds to a key's own events: the arrows and keypad keys carry
/// "numeric pad", the arrows, F-keys and editing keys "fn". The driver counts both as
/// "other control" keys, which end the word, as on macOS.
pub fn key_flags(key: u32) -> u32 {
    let keypad = [
        mac::KEYPAD_DECIMAL,
        mac::KEYPAD_MULTIPLY,
        mac::KEYPAD_PLUS,
        mac::KEYPAD_CLEAR,
        mac::KEYPAD_DIVIDE,
        mac::KEYPAD_MINUS,
        KEY_ENTER,
    ];
    let editing = [
        mac::HELP,
        mac::HOME,
        mac::END,
        mac::PAGE_UP,
        mac::PAGE_DOWN,
        mac::FORWARD_DELETE,
    ];
    if [KEY_LEFT, KEY_RIGHT, KEY_UP, KEY_DOWN].contains(&key) {
        modifiers::NUMERIC_PAD | modifiers::FN
    } else if keypad.contains(&key) || mac::KEYPAD_DIGITS.contains(&key) {
        modifiers::NUMERIC_PAD
    } else if editing.contains(&key) || mac::F_KEYS.contains(&key) {
        modifiers::FN
    } else {
        0
    }
}

/// Modifier keys (sided) and their bit.
const MODIFIER_KEYS: [(u32, u32); 8] = [
    (mac::SHIFT, modifiers::SHIFT),
    (mac::RIGHT_SHIFT, modifiers::SHIFT),
    (mac::CONTROL, modifiers::CONTROL),
    (mac::RIGHT_CONTROL, modifiers::CONTROL),
    (mac::OPTION, modifiers::OPTION),
    (mac::RIGHT_OPTION, modifiers::OPTION),
    (mac::COMMAND, modifiers::COMMAND),
    (mac::RIGHT_COMMAND, modifiers::COMMAND),
];

/// Whether the driver sees this key as a modifier (a `FlagsChanged` event).
pub fn is_modifier(key: u32) -> bool {
    key == mac::CAPS_LOCK || MODIFIER_KEYS.iter().any(|&(k, _)| k == key)
}

/// The modifiers held, kept from the hook's own events: the hook runs before Windows updates
/// its key state, so `GetKeyState` would lag one event behind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// One bit per entry of `MODIFIER_KEYS`, so that releasing one shift keeps the other.
    held: u8,
    caps_lock: bool,
    caps_key_down: bool,
}

impl Modifiers {
    pub fn new(caps_lock: bool) -> Self {
        Self {
            caps_lock,
            ..Self::default()
        }
    }

    /// A modifier key went down or up; whether the modifier state changed (Windows repeats
    /// modifier key-downs while they are held).
    pub fn press(&mut self, key: u32, down: bool) -> bool {
        if key == mac::CAPS_LOCK {
            // caps lock toggles on its first key-down, not on repeats nor on release
            let toggles = down && !self.caps_key_down;
            self.caps_key_down = down;
            if toggles {
                self.caps_lock = !self.caps_lock;
            }
            return toggles;
        }
        let Some(i) = MODIFIER_KEYS.iter().position(|&(k, _)| k == key) else {
            return false;
        };
        let before = self.held;
        if down {
            self.held |= 1 << i;
        } else {
            self.held &= !(1 << i);
        }
        self.held != before
    }

    /// Forget the modifiers `is_down` says are up: their release can be missed (a secure
    /// desktop, a hook timeout…), and a stuck modifier would stop all transformations.
    pub fn forget_released(&mut self, is_down: impl Fn(u32) -> bool) {
        for (i, &(key, _)) in MODIFIER_KEYS.iter().enumerate() {
            if self.held & (1 << i) != 0 && !is_down(key) {
                self.held &= !(1 << i);
            }
        }
    }

    /// The state as macOS modifier bits.
    pub fn bits(&self) -> u32 {
        let mut bits = if self.caps_lock {
            modifiers::CAPS_LOCK
        } else {
            0
        };
        for (i, &(_, bit)) in MODIFIER_KEYS.iter().enumerate() {
            if self.held & (1 << i) != 0 {
                bits |= bit;
            }
        }
        bits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_digits_and_punctuation() {
        assert_eq!(mac_key(b'A' as u16, 0x1E, false), Some(KEY_A));
        assert_eq!(mac_key(b'Z' as u16, 0x2C, false), Some(KEY_Z));
        assert_eq!(mac_key(b'0' as u16, 0x0B, false), Some(KEY_0));
        assert_eq!(mac_key(b'9' as u16, 0x0A, false), Some(KEY_9));
        assert_eq!(mac_key(vk::OEM_4, 0x1A, false), Some(KEY_LEFT_BRACKET));
        assert_eq!(mac_key(vk::OEM_6, 0x1B, false), Some(KEY_RIGHT_BRACKET));
        assert_eq!(mac_key(vk::OEM_7, 0x28, false), Some(KEY_QUOTE));
        assert_eq!(mac_key(vk::BACK, 0x0E, false), Some(KEY_DELETE));
        assert_eq!(mac_key(vk::SPACE, 0x39, false), Some(KEY_SPACE));
        assert_eq!(mac_key(0xAF, 0, false), None, "volume up");
        assert_eq!(mac_key(0xE7, 0, false), None, "VK_PACKET");
    }

    #[test]
    fn return_and_enter() {
        assert_eq!(mac_key(vk::RETURN, 0x1C, false), Some(KEY_RETURN));
        assert_eq!(mac_key(vk::RETURN, 0x1C, true), Some(KEY_ENTER));
        assert_eq!(vk_for_mac(KEY_RETURN), Some((vk::RETURN, false)));
        assert_eq!(vk_for_mac(KEY_ENTER), Some((vk::RETURN, true)));
    }

    #[test]
    fn sided_modifiers() {
        assert_eq!(mac_key(vk::LSHIFT, 0x2A, false), Some(mac::SHIFT));
        assert_eq!(mac_key(vk::SHIFT, 0x36, false), Some(mac::RIGHT_SHIFT));
        assert_eq!(mac_key(vk::CONTROL, 0x1D, true), Some(mac::RIGHT_CONTROL));
        assert_eq!(mac_key(vk::MENU, 0x38, false), Some(mac::OPTION));
        assert_eq!(mac_key(vk::LWIN, 0x5B, true), Some(mac::COMMAND));
        assert!(is_modifier(mac::CAPS_LOCK));
        assert!(is_modifier(mac::RIGHT_OPTION));
        assert!(!is_modifier(KEY_A));
    }

    #[test]
    fn round_trip() {
        let mut vks: Vec<u16> = (0x30..=0x39)
            .chain(0x41..=0x5A)
            .chain(0x60..=0x69)
            .chain(0x70..=0x83)
            .collect();
        vks.extend(TABLE.iter().map(|&(v, _)| v));
        for vk in vks {
            let key = mac_key(vk, 0, false).expect("mapped");
            assert_eq!(vk_for_mac(key).map(|(v, _)| v), Some(vk), "vk {vk:#x}");
        }
        assert_eq!(vk_for_mac(KEY_LEFT), Some((vk::LEFT, true)));
        assert_eq!(vk_for_mac(KEY_DELETE), Some((vk::BACK, false)));
        assert_eq!(vk_for_mac(0x7F), None);
    }

    #[test]
    fn mac_flags() {
        let other = modifiers::OTHER_CONTROL;
        assert_ne!(key_flags(KEY_LEFT) & other, 0);
        assert_ne!(key_flags(mac::F_KEYS[0]) & other, 0);
        assert_ne!(key_flags(mac::HOME) & other, 0);
        assert_eq!(key_flags(mac::KEYPAD_DIGITS[0]), modifiers::NUMERIC_PAD);
        assert_eq!(key_flags(KEY_A), 0);
        assert_eq!(key_flags(KEY_SPACE), 0);
        assert_eq!(key_flags(KEY_DELETE), 0);
    }

    #[test]
    fn modifier_state() {
        let mut m = Modifiers::new(false);
        assert!(m.press(mac::CONTROL, true));
        assert!(!m.press(mac::CONTROL, true), "repeat");
        assert!(m.press(mac::SHIFT, true));
        assert_eq!(m.bits(), modifiers::CONTROL | modifiers::SHIFT);
        // both shifts: releasing one keeps shift
        assert!(m.press(mac::RIGHT_SHIFT, true));
        assert!(m.press(mac::SHIFT, false));
        assert_eq!(m.bits(), modifiers::CONTROL | modifiers::SHIFT);
        assert!(m.press(mac::RIGHT_SHIFT, false));
        assert!(m.press(mac::CONTROL, false));
        assert_eq!(m.bits(), 0);
        assert!(!m.press(mac::CONTROL, false));
    }

    #[test]
    fn caps_lock_toggles_once_per_press() {
        let mut m = Modifiers::new(false);
        assert!(m.press(mac::CAPS_LOCK, true));
        assert!(!m.press(mac::CAPS_LOCK, true), "repeat");
        assert!(!m.press(mac::CAPS_LOCK, false));
        assert_eq!(m.bits(), modifiers::CAPS_LOCK);
        assert!(m.press(mac::CAPS_LOCK, true));
        assert!(!m.press(mac::CAPS_LOCK, false));
        assert_eq!(m.bits(), 0);
        assert_eq!(Modifiers::new(true).bits(), modifiers::CAPS_LOCK);
    }

    #[test]
    fn forgets_missed_releases() {
        let mut m = Modifiers::new(true);
        m.press(mac::OPTION, true);
        m.press(mac::COMMAND, true);
        m.forget_released(|key| key == mac::COMMAND);
        assert_eq!(m.bits(), modifiers::CAPS_LOCK | modifiers::COMMAND);
    }
}
