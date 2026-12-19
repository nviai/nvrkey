//! How Vietnamese letters are encoded in the output: precomposed Unicode.

use crate::keys::*;
use crate::tables::CODE_TABLE;

/// Convert engine data (a key with tone and mark flags) to a Unicode character, flagged with
/// [`CHAR_CODE_MASK`]; data without a Vietnamese form is returned unchanged.
/// OpenKey's `getCharacterCode`.
pub fn get_character_code(data: u32) -> u32 {
    let caps_elem: usize = if data & CAPS_MASK != 0 { 0 } else { 1 };
    let mut key = data & CHAR_MASK;
    let forms = |key: u32| {
        CODE_TABLE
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
