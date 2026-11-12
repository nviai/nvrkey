//! The low-level keyboard and mouse hooks, on a thread of their own: every key, modifier change
//! and click goes to the driver, and the replacement is typed with `SendInput`
//! (`OpenKeyCallback`).
//!
//! Windows silently removes a low-level hook whose callback is too slow, so this thread does
//! nothing else: it never waits on the UI, and hands notices to the main window.

use std::cell::Cell;
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering};

use nvrkey_app::{modifiers, Action, Event, Output};
use nvrkey_engine::keys::{char_for_key, key_for_char, CAPS_MASK, CHAR_MASK, KEY_SPACE};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, MapVirtualKeyExW, MapVirtualKeyW, SendInput, INPUT, INPUT_0,
    INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    MAPVK_VK_TO_CHAR, MAPVK_VK_TO_VSC,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_EXTENDED,
    LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_XBUTTONDOWN,
};

use crate::keymap::{self, vk, Modifiers};
use crate::{app, system};

/// `dwExtraInfo` of the events we send, so that the hook lets them through.
const MAGIC: usize = 0x4F4B_5253; // "OKRS"

/// Thread message: install the hooks again (after sleep, Windows may have dropped them).
const WM_REINSTALL: u32 = WM_APP + 10;

static THREAD_ID: AtomicU32 = AtomicU32::new(0);

/// Counters for `nvrkey.log` (the main thread logs them; never the keys themselves).
pub static KEYS: AtomicU32 = AtomicU32::new(0);
pub static TRANSFORMED: AtomicU32 = AtomicU32::new(0);
pub static FAILED_SENDS: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// The modifiers held, as the hook saw them (hook thread only).
    static MODIFIERS: Cell<Modifiers> = Cell::new(Modifiers::default());
    static HOOKS: Cell<(HHOOK, HHOOK)> = const { Cell::new((null_mut(), null_mut())) };
}

/// Start the hook thread.
pub fn start() {
    let spawned = std::thread::Builder::new()
        .name("nvrkey-hooks".into())
        .spawn(run);
    if let Err(e) = spawned {
        app::log(&format!("could not start the hook thread: {e}"));
    }
}

/// Ask the hook thread to install its hooks again.
pub fn reinstall() {
    let thread = THREAD_ID.load(Ordering::Relaxed);
    if thread != 0 {
        // SAFETY: a thread message without pointers.
        unsafe { PostThreadMessageW(thread, WM_REINSTALL, 0, 0) };
    }
}

fn run() {
    // SAFETY: plain calls on the current thread.
    unsafe {
        THREAD_ID.store(GetCurrentThreadId(), Ordering::Relaxed);
        // keys wait for this thread: let it run before the UI and the apps
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let caps_lock = GetKeyState(i32::from(vk::CAPITAL)) & 1 != 0;
        MODIFIERS.set(Modifiers::new(caps_lock));
    }
    install();
    // SAFETY: an all-zero MSG is valid; GetMessageW fills it.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    // the hooks are called from this loop
    // SAFETY: `msg` is a valid MSG for each call.
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        if msg.hwnd.is_null() && msg.message == WM_REINSTALL {
            uninstall();
            install();
            continue;
        }
        // SAFETY: `msg` came from GetMessageW.
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    uninstall();
}

fn install() {
    // SAFETY: the procedures match HOOKPROC and live for the whole program; low-level hooks
    // run in this process, the module handle is ours.
    let (keyboard, mouse) = unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        (
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0),
            SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0),
        )
    };
    HOOKS.set((keyboard, mouse));
    if keyboard.is_null() {
        app::log(&format!(
            "the keyboard hook could not be installed (error {})",
            std::io::Error::last_os_error()
        ));
    } else {
        app::log(&format!(
            "hooks installed: watching the keyboard (mouse hook: {})",
            !mouse.is_null()
        ));
    }
}

fn uninstall() {
    let (keyboard, mouse) = HOOKS.replace((null_mut(), null_mut()));
    for hook in [keyboard, mouse] {
        if !hook.is_null() {
            // SAFETY: a hook this thread installed.
            unsafe { UnhookWindowsHookEx(hook) };
        }
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, `lparam` points to the event's KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        // our own events pass untouched; other programs' injected keys are handled like typed
        // ones (on-screen keyboards, remote desktops…)
        let ours = info.flags & LLKHF_INJECTED != 0 && info.dwExtraInfo == MAGIC;
        if !ours && on_key(wparam as u32, info) {
            return 1;
        }
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && matches!(
            wparam as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        )
    {
        // a click may move the cursor: the word ends
        app::with_driver(|driver, host| driver.handle(Event::MouseDown, host));
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

/// Handle a key event; whether to swallow it.
fn on_key(message: u32, info: &KBDLLHOOKSTRUCT) -> bool {
    let down = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    let virtual_key = info.vkCode as u16;
    let extended = info.flags & LLKHF_EXTENDED != 0;
    let Some(key) = keymap::mac_key(virtual_key, info.scanCode, extended) else {
        // another program's text (VK_PACKET), media keys…: the text may have changed
        if down {
            app::with_driver(|driver, _| driver.new_session());
        }
        return false;
    };

    let mut mods = MODIFIERS.get();
    if down {
        // the current key's own state isn't updated until the hook returns
        mods.forget_released(|k| k == key || async_key_down(k));
    }
    let held_before = mods.bits();
    let event = if keymap::is_modifier(key) {
        let changed = mods.press(key, down);
        MODIFIERS.set(mods);
        if !changed {
            return false;
        }
        Event::FlagsChanged {
            key,
            modifiers: mods.bits(),
        }
    } else {
        MODIFIERS.set(mods);
        let modifiers = mods.bits() | keymap::key_flags(key);
        if down {
            Event::KeyDown { key, modifiers }
        } else {
            Event::KeyUp { key, modifiers }
        }
    };

    let Some((output, layout_compat)) = app::with_driver(|driver, host| {
        let layout_compat = driver.settings().layout_compat;
        let event = match event {
            Event::KeyDown { key, modifiers } if layout_compat => Event::KeyDown {
                key: layout_compatible_key(virtual_key, key),
                modifiers,
            },
            event => event,
        };
        (driver.handle(event, host), layout_compat)
    }) else {
        return false;
    };
    if matches!(event, Event::KeyDown { .. }) {
        count(&output);
    }
    if !output.notices.is_empty() {
        app::post_notices(&output.notices);
    }

    let flags_changed = matches!(event, Event::FlagsChanged { .. });
    // never swallow a modifier: Windows would think it is still held
    let mut swallow = output.swallow && !flags_changed;
    let mut inputs = Vec::new();
    let held = if flags_changed {
        held_before
    } else {
        mods.bits()
    };
    if output.swallow && held & (modifiers::OPTION | modifiers::COMMAND) != 0 {
        // a swallowed Alt/Win shortcut: keep the modifier's release from opening a menu
        tap(&mut inputs, vk::MASK, false);
    }
    for action in &output.actions {
        push_action(&mut inputs, action, &mods, layout_compat);
    }
    if !output.actions.is_empty() && !swallow {
        // the key must reach the application after the actions, as on macOS: send it again
        // behind them
        let mut flags = if extended { KEYEVENTF_EXTENDEDKEY } else { 0 };
        if !down {
            flags |= KEYEVENTF_KEYUP;
        }
        inputs.push(key_input(virtual_key, info.scanCode as u16, flags));
        swallow = true;
    }
    send(&inputs);
    swallow
}

/// Whether a modifier key is physically down (a release the hook missed shows here).
fn async_key_down(key: u32) -> bool {
    let Some((virtual_key, _)) = keymap::vk_for_mac(key) else {
        return false;
    };
    // SAFETY: no pointers.
    unsafe { GetAsyncKeyState(i32::from(virtual_key)) as u16 & 0x8000 != 0 }
}

/// With "layout compatibility" on, the key that types the same character on a US keyboard
/// (`ConvertEventToKeyboadLayoutCompatKeyCode`).
fn layout_compatible_key(virtual_key: u16, key: u32) -> u32 {
    // SAFETY: a table lookup; unlike ToUnicodeEx it leaves the dead-key state alone.
    let value = unsafe {
        MapVirtualKeyExW(
            u32::from(virtual_key),
            MAPVK_VK_TO_CHAR,
            system::foreground_layout(),
        )
    };
    // 0: no character; the top bit: a dead key
    if value == 0 || value & 0x8000_0000 != 0 {
        return key;
    }
    let Some(ch) = char::from_u32(value & 0xFFFF) else {
        return key;
    };
    let mut lower = ch.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(ch), None) => key_for_char(ch).map_or(key, |k| k & CHAR_MASK),
        _ => key,
    }
}

/// Count key presses and transformations for the log.
fn count(output: &Output) {
    KEYS.fetch_add(1, Ordering::Relaxed);
    if output.swallow {
        TRANSFORMED.fetch_add(1, Ordering::Relaxed);
    }
}

fn key_input(virtual_key: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: virtual_key,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MAGIC,
            },
        },
    }
}

fn key_event(inputs: &mut Vec<INPUT>, virtual_key: u16, extended: bool, down: bool) {
    // SAFETY: a table lookup. Some programs read the scan code rather than the virtual key.
    let scan = unsafe { MapVirtualKeyW(u32::from(virtual_key), MAPVK_VK_TO_VSC) } as u16;
    let mut flags = if extended { KEYEVENTF_EXTENDEDKEY } else { 0 };
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    inputs.push(key_input(virtual_key, scan, flags));
}

/// Press and release a key.
fn tap(inputs: &mut Vec<INPUT>, virtual_key: u16, extended: bool) {
    key_event(inputs, virtual_key, extended, true);
    key_event(inputs, virtual_key, extended, false);
}

/// Press and release a key with shift, adding shift only if the user doesn't hold it. A shift
/// the user holds is left alone even for `shift: false`: releasing it here would leave Windows
/// out of step with the key.
fn tap_shifted(
    inputs: &mut Vec<INPUT>,
    virtual_key: u16,
    extended: bool,
    shift: bool,
    mods: &Modifiers,
) {
    let add_shift = shift && mods.bits() & modifiers::SHIFT == 0;
    if add_shift {
        key_event(inputs, vk::LSHIFT, false, true);
    }
    tap(inputs, virtual_key, extended);
    if add_shift {
        key_event(inputs, vk::LSHIFT, false, false);
    }
}

fn type_text(inputs: &mut Vec<INPUT>, units: &[u16]) {
    // one unit per event: Windows pairs surrogates itself, and legacy code tables put one
    // byte per unit, which the application reads in its own code page
    for &unit in units {
        inputs.push(key_input(0, unit, KEYEVENTF_UNICODE));
        inputs.push(key_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
}

fn push_action(inputs: &mut Vec<INPUT>, action: &Action, mods: &Modifiers, layout_compat: bool) {
    match action {
        Action::Backspace => tap(inputs, vk::BACK, false),
        Action::SelectLeft => tap_shifted(inputs, vk::LEFT, true, true, mods),
        Action::Text(units) => type_text(inputs, units),
        Action::Key { key, shift } => {
            // with layout compatibility, the key came from the character typed: the US
            // virtual key may type something else in this layout, the character doesn't
            let ch = char_for_key(key | if *shift { CAPS_MASK } else { 0 });
            match ch {
                Some(ch) if layout_compat && *key != KEY_SPACE => {
                    let mut buffer = [0u16; 2];
                    type_text(inputs, ch.encode_utf16(&mut buffer));
                }
                _ => {
                    if let Some((virtual_key, extended)) = keymap::vk_for_mac(*key) {
                        tap_shifted(inputs, virtual_key, extended, *shift, mods);
                    }
                }
            }
        }
    }
}

/// Send the events at once, so that no typed key comes between them.
fn send(inputs: &[INPUT]) {
    if inputs.is_empty() {
        return;
    }
    // SAFETY: `inputs` is a slice of initialized INPUTs of the size given.
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    if sent as usize != inputs.len() {
        // UIPI blocks input to elevated windows; the main thread logs the count
        FAILED_SENDS.fetch_add(1, Ordering::Relaxed);
    }
}
