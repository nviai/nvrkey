//! Golden tests: the engine's answers on large corpora, recorded in `testdata/golden/`.
//!
//! The recorded answers come from this engine, fixes for OpenKey's bugs included. Before the
//! fixes could be turned off, the engine was checked event by event against OpenKey's original
//! C++ engine, on these corpora and many more random cases, and what each fix changes was
//! reviewed case by case; the C++ engine was then removed from the repository.
//!
//! A line per case: the input, `→`, what ends up on screen, and a digest of every answer the
//! engine gave (so a change in what is deleted and retyped shows even when the text doesn't).
//! On a mismatch, the new answers are written to `target/golden/` for diffing.
//!
//! After an intended change, re-record with `NVRKEY_BLESS=1 cargo test --test golden` and
//! review the diff of `testdata/golden/`.

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use nvrkey_engine::convert::{self, Options};
use nvrkey_engine::keys::*;
use nvrkey_engine::{code, CodeTable, Config, Engine, HookState, InputType, Macros};

// ---- the harness ---------------------------------------------------------------------------

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Compare `actual` (a header comment and one line per case) with the recorded file.
fn check(name: &str, header: &str, lines: &[String]) {
    let mut actual = String::new();
    for line in header.lines() {
        let _ = writeln!(actual, "# {line}");
    }
    for line in lines {
        actual.push_str(line);
        actual.push('\n');
    }
    let golden = root().join("testdata/golden").join(format!("{name}.txt"));
    if std::env::var_os("NVRKEY_BLESS").is_some() {
        fs::write(&golden, &actual).expect("write golden file");
        return;
    }
    let expected = fs::read_to_string(&golden).unwrap_or_default();
    if expected == actual {
        return;
    }
    let out = root().join("target/golden").join(format!("{name}.txt"));
    fs::create_dir_all(out.parent().unwrap()).expect("create target/golden");
    fs::write(&out, &actual).expect("write actual answers");

    let expected_lines: std::collections::HashSet<&str> = expected.lines().collect();
    let actual_lines: std::collections::HashSet<&str> = actual.lines().collect();
    let mut message = format!(
        "{name}: the answers changed.\n  recorded: {}\n  now:      {}\n",
        golden.display(),
        out.display()
    );
    for (label, from, to) in [
        ("recorded", &expected, &actual_lines),
        ("now", &actual, &expected_lines),
    ] {
        let only: Vec<&str> = from.lines().filter(|l| !to.contains(l)).collect();
        let _ = writeln!(message, "{} lines only {label}:", only.len());
        for line in only.iter().take(15) {
            let _ = writeln!(message, "  {line}");
        }
    }
    panic!("{message}");
}

#[derive(Clone, Copy, Debug)]
enum Event {
    /// caps: 0 none, 1 shift, 2 caps lock; other: command, control or option held.
    KeyDown {
        key: u32,
        caps: u8,
        other: bool,
    },
    MouseDown,
    EnglishKeyDown {
        key: u32,
        caps: bool,
        other: bool,
    },
    TempOffSpelling,
    TempOffEngine(bool),
    StartNewSession,
}

struct Case {
    config: Config,
    /// Indices into [`MACROS`].
    macros: u16,
    events: Vec<Event>,
}

const MACROS: [(&str, &str); 12] = [
    ("vn", "Việt Nam"),
    ("ko", "không"),
    ("đc", "được"),
    ("btw", "by the way"),
    ("hn", "Hà Nội"),
    ("ms", "millisecond"),
    ("tphcm", "Thành phố Hồ Chí Minh"),
    ("a", "anh"),
    ("e", "em"),
    (":)", "☺"),
    ("w", "with"),
    ("Kg", "Kilogram"),
];

/// Type a case as OpenKey's app would; return the screen (one entry per engine character) and
/// a digest of the answers.
fn run(case: &Case) -> (String, u32) {
    let mut engine = Engine::new(case.config.clone());
    for (n, (text, content)) in MACROS.iter().enumerate() {
        if case.macros & (1 << n) != 0 {
            engine.macros_mut().add(text, content);
        }
    }
    let table = case.config.code_table;
    let mut screen: Vec<String> = Vec::new();
    let mut digest = Digest::new();
    for &event in &case.events {
        let typed = match event {
            Event::KeyDown { key, caps, other } => {
                engine.key_down(key, caps, other);
                (!other).then_some((key, caps != 0))
            }
            Event::MouseDown => {
                engine.mouse_down();
                screen.push("|".to_owned());
                None
            }
            Event::EnglishKeyDown { key, caps, other } => {
                engine.english_mode_key_down(key, caps, other);
                (!other).then_some((key, caps))
            }
            Event::TempOffSpelling => {
                engine.temp_off_spell_checking();
                continue;
            }
            Event::TempOffEngine(off) => {
                engine.temp_off_engine(off);
                continue;
            }
            Event::StartNewSession => {
                engine.start_new_session();
                continue;
            }
        };
        let hook = engine.hook();
        digest.answer(hook);
        if let Some((key, caps)) = typed {
            apply(hook, key, caps, table, &mut screen);
        }
        if matches!(event, Event::KeyDown { .. })
            && hook.code == code::RESTORE_AND_START_NEW_SESSION
        {
            // the app's part
            engine.start_new_session();
        }
    }
    assert_eq!(
        engine.out_of_range_reads(),
        0,
        "read outside the word buffer: {}",
        describe(&case.events)
    );
    (screen.concat(), digest.finish())
}

fn apply(hook: &HookState, key: u32, caps: bool, table: CodeTable, screen: &mut Vec<String>) {
    let typed = |screen: &mut Vec<String>| match key {
        KEY_DELETE => {
            screen.pop();
        }
        KEY_RETURN | KEY_ENTER => screen.push("⏎".to_owned()),
        _ => {
            if let Some(ch) = char_for_key(key | if caps { CAPS_MASK } else { 0 }) {
                screen.push(ch.to_string());
            }
        }
    };
    let erase = |screen: &mut Vec<String>, n: u8| {
        screen.truncate(screen.len().saturating_sub(usize::from(n)));
    };
    match hook.code {
        code::DO_NOTHING => typed(screen),
        code::WILL_PROCESS | code::RESTORE | code::RESTORE_AND_START_NEW_SESSION => {
            erase(screen, hook.backspace_count);
            let count = usize::from(hook.new_char_count).min(MAX_BUFF);
            for &data in hook.char_data[..count].iter().rev() {
                screen.push(render(data, table));
            }
            if hook.code != code::WILL_PROCESS {
                typed(screen);
            }
        }
        code::REPLACE_MACRO => {
            erase(screen, hook.backspace_count);
            for &data in &hook.macro_data {
                screen.push(render(data, table));
            }
            typed(screen);
        }
        _ => {}
    }
}

/// An engine character as the app types it: legacy code tables as one character per byte.
fn render(data: u32, table: CodeTable) -> String {
    let ch = |c: u32| char::from_u32(c).unwrap_or('\u{fffd}');
    if data & PURE_CHARACTER_MASK != 0 {
        return ch(data & !PURE_CHARACTER_MASK).to_string();
    }
    if data & CHAR_CODE_MASK == 0 {
        return char_for_key(data & (CHAR_MASK | CAPS_MASK)).map_or_else(
            || format!("<{:x}>", data & (CHAR_MASK | CAPS_MASK)),
            |c| c.to_string(),
        );
    }
    let code = data & CHAR_MASK;
    match table {
        CodeTable::Unicode | CodeTable::Tcvn3 => ch(code).to_string(),
        CodeTable::VniWindows | CodeTable::Cp1258 => {
            let mut s = ch(code & 0xFF).to_string();
            if code >> 8 > 32 {
                s.push(ch(code >> 8));
            }
            s
        }
        CodeTable::UnicodeCompound => {
            const MARKS: [u32; 5] = [0x0301, 0x0300, 0x0309, 0x0303, 0x0323];
            let mut s = ch(code & 0x1FFF).to_string();
            if let Some(&mark) = (code >> 13)
                .checked_sub(1)
                .and_then(|i| MARKS.get(i as usize))
            {
                s.push(ch(mark));
            }
            s
        }
    }
}

/// FNV-1a over what the app reads from each answer.
struct Digest(u64);

impl Digest {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
    fn word(&mut self, w: u32) {
        for b in w.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    fn answer(&mut self, hook: &HookState) {
        self.word(hook.code.into());
        self.word(hook.backspace_count.into());
        self.word(hook.new_char_count.into());
        self.word(hook.ext_code.into());
        let count = usize::from(hook.new_char_count).min(MAX_BUFF);
        for &data in &hook.char_data[..count] {
            self.word(data);
        }
        if hook.code == code::REPLACE_MACRO {
            for &data in &hook.macro_data {
                self.word(data);
            }
        }
    }
    fn finish(&self) -> u32 {
        (self.0 ^ (self.0 >> 32)) as u32
    }
}

/// Events as readable text: typed characters, `⌫` backspace, `⏎` return, `🖱` click…
fn describe(events: &[Event]) -> String {
    events
        .iter()
        .map(|e| match *e {
            Event::KeyDown { key, caps, other } => {
                let base = match key {
                    KEY_DELETE => "⌫".to_owned(),
                    KEY_RETURN => "⏎".to_owned(),
                    KEY_ENTER => "⌤".to_owned(),
                    KEY_TAB => "⇥".to_owned(),
                    KEY_ESC => "⎋".to_owned(),
                    KEY_LEFT => "←".to_owned(),
                    KEY_RIGHT => "→".to_owned(),
                    KEY_UP => "↑".to_owned(),
                    KEY_DOWN => "↓".to_owned(),
                    _ => char_for_key(key | if caps == 1 { CAPS_MASK } else { 0 })
                        .map_or(format!("<{key}>"), |c| c.to_string()),
                };
                let caps_lock = if caps == 2 { "⇪" } else { "" };
                let ctrl = if other { "⌃" } else { "" };
                format!("{ctrl}{caps_lock}{base}")
            }
            Event::MouseDown => "🖱".to_owned(),
            Event::EnglishKeyDown { key, caps, other } => format!(
                "[en:{}{}]",
                if other { "⌃" } else { "" },
                char_for_key(key | if caps { CAPS_MASK } else { 0 }).unwrap_or('?')
            ),
            Event::TempOffSpelling => "[spell-off]".to_owned(),
            Event::TempOffEngine(off) => format!("[engine-off:{off}]"),
            Event::StartNewSession => "[new-word]".to_owned(),
        })
        .collect()
}

/// The settings in a few characters: input type and code table, the flags, the macros.
fn describe_config(case: &Case) -> String {
    let c = &case.config;
    let input = match c.input_type {
        InputType::Telex => 'T',
        InputType::Vni => 'V',
        InputType::SimpleTelex1 => '1',
        InputType::SimpleTelex2 => '2',
    };
    let flags: String = [
        c.free_mark,
        c.check_spelling,
        c.modern_orthography,
        c.quick_telex,
        c.restore_if_wrong_spelling,
        c.use_macro,
        c.auto_caps_macro,
        c.upper_case_first_char,
        c.allow_consonant_zfwj,
        c.quick_start_consonant,
        c.quick_end_consonant,
    ]
    .iter()
    .map(|&f| if f { '1' } else { '0' })
    .collect();
    format!("{input}{} {flags} {:03x}", c.code_table as u8, case.macros)
}

const CONFIG_LEGEND: &str =
    "settings: input type (T Telex, V VNI, 1/2 Simple Telex) and code table \
(0 Unicode, 1 TCVN3, 2 VNI Windows, 3 Unicode compound, 4 CP 1258);\nflags free mark, spell \
check, modern orthography, quick Telex, restore, macros, auto caps macros, capitalize first \
letter,\nzfwj, quick start consonant, quick end consonant; the macros used, as a bit set.";

fn line(case: &Case, with_config: bool) -> String {
    let (screen, digest) = run(case);
    let config = if with_config {
        format!("{} | ", describe_config(case))
    } else {
        String::new()
    };
    format!(
        "{config}{} → {screen:?} #{digest:08x}",
        describe(&case.events)
    )
}

/// Key events that type `text` on a US keyboard.
fn text_events(text: &str) -> Vec<Event> {
    text.chars()
        .filter_map(|ch| {
            let key = key_for_char(ch)?;
            Some(Event::KeyDown {
                key: key & CHAR_MASK,
                caps: u8::from(key & CAPS_MASK != 0),
                other: false,
            })
        })
        .collect()
}

fn read_lines(path: &str) -> Vec<String> {
    let path = root().join(path);
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

fn word_case(config: &Config, word: &str) -> Case {
    Case {
        config: config.clone(),
        macros: 0,
        events: text_events(&format!("{word} ")),
    }
}

fn vni() -> Config {
    Config {
        input_type: InputType::Vni,
        ..Config::default()
    }
}

// ---- typing --------------------------------------------------------------------------------

fn syllables(name: &str, config: &Config, words: &[String], about: &str) {
    let lines: Vec<String> = words
        .iter()
        .map(|w| line(&word_case(config, w), false))
        .collect();
    check(name, about, &lines);
}

#[test]
fn telex_syllables() {
    syllables(
        "telex-syllables",
        &Config::default(),
        &read_lines("testdata/vi-rs/all_telex.txt"),
        "Every Vietnamese syllable typed with Telex (default settings), then space.",
    );
}

#[test]
fn telex_syllables_tone_last() {
    let words: Vec<String> = read_lines("testdata/vi-rs/all_telex.txt")
        .iter()
        .map(|w| tone_key_last(w))
        .collect();
    syllables(
        "telex-syllables-tone-last",
        &Config::default(),
        &words,
        "Every Vietnamese syllable typed with Telex, the tone key last.",
    );
}

#[test]
fn vni_syllables() {
    syllables(
        "vni-syllables",
        &vni(),
        &read_lines("testdata/vi-rs/all_vni.txt"),
        "Every Vietnamese syllable typed with VNI, then space.",
    );
}

/// vi-rs types the tone key right after the vowels ("tusng"); most people type it last ("tungs").
fn tone_key_last(keys: &str) -> String {
    let Some(first_vowel) = keys.find(|c| "aeiouy".contains(c)) else {
        return keys.to_owned();
    };
    let Some(offset) = keys[first_vowel..].find(|c| "sfrxj".contains(c)) else {
        return keys.to_owned();
    };
    let at = first_vowel + offset;
    format!("{}{}{}", &keys[..at], &keys[at + 1..], &keys[at..=at])
}

/// English words typed with Telex: only those that don't come out as typed are recorded.
fn english(name: &str, path: &str, about: &str) {
    let config = Config::default();
    let words: Vec<String> = read_lines(path)
        .into_iter()
        .filter(|w| w.chars().all(|c| c.is_ascii_alphabetic()))
        .collect();
    let mut changed = Vec::new();
    for word in &words {
        let case = word_case(&config, word);
        let (screen, _) = run(&case);
        if screen != format!("{word} ") {
            changed.push(line(&case, false));
        }
    }
    let header = format!(
        "{about}\nOnly the words that don't come out as typed: {} of {}.",
        changed.len(),
        words.len()
    );
    check(name, &header, &changed);
}

#[test]
fn english_words() {
    english(
        "english",
        "testdata/english.txt",
        "Common English words typed with Telex (default settings), then space.",
    );
}

#[test]
fn english_dictionary() {
    english(
        "english-dictionary",
        "testdata/web2/words.txt",
        "The words of Webster's Second International typed with Telex (default settings).",
    );
}

#[test]
fn random_typing() {
    let mut rng = Rng(0x5eed_0001);
    let lines: Vec<String> = (0..10_000)
        .map(|_| line(&random_case(&mut rng), true))
        .collect();
    check(
        "random",
        &format!(
            "Random keys, clicks and settings.\n{CONFIG_LEGEND}\n⌃ control held, ⇪ caps lock, \
             [en:x] a key in English mode, [new-word] the app starts a new word."
        ),
        &lines,
    );
}

#[test]
fn long_words() {
    let mut rng = Rng(0x5eed_0004);
    let lines: Vec<String> = (0..1_000)
        .map(|_| line(&long_word_case(&mut rng), true))
        .collect();
    check(
        "long-words",
        &format!(
            "Words longer than the engine's 32-key buffer, then backspaces back across it.\n\
             {CONFIG_LEGEND}"
        ),
        &lines,
    );
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

fn random_config(rng: &mut Rng) -> Config {
    Config {
        input_type: rng.pick(&InputType::ALL),
        code_table: if rng.chance(60) {
            CodeTable::Unicode
        } else {
            rng.pick(&CodeTable::ALL)
        },
        free_mark: rng.chance(15),
        check_spelling: rng.chance(80),
        modern_orthography: rng.chance(50),
        quick_telex: rng.chance(30),
        restore_if_wrong_spelling: rng.chance(70),
        use_macro: rng.chance(40),
        auto_caps_macro: rng.chance(40),
        upper_case_first_char: rng.chance(30),
        allow_consonant_zfwj: rng.chance(30),
        quick_start_consonant: rng.chance(25),
        quick_end_consonant: rng.chance(25),
    }
}

fn random_case(rng: &mut Rng) -> Case {
    let config = random_config(rng);
    let mut macros = 0;
    if config.use_macro {
        for n in 0..MACROS.len() {
            if rng.chance(60) {
                macros |= 1 << n;
            }
        }
    }
    let events = random_events(rng, config.input_type == InputType::Vni);
    Case {
        config,
        macros,
        events,
    }
}

fn random_events(rng: &mut Rng, vni: bool) -> Vec<Event> {
    const COMMON: &[char] = &[
        'a', 'e', 'i', 'o', 'u', 'y', 'n', 'g', 'h', 't', 'c', 'm', 'd', 'q', 'k', 'p', 'l', 'b',
        'v', 'x', 's', 'r',
    ];
    const TELEX: &[char] = &[
        's', 'f', 'r', 'x', 'j', 'w', 'a', 'o', 'e', 'd', 'z', '[', ']',
    ];
    const DIGITS: &[char] = &['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'];
    const PUNCTUATION: &[char] = &[
        '.', ',', ';', '\'', '/', '-', '=', '`', '\\', '!', '?', ':', '"', '(', ')',
    ];
    const OTHER_KEYS: &[u32] = &[
        KEY_RETURN, KEY_ENTER, KEY_TAB, KEY_ESC, KEY_LEFT, KEY_RIGHT, KEY_UP, KEY_DOWN,
    ];

    let mut events = Vec::new();
    let len = if rng.chance(5) {
        40 + rng.below(30)
    } else {
        1 + rng.below(40)
    };
    let mut caps_lock = false;
    for _ in 0..len {
        let roll = rng.below(1000);
        let key_event = |rng: &mut Rng, ch: char, caps_lock: bool| {
            let key = key_for_char(ch).expect("typable");
            let shift = key & CAPS_MASK != 0 || (ch.is_ascii_alphabetic() && rng.chance(10));
            Event::KeyDown {
                key: key & CHAR_MASK,
                caps: if shift {
                    1
                } else if caps_lock && ch.is_ascii_alphabetic() {
                    2
                } else {
                    0
                },
                other: false,
            }
        };
        let event = match roll {
            0..=449 => {
                let ch = rng.pick(COMMON);
                key_event(rng, ch, caps_lock)
            }
            450..=649 => {
                let ch = rng.pick(if vni { DIGITS } else { TELEX });
                key_event(rng, ch, caps_lock)
            }
            650..=769 => key_event(rng, ' ', false),
            770..=859 => Event::KeyDown {
                key: KEY_DELETE,
                caps: 0,
                other: false,
            },
            860..=899 => {
                let ch = rng.pick(PUNCTUATION);
                key_event(rng, ch, false)
            }
            900..=919 => {
                let ch = rng.pick(DIGITS);
                key_event(rng, ch, false)
            }
            920..=939 => Event::KeyDown {
                key: rng.pick(OTHER_KEYS),
                caps: 0,
                other: false,
            },
            940..=949 => Event::MouseDown,
            950..=959 => Event::KeyDown {
                key: key_for_char(rng.pick(COMMON)).unwrap() & CHAR_MASK,
                caps: 0,
                other: true,
            },
            960..=967 => Event::TempOffSpelling,
            968..=975 => Event::TempOffEngine(rng.chance(80)),
            976..=979 => Event::StartNewSession,
            980..=989 => {
                caps_lock = !caps_lock;
                continue;
            }
            _ => {
                let ch = rng.pick(COMMON);
                Event::EnglishKeyDown {
                    key: key_for_char(ch).unwrap() & CHAR_MASK,
                    caps: rng.chance(20),
                    other: rng.chance(5),
                }
            }
        };
        events.push(event);
    }
    events
}

fn long_word_case(rng: &mut Rng) -> Case {
    let config = random_config(rng);
    let letters: Vec<char> = "aeiouyngthcdswfrxjzq[]".chars().collect();
    let len = 30 + rng.below(70);
    let mut text: String = (0..len).map(|_| rng.pick(&letters)).collect();
    if rng.chance(50) {
        text.push(' ');
    }
    let mut events = text_events(&text);
    for _ in 0..rng.below(len + 10) {
        events.push(Event::KeyDown {
            key: KEY_DELETE,
            caps: 0,
            other: false,
        });
        if rng.chance(15) {
            let ch = rng.pick(&letters);
            events.extend(text_events(&ch.to_string()));
        }
    }
    if rng.chance(50) {
        events.extend(text_events(" "));
    }
    Case {
        config,
        macros: 0,
        events,
    }
}

// ---- the conversion tool -------------------------------------------------------------------

const VIETNAMESE: &str = "aăâbcdđeêghiklmnoôơpqrstuưvxy\
    áàảãạắằẳẵặấầẩẫậéèẻẽẹếềểễệíìỉĩịóòỏõọốồổỗộớờởỡợúùủũụứừửữựýỳỷỹỵ\
    AĂÂBCDĐEÊGHIKLMNOÔƠPQRSTUƯVXY\
    ÁÀẢÃẠẮẰẲẴẶẤẦẨẪẬÉÈẺẼẸẾỀỂỄỆÍÌỈĨỊÓÒỎÕỌỐỒỔỖỘỚỜỞỠỢÚÙỦŨỤỨỪỬỮỰÝỲỶỸỴ";

#[test]
fn convert_random_text() {
    let vietnamese: Vec<char> = VIETNAMESE.chars().collect();
    let other: Vec<char> = " .,?!\n\t-0123456789fjwzFJWZçÇßЖж😀€".chars().collect();
    let mut rng = Rng(0x5eed_0002);
    let mut lines = Vec::new();
    for _ in 0..3_000 {
        let len = 1 + rng.below(40);
        let text: String = (0..len)
            .map(|_| {
                if rng.chance(75) {
                    rng.pick(&vietnamese)
                } else {
                    rng.pick(&other)
                }
            })
            .collect();
        let from = rng.pick(&CodeTable::ALL);
        let source = convert::convert(
            &text,
            &Options {
                to: from,
                ..Options::default()
            },
        );
        let options = Options {
            from,
            to: rng.pick(&CodeTable::ALL),
            to_all_caps: rng.chance(20),
            to_all_non_caps: rng.chance(20),
            to_caps_first_letter: rng.chance(20),
            to_caps_each_word: rng.chance(20),
            remove_mark: rng.chance(20),
        };
        let flags: String = [
            options.to_all_caps,
            options.to_all_non_caps,
            options.to_caps_first_letter,
            options.to_caps_each_word,
            options.remove_mark,
        ]
        .iter()
        .map(|&f| if f { '1' } else { '0' })
        .collect();
        let result = convert::convert(&source, &options);
        lines.push(format!(
            "{}{} {flags} | {source:?} → {result:?}",
            from as u8, options.to as u8
        ));
    }
    check(
        "convert",
        "The conversion tool on random text: code tables from and to (0 Unicode, 1 TCVN3, \
         2 VNI Windows,\n3 Unicode compound, 4 CP 1258); all caps, all small, capitalize the first \
         letter, each word,\nremove marks; the text (in the first code table, a character per \
         byte for legacy tables) → result.",
        &lines,
    );
}

#[test]
fn convert_round_trip() {
    let letters: Vec<char> = format!("{VIETNAMESE} .,?!\n-0123456789fjwz")
        .chars()
        .collect();
    let mut rng = Rng(0x5eed_0005);
    for _ in 0..20_000 {
        let len = 1 + rng.below(40);
        let text: String = (0..len).map(|_| rng.pick(&letters)).collect();
        let to = rng.pick(&CodeTable::ALL);
        let there = Options {
            to,
            ..Options::default()
        };
        let back = Options {
            from: to,
            ..Options::default()
        };
        let round = convert::convert(&convert::convert(&text, &there), &back);
        // TCVN3 toned capitals share their code with the small letter: they come back small.
        let expected: String = text
            .chars()
            .map(|c| {
                let small = c.to_lowercase().next().unwrap_or(c);
                let shared = convert::convert(&c.to_string(), &there)
                    == convert::convert(&small.to_string(), &there);
                if shared {
                    small
                } else {
                    c
                }
            })
            .collect();
        assert_eq!(round, expected, "{to:?}: {text:?}");
    }
}

// ---- macro files ---------------------------------------------------------------------------

#[test]
fn macro_files() {
    let pieces = [
        "vn",
        "ko",
        "đc",
        "btw",
        ":)",
        "::",
        "a:b",
        "Việt Nam",
        "không",
        "x",
        "",
        "😀",
        "\r",
        "AB",
        "ab",
    ];
    let mut rng = Rng(0x5eed_0003);
    let mut lines = Vec::new();
    for _ in 0..300 {
        let table = rng.pick(&CodeTable::ALL);
        let mut macros = Macros::new(table);
        let mut file = vec!["header".to_owned()];
        for _ in 0..rng.below(8) {
            let text = format!("{}{}", rng.pick(&pieces), rng.pick(&pieces));
            let content = format!("{}{}", rng.pick(&pieces), rng.pick(&pieces));
            if rng.chance(50) {
                macros.add(&text, &content);
            }
            file.push(format!("{text}:{content}"));
        }
        let bytes = macros.to_bytes();
        let mut loaded = Macros::new(table);
        loaded.load_bytes(&bytes);
        assert_eq!(loaded, macros, "binary format round trip");

        let file = file.join("\n");
        let append = rng.chance(50);
        macros.load_text(&file, append);
        lines.push(format!(
            "{} {} | {file:?} → {} {:?}",
            table as u8,
            u8::from(append),
            hex(&macros.to_bytes()),
            macros.to_text()
        ));
    }
    check(
        "macro-files",
        "Macros saved in OpenKey's formats: code table, whether the file is added to the macros \
         (1)\nor replaces them (0) | the text file read → the binary format, then the text file \
         written.\nThe binary data before reading the file isn't shown; it round-trips.",
        &lines,
    );
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
