//! How the driver's actions reach the application through IBus.
//!
//! The driver edits text that is already in the application: it deletes characters and types
//! new ones. IBus offers two ways to delete, and their order relative to the committed text is
//! the problem:
//!
//! - `DeleteSurroundingText` and `CommitText` are both signals that IBus clients apply as they
//!   arrive, so they stay in order. This needs a client with surrounding text support.
//! - A `ForwardKeyEvent` BackSpace is applied later: GTK's module puts the key back into its
//!   event queue (`gdk_event_put`) while it commits text at once, so the new text lands before
//!   the old is deleted. Forwarding the new text as key events too keeps everything in one queue
//!   (GTK commits a forwarded key's character, `ibus_im_context_commit_event`; Qt sends forwarded
//!   keys with their text to the focused widget at once).
//! - XIM clients (through `ibus-x11`) get forwarded keys and commits as XIM messages, in order,
//!   but only understand keys by key code, so the text is committed.

use nvrkey_app::Action;

use crate::keymap::{self, evdev, keysym, state, KeyEvent};
use crate::menu::Prop;

/// `IBUS_CAP_SURROUNDING_TEXT` (`IBusCapabilite`, `ibustypes.h`).
pub const CAP_SURROUNDING_TEXT: u32 = 1 << 5;

/// Input purposes where we stay out of the way (`IBusInputPurpose`).
const PURPOSE_PASSWORD: u32 = 8;
const PURPOSE_PIN: u32 = 9;

/// Whether the field is for a password or PIN (from the `ContentType` property).
pub fn is_secret(purpose: u32) -> bool {
    purpose == PURPOSE_PASSWORD || purpose == PURPOSE_PIN
}

/// How to send text to a client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// `DeleteSurroundingText` + `CommitText`.
    Surrounding,
    /// BackSpace and the text, all as forwarded keys.
    ForwardKeys,
    /// Forwarded BackSpace, committed text (XIM).
    ForwardBackspaces,
}

impl Mode {
    /// The mode for a client. `surrounding_seen`: the client has sent its surrounding text. GTK
    /// keeps claiming the capability for widgets that don't support it (VTE terminals), so the
    /// capability alone isn't enough.
    pub fn choose(caps: u32, surrounding_seen: bool, client: &str) -> Mode {
        if caps & CAP_SURROUNDING_TEXT != 0 && surrounding_seen {
            Mode::Surrounding
        } else if client.starts_with("xim") {
            Mode::ForwardBackspaces
        } else {
            Mode::ForwardKeys
        }
    }

    /// `NVRKEY_IBUS_MODE=surrounding|forward-keys|forward-backspaces`, to try another mode.
    pub fn parse(name: &str) -> Option<Mode> {
        match name {
            "surrounding" => Some(Mode::Surrounding),
            "forward-keys" => Some(Mode::ForwardKeys),
            "forward-backspaces" => Some(Mode::ForwardBackspaces),
            _ => None,
        }
    }
}

/// A signal of `org.freedesktop.IBus.Engine` to emit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signal {
    CommitText(String),
    ForwardKeyEvent {
        keyval: u32,
        keycode: u32,
        state: u32,
    },
    DeleteSurroundingText {
        offset: i32,
        chars: u32,
    },
    RegisterProperties(Vec<Prop>),
    RequireSurroundingText,
}

/// The application name in an IBus client name: GTK's module says `gtk3-im:firefox`.
pub fn app_name(client: &str) -> String {
    let name = client
        .rsplit_once(':')
        .map_or(client, |(_, name)| name)
        .trim();
    if name.is_empty() {
        "UnknownApp".to_owned()
    } else {
        name.to_owned()
    }
}

/// The text of a [`Action::Text`]. Legacy code tables put one byte per unit, which becomes the
/// character with that code, as on macOS.
pub fn text(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

fn press_and_release(out: &mut Vec<Signal>, (keyval, keycode, st): KeyEvent) {
    for release in [0, state::RELEASE] {
        out.push(Signal::ForwardKeyEvent {
            keyval,
            keycode,
            state: st | release,
        });
    }
}

const BACKSPACE: KeyEvent = (keysym::BACKSPACE, evdev::BACKSPACE, 0);
const SELECT_LEFT: KeyEvent = (keysym::LEFT, evdev::LEFT, state::SHIFT);

/// The signals that perform `actions`, in order.
pub fn signals(actions: &[Action], mode: Mode, out: &mut Vec<Signal>) {
    let mut deletes = 0u32;
    let flush = |deletes: &mut u32, out: &mut Vec<Signal>| {
        if *deletes > 0 {
            out.push(Signal::DeleteSurroundingText {
                offset: -(*deletes as i32),
                chars: *deletes,
            });
            *deletes = 0;
        }
    };
    for action in actions {
        match (action, mode) {
            // selecting a character and typing over it deletes it too
            (Action::Backspace | Action::SelectLeft, Mode::Surrounding) => deletes += 1,
            (Action::Backspace, _) => press_and_release(out, BACKSPACE),
            (Action::SelectLeft, _) => press_and_release(out, SELECT_LEFT),
            (Action::Text(units), Mode::ForwardKeys) => {
                for ch in text(units).chars() {
                    press_and_release(out, keymap::press_for_char(ch));
                }
            }
            (Action::Text(units), _) => {
                flush(&mut deletes, out);
                let text = text(units);
                if !text.is_empty() {
                    out.push(Signal::CommitText(text));
                }
            }
            (Action::Key { key, shift }, _) => {
                flush(&mut deletes, out);
                if let Some(press) = keymap::press_for_key(*key, *shift) {
                    press_and_release(out, press);
                }
            }
        }
    }
    flush(&mut deletes, out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use nvrkey_engine::keys::KEY_SPACE;

    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn keys(signals: &[Signal]) -> Vec<(u32, bool)> {
        signals
            .iter()
            .map(|s| match s {
                Signal::ForwardKeyEvent { keyval, state, .. } => {
                    (*keyval, state & state::RELEASE != 0)
                }
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn modes() {
        assert_eq!(
            Mode::choose(CAP_SURROUNDING_TEXT, true, "gtk3-im:gedit"),
            Mode::Surrounding
        );
        assert_eq!(
            Mode::choose(CAP_SURROUNDING_TEXT, false, "gtk3-im:gnome-terminal-server"),
            Mode::ForwardKeys
        );
        assert_eq!(Mode::choose(0, true, "xim"), Mode::ForwardBackspaces);
        assert_eq!(Mode::parse("forward-keys"), Some(Mode::ForwardKeys));
        assert_eq!(app_name("gtk3-im:firefox"), "firefox");
        assert_eq!(app_name("xim"), "xim");
        assert_eq!(app_name(""), "UnknownApp");
    }

    #[test]
    fn surrounding() {
        let actions = [
            Action::Backspace,
            Action::Backspace,
            Action::Text(units("ệt")),
            Action::Key {
                key: KEY_SPACE,
                shift: false,
            },
        ];
        let mut out = Vec::new();
        signals(&actions, Mode::Surrounding, &mut out);
        assert_eq!(
            out[..2],
            [
                Signal::DeleteSurroundingText {
                    offset: -2,
                    chars: 2
                },
                Signal::CommitText("ệt".into()),
            ]
        );
        assert_eq!(keys(&out[2..]), [(0x20, false), (0x20, true)]);
    }

    #[test]
    fn forward_keys() {
        let actions = [Action::Backspace, Action::Text(units("ệ"))];
        let mut out = Vec::new();
        signals(&actions, Mode::ForwardKeys, &mut out);
        assert_eq!(
            keys(&out),
            [
                (keysym::BACKSPACE, false),
                (keysym::BACKSPACE, true),
                (0x0100_1ec7, false),
                (0x0100_1ec7, true)
            ]
        );
    }

    #[test]
    fn forward_backspaces() {
        let actions = [Action::SelectLeft, Action::Text(units("á"))];
        let mut out = Vec::new();
        signals(&actions, Mode::ForwardBackspaces, &mut out);
        assert_eq!(
            out[0],
            Signal::ForwardKeyEvent {
                keyval: keysym::LEFT,
                keycode: evdev::LEFT,
                state: state::SHIFT
            }
        );
        assert_eq!(out[2], Signal::CommitText("á".into()));
    }

    #[test]
    fn legacy_bytes() {
        // VNI Windows "ệ" is two bytes, each sent as one unit
        assert_eq!(text(&[0x65, 0xE4]), "e\u{E4}");
        assert_eq!(text(&[0xD800]), "\u{FFFD}");
    }
}
