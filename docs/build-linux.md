# Building and testing NVRKey on Linux (IBus)

The Linux version (`crates/linux`) is an **IBus** input method engine, for X11 and Wayland. It
has only been type-checked on macOS; it has **never run on a real machine**. Follow these steps
to build it, try it, and send back the log if something goes wrong.

Easiest: Ubuntu 22.04/24.04 or Fedora 40+ with GNOME, which use IBus out of the box.

## 1. Install system packages

**Ubuntu, Debian, Linux Mint:**

```sh
sudo apt update
sudo apt install build-essential pkg-config curl libfontconfig1-dev \
    ibus wl-clipboard xclip libnotify-bin
```

**Fedora:**

```sh
sudo dnf install gcc pkgconf-pkg-config curl fontconfig-devel \
    ibus wl-clipboard xclip libnotify
```

**Arch, Manjaro:**

```sh
sudo pacman -S --needed base-devel curl fontconfig ibus wl-clipboard xclip libnotify
```

`fontconfig` is needed by the settings window (Slint). `wl-clipboard`/`xclip` and `notify-send`
are used by clipboard conversion; without them only that feature is missing.

## 2. Install Rust

Distributions often package an older Rust than needed (**1.92** or later), so use rustup:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
rustc --version
```

## 3. Get the source

The project is not in git yet, so copy it from the Mac (without the `target` folder):

```sh
# on the Mac
cd /Volumes/crystalspace/workspaces
tar --exclude nvrkey/target -czf nvrkey.tar.gz nvrkey
scp nvrkey.tar.gz user@linux-machine:   # or USB, cloud…

# on Linux
tar -xzf nvrkey.tar.gz
cd nvrkey
```

## 4. Build and install

```sh
cargo test --workspace          # every test
crates/linux/install.sh         # release build, installs into /usr/lib/ibus, restarts IBus
```

On Fedora and openSUSE (IBus lives in `/usr/libexec`):

```sh
LIBEXECDIR=/usr/libexec crates/linux/install.sh
```

`install.sh` asks for your `sudo` password to copy three files: `ibus-engine-nvrkey`,
`/usr/share/ibus/component/nvrkey.xml` and the icon. Check that IBus sees the engine:

```sh
ibus list-engine | grep -i nvrkey      # expect a line "nvrkey - NVRKey"
```

Common problems:

| Error | Fix |
|---|---|
| `The system library 'fontconfig' required by crate 'yeslogic-fontconfig-sys' was not found` | Install `libfontconfig1-dev` / `fontconfig-devel` (step 1). |
| `package requires rustc 1.92` | `rustup update stable` |
| `ibus list-engine` has no nvrkey | `ibus write-cache && ibus restart`, or sign out and in again. |

## 5. Turn it on

1. **Remove other Vietnamese engines from your input sources** (ibus-bamboo, ibus-unikey…), to
   be sure you are testing NVRKey.
2. **GNOME** (Ubuntu, Fedora): Settings → Keyboard → Input Sources → **+** → **Vietnamese** →
   **NVRKey**. Switch input sources with **Super + Space**.
3. **Other desktops** (KDE, Xfce, Cinnamon…): make sure IBus is the active input framework:

   ```sh
   im-config -n ibus           # Debian, Ubuntu; elsewhere put these three in ~/.profile:
   # GTK_IM_MODULE=ibus  QT_IM_MODULE=ibus  XMODIFIERS=@im=ibus
   ```

   Sign out and in, then run `ibus-setup` → Input Method → Add → Vietnamese → NVRKey.
   A machine running **fcitx5** must switch to IBus; there is no fcitx5 version yet.

With NVRKey selected, the panel indicator shows **V** or **E**; click it for the menu (Bật Tiếng
Việt, Kiểu gõ, Bảng mã, Tuỳ chọn, **Cài đặt…**).

## 6. What to try

The engine picks how to delete text per application (see `crates/linux/README.md`), so each
kind of application needs its own test. Note which items work and which don't:

- [ ] GNOME Text Editor or gedit: `tieengs vieetj` → **tiếng việt**; `nguwowif` → **người**
- [ ] Backspace inside a word, then keep typing (`tieengs` ⌫⌫ `s`)
- [ ] Firefox: the search box and a text field on a web page
- [ ] Chrome or Chromium (the address bar too)
- [ ] A terminal (GNOME Terminal, Konsole)
- [ ] LibreOffice Writer
- [ ] A Qt or KDE application (if available)
- [ ] The Vietnamese/English switch, **Alt + Z** by default
- [ ] Click elsewhere in the middle of a word, then type: the old word must not be changed
- [ ] **Cài đặt…** opens the settings window; a changed option takes effect within a second
- [ ] Macros: add `vn` → `Việt Nam`, then type `vn `
- [ ] Clipboard conversion

Note whether each application ran on **X11** or **Wayland** (`echo $XDG_SESSION_TYPE`).

## 7. Debugging

If an application gets the order wrong (the new text appears before the old is deleted, or too
little is deleted), force another deletion mode for every application and try again:

```sh
NVRKEY_IBUS_MODE=surrounding ibus-daemon -rdx          # delete with DeleteSurroundingText
NVRKEY_IBUS_MODE=forward-keys ibus-daemon -rdx         # send Backspace and the text as keys
NVRKEY_IBUS_MODE=forward-backspaces ibus-daemon -rdx   # send Backspace, then commit the text
ibus-daemon -rdx                                       # back to choosing per application
```

What the engine sees:

```sh
/usr/lib/ibus/ibus-engine-nvrkey --diagnose            # the IBus address and the settings
pkill -f ibus-engine-nvrkey                            # IBus starts it again when needed
tail -f ~/.config/nvrkey/nvrkey.log
```

## 8. When something goes wrong, send back

- `~/.config/nvrkey/nvrkey.log` (states and counts only, never the keys typed) and
  `~/.config/nvrkey/settings.txt`
- The output of `ibus-engine-nvrkey --diagnose` (full path as above)
- Distribution and version, desktop, X11 or Wayland, `ibus version`
- Which application, what you typed, what you saw, which `NVRKEY_IBUS_MODE` works

## Uninstall

```sh
crates/linux/install.sh --uninstall      # Fedora: LIBEXECDIR=/usr/libexec crates/linux/install.sh --uninstall
rm -rf ~/.config/nvrkey
```
