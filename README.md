# NVD Win Installer v20.2 — Cài Windows tự động (by NVD)

Cài lại Windows lên ổ C: ngay từ Windows đang chạy, không cần USB. Các ổ D/E/F giữ nguyên.
WinPE chạy từ RAM disk, giao diện xanh lá/đen Doctor Doom, logo lợn NVD, viết bằng Rust.

![Màn hình cài đặt trong WinPE](docs/winpe.jpg)

## Tính năng chính

- Cài từ ISO / WIM / ESD, chọn phiên bản Windows ngay trong tool
- Điền nhanh tài khoản quản trị, tên máy; hoặc dùng file `unattend.xml` riêng (tool kiểm tra và bổ sung tự động)
- Sao lưu + nạp lại driver và Wi-Fi của máy cũ
- Tối ưu sẵn khi cài: chặn tự mã hoá ổ, gỡ Copilot/Teams/Outlook mới/OneDrive, tắt Fast Startup, bật .NET 3.5 offline
- Tự cài ứng dụng sau khi vào Windows mới: 190 ứng dụng Ninite + EVKey, UniKey, Zalo PC
- UltraViewer tự bật, tự chạy cùng Windows; gửi ID + mật khẩu cố định về Telegram qua bot của riêng bạn
- Màn hình WinPE có giao diện đồ hoạ, hiện tiến trình 6 bước và phần trăm giải nén
- Sập nguồn giữa chừng trong WinPE: bật lại máy tự cài tiếp, quá 3 lần lỗi thì dừng báo lỗi
- Cài xong tự dọn file tạm, log và phân vùng tạm

## Cách dùng

1. **Chọn bộ cài** — ISO / WIM / ESD. ISO được mount chỉ đọc, tool đọc danh sách phiên bản + kiến trúc + gói .NET 3.5.
2. **Tài khoản & thiết lập**
   - *Điền nhanh*: tài khoản quản trị, mật khẩu (trống = không mật khẩu), tên máy. Vùng/bàn phím/múi giờ lấy theo máy hiện tại.
   - *File unattend.xml của tôi*: tool kiểm tra file rồi bổ sung lệnh sau cài đặt, đăng nhập tự động 1 lần,
     bỏ qua tài khoản Microsoft + màn hình mạng; hiện rõ danh sách thay đổi trước khi cài.
3. **Tối ưu khi cài** — tick các mục tối ưu, sao lưu driver/Wi-Fi, UltraViewer.
   Muốn nhận ID UltraViewer qua Telegram: nhập Bot Token + Chat ID của bot của bạn,
   và mật khẩu cố định UltraViewer (đặt trước 1 lần bằng biểu tượng chìa khoá vàng trong UltraViewer,
   hoặc dán mã băm 32 ký tự lấy từ registry `HKLM\SOFTWARE\WOW6432Node\UltraViewer` giá trị `custompassword`).
4. **Ứng dụng tự cài** — EVKey/UniKey/Zalo PC và danh sách Ninite. Vào Windows mới tool chờ mạng tối đa 10 phút rồi tự cài,
   chưa có mạng sẽ thử lại ở lần đăng nhập sau.
5. **Kiểm tra & bắt đầu** — chọn nơi chứa file cài tạm (khoảng dung lượng bộ cài + 3–4 GB):
   ổ khác đủ chỗ, phân vùng `NVDSETUP` có sẵn, hoặc tự thu nhỏ C: tạo phân vùng tạm.
   Tool chặn khi C: bật BitLocker và báo rõ khi không đủ điều kiện.

Bấm **Bắt đầu**: tool sao lưu driver + Wi-Fi, chép file cài, tạo mục khởi động WinPE chạy 1 lần rồi khởi động lại.
Trong WinPE: format đúng ổ C: cũ → DISM giải nén Windows → unattend → driver → .NET 3.5 → tối ưu offline → tạo khởi động → vào Windows mới.
Lỗi trước bước format thì quay về Windows cũ, không mất dữ liệu.

Vào Windows mới, phần hoàn tất tự chạy: gỡ app rác, nạp Wi-Fi, bật UltraViewer, gửi ID về Telegram,
cài ứng dụng đã chọn, rồi tự dọn sạch file tạm.

## Dọn dẹp

Nút dọn dẹp ở màn hình chính tìm thư mục `NVDSetup` còn sót, mục khởi động tạm và phân vùng `NVDSETUP` để xoá/gộp lại vào C:.

## Build từ mã nguồn

```
rustup target add x86_64-pc-windows-gnu      # cần thêm mingw-w64
cargo build --release --target x86_64-pc-windows-gnu
```

Exe nằm ở `target/x86_64-pc-windows-gnu/release/nvd_toolkit.exe`, chạy quyền quản trị.

## Lưu ý

- Chỉ format ổ C:, không đụng các ổ còn lại. Dữ liệu cá nhân trên C: không được sao lưu, tự chép sang ổ khác trước khi cài.
- Không có kích hoạt Windows/Office, KMS hay bẻ khoá.
