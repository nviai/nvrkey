# NVRKey for Linux (IBus)

`ibus-engine-nvrkey` is an [IBus](https://github.com/ibus/ibus) input method engine that types
Vietnamese with NVRKey's engine (`nvrkey-app`, ported from OpenKey). It talks D-Bus to ibus-daemon with
[zbus](https://crates.io/crates/zbus) (pure Rust: no libibus, GLib or libdbus).

> **Status:** written and type-checked from macOS, with unit tests for the key mapping, the IBus
> wire formats and the menu. It has **not been run on a real Linux desktop yet**. Expect to
> debug it there; `~/.config/nvrkey/nvrkey.log` and `NVRKEY_IBUS_MODE` (below) help.
>
> Step-by-step guide for building and testing it: [`docs/build-linux.md`](../../docs/build-linux.md).

## Build and install

Needs Rust, IBus 1.5 and, for the settings window, Slint's build dependencies (fontconfig
headers: `libfontconfig-dev` or `fontconfig-devel`).

```sh
crates/linux/install.sh                          # Debian, Ubuntu, Arch: /usr/lib/ibus
LIBEXECDIR=/usr/libexec crates/linux/install.sh  # Fedora, openSUSE
```

By hand: `cargo build --release -p nvrkey-linux`, copy `target/release/ibus-engine-nvrkey` to
`/usr/lib/ibus/`, `data/nvrkey.xml` to `/usr/share/ibus/component/` (fix the `<exec>` and
`<setup>` paths if you put the binary elsewhere), then `ibus restart`.

Then add the input source **Vietnamese → NVRKey**: GNOME Settings → Keyboard → Input Sources
(you may need to log out and in first), or `ibus-setup` → Input Method elsewhere. Switch input
sources with Super+Space as usual.

Uninstall with `crates/linux/install.sh --uninstall`.

## Use

- The panel's input source menu shows NVRKey's menu: **Bật Tiếng Việt** (the indicator shows
  V or E), Kiểu gõ, Bảng mã, Tuỳ chọn, Phím chuyển Việt/Anh, clipboard conversion, macros and
  **Cài đặt…** (the settings window, `ibus-engine-nvrkey --settings`).
- The Việt/Anh hotkey works as on macOS; Option is Alt and Command is Super.
- Settings, macros and the per-app memory live in `$XDG_CONFIG_HOME/nvrkey`
  (`~/.config/nvrkey`), with a log in `nvrkey.log` (state changes and counts, never the
  keys typed). Changes made by the settings window are picked up within a second.
- Clipboard conversion uses `wl-paste`/`wl-copy` (wl-clipboard), `xclip` or `xsel`, and
  `notify-send` for its messages.
- `ibus-engine-nvrkey --diagnose` prints the IBus address it finds and the settings.

## How text reaches the application

NVRKey edits text already typed: it deletes characters, then types new ones. Under IBus the
deletions and the new text must arrive in that order, which depends on the client:

| Client | Mode | Deletes with | Types with |
| --- | --- | --- | --- |
| Supports surrounding text (it sent it to us): GTK widgets, Qt, GNOME Shell on Wayland, Firefox… | `surrounding` | `DeleteSurroundingText` | `CommitText` |
| Others (terminals, …) | `forward-keys` | forwarded BackSpace | forwarded keys (Unicode keysyms) |
| XIM (`ibus-x11`) | `forward-backspaces` | forwarded BackSpace | `CommitText` |

Why: GTK's IBus module queues a forwarded key (`gdk_event_put`) but commits text at once, so
"forward BackSpace, then commit" puts the new text before the deletion. Forwarding the text as
keys too keeps everything in the GTK event queue, in order. XIM delivers both as XIM messages,
in order, but only understands real key codes, so it gets committed text.

GTK keeps claiming the surrounding text capability even for widgets without it (VTE terminals),
so the engine only trusts it once the client has actually sent its surrounding text (it asks
with `RequireSurroundingText` on focus).

To try another mode for every client: `NVRKEY_IBUS_MODE=surrounding|forward-keys|forward-backspaces`
in ibus-daemon's environment (for example `NVRKEY_IBUS_MODE=forward-keys ibus-daemon -rdx`).

## Limitations

- Untested on real Linux (see above). Things most likely to need work: the `Reset` that GTK
  widgets send (a click ends the word; if some client also resets while typing, words would
  break), the `forward-keys` mode in GTK 4 and Wayland compositors other than GNOME, Chromium's
  surrounding text.
- No preedit (underlined) mode: text is edited in place, like NVRKey on macOS.
- The per-app memory knows applications by the IBus client name: the program name for GTK
  (`gtk3-im:firefox` → `firefox`), but a single name for all Qt or XIM applications, and for all
  Wayland applications under GNOME Shell.
- "Khởi động cùng máy" (run on startup) doesn't apply: ibus-daemon starts the engine. The
  setting is left as is.
- Options that only make sense on macOS are not in the menu: the Chromium fix (it matches macOS
  bundle identifiers), turning off with other keyboard layouts (an IBus engine is the layout),
  and layout compatibility (keys are always read by their keysym, as if it were on).
- No beep on switching language (it needs a display connection).
- Password and PIN fields (as the client declares them) are left alone.
