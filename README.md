# NVD Win Installer v20.2 — Cài Windows tự động (by NVD)

Cài lại Windows lên ổ C: ngay từ Windows đang chạy, không cần USB. Giao diện wizard xanh lá/đen Doctor Doom, logo lợn NVD,
luồng cài viết mới bằng Rust theo kiểu "cài Win từ HDD": WinPE chạy từ RAM disk, các ổ khác giữ nguyên.

## 5 bước
1. **Chọn bộ cài** — ISO / WIM / ESD. ISO được mount chỉ đọc, đọc danh sách phiên bản + kiến trúc + gói .NET 3.5.
2. **Tài khoản & thiết lập**
   - *Điền nhanh*: tài khoản quản trị, mật khẩu (trống = không mật khẩu), tên máy. Vùng/bàn phím/múi giờ lấy theo máy này.
   - *File unattend.xml của tôi*: Toolkit kiểm tra (UTF-8/16, ≤512 KB, không DOCTYPE, XML đúng, không Audit mode,
     có tài khoản quản trị, tên máy hợp lệ, không trùng component, Order hợp lệ) rồi bổ sung: lệnh sau cài đặt chạy đầu tiên,
     đăng nhập tự động 1 lần, bỏ qua tài khoản Microsoft + màn hình mạng; bỏ pass windowsPE, bỏ product key,
     đổi kiến trúc cho khớp bản chọn, bỏ lệnh Toolkit cũ. Hiện rõ danh sách thay đổi.
3. **Tối ưu khi cài** — chặn tự mã hoá ổ, gỡ Copilot/Teams/Outlook mới, bỏ OneDrive, tắt Fast Startup, bật .NET 3.5
   (từ sources\sxs, không cần mạng), sao lưu + nạp lại driver (kể cả driver ổ cứng vào WinPE), giữ Wi-Fi, UltraViewer.
4. **Ứng dụng tự cài** — chọn từ 190 ứng dụng của ninite.com. Khi vào Win mới: chờ mạng tối đa 10 phút, tải
   `https://ninite.com/<app>-<app>/ninite.exe` và chạy. Chưa có mạng → tự thử lại ở lần đăng nhập sau.
5. **Kiểm tra & bắt đầu** — chọn nơi chứa file cài tạm (~ bộ cài + 3-4 GB):
   ổ khác đủ chỗ (thư mục `X:\NVDSetup`) → hoặc phân vùng `NVDSETUP` giữ từ lần trước → hoặc tự thu nhỏ C: tạo `NVDSETUP`.
   Chặn khi C: bật BitLocker (có nút tắt), báo khi C: không đủ chỗ / không thu nhỏ được / ISO nằm trên C:.

## Bấm Begin thì
Sao lưu driver + Wi-Fi → chép install.wim/esd, sxs, boot.wim, boot.sdi → nạp `winpeshl.ini` + `nvd-launch.cmd`
(+ driver ổ cứng) vào boot.wim → ghi unattend, script sau cài, chép chính tool → tạo mục khởi động RAM disk
"NVD Cai Windows" chỉ chạy **1 lần** (bootsequence) → đánh dấu ổ C: → khởi động lại.

Trong WinPE (`NVDSetup\nvd-apply.cmd`): tìm đúng ổ C: cũ theo file đánh dấu → diskpart format → DISM Apply-Image
(lỗi thì cho thử lại) → unattend → driver → .NET 3.5 → sửa registry offline (chặn mã hoá, Fast Startup, BypassNRO,
OneDrive) → chép `C:\NVD` → xoá mục khởi động tạm + mục Windows cũ → bcdboot → khởi động lại.
**Lỗi trước bước format (không thấy ổ, thiếu file) → xoá mục tạm, quay về Windows cũ, không mất gì.**

Vào Win mới: `C:\NVD\nvd_postinstall.ps1` tách cửa sổ riêng → tắt mã hoá nếu Windows đã tự bật → gỡ app rác →
Wi-Fi → UltraViewer → Ninite → mở `nvd_toolkit.exe --after-setup` để **giữ / xoá phân vùng tạm** và dọn file tạm.

## Dọn dẹp (nút trên cùng)
Tìm thư mục `NVDSetup` còn sót (đã chuẩn bị chưa cài / dừng giữa chừng / đã xong), mục khởi động "NVD Cai Windows",
file đánh dấu; xoá phân vùng `NVDSETUP` và gộp lại vào C: (nếu nằm ngay sau C:).

## Build
```
rustup target add x86_64-pc-windows-gnu      # + mingw-w64
cargo build --release --target x86_64-pc-windows-gnu
```
Exe: `target/x86_64-pc-windows-gnu/release/nvd_toolkit.exe` (có manifest Run as administrator + icon NVD).

## Không có
Kích hoạt Windows/Office, KMS, bẻ khoá.
