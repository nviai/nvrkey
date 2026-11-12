//! Where the app keeps its files, the same on every platform: `settings.txt`, `macros.txt`
//! (OpenKey's text format), `smart-switch.bin` and `nvrkey.log`, in one folder chosen by the
//! platform layer.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::{Driver, Settings};

/// The app's folder.
#[derive(Clone, Debug)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// Use `dir`, creating it if needed.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        let _ = fs::create_dir_all(&dir);
        Self { dir }
    }

    /// Use `dir`; if it doesn't exist yet but `old` does (the folder of an earlier version),
    /// move `old` there first, so that settings and macros are kept.
    pub fn moved_from(dir: impl Into<PathBuf>, old: impl AsRef<Path>) -> Self {
        let dir = dir.into();
        let old = old.as_ref();
        if !dir.exists() && old.is_dir() {
            let _ = fs::rename(old, &dir);
        }
        Self::new(dir)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
    pub fn settings_path(&self) -> PathBuf {
        self.dir.join("settings.txt")
    }
    pub fn macros_path(&self) -> PathBuf {
        self.dir.join("macros.txt")
    }
    pub fn smart_switch_path(&self) -> PathBuf {
        self.dir.join("smart-switch.bin")
    }
    pub fn log_path(&self) -> PathBuf {
        self.dir.join("nvrkey.log")
    }

    pub fn load_settings(&self) -> Settings {
        fs::read_to_string(self.settings_path())
            .map(|text| Settings::from_text(&text))
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) {
        let _ = fs::write(self.settings_path(), settings.to_text());
    }

    /// When the settings file was last written, to notice changes made by the settings window
    /// (another process).
    pub fn settings_stamp(&self) -> Option<SystemTime> {
        Self::stamp(&self.settings_path())
    }

    /// When the macro file was last written.
    pub fn macros_stamp(&self) -> Option<SystemTime> {
        Self::stamp(&self.macros_path())
    }

    fn stamp(path: &Path) -> Option<SystemTime> {
        fs::metadata(path).and_then(|m| m.modified()).ok()
    }

    /// The macro file's text, if there is one.
    pub fn macros_text(&self) -> Option<String> {
        fs::read_to_string(self.macros_path()).ok()
    }

    pub fn save_macros_text(&self, text: &str) {
        let _ = fs::write(self.macros_path(), text);
    }

    /// Replace the driver's macros with the macro file's, if there is one.
    pub fn load_macros(&self, driver: &mut Driver) {
        if let Some(text) = self.macros_text() {
            driver.macros_mut().load_text(&text, false);
        }
    }

    /// Write the macro file if there is none yet.
    pub fn ensure_macros_file(&self, driver: &Driver) {
        if !self.macros_path().exists() {
            self.save_macros_text(&driver.macros().to_text());
        }
    }

    pub fn load_smart_switch(&self, driver: &mut Driver) {
        if let Ok(bytes) = fs::read(self.smart_switch_path()) {
            driver.smart_switch_mut().load_bytes(&bytes);
        }
    }

    pub fn save_smart_switch(&self, driver: &Driver) {
        let _ = fs::write(self.smart_switch_path(), driver.smart_switch().to_bytes());
    }

    /// Append a timestamped line to `nvrkey.log` (state changes and counts only, never the
    /// keys typed), and print it.
    pub fn log(&self, message: &str) {
        use std::io::Write as _;
        let seconds = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if let Ok(mut file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.log_path())
        {
            let _ = writeln!(file, "{seconds} {message}");
        }
        eprintln!("NVRKey: {message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("nvrkey-store-{}", std::process::id()));
        let store = Store::new(&dir);
        let settings = Settings {
            vietnamese: false,
            ..Settings::default()
        };
        store.save_settings(&settings);
        assert_eq!(store.load_settings(), settings);
        assert!(store.settings_stamp().is_some());

        let mut driver = Driver::new(settings);
        // the first line is a header
        store.save_macros_text("header\nvn:Việt Nam\n");
        store.load_macros(&mut driver);
        assert_eq!(driver.macros().len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn moves_the_old_folder() {
        let base = std::env::temp_dir().join(format!("nvrkey-move-{}", std::process::id()));
        let old = Store::new(base.join("old"));
        old.save_macros_text("header\nvn:Việt Nam\n");
        let store = Store::moved_from(base.join("new"), base.join("old"));
        assert!(store.macros_text().is_some());
        assert!(!base.join("old").exists());
        // once moved, an old folder appearing again is left alone
        let _ = Store::new(base.join("old"));
        let _ = Store::moved_from(base.join("new"), base.join("old"));
        assert!(base.join("old").exists());
        let _ = fs::remove_dir_all(base);
    }
}
