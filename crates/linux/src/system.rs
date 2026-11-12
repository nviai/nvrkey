//! Small services from the desktop, through common command line tools so that nothing needs a
//! display connection: the clipboard (`wl-paste`/`wl-copy`, `xclip` or `xsel`), notifications
//! (`notify-send`), opening files (`xdg-open`), the settings window (this program again).

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use nvrkey_app::Store;

use crate::bus_address::config_dir;

/// The app's folder: `$XDG_CONFIG_HOME/nvrkey` (`~/.config/nvrkey`), moved from the folder
/// used before the rename.
pub fn store() -> Store {
    let dir = config_dir().unwrap_or_else(std::env::temp_dir);
    Store::moved_from(dir.join("nvrkey"), dir.join("openkey-rs"))
}

/// Run a program in the background, without waiting for it.
fn spawn(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .spawn()
        .map(|mut child| {
            // reap it when it ends, so it doesn't stay a zombie
            std::thread::spawn(move || child.wait());
        })
        .is_ok()
}

/// Show a desktop notification, or log it if `notify-send` is missing.
pub fn notify(store: &Store, title: &str, body: &str) {
    if !spawn("notify-send", &["--app-name=NVRKey", title, body]) {
        store.log(&format!("{title}: {body}"));
    }
}

/// Open a file or folder with the desktop's default application.
pub fn open_path(store: &Store, path: &Path) {
    let path = path.to_string_lossy();
    if !spawn("xdg-open", &[&path]) {
        store.log("could not run xdg-open");
    }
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

/// Clipboard tools: read command, write command. Wayland's first when on Wayland.
fn clipboard_tools() -> Vec<(&'static [&'static str], &'static [&'static str])> {
    let wayland: (&[&str], &[&str]) = (&["wl-paste", "--no-newline"], &["wl-copy"]);
    let xclip: (&[&str], &[&str]) = (
        &["xclip", "-selection", "clipboard", "-o"],
        &["xclip", "-selection", "clipboard", "-i"],
    );
    let xsel: (&[&str], &[&str]) = (
        &["xsel", "--clipboard", "--output"],
        &["xsel", "--clipboard", "--input"],
    );
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        vec![wayland, xclip, xsel]
    } else {
        vec![xclip, xsel, wayland]
    }
}

/// The clipboard's text, and the command that writes it back; `Err` if no tool works.
fn read_clipboard() -> Result<(String, &'static [&'static str]), ()> {
    for (read, write) in clipboard_tools() {
        let Ok(output) = Command::new(read[0])
            .args(&read[1..])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        else {
            continue; // not installed
        };
        // an empty clipboard makes the tools fail: still the right tool
        let text = if output.status.success() {
            String::from_utf8_lossy(&output.stdout).into_owned()
        } else {
            String::new()
        };
        return Ok((text, write));
    }
    Err(())
}

fn write_clipboard(write: &[&str], text: &str) -> bool {
    let Ok(mut child) = Command::new(write[0])
        .args(&write[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let written = child
        .stdin
        .take()
        .is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok());
    // the tools fork to serve the selection; the first process exits once it has the text
    child.wait().is_ok_and(|status| status.success()) && written
}

/// Convert the clipboard's text in place (the quick convert hotkey and menu), then say so.
pub fn convert_clipboard(store: &Store, convert: impl Fn(&str) -> String, alert: bool) {
    let Ok((text, write)) = read_clipboard() else {
        store.log("quick convert: no clipboard tool (install wl-clipboard, xclip or xsel)");
        notify(
            store,
            "Không đọc được clipboard",
            "Hãy cài wl-clipboard (Wayland) hoặc xclip/xsel (X11).",
        );
        return;
    };
    if text.is_empty() {
        notify(
            store,
            "Không có dữ liệu trong clipboard!",
            "Hãy sao chép một đoạn văn bản để chuyển mã.",
        );
        return;
    }
    if !write_clipboard(write, &convert(&text)) {
        store.log("quick convert: could not write the clipboard");
        return;
    }
    if alert {
        notify(
            store,
            "Chuyển mã thành công!",
            "Kết quả đã được lưu trong clipboard.",
        );
    }
}
