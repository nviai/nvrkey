//! The menu, as IBus properties (the panel shows them in the input source menu), and what
//! activating each one does. Mirrors the macOS menu, minus what has no meaning under IBus.

use nvrkey_app::{Hotkey, Settings};
use nvrkey_engine::convert::Options as ConvertOptions;
use nvrkey_engine::keys::{KEY_SPACE, KEY_Z};
use nvrkey_engine::{CodeTable, InputType};

/// `IBusPropType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropKind {
    Normal = 0,
    Toggle = 1,
    Radio = 2,
    Menu = 3,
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
    pub sub: Vec<Prop>,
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
            sub: Vec::new(),
        }
    }

    fn checked(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }

    fn with_sub(mut self, sub: Vec<Prop>) -> Self {
        self.sub = sub;
        self
    }
}

/// An on/off setting in the options menu.
struct Toggle {
    title: &'static str,
    get: fn(&Settings) -> bool,
    set: fn(&mut Settings, bool),
}

/// The macOS options, without those that don't apply here: the Chromium fix (it matches macOS
/// bundle identifiers), the other-language check (an IBus engine is the layout itself) and
/// layout compatibility (keys are always read by keysym).
const TOGGLES: &[Toggle] = &[
    Toggle {
        title: "Kiểm tra chính tả",
        get: |s| s.engine.check_spelling,
        set: |s, v| s.engine.check_spelling = v,
    },
    Toggle {
        title: "Khôi phục phím với từ sai",
        get: |s| s.engine.restore_if_wrong_spelling,
        set: |s, v| s.engine.restore_if_wrong_spelling = v,
    },
    Toggle {
        title: "Đặt dấu kiểu mới (oà, uý)",
        get: |s| s.engine.modern_orthography,
        set: |s, v| s.engine.modern_orthography = v,
    },
    Toggle {
        title: "Gõ nhanh Telex (cc → ch, nn → ng…)",
        get: |s| s.engine.quick_telex,
        set: |s, v| s.engine.quick_telex = v,
    },
    Toggle {
        title: "Gõ nhanh phụ âm đầu (f → ph, j → gi, w → qu)",
        get: |s| s.engine.quick_start_consonant,
        set: |s, v| s.engine.quick_start_consonant = v,
    },
    Toggle {
        title: "Gõ nhanh phụ âm cuối (g → ng, h → nh, k → ch)",
        get: |s| s.engine.quick_end_consonant,
        set: |s, v| s.engine.quick_end_consonant = v,
    },
    Toggle {
        title: "Cho phép phụ âm z, f, w, j",
        get: |s| s.engine.allow_consonant_zfwj,
        set: |s, v| s.engine.allow_consonant_zfwj = v,
    },
    Toggle {
        title: "Viết hoa chữ cái đầu câu",
        get: |s| s.engine.upper_case_first_char,
        set: |s, v| s.engine.upper_case_first_char = v,
    },
    Toggle {
        title: "Tạm tắt kiểm tra chính tả bằng phím Ctrl",
        get: |s| s.temp_off_spelling,
        set: |s, v| s.temp_off_spelling = v,
    },
    Toggle {
        title: "Tạm tắt NVRKey bằng phím Super",
        get: |s| s.temp_off_nvrkey,
        set: |s, v| s.temp_off_nvrkey = v,
    },
    Toggle {
        title: "",
        get: |_| false,
        set: |_, _| {},
    },
    Toggle {
        title: "Bật gõ tắt",
        get: |s| s.engine.use_macro,
        set: |s, v| s.engine.use_macro = v,
    },
    Toggle {
        title: "Gõ tắt cả khi gõ tiếng Anh",
        get: |s| s.macro_in_english_mode,
        set: |s, v| s.macro_in_english_mode = v,
    },
    Toggle {
        title: "Tự viết hoa gõ tắt",
        get: |s| s.engine.auto_caps_macro,
        set: |s, v| s.engine.auto_caps_macro = v,
    },
    Toggle {
        title: "",
        get: |_| false,
        set: |_, _| {},
    },
    Toggle {
        title: "Nhớ ngôn ngữ theo ứng dụng",
        get: |s| s.smart_switch,
        set: |s, v| s.smart_switch = v,
    },
    Toggle {
        title: "Nhớ bảng mã theo ứng dụng",
        get: |s| s.remember_code,
        set: |s, v| s.remember_code = v,
    },
    Toggle {
        title: "",
        get: |_| false,
        set: |_, _| {},
    },
    Toggle {
        title: "Sửa lỗi gợi ý của trình duyệt",
        get: |s| s.fix_recommend_browser,
        set: |s, v| s.fix_recommend_browser = v,
    },
    Toggle {
        title: "Gửi từng phím",
        get: |s| s.send_key_step_by_step,
        set: |s, v| s.send_key_step_by_step = v,
    },
];

const INPUT_TYPES: [(&str, InputType); 4] = [
    ("Telex", InputType::Telex),
    ("VNI", InputType::Vni),
    ("Simple Telex 1", InputType::SimpleTelex1),
    ("Simple Telex 2", InputType::SimpleTelex2),
];

const CODE_TABLES: [(&str, CodeTable); 5] = [
    ("Unicode dựng sẵn", CodeTable::Unicode),
    ("TCVN3 (ABC)", CodeTable::Tcvn3),
    ("VNI Windows", CodeTable::VniWindows),
    ("Unicode tổ hợp", CodeTable::UnicodeCompound),
    ("Vietnamese Locale CP 1258", CodeTable::Cp1258),
];

fn switch_keys() -> [Hotkey; 5] {
    [
        Hotkey::new(true, false, false, true, None),
        Hotkey::new(false, true, false, false, Some(KEY_Z)),
        Hotkey::new(true, false, false, false, Some(KEY_SPACE)),
        Hotkey::new(false, false, true, true, None),
        Hotkey::new(true, true, false, false, None),
    ]
}

/// Clipboard conversions: title, from, to, remove marks, all caps, all small.
const CONVERSIONS: [(&str, CodeTable, CodeTable, bool, bool, bool); 8] = [
    (
        "Unicode → TCVN3 (ABC)",
        CodeTable::Unicode,
        CodeTable::Tcvn3,
        false,
        false,
        false,
    ),
    (
        "Unicode → VNI Windows",
        CodeTable::Unicode,
        CodeTable::VniWindows,
        false,
        false,
        false,
    ),
    (
        "TCVN3 (ABC) → Unicode",
        CodeTable::Tcvn3,
        CodeTable::Unicode,
        false,
        false,
        false,
    ),
    (
        "VNI Windows → Unicode",
        CodeTable::VniWindows,
        CodeTable::Unicode,
        false,
        false,
        false,
    ),
    (
        "Unicode tổ hợp → Unicode",
        CodeTable::UnicodeCompound,
        CodeTable::Unicode,
        false,
        false,
        false,
    ),
    (
        "Bỏ dấu",
        CodeTable::Unicode,
        CodeTable::Unicode,
        true,
        false,
        false,
    ),
    (
        "VIẾT HOA",
        CodeTable::Unicode,
        CodeTable::Unicode,
        false,
        true,
        false,
    ),
    (
        "viết thường",
        CodeTable::Unicode,
        CodeTable::Unicode,
        false,
        false,
        true,
    ),
];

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

/// The properties for the current settings.
pub fn props(settings: &Settings) -> Vec<Prop> {
    let mut language =
        Prop::new(LANGUAGE, PropKind::Toggle, "Bật Tiếng Việt").checked(settings.vietnamese);
    language.symbol = if settings.vietnamese { "V" } else { "E" }.to_owned();
    let key = hotkey_label(settings.switch_key);
    if !key.is_empty() {
        language.tooltip = format!("Chuyển Việt/Anh: {key}");
    }

    let input_type = INPUT_TYPES
        .iter()
        .find(|(_, t)| *t == settings.engine.input_type)
        .map_or("", |(title, _)| title);
    let input_types = INPUT_TYPES
        .iter()
        .enumerate()
        .map(|(i, (title, t))| {
            Prop::new(format!("input-type.{i}"), PropKind::Radio, *title)
                .checked(settings.engine.input_type == *t)
        })
        .collect();

    let table = CODE_TABLES
        .iter()
        .find(|(_, t)| *t == settings.engine.code_table)
        .map_or("", |(title, _)| title);
    let tables = CODE_TABLES
        .iter()
        .enumerate()
        .map(|(i, (title, t))| {
            Prop::new(format!("code-table.{i}"), PropKind::Radio, *title)
                .checked(settings.engine.code_table == *t)
        })
        .collect();

    let options = TOGGLES
        .iter()
        .enumerate()
        .map(|(i, toggle)| {
            if toggle.title.is_empty() {
                Prop::new(format!("option.{i}"), PropKind::Separator, "")
            } else {
                Prop::new(format!("option.{i}"), PropKind::Toggle, toggle.title)
                    .checked((toggle.get)(settings))
            }
        })
        .collect();

    let mut keys: Vec<Prop> = switch_keys()
        .iter()
        .enumerate()
        .map(|(i, key)| {
            Prop::new(
                format!("switch-key.{i}"),
                PropKind::Radio,
                hotkey_label(*key),
            )
            .checked(settings.switch_key.with_beep(false) == *key)
        })
        .collect();
    keys.push(Prop::new("switch-key.separator", PropKind::Separator, ""));
    keys.push(
        Prop::new("switch-key.beep", PropKind::Toggle, "Kêu bíp khi chuyển")
            .checked(settings.switch_key.beep()),
    );

    let conversions = CONVERSIONS
        .iter()
        .enumerate()
        .map(|(i, c)| Prop::new(format!("convert.{i}"), PropKind::Normal, c.0))
        .collect();
    let c = &settings.convert;
    let quick_convert = CONVERSIONS
        .iter()
        .find(|(_, from, to, remove, caps, small)| {
            (
                c.from,
                c.to,
                c.remove_mark,
                c.to_all_caps,
                c.to_all_non_caps,
            ) == (*from, *to, *remove, *caps, *small)
        })
        .map_or("Chuyển mã nhanh".to_owned(), |(title, ..)| {
            format!("Chuyển mã nhanh: {title}")
        });

    vec![
        language,
        Prop::new(
            "input-type",
            PropKind::Menu,
            format!("Kiểu gõ: {input_type}"),
        )
        .with_sub(input_types),
        Prop::new("code-table", PropKind::Menu, format!("Bảng mã: {table}")).with_sub(tables),
        Prop::new("options", PropKind::Menu, "Tuỳ chọn").with_sub(options),
        Prop::new("switch-key", PropKind::Menu, "Phím chuyển Việt/Anh").with_sub(keys),
        Prop::new("convert", PropKind::Menu, "Chuyển mã clipboard").with_sub(conversions),
        Prop::new("quick-convert", PropKind::Normal, quick_convert),
        Prop::new("edit-macros", PropKind::Normal, "Sửa gõ tắt…"),
        Prop::new("reload-macros", PropKind::Normal, "Tải lại gõ tắt"),
        Prop::new("open-folder", PropKind::Normal, "Mở thư mục cài đặt"),
        Prop::new("settings", PropKind::Normal, "Cài đặt…"),
    ]
}

/// A change to the settings from the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    InputType(InputType),
    CodeTable(CodeTable),
    Toggle(usize, bool),
    SwitchKey(usize),
    Beep(bool),
    Conversion(usize),
}

/// What activating a property asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Language(bool),
    Set(Change),
    /// Choose a conversion, then convert the clipboard with it.
    ConvertClipboard(usize),
    QuickConvert,
    EditMacros,
    ReloadMacros,
    OpenFolder,
    Settings,
}

/// The command for `PropertyActivate(name, state)`. Panels activate a radio item with the
/// checked state (some also report the one unchecked: ignored), a toggle with its new state.
pub fn activate(name: &str, state: u32) -> Option<Command> {
    let on = state == CHECKED;
    let (group, index) = match name.split_once('.') {
        Some((group, index)) => (group, index.parse::<usize>().ok()),
        None => (name, None),
    };
    let radio = |i: Option<usize>| i.filter(|_| on);
    Some(match (group, name) {
        (LANGUAGE, _) => Command::Language(on),
        (_, "switch-key.beep") => Command::Set(Change::Beep(on)),
        ("input-type", _) => Command::Set(Change::InputType(INPUT_TYPES.get(radio(index)?)?.1)),
        ("code-table", _) => Command::Set(Change::CodeTable(CODE_TABLES.get(radio(index)?)?.1)),
        ("option", _) => {
            let i = index.filter(|&i| i < TOGGLES.len() && !TOGGLES[i].title.is_empty())?;
            Command::Set(Change::Toggle(i, on))
        }
        ("switch-key", _) => Command::Set(Change::SwitchKey(radio(index).filter(|&i| i < 5)?)),
        ("convert", _) => Command::ConvertClipboard(index.filter(|&i| i < CONVERSIONS.len())?),
        (_, "quick-convert") => Command::QuickConvert,
        (_, "edit-macros") => Command::EditMacros,
        (_, "reload-macros") => Command::ReloadMacros,
        (_, "open-folder") => Command::OpenFolder,
        (_, "settings") => Command::Settings,
        _ => return None,
    })
}

/// Apply a menu change to the settings.
pub fn apply(change: Change, s: &mut Settings) {
    match change {
        Change::InputType(t) => s.engine.input_type = t,
        Change::CodeTable(t) => s.engine.code_table = t,
        Change::Toggle(i, on) => (TOGGLES[i].set)(s, on),
        Change::SwitchKey(i) => s.switch_key = switch_keys()[i].with_beep(s.switch_key.beep()),
        Change::Beep(on) => s.switch_key = s.switch_key.with_beep(on),
        Change::Conversion(i) => {
            let (_, from, to, remove_mark, all_caps, all_small) = CONVERSIONS[i];
            s.convert = ConvertOptions {
                from,
                to,
                remove_mark,
                to_all_caps: all_caps,
                to_all_non_caps: all_small,
                ..ConvertOptions::default()
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(props: &'a [Prop], key: &str) -> &'a Prop {
        props
            .iter()
            .flat_map(|p| std::iter::once(p).chain(p.sub.iter()))
            .find(|p| p.key == key)
            .unwrap_or_else(|| panic!("no {key}"))
    }

    #[test]
    fn keys_are_unique_and_activate() {
        let props = props(&Settings::default());
        let mut keys: Vec<&str> = props
            .iter()
            .flat_map(|p| std::iter::once(p).chain(p.sub.iter()))
            .map(|p| p.key.as_str())
            .collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count);
        for key in keys {
            let kind = find(&props, key).kind;
            if !matches!(kind, PropKind::Menu | PropKind::Separator) {
                assert!(activate(key, CHECKED).is_some(), "{key}");
            }
        }
    }

    #[test]
    fn activating_changes_settings() {
        let mut settings = Settings::default();
        let Some(Command::Set(change)) = activate("input-type.1", CHECKED) else {
            panic!()
        };
        apply(change, &mut settings);
        assert_eq!(settings.engine.input_type, InputType::Vni);
        assert_eq!(activate("input-type.0", 0), None, "radio unchecked");

        let spelling = settings.engine.check_spelling;
        let Some(Command::Set(change)) = activate("option.0", u32::from(!spelling)) else {
            panic!()
        };
        apply(change, &mut settings);
        assert_eq!(settings.engine.check_spelling, !spelling);
        assert_eq!(activate("option.10", CHECKED), None, "a separator");

        let Some(Command::Set(change)) = activate("switch-key.0", CHECKED) else {
            panic!()
        };
        apply(change, &mut settings);
        let props = props(&settings);
        assert!(find(&props, "switch-key.0").checked);
        assert!(find(&props, "input-type.1").checked);
        assert_eq!(find(&props, "input-type").label, "Kiểu gõ: VNI");
        assert_eq!(activate("InputMode", 0), Some(Command::Language(false)));
        assert_eq!(activate("nonsense", CHECKED), None);
    }

    #[test]
    fn labels() {
        assert_eq!(hotkey_label(Hotkey::DEFAULT_SWITCH), "Alt+Z");
        assert_eq!(hotkey_label(switch_keys()[0]), "Ctrl+Shift");
        assert_eq!(hotkey_label(switch_keys()[2]), "Ctrl+Space");
        assert_eq!(hotkey_label(Hotkey::NONE), "");
        let settings = Settings {
            vietnamese: false,
            ..Settings::default()
        };
        assert_eq!(props(&settings)[0].symbol, "E");
    }
}
