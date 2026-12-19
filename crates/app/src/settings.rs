//! The app's settings and how they are saved: one `Name = value` per line, names after OpenKey's
//! user defaults keys.

use nvrkey_engine::{Config, InputType};

use crate::Hotkey;

/// Everything the user can set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Typing Vietnamese (otherwise English: keys pass through).
    pub vietnamese: bool,
    pub engine: Config,
    /// The shortcut that switches between Vietnamese and English.
    pub switch_key: Hotkey,
    /// Start the app when the user logs in (the platform layer applies it).
    pub run_on_startup: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            vietnamese: true,
            engine: Config::default(),
            switch_key: Hotkey::DEFAULT_SWITCH,
            run_on_startup: false,
        }
    }
}

impl Settings {
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for (name, value) in self.values() {
            out.push_str(name);
            out.push_str(" = ");
            out.push_str(&value.to_string());
            out.push('\n');
        }
        out
    }

    /// Read settings saved by [`Settings::to_text`]; unknown or missing names keep their default
    /// (so do the names of options that no longer exist).
    pub fn from_text(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let Ok(value) = value.trim().parse::<i64>() else {
                continue;
            };
            settings.set(name.trim(), value);
        }
        settings
    }

    fn values(&self) -> Vec<(&'static str, i64)> {
        let e = &self.engine;
        let b = i64::from;
        vec![
            ("InputMethod", b(self.vietnamese)),
            ("InputType", e.input_type as i64),
            ("Spelling", b(e.check_spelling)),
            ("ModernOrthography", b(e.modern_orthography)),
            ("SwitchKeyStatus", i64::from(self.switch_key.0)),
            ("RunOnStartup", b(self.run_on_startup)),
        ]
    }

    fn set(&mut self, name: &str, value: i64) {
        let on = value != 0;
        let e = &mut self.engine;
        match name {
            "InputMethod" => self.vietnamese = on,
            "InputType" => {
                // an input type that no longer exists (Simple Telex) becomes Telex
                e.input_type = usize::try_from(value)
                    .ok()
                    .and_then(|i| InputType::ALL.get(i).copied())
                    .unwrap_or_default();
            }
            "Spelling" => e.check_spelling = on,
            "ModernOrthography" => e.modern_orthography = on,
            // bit 15 once asked for a beep on switching
            "SwitchKeyStatus" if value != 0 => self.switch_key = Hotkey(value as u32 & !0x8000),
            "RunOnStartup" => self.run_on_startup = on,
            _ => {}
        }
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_loads() {
        let mut settings = Settings::default();
        settings.vietnamese = false;
        settings.engine.input_type = InputType::Vni;
        settings.engine.check_spelling = false;
        settings.switch_key = Hotkey::new(true, false, false, true, None);
        settings.run_on_startup = true;
        assert_eq!(Settings::from_text(&settings.to_text()), settings);
        assert_eq!(Settings::from_text(""), Settings::default());
    }

    #[test]
    fn reads_a_file_from_before_the_options_were_removed() {
        let old = "InputType = 3\nCodeTable = 2\nUseMacro = 1\nRestoreIfInvalidWord = 1\n\
                   QuickTelex = 1\nUseSmartSwitchKey = 1\nFixRecommendBrowser = 0\n\
                   vFixChromiumBrowser = 1\nvOtherLanguage = 0\nSwitchKeyStatus = 2046853638\n\
                   nonsense";
        // 0x7A00_8206: option + Z with the beep bit
        assert_eq!(Settings::from_text(old), Settings::default());
    }
}
