//! Questions to Windows and small services: the front app, the keyboard layout, the Run key,
//! alerts, the app's folder.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::ptr::null_mut;

use nvrkey_app::{Host, Store};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HWND};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, HKL};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, MessageBoxW, MB_ICONWARNING, MB_OK,
    MB_SETFOREGROUND, MB_TOPMOST,
};

use crate::names;

/// A NUL-terminated UTF-16 string for Win32.
pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

/// The app's folder: `%APPDATA%\NVRKey` (moved from the folder used before the rename).
pub fn store() -> Store {
    let base = std::env::var_os("APPDATA").map_or_else(|| PathBuf::from("."), PathBuf::from);
    Store::moved_from(base.join("NVRKey"), base.join("OpenKey-rs"))
}

/// The front application, looked up again only when the foreground window changes (the hook
/// asks on every replacement).
pub struct FrontApp {
    /// The foreground window it was looked up for (`HWND` as a number, to be `Send`).
    window: usize,
    id: String,
    /// Our executable's name: our own windows (the menu, the settings window) don't count.
    own_exe: String,
}

impl FrontApp {
    pub fn new() -> Self {
        let own_exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
            .unwrap_or_default();
        Self {
            window: 0,
            id: "UnknownApp".to_owned(),
            own_exe,
        }
    }

    /// The id of the front application (see [`names::app_id`]), ignoring NVRKey itself.
    pub fn id(&mut self) -> &str {
        // SAFETY: no arguments.
        let window = unsafe { GetForegroundWindow() };
        if window as usize != self.window {
            self.window = window as usize;
            if let Some(exe) = window_exe(window) {
                if exe.to_lowercase() != self.own_exe {
                    self.id = names::app_id(&exe);
                }
            }
        }
        &self.id
    }
}

/// [`Host`] for the driver, over the shared [`FrontApp`].
pub struct WinHost<'a> {
    pub front: &'a mut FrontApp,
}

impl Host for WinHost<'_> {
    fn front_app(&mut self) -> String {
        self.front.id().to_owned()
    }

    /// Windows has no Spotlight; the driver's browser workarounds apply everywhere.
    fn spotlight_visible(&mut self) -> bool {
        false
    }

    fn keyboard_is_english(&mut self) -> bool {
        const LANG_ENGLISH: usize = 0x09;
        // the low word is the language id; its low 10 bits the primary language
        foreground_layout() as usize & 0x3FF == LANG_ENGLISH
    }
}

/// The executable file name of the process owning a window.
fn window_exe(window: HWND) -> Option<String> {
    if window.is_null() {
        return None;
    }
    let mut pid = 0;
    // SAFETY: `pid` is writable; the process handle is closed before returning.
    unsafe {
        GetWindowThreadProcessId(window, &mut pid);
        if pid == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
        let path = PathBuf::from(OsString::from_wide(&buffer[..len as usize]));
        path.file_name().map(|n| n.to_string_lossy().into_owned())
    }
}

/// The keyboard layout of the foreground window's thread: layouts are per thread on Windows.
fn foreground_layout() -> HKL {
    // SAFETY: plain queries; a null window gives thread 0, the calling thread.
    unsafe {
        let window = GetForegroundWindow();
        let thread = if window.is_null() {
            0
        } else {
            GetWindowThreadProcessId(window, null_mut())
        };
        GetKeyboardLayout(thread)
    }
}

/// A warning box with NVRKey's title.
pub fn alert(message: &str, info: &str) {
    let text = wide(format!("{message}\n\n{info}"));
    let title = wide("NVRKey");
    // SAFETY: both strings are NUL-terminated and outlive the call. Without an owner window,
    // MB_SETFOREGROUND and MB_TOPMOST keep the box from opening behind the front app.
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST,
        )
    };
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "NVRKey";

/// Start with Windows (or not): the `NVRKey` value of the current user's Run key holds our
/// quoted path. Returns the Win32 error on failure.
pub fn set_run_on_startup(on: bool) -> Result<(), u32> {
    let key = wide(RUN_KEY);
    let name = wide(RUN_VALUE);
    let error = if on {
        let exe = std::env::current_exe().map_err(|e| e.raw_os_error().unwrap_or(0) as u32)?;
        let mut command = OsString::from("\"");
        command.push(exe.as_os_str());
        command.push("\"");
        let value = wide(&command);
        // SAFETY: the strings are NUL-terminated; the size counts `value`'s bytes, NUL included.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        }
    } else {
        // SAFETY: the strings are NUL-terminated.
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
            ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
            error => error,
        }
    };
    if error == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(error)
    }
}
