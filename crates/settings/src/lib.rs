//! NVRKey's settings window. The app starts it as a second process (`<app> --settings`); it
//! edits the files in the app's [`Store`], and the running app reloads them when they change.
//!
//! Each change is read-modify-write on the settings file, so that it never undoes what the
//! app saved meanwhile (the language switched by hotkey, a code table remembered per app).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use nvrkey_app::{Hotkey, Settings, Store};
use nvrkey_engine::keys::{char_for_key, key_for_char, CHAR_MASK, KEY_SPACE};
use nvrkey_engine::{CodeTable, InputType, Macros};
use slint::{ComponentHandle, ModelRc, SharedString, StandardListViewItem, VecModel};

slint::include_modules!();

/// The page to show first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Typing,
    Macros,
    Conversion,
    System,
    About,
}

impl Page {
    /// From a command line argument ("macros"…).
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "typing" => Page::Typing,
            "macros" => Page::Macros,
            "conversion" => Page::Conversion,
            "system" => Page::System,
            "about" => Page::About,
            _ => return None,
        })
    }
}

/// An on/off setting, on one page of the window.
struct Toggle {
    label: &'static str,
    page: i32,
    get: fn(&Settings) -> bool,
    set: fn(&mut Settings, bool),
}

const TOGGLES: &[Toggle] = &[
    Toggle {
        label: "Kiểm tra chính tả",
        page: 0,
        get: |s| s.engine.check_spelling,
        set: |s, v| s.engine.check_spelling = v,
    },
    Toggle {
        label: "Khôi phục phím với từ sai chính tả",
        page: 0,
        get: |s| s.engine.restore_if_wrong_spelling,
        set: |s, v| s.engine.restore_if_wrong_spelling = v,
    },
    Toggle {
        label: "Đặt dấu kiểu mới (oà, uý)",
        page: 0,
        get: |s| s.engine.modern_orthography,
        set: |s, v| s.engine.modern_orthography = v,
    },
    Toggle {
        label: "Bỏ dấu tự do",
        page: 0,
        get: |s| s.engine.free_mark,
        set: |s, v| s.engine.free_mark = v,
    },
    Toggle {
        label: "Gõ nhanh Telex (cc → ch, gg → gi, kk → kh, nn → ng, qq → qu, pp → ph, tt → th)",
        page: 0,
        get: |s| s.engine.quick_telex,
        set: |s, v| s.engine.quick_telex = v,
    },
    Toggle {
        label: "Gõ nhanh phụ âm đầu (f → ph, j → gi, w → qu)",
        page: 0,
        get: |s| s.engine.quick_start_consonant,
        set: |s, v| s.engine.quick_start_consonant = v,
    },
    Toggle {
        label: "Gõ nhanh phụ âm cuối (g → ng, h → nh, k → ch)",
        page: 0,
        get: |s| s.engine.quick_end_consonant,
        set: |s, v| s.engine.quick_end_consonant = v,
    },
    Toggle {
        label: "Cho phép phụ âm z, f, w, j",
        page: 0,
        get: |s| s.engine.allow_consonant_zfwj,
        set: |s, v| s.engine.allow_consonant_zfwj = v,
    },
    Toggle {
        label: "Viết hoa chữ cái đầu câu",
        page: 0,
        get: |s| s.engine.upper_case_first_char,
        set: |s, v| s.engine.upper_case_first_char = v,
    },
    Toggle {
        label: "Tạm tắt kiểm tra chính tả bằng phím Control",
        page: 0,
        get: |s| s.temp_off_spelling,
        set: |s, v| s.temp_off_spelling = v,
    },
    Toggle {
        label: "Tạm tắt NVRKey bằng phím Command / Windows",
        page: 0,
        get: |s| s.temp_off_nvrkey,
        set: |s, v| s.temp_off_nvrkey = v,
    },
    Toggle {
        label: "Bật gõ tắt",
        page: 1,
        get: |s| s.engine.use_macro,
        set: |s, v| s.engine.use_macro = v,
    },
    Toggle {
        label: "Gõ tắt cả khi gõ tiếng Anh",
        page: 1,
        get: |s| s.macro_in_english_mode,
        set: |s, v| s.macro_in_english_mode = v,
    },
    Toggle {
        label: "Tự viết hoa gõ tắt (Vn → Việt Nam, VN → VIỆT NAM)",
        page: 1,
        get: |s| s.engine.auto_caps_macro,
        set: |s, v| s.engine.auto_caps_macro = v,
    },
    Toggle {
        label: "Bỏ dấu",
        page: 2,
        get: |s| s.convert.remove_mark,
        set: |s, v| s.convert.remove_mark = v,
    },
    Toggle {
        label: "VIẾT HOA TẤT CẢ",
        page: 2,
        get: |s| s.convert.to_all_caps,
        set: |s, v| {
            s.convert.to_all_caps = v;
            if v {
                s.convert.to_all_non_caps = false;
            }
        },
    },
    Toggle {
        label: "viết thường tất cả",
        page: 2,
        get: |s| s.convert.to_all_non_caps,
        set: |s, v| {
            s.convert.to_all_non_caps = v;
            if v {
                s.convert.to_all_caps = false;
            }
        },
    },
    Toggle {
        label: "Viết hoa chữ cái đầu câu",
        page: 2,
        get: |s| s.convert.to_caps_first_letter,
        set: |s, v| s.convert.to_caps_first_letter = v,
    },
    Toggle {
        label: "Viết Hoa Chữ Cái Đầu Mỗi Từ",
        page: 2,
        get: |s| s.convert.to_caps_each_word,
        set: |s, v| s.convert.to_caps_each_word = v,
    },
    Toggle {
        label: "Thông báo khi chuyển mã xong",
        page: 2,
        get: |s| s.convert_alert,
        set: |s, v| s.convert_alert = v,
    },
    Toggle {
        label: "Khởi động cùng máy",
        page: 3,
        get: |s| s.run_on_startup,
        set: |s, v| s.run_on_startup = v,
    },
    Toggle {
        label: "Nhớ ngôn ngữ theo ứng dụng",
        page: 3,
        get: |s| s.smart_switch,
        set: |s, v| s.smart_switch = v,
    },
    Toggle {
        label: "Nhớ bảng mã theo ứng dụng",
        page: 3,
        get: |s| s.remember_code,
        set: |s, v| s.remember_code = v,
    },
    Toggle {
        label: "Tắt khi dùng bàn phím ngôn ngữ khác",
        page: 3,
        get: |s| s.other_language,
        set: |s, v| s.other_language = v,
    },
    Toggle {
        label: "Tương thích bố cục bàn phím khác US",
        page: 3,
        get: |s| s.layout_compat,
        set: |s, v| s.layout_compat = v,
    },
    Toggle {
        label: "Sửa lỗi gợi ý của trình duyệt",
        page: 3,
        get: |s| s.fix_recommend_browser,
        set: |s, v| s.fix_recommend_browser = v,
    },
    Toggle {
        label: "Sửa lỗi trên Chrome, Edge, Brave (thử nghiệm)",
        page: 3,
        get: |s| s.fix_chromium_browser,
        set: |s, v| s.fix_chromium_browser = v,
    },
    Toggle {
        label: "Gửi từng phím",
        page: 3,
        get: |s| s.send_key_step_by_step,
        set: |s, v| s.send_key_step_by_step = v,
    },
];

const INPUT_TYPES: [&str; 4] = ["Telex", "VNI", "Simple Telex 1", "Simple Telex 2"];
const CODE_TABLES: [&str; 5] = [
    "Unicode dựng sẵn",
    "TCVN3 (ABC)",
    "VNI Windows",
    "Unicode tổ hợp",
    "Vietnamese Locale CP 1258",
];

/// What the modifier keys are called on this platform.
fn modifier_labels() -> [&'static str; 4] {
    if cfg!(target_os = "macos") {
        ["⌃", "⌥", "⌘", "⇧"]
    } else if cfg!(windows) {
        ["Ctrl", "Alt", "Win", "Shift"]
    } else {
        ["Ctrl", "Alt", "Super", "Shift"]
    }
}

/// The key of a shortcut as shown in its text field.
fn key_text(hotkey: Hotkey) -> String {
    match hotkey.key() {
        None => String::new(),
        Some(KEY_SPACE) => "Space".to_owned(),
        Some(key) => char_for_key(key).map_or(format!("#{key}"), |c| c.to_uppercase().to_string()),
    }
}

/// The key typed in a shortcut's text field: `Ok(None)` when empty (modifiers alone).
fn parse_key(text: &str) -> Result<Option<u32>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if text.eq_ignore_ascii_case("space") || text == "␣" {
        return Ok(Some(KEY_SPACE));
    }
    let mut chars = text.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if let Some(key) = c.to_lowercase().next().and_then(key_for_char) {
            return Ok(Some(key & CHAR_MASK));
        }
    }
    Err(format!(
        "“{text}” không phải một phím: hãy nhập một chữ, số, dấu hoặc Space."
    ))
}

fn hotkey_data(hotkey: Hotkey) -> HotkeyData {
    HotkeyData {
        control: hotkey.control(),
        option: hotkey.option(),
        command: hotkey.command(),
        shift: hotkey.shift(),
        key: key_text(hotkey).into(),
        beep: hotkey.beep(),
    }
}

/// The shortcut in the editor: `Ok(NONE)` without modifiers, as no key alone can be a shortcut.
fn hotkey_from(data: &HotkeyData) -> Result<Hotkey, String> {
    let key = parse_key(&data.key)?;
    if !(data.control || data.option || data.command || data.shift) {
        return Ok(Hotkey::NONE.with_beep(data.beep));
    }
    if key.is_none() && !(data.control || data.option || data.command) && data.shift {
        return Err("Chỉ phím Shift thì không làm phím tắt được.".into());
    }
    Ok(Hotkey::new(data.control, data.option, data.command, data.shift, key).with_beep(data.beep))
}

/// The window's state between callbacks.
struct State {
    store: Store,
    /// When the window last wrote or read the settings file.
    stamp: Option<SystemTime>,
    macros: Macros,
    macros_stamp: Option<SystemTime>,
}

impl State {
    /// Apply a change to the saved settings.
    fn update(&mut self, change: impl FnOnce(&mut Settings)) -> Settings {
        let mut settings = self.store.load_settings();
        change(&mut settings);
        self.store.save_settings(&settings);
        self.stamp = self.store.settings_stamp();
        settings
    }

    fn load_macros(&mut self) {
        self.macros = Macros::new(CodeTable::Unicode);
        if let Some(text) = self.store.macros_text() {
            self.macros.load_text(&text, false);
        }
        self.macros_stamp = self.store.macros_stamp();
    }

    fn save_macros(&mut self) {
        self.store.save_macros_text(&self.macros.to_text());
        self.macros_stamp = self.store.macros_stamp();
    }

    /// The macros, sorted by their text.
    fn macro_list(&self) -> Vec<(String, String)> {
        let mut list: Vec<_> = self
            .macros
            .iter()
            .map(|(t, c)| (t.to_owned(), c.to_owned()))
            .collect();
        list.sort();
        list
    }
}

/// Put the settings in the window.
fn show_settings(ui: &SettingsWindow, settings: &Settings) {
    let page = |page: i32| -> ModelRc<ToggleItem> {
        let toggles: Vec<_> = TOGGLES
            .iter()
            .enumerate()
            .filter(|(_, t)| t.page == page)
            .map(|(i, t)| ToggleItem {
                label: t.label.into(),
                checked: (t.get)(settings),
                index: i as i32,
            })
            .collect();
        ModelRc::new(VecModel::from(toggles))
    };
    ui.set_typing_toggles(page(0));
    ui.set_macro_toggles(page(1));
    ui.set_convert_toggles(page(2));
    ui.set_system_toggles(page(3));
    ui.set_input_type(settings.engine.input_type as i32);
    ui.set_code_table(settings.engine.code_table as i32);
    ui.set_switch_key(hotkey_data(settings.switch_key));
    ui.set_convert_key(hotkey_data(settings.convert_key));
    ui.set_convert_from(settings.convert.from as i32);
    ui.set_convert_to(settings.convert.to as i32);
}

fn show_macros(ui: &SettingsWindow, state: &State) {
    let rows: Vec<ModelRc<StandardListViewItem>> = state
        .macro_list()
        .into_iter()
        .map(|(text, content)| {
            let row: Vec<StandardListViewItem> =
                vec![text.as_str().into(), content.as_str().into()];
            ModelRc::new(VecModel::from(row))
        })
        .collect();
    ui.set_macros(ModelRc::new(VecModel::from(rows)));
    ui.set_macro_status(format!("{} gõ tắt", state.macros.len()).into());
}

/// Rebuild every control with the saved values (after a change made outside the window):
/// controls the user has changed no longer follow their properties.
fn rebuild(ui: &SettingsWindow, settings: &Settings) {
    show_settings(ui, settings);
    ui.set_epoch(ModelRc::new(VecModel::from(vec![0])));
}

fn open(target: &str) {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(target).spawn();
}

/// Show the settings window until it is closed.
pub fn run(store: Store) -> Result<(), String> {
    run_at(store, Page::default())
}

/// Show the settings window on `page` until it is closed.
pub fn run_at(store: Store, page: Page) -> Result<(), String> {
    let ui = SettingsWindow::new().map_err(|e| e.to_string())?;
    let mut state = State {
        stamp: store.settings_stamp(),
        store,
        macros: Macros::new(CodeTable::Unicode),
        macros_stamp: None,
    };
    state.load_macros();
    let settings = state.store.load_settings();

    let strings = |list: &[&str]| -> ModelRc<SharedString> {
        ModelRc::new(VecModel::from(
            list.iter()
                .map(|&s| SharedString::from(s))
                .collect::<Vec<_>>(),
        ))
    };
    ui.set_modifier_labels(strings(&modifier_labels()));
    ui.set_input_types(strings(&INPUT_TYPES));
    ui.set_code_tables(strings(&CODE_TABLES));
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_folder(state.store.dir().display().to_string().into());
    ui.set_page(page as i32);
    ui.set_hotkey_hint(
        "Ô phím: một chữ, số, dấu hoặc Space; để trống để chỉ dùng các phím bổ trợ \
         (vd. Control + Shift, chuyển khi thả phím)."
            .into(),
    );
    show_settings(&ui, &settings);
    show_macros(&ui, &state);

    let state = Rc::new(RefCell::new(state));
    let weak = ui.as_weak();

    // a change to the settings, then the window shows the saved values
    let apply = {
        let state = state.clone();
        let weak = weak.clone();
        move |change: Box<dyn FnOnce(&mut Settings)>| {
            let settings = state.borrow_mut().update(change);
            if let Some(ui) = weak.upgrade() {
                show_settings(&ui, &settings);
            }
        }
    };

    ui.on_toggle({
        let apply = apply.clone();
        move |i, on| {
            if let Some(t) = TOGGLES.get(i as usize) {
                apply(Box::new(move |s| (t.set)(s, on)));
            }
        }
    });
    ui.on_select_input_type({
        let apply = apply.clone();
        move |i| {
            if let Some(&t) = InputType::ALL.get(i as usize) {
                apply(Box::new(move |s| s.engine.input_type = t));
            }
        }
    });
    ui.on_select_code_table({
        let apply = apply.clone();
        move |i| {
            if let Some(&t) = CodeTable::ALL.get(i as usize) {
                apply(Box::new(move |s| s.engine.code_table = t));
            }
        }
    });
    ui.on_select_convert_from({
        let apply = apply.clone();
        move |i| {
            if let Some(&t) = CodeTable::ALL.get(i as usize) {
                apply(Box::new(move |s| s.convert.from = t));
            }
        }
    });
    ui.on_select_convert_to({
        let apply = apply.clone();
        move |i| {
            if let Some(&t) = CodeTable::ALL.get(i as usize) {
                apply(Box::new(move |s| s.convert.to = t));
            }
        }
    });
    for convert in [false, true] {
        let apply = apply.clone();
        let weak = weak.clone();
        let handler = move |data: HotkeyData| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            match hotkey_from(&data) {
                Ok(key) => {
                    ui.set_hotkey_error(SharedString::new());
                    apply(Box::new(move |s| {
                        if convert {
                            s.convert_key = key;
                        } else {
                            s.switch_key = key;
                        }
                    }));
                }
                Err(error) => ui.set_hotkey_error(error.into()),
            }
        };
        if convert {
            ui.on_convert_key_edited(handler);
        } else {
            ui.on_switch_key_edited(handler);
        }
    }

    ui.on_macro_selected({
        let state = state.clone();
        let weak = weak.clone();
        move |row| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let list = state.borrow().macro_list();
            if let Some((text, content)) = list.get(row.max(0) as usize) {
                ui.set_macro_name(text.as_str().into());
                ui.set_macro_content(content.as_str().into());
            }
        }
    });
    ui.on_save_macro({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let name = ui.get_macro_name().trim().to_owned();
            let content = ui.get_macro_content().to_string();
            if name.is_empty() || content.is_empty() {
                ui.set_macro_status("Hãy nhập cả gõ tắt và nội dung.".into());
                return;
            }
            if name.contains(char::is_whitespace) {
                ui.set_macro_status("Gõ tắt không được có dấu cách.".into());
                return;
            }
            let mut state = state.borrow_mut();
            state.macros.remove(&name);
            state.macros.add(&name, &content);
            state.save_macros();
            show_macros(&ui, &state);
            ui.set_macro_name(SharedString::new());
            ui.set_macro_content(SharedString::new());
        }
    });
    ui.on_delete_macro({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let name = ui.get_macro_name().trim().to_owned();
            let mut state = state.borrow_mut();
            if state.macros.remove(&name) {
                state.save_macros();
                show_macros(&ui, &state);
                ui.set_macro_name(SharedString::new());
                ui.set_macro_content(SharedString::new());
            } else {
                ui.set_macro_status("Chọn một gõ tắt trong bảng để xoá.".into());
            }
        }
    });
    ui.on_open_folder({
        let state = state.clone();
        move || open(&state.borrow().store.dir().display().to_string())
    });
    ui.on_open_website(|| open("https://github.com/tuyenvm/OpenKey"));

    // changes made by the app (language, per-app code table, the menu) or by hand
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, Duration::from_secs(1), {
        let state = state.clone();
        let weak = weak.clone();
        move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let mut state = state.borrow_mut();
            let stamp = state.store.settings_stamp();
            if stamp != state.stamp {
                state.stamp = stamp;
                rebuild(&ui, &state.store.load_settings());
            }
            if state.store.macros_stamp() != state.macros_stamp {
                state.load_macros();
                show_macros(&ui, &state);
            }
        }
    });

    ui.run().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(control: bool, shift: bool, key: &str) -> HotkeyData {
        HotkeyData {
            control,
            option: false,
            command: false,
            shift,
            key: key.into(),
            beep: false,
        }
    }

    #[test]
    fn hotkeys() {
        let ctrl_shift = hotkey_from(&data(true, true, "")).unwrap();
        assert_eq!(ctrl_shift, Hotkey::new(true, false, false, true, None));
        let ctrl_space = hotkey_from(&data(true, false, "space")).unwrap();
        assert_eq!(ctrl_space.key(), Some(KEY_SPACE));
        assert_eq!(key_text(ctrl_space), "Space");
        let ctrl_z = hotkey_from(&data(true, false, "Z")).unwrap();
        assert_eq!(ctrl_z.key(), Some(nvrkey_engine::keys::KEY_Z));
        assert_eq!(key_text(ctrl_z), "Z");
        assert!(hotkey_from(&data(false, false, "z")).unwrap().is_none());
        assert!(hotkey_from(&data(true, false, "zz")).is_err());
        assert!(hotkey_from(&data(false, true, "")).is_err());
        // what the editor shows reads back to the same shortcut
        for key in [ctrl_shift, ctrl_space, ctrl_z, Hotkey::DEFAULT_SWITCH] {
            assert_eq!(hotkey_from(&hotkey_data(key)).unwrap(), key);
        }
    }

    #[test]
    fn pages() {
        assert_eq!(Page::from_name("macros"), Some(Page::Macros));
        assert_eq!(Page::from_name("nope"), None);
    }
}
