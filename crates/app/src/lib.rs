//! NVRKey's platform-independent app logic, ported from OpenKey's app (`OpenKey.mm`): for each
//! key or click, what to send to the focused application, plus the language hotkey and the
//! settings.
//!
//! The platform layer turns its events into [`Event`]s, gives them to a [`Driver`] with a
//! [`Host`] that answers questions about the system, then performs the returned [`Output`]:
//! the [`Action`]s first, then the original event unless it is swallowed.

mod hotkey;
mod settings;
mod store;

use nvrkey_engine::keys::*;
use nvrkey_engine::{code, Engine};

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
    /// Type this text (UTF-16).
    Text(Vec<u16>),
}

/// Something the app around the driver should know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The language changed (by hotkey): update the menu, save.
    SettingsChanged,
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
    /// The current keyboard layout is for English: with another one (Japanese, Russian…),
    /// every key passes through.
    fn keyboard_is_english(&mut self) -> bool;
}

/// Apps that need U+200C rather than U+202F as the invisible character.
const NICE_SPACE_APPS: &[&str] = &["com.sublimetext.3", "com.sublimetext.2"];
/// Apps without the invisible character (they replace by selecting).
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
/// The app logic around the engine (OpenKey's `OpenKey.mm`).
pub struct Driver {
    engine: Engine,
    settings: Settings,
    /// `_lastFlag`: the modifiers held since the last key, to detect a modifier-only hotkey.
    last_modifiers: u32,
}

impl Driver {
    pub fn new(settings: Settings) -> Self {
        Self {
            engine: Engine::new(settings.engine.clone()),
            settings,
            last_modifiers: 0,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Change the settings; the next key starts a new word.
    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = settings;
        self.engine.set_config(self.settings.engine.clone());
        self.engine.start_new_session();
    }

    /// Switch between Vietnamese and English (the menu, or the hotkey).
    pub fn toggle_language(&mut self) {
        let mut settings = self.settings.clone();
        settings.vietnamese = !settings.vietnamese;
        self.set_settings(settings);
    }

    /// The cursor may have moved without a click (another window, another app…): the next key
    /// starts a new word.
    pub fn new_session(&mut self) {
        self.engine.mouse_down();
    }

    /// `OpenKeyCallback`.
    pub fn handle(&mut self, event: Event, host: &mut dyn Host) -> Output {
        let mut out = Output::default();

        // the language hotkey
        match event {
            Event::KeyDown { key, .. } => {
                let switch = self.settings.switch_key;
                if switch.key() != Some(key) {
                    self.last_modifiers = 0;
                } else if switch.matches(self.last_modifiers, key, true) {
                    self.last_modifiers = 0;
                    self.switch_language(&mut out);
                    out.swallow = true;
                    return out;
                }
            }
            Event::FlagsChanged { key, modifiers } => {
                let last = self.last_modifiers;
                if last == 0 || last < modifiers {
                    self.last_modifiers = modifiers;
                } else if last > modifiers {
                    let switch = self.settings.switch_key;
                    if switch.matches(last, key, switch.key().is_some()) {
                        self.last_modifiers = 0;
                        self.switch_language(&mut out);
                        out.swallow = true;
                        return out;
                    }
                    self.last_modifiers = 0;
                }
                return out;
            }
            Event::KeyUp { .. } | Event::MouseDown => {}
        }

        // English: every key passes through
        if !self.settings.vietnamese {
            return out;
        }

        let Event::KeyDown { key, modifiers } = event else {
            if event == Event::MouseDown {
                self.new_session();
            }
            return out;
        };

        if !host.keyboard_is_english() {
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
        if matches!(self.engine.hook().code, code::WILL_PROCESS | code::RESTORE) {
            self.replace_word(key, modifiers, host, &mut out);
            out.swallow = true;
        }
        out
    }

    fn switch_language(&mut self, out: &mut Output) {
        self.toggle_language();
        out.notices.push(Notice::SettingsChanged);
    }

    /// Delete `backspace_count` characters and type the engine's new characters.
    fn replace_word(&mut self, key: u32, modifiers: u32, host: &mut dyn Host, out: &mut Output) {
        let hook = self.engine.hook();
        let mut backspaces = usize::from(hook.backspace_count);
        let app = host.front_app();

        // An invisible character first, deleted with the rest: it dismisses the suggestion a
        // browser's address bar has selected, which would otherwise eat the first backspace.
        let select = use_selection_replacement(&app, host);
        if !select && !is_terminal(&app) && hook.ext_code != 4 {
            let invisible = if NICE_SPACE_APPS.contains(&app.as_str()) {
                0x200C
            } else {
                0x202F
            };
            out.actions.push(Action::Text(vec![invisible]));
            backspaces += 1;
        }
        let action = if select {
            Action::SelectLeft
        } else {
            Action::Backspace
        };
        if backspaces < MAX_BUFF {
            out.actions.extend(std::iter::repeat_n(action, backspaces));
        }

        // the new characters (last first in the engine's answer)
        let count = usize::from(hook.new_char_count).min(MAX_BUFF);
        let mut text: Vec<u16> = hook.char_data[..count]
            .iter()
            .rev()
            .filter_map(|&data| nvrkey_engine::to_char(data))
            .map(|ch| ch as u16)
            .collect();
        // a doubled key that undid its transformation is typed after the word: "ass" → "as"
        if hook.code == code::RESTORE {
            text.extend(typed_char(key, modifiers).map(|ch| ch as u16));
        }
        if !text.is_empty() {
            out.actions.push(Action::Text(text));
        }
    }
}

/// Spotlight: replace by selecting, not with backspaces.
fn use_selection_replacement(app: &str, host: &mut dyn Host) -> bool {
    host.spotlight_visible() || NO_RECOMMEND_WORKAROUND_APPS.contains(&app)
}

/// The character a key types on a US keyboard with these modifiers: caps lock makes capital
/// letters but leaves digits alone.
fn typed_char(key: u32, modifiers: u32) -> Option<char> {
    if modifiers & modifiers::SHIFT != 0 {
        char_for_key(key | CAPS_MASK)
    } else if modifiers & modifiers::CAPS_LOCK != 0 {
        char_for_key(key).map(|ch| ch.to_ascii_uppercase())
    } else {
        char_for_key(key)
    }
}

fn is_terminal(app: &str) -> bool {
    TERMINAL_APPS.iter().any(|p| app.starts_with(p))
}

#[cfg(test)]
mod tests;
