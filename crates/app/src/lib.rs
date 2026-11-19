//! NVRKey's platform-independent app logic, ported from OpenKey's app (`OpenKey.mm`): for each key or click, what
//! to send to the focused application, plus the language hotkeys, per-app memory and settings.
//!
//! The platform layer turns its events into [`Event`]s, gives them to a [`Driver`] with a
//! [`Host`] that answers questions about the system, then performs the returned [`Output`]:
//! the [`Action`]s first, then the original event unless it is swallowed.

mod hotkey;
mod settings;
mod store;

use nvrkey_engine::keys::*;
use nvrkey_engine::{code, CodeTable, Engine, Macros, SmartSwitch};

pub use hotkey::Hotkey;
pub use settings::Settings;
pub use store::Store;

/// Modifier bits, in the order of macOS's `CGEventFlags` (shifted right by 16), which OpenKey's
/// hotkey logic compares numerically.
pub mod modifiers {
    pub const CAPS_LOCK: u32 = 1 << 0;
    pub const SHIFT: u32 = 1 << 1;
    pub const CONTROL: u32 = 1 << 2;
    pub const OPTION: u32 = 1 << 3;
    pub const COMMAND: u32 = 1 << 4;
    /// macOS sets it for the arrow keys too.
    pub const NUMERIC_PAD: u32 = 1 << 5;
    pub const HELP: u32 = 1 << 6;
    pub const FN: u32 = 1 << 7;
    /// Keys held with these don't type: the engine ends the word.
    pub const OTHER_CONTROL: u32 = CONTROL | OPTION | COMMAND | NUMERIC_PAD | HELP | FN;
}

/// An input event, with macOS key codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    KeyDown {
        key: u32,
        modifiers: u32,
    },
    KeyUp {
        key: u32,
        modifiers: u32,
    },
    /// A modifier was pressed or released; `modifiers` is the new state.
    FlagsChanged {
        key: u32,
        modifiers: u32,
    },
    /// A click or drag: the cursor may have moved.
    MouseDown,
}

/// Something to send to the focused application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Backspace,
    /// Shift + left arrow: select the character before the cursor.
    SelectLeft,
    /// Type this text (UTF-16; legacy code tables use one unit per byte).
    Text(Vec<u16>),
    /// Press and release a key (macOS key code), with shift or without.
    Key {
        key: u32,
        shift: bool,
    },
}

/// Something the app around the driver should know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The language or code table changed (by hotkey or per-app memory): update the menu, save.
    SettingsChanged,
    /// The per-app memory changed: save it.
    SmartSwitchChanged,
    /// Beep (the language switched, and the switch key asks for it).
    Beep,
    /// The quick-convert hotkey: convert the clipboard with [`Driver::convert`].
    QuickConvert,
}

/// The answer to an event.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    /// Swallow the event (otherwise it continues to the application, after the actions).
    pub swallow: bool,
    pub actions: Vec<Action>,
    pub notices: Vec<Notice>,
}

/// What the driver asks the system, when it needs to.
pub trait Host {
    /// The frontmost application's bundle identifier (or name).
    fn front_app(&mut self) -> String;
    /// Spotlight's window is on screen: replace by selecting, not with backspaces.
    fn spotlight_visible(&mut self) -> bool;
    /// The current keyboard layout is for English (OpenKey only types Vietnamese then, when
    /// [`Settings::other_language`] is on).
    fn keyboard_is_english(&mut self) -> bool;
}

/// Apps that need U+200C rather than U+202F as the invisible character.
const NICE_SPACE_APPS: &[&str] = &["com.sublimetext.3", "com.sublimetext.2"];
/// Apps where one backspace deletes a letter and its combining mark (Unicode compound), by
/// prefix.
const UNICODE_COMPOUND_APPS: &[&str] = &[
    "com.apple.",
    "com.google.Chrome",
    "com.brave.Browser",
    "com.microsoft.edgemac.Dev",
    "com.microsoft.edgemac.Beta",
    "com.microsoft.Edge.Dev",
    "com.microsoft.Edge",
];
/// Apps without the browser workaround (they replace by selecting).
const NO_RECOMMEND_WORKAROUND_APPS: &[&str] = &["com.apple.Spotlight"];
/// Terminals, by prefix: no suggestion list eats backspaces there, and the invisible character
/// does harm. A shell without a UTF-8 locale (common over ssh, when the server lacks the Mac's
/// locale) reads its bytes as Meta keys: U+202F starts with 0xE2, Meta-b, "backward word", so
/// the cursor jumps to the start of the word and the rest lands there ("clear" → "aclea").
const TERMINAL_APPS: &[&str] = &[
    "com.apple.Terminal",
    "com.googlecode.iterm2",
    "com.mitchellh.ghostty",
    "net.kovidgoyal.kitty",
    "org.alacritty",
    "io.alacritty",
    "com.github.wez.wezterm",
    "dev.warp.Warp",
    "co.zeit.hyper",
    "org.tabby",
    "com.termius",
    "com.raphaelamorim.rio",
    "dev.commandline.waveterm",
];
/// OpenKey's `_unicodeCompoundMark`.
const UNICODE_COMPOUND_MARKS: [u16; 5] = [0x0301, 0x0300, 0x0309, 0x0303, 0x0323];

/// The app logic around the engine (OpenKey's `OpenKey.mm`).
pub struct Driver {
    engine: Engine,
    settings: Settings,
    smart_switch: SmartSwitch,
    /// `_syncKey`: for VNI Windows and Unicode compound, how many characters each typed letter
    /// took in the application, so that a backspace deletes all of them.
    sync_key: Vec<u8>,
    /// `_lastFlag`: the modifiers held since the last key, to detect modifier-only hotkeys.
    last_modifiers: u32,
    has_just_used_hotkey: bool,
}

impl Driver {
    pub fn new(settings: Settings) -> Self {
        Self {
            engine: Engine::new(settings.engine.clone()),
            settings,
            smart_switch: SmartSwitch::new(),
            sync_key: Vec::new(),
            last_modifiers: 0,
            has_just_used_hotkey: false,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Change the settings. `host` is used to remember the code table for the front app.
    pub fn set_settings(&mut self, settings: Settings, host: &mut dyn Host) -> Vec<Notice> {
        let table_changed = settings.engine.code_table != self.settings.engine.code_table;
        let language_changed = settings.vietnamese != self.settings.vietnamese;
        self.settings = settings;
        self.engine.set_config(self.settings.engine.clone());
        self.engine.start_new_session();
        self.sync_key.clear();
        let mut notices = Vec::new();
        // OpenKey's `OnTableCodeChange` and `OnInputMethodChanged`
        if (table_changed && self.settings.remember_code)
            || (language_changed && self.settings.smart_switch)
        {
            let app = host.front_app();
            self.smart_switch
                .set_app_status(&app, self.settings.app_status());
            notices.push(Notice::SmartSwitchChanged);
        }
        notices
    }

    pub fn macros(&self) -> &Macros {
        self.engine.macros()
    }

    pub fn macros_mut(&mut self) -> &mut Macros {
        self.engine.macros_mut()
    }

    pub fn smart_switch(&self) -> &SmartSwitch {
        &self.smart_switch
    }

    pub fn smart_switch_mut(&mut self) -> &mut SmartSwitch {
        &mut self.smart_switch
    }

    /// Switch between Vietnamese and English (the menu, or the hotkey).
    pub fn toggle_language(&mut self, host: &mut dyn Host) -> Vec<Notice> {
        let mut settings = self.settings.clone();
        settings.vietnamese = !settings.vietnamese;
        let mut notices = self.set_settings(settings, host);
        notices.push(Notice::SettingsChanged);
        notices
    }

    /// Convert text with the quick conversion options.
    pub fn convert(&self, text: &str) -> String {
        nvrkey_engine::convert::convert(text, &self.settings.convert)
    }

    /// The front application changed (`OnActiveAppChanged`): restore its language and code
    /// table.
    pub fn active_app_changed(&mut self, host: &mut dyn Host) -> Vec<Notice> {
        if !self.settings.smart_switch {
            return Vec::new();
        }
        let app = host.front_app();
        let Some(status) = self
            .smart_switch
            .app_status(&app, self.settings.app_status())
        else {
            return vec![Notice::SmartSwitchChanged];
        };
        let mut settings = self.settings.clone();
        settings.vietnamese = status & 1 != 0;
        if self.settings.remember_code {
            if let Some(table) = u8::try_from(status >> 1)
                .ok()
                .and_then(CodeTable::from_index)
            {
                settings.engine.code_table = table;
            }
        }
        if settings == self.settings {
            return Vec::new();
        }
        let mut notices = self.set_settings(settings, host);
        notices.push(Notice::SettingsChanged);
        notices
    }

    /// The cursor may have moved without a click (another space, the app changed…).
    pub fn new_session(&mut self) {
        self.request_new_session();
    }

    fn request_new_session(&mut self) {
        self.engine.mouse_down();
        if self.double_code() {
            self.sync_key.clear();
        }
    }

    /// Code tables where a letter can take two characters (OpenKey's `IS_DOUBLE_CODE`).
    /// Fix: OpenKey leaves out CP 1258, so a backspace deletes half of a toned letter.
    fn double_code(&self) -> bool {
        matches!(
            self.settings.engine.code_table,
            CodeTable::VniWindows | CodeTable::UnicodeCompound | CodeTable::Cp1258
        )
    }

    /// `OpenKeyCallback`.
    pub fn handle(&mut self, event: Event, host: &mut dyn Host) -> Output {
        let mut out = Output::default();

        // hotkeys
        match event {
            Event::KeyDown { key, .. } => {
                let switch = self.settings.switch_key;
                let convert = self.settings.convert_key;
                if switch.key() != Some(key) && convert.key() != Some(key) {
                    self.last_modifiers = 0;
                } else {
                    if switch.key() == Some(key) && switch.matches(self.last_modifiers, key, true) {
                        self.last_modifiers = 0;
                        self.has_just_used_hotkey = true;
                        self.switch_language(host, &mut out);
                        out.swallow = true;
                        return out;
                    }
                    if convert.key() == Some(key) && convert.matches(self.last_modifiers, key, true)
                    {
                        self.last_modifiers = 0;
                        self.has_just_used_hotkey = true;
                        out.notices.push(Notice::QuickConvert);
                        out.swallow = true;
                        return out;
                    }
                }
                self.has_just_used_hotkey = self.last_modifiers != 0;
            }
            Event::FlagsChanged { key, modifiers } => {
                let last = self.last_modifiers;
                if last == 0 || last < modifiers {
                    self.last_modifiers = modifiers;
                } else if last > modifiers {
                    let switch = self.settings.switch_key;
                    let convert = self.settings.convert_key;
                    if switch.matches(last, key, switch.key().is_some()) {
                        self.last_modifiers = 0;
                        self.has_just_used_hotkey = true;
                        self.switch_language(host, &mut out);
                        out.swallow = true;
                        return out;
                    }
                    if convert.matches(last, key, convert.key().is_some()) {
                        self.last_modifiers = 0;
                        self.has_just_used_hotkey = true;
                        out.notices.push(Notice::QuickConvert);
                        out.swallow = true;
                        return out;
                    }
                    if self.settings.temp_off_spelling
                        && !self.has_just_used_hotkey
                        && last & modifiers::CONTROL != 0
                    {
                        self.engine.temp_off_spell_checking();
                    }
                    if self.settings.temp_off_nvrkey
                        && !self.has_just_used_hotkey
                        && last & modifiers::COMMAND != 0
                    {
                        self.engine.temp_off_engine(true);
                    }
                    self.last_modifiers = 0;
                    self.has_just_used_hotkey = false;
                }
                return out;
            }
            Event::KeyUp { .. } | Event::MouseDown => {}
        }

        // English
        if !self.settings.vietnamese {
            if let Event::KeyDown { key, modifiers } = event {
                if self.settings.engine.use_macro && self.settings.macro_in_english_mode {
                    let caps = modifiers & (modifiers::SHIFT | modifiers::CAPS_LOCK) != 0;
                    let other = modifiers & modifiers::OTHER_CONTROL != 0;
                    self.engine.english_mode_key_down(key, caps, other);
                    if self.engine.hook().code == code::REPLACE_MACRO {
                        self.handle_macro(key, modifiers, host, &mut out);
                        out.swallow = true;
                    }
                }
            }
            return out;
        }

        let Event::KeyDown { key, modifiers } = event else {
            if event == Event::MouseDown {
                self.request_new_session();
            }
            return out;
        };

        if self.settings.other_language && !host.keyboard_is_english() {
            return out;
        }

        let caps_status = if modifiers & modifiers::SHIFT != 0 {
            1
        } else if modifiers & modifiers::CAPS_LOCK != 0 {
            2
        } else {
            0
        };
        self.engine
            .key_down(key, caps_status, modifiers & modifiers::OTHER_CONTROL != 0);
        let hook = self.engine.hook();
        match hook.code {
            code::DO_NOTHING => {
                if self.double_code() {
                    // Fix: the engine leaves `ext_code` from the previous key for space, so
                    // OpenKey takes a space after a backspace for another backspace.
                    let ext_code = if key == KEY_SPACE { 3 } else { hook.ext_code };
                    match ext_code {
                        // a word break
                        1 => self.sync_key.clear(),
                        // backspace: delete the rest of a two-character letter
                        2 => {
                            if let Some(&last) = self.sync_key.last() {
                                if last > 1
                                    && (self.settings.engine.code_table
                                        != CodeTable::UnicodeCompound
                                        || !is_unicode_compound_app(&host.front_app()))
                                {
                                    out.actions.push(Action::Backspace);
                                }
                                self.sync_key.pop();
                            }
                        }
                        // a letter
                        3 => self.sync_key.push(1),
                        _ => {}
                    }
                }
            }
            code::WILL_PROCESS | code::RESTORE | code::RESTORE_AND_START_NEW_SESSION => {
                self.replace_word(key, modifiers, host, &mut out);
                out.swallow = true;
            }
            code::REPLACE_MACRO => {
                self.handle_macro(key, modifiers, host, &mut out);
                out.swallow = true;
            }
            _ => out.swallow = true,
        }
        out
    }

    fn switch_language(&mut self, host: &mut dyn Host, out: &mut Output) {
        if self.settings.switch_key.beep() {
            out.notices.push(Notice::Beep);
        }
        out.notices.extend(self.toggle_language(host));
    }

    /// Delete `backspace_count` characters and type the engine's new characters.
    fn replace_word(&mut self, key: u32, modifiers: u32, host: &mut dyn Host, out: &mut Output) {
        let hook = self.engine.hook();
        let mut backspaces = hook.backspace_count;
        let ext_code = hook.ext_code;
        let app = host.front_app();

        // keep browsers' suggestions from eating the backspaces
        if self.use_recommend_workaround(&app, host) && ext_code != 4 {
            if self.settings.fix_chromium_browser && UNICODE_COMPOUND_APPS.contains(&app.as_str()) {
                if backspaces > 0 {
                    self.select_left(&app, out);
                    if backspaces == 1 {
                        backspaces -= 1;
                    }
                }
            } else {
                self.send_empty_character(&app, out);
                backspaces = backspaces.saturating_add(1);
            }
        }
        if self.use_selection_replacement(&app, host) && backspaces > 0 {
            for _ in 0..backspaces {
                self.select_left(&app, out);
            }
            backspaces = 0;
        }
        if backspaces > 0 && usize::from(backspaces) < MAX_BUFF {
            for _ in 0..backspaces {
                self.backspace(&app, out);
            }
        }
        self.send_new_characters(false, key, modifiers, out);
    }

    /// `handleMacro`.
    fn handle_macro(&mut self, key: u32, modifiers: u32, host: &mut dyn Host, out: &mut Output) {
        let app = host.front_app();
        let mut backspaces = usize::from(self.engine.hook().backspace_count);
        if self.use_recommend_workaround(&app, host) {
            self.send_empty_character(&app, out);
            backspaces += 1;
        }
        for _ in 0..backspaces {
            self.backspace(&app, out);
        }
        self.send_new_characters(true, key, modifiers, out);
        // the key that triggered the macro (a word break)
        let shift = modifiers & modifiers::SHIFT != 0;
        self.send_key(key | if shift { CAPS_MASK } else { 0 }, out);
    }

    fn use_recommend_workaround(&self, app: &str, host: &mut dyn Host) -> bool {
        self.settings.fix_recommend_browser
            && !is_terminal(app)
            && !host.spotlight_visible()
            && !NO_RECOMMEND_WORKAROUND_APPS.contains(&app)
    }

    fn use_selection_replacement(&self, app: &str, host: &mut dyn Host) -> bool {
        host.spotlight_visible() || NO_RECOMMEND_WORKAROUND_APPS.contains(&app)
    }

    /// `SendBackspace`.
    fn backspace(&mut self, app: &str, out: &mut Output) {
        out.actions.push(Action::Backspace);
        if self.double_code() {
            if self.sync_key.last().is_some_and(|&n| n > 1)
                && !(self.settings.engine.code_table == CodeTable::UnicodeCompound
                    && is_unicode_compound_app(app))
            {
                out.actions.push(Action::Backspace);
            }
            self.sync_key.pop();
        }
    }

    /// `SendShiftAndLeftArrow`.
    fn select_left(&mut self, app: &str, out: &mut Output) {
        out.actions.push(Action::SelectLeft);
        if self.double_code() {
            if self.sync_key.last().is_some_and(|&n| n > 1)
                && !(self.settings.engine.code_table == CodeTable::UnicodeCompound
                    && is_unicode_compound_app(app))
            {
                out.actions.push(Action::SelectLeft);
            }
            self.sync_key.pop();
        }
    }

    /// `SendEmptyCharacter`.
    fn send_empty_character(&mut self, app: &str, out: &mut Output) {
        if self.double_code() {
            self.sync_key.push(1);
        }
        let ch = if NICE_SPACE_APPS.contains(&app) {
            0x200C
        } else {
            0x202F
        };
        out.actions.push(Action::Text(vec![ch]));
    }

    /// One engine character as the application receives it, counted in `sync_key`.
    fn encode(&mut self, data: u32) -> Vec<u16> {
        let table = self.settings.engine.code_table;
        let double = self.double_code();
        if data & PURE_CHARACTER_MASK != 0 {
            if double {
                self.sync_key.push(1);
            }
            return vec![(data & !PURE_CHARACTER_MASK) as u16];
        }
        if data & CHAR_CODE_MASK == 0 {
            if double {
                self.sync_key.push(1);
            }
            return char_for_key(data & (CHAR_MASK | CAPS_MASK))
                .map(|c| vec![c as u16])
                .unwrap_or_default();
        }
        let code = (data & CHAR_MASK) as u16;
        match table {
            CodeTable::Unicode => vec![code],
            CodeTable::Tcvn3 | CodeTable::VniWindows | CodeTable::Cp1258 => {
                let (low, high) = (code & 0xFF, code >> 8);
                let units = if high > 32 {
                    vec![low, high]
                } else {
                    vec![low]
                };
                if double {
                    self.sync_key.push(units.len() as u8);
                }
                units
            }
            CodeTable::UnicodeCompound => {
                let mark = usize::from(code >> 13);
                let base = code & 0x1FFF;
                if mark > 0 {
                    self.sync_key.push(2);
                    vec![base, UNICODE_COMPOUND_MARKS[mark - 1]]
                } else {
                    self.sync_key.push(1);
                    vec![base]
                }
            }
        }
    }

    /// `SendNewCharString`, and its step-by-step variant.
    fn send_new_characters(
        &mut self,
        from_macro: bool,
        key: u32,
        modifiers: u32,
        out: &mut Output,
    ) {
        let hook = self.engine.hook();
        let code = hook.code;
        let data: Vec<u32> = if from_macro {
            hook.macro_data.clone()
        } else {
            let count = usize::from(hook.new_char_count).min(MAX_BUFF);
            hook.char_data[..count].iter().rev().copied().collect()
        };
        let mut pieces: Vec<Vec<u16>> = data.into_iter().map(|d| self.encode(d)).collect();

        // a restore types the key itself after the word
        let mut control_key = None;
        if code == code::RESTORE || code == code::RESTORE_AND_START_NEW_SESSION {
            let caps = modifiers & (modifiers::SHIFT | modifiers::CAPS_LOCK) != 0;
            match char_for_key(key | if caps { CAPS_MASK } else { 0 }) {
                Some(ch) => {
                    // Fix: OpenKey doesn't count this character in `_syncKey`.
                    if self.double_code() {
                        self.sync_key.push(1);
                    }
                    pieces.push(vec![ch as u16]);
                }
                // Tab, arrows…: send the key after the word
                None => control_key = Some(key),
            }
        }
        if code == code::RESTORE_AND_START_NEW_SESSION {
            self.engine.start_new_session();
        }

        if self.settings.send_key_step_by_step {
            out.actions.extend(
                pieces
                    .into_iter()
                    .filter(|p| !p.is_empty())
                    .map(Action::Text),
            );
        } else {
            let text: Vec<u16> = pieces.concat();
            if !text.is_empty() {
                out.actions.push(Action::Text(text));
            }
        }
        if let Some(key) = control_key {
            self.send_key(key, out);
        }
    }

    /// `SendKeyCode` for a key (not a character code).
    fn send_key(&mut self, data: u32, out: &mut Output) {
        if self.double_code() {
            self.sync_key.push(1);
        }
        out.actions.push(Action::Key {
            key: data & CHAR_MASK,
            shift: data & CAPS_MASK != 0,
        });
    }
}

fn is_terminal(app: &str) -> bool {
    TERMINAL_APPS.iter().any(|p| app.starts_with(p))
}

fn is_unicode_compound_app(app: &str) -> bool {
    UNICODE_COMPOUND_APPS.iter().any(|p| app.starts_with(p))
}

#[cfg(test)]
mod tests;
