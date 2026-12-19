//! Golden tests: the engine's answers on large corpora, recorded in `testdata/golden/`.
//!
//! The engine started as a port of OpenKey's, checked event by event against the original C++
//! engine on these corpora. When it was cut down to plain Telex and VNI, the new engine was
//! compared with the old one (its extra features turned off) on every syllable and on 600,000
//! random typing sessions.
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

use nvrkey_engine::keys::*;
use nvrkey_engine::{code, Config, Engine, HookState, InputType};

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
}

struct Case {
    config: Config,
    events: Vec<Event>,
}

/// Type a case as the app would; return the screen and a digest of the answers.
fn run(case: &Case) -> (String, u32) {
    let mut engine = Engine::new(case.config.clone());
    let mut screen: Vec<String> = Vec::new();
    let mut digest = Digest::new();
    for &event in &case.events {
        match event {
            Event::KeyDown { key, caps, other } => {
                engine.key_down(key, caps, other);
                let hook = engine.hook();
                digest.answer(hook);
                if !other {
                    apply(hook, key, caps != 0, &mut screen);
                }
            }
            Event::MouseDown => {
                engine.mouse_down();
                digest.answer(engine.hook());
                screen.push("|".to_owned());
            }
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

fn apply(hook: &HookState, key: u32, caps: bool, screen: &mut Vec<String>) {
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
                screen.push(nvrkey_engine::to_char(data).map_or_else(
                    || format!("<{:x}>", data & (CHAR_MASK | CAPS_MASK)),
                    |c| c.to_string(),
                ));
            }
            if hook.code == code::RESTORE {
                typed(screen);
            }
        }
        _ => {}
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
        })
        .collect()
}

/// The settings in a few characters: input type, spell check, modern orthography.
fn describe_config(case: &Case) -> String {
    let c = &case.config;
    let input = match c.input_type {
        InputType::Telex => 'T',
        InputType::Vni => 'V',
    };
    let flag = |on: bool| if on { '1' } else { '0' };
    format!(
        "{input}{}{}",
        flag(c.check_spelling),
        flag(c.modern_orthography)
    )
}

const CONFIG_LEGEND: &str =
    "settings: input type (T Telex, V VNI), spell check, modern orthography.";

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
fn random_typing() {
    let mut rng = Rng(0x5eed_0001);
    let lines: Vec<String> = (0..10_000)
        .map(|_| line(&random_case(&mut rng), true))
        .collect();
    check(
        "random",
        &format!(
            "Random keys, clicks and settings.\n{CONFIG_LEGEND}\n⌃ control held, ⇪ caps lock."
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
        check_spelling: rng.chance(80),
        modern_orthography: rng.chance(50),
    }
}

fn random_case(rng: &mut Rng) -> Case {
    let config = random_config(rng);
    let events = random_events(rng, config.input_type == InputType::Vni);
    Case { config, events }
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
            _ => {
                caps_lock = !caps_lock;
                continue;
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
    Case { config, events }
}
