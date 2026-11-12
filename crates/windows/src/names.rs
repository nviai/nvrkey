//! Names shown or used on Windows: application ids for the driver, shortcut labels. Pure, so
//! it is tested on any OS.

use nvrkey_app::Hotkey;
use nvrkey_engine::keys::{char_for_key, KEY_SPACE};

/// Executables known by the macOS bundle id the driver's app lists use, so that its browser
/// workarounds apply on Windows too.
const APP_IDS: &[(&str, &str)] = &[
    ("chrome.exe", "com.google.Chrome"),
    ("msedge.exe", "com.microsoft.Edge"),
    ("brave.exe", "com.brave.Browser"),
    ("sublime_text.exe", "com.sublimetext.3"),
];

/// The application id for an executable's file name: its macOS bundle id when the driver
/// knows the app, else the lowercased file name (`notepad.exe`), which the per-app memory
/// keys on.
pub fn app_id(exe_name: &str) -> String {
    let exe = exe_name.to_lowercase();
    APP_IDS
        .iter()
        .find(|(name, _)| *name == exe)
        .map_or(exe, |(_, id)| (*id).to_owned())
}

/// A shortcut with Windows key names: "Ctrl + Shift", "Alt + Z", "Ctrl + Space". Windows maps
/// to the driver's command modifier.
pub fn hotkey_label(key: Hotkey) -> String {
    if key.is_none() {
        return String::new();
    }
    let mut parts: Vec<String> = [
        (key.control(), "Ctrl"),
        (key.option(), "Alt"),
        (key.command(), "Win"),
        (key.shift(), "Shift"),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, name)| (*name).to_owned())
    .collect();
    match key.key() {
        Some(KEY_SPACE) => parts.push("Space".to_owned()),
        Some(k) => {
            parts.push(char_for_key(k).map_or(format!("#{k}"), |c| c.to_uppercase().to_string()))
        }
        None => {}
    }
    parts.join(" + ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use nvrkey_engine::keys::KEY_Z;

    #[test]
    fn app_ids() {
        assert_eq!(app_id("chrome.exe"), "com.google.Chrome");
        assert_eq!(app_id("MSEdge.EXE"), "com.microsoft.Edge");
        assert_eq!(app_id("Notepad.exe"), "notepad.exe");
    }

    #[test]
    fn labels() {
        assert_eq!(hotkey_label(Hotkey::DEFAULT_SWITCH), "Alt + Z");
        assert_eq!(
            hotkey_label(Hotkey::new(true, false, false, true, None)),
            "Ctrl + Shift"
        );
        assert_eq!(
            hotkey_label(Hotkey::new(true, false, false, false, Some(KEY_SPACE))),
            "Ctrl + Space"
        );
        assert_eq!(
            hotkey_label(Hotkey::new(false, false, true, true, Some(KEY_Z))),
            "Win + Shift + Z"
        );
        assert_eq!(hotkey_label(Hotkey::NONE), "");
    }
}
