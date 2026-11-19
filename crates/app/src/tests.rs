//! The driver against an imaginary application.
#![allow(clippy::field_reassign_with_default)]

use super::*;
use nvrkey_engine::convert::{convert, Options};
use nvrkey_engine::InputType;

struct TestHost {
    app: String,
    spotlight: bool,
    english: bool,
}

impl Host for TestHost {
    fn front_app(&mut self) -> String {
        self.app.clone()
    }
    fn spotlight_visible(&mut self) -> bool {
        self.spotlight
    }
    fn keyboard_is_english(&mut self) -> bool {
        self.english
    }
}

/// A text field: backspace deletes a character, or a letter and its combining mark in apps
/// that treat them as one (`graphemes`).
#[derive(Default)]
struct Field {
    text: Vec<char>,
    selected: usize,
    graphemes: bool,
}

impl Field {
    fn last_len(&self) -> usize {
        let n = self.text.len();
        let combining = |c: char| ('\u{300}'..='\u{36f}').contains(&c);
        if self.graphemes && n >= 2 && combining(self.text[n - 1]) {
            2
        } else {
            1.min(n)
        }
    }
    fn backspace(&mut self) {
        let n = if self.selected > 0 {
            std::mem::take(&mut self.selected)
        } else {
            self.last_len()
        };
        self.text.truncate(self.text.len() - n);
    }
    fn select_left(&mut self) {
        let len = self.text.len() - self.selected;
        let combining = |c: char| ('\u{300}'..='\u{36f}').contains(&c);
        self.selected += if self.graphemes && len >= 2 && combining(self.text[len - 1]) {
            2
        } else {
            1.min(len)
        };
    }
    fn insert(&mut self, s: &str) {
        let keep = self.text.len() - std::mem::take(&mut self.selected);
        self.text.truncate(keep);
        self.text.extend(s.chars());
    }
    fn key(&mut self, key: u32, shift: bool) {
        match key {
            KEY_DELETE => self.backspace(),
            KEY_TAB => self.insert("\t"),
            KEY_RETURN => self.insert("\n"),
            _ => {
                if let Some(c) = char_for_key(key | if shift { CAPS_MASK } else { 0 }) {
                    self.insert(&c.to_string());
                }
            }
        }
    }
    fn apply(&mut self, actions: &[Action]) {
        for action in actions {
            match action {
                Action::Backspace => self.backspace(),
                Action::SelectLeft => self.select_left(),
                Action::Text(units) => self.insert(&String::from_utf16(units).unwrap()),
                Action::Key { key, shift } => self.key(*key, *shift),
            }
        }
    }
    fn text(&self) -> String {
        self.text.iter().collect()
    }
}

struct Setup {
    driver: Driver,
    host: TestHost,
    field: Field,
}

impl Setup {
    fn new(settings: Settings) -> Self {
        Self {
            driver: Driver::new(settings),
            host: TestHost {
                app: "com.example.Editor".to_owned(),
                spotlight: false,
                english: true,
            },
            field: Field::default(),
        }
    }

    fn event(&mut self, event: Event) -> Output {
        let out = self.driver.handle(event, &mut self.host);
        self.field.apply(&out.actions);
        if !out.swallow {
            if let Event::KeyDown { key, modifiers } = event {
                if modifiers & modifiers::OTHER_CONTROL == 0 {
                    let shift = modifiers & (modifiers::SHIFT | modifiers::CAPS_LOCK) != 0;
                    self.field.key(key, shift);
                }
            }
        }
        out
    }

    fn key(&mut self, key: u32, modifiers: u32) -> Output {
        let out = self.event(Event::KeyDown { key, modifiers });
        self.event(Event::KeyUp { key, modifiers });
        out
    }

    /// Type text on a US keyboard; `\u{8}` is backspace, `\t` tab.
    fn type_text(&mut self, text: &str) -> &mut Self {
        for ch in text.chars() {
            let (key, shift) = match ch {
                '\u{8}' => (KEY_DELETE, false),
                '\t' => (KEY_TAB, false),
                '\n' => (KEY_RETURN, false),
                _ => {
                    let k = key_for_char(ch).expect("typable");
                    (k & CHAR_MASK, k & CAPS_MASK != 0)
                }
            };
            self.key(key, if shift { modifiers::SHIFT } else { 0 });
        }
        self
    }

    fn text(&self) -> String {
        self.field.text()
    }
}

fn with_table(table: CodeTable) -> Settings {
    let mut settings = Settings::default();
    settings.engine.code_table = table;
    settings
}

fn encoded(text: &str, table: CodeTable) -> String {
    convert(
        text,
        &Options {
            to: table,
            ..Options::default()
        },
    )
}

#[test]
fn types_unicode() {
    let mut s = Setup::new(Settings::default());
    s.type_text("Tieengs Vieetj dduwowngf ");
    assert_eq!(s.text(), "Tiếng Việt đường ");
}

#[test]
fn browser_workarounds_give_the_same_text() {
    for (app, chromium, spotlight) in [
        ("com.google.Chrome", false, false),
        ("com.google.Chrome", true, false),
        ("com.apple.Spotlight", false, false),
        ("com.apple.Safari", false, true),
        ("com.sublimetext.3", false, false),
    ] {
        let mut settings = Settings::default();
        settings.fix_chromium_browser = chromium;
        let mut s = Setup::new(settings);
        s.host.app = app.to_owned();
        s.host.spotlight = spotlight;
        s.type_text("Tieengs Vieetj tests ");
        let text = s.text().replace(['\u{202f}', '\u{200c}'], "");
        assert_eq!(text, "Tiếng Việt tests ", "{app}");
    }
}

#[test]
fn without_workaround_no_invisible_character() {
    let mut settings = Settings::default();
    settings.fix_recommend_browser = false;
    let mut s = Setup::new(settings);
    s.type_text("Tieengs ");
    assert_eq!(s.text(), "Tiếng ");
}

#[test]
fn legacy_code_tables() {
    for table in CodeTable::ALL {
        for graphemes in [false, true] {
            let mut s = Setup::new(with_table(table));
            s.field.graphemes = graphemes;
            if graphemes {
                s.host.app = "com.apple.TextEdit".to_owned();
            }
            let check = |s: &Setup, expected: &str| {
                let text = s.text().replace(['\u{202f}', '\u{200c}'], "");
                assert_eq!(text, encoded(expected, table), "{table:?} {graphemes}");
            };
            s.type_text("vieetj");
            check(&s, "việt");
            s.type_text("\u{8}\u{8}");
            check(&s, "vi");
            s.type_text("eetj nhuw");
            check(&s, "việt như");
            s.type_text("\u{8}\u{8}\u{8}\u{8}");
            check(&s, "việt");
            s.type_text(" dduwowngf\u{8}\u{8}");
            check(&s, "việt đườ");
        }
    }
}

#[test]
fn restore_then_control_key() {
    let mut s = Setup::new(Settings::default());
    s.type_text("tests\tvieetj\t");
    assert_eq!(s.text().replace('\u{202f}', ""), "tests\tviệt\t");
}

#[test]
fn step_by_step_gives_the_same_text() {
    for table in CodeTable::ALL {
        let mut settings = with_table(table);
        settings.send_key_step_by_step = true;
        settings.fix_recommend_browser = false;
        let mut s = Setup::new(settings);
        s.type_text("Tieengs Vieetj tests nguowif\u{8}\u{8}");
        assert_eq!(
            s.text(),
            encoded("Tiếng Việt tests ngư", table),
            "{table:?}"
        );
    }
}

#[test]
fn macros() {
    let mut settings = Settings::default();
    settings.fix_recommend_browser = false;
    let mut s = Setup::new(settings);
    s.driver.macros_mut().add("vn", "Việt Nam");
    s.driver
        .macros_mut()
        .add("tphcm", "Thành phố Hồ Chí Minh, Việt Nam");
    s.type_text("vn tphcm.");
    assert_eq!(s.text(), "Việt Nam Thành phố Hồ Chí Minh, Việt Nam.");
}

#[test]
fn macros_in_english_mode() {
    let mut settings = Settings::default();
    settings.fix_recommend_browser = false;
    settings.vietnamese = false;
    settings.macro_in_english_mode = true;
    let mut s = Setup::new(settings);
    s.driver.macros_mut().add("vn", "Việt Nam");
    s.type_text("vieetj vn ");
    assert_eq!(s.text(), "vieetj Việt Nam ");
}

#[test]
fn hotkey_with_a_key() {
    let mut s = Setup::new(Settings::default());
    s.type_text("Vieetj ");
    s.event(Event::FlagsChanged {
        key: 58,
        modifiers: modifiers::OPTION,
    });
    let out = s.key(KEY_Z, modifiers::OPTION);
    assert!(out.swallow);
    assert!(out.notices.contains(&Notice::SettingsChanged));
    s.event(Event::FlagsChanged {
        key: 58,
        modifiers: 0,
    });
    assert!(!s.driver.settings().vietnamese);
    s.type_text("Vieetj");
    assert_eq!(s.text().replace('\u{202f}', ""), "Việt Vieetj");
}

#[test]
fn hotkey_with_modifiers_only() {
    let mut settings = Settings::default();
    settings.switch_key = Hotkey::new(true, false, false, true, None);
    let mut s = Setup::new(settings);
    let flags = |s: &mut Setup, m: u32| {
        s.event(Event::FlagsChanged {
            key: 59,
            modifiers: m,
        })
    };
    flags(&mut s, modifiers::CONTROL);
    flags(&mut s, modifiers::CONTROL | modifiers::SHIFT);
    let out = flags(&mut s, modifiers::SHIFT);
    assert!(out.swallow);
    assert!(!s.driver.settings().vietnamese);
    flags(&mut s, 0);
    assert!(!s.driver.settings().vietnamese);

    // control + shift + a key is a shortcut of the application, not the switch
    flags(&mut s, modifiers::CONTROL);
    flags(&mut s, modifiers::CONTROL | modifiers::SHIFT);
    s.key(KEY_T, modifiers::CONTROL | modifiers::SHIFT);
    flags(&mut s, modifiers::SHIFT);
    flags(&mut s, 0);
    assert!(!s.driver.settings().vietnamese);
}

#[test]
fn other_keyboard_layouts_pass_through() {
    let mut s = Setup::new(Settings::default());
    s.host.english = false;
    s.type_text("vieetj");
    assert_eq!(s.text(), "vieetj");
}

#[test]
fn remembers_language_per_app() {
    let mut s = Setup::new(Settings::default());
    s.host.app = "com.example.Terminal".to_owned();
    s.driver.active_app_changed(&mut s.host);
    s.driver.toggle_language(&mut s.host);
    assert!(!s.driver.settings().vietnamese);

    s.host.app = "com.example.Chat".to_owned();
    s.driver.active_app_changed(&mut s.host);
    s.driver.toggle_language(&mut s.host);
    assert!(s.driver.settings().vietnamese);

    s.host.app = "com.example.Terminal".to_owned();
    let notices = s.driver.active_app_changed(&mut s.host);
    assert!(notices.contains(&Notice::SettingsChanged));
    assert!(!s.driver.settings().vietnamese);

    s.host.app = "com.example.Chat".to_owned();
    s.driver.active_app_changed(&mut s.host);
    assert!(s.driver.settings().vietnamese);
}

#[test]
fn remembers_code_table_per_app() {
    let mut s = Setup::new(Settings::default());
    s.host.app = "com.example.Old".to_owned();
    s.driver.active_app_changed(&mut s.host);
    let mut settings = s.driver.settings().clone();
    settings.engine.code_table = CodeTable::VniWindows;
    s.driver.set_settings(settings, &mut s.host);

    s.host.app = "com.example.New".to_owned();
    s.driver.active_app_changed(&mut s.host);
    let mut settings = s.driver.settings().clone();
    settings.engine.code_table = CodeTable::Unicode;
    s.driver.set_settings(settings, &mut s.host);

    s.host.app = "com.example.Old".to_owned();
    s.driver.active_app_changed(&mut s.host);
    assert_eq!(s.driver.settings().engine.code_table, CodeTable::VniWindows);
}

#[test]
fn vni_input() {
    let mut settings = Settings::default();
    settings.engine.input_type = InputType::Vni;
    let mut s = Setup::new(settings);
    s.type_text("Tie61ng Vie65t ");
    assert_eq!(s.text().replace('\u{202f}', ""), "Tiếng Việt ");
}

#[test]
fn click_starts_a_new_word() {
    let mut s = Setup::new(Settings::default());
    s.type_text("vie");
    s.event(Event::MouseDown);
    s.type_text("es");
    assert_eq!(s.text().replace('\u{202f}', ""), "vieé");
}

/// Random typing with backspaces: in every code table, the application ends up with the same
/// text as with Unicode, encoded; with Unicode, the same as the engine's own simulation.
#[test]
fn random_typing_in_every_code_table() {
    let mut seed = 0x5eed_0006u64;
    let mut next = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let keys: Vec<char> = "aaeeiioouuydnghtcmsfrxjwzq[] .,1\u{8}\u{8}\u{8}"
        .chars()
        .collect();
    for case in 0..3_000 {
        let len = 1 + next(30);
        let input: String = (0..len).map(|_| keys[next(keys.len())]).collect();
        let mut settings = Settings::default();
        settings.fix_recommend_browser = false;
        settings.engine.input_type = InputType::ALL[case % 4];
        let mut unicode = Setup::new(settings.clone());
        unicode.type_text(&input);
        let mut engine = nvrkey_engine::Engine::new(settings.engine.clone());
        let expected = nvrkey_engine::simulate(&mut engine, &input);
        assert_eq!(unicode.text(), expected, "{input:?}");

        for table in CodeTable::ALL {
            for graphemes in [false, true] {
                let mut settings = settings.clone();
                settings.engine.code_table = table;
                let mut s = Setup::new(settings);
                s.field.graphemes = graphemes;
                if graphemes {
                    s.host.app = "com.apple.TextEdit".to_owned();
                }
                s.type_text(&input);
                assert_eq!(
                    s.text(),
                    encoded(&expected, table),
                    "{table:?} graphemes {graphemes}: {input:?}"
                );
            }
        }
    }
}

#[test]
fn terminals_get_no_invisible_character() {
    // over ssh, a shell without a UTF-8 locale reads U+202F as Meta-b and moves the cursor
    for app in [
        "com.apple.Terminal",
        "com.googlecode.iterm2",
        "dev.warp.Warp-Stable",
    ] {
        for (spelling, input, expected) in [
            (false, "clear ", "cleả "),
            (true, "clear server Tieengs ", "clear server Tiếng "),
        ] {
            let mut settings = Settings::default();
            settings.engine.check_spelling = spelling;
            settings.engine.restore_if_wrong_spelling = spelling;
            let mut s = Setup::new(settings);
            s.host.app = app.to_owned();
            for ch in input.chars() {
                let k = key_for_char(ch).expect("typable");
                let out = s.key(
                    k & CHAR_MASK,
                    if k & CAPS_MASK != 0 {
                        modifiers::SHIFT
                    } else {
                        0
                    },
                );
                let invisible = out.actions.iter().any(
                    |a| matches!(a, Action::Text(t) if t.contains(&0x202F) || t.contains(&0x200C)),
                );
                assert!(!invisible, "{app}: {:?}", out.actions);
            }
            assert_eq!(s.text(), expected, "{app}");
        }
    }
}
