//! The Vietnamese typing engine of NVRKey: Telex and VNI, ported from OpenKey.
//!
//! - [`Engine`] is the typing engine. Feed it key events; it answers with a [`HookState`]
//!   telling the platform layer what to delete and type.
//! - [`simulate`] types a string into an imaginary text field, for tests and examples.

mod codes;
mod engine;
pub mod keys;
mod tables;

pub use engine::{code, Config, Engine, HookState, InputType};

use keys::*;

/// Type `input` into an empty text field and return the text.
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
    }
    screen.into_iter().collect()
}

/// Apply the engine's answer to a key (`caps`: shift or caps lock) to the text before the
/// cursor, as the app does.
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
    match hook.code {
        code::DO_NOTHING => typed(screen),
        code::WILL_PROCESS | code::RESTORE => {
            screen.truncate(
                screen
                    .len()
                    .saturating_sub(usize::from(hook.backspace_count)),
            );
            let count = usize::from(hook.new_char_count).min(MAX_BUFF);
            for &data in hook.char_data[..count].iter().rev() {
                screen.extend(to_char(data));
            }
            if hook.code == code::RESTORE {
                typed(screen);
            }
        }
        _ => {}
    }
}

/// A character of engine output.
pub fn to_char(data: u32) -> Option<char> {
    if data & CHAR_CODE_MASK != 0 {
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
        // the tone and vowel keys in any order
        assert_eq!(telex("nguoifw tisenge dduocwj"), "người tiếng được");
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
    fn a_doubled_key_undoes_its_transformation() {
        assert_eq!(telex("ass "), "as ");
        assert_eq!(telex("passs "), "pass ");
        assert_eq!(telex("dd ddd "), "đ dd ");
        assert_eq!(telex("w ww uw uww "), "ư w ư uw ");
    }

    #[test]
    fn a_finished_word_is_never_changed() {
        // nothing is typed back at the space, whatever the word is
        assert_eq!(telex("windows user "), "ưindows uẻ ");
        // and a word break in front of a shortcut or symbol changes nothing either
        assert_eq!(telex("vieetj@nam"), "việt@nam");
    }

    #[test]
    fn brackets_are_brackets() {
        assert_eq!(telex("a[i] {vieetj} []"), "a[i] {việt} []");
    }

    #[test]
    fn words_that_cannot_be_vietnamese_stop_changing() {
        // "cl" starts no Vietnamese word, so "ss" and "r" stay
        assert_eq!(telex("class clear "), "class clear ");
        let mut engine = Engine::new(Config {
            check_spelling: false,
            ..Config::default()
        });
        assert_eq!(simulate(&mut engine, "class clear "), "clas cleả ");
    }

    #[test]
    fn mouse_click_starts_a_new_word() {
        assert_eq!(telex("vie\u{1}etj"), "vieẹt");
    }

    #[test]
    fn backspace_keeps_editing_the_word() {
        assert_eq!(telex("tuyfa\u{8}"), "tuỳ");
        assert_eq!(telex("tuyfa\u{8}s"), "tuý");
    }

    #[test]
    fn backspace_over_a_space_does_not_reopen_the_word() {
        assert_eq!(telex("ban \u{8}s"), "bans");
        assert_eq!(telex("ban \u{8}\u{8}s"), "bas");
    }
}
