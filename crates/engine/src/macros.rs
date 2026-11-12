//! Macros ("gõ tắt"): typing a short text expands it, e.g. `vn` → `Việt Nam`.
//! Port of OpenKey's `Macro.cpp`.

use std::collections::BTreeMap;

use crate::codes::{get_character_code, CodeTable};
use crate::keys::{char_for_key, key_for_char, CAPS_MASK, CHAR_CODE_MASK, PURE_CHARACTER_MASK};
use crate::tables::CODE_TABLE;

#[derive(Clone, Debug, PartialEq, Eq)]
struct MacroData {
    text: String,
    content: String,
    /// `content` converted for the current code table.
    content_code: Vec<u32>,
}

/// The macro table. Keys are macro texts converted to engine data, so lookups compare what
/// was typed, in the current code table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Macros {
    map: BTreeMap<Vec<u32>, MacroData>,
    code_table: CodeTable,
}

/// File header OpenKey (and UniKey) write before macro lines.
const FILE_HEADER: &str = ";Compatible OpenKey Macro Data file for UniKey*** version=1 ***";

impl Macros {
    pub fn new(code_table: CodeTable) -> Self {
        Self {
            map: BTreeMap::new(),
            code_table,
        }
    }

    pub fn code_table(&self) -> CodeTable {
        self.code_table
    }

    /// Re-encode the macros for another code table (OpenKey's `onTableCodeChange`, which only
    /// re-encodes the contents; this also re-encodes the keys so they keep matching).
    pub fn set_code_table(&mut self, code_table: CodeTable) {
        if code_table == self.code_table {
            return;
        }
        self.code_table = code_table;
        let entries: Vec<MacroData> = std::mem::take(&mut self.map).into_values().collect();
        for data in entries {
            self.add(&data.text, &data.content);
        }
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Convert text to engine data: keys for keyboard characters, code-table characters for
    /// Vietnamese letters, and [`PURE_CHARACTER_MASK`] code points for anything else.
    fn convert(&self, text: &str) -> Vec<u32> {
        let mut out = Vec::new();
        'units: for unit in text.encode_utf16() {
            let t = u32::from(unit);
            if let Some(key) = char::from_u32(t).and_then(key_for_char) {
                out.push(key);
                continue;
            }
            for (key, forms) in CODE_TABLE[0] {
                if let Some(k) = forms.iter().position(|&form| form as u32 == t) {
                    let target = lookup(self.code_table, *key).map_or(0, |f| f[k]);
                    out.push(u32::from(target) | CHAR_CODE_MASK);
                    continue 'units;
                }
            }
            out.push(t | PURE_CHARACTER_MASK);
        }
        out
    }

    /// Add a macro, or replace the content of an existing one.
    pub fn add(&mut self, text: &str, content: &str) {
        let key = self.convert(text);
        let content_code = self.convert(content);
        match self.map.get_mut(&key) {
            Some(data) => {
                data.content = content.to_owned();
                data.content_code = content_code;
            }
            None => {
                self.map.insert(
                    key,
                    MacroData {
                        text: text.to_owned(),
                        content: content.to_owned(),
                        content_code,
                    },
                );
            }
        }
    }

    pub fn remove(&mut self, text: &str) -> bool {
        let key = self.convert(text);
        self.map.remove(&key).is_some()
    }

    pub fn contains(&self, text: &str) -> bool {
        self.map.contains_key(&self.convert(text))
    }

    /// All macros as `(text, content)`, in table order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.map
            .values()
            .map(|d| (d.text.as_str(), d.content.as_str()))
    }

    /// Look up what was typed. `key` holds the typed engine data and is converted in place to
    /// code-table characters (and lowercased when trying `auto_caps`), as OpenKey does.
    pub fn find(&self, key: &mut [u32], auto_caps: bool) -> Option<Vec<u32>> {
        let table = self.code_table;
        for k in key.iter_mut() {
            *k = get_character_code(*k, table);
        }
        if let Some(data) = self.map.get(&*key) {
            return Some(data.content_code.clone());
        }
        if !auto_caps {
            return None;
        }
        let mut whole_word = false;
        if key.len() > 1 && modify_case(&mut key[1], false, table) {
            whole_word = true;
            for k in key.iter_mut().skip(2) {
                modify_case(k, false, table);
            }
        }
        if key.is_empty() || !modify_case(&mut key[0], false, table) {
            return None;
        }
        let mut out = self.map.get(&*key)?.content_code.clone();
        for (c, code) in out.iter_mut().enumerate() {
            if c != 0 && !whole_word {
                continue;
            }
            if let Some(ch) = char_for_key(*code) {
                // `_characterMap[toupper(ch)]` inserts 0 for characters it lacks.
                *code = key_for_char(ch.to_ascii_uppercase()).unwrap_or(0);
                continue;
            }
            if *code & CHAR_CODE_MASK != 0 {
                modify_case(code, true, table);
            }
        }
        Some(out)
    }

    /// OpenKey's binary format (`getMacroSaveData`): little-endian u16 count, then for each
    /// macro a u8 text length, the text, a little-endian u16 content length, the content.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(self.map.len() as u16).to_le_bytes());
        for data in self.map.values() {
            out.push(data.text.len() as u8);
            out.extend_from_slice(data.text.as_bytes());
            out.extend_from_slice(&(data.content.len() as u16).to_le_bytes());
            out.extend_from_slice(data.content.as_bytes());
        }
        out
    }

    /// Replace the macros with those in OpenKey's binary format (`initMacroMap`). Stops at the
    /// first truncated entry.
    pub fn load_bytes(&mut self, bytes: &[u8]) {
        self.map.clear();
        let mut cursor = Cursor(bytes);
        let Some(count) = cursor.u16() else { return };
        for _ in 0..count {
            let Some(text) = cursor.u8().and_then(|n| cursor.string(n as usize)) else {
                return;
            };
            let Some(content) = cursor.u16().and_then(|n| cursor.string(n as usize)) else {
                return;
            };
            let key = self.convert(&text);
            let content_code = self.convert(&content);
            self.map.insert(
                key,
                MacroData {
                    text,
                    content,
                    content_code,
                },
            );
        }
    }

    /// The text file format shared with UniKey: a header line, then `text:content` lines.
    pub fn to_text(&self) -> String {
        let mut out = format!("{FILE_HEADER}\n");
        for data in self.map.values() {
            out.push_str(&data.text);
            out.push(':');
            out.push_str(&data.content);
            out.push('\n');
        }
        out
    }

    /// Read the text file format. Macros whose text already exists are skipped; with
    /// `append == false` the table is cleared first.
    pub fn load_text(&mut self, text: &str, append: bool) {
        if !append {
            self.map.clear();
        }
        for line in text.split('\n').skip(1) {
            let Some((mut name, mut content)) = line
                .split_once(':')
                .map(|(n, c)| (n.to_owned(), c.to_owned()))
            else {
                continue;
            };
            // A text starting with ':' ("::)" → "☺"): keep moving ':'-separated parts to it.
            while name.is_empty() && !content.is_empty() {
                let Some((more, rest)) = content.split_once(':') else {
                    break;
                };
                name = format!(":{more}");
                content = rest.to_owned();
            }
            if !name.is_empty() && !self.contains(&name) {
                self.add(&name, &content);
            }
        }
    }
}

fn lookup(table: CodeTable, key: u32) -> Option<&'static [u16]> {
    CODE_TABLE[table as usize]
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, forms)| *forms)
}

/// Change the case of engine data in place; returns whether it changed.
fn modify_case(code: &mut u32, upper: bool, table: CodeTable) -> bool {
    let before = *code;
    if *code & CHAR_CODE_MASK == 0 {
        // OpenKey masks with CAPS_MASK itself when upper-casing; only lower-casing reaches here.
        *code &= if upper { CAPS_MASK } else { !CAPS_MASK };
        return *code != before;
    }
    for (key, forms) in CODE_TABLE[table as usize] {
        if let Some(mut k) = forms.iter().position(|&f| f == *code as u16) {
            if k % 2 == 0 && !upper {
                k += 1;
            } else if k % 2 != 0 && upper {
                k -= 1;
            }
            *code = u32::from(lookup(table, *key).map_or(0, |f| f[k])) | CHAR_CODE_MASK;
            return *code != before;
        }
    }
    false
}

struct Cursor<'a>(&'a [u8]);

impl Cursor<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.0.len() < n {
            return None;
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(head)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn string(&mut self, n: usize) -> Option<String> {
        self.take(n)
            .map(|b| String::from_utf8_lossy(b).into_owned())
    }
}
