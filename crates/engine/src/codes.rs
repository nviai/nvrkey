//! Code tables: how Vietnamese letters are encoded in the output.

use crate::keys::*;
use crate::tables::CODE_TABLE;

/// The output encoding ("bảng mã").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CodeTable {
    #[default]
    Unicode = 0,
    /// TCVN3 (ABC): one byte per letter, for legacy `.Vn` fonts.
    Tcvn3 = 1,
    /// VNI Windows: one or two bytes per letter, for legacy `VNI-` fonts.
    VniWindows = 2,
    /// Unicode with combining tone marks.
    UnicodeCompound = 3,
    /// Windows code page 1258.
    Cp1258 = 4,
}

impl CodeTable {
    pub const ALL: [CodeTable; 5] = [
        CodeTable::Unicode,
        CodeTable::Tcvn3,
        CodeTable::VniWindows,
        CodeTable::UnicodeCompound,
        CodeTable::Cp1258,
    ];

    pub fn from_index(index: u8) -> Option<Self> {
        Self::ALL.get(usize::from(index)).copied()
    }
}

/// Convert engine data (a key with tone and mark flags) to a character of `table`, flagged
/// with [`CHAR_CODE_MASK`]; data without a Vietnamese form is returned unchanged.
/// OpenKey's `getCharacterCode`.
pub fn get_character_code(data: u32, table: CodeTable) -> u32 {
    let caps_elem: usize = if data & CAPS_MASK != 0 { 0 } else { 1 };
    let mut key = data & CHAR_MASK;
    let forms = |key: u32| {
        CODE_TABLE[table as usize]
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, forms)| *forms)
    };
    if data & MARK_MASK != 0 {
        let mut mark_elem: i32 = match data & MARK_MASK {
            MARK1_MASK => 0,
            MARK2_MASK => 2,
            MARK3_MASK => 4,
            MARK4_MASK => 6,
            MARK5_MASK => 8,
            _ => -2,
        };
        mark_elem += caps_elem as i32;
        if [KEY_A, KEY_O, KEY_U, KEY_E].contains(&key) && data & (TONE_MASK | TONEW_MASK) == 0 {
            mark_elem += 4;
        }
        if data & TONE_MASK != 0 {
            key |= TONE_MASK;
        } else if data & TONEW_MASK != 0 {
            key |= TONEW_MASK;
        }
        let Some(forms) = forms(key) else {
            return data;
        };
        match usize::try_from(mark_elem).ok().and_then(|i| forms.get(i)) {
            Some(&form) => u32::from(form) | CHAR_CODE_MASK,
            None => data,
        }
    } else {
        let Some(forms) = forms(key) else {
            return data;
        };
        let elem = if data & TONE_MASK != 0 {
            caps_elem
        } else if data & TONEW_MASK != 0 {
            caps_elem + 2
        } else {
            return data;
        };
        forms
            .get(elem)
            .map_or(data, |&form| u32::from(form) | CHAR_CODE_MASK)
    }
}
