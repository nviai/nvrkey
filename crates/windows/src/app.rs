//! The app around the driver: the state shared with the hook thread, settings and notices, the
//! settings poll, the menu's commands.
//!
//! The main thread owns the tray icon, menus, alerts and files; the hook thread only runs the
//! hooks. They share the driver behind a mutex, held briefly and never across a modal loop
//! (menus and message boxes keep dispatching hook calls).

use std::cell::RefCell;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::SystemTime;

use nvrkey_app::{Driver, Notice, Settings, Store};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, DispatchMessageW, GetMessageW, PostMessageW, SetProcessDPIAware,
    TranslateMessage, EVENT_SYSTEM_FOREGROUND, MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    WM_APP,
};

use crate::system::{self, wide, FrontApp, WinHost};
use crate::{hook, tray};

/// What the hook thread and the main thread share.
struct State {
    driver: Driver,
    front: FrontApp,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static STORE: OnceLock<Store> = OnceLock::new();
/// The main window (`HWND` as a number), which receives the hook thread's notices.
static WINDOW: AtomicUsize = AtomicUsize::new(0);

/// Main window message: a [`Notice`] from the hook thread, in `wparam`.
pub const WM_NOTICE: u32 = WM_APP + 2;

/// Main-thread state.
#[derive(Default)]
struct Ui {
    /// The settings and macro files as last read or written, to notice the settings window's
    /// changes.
    settings_stamp: Option<SystemTime>,
    macros_stamp: Option<SystemTime>,
    /// The run-on-startup state last written to the registry.
    run_on_startup: Option<bool>,
    /// Counters last logged.
    logged: [u32; 3],
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui::default());
}

/// Run `f` on the driver, with a [`Host`](nvrkey_app::Host) for it; `None` before startup.
pub fn with_driver<R>(f: impl FnOnce(&mut Driver, &mut WinHost) -> R) -> Option<R> {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let State { driver, front } = state.as_mut()?;
    Some(f(driver, &mut WinHost { front }))
}

/// Run `f` on the main-thread state (closures stay short: no modal loop inside).
fn with_ui<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|ui| ui.try_borrow_mut().ok().map(|mut ui| f(&mut ui)))
}

fn store() -> &'static Store {
    STORE.get_or_init(system::store)
}

/// Append a line to `nvrkey.log` (state changes and counts only, never the keys typed).
pub fn log(message: &str) {
    store().log(message);
}

pub fn window() -> HWND {
    WINDOW.load(Ordering::Relaxed) as HWND
}

pub fn settings() -> Option<Settings> {
    with_driver(|driver, _| driver.settings().clone())
}

/// Hand notices to the main thread (from the hook thread).
pub fn post_notices(notices: &[Notice]) {
    for &notice in notices {
        let code = match notice {
            Notice::SettingsChanged => 0,
            Notice::SmartSwitchChanged => 1,
            Notice::Beep => 2,
            Notice::QuickConvert => 3,
        };
        // SAFETY: a message without pointers; a null window (before startup) just fails.
        unsafe { PostMessageW(window(), WM_NOTICE, code, 0) };
    }
}

/// A notice posted by [`post_notices`].
pub fn notice_posted(code: usize) {
    let notice = match code {
        0 => Notice::SettingsChanged,
        1 => Notice::SmartSwitchChanged,
        2 => Notice::Beep,
        3 => Notice::QuickConvert,
        _ => return,
    };
    handle_notices(vec![notice]);
}

pub fn handle_notices(notices: Vec<Notice>) {
    for notice in notices {
        match notice {
            Notice::SettingsChanged => save_settings(),
            Notice::SmartSwitchChanged => save_smart_switch(),
            Notice::Beep => system::beep(),
            Notice::QuickConvert => quick_convert(),
        }
    }
}

fn save_settings() {
    let Some(settings) = settings() else {
        return;
    };
    store().save_settings(&settings);
    let stamp = store().settings_stamp();
    with_ui(|ui| ui.settings_stamp = stamp);
    settings_applied(&settings);
}

fn save_smart_switch() {
    if let Some(bytes) = with_driver(|driver, _| driver.smart_switch().to_bytes()) {
        if let Err(e) = std::fs::write(store().smart_switch_path(), bytes) {
            log(&format!("could not save the per-app memory: {e}"));
        }
    }
}

/// Show new settings in the tray, and apply what the platform layer owns.
fn settings_applied(settings: &Settings) {
    tray::refresh(settings);
    let on = settings.run_on_startup;
    if with_ui(|ui| ui.run_on_startup.replace(on) != Some(on)) == Some(true) {
        match system::set_run_on_startup(on) {
            Ok(()) => log(&format!("run on startup: {on}")),
            Err(error) => log(&format!(
                "could not set run on startup to {on}: error {error}"
            )),
        }
    }
}

pub fn toggle_language() {
    let notices = with_driver(|driver, host| driver.toggle_language(host));
    handle_notices(notices.unwrap_or_default());
}

/// Change the settings from the menu.
pub fn update_settings(change: impl FnOnce(&mut Settings)) {
    let notices = with_driver(|driver, host| {
        let mut settings = driver.settings().clone();
        change(&mut settings);
        driver.set_settings(settings, host)
    });
    let mut notices = notices.unwrap_or_default();
    notices.push(Notice::SettingsChanged);
    handle_notices(notices);
}

/// Convert the clipboard's text with the quick conversion options.
pub fn quick_convert() {
    let Some(text) = system::clipboard_text(window()) else {
        system::alert(
            "Không có dữ liệu trong clipboard!",
            "Hãy sao chép một đoạn văn bản để chuyển mã.",
            true,
        );
        return;
    };
    let Some(settings) = settings() else {
        return;
    };
    // outside the driver's lock: a long text would hold up the keyboard hook
    let converted = nvrkey_engine::convert::convert(&text, &settings.convert);
    let alert = settings.convert_alert;
    if !system::set_clipboard_text(window(), &converted) {
        log("could not write the converted text to the clipboard");
        system::alert(
            "Không ghi được vào clipboard!",
            "Một ứng dụng khác đang dùng clipboard, hãy thử lại.",
            true,
        );
    } else if alert {
        system::alert(
            "Chuyển mã thành công!",
            "Kết quả đã được lưu trong clipboard.",
            false,
        );
    }
}

/// The foreground window changed (`OnActiveAppChanged`): a new word, and the app's language.
fn app_activated() {
    let notices = with_driver(|driver, host| {
        driver.new_session();
        driver.active_app_changed(host)
    });
    handle_notices(notices.unwrap_or_default());
}

unsafe extern "system" fn foreground_changed(
    _hook: HWINEVENTHOOK,
    event: u32,
    _window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        app_activated();
    }
}

/// The settings window: this program again, with `--settings`.
pub fn open_settings() {
    let spawned = std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).arg("--settings").spawn());
    if let Err(e) = spawned {
        log(&format!("could not open the settings window: {e}"));
        system::alert("Không mở được cửa sổ cài đặt", &e.to_string(), true);
    }
}

pub fn open_folder() {
    system::open_path(store().dir());
}

pub fn about() {
    system::alert(
        &format!("NVRKey {}", env!("CARGO_PKG_VERSION")),
        "NVIAI Vietnamese Rust Key: bộ gõ tiếng Việt viết bằng Rust, dựa trên OpenKey của Mai Vũ Tuyên.\n\
         Phát hành theo giấy phép GPL-3.0.",
        false,
    );
}

pub fn quit() {
    log("quitting");
    // SAFETY: our window; WM_DESTROY removes the tray icon and ends the message loop.
    unsafe { DestroyWindow(window()) };
}

/// The once-a-second timer: reload what the settings window wrote, and log the counters.
pub fn poll() {
    let settings_stamp = store().settings_stamp();
    let macros_stamp = store().macros_stamp();
    let Some((settings_changed, macros_changed)) = with_ui(|ui| {
        let changed = (
            ui.settings_stamp != settings_stamp,
            ui.macros_stamp != macros_stamp,
        );
        ui.settings_stamp = settings_stamp;
        ui.macros_stamp = macros_stamp;
        changed
    }) else {
        return;
    };
    if settings_changed && settings_stamp.is_some() {
        reload_settings(store().load_settings());
    }
    if macros_changed {
        if let Some(text) = store().macros_text() {
            let count = with_driver(|driver, _| {
                driver.macros_mut().load_text(&text, false);
                driver.macros().len()
            });
            log(&format!("macros reloaded: {}", count.unwrap_or(0)));
        }
    }
    log_counters();
}

/// Settings written by the settings window.
fn reload_settings(new: Settings) {
    if settings().as_ref() == Some(&new) {
        return;
    }
    let applied = new.clone();
    let notices = with_driver(|driver, host| driver.set_settings(new, host));
    log("settings reloaded");
    // they are already saved; only the per-app memory may need saving
    for notice in notices.unwrap_or_default() {
        if notice == Notice::SmartSwitchChanged {
            save_smart_switch();
        }
    }
    settings_applied(&applied);
}

/// Log the hook's counters when they reach 1, 100, 1000 (to see in `nvrkey.log` that keys
/// arrive), and failed sends when they grow.
fn log_counters() {
    let counters: [(&AtomicU32, &str); 3] = [
        (&hook::KEYS, "key presses received"),
        (&hook::TRANSFORMED, "keys transformed"),
        (
            &hook::FAILED_SENDS,
            "replacements Windows refused (an elevated window?)",
        ),
    ];
    for (i, (counter, what)) in counters.iter().enumerate() {
        let now = counter.load(Ordering::Relaxed);
        let Some(before) = with_ui(|ui| std::mem::replace(&mut ui.logged[i], now)) else {
            return;
        };
        let crossed = [1, 100, 1000].iter().any(|&m| before < m && m <= now);
        if crossed || (i == 2 && now > before) {
            log(&format!("{now} {what}"));
        }
    }
}

/// The settings window, as its own process.
fn run_settings() {
    if let Err(e) = nvrkey_settings::run(system::store()) {
        system::alert("Không mở được cửa sổ cài đặt", &e, true);
    }
}

pub fn main() {
    if std::env::args().any(|a| a == "--settings") {
        run_settings();
        return;
    }

    // one instance per session
    let name = wide("Local\\NVRKey");
    // SAFETY: the name is NUL-terminated. The mutex is never closed: it lives as long as the
    // process.
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    // SAFETY: no arguments; read right after CreateMutexW.
    if mutex.is_null() || unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        log("already running");
        return;
    }
    // SAFETY: no arguments. Crisp tray icon and menus on high-DPI screens.
    unsafe { SetProcessDPIAware() };

    let store = store();
    let mut driver = Driver::new(store.load_settings());
    store.load_macros(&mut driver);
    store.load_smart_switch(&mut driver);
    let settings = driver.settings().clone();
    *STATE.lock().unwrap_or_else(PoisonError::into_inner) = Some(State {
        driver,
        front: FrontApp::new(),
    });
    with_ui(|ui| {
        ui.settings_stamp = store.settings_stamp();
        ui.macros_stamp = store.macros_stamp();
    });

    let Some(window) = tray::create_window() else {
        log(&format!(
            "could not create the main window: {}",
            std::io::Error::last_os_error()
        ));
        return;
    };
    WINDOW.store(window as usize, Ordering::Relaxed);
    settings_applied(&settings);
    // SAFETY: the callback matches WINEVENTPROC; out-of-context events arrive through this
    // thread's message loop.
    let foreground = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(foreground_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if foreground.is_null() {
        log("could not watch the foreground window: per-app switching is off");
    }
    hook::start();
    log(&format!(
        "started {} from {}",
        env!("CARGO_PKG_VERSION"),
        std::env::current_exe().map_or_else(|_| "?".into(), |p| p.display().to_string())
    ));

    // SAFETY: an all-zero MSG is valid; GetMessageW fills it.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: `msg` is a valid MSG for each call.
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        // SAFETY: `msg` came from GetMessageW.
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
