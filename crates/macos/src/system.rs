//! Questions to macOS and small services: the front app, Spotlight, the keyboard layout,
//! permissions, the clipboard, alerts, files.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;

use nvrkey_app::{Host, Store};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAlert, NSPasteboard, NSPasteboardTypeHTML, NSPasteboardTypeString, NSRunningApplication,
    NSWorkspace,
};
use objc2_core_graphics::{kCGNullWindowID, CGWindowListCopyWindowInfo, CGWindowListOption};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSURL};

/// Our bundle identifier (see `bundle.sh`).
pub const BUNDLE_ID: &str = "com.nviai.NVRKey";

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn IsSecureEventInputEnabled() -> bool;
    fn TISCopyCurrentKeyboardInputSource() -> *mut c_void;
    fn TISGetInputSourceProperty(source: *mut c_void, key: *const c_void) -> *const c_void;
    static kTISPropertyInputSourceLanguages: *const c_void;
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    static kAXTrustedCheckOptionPrompt: *const c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const c_void);
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGSessionCopyCurrentDictionary() -> *const c_void;
}

extern "C" {
    fn proc_name(pid: i32, buffer: *mut c_void, size: u32) -> i32;
}

thread_local! {
    /// The last front application other than NVRKey itself.
    static FRONT_APP: RefCell<String> = RefCell::new("UnknownApp".to_owned());
}

/// [`Host`] for one event: answers are looked up once, when first asked.
#[derive(Default)]
pub struct MacHost {
    front_app: Option<String>,
    spotlight: Option<bool>,
}

impl Host for MacHost {
    fn front_app(&mut self) -> String {
        self.front_app.get_or_insert_with(front_app).clone()
    }

    fn spotlight_visible(&mut self) -> bool {
        *self.spotlight.get_or_insert_with(spotlight_visible)
    }

    fn keyboard_is_english(&mut self) -> bool {
        keyboard_language().is_none_or(|lang| lang == "en")
    }
}

/// `queryFrontMostApp`: the bundle identifier (or name) of the front application, ignoring
/// NVRKey itself.
pub fn front_app() -> String {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication();
    let name = app.and_then(|app| {
        app.bundleIdentifier()
            .or_else(|| app.localizedName())
            .map(|s| s.to_string())
    });
    FRONT_APP.with(|front| {
        let mut front = front.borrow_mut();
        if let Some(name) = name {
            if name != BUNDLE_ID {
                *front = name;
            }
        }
        front.clone()
    })
}

/// Whether a Spotlight window is on screen.
fn spotlight_visible() -> bool {
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(windows) = CGWindowListCopyWindowInfo(options, kCGNullWindowID) else {
        return false;
    };
    // SAFETY: CFArray is toll-free bridged to NSArray; the window list holds dictionaries.
    let windows: &NSArray<NSDictionary<NSString, AnyObject>> =
        unsafe { &*(&*windows as *const _ as *const NSArray<NSDictionary<NSString, AnyObject>>) };
    let owner = NSString::from_str("kCGWindowOwnerName");
    windows.iter().any(|window| {
        window
            .objectForKey(&owner)
            .and_then(|name| name.downcast::<NSString>().ok())
            .is_some_and(|name| name.to_string() == "Spotlight")
    })
}

/// The first language of the current keyboard layout ("en", "vi"…).
pub fn keyboard_language() -> Option<String> {
    // SAFETY: Text Input Sources API; the source is released, the property follows the get rule.
    unsafe {
        let source = TISCopyCurrentKeyboardInputSource();
        if source.is_null() {
            return None;
        }
        let languages = TISGetInputSourceProperty(source, kTISPropertyInputSourceLanguages);
        let first = (!languages.is_null())
            .then(|| &*(languages as *const NSArray<NSString>))
            .and_then(|languages| languages.firstObject())
            .map(|lang| lang.to_string());
        CFRelease(source);
        first
    }
}

/// Secure keyboard entry (a password field, Terminal's "Secure Keyboard Entry", a stuck login
/// window…) keeps every key away from event taps, so nothing can be typed in Vietnamese.
/// `Some(name of the process holding it)` while it is on.
pub fn secure_input_holder() -> Option<String> {
    // SAFETY: a plain HIToolbox query.
    if !unsafe { IsSecureEventInputEnabled() } {
        return None;
    }
    let pid = secure_input_pid();
    let name = pid.and_then(process_name);
    Some(match (name, pid) {
        (Some(name), _) => name,
        (None, Some(pid)) => format!("tiến trình {pid}"),
        (None, None) => "một ứng dụng".to_owned(),
    })
}

/// `kCGSSessionSecureInputPID` of the current login session.
fn secure_input_pid() -> Option<i32> {
    // SAFETY: the copied dictionary is released; CFDictionary is toll-free bridged to
    // NSDictionary.
    unsafe {
        let session = CGSessionCopyCurrentDictionary();
        if session.is_null() {
            return None;
        }
        let dict = &*(session as *const NSDictionary<NSString, AnyObject>);
        let pid = dict
            .objectForKey(&NSString::from_str("kCGSSessionSecureInputPID"))
            .and_then(|pid| pid.downcast::<NSNumber>().ok())
            .map(|pid| pid.intValue());
        CFRelease(session);
        pid.filter(|&pid| pid > 0)
    }
}

/// The app name of a process, or its executable name.
fn process_name(pid: i32) -> Option<String> {
    if let Some(name) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .and_then(|app| app.localizedName())
    {
        return Some(name.to_string());
    }
    let mut buffer = [0u8; 256];
    // SAFETY: the buffer is writable for its length.
    let n = unsafe { proc_name(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
    (n > 0).then(|| String::from_utf8_lossy(&buffer[..n as usize]).into_owned())
}

/// Whether the app may watch and send keys; with `prompt`, macOS asks the user.
pub fn accessibility_trusted(prompt: bool) -> bool {
    // SAFETY: the key is a CFString constant; NSDictionary is toll-free bridged to CFDictionary.
    unsafe {
        let key = &*(kAXTrustedCheckOptionPrompt as *const NSString);
        let value = NSNumber::new_bool(prompt);
        let options = NSDictionary::from_slices(&[key], &[&*value]);
        AXIsProcessTrustedWithOptions(Retained::as_ptr(&options).cast())
    }
}

pub fn open_url(url: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

pub fn open_path(path: &std::path::Path) {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSWorkspace::sharedWorkspace().openURL(&url);
}

pub fn alert(message: &str, info: &str) {
    let mtm = MainThreadMarker::new().expect("main thread");
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(message));
    alert.setInformativeText(&NSString::from_str(info));
    alert.addButtonWithTitle(&NSString::from_str("OK"));
    objc2_app_kit::NSApplication::sharedApplication(mtm).activate();
    alert.runModal();
}

/// Convert the text in the clipboard (`quickConvert`); false if there was none.
pub fn convert_clipboard(convert: impl Fn(&str) -> String) -> bool {
    let pasteboard = NSPasteboard::generalPasteboard();
    // SAFETY: the type names are AppKit constants.
    let (html_type, string_type) = unsafe { (NSPasteboardTypeHTML, NSPasteboardTypeString) };
    let html = pasteboard
        .stringForType(html_type)
        .map(|s| convert(&s.to_string()));
    let text = pasteboard
        .stringForType(string_type)
        .map(|s| convert(&s.to_string()));
    if html.is_none() && text.is_none() {
        return false;
    }
    pasteboard.clearContents();
    if let Some(html) = html {
        pasteboard.setString_forType(&NSString::from_str(&html), html_type);
    }
    if let Some(text) = text {
        pasteboard.setString_forType(&NSString::from_str(&text), string_type);
    }
    true
}

/// The app's folder: `~/Library/Application Support/NVRKey` (moved from the folder the app used
/// before it was renamed).
pub fn store() -> Store {
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
    let support = home.join("Library/Application Support");
    Store::moved_from(support.join("NVRKey"), support.join("OpenKey-rs"))
}

/// Append a line to `nvrkey.log` (state changes and counts only, never the keys typed).
pub fn log(message: &str) {
    store().log(message);
}

/// Whether macOS starts the app at login (`SMAppService`, macOS 13 and later).
pub fn launch_at_login() -> bool {
    use objc2_service_management::{SMAppService, SMAppServiceStatus};
    if objc2::runtime::AnyClass::get(c"SMAppService").is_none() {
        return false;
    }
    // SAFETY: the class exists (checked above).
    let status = unsafe { SMAppService::mainAppService().status() };
    status == SMAppServiceStatus::Enabled
}

/// Ask macOS to start the app at login, or not; an error message if it can't.
pub fn set_launch_at_login(on: bool) -> Result<(), String> {
    use objc2_service_management::{SMAppService, SMAppServiceStatus};
    if objc2::runtime::AnyClass::get(c"SMAppService").is_none() {
        return Err("cần macOS 13 trở lên".into());
    }
    if launch_at_login() == on {
        return Ok(());
    }
    // SAFETY: the class exists (checked above).
    unsafe {
        let service = SMAppService::mainAppService();
        let result = if on {
            service.registerAndReturnError()
        } else {
            service.unregisterAndReturnError()
        };
        result.map_err(|e| e.localizedDescription().to_string())?;
        if on && service.status() == SMAppServiceStatus::RequiresApproval {
            // the user must allow it in System Settings → Login Items
            SMAppService::openSystemSettingsLoginItems();
        }
    }
    Ok(())
}

/// Bring a running process (the settings window) to the front.
pub fn activate_process(pid: u32) {
    if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32) {
        #[allow(deprecated)]
        app.activateWithOptions(objc2_app_kit::NSApplicationActivationOptions::ActivateAllWindows);
    }
}
