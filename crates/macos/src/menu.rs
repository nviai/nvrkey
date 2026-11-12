//! The menu bar item and its menu (OpenKey's `createStatusBarMenu`), plus the object that
//! receives menu actions and workspace notifications.

use std::cell::RefCell;

use nvrkey_app::{Hotkey, Settings};
use nvrkey_engine::convert::Options as ConvertOptions;
use nvrkey_engine::keys::{KEY_C, KEY_SPACE, KEY_V, KEY_Z};
use nvrkey_engine::{CodeTable, InputType};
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

/// An on/off setting in the options menu.
struct Toggle {
    title: &'static str,
    get: fn(&Settings) -> bool,
    set: fn(&mut Settings, bool),
}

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
        title: "Tạm tắt kiểm tra chính tả bằng phím ⌃",
        get: |s| s.temp_off_spelling,
        set: |s, v| s.temp_off_spelling = v,
    },
    Toggle {
        title: "Tạm tắt NVRKey bằng phím ⌘",
        get: |s| s.temp_off_nvrkey,
        set: |s, v| s.temp_off_nvrkey = v,
    },
    Toggle {
        title: "",
        get: |_| false,
        set: |_, _| {},
    },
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
    Toggle {
        title: "",
        get: |_| false,
        set: |_, _| {},
    },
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
    Toggle {
        title: "",
        get: |_| false,
        set: |_, _| {},
    },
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

/// Quick-convert shortcut presets (the settings window takes any other).
fn convert_keys() -> [Hotkey; 4] {
    [
        Hotkey::NONE,
        Hotkey::new(true, true, false, false, Some(KEY_C)),
        Hotkey::new(true, false, false, true, Some(KEY_C)),
        Hotkey::new(true, true, false, false, Some(KEY_V)),
    ]
}

/// Clipboard conversions: title, from, to, remove marks, all caps, all small.
const CONVERSIONS: [(&str, CodeTable, CodeTable, bool, bool, bool); 8] = [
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

/// The menu items whose state follows the settings.
struct Items {
    status: Retained<NSStatusItem>,
    language: Retained<NSMenuItem>,
    permission: Retained<NSMenuItem>,
    secure_input: Retained<NSMenuItem>,
    input_types: Vec<Retained<NSMenuItem>>,
    code_tables: Vec<Retained<NSMenuItem>>,
    toggles: Vec<Retained<NSMenuItem>>,
    switch_keys: Vec<Retained<NSMenuItem>>,
    custom_switch_key: Retained<NSMenuItem>,
    beep: Retained<NSMenuItem>,
    quick_convert: Retained<NSMenuItem>,
    convert_keys: Vec<Retained<NSMenuItem>>,
    custom_convert_key: Retained<NSMenuItem>,
    startup: Retained<NSMenuItem>,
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

        #[unsafe(method(selectCodeTable:))]
        fn select_code_table(&self, sender: &NSMenuItem) {
            let (_, table) = CODE_TABLES[sender.tag() as usize];
            crate::update_settings(|s| s.engine.code_table = table);
        }

        #[unsafe(method(toggleOption:))]
        fn toggle_option(&self, sender: &NSMenuItem) {
            let toggle = &TOGGLES[sender.tag() as usize];
            crate::update_settings(|s| (toggle.set)(s, !(toggle.get)(s)));
        }

        #[unsafe(method(selectSwitchKey:))]
        fn select_switch_key(&self, sender: &NSMenuItem) {
            let key = switch_keys()[sender.tag() as usize];
            crate::update_settings(|s| s.switch_key = key.with_beep(s.switch_key.beep()));
        }

        #[unsafe(method(toggleBeep:))]
        fn toggle_beep(&self, _sender: &AnyObject) {
            crate::update_settings(|s| s.switch_key = s.switch_key.with_beep(!s.switch_key.beep()));
        }

        #[unsafe(method(convertClipboard:))]
        fn convert_clipboard(&self, sender: &NSMenuItem) {
            let (_, from, to, remove_mark, all_caps, all_small) =
                CONVERSIONS[sender.tag() as usize];
            crate::update_settings(|s| {
                s.convert = ConvertOptions {
                    from,
                    to,
                    remove_mark,
                    to_all_caps: all_caps,
                    to_all_non_caps: all_small,
                    ..ConvertOptions::default()
                }
            });
            crate::quick_convert();
        }

        #[unsafe(method(quickConvert:))]
        fn quick_convert(&self, _sender: &AnyObject) {
            crate::quick_convert();
        }

        #[unsafe(method(selectConvertKey:))]
        fn select_convert_key(&self, sender: &NSMenuItem) {
            let key = convert_keys()[sender.tag() as usize];
            crate::update_settings(|s| s.convert_key = key);
        }

        #[unsafe(method(openSettings:))]
        fn open_settings(&self, sender: &NSMenuItem) {
            let page = ["typing", "macros", "conversion", "system", "about"];
            crate::open_settings(page.get(sender.tag() as usize).copied().unwrap_or("typing"));
        }

        #[unsafe(method(toggleStartup:))]
        fn toggle_startup(&self, _sender: &AnyObject) {
            crate::update_settings(|s| s.run_on_startup = !s.run_on_startup);
        }

        #[unsafe(method(openFolder:))]
        fn open_folder(&self, _sender: &AnyObject) {
            crate::open_folder();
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
            crate::app_activated();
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

fn submenu(
    mtm: MainThreadMarker,
    parent: &NSMenu,
    title: &str,
    target: &Controller,
) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    let entry = item(mtm, title, None, "", target, 0);
    entry.setSubmenu(Some(&menu));
    parent.addItem(&entry);
    menu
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

    let sub = submenu(mtm, &menu, "Kiểu gõ", c);
    let input_types: Vec<_> = INPUT_TYPES
        .iter()
        .enumerate()
        .map(|(i, (title, _))| {
            let it = item(mtm, title, Some(sel!(selectInputType:)), "", c, i as isize);
            sub.addItem(&it);
            it
        })
        .collect();

    let mut code_tables = Vec::new();
    let other_tables = NSMenu::new(mtm);
    for (i, (title, _)) in CODE_TABLES.iter().enumerate() {
        let it = item(mtm, title, Some(sel!(selectCodeTable:)), "", c, i as isize);
        if i < 3 {
            menu.addItem(&it);
        } else {
            other_tables.addItem(&it);
        }
        code_tables.push(it);
    }
    let other = item(mtm, "Bảng mã khác", None, "", c, 0);
    other.setSubmenu(Some(&other_tables));
    menu.addItem(&other);
    menu.addItem(&NSMenuItem::separatorItem(mtm));

    let options = submenu(mtm, &menu, "Tuỳ chọn", c);
    let toggles: Vec<_> = TOGGLES
        .iter()
        .enumerate()
        .map(|(i, toggle)| {
            let it = if toggle.title.is_empty() {
                NSMenuItem::separatorItem(mtm)
            } else {
                item(
                    mtm,
                    toggle.title,
                    Some(sel!(toggleOption:)),
                    "",
                    c,
                    i as isize,
                )
            };
            options.addItem(&it);
            it
        })
        .collect();

    let keys = submenu(mtm, &menu, "Phím chuyển Việt/Anh", c);
    let switch_keys: Vec<_> = switch_keys()
        .iter()
        .enumerate()
        .map(|(i, key)| {
            let it = item(
                mtm,
                &key.label(),
                Some(sel!(selectSwitchKey:)),
                "",
                c,
                i as isize,
            );
            keys.addItem(&it);
            it
        })
        .collect();
    let custom_switch_key = item(mtm, "Tuỳ chỉnh…", Some(sel!(openSettings:)), "", c, 0);
    keys.addItem(&custom_switch_key);
    keys.addItem(&NSMenuItem::separatorItem(mtm));
    let beep = item(mtm, "Kêu bíp khi chuyển", Some(sel!(toggleBeep:)), "", c, 0);
    keys.addItem(&beep);
    menu.addItem(&NSMenuItem::separatorItem(mtm));

    let conversions = submenu(mtm, &menu, "Chuyển mã clipboard", c);
    for (i, conversion) in CONVERSIONS.iter().enumerate() {
        conversions.addItem(&item(
            mtm,
            conversion.0,
            Some(sel!(convertClipboard:)),
            "",
            c,
            i as isize,
        ));
    }
    let quick_convert = item(mtm, "Chuyển mã nhanh", Some(sel!(quickConvert:)), "", c, 0);
    menu.addItem(&quick_convert);
    let convert_menu = submenu(mtm, &menu, "Phím chuyển mã nhanh", c);
    let convert_keys: Vec<_> = convert_keys()
        .iter()
        .enumerate()
        .map(|(i, key)| {
            let title = if key.is_none() {
                "Không dùng".to_owned()
            } else {
                key.label()
            };
            let it = item(
                mtm,
                &title,
                Some(sel!(selectConvertKey:)),
                "",
                c,
                i as isize,
            );
            convert_menu.addItem(&it);
            it
        })
        .collect();
    let custom_convert_key = item(mtm, "Tuỳ chỉnh…", Some(sel!(openSettings:)), "", c, 2);
    convert_menu.addItem(&custom_convert_key);
    menu.addItem(&NSMenuItem::separatorItem(mtm));

    menu.addItem(&item(mtm, "Cài đặt…", Some(sel!(openSettings:)), ",", c, 0));
    menu.addItem(&item(
        mtm,
        "Sửa gõ tắt…",
        Some(sel!(openSettings:)),
        "",
        c,
        1,
    ));
    let startup = item(
        mtm,
        "Khởi động cùng máy",
        Some(sel!(toggleStartup:)),
        "",
        c,
        0,
    );
    menu.addItem(&startup);
    menu.addItem(&item(
        mtm,
        "Mở thư mục cài đặt",
        Some(sel!(openFolder:)),
        "",
        c,
        0,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(
        mtm,
        "Giới thiệu",
        Some(sel!(openSettings:)),
        "",
        c,
        4,
    ));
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
            code_tables,
            toggles,
            switch_keys,
            custom_switch_key,
            beep,
            quick_convert,
            convert_keys,
            custom_convert_key,
            startup,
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
        for (item, (_, t)) in items.code_tables.iter().zip(CODE_TABLES) {
            item.setState(state(settings.engine.code_table == t));
        }
        for (item, toggle) in items.toggles.iter().zip(TOGGLES) {
            if !toggle.title.is_empty() {
                item.setState(state((toggle.get)(settings)));
            }
        }
        let switch_key = settings.switch_key.with_beep(false);
        for (item, key) in items.switch_keys.iter().zip(switch_keys()) {
            item.setState(state(switch_key == key));
        }
        let custom = !switch_keys().contains(&switch_key);
        items.custom_switch_key.setState(state(custom));
        items
            .custom_switch_key
            .setTitle(&NSString::from_str(&custom_title(custom, switch_key)));
        let convert_key = settings.convert_key.with_beep(false);
        let convert_key = if convert_key.is_none() {
            Hotkey::NONE
        } else {
            convert_key
        };
        for (item, key) in items.convert_keys.iter().zip(convert_keys()) {
            item.setState(state(convert_key == key));
        }
        let custom = !convert_keys().contains(&convert_key);
        items.custom_convert_key.setState(state(custom));
        items
            .custom_convert_key
            .setTitle(&NSString::from_str(&custom_title(custom, convert_key)));
        items.startup.setState(state(settings.run_on_startup));
        items.beep.setState(state(settings.switch_key.beep()));
        let c = &settings.convert;
        let title = CONVERSIONS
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
            });
        let title = if convert_key.is_none() {
            title
        } else {
            format!("{title}   {}", convert_key.label())
        };
        items.quick_convert.setTitle(&NSString::from_str(&title));
    });
}

/// "Tuỳ chỉnh…", with the shortcut when it is not a preset.
fn custom_title(custom: bool, key: Hotkey) -> String {
    if custom {
        format!("Tuỳ chỉnh: {}…", key.label())
    } else {
        "Tuỳ chỉnh…".to_owned()
    }
}
