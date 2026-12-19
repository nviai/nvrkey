//! The typing engine: OpenKey's `Engine.cpp` ported to Rust, cut down to plain Telex and VNI.
//!
//! The parts that remain keep the original's structure and quirks, including its shared loop
//! variables (`i`, `j`, `k`…, which some functions leave behind for others to read) and
//! byte-sized counters, so that Vietnamese syllables come out exactly as in OpenKey; the golden
//! tests (`tests/golden.rs`) keep it that way.
//!
//! What OpenKey does beyond typing is gone: macros, legacy code tables, restoring misspelled
//! words, quick Telex and quick consonants, `[` and `]` as letters, capitalizing sentences, and
//! going back into the previous word with backspace. A word ends at a space, a punctuation key
//! or a click, and the engine never touches it again.

// Conditions are kept in OpenKey's form, so they can be compared with the original line by line.
#![allow(
    clippy::nonminimal_bool,
    clippy::if_same_then_else,
    clippy::int_plus_one
)]

use std::cell::Cell;

use crate::codes::get_character_code;
use crate::keys::*;
use crate::tables::*;

/// The typing method ("kiểu gõ").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InputType {
    #[default]
    Telex = 0,
    Vni = 1,
}

impl InputType {
    pub const ALL: [InputType; 2] = [InputType::Telex, InputType::Vni];
}

/// Engine settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub input_type: InputType,
    /// Stop transforming a word once it can't be Vietnamese.
    pub check_spelling: bool,
    /// `hoà`, `thuý` instead of `hòa`, `thúy`.
    pub modern_orthography: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            input_type: InputType::Telex,
            check_spelling: true,
            modern_orthography: true,
        }
    }
}

/// What the platform layer must do after an event (OpenKey's `HoolCodeState`).
pub mod code {
    /// Let the key through.
    pub const DO_NOTHING: u8 = 0;
    /// Swallow the key, send `backspace_count` backspaces, then `char_data`.
    pub const WILL_PROCESS: u8 = 1;
    /// Like [`WILL_PROCESS`], then also send the key itself: a doubled key undid its own
    /// transformation (`ass` → `as`).
    pub const RESTORE: u8 = 3;
}

/// The engine's answer to an event (OpenKey's `vKeyHookState`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HookState {
    /// One of [`code`].
    pub code: u8,
    pub backspace_count: u8,
    pub new_char_count: u8,
    /// 1: word break, 2: delete key, 3: normal key, 4: should not send an empty character.
    pub ext_code: u8,
    /// Characters to send, **last first**: `char_data[new_char_count - 1]` is sent first.
    /// Entries are keys (with [`CAPS_MASK`]) or, with [`CHAR_CODE_MASK`], Unicode characters.
    pub char_data: [u32; MAX_BUFF],
}

impl Default for HookState {
    fn default() -> Self {
        Self {
            code: code::DO_NOTHING,
            backspace_count: 0,
            new_char_count: 0,
            ext_code: 0,
            char_data: [0; MAX_BUFF],
        }
    }
}

/// Keys that end the word.
const BREAK_CODE: [u32; 20] = [
    KEY_ESC,
    KEY_TAB,
    KEY_ENTER,
    KEY_RETURN,
    KEY_LEFT,
    KEY_RIGHT,
    KEY_DOWN,
    KEY_UP,
    KEY_COMMA,
    KEY_DOT,
    KEY_SLASH,
    KEY_SEMICOLON,
    KEY_QUOTE,
    KEY_BACK_SLASH,
    KEY_MINUS,
    KEY_EQUALS,
    KEY_BACKQUOTE,
    KEY_TAB,
    KEY_LEFT_BRACKET,
    KEY_RIGHT_BRACKET,
];

/// Keys for: sắc, huyền, hỏi, ngã, nặng, â, ô, ê, w, đ, remove mark; Telex, then VNI.
const PROCESSING_CHAR: [[u32; 11]; 2] = [
    [
        KEY_S, KEY_F, KEY_R, KEY_X, KEY_J, KEY_A, KEY_O, KEY_E, KEY_W, KEY_D, KEY_Z,
    ],
    [
        KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_6, KEY_6, KEY_7, KEY_8, KEY_9, KEY_0,
    ],
];

/// What an out-of-range read of a word buffer yields. OpenKey reads neighbouring memory there,
/// so its result is unpredictable; see [`Engine::out_of_range_reads`].
const OUT_OF_RANGE: u32 = 0xFFFF;

/// The typing engine.
#[derive(Clone, Debug)]
pub struct Engine {
    config: Config,
    hook: HookState,

    typing_word: [u32; MAX_BUFF],
    index: u8,
    /// The keys pushed out of `typing_word` by a word longer than the buffer.
    long_word_helper: Vec<u32>,

    /// The word can't be Vietnamese, or a doubled key undid a transformation: the rest of the
    /// word is typed as it is.
    temp_disable_key: bool,
    /// A space ended the word; the next key starts a new one.
    word_ended: bool,
    is_corect: bool,
    is_changed: bool,
    vowel_count: u8,
    vsi: u8,
    vei: u8,
    vwsm: u8,
    i: i32,
    ii: i32,
    iii: i32,
    j: i32,
    k: i32,
    kk: i32,
    l: i32,
    is_restored_w: bool,
    key_for_aeo: u16,
    is_checked_grammar: bool,
    is_caps: bool,
    spelling_ok: bool,
    spelling_flag: bool,
    spelling_vowel_ok: bool,
    spelling_end_index: u8,
    out_of_range_reads: Cell<u32>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new(Config::default())
    }
}

impl Engine {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            hook: HookState::default(),
            typing_word: [0; MAX_BUFF],
            index: 0,
            long_word_helper: Vec::new(),
            temp_disable_key: false,
            word_ended: false,
            is_corect: false,
            is_changed: false,
            vowel_count: 0,
            vsi: 0,
            vei: 0,
            vwsm: 0,
            i: 0,
            ii: 0,
            iii: 0,
            j: 0,
            k: 0,
            kk: 0,
            l: 0,
            is_restored_w: false,
            key_for_aeo: 0,
            is_checked_grammar: false,
            is_caps: false,
            spelling_ok: false,
            spelling_flag: false,
            spelling_vowel_ok: false,
            spelling_end_index: 0,
            out_of_range_reads: Cell::new(0),
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Change the settings.
    pub fn set_config(&mut self, config: Config) {
        self.config = config;
    }

    /// The answer to the last event.
    pub fn hook(&self) -> &HookState {
        &self.hook
    }

    /// How many times the engine read outside its word buffer. OpenKey has undefined behaviour
    /// at those points; the tests check that it never happens.
    pub fn out_of_range_reads(&self) -> u32 {
        self.out_of_range_reads.get()
    }

    /// A key was pressed. `caps_status`: 0 none, 1 shift, 2 caps lock. `other_control_key`:
    /// command, control, option… is held.
    pub fn key_down(&mut self, key: u32, caps_status: u8, other_control_key: bool) -> &HookState {
        self.handle_event(false, key & CHAR_MASK, caps_status, other_control_key);
        &self.hook
    }

    /// The mouse was clicked: the cursor may have moved, so the next key starts a new word.
    pub fn mouse_down(&mut self) -> &HookState {
        self.handle_event(true, 0, 0, false);
        &self.hook
    }

    /// Start a new word (`startNewSession`).
    pub fn start_new_session(&mut self) {
        self.set_index(0);
        self.hook.backspace_count = 0;
        self.hook.new_char_count = 0;
        self.temp_disable_key = false;
        self.word_ended = false;
        self.long_word_helper.clear();
    }

    // ---- accessors emulating C++ types -------------------------------------------------

    fn idx(&self) -> i32 {
        i32::from(self.index)
    }
    fn set_index(&mut self, v: i32) {
        self.index = v as u8;
    }
    fn vsi(&self) -> i32 {
        i32::from(self.vsi)
    }
    fn vei(&self) -> i32 {
        i32::from(self.vei)
    }
    fn vwsm(&self) -> i32 {
        i32::from(self.vwsm)
    }
    fn bpc(&self) -> i32 {
        i32::from(self.hook.backspace_count)
    }
    fn set_bpc(&mut self, v: i32) {
        self.hook.backspace_count = v as u8;
    }
    fn set_ncc(&mut self, v: i32) {
        self.hook.new_char_count = v as u8;
    }

    /// `TypingWord[i]`.
    fn tw(&self, i: i32) -> u32 {
        match usize::try_from(i)
            .ok()
            .and_then(|i| self.typing_word.get(i))
        {
            Some(&v) => v,
            None => {
                self.out_of_range_reads
                    .set(self.out_of_range_reads.get() + 1);
                OUT_OF_RANGE
            }
        }
    }
    fn set_tw(&mut self, i: i32, v: u32) {
        if let Some(slot) = usize::try_from(i)
            .ok()
            .and_then(|i| self.typing_word.get_mut(i))
        {
            *slot = v;
        }
    }
    fn or_tw(&mut self, i: i32, mask: u32) {
        let v = self.tw(i) | mask;
        self.set_tw(i, v);
    }
    fn and_tw(&mut self, i: i32, mask: u32) {
        let v = self.tw(i) & mask;
        self.set_tw(i, v);
    }
    /// `CHR(i)`: the key at `i`, without flags.
    fn chr(&self, i: i32) -> u32 {
        self.tw(i) & 0xFFFF
    }
    /// `hData[i] = v`.
    fn set_data(&mut self, i: i32, v: u32) {
        if let Some(slot) = usize::try_from(i)
            .ok()
            .and_then(|i| self.hook.char_data.get_mut(i))
        {
            *slot = v;
        }
    }
    /// `GET(data)`.
    fn get(&self, data: u32) -> u32 {
        get_character_code(data)
    }

    fn input_type(&self) -> usize {
        self.config.input_type as usize
    }
    fn is_vni(&self) -> bool {
        self.config.input_type == InputType::Vni
    }
    fn is_key_z(&self, key: u32) -> bool {
        PROCESSING_CHAR[self.input_type()][10] == key
    }
    fn is_key_d(&self, key: u32) -> bool {
        PROCESSING_CHAR[self.input_type()][9] == key
    }
    fn is_key_w(&self, key: u32) -> bool {
        let pc = &PROCESSING_CHAR[self.input_type()];
        if self.is_vni() {
            pc[8] == key || pc[7] == key
        } else {
            pc[8] == key
        }
    }
    fn is_key_double(&self, key: u32) -> bool {
        let pc = &PROCESSING_CHAR[self.input_type()];
        if self.is_vni() {
            pc[6] == key
        } else {
            pc[5] == key || pc[6] == key || pc[7] == key
        }
    }
    fn is_key_s(&self, key: u32) -> bool {
        PROCESSING_CHAR[self.input_type()][0] == key
    }
    fn is_key_f(&self, key: u32) -> bool {
        PROCESSING_CHAR[self.input_type()][1] == key
    }
    fn is_key_r(&self, key: u32) -> bool {
        PROCESSING_CHAR[self.input_type()][2] == key
    }
    fn is_key_x(&self, key: u32) -> bool {
        PROCESSING_CHAR[self.input_type()][3] == key
    }
    fn is_key_j(&self, key: u32) -> bool {
        PROCESSING_CHAR[self.input_type()][4] == key
    }
    fn is_mark_key(&self, key: u32) -> bool {
        if self.is_vni() {
            [KEY_1, KEY_2, KEY_3, KEY_5, KEY_4].contains(&key)
        } else {
            [KEY_S, KEY_F, KEY_R, KEY_J, KEY_X].contains(&key)
        }
    }
    fn is_special_key(&self, key: u32) -> bool {
        match self.config.input_type {
            InputType::Telex => [
                KEY_W, KEY_E, KEY_R, KEY_O, KEY_A, KEY_S, KEY_D, KEY_F, KEY_J, KEY_Z, KEY_X,
            ]
            .contains(&key),
            InputType::Vni => is_number_key(key),
        }
    }

    // ---- Engine.cpp ----------------------------------------------------------------------

    fn is_word_break(&mut self, data: u32) -> bool {
        self.i = 0;
        while (self.i as usize) < BREAK_CODE.len() {
            if BREAK_CODE[self.i as usize] == data {
                return true;
            }
            self.i += 1;
        }
        false
    }

    fn set_key_data(&mut self, index: i32, key_code: u32, is_caps: bool) {
        if !(0..MAX_BUFF as i32).contains(&index) {
            return;
        }
        self.set_tw(index, key_code | if is_caps { CAPS_MASK } else { 0 });
    }

    /// Can the word still be Vietnamese? If not, the rest of it is typed as it is.
    fn check_spelling(&mut self) {
        self.spelling_ok = false;
        self.spelling_vowel_ok = true;
        self.spelling_end_index = self.index;
        let end = i32::from(self.spelling_end_index);

        if end > 0 {
            self.j = 0;
            // the first consonant
            if is_consonant(self.chr(0)) {
                self.i = 0;
                while (self.i as usize) < CONSONANT_TABLE.len() {
                    let entry = CONSONANT_TABLE[self.i as usize];
                    self.spelling_flag = false;
                    if (end as usize) < entry.len() {
                        self.spelling_flag = true;
                    }
                    self.j = 0;
                    while (self.j as usize) < entry.len() {
                        if end > self.j && entry[self.j as usize] != self.chr(self.j) {
                            self.spelling_flag = true;
                            break;
                        }
                        self.j += 1;
                    }
                    if self.spelling_flag {
                        self.i += 1;
                        continue;
                    }
                    break;
                }
            }

            if self.j == end {
                // for "d"
                self.spelling_ok = true;
            }

            // the vowel
            self.k = self.j;
            self.vsi = self.k as u8;
            if self.chr(self.vsi()) == KEY_U
                && self.k > 0
                && self.k < end - 1
                && self.chr(self.vsi() - 1) == KEY_Q
            {
                // "quét"
                self.k += 1;
                self.j = self.k;
                self.vsi = self.k as u8;
            } else if self.idx() >= 2
                && self.chr(0) == KEY_G
                && self.chr(1) == KEY_I
                && is_consonant(self.chr(2))
            {
                // "gìn"
                self.k = 1;
                self.j = 1;
                self.vsi = 1;
            }
            self.l = 0;
            while self.l < 3 {
                if self.k < end && !is_consonant(self.chr(self.k)) {
                    self.k += 1;
                    self.vei = self.k as u8;
                }
                self.l += 1;
            }
            if self.k > self.j {
                self.spelling_vowel_ok = false;
                if !is_consonant(self.chr(self.j)) {
                    self.spelling_vowel_ok = true;
                }

                // the last consonant
                self.ii = 0;
                while (self.ii as usize) < END_CONSONANT_TABLE.len() {
                    let entry = END_CONSONANT_TABLE[self.ii as usize];
                    self.spelling_flag = false;
                    self.j = 0;
                    while (self.j as usize) < entry.len() {
                        if end > self.k + self.j
                            && entry[self.j as usize] != self.chr(self.k + self.j)
                        {
                            self.spelling_flag = true;
                            break;
                        }
                        self.j += 1;
                    }
                    if self.spelling_flag {
                        self.ii += 1;
                        continue;
                    }
                    if self.k + self.j >= end {
                        self.spelling_ok = true;
                        break;
                    }
                    self.ii += 1;
                }

                // "ch" and "t" only take sắc and nặng
                if self.spelling_ok {
                    let idx = self.idx();
                    let only_sac_nang = |w: u32| {
                        (w & MARK1_MASK != 0) || (w & MARK5_MASK != 0) || (w & MARK_MASK == 0)
                    };
                    if idx >= 3
                        && self.chr(idx - 1) == KEY_H
                        && self.chr(idx - 2) == KEY_C
                        && !only_sac_nang(self.tw(idx - 3))
                    {
                        self.spelling_ok = false;
                    } else if idx >= 2
                        && self.chr(idx - 1) == KEY_T
                        && !only_sac_nang(self.tw(idx - 2))
                    {
                        self.spelling_ok = false;
                    }
                }
            }
        } else {
            self.spelling_ok = true;
        }
        self.temp_disable_key = !(self.spelling_ok && self.spelling_vowel_ok);
    }

    fn check_grammar(&mut self, delta_back_space: i32) {
        if self.idx() <= 1 || self.idx() >= MAX_BUFF as i32 {
            return;
        }
        self.find_and_calculate_vowel(true);
        if self.vowel_count == 0 {
            return;
        }
        self.is_checked_grammar = false;
        self.l = self.vsi();

        // "thuơn", "ưoi", "ưom", "ưoc"
        if self.idx() >= 3 {
            self.i = self.idx() - 1;
            while self.i >= 0 {
                let i = self.i;
                if [KEY_N, KEY_C, KEY_I, KEY_M, KEY_P, KEY_T].contains(&self.chr(i))
                    && i - 2 >= 0
                    && self.chr(i - 1) == KEY_O
                    && self.chr(i - 2) == KEY_U
                    && ((self.tw(i - 1) & TONEW_MASK) ^ (self.tw(i - 2) & TONEW_MASK)) != 0
                {
                    self.or_tw(i - 2, TONEW_MASK);
                    self.or_tw(i - 1, TONEW_MASK);
                    self.is_checked_grammar = true;
                    break;
                }
                self.i -= 1;
            }
        }

        // move the mark
        if self.idx() >= 2 {
            self.i = self.l;
            while self.i <= self.vei() {
                let w = self.tw(self.i);
                if w & MARK_MASK != 0 {
                    let mark = w & MARK_MASK;
                    self.and_tw(self.i, !MARK_MASK);
                    self.insert_mark(mark, false);
                    if self.i != self.vwsm() {
                        self.is_checked_grammar = true;
                    }
                    break;
                }
                self.i += 1;
            }
        }

        if self.is_checked_grammar {
            if self.hook.code == code::DO_NOTHING {
                self.hook.code = code::WILL_PROCESS;
            }
            self.set_bpc(0);
            self.i = self.idx() - 1;
            while self.i >= self.l {
                self.set_bpc(self.bpc() + 1);
                let v = self.get(self.tw(self.i));
                self.set_data(self.idx() - 1 - self.i, v);
                self.i -= 1;
            }
            self.set_ncc(self.bpc());
            self.set_bpc(self.bpc() + delta_back_space);
            self.hook.ext_code = 4;
        }
    }

    fn insert_key(&mut self, key_code: u32, is_caps: bool, check_spelling: bool) {
        let key_code = key_code & 0xFFFF;
        if self.idx() >= MAX_BUFF as i32 {
            self.long_word_helper.push(self.typing_word[0]);
            self.iii = 0;
            while self.iii < MAX_BUFF as i32 - 1 {
                self.typing_word[self.iii as usize] = self.typing_word[self.iii as usize + 1];
                self.iii += 1;
            }
            self.set_key_data(self.idx() - 1, key_code, is_caps);
        } else {
            let at = self.idx();
            self.set_index(at + 1);
            self.set_key_data(at, key_code, is_caps);
        }

        if self.config.check_spelling && check_spelling {
            self.check_spelling();
        }

        // allow d after a consonant
        if key_code == KEY_D && self.idx() - 2 >= 0 && is_consonant(self.chr(self.idx() - 2)) {
            self.temp_disable_key = false;
        }
    }

    /// `checkCorrectVowel(charset, i, k, markKey)`: does the word end with `charset[at]`?
    /// Writes the shared `j` and `k`.
    fn check_correct_vowel(&mut self, charset: &[&[u32]], at: i32, mark_key: u32) {
        // ignore "qu"
        if self.idx() >= 2 && self.chr(self.idx() - 1) == KEY_U && self.chr(self.idx() - 2) == KEY_Q
        {
            self.is_corect = false;
            return;
        }
        let entry = charset[at as usize];
        self.k = self.idx() - 1;
        self.j = entry.len() as i32 - 1;
        while self.j >= 0 {
            if entry[self.j as usize] != self.chr(self.k) {
                self.is_corect = false;
                return;
            }
            self.k -= 1;
            if self.k < 0 {
                break;
            }
            self.j -= 1;
        }

        // limit marks after "c", "t"
        if self.is_corect
            && entry.len() > 1
            && (self.is_key_f(mark_key) || self.is_key_x(mark_key) || self.is_key_r(mark_key))
        {
            if entry[1] == KEY_C || entry[1] == KEY_T {
                self.is_corect = false;
            } else if entry.len() > 2 && entry[2] == KEY_T {
                self.is_corect = false;
            }
        }

        if self.is_corect && self.k >= 0 && self.chr(self.k) == self.chr(self.k + 1) {
            self.is_corect = false;
        }
    }

    fn find_and_calculate_vowel(&mut self, for_grammar: bool) {
        self.vowel_count = 0;
        self.vsi = 0;
        self.vei = 0;
        self.iii = self.idx() - 1;
        while self.iii >= 0 {
            let iii = self.iii;
            if is_consonant(self.chr(iii)) {
                if self.vowel_count > 0 {
                    break;
                }
            } else {
                if self.vowel_count == 0 {
                    self.vei = iii as u8;
                }
                if !for_grammar
                    && iii - 1 >= 0
                    && ((self.chr(iii) == KEY_I && self.chr(iii - 1) == KEY_G)
                        || (self.chr(iii) == KEY_U && self.chr(iii - 1) == KEY_Q))
                {
                    break;
                }
                self.vsi = iii as u8;
                self.vowel_count = self.vowel_count.wrapping_add(1);
            }
            self.iii -= 1;
        }
        // the "u" of "qu" is not a vowel
        if self.vsi() - 1 >= 0 && self.chr(self.vsi()) == KEY_U && self.chr(self.vsi() - 1) == KEY_Q
        {
            self.vsi = self.vsi.wrapping_add(1);
            self.vowel_count = self.vowel_count.wrapping_sub(1);
        }
    }

    fn remove_mark(&mut self) {
        self.find_and_calculate_vowel(true);
        self.is_changed = false;
        if self.idx() > 0 {
            self.i = self.vsi();
            while self.i <= self.vei() {
                if self.tw(self.i) & MARK_MASK != 0 {
                    self.and_tw(self.i, !MARK_MASK);
                    self.is_changed = true;
                }
                self.i += 1;
            }
        }
        if self.is_changed {
            self.hook.code = code::WILL_PROCESS;
            self.set_bpc(0);
            self.i = self.idx() - 1;
            while self.i >= self.vsi() {
                self.set_bpc(self.bpc() + 1);
                let v = self.get(self.tw(self.i));
                self.set_data(self.idx() - 1 - self.i, v);
                self.i -= 1;
            }
            self.set_ncc(self.bpc());
        } else {
            self.hook.code = code::DO_NOTHING;
        }
    }

    fn can_has_end_consonant(&mut self) -> bool {
        let vo = vowel_combine(self.chr(self.vsi()));
        self.ii = 0;
        while (self.ii as usize) < vo.len() {
            let entry = vo[self.ii as usize];
            self.kk = self.vsi();
            self.iii = 1;
            while (self.iii as usize) < entry.len() {
                let kk = self.kk;
                if kk > self.vei()
                    || (self.chr(kk) | (self.tw(kk) & TONE_MASK) | (self.tw(kk) & TONEW_MASK))
                        != entry[self.iii as usize]
                {
                    break;
                }
                self.kk += 1;
                self.iii += 1;
            }
            if self.iii as usize >= entry.len() {
                return entry[0] == 1;
            }
            self.ii += 1;
        }
        false
    }

    fn set_mark_at(&mut self, at: i32, bpc: i32) {
        self.vwsm = at as u8;
        self.set_bpc(bpc);
    }

    fn handle_modern_mark(&mut self) {
        let idx = self.idx();
        // default
        self.set_mark_at(self.vei(), idx - self.vei());

        let (vsi, vei) = (self.vsi(), self.vei());
        let c = |s: &Self, i: i32| s.chr(i);
        // rule 2
        if self.vowel_count == 3
            && ((c(self, vsi) == KEY_O && c(self, vsi + 1) == KEY_A && c(self, vsi + 2) == KEY_I)
                || (c(self, vsi) == KEY_U
                    && c(self, vsi + 1) == KEY_Y
                    && c(self, vsi + 2) == KEY_U)
                || (c(self, vsi) == KEY_O
                    && c(self, vsi + 1) == KEY_E
                    && c(self, vsi + 2) == KEY_O)
                || (c(self, vsi) == KEY_U
                    && c(self, vsi + 1) == KEY_Y
                    && c(self, vsi + 2) == KEY_A))
        {
            self.set_mark_at(vsi + 1, idx - (vsi + 1));
        } else if (c(self, vsi) == KEY_O && c(self, vsi + 1) == KEY_I)
            || (c(self, vsi) == KEY_A && c(self, vsi + 1) == KEY_I)
            || (c(self, vsi) == KEY_U && c(self, vsi + 1) == KEY_I)
        {
            self.set_mark_at(vsi, idx - vsi);
        } else if c(self, vei - 1) == KEY_A && c(self, vei) == KEY_Y {
            self.set_mark_at(vei - 1, (idx - vei) + 1);
        } else if c(self, vsi) == KEY_U && c(self, vsi + 1) == KEY_O {
            self.set_mark_at(vsi + 1, idx - (vsi + 1));
        } else if c(self, vsi + 1) == KEY_O || c(self, vsi + 1) == KEY_U {
            self.set_mark_at(vei - 1, (idx - vei) + 1);
        } else if c(self, vsi) == KEY_O || c(self, vsi) == KEY_U {
            self.set_mark_at(vei, idx - vei);
        }

        // rule 3.1: "iê", "yê", "uô", "ươ".
        // Fix: OpenKey tests `TypingWord[VSI+1] & (KEY_E | TONE_MASK)`, bits of a key code, where
        // it means "the next letter is ê".
        let next = self.tw(vsi + 1);
        let next_is_e_circumflex = next & CHAR_MASK == KEY_E && next & TONE_MASK != 0;
        if (c(self, vsi) == KEY_I && next_is_e_circumflex)
            || (c(self, vsi) == KEY_Y && next_is_e_circumflex)
            || (c(self, vsi) == KEY_U && next == (KEY_O | TONE_MASK))
            || (self.tw(vsi) == (KEY_U | TONEW_MASK) && next == (KEY_O | TONEW_MASK))
        {
            if vsi + 2 < idx {
                let after = c(self, vsi + 2);
                if [KEY_P, KEY_T, KEY_M, KEY_N, KEY_O, KEY_U, KEY_I, KEY_C].contains(&after) {
                    self.set_mark_at(vsi + 1, idx - (vsi + 1));
                } else {
                    self.set_mark_at(vsi, idx - vsi);
                }
            } else {
                self.set_mark_at(vsi, idx - vsi);
            }
        }
        // rule 3.2 (only its last condition can hold)
        else if c(self, vsi) == KEY_U && next == (KEY_U | TONEW_MASK) {
            self.set_mark_at(vsi, idx - vsi);
        }

        // rule 4
        if self.vowel_count == 2 {
            if (c(self, vsi) == KEY_I && c(self, vsi + 1) == KEY_A)
                || (c(self, vsi) == KEY_I && c(self, vsi + 1) == KEY_U)
                || (c(self, vsi) == KEY_I && c(self, vsi + 1) == KEY_O)
            {
                if vsi == 0 || c(self, vsi - 1) != KEY_G {
                    self.set_mark_at(vsi, idx - vsi);
                } else {
                    self.set_mark_at(vsi + 1, idx - (vsi + 1));
                }
            } else if c(self, vsi) == KEY_U && c(self, vsi + 1) == KEY_A {
                if vsi == 0 || c(self, vsi - 1) != KEY_Q {
                    if vei + 1 >= idx || !self.can_has_end_consonant() {
                        self.set_mark_at(vsi, idx - vsi);
                    }
                } else {
                    self.set_mark_at(vsi + 1, idx - (vsi + 1));
                }
            } else if c(self, vsi) == KEY_O && c(self, vsi + 1) == KEY_O {
                self.set_mark_at(vei, idx - vei);
            }
        }
    }

    fn handle_old_mark(&mut self) {
        let idx = self.idx();
        // default
        if self.vowel_count == 0 && self.chr(self.vei()) == KEY_I {
            self.vwsm = self.vei;
        } else {
            self.vwsm = self.vsi;
        }
        self.set_bpc(idx - self.vwsm());

        // rule 2
        if self.vowel_count == 3
            || (self.vei() + 1 < idx
                && is_consonant(self.chr(self.vei() + 1))
                && self.can_has_end_consonant())
        {
            self.set_mark_at(self.vsi() + 1, idx - (self.vsi() + 1));
        }

        // rule 3
        self.ii = self.vsi();
        while self.ii <= self.vei() {
            let ii = self.ii;
            if (self.chr(ii) == KEY_E && self.tw(ii) & TONE_MASK != 0)
                || (self.chr(ii) == KEY_O && self.tw(ii) & TONEW_MASK != 0)
            {
                self.set_mark_at(ii, idx - ii);
                break;
            }
            self.ii += 1;
        }

        self.set_ncc(self.bpc());
    }

    fn insert_mark(&mut self, mark_mask: u32, can_modify_flag: bool) {
        self.vowel_count = 0;
        if can_modify_flag {
            self.hook.code = code::WILL_PROCESS;
        }
        self.set_bpc(0);
        self.set_ncc(0);

        self.find_and_calculate_vowel(false);
        self.vwsm = 0;

        // where the mark goes
        if self.vowel_count == 1 {
            self.vwsm = self.vei;
            self.set_bpc(self.idx() - self.vei());
        } else {
            if self.config.modern_orthography {
                self.handle_modern_mark();
            } else {
                self.handle_old_mark();
            }
            let at_vei = self.tw(self.vei());
            if at_vei & TONE_MASK != 0 || at_vei & TONEW_MASK != 0 {
                self.vwsm = self.vei;
            }
        }

        self.kk = self.idx() - 1 - self.vsi();
        if self.tw(self.vwsm()) & mark_mask != 0 {
            // the same mark again: remove it and give the key back
            self.and_tw(self.vwsm(), !MARK_MASK);
            if can_modify_flag {
                self.hook.code = code::RESTORE;
            }
            self.ii = self.vsi();
            while self.ii < self.idx() {
                self.and_tw(self.ii, !MARK_MASK);
                let v = self.get(self.tw(self.ii));
                self.set_data(self.kk, v);
                self.kk -= 1;
                self.ii += 1;
            }
            self.temp_disable_key = true;
        } else {
            self.and_tw(self.vwsm(), !MARK_MASK);
            self.or_tw(self.vwsm(), mark_mask);
            self.ii = self.vsi();
            while self.ii < self.idx() {
                if self.ii != self.vwsm() {
                    self.and_tw(self.ii, !MARK_MASK);
                }
                let v = self.get(self.tw(self.ii));
                self.set_data(self.kk, v);
                self.kk -= 1;
                self.ii += 1;
            }
            self.set_bpc(self.idx() - self.vsi());
        }
        self.set_ncc(self.bpc());
    }

    fn insert_d(&mut self) {
        self.hook.code = code::WILL_PROCESS;
        self.set_bpc(0);
        self.ii = self.idx() - 1;
        while self.ii >= 0 {
            let ii = self.ii;
            self.set_bpc(self.bpc() + 1);
            if self.chr(ii) == KEY_D {
                if self.tw(ii) & TONE_MASK != 0 {
                    // "dd" again: back to "d"
                    self.hook.code = code::RESTORE;
                    self.and_tw(ii, !TONE_MASK);
                    let v = self.tw(ii);
                    self.set_data(self.idx() - 1 - ii, v);
                    self.temp_disable_key = true;
                } else {
                    self.or_tw(ii, TONE_MASK);
                    let v = self.get(self.tw(ii));
                    self.set_data(self.idx() - 1 - ii, v);
                }
                break;
            }
            let v = self.get(self.tw(ii));
            self.set_data(self.idx() - 1 - ii, v);
            self.ii -= 1;
        }
        self.set_ncc(self.bpc());
    }

    fn insert_aoe(&mut self, data: u32) {
        self.find_and_calculate_vowel(false);

        // remove the w tone
        self.ii = self.vsi();
        while self.ii <= self.vei() {
            self.and_tw(self.ii, !TONEW_MASK);
            self.ii += 1;
        }

        self.hook.code = code::WILL_PROCESS;
        self.set_bpc(0);

        self.ii = self.idx() - 1;
        while self.ii >= 0 {
            let ii = self.ii;
            self.set_bpc(self.bpc() + 1);
            if self.chr(ii) == data {
                if self.tw(ii) & TONE_MASK != 0 {
                    // the same key again: back to the plain letter
                    self.hook.code = code::RESTORE;
                    self.and_tw(ii, !TONE_MASK);
                    let v = self.tw(ii);
                    self.set_data(self.idx() - 1 - ii, v);
                    if data != KEY_O {
                        // "thoòng"
                        self.temp_disable_key = true;
                    }
                } else {
                    self.or_tw(ii, TONE_MASK);
                    if !self.is_key_d(data) {
                        self.and_tw(ii, !TONEW_MASK);
                    }
                    let v = self.get(self.tw(ii));
                    self.set_data(self.idx() - 1 - ii, v);
                }
                break;
            }
            let v = self.get(self.tw(ii));
            self.set_data(self.idx() - 1 - ii, v);
            self.ii -= 1;
        }
        self.set_ncc(self.bpc());
    }

    fn insert_w(&mut self) {
        self.is_restored_w = false;
        self.find_and_calculate_vowel(false);

        // remove the ^ tone
        self.ii = self.vsi();
        while self.ii <= self.vei() {
            self.and_tw(self.ii, !TONE_MASK);
            self.ii += 1;
        }

        let idx = self.idx();
        let vsi = self.vsi();
        if self.vowel_count > 1 {
            self.set_bpc(idx - vsi);
            self.set_ncc(self.bpc());

            let first_w = self.tw(vsi) & TONEW_MASK != 0;
            if (first_w && self.tw(vsi + 1) & TONEW_MASK != 0)
                || (first_w && self.chr(vsi + 1) == KEY_I)
                || (first_w && self.chr(vsi + 1) == KEY_A)
            {
                // w again: remove it and give the key back
                self.hook.code = code::RESTORE;
                self.ii = vsi;
                while self.ii < idx {
                    self.and_tw(self.ii, !TONEW_MASK);
                    let v = self.get(self.tw(self.ii)) & !STANDALONE_MASK;
                    self.set_data(idx - 1 - self.ii, v);
                    self.ii += 1;
                }
                self.is_restored_w = true;
                self.temp_disable_key = true;
            } else {
                self.hook.code = code::WILL_PROCESS;
                let (a, b) = (self.chr(vsi), self.chr(vsi + 1));
                if a == KEY_U && b == KEY_O {
                    if vsi - 2 >= 0 && self.tw(vsi - 2) == KEY_T && self.tw(vsi - 1) == KEY_H {
                        self.or_tw(vsi + 1, TONEW_MASK);
                        if vsi + 2 < idx && self.chr(vsi + 2) == KEY_N {
                            self.or_tw(vsi, TONEW_MASK);
                        }
                    } else if vsi - 1 >= 0 && self.tw(vsi - 1) == KEY_Q {
                        self.or_tw(vsi + 1, TONEW_MASK);
                    } else {
                        self.or_tw(vsi, TONEW_MASK);
                        self.or_tw(vsi + 1, TONEW_MASK);
                    }
                } else if (a == KEY_U && b == KEY_A)
                    || (a == KEY_U && b == KEY_I)
                    || (a == KEY_U && b == KEY_U)
                    || (a == KEY_O && b == KEY_I)
                {
                    self.or_tw(vsi, TONEW_MASK);
                } else if (a == KEY_I && b == KEY_O) || (a == KEY_O && b == KEY_A) {
                    self.or_tw(vsi + 1, TONEW_MASK);
                } else {
                    self.temp_disable_key = true;
                    self.is_changed = false;
                    self.hook.code = code::DO_NOTHING;
                }

                self.ii = vsi;
                while self.ii < idx {
                    let v = self.get(self.tw(self.ii));
                    self.set_data(idx - 1 - self.ii, v);
                    self.ii += 1;
                }
            }
            return;
        }

        self.hook.code = code::WILL_PROCESS;
        self.set_bpc(0);

        self.ii = idx - 1;
        while self.ii >= 0 {
            let ii = self.ii;
            if ii < vsi {
                break;
            }
            self.set_bpc(self.bpc() + 1);
            match self.chr(ii) {
                KEY_A | KEY_U | KEY_O => {
                    let w = self.tw(ii);
                    if w & TONEW_MASK != 0 {
                        // w again: give the key back
                        if w & STANDALONE_MASK != 0 {
                            self.hook.code = code::WILL_PROCESS;
                            let caps = if w & CAPS_MASK != 0 { CAPS_MASK } else { 0 };
                            if self.chr(ii) == KEY_U {
                                self.set_tw(ii, KEY_W | caps);
                            } else if self.chr(ii) == KEY_O {
                                self.hook.code = code::RESTORE;
                                self.set_tw(ii, KEY_O | caps);
                                self.is_restored_w = true;
                            }
                            let v = self.tw(ii);
                            self.set_data(idx - 1 - ii, v);
                        } else {
                            self.hook.code = code::RESTORE;
                            self.and_tw(ii, !TONEW_MASK);
                            let v = self.tw(ii);
                            self.set_data(idx - 1 - ii, v);
                            self.is_restored_w = true;
                        }
                        self.temp_disable_key = true;
                    } else {
                        self.or_tw(ii, TONEW_MASK);
                        self.and_tw(ii, !TONE_MASK);
                        let v = self.get(self.tw(ii));
                        self.set_data(idx - 1 - ii, v);
                    }
                }
                _ => {
                    let v = self.get(self.tw(ii));
                    self.set_data(idx - 1 - ii, v);
                }
            }
            self.ii -= 1;
        }
        self.set_ncc(self.bpc());
    }

    fn reverse_last_standalone_char(&mut self, key_code: u32, is_caps: bool) {
        self.hook.code = code::WILL_PROCESS;
        self.set_bpc(0);
        self.set_ncc(1);
        self.hook.ext_code = 4;
        let last = self.idx() - 1;
        self.set_tw(
            last,
            key_code | TONEW_MASK | STANDALONE_MASK | if is_caps { CAPS_MASK } else { 0 },
        );
        let v = self.get(self.tw(last));
        self.set_data(0, v);
    }

    /// `w` that changes no vowel: `ư` at the start of a word or after a consonant that takes
    /// it, and back to `w` when typed again.
    fn check_for_standalone_char(&mut self, data: u32, is_caps: bool) {
        let key_will_reverse = KEY_U;
        let last = self.idx() - 1;
        // OpenKey reads `TypingWord[-1]` here when the word is empty.
        if self.idx() > 0 && self.chr(last) == key_will_reverse && self.tw(last) & TONEW_MASK != 0 {
            self.hook.code = code::WILL_PROCESS;
            self.set_bpc(1);
            self.set_ncc(1);
            self.set_tw(last, data | if is_caps { CAPS_MASK } else { 0 });
            let v = self.get(self.tw(last));
            self.set_data(0, v);
            return;
        }

        if self.idx() == 0 {
            self.insert_key(data, is_caps, false);
            self.reverse_last_standalone_char(key_will_reverse, is_caps);
            return;
        } else if self.idx() == 1 {
            self.i = 0;
            while (self.i as usize) < STANDALONE_W_BAD.len() {
                if self.chr(0) == STANDALONE_W_BAD[self.i as usize] {
                    self.insert_key(data, is_caps, true);
                    return;
                }
                self.i += 1;
            }
            self.insert_key(data, is_caps, false);
            self.reverse_last_standalone_char(key_will_reverse, is_caps);
            return;
        } else if self.idx() == 2 {
            self.i = 0;
            while (self.i as usize) < DOUBLE_W_ALLOWED.len() {
                let pair = DOUBLE_W_ALLOWED[self.i as usize];
                if self.chr(0) == pair[0] && self.chr(1) == pair[1] {
                    self.insert_key(data, is_caps, false);
                    self.reverse_last_standalone_char(key_will_reverse, is_caps);
                    return;
                }
                self.i += 1;
            }
            self.insert_key(data, is_caps, true);
            return;
        }

        self.insert_key(data, is_caps, true);
    }

    fn handle_main_key(&mut self, data: u32, is_caps: bool) {
        // z: remove the mark
        if self.is_key_z(data) {
            self.remove_mark();
            if !self.is_changed {
                self.insert_key(data, is_caps, true);
            }
            return;
        }

        // d
        if self.is_key_d(data) {
            self.is_corect = false;
            self.is_changed = false;
            self.k = self.idx();
            self.i = 0;
            while (self.i as usize) < CONSONANT_D.len() {
                if (self.idx() as usize) < CONSONANT_D[self.i as usize].len() {
                    self.i += 1;
                    continue;
                }
                self.is_corect = true;
                self.check_correct_vowel(CONSONANT_D, self.i, data);

                // allow d after a consonant
                if !self.is_corect
                    && self.idx() - 2 >= 0
                    && self.chr(self.idx() - 1) == KEY_D
                    && is_consonant(self.chr(self.idx() - 2))
                {
                    self.is_corect = true;
                }
                if self.is_corect {
                    self.is_changed = true;
                    self.insert_d();
                    break;
                }
                self.i += 1;
            }
            if !self.is_changed {
                self.insert_key(data, is_caps, true);
            }
            return;
        }

        // tone mark
        if self.is_mark_key(data) {
            for (_, charset) in VOWEL_FOR_MARK {
                self.is_corect = false;
                self.is_changed = false;
                self.k = self.idx();
                self.l = 0;
                while (self.l as usize) < charset.len() {
                    if (self.idx() as usize) < charset[self.l as usize].len() {
                        self.l += 1;
                        continue;
                    }
                    self.is_corect = true;
                    self.check_correct_vowel(charset, self.l, data);
                    if self.is_corect {
                        self.is_changed = true;
                        let mark = if self.is_key_s(data) {
                            Some(MARK1_MASK)
                        } else if self.is_key_f(data) {
                            Some(MARK2_MASK)
                        } else if self.is_key_r(data) {
                            Some(MARK3_MASK)
                        } else if self.is_key_x(data) {
                            Some(MARK4_MASK)
                        } else if self.is_key_j(data) {
                            Some(MARK5_MASK)
                        } else {
                            None
                        };
                        if let Some(mark) = mark {
                            self.insert_mark(mark, true);
                        }
                        break;
                    }
                    self.l += 1;
                }
                if self.is_corect {
                    break;
                }
            }
            if !self.is_changed {
                self.insert_key(data, is_caps, true);
            }
            return;
        }

        // vowel modification
        if self.is_vni() {
            self.i = self.idx() - 1;
            while self.i >= 0 {
                let c = self.chr(self.i);
                if c == KEY_O || c == KEY_A || c == KEY_E {
                    self.vei = self.i as u8;
                    break;
                }
                self.i -= 1;
            }
        }

        self.key_for_aeo = if !self.is_vni() {
            data as u16
        } else if data == KEY_7 || data == KEY_8 {
            KEY_W as u16
        } else if data == KEY_6 {
            self.tw(self.vei()) as u16
        } else {
            data as u16
        };
        let key_for_aeo = u32::from(self.key_for_aeo);
        let charset = vowel(key_for_aeo);
        self.is_corect = false;
        self.is_changed = false;
        self.k = self.idx();
        self.i = 0;
        while (self.i as usize) < charset.len() {
            if (self.idx() as usize) < charset[self.i as usize].len() {
                self.i += 1;
                continue;
            }
            self.is_corect = true;
            self.check_correct_vowel(charset, self.i, data);

            if self.is_corect {
                self.is_changed = true;
                if self.is_key_double(data) {
                    self.insert_aoe(key_for_aeo);
                } else if self.is_key_w(data) {
                    if self.is_vni() {
                        self.j = self.idx() - 1;
                        while self.j >= 0 {
                            let c = self.chr(self.j);
                            if c == KEY_O || c == KEY_U || c == KEY_A || c == KEY_E {
                                self.vei = self.j as u8;
                                break;
                            }
                            self.j -= 1;
                        }
                        let vei = self.vei();
                        if (data == KEY_7
                            && self.chr(vei) == KEY_A
                            && (vei - 1 < 0 || self.chr(vei - 1) != KEY_U))
                            || (data == KEY_8 && (self.chr(vei) == KEY_O || self.chr(vei) == KEY_U))
                        {
                            // Fix: OpenKey lets the digit through to the screen without
                            // keeping it in the word, so the next mark or backspace lands
                            // one character off ("a73" → "aả").
                            self.is_changed = false;
                            break;
                        }
                    }
                    self.insert_w();
                }
                break;
            }
            self.i += 1;
        }

        if !self.is_changed {
            if data == KEY_W {
                self.check_for_standalone_char(data, is_caps);
            } else {
                self.insert_key(data, is_caps, true);
            }
        }
    }

    /// `vKeyHandleEvent`.
    fn handle_event(&mut self, mouse: bool, data: u32, caps_status: u8, other_control_key: bool) {
        if mouse {
            self.is_caps = false;
            self.hook.code = code::DO_NOTHING;
            self.hook.ext_code = 1;
            self.start_new_session();
            return;
        }
        self.is_caps = caps_status == 1 || caps_status == 2;
        if (is_number_key(data) && caps_status == 1)
            || other_control_key
            || self.is_word_break(data)
            || (self.index == 0 && is_number_key(data))
        {
            // a symbol, a shortcut or a key that moves the cursor: the word is over
            self.hook.code = code::DO_NOTHING;
            self.hook.ext_code = 1;
            self.start_new_session();
        } else if data == KEY_SPACE {
            self.hook.code = code::DO_NOTHING;
            self.word_ended = true;
        } else if data == KEY_DELETE {
            self.hook.code = code::DO_NOTHING;
            self.hook.ext_code = 2;
            if self.word_ended {
                // back before the space: the word there is not ours any more
                self.start_new_session();
                return;
            }
            if self.index > 0 {
                self.index -= 1;
                if let Some(first) = self.long_word_helper.pop() {
                    self.i = MAX_BUFF as i32 - 1;
                    while self.i > 0 {
                        self.typing_word[self.i as usize] = self.typing_word[self.i as usize - 1];
                        self.i -= 1;
                    }
                    self.typing_word[0] = first;
                    self.index += 1;
                }
                if self.config.check_spelling {
                    self.check_spelling();
                }
            }
            self.set_bpc(0);
            self.set_ncc(0);
            if self.index == 0 {
                self.start_new_session();
            } else {
                // the marks may have to move
                self.check_grammar(1);
            }
        } else {
            if self.word_ended {
                self.hook.ext_code = 0;
                self.start_new_session();
            }

            if !self.is_special_key(data) || self.temp_disable_key {
                self.hook.code = code::DO_NOTHING;
                self.set_bpc(0);
                self.set_ncc(0);
                self.hook.ext_code = 3;
                self.insert_key(data, self.is_caps, true);
            } else {
                self.hook.code = code::DO_NOTHING;
                self.hook.ext_code = 3;
                self.handle_main_key(data, self.is_caps);
            }

            if !self.is_key_d(data) {
                if self.hook.code == code::DO_NOTHING {
                    self.check_grammar(-1);
                } else {
                    self.check_grammar(0);
                }
            }

            if self.hook.code == code::RESTORE {
                self.insert_key(data, self.is_caps, true);
            }
        }
    }
}

fn vowel(key: u32) -> &'static [&'static [u32]] {
    VOWEL
        .iter()
        .find(|(k, _)| *k == key)
        .map_or(&[], |(_, v)| *v)
}

fn vowel_combine(key: u32) -> &'static [&'static [u32]] {
    VOWEL_COMBINE
        .iter()
        .find(|(k, _)| *k == key)
        .map_or(&[], |(_, v)| *v)
}
