//! IBus key events (X keysyms, evdev key codes, IBus modifier states) ↔ the driver's macOS key
//! codes and modifier bits.
//!
//! Keys are read by their keysym, the character the current layout types, so this layer always
//! behaves like macOS with "layout compatibility" on. Our component asks IBus for the `us` layout,
//! where the two agree anyway.

use nvrkey_app::{modifiers as mac, Event};
use nvrkey_engine::keys::*;

/// IBus modifier state bits (`IBusModifierType`, `ibustypes.h`).
pub mod state {
    pub const SHIFT: u32 = 1 << 0;
    pub const LOCK: u32 = 1 << 1;
    pub const CONTROL: u32 = 1 << 2;
    /// Usually Alt.
    pub const MOD1: u32 = 1 << 3;
    /// Usually Super.
    pub const MOD4: u32 = 1 << 6;
    /// `IBUS_FORWARD_MASK`, also `IBUS_IGNORED_MASK`: the daemon sets it on forwarded keys.
    pub const FORWARD: u32 = 1 << 25;
    pub const SUPER: u32 = 1 << 26;
    pub const META: u32 = 1 << 28;
    pub const RELEASE: u32 = 1 << 30;
}

/// X keysyms used by name (`ibuskeysyms.h`).
pub mod keysym {
    pub const BACKSPACE: u32 = 0xff08;
    pub const TAB: u32 = 0xff09;
    pub const RETURN: u32 = 0xff0d;
    pub const LEFT: u32 = 0xff51;
    pub const ISO_LEFT_TAB: u32 = 0xfe20;
    /// Keysyms for Unicode characters outside Latin-1 are this plus the code point.
    pub const UNICODE_OFFSET: u32 = 0x0100_0000;
}

/// evdev key codes (`linux/input-event-codes.h`): IBus passes `X keycode - 8`.
pub mod evdev {
    pub const BACKSPACE: u32 = 14;
    pub const LEFT: u32 = 105;
}

const FN_KEY: u32 = mac::FN;
const ARROW: u32 = mac::NUMERIC_PAD | mac::FN;
const PAD: u32 = mac::NUMERIC_PAD;

/// Keys that don't type a character: macOS key code, keysym, evdev code, and the modifier bits
/// macOS adds for them (it flags arrows as keypad + fn keys, Home/End/F-keys as fn keys).
const SPECIAL_KEYS: &[(u32, u32, u32, u32)] = &[
    (KEY_DELETE, keysym::BACKSPACE, evdev::BACKSPACE, 0),
    (KEY_TAB, keysym::TAB, 15, 0),
    (KEY_RETURN, keysym::RETURN, 28, 0),
    (KEY_ENTER, 0xff8d, 96, PAD),
    (KEY_ESC, 0xff1b, 1, 0),
    (KEY_LEFT, keysym::LEFT, evdev::LEFT, ARROW),
    (KEY_RIGHT, 0xff53, 106, ARROW),
    (KEY_UP, 0xff52, 103, ARROW),
    (KEY_DOWN, 0xff54, 108, ARROW),
    (115, 0xff50, 102, FN_KEY), // Home
    (119, 0xff57, 107, FN_KEY), // End
    (116, 0xff55, 104, FN_KEY), // Page Up
    (121, 0xff56, 109, FN_KEY), // Page Down
    (117, 0xffff, 111, FN_KEY), // Delete (forward)
    (114, 0xff63, 110, FN_KEY), // Insert, macOS's Help key
    (122, 0xffbe, 59, FN_KEY),  // F1
    (120, 0xffbf, 60, FN_KEY),
    (99, 0xffc0, 61, FN_KEY),
    (118, 0xffc1, 62, FN_KEY),
    (96, 0xffc2, 63, FN_KEY),
    (97, 0xffc3, 64, FN_KEY),
    (98, 0xffc4, 65, FN_KEY),
    (100, 0xffc5, 66, FN_KEY),
    (101, 0xffc6, 67, FN_KEY),
    (109, 0xffc7, 68, FN_KEY),
    (103, 0xffc8, 87, FN_KEY),
    (111, 0xffc9, 88, FN_KEY), // F12
    (82, 0xffb0, 82, PAD),     // keypad 0
    (83, 0xffb1, 79, PAD),
    (84, 0xffb2, 80, PAD),
    (85, 0xffb3, 81, PAD),
    (86, 0xffb4, 75, PAD),
    (87, 0xffb5, 76, PAD),
    (88, 0xffb6, 77, PAD),
    (89, 0xffb7, 71, PAD),
    (91, 0xffb8, 72, PAD),
    (92, 0xffb9, 73, PAD),  // keypad 9
    (65, 0xffae, 83, PAD),  // keypad .
    (67, 0xffaa, 55, PAD),  // keypad *
    (69, 0xffab, 78, PAD),  // keypad +
    (78, 0xffad, 74, PAD),  // keypad -
    (75, 0xffaf, 98, PAD),  // keypad /
    (81, 0xffbd, 117, PAD), // keypad =
];

/// evdev codes of the keys that type characters on a US keyboard, by macOS key code.
const CHARACTER_KEYS: &[(u32, u32)] = &[
    (KEY_A, 30),
    (KEY_B, 48),
    (KEY_C, 46),
    (KEY_D, 32),
    (KEY_E, 18),
    (KEY_F, 33),
    (KEY_G, 34),
    (KEY_H, 35),
    (KEY_I, 23),
    (KEY_J, 36),
    (KEY_K, 37),
    (KEY_L, 38),
    (KEY_M, 50),
    (KEY_N, 49),
    (KEY_O, 24),
    (KEY_P, 25),
    (KEY_Q, 16),
    (KEY_R, 19),
    (KEY_S, 31),
    (KEY_T, 20),
    (KEY_U, 22),
    (KEY_V, 47),
    (KEY_W, 17),
    (KEY_X, 45),
    (KEY_Y, 21),
    (KEY_Z, 44),
    (KEY_1, 2),
    (KEY_2, 3),
    (KEY_3, 4),
    (KEY_4, 5),
    (KEY_5, 6),
    (KEY_6, 7),
    (KEY_7, 8),
    (KEY_8, 9),
    (KEY_9, 10),
    (KEY_0, 11),
    (KEY_MINUS, 12),
    (KEY_EQUALS, 13),
    (KEY_LEFT_BRACKET, 26),
    (KEY_RIGHT_BRACKET, 27),
    (KEY_SEMICOLON, 39),
    (KEY_QUOTE, 40),
    (KEY_BACKQUOTE, 41),
    (KEY_BACK_SLASH, 43),
    (KEY_COMMA, 51),
    (KEY_DOT, 52),
    (KEY_SLASH, 53),
    (KEY_SPACE, 57),
];

/// Modifier keys: keysym, macOS key code, macOS modifier bit.
const MODIFIER_KEYS: &[(u32, u32, u32)] = &[
    (0xffe1, 56, mac::SHIFT),   // Shift_L
    (0xffe2, 60, mac::SHIFT),   // Shift_R
    (0xffe3, 59, mac::CONTROL), // Control_L
    (0xffe4, 62, mac::CONTROL), // Control_R
    (0xffe7, 58, mac::OPTION),  // Meta_L (Alt with Shift on many layouts)
    (0xffe8, 61, mac::OPTION),  // Meta_R
    (0xffe9, 58, mac::OPTION),  // Alt_L
    (0xffea, 61, mac::OPTION),  // Alt_R
    (0xffeb, 55, mac::COMMAND), // Super_L
    (0xffec, 54, mac::COMMAND), // Super_R
];

/// macOS modifier bits for an IBus state: Alt is Option, Super is Command.
pub fn modifiers(ibus_state: u32) -> u32 {
    let pairs = [
        (state::SHIFT, mac::SHIFT),
        (state::LOCK, mac::CAPS_LOCK),
        (state::CONTROL, mac::CONTROL),
        (state::MOD1 | state::META, mac::OPTION),
        (state::MOD4 | state::SUPER, mac::COMMAND),
    ];
    pairs
        .iter()
        .filter(|(ibus, _)| ibus_state & ibus != 0)
        .fold(0, |bits, (_, m)| bits | m)
}

/// The driver's event for an IBus key event, or `None` for keys it doesn't know (dead keys,
/// characters of other layouts, Caps Lock, AltGr…).
pub fn event(keyval: u32, ibus_state: u32) -> Option<Event> {
    let release = ibus_state & state::RELEASE != 0;
    let held = modifiers(ibus_state);
    // X reports the state before the event: add the modifier pressed, remove the one released.
    if let Some(&(_, key, bit)) = MODIFIER_KEYS.iter().find(|(k, ..)| *k == keyval) {
        let modifiers = if release { held & !bit } else { held | bit };
        return Some(Event::FlagsChanged { key, modifiers });
    }
    let (key, extra) = mac_key(keyval)?;
    let modifiers = held | extra;
    Some(if release {
        Event::KeyUp { key, modifiers }
    } else {
        Event::KeyDown { key, modifiers }
    })
}

/// The macOS key code for a keysym, and the modifier bits macOS adds for that key.
fn mac_key(keyval: u32) -> Option<(u32, u32)> {
    if keyval == keysym::ISO_LEFT_TAB {
        return Some((KEY_TAB, 0));
    }
    if let Some(&(key, _, _, extra)) = SPECIAL_KEYS.iter().find(|(_, k, ..)| *k == keyval) {
        return Some((key, extra));
    }
    let ch = char::from_u32(keyval).filter(|c| (' '..='~').contains(c))?;
    key_for_char(ch).map(|key| (key & CHAR_MASK, 0))
}

/// A key event to forward: keyval, evdev code, IBus state.
pub type KeyEvent = (u32, u32, u32);

/// The press of a macOS key, with shift or without; `None` if we don't know its keysym.
pub fn press_for_key(key: u32, shift: bool) -> Option<KeyEvent> {
    let shift_state = if shift { state::SHIFT } else { 0 };
    if let Some(&(_, keyval, code, _)) = SPECIAL_KEYS.iter().find(|(k, ..)| *k == key) {
        return Some((keyval, code, shift_state));
    }
    let ch = char_for_key(key | if shift { CAPS_MASK } else { 0 })?;
    Some((ch as u32, evdev_code(key), shift_state))
}

/// The press that types `ch`: its US key when there is one, else its Unicode keysym (GTK's IBus
/// module commits the character of a forwarded keysym, `ibus_im_context_commit_event`).
pub fn press_for_char(ch: char) -> KeyEvent {
    match ch {
        '\n' => return (keysym::RETURN, 28, 0),
        '\t' => return (keysym::TAB, 15, 0),
        _ => {}
    }
    if let Some(key) = key_for_char(ch) {
        let shift = if key & CAPS_MASK != 0 {
            state::SHIFT
        } else {
            0
        };
        return (ch as u32, evdev_code(key & CHAR_MASK), shift);
    }
    let code = ch as u32;
    // Latin-1 keysyms are the code points themselves
    let keyval = if (0xa0..=0xff).contains(&code) {
        code
    } else {
        keysym::UNICODE_OFFSET + code
    };
    (keyval, 0, 0)
}

fn evdev_code(key: u32) -> u32 {
    CHARACTER_KEYS
        .iter()
        .find(|(k, _)| *k == key)
        .map_or(0, |(_, code)| *code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn down(key: u32, modifiers: u32) -> Option<Event> {
        Some(Event::KeyDown { key, modifiers })
    }

    #[test]
    fn letters_and_symbols() {
        assert_eq!(event('a' as u32, 0), down(KEY_A, 0));
        // shift + a gives the keysym A; the key is still A, the case is in the modifiers
        assert_eq!(event('A' as u32, state::SHIFT), down(KEY_A, mac::SHIFT));
        assert_eq!(event('A' as u32, state::LOCK), down(KEY_A, mac::CAPS_LOCK));
        assert_eq!(event('!' as u32, state::SHIFT), down(KEY_1, mac::SHIFT));
        assert_eq!(event('[' as u32, 0), down(KEY_LEFT_BRACKET, 0));
        assert_eq!(event(' ' as u32, 0), down(KEY_SPACE, 0));
        assert_eq!(
            event('z' as u32, state::MOD1),
            down(KEY_Z, mac::OPTION),
            "Alt is Option"
        );
        assert_eq!(
            event('c' as u32, state::CONTROL | state::RELEASE),
            Some(Event::KeyUp {
                key: KEY_C,
                modifiers: mac::CONTROL
            })
        );
        // é on a French layout, a dead key
        assert_eq!(event(0xe9, 0), None);
        assert_eq!(event(0xfe51, 0), None);
    }

    #[test]
    fn special_keys() {
        assert_eq!(event(keysym::BACKSPACE, 0), down(KEY_DELETE, 0));
        assert_eq!(event(keysym::RETURN, 0), down(KEY_RETURN, 0));
        assert_eq!(
            event(keysym::ISO_LEFT_TAB, state::SHIFT),
            down(KEY_TAB, mac::SHIFT)
        );
        assert_eq!(event(keysym::LEFT, 0), down(KEY_LEFT, ARROW));
        assert_eq!(event(0xffbe, 0), down(122, mac::FN));
    }

    #[test]
    fn modifier_keys() {
        // pressing Shift while holding Control; X gives the state before the press
        assert_eq!(
            event(0xffe1, state::CONTROL),
            Some(Event::FlagsChanged {
                key: 56,
                modifiers: mac::CONTROL | mac::SHIFT
            })
        );
        // releasing it: the state still has it
        assert_eq!(
            event(0xffe1, state::CONTROL | state::SHIFT | state::RELEASE),
            Some(Event::FlagsChanged {
                key: 56,
                modifiers: mac::CONTROL
            })
        );
        assert_eq!(
            event(0xffeb, 0),
            Some(Event::FlagsChanged {
                key: 55,
                modifiers: mac::COMMAND
            })
        );
        assert_eq!(event(0xffe5, 0), None, "Caps Lock");
        assert_eq!(modifiers(state::SUPER | state::MOD4), mac::COMMAND);
    }

    #[test]
    fn modifier_only_hotkey_reaches_driver() {
        use nvrkey_app::{Driver, Host, Hotkey, Settings};
        struct NoHost;
        impl Host for NoHost {
            fn front_app(&mut self) -> String {
                "test".into()
            }
            fn spotlight_visible(&mut self) -> bool {
                false
            }
            fn keyboard_is_english(&mut self) -> bool {
                true
            }
        }
        let settings = Settings {
            switch_key: Hotkey::new(true, false, false, true, None),
            ..Settings::default()
        };
        let mut driver = Driver::new(settings);
        let events = [
            (0xffe3, 0),
            (0xffe1, state::CONTROL),
            (0xffe1, state::CONTROL | state::SHIFT | state::RELEASE),
        ];
        for (keyval, st) in events {
            driver.handle(event(keyval, st).unwrap(), &mut NoHost);
        }
        assert!(
            !driver.settings().vietnamese,
            "Ctrl+Shift switched to English"
        );
    }

    #[test]
    fn forwarded_keys() {
        assert_eq!(
            press_for_key(KEY_DELETE, false),
            Some((keysym::BACKSPACE, evdev::BACKSPACE, 0))
        );
        assert_eq!(
            press_for_key(KEY_LEFT, true),
            Some((keysym::LEFT, evdev::LEFT, state::SHIFT))
        );
        assert_eq!(press_for_key(KEY_SPACE, false), Some((0x20, 57, 0)));
        assert_eq!(
            press_for_key(KEY_A, true),
            Some(('A' as u32, 30, state::SHIFT))
        );
        assert_eq!(press_for_char('a'), ('a' as u32, 30, 0));
        assert_eq!(press_for_char('?'), ('?' as u32, 53, state::SHIFT));
        assert_eq!(press_for_char('é'), (0xe9, 0, 0));
        assert_eq!(press_for_char('ệ'), (0x0100_1ec7, 0, 0));
        assert_eq!(press_for_char('\n').0, keysym::RETURN);
    }
}
