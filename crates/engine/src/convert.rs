//! Converting text between code tables and changing its case: OpenKey's "Chuyển mã" tool.
//! Port of `ConvertTool.cpp`.

use crate::codes::CodeTable;
use crate::keys::char_for_key;
use crate::tables::{CODE_TABLE, UNICODE_COMPOUND_MARK};

/// Options of the conversion tool.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub from: CodeTable,
    pub to: CodeTable,
    pub to_all_caps: bool,
    pub to_all_non_caps: bool,
    pub to_caps_first_letter: bool,
    pub to_caps_each_word: bool,
    pub remove_mark: bool,
}

fn find_first(char_code: u16, table: CodeTable) -> Option<(u32, usize)> {
    CODE_TABLE[table as usize].iter().find_map(|(key, forms)| {
        forms
            .iter()
            .position(|&form| form == char_code)
            .map(|k| (*key, k))
    })
}

/// Find a character in a code table: the table key and the index of its form. Where a capital
/// and its small letter share a code (TCVN3 toned letters, which need a capitals font), read the
/// small letter (fix: OpenKey reads the capital).
fn find_key_code(char_code: u16, table: CodeTable) -> Option<(u32, usize)> {
    let (key, k) = find_first(char_code, table)?;
    let shared = k.is_multiple_of(2) && forms(table, key).get(k + 1) == Some(&char_code);
    Some((key, if shared { k + 1 } else { k }))
}

fn forms(table: CodeTable, key: u32) -> &'static [u16] {
    CODE_TABLE[table as usize]
        .iter()
        .find(|(k, _)| *k == key)
        .map_or(&[], |(_, f)| *f)
}

fn unicode_compound_mark_index(mark: u16) -> u16 {
    UNICODE_COMPOUND_MARK
        .iter()
        .position(|&m| m == mark)
        .map_or(0, |i| ((i + 1) as u16) << 13)
}

/// OpenKey's `towupper`/`towlower` run in the C locale, which only maps ASCII.
fn upper(unit: u16) -> u16 {
    if (u16::from(b'a')..=u16::from(b'z')).contains(&unit) {
        unit - 32
    } else {
        unit
    }
}

fn lower(unit: u16) -> u16 {
    if (u16::from(b'A')..=u16::from(b'Z')).contains(&unit) {
        unit + 32
    } else {
        unit
    }
}

/// Convert `source` between code tables (legacy code tables store their bytes one per
/// character) and apply the case options. Without a case option, the case is kept (fix:
/// OpenKey's `convertUtil` lowercases everything).
pub fn convert(source: &str, options: &Options) -> String {
    let data: Vec<u16> = source.encode_utf16().collect();
    let any_case_option = options.to_all_caps
        || options.to_all_non_caps
        || options.to_caps_first_letter
        || options.to_caps_each_word;
    let keep_case = !any_case_option;
    let mut out: Vec<u16> = Vec::with_capacity(data.len());
    let mut has_break = false;
    let mut should_upper_case = options.to_caps_first_letter || options.to_caps_each_word;
    if options.to_all_non_caps {
        should_upper_case = false;
    }

    // The case and mark options applied to a found character.
    let target_for = |key: u32, k: usize, should_upper_case: bool| -> u16 {
        let to = forms(options.to, key);
        let at = |i: usize| to.get(i).copied().unwrap_or(0);
        let mut form = k;
        if keep_case {
            // capitals are at even indices
        } else if (options.to_all_caps || should_upper_case) && !k.is_multiple_of(2) {
            form = k - 1;
        } else if (options.to_all_non_caps || !should_upper_case) && k.is_multiple_of(2) {
            form = k + 1;
        }
        let mut target = at(form);
        if options.remove_mark {
            target = char_for_key(key & 0xFF).map_or(0, |c| c as u16);
            if form.is_multiple_of(2) {
                // Fix: OpenKey lowercases here unless converting to all caps.
                target = upper(target);
            }
        }
        target
    };

    let find = |t: u16| find_key_code(t, options.from);

    let mut i = 0;
    while i < data.len() {
        // a character with tone or mark, possibly spread over two units
        if i + 1 < data.len() {
            let (t, p) = match options.from {
                CodeTable::VniWindows | CodeTable::Cp1258 => (data[i] | (data[i + 1] << 8), 1),
                CodeTable::UnicodeCompound => match unicode_compound_mark_index(data[i + 1]) {
                    0 => (data[i], 0),
                    mark => (data[i] | mark, 1),
                },
                _ => (data[i], 0),
            };
            if let Some((key, k)) = find(t) {
                i += p;
                let target = target_for(key, k, should_upper_case);
                encode(target, options.to, &mut out);
                should_upper_case = false;
                has_break = false;
                i += 1;
                continue;
            }
        }

        // a single-unit character
        let t = data[i];
        if let Some((key, k)) = find(t) {
            let target = target_for(key, k, should_upper_case);
            // Fix: OpenKey writes the code as one unit, wrong for two-byte VNI and CP 1258
            // letters (and a crash when that unit is a UTF-16 surrogate).
            encode(target, options.to, &mut out);
            should_upper_case = false;
            has_break = false;
            i += 1;
            continue;
        }

        // anything else
        out.push(if keep_case {
            t
        } else if options.to_all_caps || should_upper_case {
            upper(t)
        } else {
            lower(t)
        });

        if t == u16::from(b'\n') || (has_break && t == u16::from(b' ')) {
            if options.to_caps_first_letter || options.to_caps_each_word {
                should_upper_case = true;
            }
        } else if t == u16::from(b' ') && options.to_caps_each_word {
            should_upper_case = true;
        } else if [b'.', b'?', b'!'].iter().any(|&b| t == u16::from(b)) {
            has_break = true;
        } else {
            should_upper_case = false;
            has_break = false;
        }
        i += 1;
    }
    String::from_utf16_lossy(&out)
}

/// Append a code-table character to UTF-16 output: legacy tables write one unit per byte.
fn encode(target: u16, to: CodeTable, out: &mut Vec<u16>) {
    match to {
        CodeTable::Unicode | CodeTable::Tcvn3 => out.push(target),
        CodeTable::VniWindows | CodeTable::Cp1258 => {
            out.push(target & 0xFF);
            if target >> 8 > 32 {
                out.push(target >> 8);
            }
        }
        CodeTable::UnicodeCompound => {
            if target >> 13 > 0 {
                out.push(target & 0x1FFF);
                out.push(UNICODE_COMPOUND_MARK[usize::from(target >> 13) - 1]);
            } else {
                out.push(target);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_to_vni_and_back() {
        let to_vni = Options {
            to: CodeTable::VniWindows,
            ..Options::default()
        };
        let vni = convert("tiếng việt", &to_vni);
        assert_ne!(vni, "tiếng việt");
        let back = Options {
            from: CodeTable::VniWindows,
            ..Options::default()
        };
        assert_eq!(convert(&vni, &back), "tiếng việt");
    }

    #[test]
    fn keeps_case_without_case_option() {
        assert_eq!(
            convert("Hello Việt Nam, ĐƯỜNG", &Options::default()),
            "Hello Việt Nam, ĐƯỜNG"
        );
        let plain = Options {
            remove_mark: true,
            ..Options::default()
        };
        assert_eq!(convert("Tiếng VIỆT", &plain), "Tieng VIET");
    }

    #[test]
    fn encodes_last_letter_like_the_others() {
        for to in [CodeTable::VniWindows, CodeTable::Cp1258] {
            let options = Options {
                to,
                ..Options::default()
            };
            let back = Options {
                from: to,
                ..Options::default()
            };
            for text in ["aá", "aỸ", "việt", "Đường"] {
                let encoded = convert(text, &options);
                assert!(
                    encoded.chars().all(|c| (c as u32) < 0x100),
                    "{to:?} {text:?}"
                );
                assert_eq!(convert(&encoded, &back), text, "{to:?}");
            }
        }
    }

    #[test]
    fn capitals_and_marks() {
        let caps = Options {
            to_caps_each_word: true,
            ..Options::default()
        };
        assert_eq!(convert("tiếng việt", &caps), "Tiếng Việt");
        let plain = Options {
            remove_mark: true,
            ..Options::default()
        };
        assert_eq!(convert("tiếng việt", &plain), "tieng viet");
    }
}
