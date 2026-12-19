//! The hidden main window, the tray icon and its menu (OpenKey's `createStatusBarMenu`).

use std::cell::Cell;
use std::mem::size_of;
use std::ptr::{null, null_mut};

use nvrkey_app::Settings;
use nvrkey_engine::InputType;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawTextW, FillRect, GdiFlush, SelectObject, SetBkMode, SetTextColor,
    ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER, DT_SINGLELINE, DT_VCENTER, FF_SWISS,
    FW_BOLD, OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    GetCursorPos, GetSystemMetrics, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SetForegroundWindow, SetTimer, TrackPopupMenu, HICON, HMENU, ICONINFO,
    MF_CHECKED, MF_SEPARATOR, MF_STRING, PBT_APMRESUMEAUTOMATIC, SM_CXSMICON, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONUP, WM_NULL,
    WM_POWERBROADCAST, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_OVERLAPPED,
};

use crate::system::wide;
use crate::{app, hook, names};

/// The tray icon's messages to the main window.
const WM_TRAY: u32 = WM_APP + 1;
const TRAY_ID: u32 = 1;
const POLL_TIMER: usize = 1;

const INPUT_TYPES: [(&str, InputType); 2] = [("Telex", InputType::Telex), ("VNI", InputType::Vni)];

// Menu command ids; an input type's is `ID_INPUT_TYPE` plus its index in `INPUT_TYPES`.
const ID_LANGUAGE: u32 = 1;
const ID_SETTINGS: u32 = 2;
const ID_QUIT: u32 = 3;
const ID_INPUT_TYPE: u32 = 100;

thread_local! {
    /// The tray icons: Vietnamese, English (main thread only).
    static ICONS: Cell<[HICON; 2]> = const { Cell::new([null_mut(); 2]) };
    /// Explorer broadcasts it when it (re)starts: the icon must be added again.
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

/// Create the hidden main window, which owns the tray icon and receives the app's messages.
pub fn create_window() -> Option<HWND> {
    let class = wide("NVRKeyWindow");
    let title = wide("NVRKey");
    // SAFETY: the class and title strings outlive the calls; `window_proc` matches WNDPROC; an
    // all-zero WNDCLASSW is valid (no icon, cursor, menu…).
    let window = unsafe {
        let instance = GetModuleHandleW(null());
        let class_info = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        if RegisterClassW(&class_info) == 0 {
            return None;
        }
        // a real (never shown) top-level window rather than a message-only one: those don't
        // receive the TaskbarCreated broadcast
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        return None;
    }
    let taskbar_created = wide("TaskbarCreated");
    // SAFETY: the string is NUL-terminated; the timer has no callback (WM_TIMER).
    unsafe {
        TASKBAR_CREATED.set(RegisterWindowMessageW(taskbar_created.as_ptr()));
        SetTimer(window, POLL_TIMER, 1000, None);
    }
    ICONS.set([
        letter_icon("V", rgb(0xC6, 0x28, 0x28)),
        letter_icon("E", rgb(0x5F, 0x63, 0x68)),
    ]);
    Some(window)
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TRAY => {
            // the legacy tray protocol: the mouse message in `lparam`
            match lparam as u32 & 0xFFFF {
                WM_LBUTTONUP => app::toggle_language(),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(window),
                _ => {}
            }
            0
        }
        app::WM_NOTICE => {
            app::notice_posted(wparam);
            0
        }
        WM_TIMER if wparam == POLL_TIMER => {
            app::poll();
            0
        }
        WM_POWERBROADCAST => {
            if wparam == PBT_APMRESUMEAUTOMATIC as usize {
                // Windows may drop low-level hooks around sleep
                hook::reinstall();
            }
            1
        }
        WM_DESTROY => {
            remove_icon(window);
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            0
        }
        _ if message != 0 && message == TASKBAR_CREATED.get() => {
            if let Some(settings) = app::settings() {
                refresh(&settings);
            }
            0
        }
        // SAFETY: the default handling of the message we were given.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// A `COLORREF`.
const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

/// A small icon: a white letter on a rounded square of `background`, drawn for the system's
/// small icon size.
fn letter_icon(letter: &str, background: u32) -> HICON {
    // SAFETY: GDI objects are created, selected out and deleted here; `bits` points to the
    // DIB's size × size pixels, written after GDI is done with them (GdiFlush).
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON).max(16);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = size;
        info.bmiHeader.biHeight = -size; // top-down
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let color = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if color.is_null() || bits.is_null() {
            DeleteDC(dc);
            return null_mut();
        }
        let old_bitmap = SelectObject(dc, color);
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: size,
            bottom: size,
        };
        let brush = CreateSolidBrush(background);
        FillRect(dc, &rect, brush);
        DeleteObject(brush);
        let face = wide("Segoe UI");
        let font = CreateFontW(
            -(size * 7 / 8),
            0,
            0,
            0,
            FW_BOLD as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            (DEFAULT_PITCH | FF_SWISS) as u32,
            face.as_ptr(),
        );
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, rgb(0xFF, 0xFF, 0xFF));
        let text = wide(letter);
        DrawTextW(
            dc,
            text.as_ptr(),
            -1,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        GdiFlush();
        SelectObject(dc, old_font);
        DeleteObject(font);
        SelectObject(dc, old_bitmap);
        DeleteDC(dc);

        // GDI leaves alpha at zero: make the rounded square opaque, the corners transparent
        let n = size as usize;
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, n * n);
        let radius = size as f32 / 5.0;
        for y in 0..n {
            for x in 0..n {
                let pixel = &mut pixels[y * n + x];
                if inside_rounded_square(x as f32 + 0.5, y as f32 + 0.5, size as f32, radius) {
                    *pixel |= 0xFF00_0000;
                } else {
                    *pixel = 0;
                }
            }
        }

        // with an alpha channel the mask is unused, but it must exist; monochrome rows are
        // padded to 16 bits
        let mask_bits = vec![0u8; n.div_ceil(16) * 2 * n];
        let mask = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr().cast());
        let icon_info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&icon_info);
        DeleteObject(mask);
        DeleteObject(color);
        icon
    }
}

fn inside_rounded_square(x: f32, y: f32, size: f32, radius: f32) -> bool {
    let cx = x.clamp(radius, size - radius);
    let cy = y.clamp(radius, size - radius);
    (x - cx).powi(2) + (y - cy).powi(2) <= radius * radius
}

fn notify_data(window: HWND) -> NOTIFYICONDATAW {
    // SAFETY: an all-zero NOTIFYICONDATAW is valid.
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = window;
    data.uID = TRAY_ID;
    data
}

/// Show the language in the tray icon and its tooltip (adding the icon if it isn't there).
pub fn refresh(settings: &Settings) {
    let window = app::window();
    if window.is_null() {
        return;
    }
    let mut data = notify_data(window);
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = WM_TRAY;
    let [vietnamese, english] = ICONS.get();
    data.hIcon = if settings.vietnamese {
        vietnamese
    } else {
        english
    };
    let tip = if settings.vietnamese {
        let input = INPUT_TYPES
            .iter()
            .find(|(_, t)| *t == settings.engine.input_type)
            .map_or("", |(name, _)| name);
        format!("NVRKey: Tiếng Việt ({input})")
    } else {
        "NVRKey: Tiếng Anh".to_owned()
    };
    let units: Vec<u16> = tip.encode_utf16().take(data.szTip.len() - 1).collect();
    data.szTip[..units.len()].copy_from_slice(&units);
    // SAFETY: `data` is a valid NOTIFYICONDATAW for our window.
    unsafe {
        // at login Explorer may not be up yet: TaskbarCreated brings us back here
        if Shell_NotifyIconW(NIM_MODIFY, &data) == 0 {
            Shell_NotifyIconW(NIM_ADD, &data);
        }
    }
}

fn remove_icon(window: HWND) {
    let data = notify_data(window);
    // SAFETY: `data` names our icon.
    unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
}

/// A popup menu being built.
struct Menu(HMENU);

impl Menu {
    fn new() -> Self {
        // SAFETY: no arguments.
        Self(unsafe { CreatePopupMenu() })
    }

    fn item(&self, id: u32, title: &str, checked: bool) {
        let title = wide(title);
        let flags = MF_STRING | if checked { MF_CHECKED } else { 0 };
        // SAFETY: the title is NUL-terminated; the menu copies it.
        unsafe { AppendMenuW(self.0, flags, id as usize, title.as_ptr()) };
    }

    fn separator(&self) {
        // SAFETY: a separator has no title.
        unsafe { AppendMenuW(self.0, MF_SEPARATOR, 0, null()) };
    }
}

fn build_menu(settings: &Settings) -> Menu {
    let menu = Menu::new();
    let key = names::hotkey_label(settings.switch_key);
    let language = if key.is_empty() {
        "Bật Tiếng Việt".to_owned()
    } else {
        // the tab right-aligns the shortcut, like an accelerator
        format!("Bật Tiếng Việt\t{key}")
    };
    menu.item(ID_LANGUAGE, &language, settings.vietnamese);
    menu.separator();

    for (i, (title, t)) in INPUT_TYPES.iter().enumerate() {
        menu.item(
            ID_INPUT_TYPE + i as u32,
            title,
            settings.engine.input_type == *t,
        );
    }
    menu.separator();

    menu.item(ID_SETTINGS, "Cài đặt…", false);
    menu.item(ID_QUIT, "Thoát", false);
    menu
}

fn show_menu(window: HWND) {
    let Some(settings) = app::settings() else {
        return;
    };
    let menu = build_menu(&settings);
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: `point` is writable; the menu is ours and destroyed after use. The foreground
    // window and the WM_NULL are the documented way to make a tray menu close when the user
    // clicks elsewhere.
    let command = unsafe {
        GetCursorPos(&mut point);
        SetForegroundWindow(window);
        let command = TrackPopupMenu(
            menu.0,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            point.x,
            point.y,
            0,
            window,
            null(),
        );
        PostMessageW(window, WM_NULL, 0, 0);
        DestroyMenu(menu.0);
        command
    };
    if command > 0 {
        run_command(command as u32);
    }
}

/// The index of `id` in a group starting at `base` with `len` items.
fn index(id: u32, base: u32, len: usize) -> Option<usize> {
    id.checked_sub(base)
        .map(|i| i as usize)
        .filter(|&i| i < len)
}

fn run_command(id: u32) {
    if let Some(i) = index(id, ID_INPUT_TYPE, INPUT_TYPES.len()) {
        let (_, input_type) = INPUT_TYPES[i];
        app::update_settings(|s| s.engine.input_type = input_type);
    } else {
        match id {
            ID_LANGUAGE => app::toggle_language(),
            ID_SETTINGS => app::open_settings(),
            ID_QUIT => app::quit(),
            _ => {}
        }
    }
}
