//! Questions to Windows and small services: the front app, the keyboard layout, the clipboard,
//! the Run key, alerts, files.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::Duration;

use nvrkey_app::{Host, Store};
use windows_sys::Win32::Foundation::{
    CloseHandle, GlobalFree, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HWND,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, HKL};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, MessageBoxW, MB_ICONINFORMATION, MB_ICONWARNING,
    MB_OK, MB_SETFOREGROUND, MB_TOPMOST, SW_SHOWNORMAL,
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
pub fn foreground_layout() -> HKL {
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

pub fn beep() {
    // SAFETY: no pointers.
    unsafe { MessageBeep(MB_OK) };
}

/// A message box with NVRKey's title; `warning` picks the icon.
pub fn alert(message: &str, info: &str, warning: bool) {
    let text = wide(format!("{message}\n\n{info}"));
    let title = wide("NVRKey");
    let icon = if warning {
        MB_ICONWARNING
    } else {
        MB_ICONINFORMATION
    };
    // SAFETY: both strings are NUL-terminated and outlive the call. Without an owner window,
    // MB_SETFOREGROUND and MB_TOPMOST keep the box from opening behind the front app.
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | icon | MB_SETFOREGROUND | MB_TOPMOST,
        )
    };
}

/// Open a file or folder with its default program (Explorer for a folder).
pub fn open_path(path: &Path) {
    let verb = wide("open");
    let file = wide(path);
    // SAFETY: the strings are NUL-terminated and outlive the call.
    unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
}

/// The clipboard, open until dropped.
struct Clipboard;

impl Clipboard {
    /// Open the clipboard; another program may hold it for a moment, so try a few times.
    fn open(owner: HWND) -> Option<Self> {
        for _ in 0..10 {
            // SAFETY: `owner` is our window or null.
            if unsafe { OpenClipboard(owner) } != 0 {
                return Some(Self);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: we opened it.
        unsafe { CloseClipboard() };
    }
}

/// The clipboard's text, if it has some.
pub fn clipboard_text(owner: HWND) -> Option<String> {
    let _clipboard = Clipboard::open(owner)?;
    // SAFETY: the clipboard is open; CF_UNICODETEXT data is a NUL-terminated UTF-16 string,
    // read while its memory is locked.
    unsafe {
        let data = GetClipboardData(u32::from(CF_UNICODETEXT));
        if data.is_null() {
            return None;
        }
        let ptr = GlobalLock(data) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let mut len = 0;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
        GlobalUnlock(data);
        Some(text)
    }
}

/// Replace the clipboard's contents with `text` (other formats, like HTML, are dropped so that
/// a paste can't bring back the unconverted text).
pub fn set_clipboard_text(owner: HWND, text: &str) -> bool {
    let units: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let Some(_clipboard) = Clipboard::open(owner) else {
        return false;
    };
    // SAFETY: the clipboard is open; the allocation is large enough for `units` and, once
    // SetClipboardData succeeds, belongs to the system (we free it only on failure).
    unsafe {
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
        if memory.is_null() {
            return false;
        }
        let ptr = GlobalLock(memory) as *mut u16;
        if ptr.is_null() {
            GlobalFree(memory);
            return false;
        }
        std::ptr::copy_nonoverlapping(units.as_ptr(), ptr, units.len());
        GlobalUnlock(memory);
        if SetClipboardData(u32::from(CF_UNICODETEXT), memory).is_null() {
            GlobalFree(memory);
            return false;
        }
    }
    true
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
