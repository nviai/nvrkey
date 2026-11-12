# Building and testing NVRKey on Windows

The Windows app (`crates/windows`) has only been type-checked on macOS; it has **never run on a
real Windows machine**. Follow these steps to build it, try it, and send back the log if
something goes wrong.

You need Windows 10 or 11 (x64 or ARM64) and about 5 GB free for the build tools.

## 1. Install the build tools

Open **PowerShell** (no administrator rights needed; the installers ask when they need them):

```powershell
# Microsoft's C++ compiler (MSVC) and the Windows SDK, which Rust needs to link
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"

# Rust
winget install Rustlang.Rustup
```

Close PowerShell, open it again, and check:

```powershell
rustup default stable
rustc --version     # 1.87 or later
cargo --version
```

Without `winget`, download them by hand: [Build Tools for Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
(choose **Desktop development with C++**) and [rustup-init.exe](https://rustup.rs).

## 2. Get the source

The project is not in git yet, so copy it from the Mac (without the `target` folder):

```sh
# on the Mac
cd /Volumes/crystalspace/workspaces
tar --exclude nvrkey/target -czf nvrkey.tar.gz nvrkey
```

Copy `nvrkey.tar.gz` to the Windows machine (USB, network share, cloud…) and unpack it:

```powershell
cd $HOME
tar -xzf nvrkey.tar.gz      # tar ships with Windows 10 and 11
cd nvrkey
```

## 3. Build

```powershell
cargo test --workspace                     # every test: engine, driver, Windows key map
cargo build --release -p nvrkey-windows    # the first build takes a few minutes (Slint)
```

The result is `target\release\nvrkey-windows.exe`, a single file with nothing to install.

Common problems:

| Error | Fix |
|---|---|
| `link.exe not found` | The build tools are incomplete: Visual Studio Installer → Modify → tick **Desktop development with C++**. |
| `rustc 1.xx is not supported` | `rustup update stable` |
| Windows Defender deletes or blocks the exe | Apps that watch the keyboard are often flagged. Add the `nvrkey\target` folder to Defender's exclusions. |

## 4. Run it

1. **Quit other Vietnamese input methods** (Unikey, EVKey, OpenKey…): two of them would
   transform every key twice.
2. Copy the exe to a fixed place first, because "Start with Windows" records its current path:

   ```powershell
   mkdir "$env:LOCALAPPDATA\Programs\NVRKey" -Force
   copy target\release\nvrkey-windows.exe "$env:LOCALAPPDATA\Programs\NVRKey\NVRKey.exe"
   & "$env:LOCALAPPDATA\Programs\NVRKey\NVRKey.exe"
   ```

3. A **V** icon appears in the notification area (bottom right of the taskbar; if it is hidden,
   click the **^** arrow and drag it out). Left click switches Vietnamese/English; right click
   opens the menu.

## 5. What to try

Note which items work and which don't:

- [ ] Notepad: type `tieengs vieetj` → **tiếng việt**; `nguwowif` → **người**
- [ ] Backspace inside a word, then keep typing (`tieengs` ⌫⌫ `s`)
- [ ] The Vietnamese/English switch, **Alt + Z** by default; try Ctrl + Shift from the menu
- [ ] The address bar of Chrome or Edge (suggestions must not swallow letters)
- [ ] Word or LibreOffice, a chat box in Zalo, Messenger or Teams
- [ ] VNI input, the TCVN3 or VNI Windows code table (with a matching font)
- [ ] **Cài đặt…** opens the settings window; a changed option takes effect within a second
- [ ] Macros: add `vn` → `Việt Nam` on the Gõ tắt page, then type `vn ` in Notepad
- [ ] Clipboard conversion: copy Unicode text, choose **Unicode → VNI Windows**, paste
- [ ] **Khởi động cùng Windows** (start with Windows), then sign out and in again
- [ ] Typing still works after the machine wakes from sleep

Known in advance: Windows blocks typing into windows that run as administrator, unless NVRKey
itself is started with "Run as administrator".

## 6. When something goes wrong, send back

- `%APPDATA%\NVRKey\nvrkey.log` (states and counts only, never the keys typed). To open it:
  `notepad $env:APPDATA\NVRKey\nvrkey.log`
- `%APPDATA%\NVRKey\settings.txt`
- What you did: which app, what you typed, what you saw, what you expected, and the Windows
  version (`winver`).

To start again from the default settings: quit NVRKey (menu → Thoát), delete
`%APPDATA%\NVRKey`, and start it again.

## Uninstall

Menu → untick **Khởi động cùng Windows** → **Thoát**, then delete the exe and `%APPDATA%\NVRKey`.
