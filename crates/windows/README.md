# nvrkey-windows

NVRKey (NVIAI Vietnamese Rust Key) for Windows: a tray app that types Vietnamese in every application, around the
platform-independent `nvrkey-app` driver.

> **Untested on real Windows.** This crate was written on macOS and only type-checked for
> `x86_64-pc-windows-msvc`. The pure key map (`keymap.rs`, `names.rs`) has unit tests that run
> on any OS. Everything else still needs to be tried on a real machine.
>
> Step-by-step guide for building and testing it: [`docs/build-windows.md`](../../docs/build-windows.md).

## Build

On Windows (MSVC toolchain):

```sh
cargo build --release -p nvrkey-windows
# target\release\nvrkey-windows.exe
```

From another OS you can only type-check it:

```sh
rustup target add x86_64-pc-windows-msvc
cargo check -p nvrkey-windows --target x86_64-pc-windows-msvc
cargo test -p nvrkey-windows   # the key map tests, on the host
```

On a non-Windows OS the binary only prints that it needs Windows. That keeps
`cargo build --workspace` working everywhere.

## How it works

- **Two threads.** A hook thread runs `WH_KEYBOARD_LL` and `WH_MOUSE_LL` and nothing else,
  because Windows silently removes a low-level hook whose callback is slow. The main thread owns
  a hidden window, the tray icon, menus, message boxes, files and a 1-second poll timer. The
  two threads share the `Driver` behind a mutex, which is held only briefly and never across a
  menu or message box. The hook thread hands notices to the main window with `PostMessageW`.
- **Keys.** `keymap.rs` maps each virtual key (plus its scan code and extended flag) to the
  macOS key code the engine uses, and back again. The hook tracks the modifiers itself and
  reports them as macOS bits: Ctrl is control, Alt is option, Win is command, plus Shift and
  Caps Lock. Each modifier change becomes a `FlagsChanged` event, so modifier-only hotkeys like
  Ctrl + Shift work. Arrow, keypad, F and editing keys carry macOS's "numeric pad" and "fn"
  bits, so they end the word as they do on macOS. If a modifier's release is missed (for
  example on the secure desktop), `GetAsyncKeyState` corrects the state on the next key-down.
- **Output.** `SendInput` performs the actions as one batch:
  - Backspace is `VK_BACK`.
  - SelectLeft is Shift + Left.
  - Text is sent with `KEYEVENTF_UNICODE`, one UTF-16 unit per event. Legacy code tables carry
    one byte per unit and are sent unchanged.
  - Key sends the virtual key.

  Every injected event carries a magic `dwExtraInfo`, so the hook lets it through. The original
  key is swallowed when the driver asks. If the driver returns actions without swallowing, the
  key is swallowed anyway and sent again after the actions, which keeps macOS's order. A
  modifier event is never swallowed. When an Alt or Win shortcut is swallowed, an unassigned
  key (0xE8) is tapped first, so that releasing Alt doesn't open the menu bar and releasing Win
  doesn't open the Start menu.
- **Host.**
  - `front_app` is the foreground window's executable name. The driver's browser workarounds
    use macOS bundle ids, so `chrome.exe`, `msedge.exe`, `brave.exe` and `sublime_text.exe` are
    translated to them.
  - `keyboard_is_english` checks the keyboard layout of the foreground window's thread.
  - `spotlight_visible` is always false.
- **Per-app memory.** A `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` callback starts a new word
  and calls `active_app_changed` whenever the foreground window changes.
- **Tray.** The tray icon shows a V or E icon drawn at runtime. A left click switches language.
  A right click opens the menu, which mirrors the macOS one. "Cài đặt…" starts
  `nvrkey-windows --settings` as a second process, which runs `nvrkey_settings::run`.
- **Files.** The app's files live in `%APPDATA%\NVRKey`: `settings.txt`, `macros.txt`,
  `smart-switch.bin` and `nvrkey.log`. Changes the settings window writes there are picked up
  within a second. The log records counts and state changes, never typed keys.
- **Start with Windows.** This setting writes the quoted executable path to
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `NVRKey`. The value is updated
  whenever the setting changes, whether the change comes from the menu or from the file.
- **Single instance.** A named mutex (`Local\NVRKey`) allows one copy per session.

## Limitations

- **Elevated windows.** Windows' UIPI blocks input sent to elevated (administrator) windows, so
  run NVRKey elevated to type in them. When Windows refuses a replacement, the log counts it.
- **UWP apps.** Store apps are hosted by `ApplicationFrameHost.exe`, so the per-app memory sees
  them all as one app.
- **Caps Lock.** The Caps Lock state is read once at startup and then toggled by the hook. If
  something else changes it, the hook's state can be wrong until Caps Lock is pressed again.
- **Layout compatibility.** With this option on, the hook uses the character a key types in the
  foreground layout (`MapVirtualKeyExW`, which leaves dead keys alone). Without it, keys follow
  Windows' virtual keys, which already follow the layout for letters.
- **Temporarily turn off NVRKey.** This option uses command, which is the Win key here, so
  pressing and releasing Win both opens the Start menu and triggers the option.
- **Hook removed after sleep.** Windows can drop low-level hooks around sleep. The hooks are
  reinstalled on resume (`PBT_APMRESUMEAUTOMATIC`), but a hook dropped for being too slow at
  another time is not noticed.
- **Clipboard conversion.** Quick conversion converts plain text (`CF_UNICODETEXT`) only. Other
  formats such as HTML are removed from the clipboard so that pasting can't bring back the
  unconverted text.
