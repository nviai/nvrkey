//! OpenKey's Vietnamese input engine, ported to Rust.
//!
//! - [`Engine`] is the typing engine. Feed it key events; it answers with a [`HookState`]
//!   telling the platform layer what to delete and type.
//! - [`Macros`] are the "gõ tắt" table, [`convert`] is the code-table converter, and
//!   [`SmartSwitch`] remembers the language per application.
//! - [`simulate`] types a string into an imaginary text field, for tests and examples.

mod codes;
pub mod convert;
mod engine;
pub mod keys;
mod macros;
mod smart_switch;
mod tables;

pub use codes::{get_character_code, CodeTable};
pub use engine::{code, Config, Engine, HookState, InputType, Internals};
pub use macros::Macros;
pub use smart_switch::SmartSwitch;

use keys::*;

/// Type `input` into an empty text field with a Unicode code table and return the text.
///
/// Characters are typed as on a US keyboard (uppercase letters and symbols with shift).
/// `'\u{8}'` is backspace and `'\u{1}'` a mouse click; characters the keyboard can't type reset
/// the word and are inserted as they are.
pub fn simulate(engine: &mut Engine, input: &str) -> String {
    let mut screen: Vec<char> = Vec::new();
    for ch in input.chars() {
        let (key, caps) = match ch {
            '\u{8}' => (KEY_DELETE, false),
            '\u{1}' => {
                engine.mouse_down();
                continue;
            }
            '\n' => (KEY_RETURN, false),
            _ => match key_for_char(ch) {
                Some(key) => (key & CHAR_MASK, key & CAPS_MASK != 0),
                None => {
                    engine.mouse_down();
                    screen.push(ch);
                    continue;
                }
            },
        };
        let hook = engine.key_down(key, u8::from(caps), false).clone();
        apply_to_text(&hook, key, caps, &mut screen);
        if hook.code == code::RESTORE_AND_START_NEW_SESSION {
            // the app's part
            engine.start_new_session();
        }
    }
    screen.into_iter().collect()
}

/// Apply the engine's answer to a key (`caps`: shift or caps lock) to the text before the
/// cursor, as OpenKey's macOS app does with the Unicode code table.
pub fn apply_to_text(hook: &HookState, key: u32, caps: bool, screen: &mut Vec<char>) {
    let typed = |screen: &mut Vec<char>| {
        if key == KEY_DELETE {
            screen.pop();
        } else if key == KEY_RETURN {
            screen.push('\n');
        } else if let Some(ch) = char_for_key(key | if caps { CAPS_MASK } else { 0 }) {
            screen.push(ch);
        }
    };
    let erase = |screen: &mut Vec<char>, n: u8| {
        screen.truncate(screen.len().saturating_sub(usize::from(n)));
    };
    match hook.code {
        code::DO_NOTHING => typed(screen),
        code::WILL_PROCESS | code::RESTORE | code::RESTORE_AND_START_NEW_SESSION => {
            erase(screen, hook.backspace_count);
            let count = usize::from(hook.new_char_count).min(MAX_BUFF);
            for &data in hook.char_data[..count].iter().rev() {
                screen.extend(to_char(data));
            }
            if hook.code != code::WILL_PROCESS {
                typed(screen);
            }
        }
        code::REPLACE_MACRO => {
            erase(screen, hook.backspace_count);
            for &data in &hook.macro_data {
                screen.extend(to_char(data));
            }
            typed(screen);
        }
        _ => {}
    }
}

/// A character of engine output, for the Unicode code table.
fn to_char(data: u32) -> Option<char> {
    if data & PURE_CHARACTER_MASK != 0 {
        char::from_u32(data & !PURE_CHARACTER_MASK)
    } else if data & CHAR_CODE_MASK != 0 {
        char::from_u32(data & CHAR_MASK)
    } else {
        char_for_key(data & (CHAR_MASK | CAPS_MASK))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn telex(input: &str) -> String {
        simulate(&mut Engine::default(), input)
    }

    #[test]
    fn types_vietnamese() {
        assert_eq!(telex("Tieengs Vieetj"), "Tiếng Việt");
        assert_eq!(telex("dduwowngf truwowngf nguowif"), "đường trường người");
        assert_eq!(telex("hoaf tuyf giuwax gif"), "hoà tuỳ giữa gì");
    }

    #[test]
    fn old_orthography() {
        let mut engine = Engine::new(Config {
            modern_orthography: false,
            ..Config::default()
        });
        assert_eq!(simulate(&mut engine, "hoaf tuyf"), "hòa tùy");
    }

    #[test]
    fn vni() {
        let mut engine = Engine::new(Config {
            input_type: InputType::Vni,
            ..Config::default()
        });
        assert_eq!(simulate(&mut engine, "Tie61ng Vie65t"), "Tiếng Việt");
    }

    #[test]
    fn restores_english_words() {
        assert_eq!(telex("Windows google "), "Windows google ");
    }

    #[test]
    fn macros() {
        let mut engine = Engine::default();
        engine.macros_mut().add("vn", "Việt Nam");
        assert_eq!(simulate(&mut engine, "vn "), "Việt Nam ");
    }

    #[test]
    fn restores_keys_undone_by_accident() {
        // the undoing key was typed earlier in the word, not right before
        assert_eq!(telex("tests "), "tests ");
        // (OpenKey: "tets")
    }

    #[test]
    fn keeps_deliberate_telex_undo() {
        // a doubled key undoes its transformation and types its letter once: "ass" → "as",
        // "passs" → "pass"
        assert_eq!(telex("ass "), "as ");
        assert_eq!(telex("pass "), "pas ");
        assert_eq!(telex("passs "), "pass ");
        assert_eq!(telex("dd ddd "), "đ dd ");
        // inside the word too: the word shown before the space stays ("serrver" was typed back
        // as it was keyed, once the space ended the word)
        assert_eq!(telex("serrver lisst tesst "), "server list test ");
        assert_eq!(telex("cofffee "), "coffee ");
    }

    #[test]
    fn standalone_letters_do_not_trigger_unrelated_macros() {
        let mut engine = Engine::default();
        engine.macros_mut().add("a", "anh");
        engine.macros_mut().add("ưu", "ưu tiên");
        // OpenKey reads a stale buffer slot after "w" → "ư"; on macOS 0 is the key "a", so "w "
        // gives "anh "
        assert_eq!(simulate(&mut engine, "w a wu "), "ư anh ưu tiên ");
    }

    #[test]
    fn mark_rule_reads_the_letter_not_key_code_bits() {
        // (OpenKey: "chieftes ")
        assert_eq!(telex("chieftess "), "chieftess ");
    }

    #[test]
    fn mouse_click_starts_a_new_word() {
        // "\u{1}" clicks elsewhere after the misspelled "vẻq": "[m" starts a word there
        // (OpenKey: "vẻq[m ")
        assert_eq!(telex("verq\u{1}[m "), "vẻqơm ");
    }

    #[test]
    fn backspace_keeps_editing_the_word() {
        assert_eq!(telex("tuyfa\u{8}"), "tuỳ");
        assert_eq!(telex("tuyfa\u{8}s"), "tuý");
    }
}
