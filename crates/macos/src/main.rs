//! NVRKey (NVIAI Vietnamese Rust Key) for macOS: a menu bar app that watches the keyboard through an event tap (it needs
//! the accessibility permission) and types Vietnamese with `nvrkey-app`.

mod menu;
mod system;
mod tap;

use std::cell::RefCell;
use std::process::{Child, Command};
use std::time::{Duration, SystemTime};

use dispatch2::{DispatchQueue, DispatchTime};
use nvrkey_app::{Driver, Notice, Settings};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

use nvrkey_app::Store;

struct State {
    driver: Driver,
    tap: Option<tap::Tap>,
    store: Store,
    /// The process holding secure keyboard entry, while it is on.
    secure_input: Option<String>,
    /// When the settings file was last written or read by us; another stamp means
    /// the settings window (or the user) changed them.
    settings_stamp: Option<SystemTime>,
    /// The settings window's process, while it runs.
    settings_window: Option<Child>,
    /// The login item state last asked of macOS.
    launch_at_login: Option<bool>,
}

impl State {
    fn save_settings(&mut self) {
        self.store.save_settings(self.driver.settings());
        self.settings_stamp = self.store.settings_stamp();
        self.apply_launch_at_login();
    }

    /// Make the login item follow the setting.
    fn apply_launch_at_login(&mut self) {
        let on = self.driver.settings().run_on_startup;
        if self.launch_at_login == Some(on) {
            return;
        }
        self.launch_at_login = Some(on);
        match system::set_launch_at_login(on) {
            Ok(()) => system::log(&format!("start at login: {on}")),
            Err(e) => system::log(&format!("start at login ({on}) failed: {e}")),
        }
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Run `f` on the app state, unless it is already in use (a modal alert from a menu action
/// lets keys through meanwhile).
fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|state| {
        let mut state = state.try_borrow_mut().ok()?;
        state.as_mut().map(f)
    })
}

/// Run `f` on the main thread after the current event.
fn later(f: impl FnOnce() + Send + 'static) {
    DispatchQueue::main().exec_async(f);
}

fn refresh_menu() {
    if let Some((settings, has_tap, secure_input)) = with_state(|s| {
        (
            s.driver.settings().clone(),
            s.tap.is_some(),
            s.secure_input.clone(),
        )
    }) {
        menu::refresh(&settings, has_tap, secure_input.as_deref());
    }
}

fn handle_notices(notices: Vec<Notice>) {
    for notice in notices {
        match notice {
            Notice::SettingsChanged => {
                with_state(State::save_settings);
                refresh_menu();
            }
        }
    }
}

fn toggle_language() {
    with_state(|s| s.driver.toggle_language());
    handle_notices(vec![Notice::SettingsChanged]);
}

fn update_settings(change: impl FnOnce(&mut Settings)) {
    with_state(|s| {
        let mut settings = s.driver.settings().clone();
        change(&mut settings);
        s.driver.set_settings(settings);
    });
    handle_notices(vec![Notice::SettingsChanged]);
}

/// Open the settings window, or bring it to the front if it is open.
fn open_settings() {
    with_state(|s| {
        if let Some(child) = &mut s.settings_window {
            if matches!(child.try_wait(), Ok(None)) {
                system::activate_process(child.id());
                return;
            }
        }
        s.settings_window = std::env::current_exe()
            .and_then(|exe| Command::new(exe).arg("--settings").spawn())
            .map_err(|e| system::log(&format!("the settings window did not start: {e}")))
            .ok();
    });
}

fn new_session() {
    with_state(|s| s.driver.new_session());
}

fn enable_tap() {
    with_state(|s| {
        if let Some(tap) = &s.tap {
            tap.enable();
        }
    });
}

/// Install the event tap once the user has given the permission; check again every second.
fn install_tap_when_allowed() {
    let installed = with_state(|s| {
        if s.tap.is_none() && system::accessibility_trusted(false) {
            s.tap = tap::Tap::install();
            if s.tap.is_none() {
                system::log("allowed, but the event tap could not be created");
            }
        }
        s.tap.is_some()
    });
    if installed == Some(true) {
        system::log(&format!(
            "event tap installed: watching the keyboard (listen access {}, post access {})",
            objc2_core_graphics::CGPreflightListenEventAccess(),
            objc2_core_graphics::CGPreflightPostEventAccess()
        ));
        refresh_menu();
    } else {
        let when = DispatchTime::try_from(Duration::from_secs(1)).expect("a second");
        let _ = DispatchQueue::main().after(when, install_tap_when_allowed);
    }
}

/// Every second: reload files changed by the settings window, and watch secure keyboard entry
/// (warn in the menu while it is on).
fn watch() {
    reload_changed_files();
    let holder = system::secure_input_holder();
    let changed = with_state(|s| {
        if s.secure_input == holder {
            return false;
        }
        s.secure_input = holder.clone();
        true
    });
    if changed == Some(true) {
        match &holder {
            Some(name) => system::log(&format!(
                "secure keyboard entry is on ({name}): macOS keeps keys away from NVRKey"
            )),
            None => system::log("secure keyboard entry is off"),
        }
        refresh_menu();
    }
    let when = DispatchTime::try_from(Duration::from_secs(1)).expect("a second");
    let _ = DispatchQueue::main().after(when, watch);
}

/// Reload the settings when another process (the settings window) changed them.
fn reload_changed_files() {
    let changed = with_state(|s| {
        let mut changed = false;
        let stamp = s.store.settings_stamp();
        if stamp != s.settings_stamp {
            s.settings_stamp = stamp;
            let settings = s.store.load_settings();
            if &settings != s.driver.settings() {
                s.driver.set_settings(settings);
                s.apply_launch_at_login();
                system::log("settings reloaded");
                changed = true;
            }
        }
        if let Some(child) = &mut s.settings_window {
            if !matches!(child.try_wait(), Ok(None)) {
                s.settings_window = None;
            }
        }
        changed
    });
    if changed == Some(true) {
        refresh_menu();
    }
}

/// Explain the secure input warning (from the menu).
fn explain_secure_input() {
    let Some(holder) = system::secure_input_holder() else {
        system::alert(
            "Nhập an toàn đã tắt",
            "NVRKey lại nhận được phím, có thể gõ tiếng Việt.",
        );
        return;
    };
    let lower = holder.to_lowercase();
    let fix = if lower.contains("loginwindow") {
        "macOS bị kẹt chế độ này sau khi khoá màn hình hoặc hỏi mật khẩu. \
         Hãy khoá màn hình (⌃ ⌘ Q) rồi mở lại; nếu vẫn chưa được, đăng xuất rồi \
         đăng nhập lại, hoặc khởi động lại máy."
            .to_owned()
    } else if lower.contains("terminal") || lower.contains("iterm") {
        format!(
            "Trong {holder}, tắt \"Secure Keyboard Entry\" (menu {holder}), hoặc kết thúc \
             lệnh đang hỏi mật khẩu (sudo, ssh…)."
        )
    } else {
        format!("Đóng ô nhập mật khẩu đang mở trong {holder}, hoặc thoát {holder}.")
    };
    system::alert(
        &format!("{holder} đang bật Nhập an toàn (Secure Input)"),
        &format!(
            "Khi chế độ này bật, macOS không cho bộ gõ nào nhận phím, nên không gõ được \
             tiếng Việt ở bất kỳ ứng dụng nào.\n\n{fix}"
        ),
    );
}

/// `--diagnose`: print what the app sees, then exit.
fn diagnose() {
    println!("accessibility: {}", system::accessibility_trusted(false));
    println!("event tap: {}", tap::Tap::install().is_some());
    println!("keyboard language: {:?}", system::keyboard_language());
    println!("front app: {}", system::front_app());
    println!("secure input: {:?}", system::secure_input_holder());
    println!("settings: {:?}", system::store().load_settings());
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--diagnose") {
        diagnose();
        return;
    }
    if args.iter().any(|a| a == "--settings") {
        if let Err(e) = nvrkey_settings::run(system::store()) {
            system::log(&format!("settings window: {e}"));
        }
        return;
    }
    let mtm = MainThreadMarker::new().expect("runs on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let store = system::store();
    let mut settings = store.load_settings();
    // turned on in System Settings → Login Items: follow it
    let launch_at_login = system::launch_at_login();
    if launch_at_login && !settings.run_on_startup {
        settings.run_on_startup = true;
        store.save_settings(&settings);
    }
    let driver = Driver::new(settings);
    STATE.with(|state| {
        *state.borrow_mut() = Some(State {
            driver,
            tap: None,
            settings_stamp: store.settings_stamp(),
            store,
            secure_input: None,
            settings_window: None,
            launch_at_login: Some(launch_at_login),
        })
    });

    menu::install(mtm);
    refresh_menu();
    system::log(&format!(
        "started {} from {}",
        env!("CARGO_PKG_VERSION"),
        std::env::current_exe().map_or_else(|_| "?".into(), |p| p.display().to_string())
    ));
    if !system::accessibility_trusted(true) {
        // macOS shows its own prompt; the menu links to the setting too
        system::log("waiting for the accessibility permission");
    }
    install_tap_when_allowed();
    with_state(State::apply_launch_at_login);
    watch();
    app.run();
}
