//! NVRKey's settings window. The app starts it as a second process (`<app> --settings`); it
//! edits the settings file in the app's [`Store`], and the running app reloads the file when
//! it changes.
//!
//! Each change is read-modify-write on the settings file, so that it never undoes what the
//! app saved meanwhile (the language switched by hotkey).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use nvrkey_app::{Hotkey, Settings, Store};
use nvrkey_engine::keys::{char_for_key, KEY_SPACE};
use nvrkey_engine::InputType;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

slint::include_modules!();

/// An on/off setting.
struct Toggle {
    label: &'static str,
    get: fn(&Settings) -> bool,
    set: fn(&mut Settings, bool),
}

const TOGGLES: &[Toggle] = &[
    Toggle {
        label: "Kiểm tra chính tả",
        get: |s| s.engine.check_spelling,
        set: |s, v| s.engine.check_spelling = v,
    },
    Toggle {
        label: "Đặt dấu kiểu mới (oà, uý)",
        get: |s| s.engine.modern_orthography,
        set: |s, v| s.engine.modern_orthography = v,
    },
    Toggle {
        label: "Khởi động cùng máy",
        get: |s| s.run_on_startup,
        set: |s, v| s.run_on_startup = v,
    },
];

const INPUT_TYPES: [&str; 2] = ["Telex", "VNI"];

/// A shortcut as this platform writes it: "⌥ Z" on a Mac, "Alt + Z" elsewhere.
fn hotkey_label(hotkey: Hotkey) -> String {
    if hotkey.is_none() {
        return "Không có".to_owned();
    }
    if cfg!(target_os = "macos") {
        return hotkey.label();
    }
    let command = if cfg!(windows) { "Win" } else { "Super" };
    let mut parts: Vec<String> = [
        (hotkey.control(), "Ctrl"),
        (hotkey.option(), "Alt"),
        (hotkey.command(), command),
        (hotkey.shift(), "Shift"),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, name)| (*name).to_owned())
    .collect();
    match hotkey.key() {
        Some(KEY_SPACE) => parts.push("Space".to_owned()),
        Some(key) => parts
            .push(char_for_key(key).map_or(format!("#{key}"), |c| c.to_uppercase().to_string())),
        None => {}
    }
    parts.join(" + ")
}

/// The shortcuts to choose from: the presets, then the current one if the settings file holds
/// another. With it, the index of the current one.
fn switch_keys(current: Hotkey) -> (Vec<Hotkey>, usize) {
    let mut keys = Hotkey::presets().to_vec();
    let index = keys.iter().position(|&k| k == current).unwrap_or_else(|| {
        keys.push(current);
        keys.len() - 1
    });
    (keys, index)
}

/// The window's state between callbacks.
struct State {
    store: Store,
    /// When the window last wrote or read the settings file.
    stamp: Option<SystemTime>,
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
}

/// Put the settings in the window.
fn show_settings(ui: &SettingsWindow, settings: &Settings) {
    let toggles: Vec<_> = TOGGLES
        .iter()
        .map(|t| ToggleItem {
            label: t.label.into(),
            checked: (t.get)(settings),
        })
        .collect();
    ui.set_toggles(ModelRc::new(VecModel::from(toggles)));
    ui.set_input_type(settings.engine.input_type as i32);
    let (keys, index) = switch_keys(settings.switch_key);
    let labels: Vec<SharedString> = keys.iter().map(|&k| hotkey_label(k).into()).collect();
    ui.set_switch_keys(ModelRc::new(VecModel::from(labels)));
    ui.set_switch_key(index as i32);
}

/// Rebuild every control with the saved values (after a change made outside the window):
/// controls the user has changed no longer follow their properties.
fn rebuild(ui: &SettingsWindow, settings: &Settings) {
    show_settings(ui, settings);
    ui.set_epoch(ModelRc::new(VecModel::from(vec![0])));
}

/// Show the settings window until it is closed.
pub fn run(store: Store) -> Result<(), String> {
    let ui = SettingsWindow::new().map_err(|e| e.to_string())?;
    let state = State {
        stamp: store.settings_stamp(),
        store,
    };
    let settings = state.store.load_settings();

    let input_types: Vec<SharedString> = INPUT_TYPES.iter().map(|&s| s.into()).collect();
    ui.set_input_types(ModelRc::new(VecModel::from(input_types)));
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    show_settings(&ui, &settings);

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
    ui.on_select_switch_key({
        let apply = apply.clone();
        move |i| {
            // past the presets is the shortcut already in use
            if let Some(&key) = Hotkey::presets().get(i as usize) {
                apply(Box::new(move |s| s.switch_key = key));
            }
        }
    });

    // changes made by the app (the language, the menu) or by hand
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
        }
    });

    ui.run().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_key_choices() {
        let presets = Hotkey::presets();
        let (keys, index) = switch_keys(Hotkey::DEFAULT_SWITCH);
        assert_eq!((keys.len(), index), (presets.len(), 0));
        // a shortcut written in the settings file by hand is listed after the presets
        let custom = Hotkey::new(true, false, true, false, Some(KEY_SPACE));
        let (keys, index) = switch_keys(custom);
        assert_eq!((keys.len(), index), (presets.len() + 1, presets.len()));
        assert_eq!(keys[index], custom);
        assert_eq!(hotkey_label(Hotkey::NONE), "Không có");
    }

    #[test]
    fn labels() {
        let label = hotkey_label(Hotkey::DEFAULT_SWITCH);
        if cfg!(target_os = "macos") {
            assert_eq!(label, "⌥ Z");
        } else {
            assert_eq!(label, "Alt + Z");
        }
    }
}
