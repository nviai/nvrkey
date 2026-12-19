//! The driver against an imaginary application.
#![allow(clippy::field_reassign_with_default)]

use super::*;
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

/// A text field.
#[derive(Default)]
struct Field {
    text: Vec<char>,
    selected: usize,
}

impl Field {
    fn backspace(&mut self) {
        let n = if self.selected > 0 {
            std::mem::take(&mut self.selected)
        } else {
            1.min(self.text.len())
        };
        self.text.truncate(self.text.len() - n);
    }
    fn select_left(&mut self) {
        self.selected += 1.min(self.text.len() - self.selected);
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

/// The text without the invisible characters of the browser workaround.
fn visible(s: &Setup) -> String {
    s.text().replace(['\u{202f}', '\u{200c}'], "")
}

#[test]
fn types_vietnamese() {
    let mut s = Setup::new(Settings::default());
    s.type_text("Tieengs Vieetj dduwowngf ");
    assert_eq!(visible(&s), "Tiếng Việt đường ");
}

#[test]
fn browser_workarounds_give_the_same_text() {
    for (app, spotlight) in [
        ("com.google.Chrome", false),
        ("com.apple.Spotlight", false),
        ("com.apple.Safari", true),
        ("com.sublimetext.3", false),
    ] {
        let mut s = Setup::new(Settings::default());
        s.host.app = app.to_owned();
        s.host.spotlight = spotlight;
        s.type_text("Tieengs Vieetj ass nguowif\u{8}\u{8}");
        assert_eq!(visible(&s), "Tiếng Việt as ngư", "{app}");
    }
}

#[test]
fn a_finished_word_is_left_alone() {
    let mut s = Setup::new(Settings::default());
    // nothing is typed back at a space, tab or return, and those keys are never replaced
    for (key, modifiers) in [
        (KEY_SPACE, 0),
        (KEY_TAB, modifiers::SHIFT),
        (KEY_RETURN, modifiers::SHIFT),
        (KEY_RETURN, modifiers::COMMAND),
        (
            KEY_LEFT,
            modifiers::OPTION | modifiers::NUMERIC_PAD | modifiers::FN,
        ),
    ] {
        s.type_text("windows");
        let out = s.key(key, modifiers);
        assert_eq!(out, Output::default(), "key {key} with {modifiers:#x}");
    }
}

#[test]
fn a_doubled_key_is_typed_after_the_word() {
    let mut s = Setup::new(Settings::default());
    s.type_text("ass ASS ");
    assert_eq!(visible(&s), "as AS ");

    // with caps lock, a digit stays a digit
    let mut settings = Settings::default();
    settings.engine.input_type = InputType::Vni;
    let mut s = Setup::new(settings);
    for ch in "a11".chars() {
        let key = key_for_char(ch).unwrap();
        s.key(key, modifiers::CAPS_LOCK);
    }
    assert_eq!(visible(&s), "A1");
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
    assert_eq!(visible(&s), "Việt Vieetj");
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
fn vni_input() {
    let mut settings = Settings::default();
    settings.engine.input_type = InputType::Vni;
    let mut s = Setup::new(settings);
    s.type_text("Tie61ng Vie65t ");
    assert_eq!(visible(&s), "Tiếng Việt ");
}

#[test]
fn click_starts_a_new_word() {
    let mut s = Setup::new(Settings::default());
    s.type_text("vie");
    s.event(Event::MouseDown);
    s.type_text("es");
    assert_eq!(visible(&s), "vieé");
}

/// Random typing with backspaces: the application ends up with the same text as the engine's
/// own simulation, with every way of replacing text.
#[test]
fn random_typing() {
    let mut seed = 0x5eed_0006u64;
    let mut next = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let keys: Vec<char> = "aaeeiioouuydnghtcmsfrxjwzq[] .,1267\u{8}\u{8}\u{8}"
        .chars()
        .collect();
    for case in 0..6_000 {
        let len = 1 + next(30);
        let input: String = (0..len).map(|_| keys[next(keys.len())]).collect();
        let mut settings = Settings::default();
        settings.engine.input_type = InputType::ALL[case % 2];
        let mut engine = nvrkey_engine::Engine::new(settings.engine.clone());
        let expected = nvrkey_engine::simulate(&mut engine, &input);

        for (app, spotlight) in [
            ("com.example.Editor", false),
            ("com.google.Chrome", false),
            ("com.sublimetext.3", false),
            ("com.apple.Safari", true),
            ("com.apple.Terminal", false),
        ] {
            let mut s = Setup::new(settings.clone());
            s.host.app = app.to_owned();
            s.host.spotlight = spotlight;
            s.type_text(&input);
            assert_eq!(visible(&s), expected, "{app}: {input:?}");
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
        let mut s = Setup::new(Settings::default());
        s.host.app = app.to_owned();
        for ch in "clear Tieengs Vieetj ".chars() {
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
        assert_eq!(s.text(), "clear Tiếng Việt ", "{app}");
    }
}
