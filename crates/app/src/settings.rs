//! The app's settings and how they are saved: one `Name = value` per line, names after OpenKey's
//! user defaults keys.

use nvrkey_engine::{CodeTable, Config, InputType};

use crate::Hotkey;

/// Everything the user can set (OpenKey's `v…` globals).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `vLanguage`: typing Vietnamese (otherwise English: keys pass through).
    pub vietnamese: bool,
    pub engine: Config,
    /// `vSwitchKeyStatus`.
    pub switch_key: Hotkey,
    /// `convertToolHotKey`.
    pub convert_key: Hotkey,
    /// `vUseMacroInEnglishMode`.
    pub macro_in_english_mode: bool,
    /// `vSendKeyStepByStep`: send each character as its own event.
    pub send_key_step_by_step: bool,
    /// `vFixRecommendBrowser`: type an invisible character first, so that browsers' address bar
    /// suggestions don't eat the backspaces.
    pub fix_recommend_browser: bool,
    /// `vFixChromiumBrowser`: in Chromium browsers, select the text to replace instead.
    pub fix_chromium_browser: bool,
    /// `vUseSmartSwitchKey`: remember the language per application.
    pub smart_switch: bool,
    /// `vRememberCode`: remember the code table per application.
    pub remember_code: bool,
    /// `vOtherLanguage`: let keys through when the keyboard layout isn't English.
    pub other_language: bool,
    /// `vTempOffSpelling`: pressing and releasing control toggles spell checking for the word.
    pub temp_off_spelling: bool,
    /// `vTempOffOpenKey`: pressing and releasing command stops transforming the word (turns
    /// NVRKey off for it).
    pub temp_off_nvrkey: bool,
    /// `vPerformLayoutCompat`: read keys by the character they type, for non-US layouts.
    pub layout_compat: bool,
    /// The quick conversion of the clipboard.
    pub convert: nvrkey_engine::convert::Options,
    /// `convertToolDontAlertWhenCompleted`, inverted.
    pub convert_alert: bool,
    /// `vRunOnStartup`: start the app when the user logs in (the platform layer applies it).
    pub run_on_startup: bool,
}

impl Default for Settings {
    /// OpenKey's defaults for a new user (`loadDefaultConfig`), except that the modern
    /// orthography and restoring misspelled words are on.
    fn default() -> Self {
        Self {
            vietnamese: true,
            engine: Config::default(),
            switch_key: Hotkey::DEFAULT_SWITCH,
            convert_key: Hotkey::NONE,
            macro_in_english_mode: false,
            send_key_step_by_step: false,
            fix_recommend_browser: true,
            fix_chromium_browser: false,
            smart_switch: true,
            remember_code: true,
            other_language: true,
            temp_off_spelling: false,
            temp_off_nvrkey: false,
            layout_compat: false,
            convert: nvrkey_engine::convert::Options {
                to: CodeTable::Unicode,
                ..Default::default()
            },
            convert_alert: true,
            run_on_startup: false,
        }
    }
}

impl Settings {
    /// `vLanguage | (vCodeTable << 1)`, as the smart switch stores it.
    pub(crate) fn app_status(&self) -> i32 {
        i32::from(self.vietnamese) | ((self.engine.code_table as i32) << 1)
    }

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

    /// Read settings saved by [`Settings::to_text`]; unknown or missing names keep their default.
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
        let c = &self.convert;
        let b = i64::from;
        vec![
            ("InputMethod", b(self.vietnamese)),
            ("InputType", e.input_type as i64),
            ("CodeTable", e.code_table as i64),
            ("FreeMark", b(e.free_mark)),
            ("Spelling", b(e.check_spelling)),
            ("ModernOrthography", b(e.modern_orthography)),
            ("QuickTelex", b(e.quick_telex)),
            ("RestoreIfInvalidWord", b(e.restore_if_wrong_spelling)),
            ("UseMacro", b(e.use_macro)),
            ("vAutoCapsMacro", b(e.auto_caps_macro)),
            ("UpperCaseFirstChar", b(e.upper_case_first_char)),
            ("vAllowConsonantZFWJ", b(e.allow_consonant_zfwj)),
            ("vQuickStartConsonant", b(e.quick_start_consonant)),
            ("vQuickEndConsonant", b(e.quick_end_consonant)),
            ("SwitchKeyStatus", i64::from(self.switch_key.0)),
            ("convertToolHotKey", i64::from(self.convert_key.0)),
            ("UseMacroInEnglishMode", b(self.macro_in_english_mode)),
            ("SendKeyStepByStep", b(self.send_key_step_by_step)),
            ("FixRecommendBrowser", b(self.fix_recommend_browser)),
            ("vFixChromiumBrowser", b(self.fix_chromium_browser)),
            ("UseSmartSwitchKey", b(self.smart_switch)),
            ("vRememberCode", b(self.remember_code)),
            ("vOtherLanguage", b(self.other_language)),
            ("vTempOffSpelling", b(self.temp_off_spelling)),
            ("vTempOffOpenKey", b(self.temp_off_nvrkey)),
            ("vPerformLayoutCompat", b(self.layout_compat)),
            ("convertToolFromCode", c.from as i64),
            ("convertToolToCode", c.to as i64),
            ("convertToolToAllCaps", b(c.to_all_caps)),
            ("convertToolToAllNonCaps", b(c.to_all_non_caps)),
            ("convertToolToCapsFirstLetter", b(c.to_caps_first_letter)),
            ("convertToolToCapsEachWord", b(c.to_caps_each_word)),
            ("convertToolRemoveMark", b(c.remove_mark)),
            ("convertToolAlert", b(self.convert_alert)),
            ("RunOnStartup", b(self.run_on_startup)),
        ]
    }

    fn set(&mut self, name: &str, value: i64) {
        let on = value != 0;
        let table = || u8::try_from(value).ok().and_then(CodeTable::from_index);
        let e = &mut self.engine;
        let c = &mut self.convert;
        match name {
            "InputMethod" => self.vietnamese = on,
            "InputType" => {
                if let Some(&t) = InputType::ALL.get(value as usize) {
                    e.input_type = t;
                }
            }
            "CodeTable" => {
                if let Some(t) = table() {
                    e.code_table = t;
                }
            }
            "FreeMark" => e.free_mark = on,
            "Spelling" => e.check_spelling = on,
            "ModernOrthography" => e.modern_orthography = on,
            "QuickTelex" => e.quick_telex = on,
            "RestoreIfInvalidWord" => e.restore_if_wrong_spelling = on,
            "UseMacro" => e.use_macro = on,
            "vAutoCapsMacro" => e.auto_caps_macro = on,
            "UpperCaseFirstChar" => e.upper_case_first_char = on,
            "vAllowConsonantZFWJ" => e.allow_consonant_zfwj = on,
            "vQuickStartConsonant" => e.quick_start_consonant = on,
            "vQuickEndConsonant" => e.quick_end_consonant = on,
            "SwitchKeyStatus" if value != 0 => self.switch_key = Hotkey(value as u32),
            "convertToolHotKey" if value != 0 => self.convert_key = Hotkey(value as u32),
            "UseMacroInEnglishMode" => self.macro_in_english_mode = on,
            "SendKeyStepByStep" => self.send_key_step_by_step = on,
            "FixRecommendBrowser" => self.fix_recommend_browser = on,
            "vFixChromiumBrowser" => self.fix_chromium_browser = on,
            "UseSmartSwitchKey" => self.smart_switch = on,
            "vRememberCode" => self.remember_code = on,
            "vOtherLanguage" => self.other_language = on,
            "vTempOffSpelling" => self.temp_off_spelling = on,
            "vTempOffOpenKey" => self.temp_off_nvrkey = on,
            "vPerformLayoutCompat" => self.layout_compat = on,
            "convertToolFromCode" => {
                if let Some(t) = table() {
                    c.from = t;
                }
            }
            "convertToolToCode" => {
                if let Some(t) = table() {
                    c.to = t;
                }
            }
            "convertToolToAllCaps" => c.to_all_caps = on,
            "convertToolToAllNonCaps" => c.to_all_non_caps = on,
            "convertToolToCapsFirstLetter" => c.to_caps_first_letter = on,
            "convertToolToCapsEachWord" => c.to_caps_each_word = on,
            "convertToolRemoveMark" => c.remove_mark = on,
            "convertToolAlert" => self.convert_alert = on,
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
        settings.engine.code_table = CodeTable::VniWindows;
        settings.engine.quick_telex = true;
        settings.switch_key = Hotkey::new(true, false, false, true, None);
        settings.convert.remove_mark = true;
        settings.run_on_startup = true;
        assert_eq!(Settings::from_text(&settings.to_text()), settings);
        assert_eq!(Settings::from_text(""), Settings::default());
        assert_eq!(
            Settings::from_text("CodeTable = 9\nnonsense"),
            Settings::default()
        );
    }
}
