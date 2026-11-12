//! Remembering the input language (and code table) per application: OpenKey's "Chuyển chế độ
//! thông minh" and "Nhớ bảng mã". Port of `SmartSwitchKey.cpp`.

use std::collections::BTreeMap;

/// Per-application status, as OpenKey stores it: `language | (code_table << 1)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SmartSwitch {
    apps: BTreeMap<String, i8>,
}

impl SmartSwitch {
    pub fn new() -> Self {
        Self::default()
    }

    /// The status remembered for `app`. An unknown app starts with `current` and `None` is
    /// returned (OpenKey's `getAppInputMethodStatus` returns -1).
    pub fn app_status(&mut self, app: &str, current: i32) -> Option<i32> {
        if let Some(&status) = self.apps.get(app) {
            return Some(i32::from(status));
        }
        self.apps.insert(app.to_owned(), current as i8);
        None
    }

    /// Remember `status` for `app` (`setAppInputMethodStatus`).
    pub fn set_app_status(&mut self, app: &str, status: i32) {
        self.apps.insert(app.to_owned(), status as i8);
    }

    /// OpenKey's binary format: little-endian u16 count, then for each app a u8 name length,
    /// the name and the status byte.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(self.apps.len() as u16).to_le_bytes());
        for (app, &status) in &self.apps {
            out.push(app.len() as u8);
            out.extend_from_slice(app.as_bytes());
            out.push(status as u8);
        }
        out
    }

    /// Replace the table with OpenKey's binary format. Stops at the first truncated entry.
    pub fn load_bytes(&mut self, bytes: &[u8]) {
        self.apps.clear();
        let Some((count, mut rest)) = bytes.split_first_chunk::<2>() else {
            return;
        };
        for _ in 0..u16::from_le_bytes(*count) {
            let Some((&len, tail)) = rest.split_first() else {
                return;
            };
            let len = usize::from(len);
            if tail.len() < len + 1 {
                return;
            }
            let app = String::from_utf8_lossy(&tail[..len]).into_owned();
            self.apps.insert(app, tail[len] as i8);
            rest = &tail[len + 1..];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_apps() {
        let mut switch = SmartSwitch::new();
        assert_eq!(switch.app_status("com.apple.Safari", 1), None);
        assert_eq!(switch.app_status("com.apple.Safari", 0), Some(1));
        switch.set_app_status("com.apple.Terminal", 0);

        let mut loaded = SmartSwitch::new();
        loaded.load_bytes(&switch.to_bytes());
        assert_eq!(loaded, switch);
    }
}
