//! The menu, as IBus properties (the panel shows them in the input source menu), and what
//! activating each one does: Vietnamese on or off, Telex or VNI, and the settings window, which
//! has everything else.

use nvrkey_app::{Hotkey, Settings};
use nvrkey_engine::InputType;

/// `IBusPropType`, without the submenu (3), which this menu doesn't have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropKind {
    Normal = 0,
    Toggle = 1,
    Radio = 2,
    Separator = 4,
}

/// `IBusPropState::PROP_STATE_CHECKED`.
pub const CHECKED: u32 = 1;

/// An `IBusProperty`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prop {
    pub key: String,
    pub kind: PropKind,
    pub label: String,
    /// A short text for the panel's indicator (GNOME Shell shows the `InputMode` one's).
    pub symbol: String,
    pub tooltip: String,
    pub checked: bool,
}

impl Prop {
    fn new(key: impl Into<String>, kind: PropKind, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            kind,
            label: label.into(),
            symbol: String::new(),
            tooltip: String::new(),
            checked: false,
        }
    }

    fn checked(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }

    fn separator(index: usize) -> Self {
        Self::new(format!("separator.{index}"), PropKind::Separator, "")
    }
}

/// The input types, in the menu's order: item `i` has the key `input-type.<i>`.
const INPUT_TYPES: [(&str, InputType); 2] = [("Telex", InputType::Telex), ("VNI", InputType::Vni)];

/// A hotkey with Linux key names: "Ctrl+Shift", "Alt+Z".
pub fn hotkey_label(key: Hotkey) -> String {
    key.label()
        .split(' ')
        .map(|part| match part {
            "⌃" => "Ctrl",
            "⌥" => "Alt",
            "⌘" => "Super",
            "⇧" => "Shift",
            "␣" => "Space",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// The language property's key: GNOME Shell shows the symbol of the property with this key as
/// the input source indicator.
const LANGUAGE: &str = "InputMode";
const SETTINGS: &str = "settings";

/// The properties for the current settings.
pub fn props(settings: &Settings) -> Vec<Prop> {
    let mut language =
        Prop::new(LANGUAGE, PropKind::Toggle, "Bật Tiếng Việt").checked(settings.vietnamese);
    language.symbol = if settings.vietnamese { "V" } else { "E" }.to_owned();
    let key = hotkey_label(settings.switch_key);
    if !key.is_empty() {
        language.tooltip = format!("Chuyển Việt/Anh: {key}");
    }

    // Panels group the radio items that follow each other in a menu (GNOME Shell: all those of
    // one menu), so the two need no submenu of their own.
    let input_types = INPUT_TYPES.iter().enumerate().map(|(i, (title, t))| {
        Prop::new(format!("input-type.{i}"), PropKind::Radio, *title)
            .checked(settings.engine.input_type == *t)
    });

    let mut props = vec![language, Prop::separator(0)];
    props.extend(input_types);
    props.push(Prop::separator(1));
    props.push(Prop::new(SETTINGS, PropKind::Normal, "Cài đặt…"));
    props
}

/// What activating a property asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Language(bool),
    InputType(InputType),
    Settings,
}

/// The command for `PropertyActivate(name, state)`. Panels activate a radio item with the
/// checked state (some also report the one unchecked: ignored), a toggle with its new state.
pub fn activate(name: &str, state: u32) -> Option<Command> {
    let on = state == CHECKED;
    match name {
        LANGUAGE => Some(Command::Language(on)),
        SETTINGS => Some(Command::Settings),
        _ => {
            let index = name.strip_prefix("input-type.")?.parse::<usize>().ok()?;
            let (_, input_type) = INPUT_TYPES.get(index).filter(|_| on)?;
            Some(Command::InputType(*input_type))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nvrkey_engine::keys::KEY_SPACE;

    fn find<'a>(props: &'a [Prop], key: &str) -> &'a Prop {
        props
            .iter()
            .find(|p| p.key == key)
            .unwrap_or_else(|| panic!("no {key}"))
    }

    #[test]
    fn the_menu() {
        let props = props(&Settings::default());
        let items: Vec<_> = props
            .iter()
            .map(|p| (p.key.as_str(), p.kind, p.label.as_str(), p.checked))
            .collect();
        assert_eq!(
            items,
            [
                ("InputMode", PropKind::Toggle, "Bật Tiếng Việt", true),
                ("separator.0", PropKind::Separator, "", false),
                ("input-type.0", PropKind::Radio, "Telex", true),
                ("input-type.1", PropKind::Radio, "VNI", false),
                ("separator.1", PropKind::Separator, "", false),
                ("settings", PropKind::Normal, "Cài đặt…", false),
            ]
        );
    }

    #[test]
    fn keys_are_unique_and_activate() {
        let props = props(&Settings::default());
        let mut keys: Vec<&str> = props.iter().map(|p| p.key.as_str()).collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count);
        for key in keys {
            if find(&props, key).kind != PropKind::Separator {
                assert!(activate(key, CHECKED).is_some(), "{key}");
            }
        }
    }

    #[test]
    fn activating() {
        assert_eq!(
            activate("input-type.1", CHECKED),
            Some(Command::InputType(InputType::Vni))
        );
        assert_eq!(activate("input-type.0", 0), None, "radio unchecked");
        assert_eq!(activate("input-type.2", CHECKED), None);
        assert_eq!(activate("input-type", CHECKED), None);
        assert_eq!(
            activate("InputMode", CHECKED),
            Some(Command::Language(true))
        );
        assert_eq!(activate("InputMode", 0), Some(Command::Language(false)));
        assert_eq!(activate("settings", 0), Some(Command::Settings));
        assert_eq!(activate("separator.0", CHECKED), None);
        assert_eq!(activate("nonsense", CHECKED), None);
    }

    #[test]
    fn follows_the_settings() {
        let mut settings = Settings {
            vietnamese: false,
            ..Settings::default()
        };
        settings.engine.input_type = InputType::Vni;
        settings.switch_key = Hotkey::NONE;
        let props = props(&settings);
        let language = find(&props, "InputMode");
        assert!(!language.checked);
        assert_eq!(language.symbol, "E");
        assert_eq!(language.tooltip, "");
        assert!(!find(&props, "input-type.0").checked);
        assert!(find(&props, "input-type.1").checked);
    }

    #[test]
    fn labels() {
        assert_eq!(hotkey_label(Hotkey::DEFAULT_SWITCH), "Alt+Z");
        let ctrl_shift = Hotkey::new(true, false, false, true, None);
        assert_eq!(hotkey_label(ctrl_shift), "Ctrl+Shift");
        let ctrl_space = Hotkey::new(true, false, false, false, Some(KEY_SPACE));
        assert_eq!(hotkey_label(ctrl_space), "Ctrl+Space");
        assert_eq!(hotkey_label(Hotkey::NONE), "");
        let language = &props(&Settings::default())[0];
        assert_eq!(language.symbol, "V");
        assert_eq!(language.tooltip, "Chuyển Việt/Anh: Alt+Z");
    }
}
