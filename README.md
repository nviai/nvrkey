<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.png">
    <img src="assets/logo-light.png" alt="NVRKey: NVIAI Vietnamese Rust Key" width="420">
  </picture>
</p>

# NVRKey

**NVRKey** (NVIAI Vietnamese Rust Key) là bộ gõ tiếng Việt viết bằng Rust, chuyển thể từ
[OpenKey](https://github.com/tuyenvm/OpenKey), bộ gõ mã nguồn mở của Mai Vũ Tuyên. Bộ máy gõ đã
được chuyển xong và kiểm thử kỹ; ứng dụng macOS đang dùng hằng ngày; ứng dụng Windows và bộ gõ
IBus cho Linux đã viết xong và qua kiểm tra kiểu, nhưng chưa chạy thử trên các hệ điều hành đó.

Phát hành theo giấy phép GPL-3.0 (xem `LICENSE`), vì là sản phẩm phái sinh của OpenKey.

> English summary: see [the table at the end](#english-summary).

## Các crate

| Crate | Nội dung |
|---|---|
| `crates/engine` | Bộ máy gõ chuyển từ OpenKey (`Sources/OpenKey/engine`): kiểu gõ Telex, VNI, Simple Telex 1/2, kiểm tra chính tả và khôi phục phím, gõ nhanh Telex, gõ nhanh phụ âm đầu/cuối, viết hoa đầu câu, tạm tắt; năm bảng mã; gõ tắt và các định dạng tệp của nó; công cụ chuyển mã; nhớ ngôn ngữ theo ứng dụng. Không phụ thuộc thư viện nào. |
| `crates/app` | Phần dùng chung cho mọi hệ điều hành (chuyển từ `OpenKey.mm`): với mỗi phím, cần gửi bao nhiêu phím xoá và chữ gì (kể cả số ký tự của mỗi chữ mà VNI Windows, Unicode tổ hợp và CP 1258 cần), các cách xử lý riêng cho trình duyệt, phím chuyển ngôn ngữ và chuyển mã, nhớ theo ứng dụng, cài đặt và nơi lưu chúng. Được kiểm thử với một ô nhập chữ giả lập. |
| `crates/settings` | Cửa sổ cài đặt (Slint), dùng chung cho mọi hệ điều hành. Ứng dụng chạy nó như một tiến trình riêng (`--settings`); cửa sổ sửa tệp cài đặt và tệp gõ tắt, ứng dụng tự tải lại khi tệp thay đổi. |
| `crates/macos` | Ứng dụng macOS: event tap, biểu tượng trên thanh menu, cài đặt trong `~/Library/Application Support/NVRKey`. |
| `crates/windows` | Ứng dụng Windows: hook bàn phím và chuột cấp thấp, biểu tượng ở khay hệ thống, cài đặt trong `%APPDATA%\NVRKey`. Xem `crates/windows/README.md`. |
| `crates/linux` | Bộ gõ IBus qua D-Bus, cài đặt trong `~/.config/nvrkey`. Xem `crates/linux/README.md`. |

```sh
cargo test --workspace
NVRKEY_BLESS=1 cargo test --test golden   # ghi lại các tệp golden sau một thay đổi có chủ ý
crates/macos/bundle.sh                    # build target/release/NVRKey.app
crates/macos/release.sh                   # bản phát hành macOS: target/dist/NVRKey-<phiên bản>.dmg
swift assets/make-icons.swift             # vẽ lại logo và các biểu tượng trong assets/
```

Hướng dẫn build và chạy thử từng bước cho các hệ điều hành chưa thử:
[`docs/build-windows.md`](docs/build-windows.md), [`docs/build-linux.md`](docs/build-linux.md).

## macOS

Build bằng `crates/macos/bundle.sh`, chép `target/release/NVRKey.app` vào `/Applications`, mở
lên rồi cho phép trong System Settings → Privacy & Security → Accessibility (ứng dụng chạy ngay
khi được cho phép). Thoát OpenKey hay bộ gõ khác trước, vì hai bộ gõ cùng chạy sẽ biến đổi phím
hai lần. `bundle.sh` ký bằng chứng chỉ "Apple Development" đầu tiên trong keychain (hoặc
`SIGN_IDENTITY`), nhờ vậy quyền Accessibility còn nguyên sau mỗi lần build lại; không có chứng
chỉ thì ứng dụng được ký ad hoc và macOS hỏi lại quyền sau mỗi lần build.

Thanh menu hiện V (tiếng Việt) hoặc E (tiếng Anh). Menu có kiểu gõ, bảng mã, tuỳ chọn, phím
chuyển ngôn ngữ và phím chuyển mã nhanh, chuyển mã clipboard, khởi động cùng máy (macOS 13 trở
lên), và cửa sổ cài đặt (⌘ ,), nơi sửa cả gõ tắt. Cài đặt là các tệp văn bản trong
`~/Library/Application Support/NVRKey` (`settings.txt`, `macros.txt` theo định dạng xuất của
OpenKey); sửa tay cũng được, ứng dụng tự tải lại trong vòng một giây. Lần đầu chạy, thư mục
cũ `OpenKey-rs` được chuyển sang tên mới.

**Phát hành cho máy khác.** `crates/macos/release.sh` build bản universal (Apple silicon và
Intel, macOS 11 trở lên), ký bằng chứng chỉ "Developer ID Application" trong keychain với
hardened runtime, gửi Apple notarize, staple, rồi đóng gói thành
`target/dist/NVRKey-<phiên bản>.dmg`. Lần đầu cần lưu thông tin notarize vào keychain:
`xcrun notarytool store-credentials NVRKey --apple-id <apple id> --team-id <team id>` (mật khẩu
là app-specific password tạo ở appleid.apple.com). Trên máy khác: mở DMG, kéo NVRKey vào
Applications, mở lên và cấp quyền Accessibility.

**Nhập an toàn (Secure Input).** Khi một ô mật khẩu, tuỳ chọn "Secure Keyboard Entry" của
Terminal hay màn hình đăng nhập bị kẹt đang giữ chế độ này, macOS không gửi phím cho bộ gõ nào.
Thanh menu khi đó hiện 🔒, menu ghi tên tiến trình đang giữ và cách gỡ. Tệp `nvrkey.log` trong
cùng thư mục ghi lại các thay đổi trạng thái (không bao giờ ghi phím đã gõ), và
`NVRKey.app/Contents/MacOS/NVRKey --diagnose` in ra những gì ứng dụng thấy.

## Độ trung thành với OpenKey

`engine/src/engine.rs` đi theo `Engine.cpp` từng hàm một, kể cả các biến vòng lặp dùng chung,
bộ đếm byte bị tràn vòng và bộ đệm không bao giờ được xoá, để trả lời mọi sự kiện giống hệt
OpenKey. Bên trong nó dùng mã phím của macOS, vì vài quy tắc của OpenKey phụ thuộc vào giá trị
số của chúng.

Trong lúc chuyển đổi, bộ máy C++ của OpenKey (commit `89c2fd3`) được biên dịch vào bộ test làm
chuẩn đối chiếu, và các bản sửa lỗi bên dưới có thể tắt đi. Khi tắt chúng, bộ máy Rust cho kết
quả giống bộ máy C++ sau mọi sự kiện: trên mọi âm tiết tiếng Việt (72.678 âm tiết, gõ theo ba
cách), 235.974 từ của `testdata/web2`, 300.000 chuỗi phím, cú bấm chuột và thay đổi cài đặt
ngẫu nhiên, và 5.000 từ dài hơn bộ đệm của bộ máy; công cụ chuyển mã và các tệp gõ tắt cũng
khớp. Sau đó từng bản sửa được xem xét trên mọi trường hợp mà nó làm thay đổi.

Bộ máy C++ và các công tắc đã được gỡ bỏ. Còn lại `crates/engine/tests/golden.rs`: kết quả của
bộ máy đã sửa trên các tập dữ liệu đó, ghi trong `testdata/golden/`, mỗi trường hợp một dòng
(chuỗi gõ → chữ trên màn hình, kèm một mã băm của mọi câu trả lời của bộ máy).

## Các lỗi của OpenKey đã sửa

| Lỗi | OpenKey | Đã sửa |
|---|---|---|
| Khôi phục từ tiếng Anh | Một phím dấu gõ lại sau đó trong từ sẽ huỷ dấu, và OpenKey quên mất phím đó, nên khi khôi phục từ sai chính tả thì mất một chữ: `tests` → `tets`. | Khi phím huỷ dấu đã xuất hiện trước trong từ nhưng không liền trước (vô tình) và từ không phải tiếng Việt, mọi phím đã gõ đều được khôi phục. Gõ đôi phím liền nhau là huỷ dấu kiểu Telex có chủ ý, ở cuối hay giữa từ, nên chữ đã hiện ra được giữ nguyên: `ass` → `as`, `passs` → `pass`, `serrver` → `server`, `lisst` → `list`. Chữ đôi tiếng Anh gõ như OpenKey: `cofffee` → `coffee`. |
| Phím gõ tắt | Phím gõ tắt bị cập nhật lệch một chữ sau mỗi biến đổi (vượt ra ngoài bộ đệm với từ 32 phím), và không được cập nhật sau gõ nhanh Telex hay phím xoá làm dời dấu. Trên macOS ô nhớ cũ đọc ra `a`, nên `w` (ư), `[` (ơ) hay `]` (ư) rồi dấu cách sẽ bung gõ tắt tên `a` hoặc `e`. | Phím gõ tắt luôn theo đúng từ. |
| Dấu của iê/yê | Quy tắc đặt dấu "iê/yê" kiểm tra các bit trong mã phím của chữ tiếp theo thay vì kiểm tra đó có phải ê không, nên kết quả phụ thuộc mã phím của từng hệ điều hành. | Kiểm tra đúng chữ ê. |
| Bấm chuột | Bấm chuột kết thúc từ và có thể trả về lệnh khôi phục mà ứng dụng bỏ qua (con trỏ đã dời), để lại từ cũ trong bộ máy: phím gõ tiếp ở chỗ khác bị gắn vào từ cũ. | Bấm chuột bắt đầu một từ mới. |
| Chuyển mã, chữ hoa/thường | Chuyển hết sang chữ thường nếu không chọn tuỳ chọn chữ hoa/thường nào; bỏ dấu cũng chuyển sang chữ thường. | Giữ nguyên chữ hoa/thường. |
| Chuyển mã, chữ cuối | Khi chuyển sang VNI Windows hay CP 1258, chữ hai byte ở cuối đoạn bị ghi thành một ký tự sai, và ứng dụng bị treo khi ký tự đó là một nửa cặp UTF-16 (`aỸ` sang CP 1258). | Mã hoá như mọi chữ khác. |
| Chuyển mã, TCVN3 | Chữ hoa có dấu của TCVN3 dùng chung mã với chữ thường; đọc vào lại ra chữ hoa. | Ra chữ thường (trường hợp thường gặp). |
| Xoá lùi, CP 1258 | Chữ có dấu chiếm hai ký tự, nhưng OpenKey chỉ tính điều này cho VNI Windows và Unicode tổ hợp: một lần xoá chỉ xoá nửa chữ. | Tính cả cho CP 1258. |
| Xoá lùi, dấu cách | Bộ máy giữ lại câu trả lời "loại phím" của phím trước cho dấu cách, nên sau một lần xoá, ứng dụng OpenKey coi dấu cách là một lần xoá nữa và, với VNI Windows, xoá mất nửa chữ trước đó. | Dấu cách tính là một ký tự. |
| Phím bị khôi phục | Khi một từ được khôi phục, phím kết thúc từ được gõ ra cùng từ nhưng không được đếm, nên các lần xoá sau đó trong VNI Windows xoá sai số ký tự. | Được đếm. |
| `w`, `[`, `]` đứng riêng | Ở đầu từ, đọc ô nhớ nằm trước bộ đệm (hành vi không xác định trong C++). | Kiểm tra từ không rỗng trước. |

Kết quả: không âm tiết nào trong 72.678 âm tiết tiếng Việt bị thay đổi. Trong 235.974 từ của
`testdata/web2`, OpenKey giữ nguyên 96,63% và bộ máy đã sửa giữ nguyên 98,69%; mỗi từ trong
4.883 từ thay đổi giờ đều ra đúng như đã gõ. Chuyển Unicode sang bất kỳ bảng mã nào rồi chuyển
ngược lại đều được văn bản ban đầu trong 100% trường hợp (OpenKey: 3%).

Chưa xử lý, vì đó là bản chất của Telex chứ không phải lỗi: từ tiếng Anh đồng thời là âm tiết
tiếng Việt (`test` → `tét`, `mix` → `mĩ`), và phím lặp ở cuối từ (`pass` → `pas`). Muốn phân
biệt các trường hợp này cần một từ điển tiếng Anh.

## Khác biệt có chủ ý

- `Macros::set_code_table` mã hoá lại cả tên gõ tắt lẫn nội dung (`onTableCodeChange` của
  OpenKey chỉ mã hoá lại nội dung, nên gõ tắt có chữ tiếng Việt không khớp nữa).
- `SmartSwitch` không có bộ nhớ đệm tra cứu (bộ nhớ đệm của OpenKey có thể cũ đi sau khi tải
  lại bảng).

## English summary

| | |
|---|---|
| **What** | NVRKey (NVIAI Vietnamese Rust Key): a Vietnamese input method written in Rust, ported from [OpenKey](https://github.com/tuyenvm/OpenKey) by Tuyen Mai. |
| **Input methods** | Telex, VNI, Simple Telex 1 and 2; spell checking with restoring of English words; quick Telex and quick consonants; macros; per-app language memory. |
| **Code tables** | Unicode, TCVN3 (ABC), VNI Windows, Unicode compound, CP 1258; clipboard conversion between them. |
| **macOS** | Menu bar app (event tap). In daily use. Build: `crates/macos/bundle.sh`. Data: `~/Library/Application Support/NVRKey`. |
| **Windows** | Tray app (low-level hooks). Written and type-checked, not yet run. Guide: [`docs/build-windows.md`](docs/build-windows.md). |
| **Linux** | IBus engine (D-Bus). Written and type-checked, not yet run. Guide: [`docs/build-linux.md`](docs/build-linux.md). |
| **Settings** | Shared Slint settings window; plain text settings and macro files, reloaded when they change. |
| **Faithfulness** | Checked event by event against OpenKey's C++ engine while porting; now covered by golden tests (`crates/engine/tests/golden.rs`). |
| **Fixed OpenKey bugs** | 11, listed above (English-word restore, macro key, iê/yê tone rule, mouse clicks, converter case and last letter, TCVN3 capitals, CP 1258 and space backspace counts, restored key count, standalone `w`/`[`/`]`). |
| **Tests** | `cargo test --workspace`; re-record golden files with `NVRKEY_BLESS=1 cargo test --test golden`. |
| **License** | GPL-3.0, as a derivative of OpenKey. |
