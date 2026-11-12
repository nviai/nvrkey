//! Key codes and bit masks of OpenKey's engine.
//!
//! The engine works on physical key codes, not characters. OpenKey uses each platform's own
//! codes; this port always uses the macOS ones (OpenKey's primary platform), because a few of
//! OpenKey's rules depend on their numeric values. Platform layers translate typed characters
//! with [`key_for_char`].

use crate::tables::CHARACTER_MAP;

pub const KEY_ESC: u32 = 53;
pub const KEY_DELETE: u32 = 51;
pub const KEY_TAB: u32 = 48;
pub const KEY_ENTER: u32 = 76;
pub const KEY_RETURN: u32 = 36;
pub const KEY_SPACE: u32 = 49;
pub const KEY_LEFT: u32 = 123;
pub const KEY_RIGHT: u32 = 124;
pub const KEY_DOWN: u32 = 125;
pub const KEY_UP: u32 = 126;

pub const KEY_A: u32 = 0;
pub const KEY_B: u32 = 11;
pub const KEY_C: u32 = 8;
pub const KEY_D: u32 = 2;
pub const KEY_E: u32 = 14;
pub const KEY_F: u32 = 3;
pub const KEY_G: u32 = 5;
pub const KEY_H: u32 = 4;
pub const KEY_I: u32 = 34;
pub const KEY_J: u32 = 38;
pub const KEY_K: u32 = 40;
pub const KEY_L: u32 = 37;
pub const KEY_M: u32 = 46;
pub const KEY_N: u32 = 45;
pub const KEY_O: u32 = 31;
pub const KEY_P: u32 = 35;
pub const KEY_Q: u32 = 12;
pub const KEY_R: u32 = 15;
pub const KEY_S: u32 = 1;
pub const KEY_T: u32 = 17;
pub const KEY_U: u32 = 32;
pub const KEY_V: u32 = 9;
pub const KEY_W: u32 = 13;
pub const KEY_X: u32 = 7;
pub const KEY_Y: u32 = 16;
pub const KEY_Z: u32 = 6;

pub const KEY_1: u32 = 18;
pub const KEY_2: u32 = 19;
pub const KEY_3: u32 = 20;
pub const KEY_4: u32 = 21;
pub const KEY_5: u32 = 23;
pub const KEY_6: u32 = 22;
pub const KEY_7: u32 = 26;
pub const KEY_8: u32 = 28;
pub const KEY_9: u32 = 25;
pub const KEY_0: u32 = 29;

pub const KEY_LEFT_BRACKET: u32 = 33;
pub const KEY_RIGHT_BRACKET: u32 = 30;
pub const KEY_DOT: u32 = 47;
pub const KEY_BACKQUOTE: u32 = 50;
pub const KEY_MINUS: u32 = 27;
pub const KEY_EQUALS: u32 = 24;
pub const KEY_BACK_SLASH: u32 = 42;
pub const KEY_SEMICOLON: u32 = 41;
pub const KEY_QUOTE: u32 = 39;
pub const KEY_COMMA: u32 = 43;
pub const KEY_SLASH: u32 = 44;

/// Words are kept in fixed buffers of this many keys.
pub const MAX_BUFF: usize = 32;

/// Shift or caps lock.
pub const CAPS_MASK: u32 = 0x10000;
/// Circumflex: â ê ô (and đ).
pub const TONE_MASK: u32 = 0x20000;
/// Breve or horn: ă ơ ư.
pub const TONEW_MASK: u32 = 0x40000;
/// Acute tone (sắc): á.
pub const MARK1_MASK: u32 = 0x80000;
/// Grave tone (huyền): à.
pub const MARK2_MASK: u32 = 0x100000;
/// Hook above (hỏi): ả.
pub const MARK3_MASK: u32 = 0x200000;
/// Tilde (ngã): ã.
pub const MARK4_MASK: u32 = 0x400000;
/// Dot below (nặng): ạ.
pub const MARK5_MASK: u32 = 0x800000;
pub const MARK_MASK: u32 = 0xF80000;
pub const CHAR_MASK: u32 = 0xFFFF;
/// The key was typed alone to produce a letter: `w` → ư, `[` → ơ, `]` → ư.
pub const STANDALONE_MASK: u32 = 0x1000000;
/// The value is a character in the current code table, not a key code.
pub const CHAR_CODE_MASK: u32 = 0x2000000;
/// A macro character that is neither a key nor in the code table: the value is its code point.
pub const PURE_CHARACTER_MASK: u32 = 0x8000_0000;

/// Table-only flag: the consonant is a quick consonant shortcut (`g` for `ng`…).
pub const END_CONSONANT_MASK: u32 = 0x4000;
/// Table-only flag: the consonant needs "allow z, f, w, j".
pub const CONSONANT_ALLOW_MASK: u32 = 0x8000;

pub(crate) fn is_consonant(key: u32) -> bool {
    !(key == KEY_A || key == KEY_E || key == KEY_U || key == KEY_Y || key == KEY_I || key == KEY_O)
}

pub(crate) fn is_number_key(key: u32) -> bool {
    [
        KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_6, KEY_7, KEY_8, KEY_9, KEY_0,
    ]
    .contains(&key)
}

/// The key that types `ch` on a US keyboard, with [`CAPS_MASK`] if it needs shift.
pub fn key_for_char(ch: char) -> Option<u32> {
    CHARACTER_MAP
        .iter()
        .find(|(c, _)| *c == ch)
        .map(|(_, key)| *key)
}

/// The character a key (with [`CAPS_MASK`] for shift) types on a US keyboard
/// (OpenKey's `keyCodeToCharacter`).
pub fn char_for_key(key: u32) -> Option<char> {
    CHARACTER_MAP
        .iter()
        .find(|(_, k)| *k == key)
        .map(|(c, _)| *c)
}
