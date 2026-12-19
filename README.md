<p align="center">
  <img src="assets/logo.png" alt="NVRKey: NVIAI Vietnamese Rust Key" width="320">
</p>

# NVRKey

**NVRKey** (NVIAI Vietnamese Rust Key) là bộ gõ tiếng Việt tối giản, viết bằng Rust. Hỗ trợ Telex
hoặc VNI.

## Tự build

Cần [Rust](https://rustup.rs) và mã nguồn:

```sh
git clone https://github.com/nviai/nvrkey.git
cd nvrkey
```

Thoát bộ gõ tiếng Việt khác trước khi dùng.

### macOS

1. Cài Xcode Command Line Tools: `xcode-select --install`.
2. Build `target/release/NVRKey.app`: `crates/macos/bundle.sh`.
3. Chép `NVRKey.app` vào `/Applications` rồi mở lên.
4. Cho phép NVRKey trong System Settings → Privacy & Security → Accessibility.

### Windows

1. Cài [Build Tools for Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/),
   chọn **Desktop development with C++**.
2. Build: `cargo build --release -p nvrkey-windows`.
3. Chạy `target\release\nvrkey-windows.exe`; biểu tượng **V** hiện ở khay hệ thống.

Chi tiết: [`docs/build-windows.md`](docs/build-windows.md).

### Linux (IBus)

1. Cài gói hệ thống, trên Ubuntu/Debian:
   `sudo apt install build-essential pkg-config libfontconfig1-dev ibus`.
2. Build và cài: `crates/linux/install.sh` (Fedora, openSUSE:
   `LIBEXECDIR=/usr/libexec crates/linux/install.sh`).
3. Thêm **Vietnamese → NVRKey** trong Settings → Keyboard → Input Sources.

Chi tiết: [`docs/build-linux.md`](docs/build-linux.md).

## Dùng

- Thanh menu hiện **V** (tiếng Việt) hoặc **E** (tiếng Anh); đổi bằng ⌥ Z.
- Menu: chọn Telex hoặc VNI, mở **Cài đặt…**.
- Cài đặt: kiểu gõ, phím chuyển Việt/Anh, kiểm tra chính tả, đặt dấu kiểu mới (oà, uý), khởi
  động cùng máy.

## Phát triển

```sh
cargo test --workspace
NVRKEY_BLESS=1 cargo test --test golden   # ghi lại testdata/golden sau một thay đổi có chủ ý
crates/macos/release.sh                   # bản phát hành macOS: target/dist/NVRKey-<phiên bản>.dmg
swift assets/make-icons.swift             # vẽ lại logo và các biểu tượng
```

## Giấy phép

GPL-3.0, xem [`LICENSE`](LICENSE).
