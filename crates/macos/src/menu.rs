//! The menu bar item and its menu, plus the object that receives menu actions and workspace
//! notifications.

use std::cell::RefCell;

use nvrkey_app::Settings;
use nvrkey_engine::InputType;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSCellImagePosition, NSControlStateValueOff, NSControlStateValueOn, NSImage, NSMenu,
    NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength, NSWorkspace,
    NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceDidActivateApplicationNotification,
    NSWorkspaceDidWakeNotification,
};
use objc2_foundation::{NSNotification, NSString};

use crate::system;

const INPUT_TYPES: [(&str, InputType); 2] = [("Telex", InputType::Telex), ("VNI", InputType::Vni)];

/// The menu items whose state follows the settings.
struct Items {
    status: Retained<NSStatusItem>,
    language: Retained<NSMenuItem>,
    permission: Retained<NSMenuItem>,
    secure_input: Retained<NSMenuItem>,
    input_types: Vec<Retained<NSMenuItem>>,
    _controller: Retained<Controller>,
}

thread_local! {
    static ITEMS: RefCell<Option<Items>> = const { RefCell::new(None) };
}

define_class!(
    /// Receives menu actions and workspace notifications.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NVRKeyController"]
    struct Controller;

    impl Controller {
        #[unsafe(method(toggleLanguage:))]
        fn toggle_language(&self, _sender: &AnyObject) {
            crate::toggle_language();
        }

        #[unsafe(method(selectInputType:))]
        fn select_input_type(&self, sender: &NSMenuItem) {
            let (_, input_type) = INPUT_TYPES[sender.tag() as usize];
            crate::update_settings(|s| s.engine.input_type = input_type);
        }

        #[unsafe(method(openSettings:))]
        fn open_settings(&self, _sender: &AnyObject) {
            crate::open_settings();
        }

        #[unsafe(method(openAccessibility:))]
        fn open_accessibility(&self, _sender: &AnyObject) {
            system::open_url(
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
            );
        }

        #[unsafe(method(explainSecureInput:))]
        fn explain_secure_input(&self, _sender: &AnyObject) {
            crate::explain_secure_input();
        }

        #[unsafe(method(appActivated:))]
        fn app_activated(&self, _note: &NSNotification) {
            crate::new_session();
        }

        #[unsafe(method(spaceChanged:))]
        fn space_changed(&self, _note: &NSNotification) {
            crate::new_session();
        }

        #[unsafe(method(didWake:))]
        fn did_wake(&self, _note: &NSNotification) {
            crate::enable_tap();
        }
    }
);

impl Controller {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: NSObject's `init`.
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

fn item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<Sel>,
    key: &str,
    target: &Controller,
    tag: isize,
) -> Retained<NSMenuItem> {
    // SAFETY: the selectors are methods of `Controller`, the target of every item.
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    };
    if action.is_some() {
        // SAFETY: `target` lives as long as the menu (kept in `Items`).
        unsafe { item.setTarget(Some(target)) };
    }
    item.setTag(tag);
    item
}

/// Create the menu bar item, and observe the workspace.
pub fn install(mtm: MainThreadMarker) {
    let controller = Controller::new(mtm);
    let c = &*controller;
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);

    let permission = item(
        mtm,
        "⚠︎ Cấp quyền Trợ năng (Accessibility) để gõ…",
        Some(sel!(openAccessibility:)),
        "",
        c,
        0,
    );
    menu.addItem(&permission);
    let secure_input = item(mtm, "", Some(sel!(explainSecureInput:)), "", c, 0);
    secure_input.setHidden(true);
    menu.addItem(&secure_input);
    let language = item(mtm, "Bật Tiếng Việt", Some(sel!(toggleLanguage:)), "", c, 0);
    menu.addItem(&language);
    menu.addItem(&NSMenuItem::separatorItem(mtm));

    let input_types: Vec<_> = INPUT_TYPES
        .iter()
        .enumerate()
        .map(|(i, (title, _))| {
            let it = item(mtm, title, Some(sel!(selectInputType:)), "", c, i as isize);
            menu.addItem(&it);
            it
        })
        .collect();
    menu.addItem(&NSMenuItem::separatorItem(mtm));

    menu.addItem(&item(mtm, "Cài đặt…", Some(sel!(openSettings:)), ",", c, 0));
    // SAFETY: `terminate:` is NSApplication's; a nil target sends it up the responder chain.
    let quit = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Thoát"),
            Some(sel!(terminate:)),
            &NSString::from_str("q"),
        )
    };
    menu.addItem(&quit);

    let status = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    status.setMenu(Some(&menu));

    // workspace notifications
    let workspace = NSWorkspace::sharedWorkspace();
    let center = workspace.notificationCenter();
    // SAFETY: the selectors take one notification; the controller is kept alive in `ITEMS`.
    unsafe {
        center.addObserver_selector_name_object(
            c,
            sel!(appActivated:),
            Some(NSWorkspaceDidActivateApplicationNotification),
            None,
        );
        center.addObserver_selector_name_object(
            c,
            sel!(spaceChanged:),
            Some(NSWorkspaceActiveSpaceDidChangeNotification),
            None,
        );
        center.addObserver_selector_name_object(
            c,
            sel!(didWake:),
            Some(NSWorkspaceDidWakeNotification),
            None,
        );
    }

    ITEMS.with(|items| {
        *items.borrow_mut() = Some(Items {
            status,
            language,
            permission,
            secure_input,
            input_types,
            _controller: controller,
        })
    });
}

/// Show the settings in the menu; `secure_input` names the process holding secure keyboard
/// entry, while it is on.
pub fn refresh(settings: &Settings, has_permission: bool, secure_input: Option<&str>) {
    let mtm = MainThreadMarker::new().expect("main thread");
    let state = |on: bool| {
        if on {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        }
    };
    ITEMS.with(|items| {
        let items = items.borrow();
        let Some(items) = items.as_ref() else {
            return;
        };
        if let Some(button) = items.status.button(mtm) {
            let (letter, image) = if settings.vietnamese {
                ("V", "status-vi")
            } else {
                ("E", "status-en")
            };
            let badge = if !has_permission {
                "⚠︎"
            } else if secure_input.is_some() {
                "🔒"
            } else {
                ""
            };
            // the icons are in the app bundle; a bare binary shows the letter
            match NSImage::imageNamed(&NSString::from_str(image)) {
                Some(image) => {
                    image.setTemplate(true);
                    button.setImage(Some(&image));
                    button.setImagePosition(NSCellImagePosition::ImageLeft);
                    button.setTitle(&NSString::from_str(badge));
                }
                None => button.setTitle(&NSString::from_str(&format!("{letter}{badge}"))),
            }
        }
        items.permission.setHidden(has_permission);
        items.secure_input.setHidden(secure_input.is_none());
        if let Some(holder) = secure_input {
            items.secure_input.setTitle(&NSString::from_str(&format!(
                "🔒 {holder} đang bật Nhập an toàn: không gõ được tiếng Việt…"
            )));
        }
        items.language.setState(state(settings.vietnamese));
        let key = settings.switch_key.label();
        items
            .language
            .setTitle(&NSString::from_str(&if key.is_empty() {
                "Bật Tiếng Việt".to_owned()
            } else {
                format!("Bật Tiếng Việt   {key}")
            }));
        for (item, (_, t)) in items.input_types.iter().zip(INPUT_TYPES) {
            item.setState(state(settings.engine.input_type == t));
        }
    });
}
