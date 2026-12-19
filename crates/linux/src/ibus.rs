//! The IBus engine process: connects to ibus-daemon's private bus, owns
//! `org.freedesktop.IBus.NVRKey`, and serves the D-Bus interfaces that `libibus` would
//! (`IBusFactory`, `IBusEngine`, `IBusService`), so no C library is needed.
//!
//! ibus-daemon starts us (`exec` in the component file), calls `Factory.CreateEngine` once per
//! input context, then calls the engine's methods (`ProcessKeyEvent`, `FocusIn`…) and listens to
//! its signals (`CommitText`, `ForwardKeyEvent`…). The interface is `src/ibusengine.c`'s
//! introspection XML.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use nvrkey_app::{Driver, Event, Host, Notice, Output, Store};
use zbus::object_server::ObjectServer;
use zbus::zvariant::{OwnedObjectPath, Value};
use zbus::{fdo, interface, Connection};

use crate::menu::{self, Command};
use crate::output::{self, Mode, Signal, CAP_SURROUNDING_TEXT};
use crate::{bus_address, ibus_types, keymap, system};

/// Our name on the IBus bus: the component's `<name>`, which ibus-daemon waits for.
const BUS_NAME: &str = "org.freedesktop.IBus.NVRKey";
const FACTORY_PATH: &str = "/org/freedesktop/IBus/Factory";
const ENGINE_INTERFACE: &str = "org.freedesktop.IBus.Engine";

/// The [`Host`] under IBus: the focused client's application; no Spotlight; the engine is the
/// keyboard layout, so it is always "English".
struct LinuxHost {
    app: String,
}

impl Host for LinuxHost {
    fn front_app(&mut self) -> String {
        self.app.clone()
    }
    fn spotlight_visible(&mut self) -> bool {
        false
    }
    fn keyboard_is_english(&mut self) -> bool {
        true
    }
}

/// What all engines (one per input context) and the settings watcher share.
struct App {
    driver: Driver,
    store: Store,
    /// The object path of the engine with the focus.
    focused: Option<String>,
    /// The focused application, for the driver's [`Host`].
    app: String,
    settings_stamp: Option<SystemTime>,
    /// `$NVRKEY_IBUS_MODE`.
    forced_mode: Option<Mode>,
    /// Clients whose mode was logged.
    logged_clients: HashSet<String>,
    keys: u32,
    transformed: u32,
}

type Shared = Arc<Mutex<App>>;

fn lock(shared: &Shared) -> MutexGuard<'_, App> {
    // a panic while handling one key shouldn't stop the next ones
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

impl App {
    fn host(&self) -> LinuxHost {
        LinuxHost {
            app: self.app.clone(),
        }
    }

    fn props(&self) -> Signal {
        Signal::RegisterProperties(menu::props(self.driver.settings()))
    }

    fn save_settings(&mut self) {
        self.store.save_settings(self.driver.settings());
        // our own write isn't a change from the settings window
        self.settings_stamp = self.store.settings_stamp();
    }

    /// The settings changed here (the menu, the hotkey): save them and show them in the menu.
    fn settings_changed(&mut self, signals: &mut Vec<Signal>) {
        self.save_settings();
        signals.push(self.props());
    }

    /// Handle the driver's notices; `signals` gets what the focused engine should emit.
    fn notices(&mut self, notices: Vec<Notice>, signals: &mut Vec<Signal>) {
        for notice in notices {
            match notice {
                Notice::SettingsChanged => self.settings_changed(signals),
            }
        }
    }

    /// A menu command.
    fn command(&mut self, command: Command, signals: &mut Vec<Signal>) {
        match command {
            Command::Language(on) if on != self.driver.settings().vietnamese => {
                self.driver.toggle_language();
                self.settings_changed(signals);
            }
            // the panel already flipped its switch: show the real state again
            Command::Language(_) => signals.push(self.props()),
            Command::InputType(input_type) => {
                let mut settings = self.driver.settings().clone();
                settings.engine.input_type = input_type;
                self.driver.set_settings(settings);
                self.settings_changed(signals);
            }
            Command::Settings => system::open_settings(&self.store),
        }
    }

    /// Reload the settings when the settings window (another process) changed them.
    fn reload(&mut self, signals: &mut Vec<Signal>) {
        let stamp = self.store.settings_stamp();
        if stamp != self.settings_stamp {
            self.settings_stamp = stamp;
            let settings = self.store.load_settings();
            if settings != *self.driver.settings() {
                self.driver.set_settings(settings);
                signals.push(self.props());
                self.store.log("settings reloaded");
            }
        }
    }

    /// Log the first key events and transformations (counts only, never the keys).
    fn count(&mut self, event: &Event, output: &Output) {
        if !matches!(event, Event::KeyDown { .. }) {
            return;
        }
        self.keys += 1;
        if [1, 100, 1000].contains(&self.keys) {
            self.store
                .log(&format!("{} key presses received", self.keys));
        }
        if output.swallow {
            self.transformed += 1;
            if [1, 100].contains(&self.transformed) {
                self.store.log(&format!(
                    "{} keys transformed (last: {} actions)",
                    self.transformed,
                    output.actions.len()
                ));
            }
        }
    }

    /// Log the mode used for each client, once.
    fn log_client(&mut self, client: &str, caps: u32, mode: Mode) {
        let key = format!("{client} {mode:?}");
        if self.logged_clients.insert(key) {
            self.store.log(&format!(
                "client {:?} (capabilities {caps:#x}): {mode:?}",
                if client.is_empty() { "?" } else { client }
            ));
        }
    }
}

/// Emit an engine's signals, in order.
async fn emit(conn: &Connection, path: &str, signals: &[Signal]) {
    for signal in signals {
        let none = None::<zbus::names::BusName<'_>>;
        let result = match signal {
            Signal::CommitText(text) => {
                conn.emit_signal(
                    none,
                    path,
                    ENGINE_INTERFACE,
                    "CommitText",
                    &ibus_types::text(text),
                )
                .await
            }
            Signal::ForwardKeyEvent {
                keyval,
                keycode,
                state,
            } => {
                conn.emit_signal(
                    none,
                    path,
                    ENGINE_INTERFACE,
                    "ForwardKeyEvent",
                    &(*keyval, *keycode, *state),
                )
                .await
            }
            Signal::DeleteSurroundingText { offset, chars } => {
                conn.emit_signal(
                    none,
                    path,
                    ENGINE_INTERFACE,
                    "DeleteSurroundingText",
                    &(*offset, *chars),
                )
                .await
            }
            Signal::RegisterProperties(props) => {
                conn.emit_signal(
                    none,
                    path,
                    ENGINE_INTERFACE,
                    "RegisterProperties",
                    &ibus_types::prop_list(props),
                )
                .await
            }
            Signal::RequireSurroundingText => {
                conn.emit_signal(none, path, ENGINE_INTERFACE, "RequireSurroundingText", &())
                    .await
            }
        };
        if let Err(e) = result {
            eprintln!("NVRKey: could not emit a signal: {e}");
        }
    }
}

/// `org.freedesktop.IBus.Factory` at `/org/freedesktop/IBus/Factory`.
struct Factory {
    shared: Shared,
    next: u32,
}

#[interface(name = "org.freedesktop.IBus.Factory", spawn = false)]
impl Factory {
    /// `CreateEngine(s name) -> o`.
    async fn create_engine(
        &mut self,
        name: &str,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> fdo::Result<OwnedObjectPath> {
        let path = format!("/org/freedesktop/IBus/Engine/{}", self.next);
        self.next += 1;
        let failed = |e: zbus::Error| fdo::Error::Failed(e.to_string());
        let engine = Engine {
            shared: self.shared.clone(),
            path: path.clone(),
            caps: 0,
            client: String::new(),
            surrounding_seen: false,
            purpose: 0,
            hints: 0,
        };
        server.at(path.as_str(), engine).await.map_err(failed)?;
        let service = Service {
            shared: self.shared.clone(),
            path: path.clone(),
        };
        server.at(path.as_str(), service).await.map_err(failed)?;
        lock(&self.shared)
            .store
            .log(&format!("engine {name:?} created at {path}"));
        OwnedObjectPath::try_from(path).map_err(|e| fdo::Error::Failed(e.to_string()))
    }
}

/// `org.freedesktop.IBus.Service`, which every libibus object has: the daemon destroys
/// engines with it.
struct Service {
    shared: Shared,
    path: String,
}

#[interface(name = "org.freedesktop.IBus.Service", spawn = false)]
impl Service {
    async fn destroy(&self, #[zbus(object_server)] server: &ObjectServer) {
        {
            let mut app = lock(&self.shared);
            if app.focused.as_deref() == Some(self.path.as_str()) {
                app.focused = None;
            }
        }
        let _ = server.remove::<Engine, _>(self.path.as_str()).await;
        let _ = server.remove::<Service, _>(self.path.as_str()).await;
    }
}

/// One engine: an input context's view of the shared driver.
struct Engine {
    shared: Shared,
    path: String,
    /// `IBusCapabilite` bits of the client.
    caps: u32,
    /// The client's name, from `FocusInId` (`gtk3-im:firefox`, `xim`…).
    client: String,
    /// The client has sent its surrounding text: it supports `DeleteSurroundingText`.
    surrounding_seen: bool,
    /// `IBusInputPurpose` and hints, from the `ContentType` property.
    purpose: u32,
    hints: u32,
}

impl Engine {
    fn key(&self, keyval: u32, ibus_state: u32) -> (bool, Vec<Signal>) {
        // our own forwarded keys, if a client sends them back; password fields
        if ibus_state & keymap::state::FORWARD != 0 || output::is_secret(self.purpose) {
            return (false, Vec::new());
        }
        let mut app = lock(&self.shared);
        let Some(event) = keymap::event(keyval, ibus_state) else {
            if ibus_state & keymap::state::RELEASE == 0 {
                // a key the engine doesn't know: the word ends
                app.driver.new_session();
            }
            return (false, Vec::new());
        };
        let mut host = app.host();
        let out = app.driver.handle(event, &mut host);
        app.count(&event, &out);
        let mut signals = Vec::new();
        if !out.actions.is_empty() {
            let mode = app
                .forced_mode
                .unwrap_or_else(|| Mode::choose(self.caps, self.surrounding_seen, &self.client));
            app.log_client(&self.client, self.caps, mode);
            output::signals(&out.actions, mode, &mut signals);
        }
        app.notices(out.notices, &mut signals);
        (out.swallow, signals)
    }

    fn focused(&self) -> Vec<Signal> {
        let mut app = lock(&self.shared);
        app.focused = Some(self.path.clone());
        app.driver.new_session();
        app.app = output::app_name(&self.client);
        // the second makes clients check (and send) their surrounding text, see `Mode::choose`
        vec![app.props(), Signal::RequireSurroundingText]
    }

    fn unfocused(&self) {
        let mut app = lock(&self.shared);
        app.driver.new_session();
        if app.focused.as_deref() == Some(self.path.as_str()) {
            app.focused = None;
        }
    }

    fn new_session(&self) {
        lock(&self.shared).driver.new_session();
    }
}

#[interface(name = "org.freedesktop.IBus.Engine", spawn = false)]
impl Engine {
    // Method calls are handled in order (`spawn = false`), so the signals of one key are sent
    // before the reply, and before anything about the next key.

    async fn process_key_event(
        &self,
        keyval: u32,
        _keycode: u32,
        state: u32,
        #[zbus(connection)] conn: &Connection,
    ) -> bool {
        let (handled, signals) = self.key(keyval, state);
        emit(conn, &self.path, &signals).await;
        handled
    }

    async fn focus_in(&self, #[zbus(connection)] conn: &Connection) {
        let signals = self.focused();
        emit(conn, &self.path, &signals).await;
    }

    /// Called instead of `FocusIn` because `FocusId` is true: tells the client's name.
    async fn focus_in_id(
        &mut self,
        _object_path: &str,
        client: &str,
        #[zbus(connection)] conn: &Connection,
    ) {
        self.client = client.to_owned();
        let signals = self.focused();
        emit(conn, &self.path, &signals).await;
    }

    async fn focus_out(&self) {
        self.unfocused();
    }

    async fn focus_out_id(&self, _object_path: &str) {
        self.unfocused();
    }

    /// Clients reset when the cursor moves by a click: the word ends.
    async fn reset(&self) {
        self.new_session();
    }

    async fn enable(&self, #[zbus(connection)] conn: &Connection) {
        let props = lock(&self.shared).props();
        emit(conn, &self.path, &[props, Signal::RequireSurroundingText]).await;
    }

    async fn disable(&self) {
        self.new_session();
    }

    async fn set_capabilities(&mut self, caps: u32) {
        if caps & CAP_SURROUNDING_TEXT == 0 {
            self.surrounding_seen = false;
        }
        self.caps = caps;
    }

    async fn set_surrounding_text(&mut self, _text: Value<'_>, _cursor_pos: u32, _anchor_pos: u32) {
        self.surrounding_seen = true;
    }

    /// Not a reason to end the word: the cursor moves with every character typed.
    async fn set_cursor_location(&self, _x: i32, _y: i32, _w: i32, _h: i32) {}

    async fn set_cursor_location_relative(&self, _x: i32, _y: i32, _w: i32, _h: i32) {}

    async fn property_activate(
        &self,
        name: &str,
        state: u32,
        #[zbus(connection)] conn: &Connection,
    ) {
        let Some(command) = menu::activate(name, state) else {
            return;
        };
        let mut signals = Vec::new();
        lock(&self.shared).command(command, &mut signals);
        emit(conn, &self.path, &signals).await;
    }

    async fn property_show(&self, _name: &str) {}

    async fn property_hide(&self, _name: &str) {}

    async fn candidate_clicked(&self, _index: u32, _button: u32, _state: u32) {}

    async fn page_up(&self) {}

    async fn page_down(&self) {}

    async fn cursor_up(&self) {}

    async fn cursor_down(&self) {}

    async fn process_hand_writing_event(&self, _coordinates: Vec<f64>) {}

    async fn cancel_hand_writing(&self, _n_strokes: u32) {}

    async fn panel_extension_received(&self, _event: Value<'_>) {}

    async fn panel_extension_register_keys(&self, _data: Value<'_>) {}

    /// `(b)`: we want `FocusInId`, which names the client (`src/ibusengine.c`,
    /// `bus/engineproxy.c` reads it with `g_variant_get (v, "(b)", …)`).
    #[zbus(property(emits_changed_signal = "const"))]
    fn focus_id(&self) -> (bool,) {
        (true,)
    }

    /// `(b)`: we use the surrounding text (to know whether the client supports it).
    #[zbus(property(emits_changed_signal = "const"))]
    fn active_surrounding_text(&self) -> (bool,) {
        (true,)
    }

    /// `(uu)`: the field's purpose and hints. Write-only in libibus; readable here too.
    #[zbus(property(emits_changed_signal = "false"))]
    fn content_type(&self) -> (u32, u32) {
        (self.purpose, self.hints)
    }

    #[zbus(property)]
    fn set_content_type(&mut self, value: (u32, u32)) {
        (self.purpose, self.hints) = value;
    }
}

/// Run the engine until ibus-daemon goes away.
pub fn run() -> Result<(), String> {
    let store = system::store();
    let driver = Driver::new(store.load_settings());
    let forced_mode = std::env::var("NVRKEY_IBUS_MODE")
        .ok()
        .and_then(|m| Mode::parse(&m));
    let app = App {
        driver,
        settings_stamp: store.settings_stamp(),
        store: store.clone(),
        focused: None,
        app: "UnknownApp".to_owned(),
        forced_mode,
        logged_clients: HashSet::new(),
        keys: 0,
        transformed: 0,
    };
    let shared = Arc::new(Mutex::new(app));

    let address = bus_address::find()?;
    let factory = Factory {
        shared: shared.clone(),
        next: 1,
    };
    // serve the factory before taking the name: the daemon calls it as soon as we have it
    let conn = zbus::blocking::connection::Builder::address(address.as_str())
        .and_then(|b| b.serve_at(FACTORY_PATH, factory))
        .and_then(|b| b.name(BUS_NAME))
        .and_then(|b| b.build())
        .map_err(|e| format!("could not connect to IBus: {e}"))?;
    store.log(&format!(
        "IBus engine {} started{}",
        env!("CARGO_PKG_VERSION"),
        forced_mode.map_or(String::new(), |m| format!(", mode {m:?}"))
    ));

    // exit with the daemon (it normally stops us itself)
    let watched = conn.clone();
    let watch_store = store.clone();
    std::thread::spawn(move || {
        for message in zbus::blocking::MessageIterator::from(&watched) {
            if let Err(zbus::Error::InputOutput(e)) = message {
                watch_store.log(&format!("connection to IBus lost: {e}"));
                break;
            }
        }
        watch_store.log("IBus is gone: exiting");
        std::process::exit(0);
    });

    // the settings window writes the settings file: reload it
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let (focused, signals) = {
            let mut app = lock(&shared);
            let mut signals = Vec::new();
            app.reload(&mut signals);
            (app.focused.clone(), signals)
        };
        if let (Some(path), false) = (focused, signals.is_empty()) {
            zbus::block_on(emit(conn.inner(), &path, &signals));
        }
    }
}
