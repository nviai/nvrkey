//! The event tap: every key, modifier change and click goes through [`callback`], which asks
//! the driver what to do and posts the replacement keys (`OpenKeyCallback`).

use std::ffi::c_void;
use std::ptr::{null_mut, NonNull};

use nvrkey_app::{Action, Event};
use nvrkey_engine::keys::{key_for_char, CHAR_MASK, KEY_DELETE, KEY_LEFT};
use objc2_core_foundation::{kCFRunLoopCommonModes, CFMachPort, CFRetained, CFRunLoop};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
    CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy, CGEventType,
};

use crate::system::MacHost;

/// An installed event tap.
pub struct Tap {
    port: CFRetained<CFMachPort>,
}

impl Tap {
    /// Install the tap on the main run loop; `None` without the accessibility permission.
    pub fn install() -> Option<Self> {
        let mask = [
            CGEventType::KeyDown,
            CGEventType::KeyUp,
            CGEventType::FlagsChanged,
            CGEventType::LeftMouseDown,
            CGEventType::RightMouseDown,
            CGEventType::LeftMouseDragged,
            CGEventType::RightMouseDragged,
        ]
        .iter()
        .fold(0u64, |mask, t| mask | (1 << t.0));
        // SAFETY: `callback` matches `CGEventTapCallBack` and uses no user info.
        let port = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                mask,
                Some(callback),
                null_mut(),
            )
        }?;
        let source = CFMachPort::new_run_loop_source(None, Some(&port), 0)?;
        // SAFETY: a CoreFoundation constant.
        let modes = unsafe { kCFRunLoopCommonModes };
        CFRunLoop::main()?.add_source(Some(&source), modes);
        CGEvent::tap_enable(&port, true);
        Some(Self { port })
    }

    /// Turn the tap back on: macOS turns it off when a callback is too slow, and after sleep.
    pub fn enable(&self) {
        CGEvent::tap_enable(&self.port, true);
    }
}

thread_local! {
    /// The source of the events we post, so that the tap lets them through.
    static SOURCE: CFRetained<CGEventSource> =
        CGEventSource::new(CGEventSourceStateID::Private).expect("event source");
}

fn source_state_id() -> i64 {
    SOURCE.with(|s| i64::from(CGEventSource::source_state_id(Some(s)).0))
}

unsafe extern "C-unwind" fn callback(
    proxy: CGEventTapProxy,
    event_type: CGEventType,
    event: NonNull<CGEvent>,
    _user_info: *mut c_void,
) -> *mut CGEvent {
    let pass = event.as_ptr();
    // SAFETY: the event is valid for the duration of the callback.
    let event = unsafe { event.as_ref() };
    if event_type == CGEventType::TapDisabledByTimeout
        || event_type == CGEventType::TapDisabledByUserInput
    {
        crate::system::log(&format!(
            "event tap disabled by macOS ({}), enabling it again",
            event_type.0
        ));
        crate::with_state(|state| {
            if let Some(tap) = &state.tap {
                tap.enable();
            }
        });
        return pass;
    }
    // our own keys
    let state_id = CGEvent::integer_value_field(Some(event), CGEventField::EventSourceStateID);
    if state_id == source_state_id() {
        return pass;
    }

    let flags = CGEvent::flags(Some(event)).0;
    let modifiers = ((flags >> 16) & 0xFF) as u32;
    let key = CGEvent::integer_value_field(Some(event), CGEventField::KeyboardEventKeycode) as u32;
    let input = match event_type {
        CGEventType::KeyDown => Event::KeyDown {
            key: layout_compatible_key(event, key),
            modifiers,
        },
        CGEventType::KeyUp => Event::KeyUp { key, modifiers },
        CGEventType::FlagsChanged => Event::FlagsChanged { key, modifiers },
        CGEventType::LeftMouseDown
        | CGEventType::RightMouseDown
        | CGEventType::LeftMouseDragged
        | CGEventType::RightMouseDragged => Event::MouseDown,
        _ => return pass,
    };

    let Some(output) =
        crate::with_state(|state| state.driver.handle(input, &mut MacHost::default()))
    else {
        return pass;
    };
    count(&input, &output);
    for action in &output.actions {
        perform(proxy, action);
    }
    if !output.notices.is_empty() {
        crate::later(move || crate::handle_notices(output.notices));
    }
    if output.swallow {
        null_mut()
    } else {
        pass
    }
}

/// With "layout compatibility" on, the key that types the same character on a US keyboard
/// (`ConvertEventToKeyboadLayoutCompatKeyCode`).
fn layout_compatible_key(event: &CGEvent, key: u32) -> u32 {
    let on = crate::with_state(|s| s.driver.settings().layout_compat).unwrap_or(false);
    if !on {
        return key;
    }
    let Some(ns_event) = objc2_app_kit::NSEvent::eventWithCGEvent(event) else {
        return key;
    };
    let Some(chars) = ns_event.charactersIgnoringModifiers() else {
        return key;
    };
    let chars = chars.to_string().to_lowercase();
    let mut it = chars.chars();
    match (it.next(), it.next()) {
        (Some(ch), None) => key_for_char(ch).map_or(key, |k| k & CHAR_MASK),
        _ => key,
    }
}

/// Log the first key events and the first transformation, to see in `nvrkey.log` that keys
/// arrive (counts only).
fn count(input: &Event, output: &nvrkey_app::Output) {
    use std::sync::atomic::{AtomicU32, Ordering};
    static KEYS: AtomicU32 = AtomicU32::new(0);
    static TRANSFORMED: AtomicU32 = AtomicU32::new(0);
    if !matches!(input, Event::KeyDown { .. }) {
        return;
    }
    let keys = KEYS.fetch_add(1, Ordering::Relaxed) + 1;
    if keys == 1 || keys == 100 || keys == 1000 {
        crate::system::log(&format!("{keys} key presses received"));
    }
    if output.swallow {
        let n = TRANSFORMED.fetch_add(1, Ordering::Relaxed) + 1;
        if n == 1 || n == 100 {
            crate::system::log(&format!(
                "{n} keys transformed (last: {} actions)",
                output.actions.len()
            ));
        }
    }
}

fn keyboard_event(key: u32, down: bool) -> Option<CFRetained<CGEvent>> {
    SOURCE.with(|source| CGEvent::new_keyboard_event(Some(source), key as u16, down))
}

fn post(proxy: CGEventTapProxy, event: &CGEvent) {
    // SAFETY: `proxy` comes from the running callback.
    unsafe { CGEvent::tap_post_event(proxy, Some(event)) };
}

fn press(proxy: CGEventTapProxy, key: u32, shift: Option<bool>) {
    for down in [true, false] {
        let Some(event) = keyboard_event(key, down) else {
            return;
        };
        if let Some(shift) = shift {
            let mut flags = CGEvent::flags(Some(&event));
            if shift {
                flags |= CGEventFlags::MaskShift;
            } else {
                flags &= !CGEventFlags::MaskShift;
            }
            flags |= CGEventFlags::MaskNonCoalesced;
            CGEvent::set_flags(Some(&event), flags);
        }
        post(proxy, &event);
    }
}

/// Text in pieces of at most 16 UTF-16 units (the limit OpenKey uses for one event), without
/// splitting a surrogate pair.
fn type_text(proxy: CGEventTapProxy, mut units: &[u16]) {
    while !units.is_empty() {
        let mut n = units.len().min(16);
        if n < units.len() && (0xD800..0xDC00).contains(&units[n - 1]) {
            n -= 1;
        }
        let (piece, rest) = units.split_at(n);
        for down in [true, false] {
            let Some(event) = keyboard_event(0, down) else {
                return;
            };
            // SAFETY: `piece` is valid for its length.
            unsafe {
                CGEvent::keyboard_set_unicode_string(Some(&event), piece.len() as _, piece.as_ptr())
            };
            post(proxy, &event);
        }
        units = rest;
    }
}

fn perform(proxy: CGEventTapProxy, action: &Action) {
    match action {
        Action::Backspace => press(proxy, KEY_DELETE, None),
        Action::SelectLeft => press(proxy, KEY_LEFT, Some(true)),
        Action::Text(units) => type_text(proxy, units),
        Action::Key { key, shift } => press(proxy, *key, Some(*shift)),
    }
}
