//! The typing engine: a line-by-line port of OpenKey's `Engine.cpp`.
//!
//! It deliberately keeps the original's structure and quirks, including its shared loop
//! variables (`i`, `j`, `k`…, which some functions leave behind for others to read), byte-sized
//! counters that wrap, and word buffers that are never cleared, so that it reacts to every key
//! exactly as OpenKey does. It was checked event by event against the C++ engine; the golden
//! tests (`tests/golden.rs`) keep it that way.
//!
//! On top of that port, OpenKey's bugs are fixed; the comments marked "Fix:" say where, and the
//! README lists them.

// Conditions are kept in OpenKey's form, so they can be compared with the original line by line.
#![allow(
    clippy::nonminimal_bool,
    clippy::if_same_then_else,
    clippy::int_plus_one
)]

use std::cell::Cell;

use crate::codes::{get_character_code, CodeTable};
use crate::keys::*;
use crate::macros::Macros;
use crate::tables::*;

/// The typing method ("kiểu gõ").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InputType {
    #[default]
    Telex = 0,
    Vni = 1,
    /// Telex without `[`, `]` and standalone `w`.
    SimpleTelex1 = 2,
    /// Telex without `[` and `]`.
    SimpleTelex2 = 3,
}

impl InputType {
    pub const ALL: [InputType; 4] = [
        InputType::Telex,
        InputType::Vni,
        InputType::SimpleTelex1,
        InputType::SimpleTelex2,
    ];
}

/// Engine settings, named after OpenKey's `v…` globals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub input_type: InputType,
    pub code_table: CodeTable,
    /// `vFreeMark`: don't move tone marks to their correct vowel.
    pub free_mark: bool,
    /// `vCheckSpelling`: stop transforming a word once it can't be Vietnamese.
    pub check_spelling: bool,
    /// `vUseModernOrthography`: `hoà`, `thuý` instead of `hòa`, `thúy`.
    pub modern_orthography: bool,
    /// `vQuickTelex`: `cc` → `ch`, `gg` → `gi`, `kk` → `kh`, `nn` → `ng`, `qq` → `qu`, `pp` → `ph`,
    /// `tt` → `th`, `uu` → `ươ`.
    pub quick_telex: bool,
    /// `vRestoreIfWrongSpelling`: put the typed keys back when a word ends misspelled.
    pub restore_if_wrong_spelling: bool,
    /// `vUseMacro`.
    pub use_macro: bool,
    /// `vAutoCapsMacro`: `Btw` → `By the way`, `BTW` → `BY THE WAY`.
    pub auto_caps_macro: bool,
    /// `vUpperCaseFirstChar`: capitalize the first letter of a sentence.
    pub upper_case_first_char: bool,
    /// `vAllowConsonantZFWJ`.
    pub allow_consonant_zfwj: bool,
    /// `vQuickStartConsonant`: `f` → `ph`, `j` → `gi`, `w` → `qu` at the start of a word.
    pub quick_start_consonant: bool,
    /// `vQuickEndConsonant`: `g` → `ng`, `h` → `nh`, `k` → `ch` at the end of a word.
    pub quick_end_consonant: bool,
}

impl Default for Config {
    /// OpenKey's defaults.
    fn default() -> Self {
        Self {
            input_type: InputType::Telex,
            code_table: CodeTable::Unicode,
            free_mark: false,
            check_spelling: true,
            modern_orthography: true,
            quick_telex: false,
            restore_if_wrong_spelling: true,
            use_macro: true,
            auto_caps_macro: false,
            upper_case_first_char: false,
            allow_consonant_zfwj: false,
            quick_start_consonant: false,
            quick_end_consonant: false,
        }
    }
}

/// What the platform layer must do after an event (OpenKey's `HoolCodeState`).
pub mod code {
    /// Let the key through.
    pub const DO_NOTHING: u8 = 0;
    /// Swallow the key, send `backspace_count` backspaces, then `char_data`.
    pub const WILL_PROCESS: u8 = 1;
    pub const BREAK_WORD: u8 = 2;
    /// Like [`WILL_PROCESS`], then also send the key itself.
    pub const RESTORE: u8 = 3;
    /// Swallow the key, send `backspace_count` backspaces, `macro_data`, then the key itself.
    pub const REPLACE_MACRO: u8 = 4;
    /// Like [`RESTORE`], then start a new word.
    pub const RESTORE_AND_START_NEW_SESSION: u8 = 5;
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
    /// Entries are keys (with [`CAPS_MASK`]) or, with [`CHAR_CODE_MASK`], code-table characters.
    pub char_data: [u32; MAX_BUFF],
    /// The keys of the current macro candidate.
    pub macro_key: Vec<u32>,
    /// The expansion to send for [`code::REPLACE_MACRO`].
    pub macro_data: Vec<u32>,
}

impl Default for HookState {
    fn default() -> Self {
        Self {
            code: code::DO_NOTHING,
            backspace_count: 0,
            new_char_count: 0,
            ext_code: 0,
            char_data: [0; MAX_BUFF],
            macro_key: Vec::new(),
            macro_data: Vec::new(),
        }
    }
}

/// Internal counters, exposed so tests can compare them with the C++ engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Internals {
    pub index: u8,
    pub state_index: u8,
    pub temp_disable_key: bool,
    pub space_count: i32,
    pub typing_states: usize,
    pub special_chars: usize,
    pub check_spelling: bool,
}

const BREAK_CODE: [u32; 18] = [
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
];

/// Punctuation keys typed as part of the line ("special characters").
const CHAR_KEY_CODE: [u32; 21] = [
    KEY_BACKQUOTE,
    KEY_1,
    KEY_2,
    KEY_3,
    KEY_4,
    KEY_5,
    KEY_6,
    KEY_7,
    KEY_8,
    KEY_9,
    KEY_0,
    KEY_MINUS,
    KEY_EQUALS,
    KEY_LEFT_BRACKET,
    KEY_RIGHT_BRACKET,
    KEY_BACK_SLASH,
    KEY_SEMICOLON,
    KEY_QUOTE,
    KEY_COMMA,
    KEY_DOT,
    KEY_SLASH,
];

const MACRO_BREAK_CODE: [u32; 9] = [
    KEY_RETURN,
    KEY_COMMA,
    KEY_DOT,
    KEY_SLASH,
    KEY_SEMICOLON,
    KEY_QUOTE,
    KEY_BACK_SLASH,
    KEY_MINUS,
    KEY_EQUALS,
];

/// Keys for: sắc, huyền, hỏi, ngã, nặng, â, ô, ê, w, đ, remove mark.
const PROCESSING_CHAR: [[u32; 11]; 4] = [
    [
        KEY_S, KEY_F, KEY_R, KEY_X, KEY_J, KEY_A, KEY_O, KEY_E, KEY_W, KEY_D, KEY_Z,
    ],
    [
        KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_6, KEY_6, KEY_7, KEY_8, KEY_9, KEY_0,
    ],
    [
        KEY_S, KEY_F, KEY_R, KEY_X, KEY_J, KEY_A, KEY_O, KEY_E, KEY_W, KEY_D, KEY_Z,
    ],
    [
        KEY_S, KEY_F, KEY_R, KEY_X, KEY_J, KEY_A, KEY_O, KEY_E, KEY_W, KEY_D, KEY_Z,
    ],
];

/// What an out-of-range read of a word buffer yields. OpenKey reads neighbouring memory there,
/// so its result is unpredictable; see [`Engine::out_of_range_reads`].
const OUT_OF_RANGE: u32 = 0xFFFF;

/// The typing engine.
#[derive(Clone, Debug)]
pub struct Engine {
    config: Config,
    macros: Macros,
    /// `vCheckSpelling` as it currently is: the user can turn it off temporarily.
    check_spelling: bool,
    hook: HookState,

    typing_word: [u32; MAX_BUFF],
    index: u8,
    long_word_helper: Vec<u32>,
    typing_states: Vec<Vec<u32>>,
    typing_states_data: Vec<u32>,
    key_states: [u32; MAX_BUFF],
    state_index: u8,

    temp_disable_key: bool,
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
    space_count: i32,
    has_handled_macro: bool,
    upper_case_status: u8,
    is_char_key_code: bool,
    special_char: Vec<u32>,
    use_spell_checking_before: bool,
    has_handle_quick_consonant: bool,
    will_temp_off_engine: bool,
    spelling_ok: bool,
    spelling_flag: bool,
    spelling_vowel_ok: bool,
    spelling_end_index: u8,
    out_of_range_reads: Cell<u32>,

    /// Fix: every key typed for the current word, including those a double key undid
    /// (OpenKey's `KeyStates` drops them).
    raw_keys: Vec<u32>,
    /// Fix: `raw_keys` holds the whole word: it was typed from its first key, without
    /// backspace or coming back to it from the history.
    raw_complete: bool,
    /// Fix: a double key undid a transformation by accident in this word ("coffee", "tests").
    accidental_undo: bool,
    /// Fix: a key just undid its own transformation ("ss"); deliberate only if the word ends
    /// here or the same key follows ("sss").
    pending_undo: Option<u32>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new(Config::default())
    }
}

impl Engine {
    /// A fresh engine (OpenKey's state at startup, after `vKeyInit`).
    pub fn new(config: Config) -> Self {
        let mut engine = Self {
            macros: Macros::new(config.code_table),
            check_spelling: config.check_spelling,
            config,
            hook: HookState::default(),
            typing_word: [0; MAX_BUFF],
            index: 0,
            long_word_helper: Vec::new(),
            typing_states: Vec::new(),
            typing_states_data: Vec::new(),
            key_states: [0; MAX_BUFF],
            state_index: 0,
            temp_disable_key: false,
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
            space_count: 0,
            has_handled_macro: false,
            upper_case_status: 0,
            is_char_key_code: false,
            special_char: Vec::new(),
            use_spell_checking_before: false,
            has_handle_quick_consonant: false,
            will_temp_off_engine: false,
            spelling_ok: false,
            spelling_flag: false,
            spelling_vowel_ok: false,
            spelling_end_index: 0,
            out_of_range_reads: Cell::new(0),
            raw_keys: Vec::new(),
            raw_complete: false,
            accidental_undo: false,
            pending_undo: None,
        };
        engine.init();
        engine
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Change the settings (OpenKey sets its globals, then calls `vSetCheckSpelling`).
    pub fn set_config(&mut self, config: Config) {
        self.macros.set_code_table(config.code_table);
        self.check_spelling = config.check_spelling;
        self.config = config;
        self.use_spell_checking_before = self.check_spelling;
    }

    pub fn macros(&self) -> &Macros {
        &self.macros
    }

    pub fn macros_mut(&mut self) -> &mut Macros {
        &mut self.macros
    }

    /// The answer to the last event.
    pub fn hook(&self) -> &HookState {
        &self.hook
    }

    /// How many times the engine read outside its word buffer. OpenKey has undefined behaviour
    /// at those points, so its answers can differ from this engine's afterwards.
    pub fn out_of_range_reads(&self) -> u32 {
        self.out_of_range_reads.get()
    }

    pub fn internals(&self) -> Internals {
        Internals {
            index: self.index,
            state_index: self.state_index,
            temp_disable_key: self.temp_disable_key,
            space_count: self.space_count,
            typing_states: self.typing_states.len(),
            special_chars: self.special_char.len(),
            check_spelling: self.check_spelling,
        }
    }

    /// A key was pressed (`vKeyHandleEvent(Keyboard, KeyDown, …)`). `caps_status`: 0 none,
    /// 1 shift, 2 caps lock. `other_control_key`: command, control, option… is held.
    pub fn key_down(&mut self, key: u32, caps_status: u8, other_control_key: bool) -> &HookState {
        self.handle_event(false, key & CHAR_MASK, caps_status, other_control_key);
        &self.hook
    }

    /// The mouse was clicked (`vKeyHandleEvent(Mouse, MouseDown, 0)`).
    pub fn mouse_down(&mut self) -> &HookState {
        self.handle_event(true, 0, 0, false);
        &self.hook
    }

    /// A key was pressed in English mode, when macros work there too (`vEnglishMode`).
    pub fn english_mode_key_down(
        &mut self,
        key: u32,
        is_caps: bool,
        other_control_key: bool,
    ) -> &HookState {
        self.english_mode(false, key & CHAR_MASK, is_caps, other_control_key);
        &self.hook
    }

    /// Toggle spell checking until the word ends (`vTempOffSpellChecking`, on Control).
    pub fn temp_off_spell_checking(&mut self) {
        if self.use_spell_checking_before {
            self.check_spelling = !self.check_spelling;
        }
    }

    /// Stop transforming until the word ends (`vTempOffEngine`, on Command/Alt).
    pub fn temp_off_engine(&mut self, off: bool) {
        self.will_temp_off_engine = off;
    }

    /// Start a new word without touching the word history (`startNewSession`).
    pub fn start_new_session(&mut self) {
        self.clear_raw_word();
        self.set_index(0);
        self.hook.backspace_count = 0;
        self.hook.new_char_count = 0;
        self.temp_disable_key = false;
        self.state_index = 0;
        self.has_handled_macro = false;
        self.has_handle_quick_consonant = false;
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
    fn ncc(&self) -> i32 {
        i32::from(self.hook.new_char_count)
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
        get_character_code(data, self.config.code_table)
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
                KEY_W,
                KEY_E,
                KEY_R,
                KEY_O,
                KEY_LEFT_BRACKET,
                KEY_RIGHT_BRACKET,
                KEY_A,
                KEY_S,
                KEY_D,
                KEY_F,
                KEY_J,
                KEY_Z,
                KEY_X,
            ]
            .contains(&key),
            InputType::Vni => is_number_key(key),
            InputType::SimpleTelex1 | InputType::SimpleTelex2 => [
                KEY_W, KEY_E, KEY_R, KEY_O, KEY_A, KEY_S, KEY_D, KEY_F, KEY_J, KEY_Z, KEY_X,
            ]
            .contains(&key),
        }
    }
    fn is_quick_telex_key(&self, key: u32) -> bool {
        self.idx() > 0
            && [KEY_C, KEY_G, KEY_K, KEY_N, KEY_Q, KEY_P, KEY_T].contains(&key)
            && self.tw(self.idx() - 1) & 0xFFFF == key
    }

    // ---- Engine.cpp ----------------------------------------------------------------------

    /// `vKeyInit`.
    fn init(&mut self) {
        self.index = 0;
        self.state_index = 0;
        self.use_spell_checking_before = self.check_spelling;
        self.typing_states_data.clear();
        self.typing_states.clear();
        self.long_word_helper.clear();
    }

    fn is_word_break(&mut self, mouse: bool, data: u32) -> bool {
        if mouse {
            return true;
        }
        self.i = 0;
        while (self.i as usize) < BREAK_CODE.len() {
            if BREAK_CODE[self.i as usize] == data {
                return true;
            }
            self.i += 1;
        }
        false
    }

    fn is_macro_break_code(&mut self, data: u32) -> bool {
        self.i = 0;
        while (self.i as usize) < MACRO_BREAK_CODE.len() {
            if MACRO_BREAK_CODE[self.i as usize] == data {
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

    fn check_spelling(&mut self, force_check_vowel: bool) {
        self.spelling_ok = false;
        self.spelling_vowel_ok = true;
        self.spelling_end_index = self.index;

        if self.idx() > 0 && self.chr(self.idx() - 1) == KEY_RIGHT_BRACKET {
            self.spelling_end_index = (self.idx() - 1) as u8;
        }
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
                        let c = entry[self.j as usize];
                        let quick = if self.config.quick_start_consonant {
                            END_CONSONANT_MASK
                        } else {
                            0
                        };
                        let allow = if self.config.allow_consonant_zfwj {
                            CONSONANT_ALLOW_MASK
                        } else {
                            0
                        };
                        if end > self.j
                            && (c & !quick) != self.chr(self.j)
                            && (c & !allow) != self.chr(self.j)
                        {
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
                if self.k - self.j > 1 && force_check_vowel {
                    let vowel_set = vowel_combine(self.chr(self.j));
                    self.l = 0;
                    while (self.l as usize) < vowel_set.len() {
                        let entry = vowel_set[self.l as usize];
                        self.spelling_flag = false;
                        self.ii = 1;
                        while (self.ii as usize) < entry.len() {
                            let at = self.j + self.ii - 1;
                            if at < end
                                && entry[self.ii as usize]
                                    != (self.chr(at)
                                        | (self.tw(at) & TONEW_MASK)
                                        | (self.tw(at) & TONE_MASK))
                            {
                                self.spelling_flag = true;
                                break;
                            }
                            self.ii += 1;
                        }
                        let at = self.j + self.ii - 1;
                        if self.spelling_flag
                            || (self.k < end && entry[0] == 0)
                            || (at < end && !is_consonant(self.chr(at)))
                        {
                            self.l += 1;
                            continue;
                        }
                        self.spelling_vowel_ok = true;
                        break;
                    }
                } else if !is_consonant(self.chr(self.j)) {
                    self.spelling_vowel_ok = true;
                }

                // the last consonant
                self.ii = 0;
                while (self.ii as usize) < END_CONSONANT_TABLE.len() {
                    let entry = END_CONSONANT_TABLE[self.ii as usize];
                    self.spelling_flag = false;
                    self.j = 0;
                    while (self.j as usize) < entry.len() {
                        let quick = if self.config.quick_end_consonant {
                            END_CONSONANT_MASK
                        } else {
                            0
                        };
                        if end > self.k + self.j
                            && (entry[self.j as usize] & !quick) != self.chr(self.k + self.j)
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

        if self.check_spelling && check_spelling {
            self.check_spelling(false);
        }

        // allow d after a consonant
        if key_code == KEY_D && self.idx() - 2 >= 0 && is_consonant(self.chr(self.idx() - 2)) {
            self.temp_disable_key = false;
        }
    }

    fn insert_state(&mut self, key_code: u32, is_caps: bool) {
        let value = key_code | if is_caps { CAPS_MASK } else { 0 };
        if usize::from(self.state_index) >= MAX_BUFF {
            self.iii = 0;
            while self.iii < MAX_BUFF as i32 - 1 {
                self.key_states[self.iii as usize] = self.key_states[self.iii as usize + 1];
                self.iii += 1;
            }
            self.key_states[usize::from(self.state_index) - 1] = value;
        } else {
            self.key_states[usize::from(self.state_index)] = value;
            self.state_index += 1;
        }
    }

    /// Save the current word to the history, so backspace can come back to it.
    fn save_word(&mut self) {
        if self.hook.code != code::REPLACE_MACRO {
            if self.index > 0 {
                if !self.long_word_helper.is_empty() {
                    self.typing_states_data.clear();
                    self.i = 0;
                    while (self.i as usize) < self.long_word_helper.len() {
                        if self.i != 0 && (self.i as usize).is_multiple_of(MAX_BUFF) {
                            self.typing_states.push(self.typing_states_data.clone());
                            self.typing_states_data.clear();
                        }
                        self.typing_states_data
                            .push(self.long_word_helper[self.i as usize]);
                        self.i += 1;
                    }
                    self.typing_states.push(self.typing_states_data.clone());
                    self.long_word_helper.clear();
                }
                self.typing_states_data.clear();
                self.i = 0;
                while self.i < self.idx() {
                    self.typing_states_data.push(self.tw(self.i));
                    self.i += 1;
                }
                self.typing_states.push(self.typing_states_data.clone());
            }
        } else {
            self.typing_states_data.clear();
            self.i = 0;
            while (self.i as usize) < self.hook.macro_data.len() {
                if self.i != 0 && (self.i as usize).is_multiple_of(MAX_BUFF) {
                    self.typing_states.push(self.typing_states_data.clone());
                    self.typing_states_data.clear();
                }
                self.typing_states_data
                    .push(self.hook.macro_data[self.i as usize]);
                self.i += 1;
            }
            self.typing_states.push(self.typing_states_data.clone());
        }
    }

    fn save_word_repeat(&mut self, key_code: u32, count: i32) {
        self.typing_states_data.clear();
        self.i = 0;
        while self.i < count {
            self.typing_states_data.push(key_code);
            self.i += 1;
        }
        self.typing_states.push(self.typing_states_data.clone());
    }

    fn save_special_char(&mut self) {
        self.typing_states_data = self.special_char.clone();
        self.i = self.special_char.len() as i32;
        self.typing_states.push(self.typing_states_data.clone());
        self.special_char.clear();
    }

    fn restore_last_typing_state(&mut self) {
        self.clear_raw_word();
        let Some(data) = self.typing_states.pop() else {
            return;
        };
        self.typing_states_data = data;
        let Some(&first) = self.typing_states_data.first() else {
            return;
        };
        if first == KEY_SPACE {
            self.space_count = self.typing_states_data.len() as i32;
            self.index = 0;
        } else if CHAR_KEY_CODE.contains(&(first & 0xFFFF)) {
            self.index = 0;
            self.special_char = self.typing_states_data.clone();
            self.check_spelling(false);
        } else {
            self.i = 0;
            while (self.i as usize) < self.typing_states_data.len() {
                let v = self.typing_states_data[self.i as usize];
                self.set_tw(self.i, v);
                self.i += 1;
            }
            self.index = self.typing_states_data.len() as u8;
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
        let quick = if self.config.quick_end_consonant {
            END_CONSONANT_MASK
        } else {
            0
        };
        while self.j >= 0 {
            if (entry[self.j as usize] & !quick) != self.chr(self.k) {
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

    fn check_for_standalone_char(&mut self, data: u32, is_caps: bool, key_will_reverse: u32) {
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

        // standalone w → ư
        if self.idx() > 0 && self.chr(last) == KEY_U && key_will_reverse == KEY_O {
            self.insert_key(key_will_reverse, is_caps, true);
            self.reverse_last_standalone_char(key_will_reverse, is_caps);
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

    fn upper_case_first_character(&mut self) {
        if self.typing_word[0] & CAPS_MASK == 0 {
            self.hook.code = code::WILL_PROCESS;
            self.set_bpc(0);
            self.set_ncc(1);
            self.typing_word[0] |= CAPS_MASK;
            let v = self.get(self.typing_word[0]);
            self.set_data(0, v);
            self.upper_case_status = 0;
            if self.config.use_macro {
                if let Some(first) = self.hook.macro_key.first_mut() {
                    *first |= CAPS_MASK;
                }
            }
        }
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

        if data == KEY_LEFT_BRACKET {
            self.check_for_standalone_char(data, is_caps, KEY_O);
            return;
        }
        if data == KEY_RIGHT_BRACKET {
            self.check_for_standalone_char(data, is_caps, KEY_U);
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
            if data == KEY_W && self.config.input_type != InputType::SimpleTelex1 {
                self.check_for_standalone_char(data, is_caps, KEY_U);
            } else {
                self.insert_key(data, is_caps, true);
            }
        }
    }

    fn handle_quick_telex(&mut self, data: u32, is_caps: bool) {
        let [first, second] = quick_telex(data);
        let caps = if is_caps { CAPS_MASK } else { 0 };
        self.hook.code = code::WILL_PROCESS;
        self.set_bpc(1);
        self.set_ncc(2);
        self.set_data(1, first | caps);
        self.set_data(0, second | caps);
        self.insert_key(second, is_caps, false);
    }

    fn check_restore_if_wrong_spelling(&mut self, handle_code: u8) -> bool {
        self.ii = 0;
        while self.ii < self.idx() {
            let w = self.tw(self.ii);
            if !is_consonant(self.chr(self.ii))
                && (w & MARK_MASK != 0 || w & TONE_MASK != 0 || w & TONEW_MASK != 0)
            {
                self.hook.code = handle_code;
                self.set_bpc(self.idx());
                self.set_ncc(i32::from(self.state_index));
                self.i = 0;
                while self.i < i32::from(self.state_index) {
                    let v = self.key_states[self.i as usize];
                    self.set_tw(self.i, v);
                    self.set_data(i32::from(self.state_index) - 1 - self.i, v);
                    self.i += 1;
                }
                self.index = self.state_index;
                return true;
            }
            self.ii += 1;
        }
        false
    }

    fn check_quick_consonant(&mut self) -> bool {
        if self.idx() <= 1 {
            return false;
        }
        self.l = 0;
        if self.idx() > 0 {
            if self.config.quick_start_consonant {
                if let Some([first, second]) = quick_start_consonant(self.chr(0)) {
                    self.hook.code = code::RESTORE;
                    self.set_bpc(self.idx());
                    self.set_ncc(self.idx() + 1);
                    if self.idx() < MAX_BUFF as i32 - 1 {
                        self.set_index(self.idx() + 1);
                    }
                    self.i = self.idx() - 1;
                    while self.i >= 2 {
                        let v = self.tw(self.i - 1);
                        self.set_tw(self.i, v);
                        self.i -= 1;
                    }
                    let caps0 = self.tw(0) & CAPS_MASK != 0;
                    let caps2 = self.tw(2) & CAPS_MASK != 0;
                    self.set_tw(1, second | if caps0 && caps2 { CAPS_MASK } else { 0 });
                    self.set_tw(0, first | if caps0 { CAPS_MASK } else { 0 });
                    self.l = 1;
                }
            }
            let last = self.idx() - 1;
            if self.config.quick_end_consonant && last - 1 >= 0 && !is_consonant(self.chr(last - 1))
            {
                if let Some([first, second]) = quick_end_consonant(self.chr(last)) {
                    self.hook.code = code::RESTORE;
                    if self.l == 1 {
                        self.set_ncc(self.ncc() + 1);
                    } else {
                        self.set_bpc(1);
                        self.set_ncc(2);
                    }
                    if self.idx() < MAX_BUFF as i32 - 1 {
                        self.set_index(self.idx() + 1);
                    }
                    let idx = self.idx();
                    let caps = if self.tw(idx - 2) & CAPS_MASK != 0 {
                        CAPS_MASK
                    } else {
                        0
                    };
                    self.set_tw(idx - 1, second | caps);
                    self.set_tw(idx - 2, first | caps);
                    self.l = 1;
                }
            }
            if self.l == 1 {
                self.has_handle_quick_consonant = true;
                self.i = self.idx() - 1;
                while self.i >= 0 {
                    let v = self.get(self.tw(self.i));
                    self.set_data(self.idx() - 1 - self.i, v);
                    self.i -= 1;
                }
                return true;
            }
        }
        false
    }

    fn find_macro_into_hook(&mut self) -> bool {
        let mut key = std::mem::take(&mut self.hook.macro_key);
        let found = self.macros.find(&mut key, self.config.auto_caps_macro);
        self.hook.macro_key = key;
        match found {
            Some(data) => {
                self.hook.macro_data = data;
                true
            }
            None => false,
        }
    }

    fn english_mode(&mut self, mouse: bool, data: u32, is_caps: bool, other_control_key: bool) {
        self.hook.code = code::DO_NOTHING;
        if mouse || (other_control_key && !is_caps) {
            self.hook.macro_key.clear();
            self.will_temp_off_engine = false;
        } else if data == KEY_SPACE {
            if !self.has_handled_macro && self.find_macro_into_hook() {
                self.hook.code = code::REPLACE_MACRO;
                self.set_bpc(self.hook.macro_key.len() as i32);
            }
            self.hook.macro_key.clear();
            self.will_temp_off_engine = false;
        } else if data == KEY_DELETE {
            if self.hook.macro_key.pop().is_none() {
                self.will_temp_off_engine = false;
            }
        } else if self.is_word_break(false, data) && !CHAR_KEY_CODE.contains(&data) {
            self.hook.macro_key.clear();
            self.will_temp_off_engine = false;
        } else if !self.will_temp_off_engine {
            self.hook
                .macro_key
                .push(data | if is_caps { CAPS_MASK } else { 0 });
        }
    }

    /// `vKeyHandleEvent`.
    fn handle_event(&mut self, mouse: bool, data: u32, caps_status: u8, other_control_key: bool) {
        if mouse {
            // Fix: OpenKey ends the word and may answer with a restore, which the app cannot
            // apply (the cursor moved) and ignores; the engine then keeps the old word and
            // attaches the next key to it.
            self.mouse_new_word();
            return;
        }
        self.is_caps = caps_status == 1 || caps_status == 2;
        let caps = |s: &Self| if s.is_caps { CAPS_MASK } else { 0 };
        if (is_number_key(data) && caps_status == 1)
            || other_control_key
            || self.is_word_break(mouse, data)
            || (self.index == 0 && is_number_key(data))
        {
            self.hook.code = code::DO_NOTHING;
            self.set_bpc(0);
            self.set_ncc(0);
            self.hook.ext_code = 1;

            if self.config.use_macro
                && self.is_macro_break_code(data)
                && !self.has_handled_macro
                && self.find_macro_into_hook()
            {
                self.hook.code = code::REPLACE_MACRO;
                self.set_bpc(self.hook.macro_key.len() as i32);
                self.has_handled_macro = true;
            } else if (self.config.quick_start_consonant || self.config.quick_end_consonant)
                && !self.temp_disable_key
                && self.is_macro_break_code(data)
            {
                self.check_quick_consonant();
            } else if self.config.restore_if_wrong_spelling && self.is_word_break(mouse, data) {
                if !self.temp_disable_key && self.check_spelling {
                    self.check_spelling(true);
                }
                if self.temp_disable_key
                    && !self.check_restore_if_wrong_spelling(code::RESTORE_AND_START_NEW_SESSION)
                    && !self.restore_raw_word(code::RESTORE_AND_START_NEW_SESSION)
                {
                    self.hook.code = code::DO_NOTHING;
                }
            }

            self.is_char_key_code = !mouse && CHAR_KEY_CODE.contains(&data);
            if !self.is_char_key_code {
                self.special_char.clear();
                self.typing_states.clear();
            } else {
                if self.space_count > 0 {
                    self.save_word_repeat(KEY_SPACE, self.space_count);
                    self.space_count = 0;
                } else {
                    self.save_word();
                }
                self.special_char.push(data | caps(self));
                self.hook.ext_code = 3;
            }

            if self.hook.code == code::DO_NOTHING {
                self.start_new_session();
                self.check_spelling = self.use_spell_checking_before;
                self.will_temp_off_engine = false;
            } else if self.hook.code == code::REPLACE_MACRO || self.has_handle_quick_consonant {
                self.index = 0;
            }

            if self.config.use_macro {
                if self.is_char_key_code {
                    self.hook.macro_key.push(data | caps(self));
                } else {
                    self.hook.macro_key.clear();
                }
            }

            if self.config.upper_case_first_char {
                self.upper_case_status = if data == KEY_DOT {
                    1
                } else if data == KEY_ENTER || data == KEY_RETURN {
                    2
                } else {
                    0
                };
            }
        } else if data == KEY_SPACE {
            if !self.temp_disable_key && self.check_spelling {
                self.check_spelling(true);
            }
            if self.config.use_macro && !self.has_handled_macro && self.find_macro_into_hook() {
                self.hook.code = code::REPLACE_MACRO;
                self.set_bpc(self.hook.macro_key.len() as i32);
                self.space_count += 1;
                self.has_handled_macro = true;
            } else if (self.config.quick_start_consonant || self.config.quick_end_consonant)
                && !self.temp_disable_key
                && self.check_quick_consonant()
            {
                self.space_count += 1;
            } else if self.config.restore_if_wrong_spelling
                && self.temp_disable_key
                && !self.has_handled_macro
            {
                if !self.check_restore_if_wrong_spelling(code::RESTORE)
                    && !self.restore_raw_word(code::RESTORE)
                {
                    self.hook.code = code::DO_NOTHING;
                }
                self.space_count += 1;
            } else {
                self.hook.code = code::DO_NOTHING;
                self.space_count += 1;
            }
            if self.config.use_macro {
                self.hook.macro_key.clear();
            }
            if self.config.upper_case_first_char && self.upper_case_status == 1 {
                self.upper_case_status = 2;
            }
            if self.space_count == 1 {
                if !self.special_char.is_empty() {
                    self.save_special_char();
                } else {
                    self.save_word();
                }
            }
            self.check_spelling = self.use_spell_checking_before;
            self.will_temp_off_engine = false;
        } else if data == KEY_DELETE {
            self.hook.code = code::DO_NOTHING;
            self.hook.ext_code = 2;
            if !self.special_char.is_empty() {
                self.special_char.pop();
                if self.special_char.is_empty() {
                    self.restore_last_typing_state();
                }
            } else if self.space_count > 0 {
                self.space_count -= 1;
                if self.space_count == 0 {
                    self.restore_last_typing_state();
                }
            } else {
                self.clear_raw_word();
                if self.state_index > 0 {
                    self.state_index -= 1;
                }
                if self.index > 0 {
                    self.index -= 1;
                    if let Some(first) = self.long_word_helper.pop() {
                        self.i = MAX_BUFF as i32 - 1;
                        while self.i > 0 {
                            self.typing_word[self.i as usize] =
                                self.typing_word[self.i as usize - 1];
                            self.i -= 1;
                        }
                        self.typing_word[0] = first;
                        self.index += 1;
                    }
                    if self.check_spelling {
                        self.check_spelling(false);
                    }
                }
                if self.config.use_macro {
                    self.hook.macro_key.pop();
                }

                self.set_bpc(0);
                self.set_ncc(0);
                self.hook.ext_code = 2;
                if self.index == 0 {
                    self.start_new_session();
                    self.special_char.clear();
                    self.restore_last_typing_state();
                } else {
                    self.check_grammar(1);
                    // Fix: OpenKey leaves the macro key behind when marks move here.
                    if self.config.use_macro && self.hook.code == code::WILL_PROCESS {
                        self.replace_macro_key_tail(self.bpc() - 1, self.ncc());
                    }
                }
            }
        } else {
            if self.will_temp_off_engine {
                self.hook.code = code::DO_NOTHING;
                self.hook.ext_code = 3;
                return;
            }
            if self.space_count > 0 {
                self.set_bpc(0);
                self.set_ncc(0);
                self.hook.ext_code = 0;
                self.start_new_session();
                self.save_word_repeat(KEY_SPACE, self.space_count);
                self.space_count = 0;
            } else if !self.special_char.is_empty() {
                self.save_special_char();
            }

            self.insert_state(data, self.is_caps);
            self.track_raw_key(data, self.is_caps);

            if !self.is_special_key(data) || self.temp_disable_key {
                if self.config.quick_telex && self.is_quick_telex_key(data) {
                    self.handle_quick_telex(data, self.is_caps);
                    // Fix: OpenKey leaves the macro key without the new letters.
                    if self.config.use_macro {
                        self.replace_macro_key_tail(self.bpc(), self.ncc());
                    }
                    return;
                }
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

            if !self.config.free_mark && !self.is_key_d(data) {
                if self.hook.code == code::DO_NOTHING {
                    self.check_grammar(-1);
                } else {
                    self.check_grammar(0);
                }
            }

            if self.hook.code == code::RESTORE {
                self.insert_key(data, self.is_caps, true);
                self.state_index = self.state_index.wrapping_sub(1);
                self.note_undo(data);
            }

            if self.config.use_macro {
                if self.hook.code == code::DO_NOTHING {
                    self.hook.macro_key.push(data | caps(self));
                } else if self.hook.code == code::WILL_PROCESS {
                    // Fix: OpenKey reads from `_index - backspaceCount`, one past the new
                    // letters (and past the buffer for a 32-key word).
                    self.replace_macro_key_tail(self.bpc(), self.ncc());
                } else if self.hook.code == code::RESTORE {
                    // the restored letters, then the key itself
                    self.replace_macro_key_tail(self.bpc(), self.ncc() + 1);
                }
            }

            if self.config.upper_case_first_char {
                if self.index == 1 && self.upper_case_status == 2 {
                    self.upper_case_first_character();
                }
                self.upper_case_status = 0;
            }

            // [ and ]
            let is_bracket = |k: u32| k == KEY_LEFT_BRACKET || k == KEY_RIGHT_BRACKET;
            if is_bracket(data)
                && (is_bracket(self.hook.char_data[0] & 0xFFFF)
                    || self.config.input_type == InputType::SimpleTelex1
                    || self.config.input_type == InputType::SimpleTelex2)
            {
                let processed = if self.hook.code == code::WILL_PROCESS {
                    self.bpc()
                } else {
                    0
                };
                if self.idx() - processed > 0 {
                    self.index -= 1;
                    self.save_word();
                }
                self.index = 0;
                self.temp_disable_key = false;
                self.state_index = 0;
                self.clear_raw_word();
                self.hook.ext_code = 3;
                self.special_char.push(data | caps(self));
            }
        }
    }
}

// ---- fixes ------------------------------------------------------------------------------------

impl Engine {
    /// What OpenKey does for a mouse click when there is nothing to restore.
    fn mouse_new_word(&mut self) {
        self.is_caps = false;
        self.hook.code = code::DO_NOTHING;
        self.set_bpc(0);
        self.set_ncc(0);
        self.hook.ext_code = 1;
        self.is_char_key_code = false;
        self.special_char.clear();
        self.typing_states.clear();
        self.start_new_session();
        self.check_spelling = self.use_spell_checking_before;
        self.will_temp_off_engine = false;
        if self.config.use_macro {
            self.hook.macro_key.clear();
        }
        if self.config.upper_case_first_char {
            self.upper_case_status = 0;
        }
    }

    /// Stop tracking the raw keys until the next word.
    fn clear_raw_word(&mut self) {
        self.raw_keys.clear();
        self.raw_complete = false;
        self.accidental_undo = false;
        self.pending_undo = None;
    }

    /// Record a key of the current word, and decide whether the previous key's undo was
    /// deliberate: "sss" is (it types "ss"), "ffe" is not ("coffee").
    fn track_raw_key(&mut self, data: u32, is_caps: bool) {
        if self.index == 0 {
            // a new word
            self.clear_raw_word();
            self.raw_complete = true;
        }
        if !self.raw_complete {
            return;
        }
        if let Some(undo_key) = self.pending_undo.take() {
            if undo_key != data {
                self.accidental_undo = true;
            }
        }
        self.raw_keys
            .push(data | if is_caps { CAPS_MASK } else { 0 });
    }

    /// `data` just undid a transformation ("ss" → "s").
    fn note_undo(&mut self, data: u32) {
        if !self.raw_complete {
            return;
        }
        let len = self.raw_keys.len();
        let previous = len.checked_sub(2).map(|i| self.raw_keys[i] & CHAR_MASK);
        if previous == Some(data) {
            self.pending_undo = Some(data);
        } else {
            // the same key earlier in the word, not right before: "tests"
            self.accidental_undo = true;
        }
    }

    /// Fix: at the end of a word that an accidental undo left misspelled, type back every key
    /// ("cofee" → "coffee"). OpenKey restores from `KeyStates`, which lost the undone key.
    fn restore_raw_word(&mut self, handle_code: u8) -> bool {
        if !self.raw_complete
            || !self.accidental_undo
            || self.index == 0
            || self.raw_keys.len() < usize::from(self.index)
            || !self.long_word_helper.is_empty()
            || self.raw_keys.len() > MAX_BUFF
            || self.raw_keys.len() == usize::from(self.index)
                && self.raw_keys[..] == self.typing_word[..self.raw_keys.len()]
            || self.current_word_is_valid()
        {
            return false;
        }
        let raw = std::mem::take(&mut self.raw_keys);
        self.hook.code = handle_code;
        self.set_bpc(self.idx());
        self.set_ncc(raw.len() as i32);
        for (n, &key) in raw.iter().enumerate() {
            self.typing_word[n] = key;
            self.hook.char_data[raw.len() - 1 - n] = key;
        }
        self.index = raw.len() as u8;
        self.accidental_undo = false;
        true
    }

    /// Spell-check the current word without disturbing the engine's state.
    fn current_word_is_valid(&mut self) -> bool {
        let saved = (
            self.spelling_ok,
            self.spelling_vowel_ok,
            self.spelling_flag,
            self.spelling_end_index,
            (self.i, self.ii, self.j, self.k, self.l),
            (self.vsi, self.vei),
            self.temp_disable_key,
        );
        self.check_spelling(true);
        let valid = !self.temp_disable_key;
        (
            self.spelling_ok,
            self.spelling_vowel_ok,
            self.spelling_flag,
            self.spelling_end_index,
            (self.i, self.ii, self.j, self.k, self.l),
            (self.vsi, self.vei),
            self.temp_disable_key,
        ) = saved;
        valid
    }

    /// Replace the last `removed` entries of the macro key with the word's last `added` letters.
    fn replace_macro_key_tail(&mut self, removed: i32, added: i32) {
        for _ in 0..removed.max(0) {
            self.hook.macro_key.pop();
        }
        let start = (self.idx() - added).max(0);
        for n in start..self.idx() {
            let v = self.tw(n);
            self.hook.macro_key.push(v);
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

fn quick_telex(key: u32) -> [u32; 2] {
    QUICK_TELEX
        .iter()
        .find(|(k, _)| *k == key)
        .map_or([0, 0], |(_, v)| *v)
}

fn quick_start_consonant(key: u32) -> Option<[u32; 2]> {
    QUICK_START_CONSONANT
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
}

fn quick_end_consonant(key: u32) -> Option<[u32; 2]> {
    QUICK_END_CONSONANT
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
}
