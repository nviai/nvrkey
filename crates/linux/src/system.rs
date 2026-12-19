//! The app's folder, and the settings window: this program again, in another process, so that
//! the engine needs no display connection.

use std::process::{Command, Stdio};

use nvrkey_app::Store;

use crate::bus_address::config_dir;

/// The app's folder: `$XDG_CONFIG_HOME/nvrkey` (`~/.config/nvrkey`), moved from the folder
/// used before the rename.
pub fn store() -> Store {
    let dir = config_dir().unwrap_or_else(std::env::temp_dir);
    Store::moved_from(dir.join("nvrkey"), dir.join("openkey-rs"))
}

/// Start the settings window (`<this program> --settings`).
pub fn open_settings(store: &Store) {
    let started = std::env::current_exe()
        .map_err(|e| e.to_string())
        .and_then(|exe| {
            Command::new(exe)
                .arg("--settings")
                .stdin(Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())
        });
    match started {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => store.log(&format!("could not start the settings window: {e}")),
    }
}
