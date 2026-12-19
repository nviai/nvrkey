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
    /// The settings file as last read or written, to notice the settings window's changes.
    settings_stamp: Option<SystemTime>,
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
        };
        // SAFETY: a message without pointers; a null window (before startup) just fails.
        unsafe { PostMessageW(window(), WM_NOTICE, code, 0) };
    }
}

/// A notice posted by [`post_notices`].
pub fn notice_posted(code: usize) {
    let notice = match code {
        0 => Notice::SettingsChanged,
        _ => return,
    };
    handle_notices(vec![notice]);
}

pub fn handle_notices(notices: Vec<Notice>) {
    for notice in notices {
        match notice {
            Notice::SettingsChanged => save_settings(),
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
    with_driver(|driver, _| driver.toggle_language());
    handle_notices(vec![Notice::SettingsChanged]);
}

/// Change the settings from the menu.
pub fn update_settings(change: impl FnOnce(&mut Settings)) {
    with_driver(|driver, _| {
        let mut settings = driver.settings().clone();
        change(&mut settings);
        driver.set_settings(settings);
    });
    handle_notices(vec![Notice::SettingsChanged]);
}

/// The foreground window changed (`OnActiveAppChanged`): a new word.
fn app_activated() {
    with_driver(|driver, _| driver.new_session());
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
        system::alert("Không mở được cửa sổ cài đặt", &e.to_string());
    }
}

pub fn quit() {
    log("quitting");
    // SAFETY: our window; WM_DESTROY removes the tray icon and ends the message loop.
    unsafe { DestroyWindow(window()) };
}

/// The once-a-second timer: reload what the settings window wrote, and log the counters.
pub fn poll() {
    let settings_stamp = store().settings_stamp();
    let Some(settings_changed) = with_ui(|ui| {
        let changed = ui.settings_stamp != settings_stamp;
        ui.settings_stamp = settings_stamp;
        changed
    }) else {
        return;
    };
    if settings_changed && settings_stamp.is_some() {
        reload_settings(store().load_settings());
    }
    log_counters();
}

/// Settings written by the settings window.
fn reload_settings(new: Settings) {
    if settings().as_ref() == Some(&new) {
        return;
    }
    let applied = new.clone();
    with_driver(|driver, _| driver.set_settings(new));
    log("settings reloaded");
    // they are already saved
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
        system::alert("Không mở được cửa sổ cài đặt", &e);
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
    let driver = Driver::new(store.load_settings());
    let settings = driver.settings().clone();
    *STATE.lock().unwrap_or_else(PoisonError::into_inner) = Some(State {
        driver,
        front: FrontApp::new(),
    });
    with_ui(|ui| ui.settings_stamp = store.settings_stamp());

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
        log("could not watch the foreground window: a word may continue in another window");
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
