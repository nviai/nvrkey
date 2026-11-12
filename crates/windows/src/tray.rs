//! The hidden main window, the tray icon and its menu (OpenKey's `createStatusBarMenu`).

use std::cell::Cell;
use std::mem::size_of;
use std::ptr::{null, null_mut};

use nvrkey_app::{Hotkey, Settings};
use nvrkey_engine::convert::Options as ConvertOptions;
use nvrkey_engine::keys::{KEY_SPACE, KEY_Z};
use nvrkey_engine::{CodeTable, InputType};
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
    MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, PBT_APMRESUMEAUTOMATIC, SM_CXSMICON,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONUP,
    WM_NULL, WM_POWERBROADCAST, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_OVERLAPPED,
};

use crate::system::wide;
use crate::{app, hook, names};

/// The tray icon's messages to the main window.
const WM_TRAY: u32 = WM_APP + 1;
const TRAY_ID: u32 = 1;
const POLL_TIMER: usize = 1;

/// An on/off setting in the options menu; an empty title is a separator.
struct Toggle {
    title: &'static str,
    get: fn(&Settings) -> bool,
    set: fn(&mut Settings, bool),
}

const SEPARATOR: Toggle = Toggle {
    title: "",
    get: |_| false,
    set: |_, _| {},
};

const TOGGLES: &[Toggle] = &[
    Toggle {
        title: "Kiểm tra chính tả",
        get: |s| s.engine.check_spelling,
        set: |s, v| s.engine.check_spelling = v,
    },
    Toggle {
        title: "Khôi phục phím với từ sai",
        get: |s| s.engine.restore_if_wrong_spelling,
        set: |s, v| s.engine.restore_if_wrong_spelling = v,
    },
    Toggle {
        title: "Đặt dấu kiểu mới (oà, uý)",
        get: |s| s.engine.modern_orthography,
        set: |s, v| s.engine.modern_orthography = v,
    },
    Toggle {
        title: "Gõ nhanh Telex (cc → ch, nn → ng…)",
        get: |s| s.engine.quick_telex,
        set: |s, v| s.engine.quick_telex = v,
    },
    Toggle {
        title: "Gõ nhanh phụ âm đầu (f → ph, j → gi, w → qu)",
        get: |s| s.engine.quick_start_consonant,
        set: |s, v| s.engine.quick_start_consonant = v,
    },
    Toggle {
        title: "Gõ nhanh phụ âm cuối (g → ng, h → nh, k → ch)",
        get: |s| s.engine.quick_end_consonant,
        set: |s, v| s.engine.quick_end_consonant = v,
    },
    Toggle {
        title: "Cho phép phụ âm z, f, w, j",
        get: |s| s.engine.allow_consonant_zfwj,
        set: |s, v| s.engine.allow_consonant_zfwj = v,
    },
    Toggle {
        title: "Viết hoa chữ cái đầu câu",
        get: |s| s.engine.upper_case_first_char,
        set: |s, v| s.engine.upper_case_first_char = v,
    },
    Toggle {
        title: "Tạm tắt kiểm tra chính tả bằng phím Ctrl",
        get: |s| s.temp_off_spelling,
        set: |s, v| s.temp_off_spelling = v,
    },
    Toggle {
        title: "Tạm tắt NVRKey bằng phím Win",
        get: |s| s.temp_off_nvrkey,
        set: |s, v| s.temp_off_nvrkey = v,
    },
    SEPARATOR,
    Toggle {
        title: "Bật gõ tắt",
        get: |s| s.engine.use_macro,
        set: |s, v| s.engine.use_macro = v,
    },
    Toggle {
        title: "Gõ tắt cả khi gõ tiếng Anh",
        get: |s| s.macro_in_english_mode,
        set: |s, v| s.macro_in_english_mode = v,
    },
    Toggle {
        title: "Tự viết hoa gõ tắt",
        get: |s| s.engine.auto_caps_macro,
        set: |s, v| s.engine.auto_caps_macro = v,
    },
    SEPARATOR,
    Toggle {
        title: "Nhớ ngôn ngữ theo ứng dụng",
        get: |s| s.smart_switch,
        set: |s, v| s.smart_switch = v,
    },
    Toggle {
        title: "Nhớ bảng mã theo ứng dụng",
        get: |s| s.remember_code,
        set: |s, v| s.remember_code = v,
    },
    Toggle {
        title: "Tắt khi dùng bàn phím ngôn ngữ khác",
        get: |s| s.other_language,
        set: |s, v| s.other_language = v,
    },
    Toggle {
        title: "Tương thích bố cục bàn phím khác US",
        get: |s| s.layout_compat,
        set: |s, v| s.layout_compat = v,
    },
    SEPARATOR,
    Toggle {
        title: "Sửa lỗi gợi ý của trình duyệt",
        get: |s| s.fix_recommend_browser,
        set: |s, v| s.fix_recommend_browser = v,
    },
    Toggle {
        title: "Sửa lỗi trên Chrome, Edge, Brave (thử nghiệm)",
        get: |s| s.fix_chromium_browser,
        set: |s, v| s.fix_chromium_browser = v,
    },
    Toggle {
        title: "Gửi từng phím",
        get: |s| s.send_key_step_by_step,
        set: |s, v| s.send_key_step_by_step = v,
    },
];

const INPUT_TYPES: [(&str, InputType); 4] = [
    ("Telex", InputType::Telex),
    ("VNI", InputType::Vni),
    ("Simple Telex 1", InputType::SimpleTelex1),
    ("Simple Telex 2", InputType::SimpleTelex2),
];

const CODE_TABLES: [(&str, CodeTable); 5] = [
    ("Unicode dựng sẵn", CodeTable::Unicode),
    ("TCVN3 (ABC)", CodeTable::Tcvn3),
    ("VNI Windows", CodeTable::VniWindows),
    ("Unicode tổ hợp", CodeTable::UnicodeCompound),
    ("Vietnamese Locale CP 1258", CodeTable::Cp1258),
];

fn switch_keys() -> [Hotkey; 5] {
    [
        Hotkey::new(true, false, false, true, None),
        Hotkey::new(false, true, false, false, Some(KEY_Z)),
        Hotkey::new(true, false, false, false, Some(KEY_SPACE)),
        Hotkey::new(false, false, true, true, None),
        Hotkey::new(true, true, false, false, None),
    ]
}

/// A clipboard conversion: title, from, to, remove marks, all caps, all small.
type Conversion = (&'static str, CodeTable, CodeTable, bool, bool, bool);

const CONVERSIONS: [Conversion; 8] = [
    (
        "Unicode → TCVN3 (ABC)",
        CodeTable::Unicode,
        CodeTable::Tcvn3,
        false,
        false,
        false,
    ),
    (
        "Unicode → VNI Windows",
        CodeTable::Unicode,
        CodeTable::VniWindows,
        false,
        false,
        false,
    ),
    (
        "TCVN3 (ABC) → Unicode",
        CodeTable::Tcvn3,
        CodeTable::Unicode,
        false,
        false,
        false,
    ),
    (
        "VNI Windows → Unicode",
        CodeTable::VniWindows,
        CodeTable::Unicode,
        false,
        false,
        false,
    ),
    (
        "Unicode tổ hợp → Unicode",
        CodeTable::UnicodeCompound,
        CodeTable::Unicode,
        false,
        false,
        false,
    ),
    (
        "Bỏ dấu",
        CodeTable::Unicode,
        CodeTable::Unicode,
        true,
        false,
        false,
    ),
    (
        "VIẾT HOA",
        CodeTable::Unicode,
        CodeTable::Unicode,
        false,
        true,
        false,
    ),
    (
        "viết thường",
        CodeTable::Unicode,
        CodeTable::Unicode,
        false,
        false,
        true,
    ),
];

// Menu command ids: a base per group, plus the index in its table.
const ID_LANGUAGE: u32 = 1;
const ID_INPUT_TYPE: u32 = 100;
const ID_CODE_TABLE: u32 = 200;
const ID_TOGGLE: u32 = 300;
const ID_SWITCH_KEY: u32 = 400;
const ID_BEEP: u32 = 450;
const ID_CONVERSION: u32 = 500;
const ID_QUICK_CONVERT: u32 = 550;
const ID_SETTINGS: u32 = 600;
const ID_RUN_ON_STARTUP: u32 = 601;
const ID_OPEN_FOLDER: u32 = 602;
const ID_ABOUT: u32 = 603;
const ID_QUIT: u32 = 604;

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
        let table = CODE_TABLES
            .iter()
            .find(|(_, t)| *t == settings.engine.code_table)
            .map_or("", |(name, _)| name);
        format!("NVRKey: Tiếng Việt ({input}, {table})")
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

    /// Attach `sub` under `title`; the parent owns it from now on.
    fn submenu(&self, title: &str, sub: Menu) {
        let title = wide(title);
        // SAFETY: the title is NUL-terminated; destroying the parent destroys `sub`.
        unsafe { AppendMenuW(self.0, MF_POPUP, sub.0 as usize, title.as_ptr()) };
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

    let input_types = Menu::new();
    for (i, (title, t)) in INPUT_TYPES.iter().enumerate() {
        input_types.item(
            ID_INPUT_TYPE + i as u32,
            title,
            settings.engine.input_type == *t,
        );
    }
    menu.submenu("Kiểu gõ", input_types);

    let other_tables = Menu::new();
    for (i, (title, t)) in CODE_TABLES.iter().enumerate() {
        let target = if i < 3 { &menu } else { &other_tables };
        target.item(
            ID_CODE_TABLE + i as u32,
            title,
            settings.engine.code_table == *t,
        );
    }
    menu.submenu("Bảng mã khác", other_tables);
    menu.separator();

    let options = Menu::new();
    for (i, toggle) in TOGGLES.iter().enumerate() {
        if toggle.title.is_empty() {
            options.separator();
        } else {
            options.item(ID_TOGGLE + i as u32, toggle.title, (toggle.get)(settings));
        }
    }
    menu.submenu("Tuỳ chọn", options);

    let keys = Menu::new();
    for (i, key) in switch_keys().iter().enumerate() {
        keys.item(
            ID_SWITCH_KEY + i as u32,
            &names::hotkey_label(*key),
            settings.switch_key.with_beep(false) == *key,
        );
    }
    keys.separator();
    keys.item(ID_BEEP, "Kêu bíp khi chuyển", settings.switch_key.beep());
    menu.submenu("Phím chuyển Việt/Anh", keys);
    menu.separator();

    let conversions = Menu::new();
    for (i, conversion) in CONVERSIONS.iter().enumerate() {
        conversions.item(ID_CONVERSION + i as u32, conversion.0, false);
    }
    menu.submenu("Chuyển mã clipboard", conversions);
    menu.item(
        ID_QUICK_CONVERT,
        &quick_convert_title(&settings.convert),
        false,
    );
    menu.separator();

    menu.item(ID_SETTINGS, "Cài đặt…", false);
    menu.item(
        ID_RUN_ON_STARTUP,
        "Khởi động cùng Windows",
        settings.run_on_startup,
    );
    menu.item(ID_OPEN_FOLDER, "Mở thư mục cài đặt", false);
    menu.separator();
    menu.item(ID_ABOUT, "Giới thiệu", false);
    menu.item(ID_QUIT, "Thoát", false);
    menu
}

/// "Chuyển mã nhanh", with the conversion it does when it is one of the menu's.
fn quick_convert_title(c: &ConvertOptions) -> String {
    CONVERSIONS
        .iter()
        .find(|(_, from, to, remove, caps, small)| {
            (
                c.from,
                c.to,
                c.remove_mark,
                c.to_all_caps,
                c.to_all_non_caps,
            ) == (*from, *to, *remove, *caps, *small)
        })
        .map_or("Chuyển mã nhanh".to_owned(), |(title, ..)| {
            format!("Chuyển mã nhanh: {title}")
        })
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
    } else if let Some(i) = index(id, ID_CODE_TABLE, CODE_TABLES.len()) {
        let (_, table) = CODE_TABLES[i];
        app::update_settings(|s| s.engine.code_table = table);
    } else if let Some(i) = index(id, ID_TOGGLE, TOGGLES.len()) {
        let toggle = &TOGGLES[i];
        app::update_settings(|s| (toggle.set)(s, !(toggle.get)(s)));
    } else if let Some(i) = index(id, ID_SWITCH_KEY, switch_keys().len()) {
        let key = switch_keys()[i];
        app::update_settings(|s| s.switch_key = key.with_beep(s.switch_key.beep()));
    } else if let Some(i) = index(id, ID_CONVERSION, CONVERSIONS.len()) {
        let (_, from, to, remove_mark, all_caps, all_small) = CONVERSIONS[i];
        app::update_settings(|s| {
            s.convert = ConvertOptions {
                from,
                to,
                remove_mark,
                to_all_caps: all_caps,
                to_all_non_caps: all_small,
                ..ConvertOptions::default()
            }
        });
        app::quick_convert();
    } else {
        match id {
            ID_LANGUAGE => app::toggle_language(),
            ID_BEEP => app::update_settings(|s| {
                s.switch_key = s.switch_key.with_beep(!s.switch_key.beep())
            }),
            ID_QUICK_CONVERT => app::quick_convert(),
            ID_SETTINGS => app::open_settings(),
            ID_RUN_ON_STARTUP => app::update_settings(|s| s.run_on_startup = !s.run_on_startup),
            ID_OPEN_FOLDER => app::open_folder(),
            ID_ABOUT => app::about(),
            ID_QUIT => app::quit(),
            _ => {}
        }
    }
}
