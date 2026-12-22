# Con Mèo Taskbar (`taskbar-cat`)

Ứng dụng mèo chạy trên thanh **Taskbar Windows 11** viết thuần bằng **Rust + Win32 + Direct2D/DirectWrite** — siêu nhẹ (~1 MB portable `.exe`), không cần cài đặt, không cần quyền Admin, hỗ trợ **DPI 100–200%**, **đa màn hình**, và **tự ẩn taskbar**.

## Tính năng chính
- **15 loại mèo trong 1 app**, mỗi loại **5 màu lông**, nuôi đồng thời **1–3 bé** với hành động gặp nhau ngẫu nhiên (5 kiểu, ~40%).
- **Chuyển động mượt xuyên suốt taskbar**:
  - Quét vùng trống thật trên Windows 11 bằng **UI Automation** (luồng nền, mở app tức thì `< 20ms`).
  - Xuyên mượt qua cụm app ở giữa (tự làm mờ nhẹ khi đi sau icon).
  - Bấm vào mèo nhảy 1 nhịp gọn trong taskbar (không cộng dồn, không biến mất).
  - Chuột giữa để thả **cá**, **cuộn len** (tự bật ngược khi chạm vật cản), hoặc **đồ lễ**.
  - Bấm vào app hay bất kỳ đâu trên taskbar không bị nháy đè (overlay gắn owner trực tiếp vào `Shell_TrayWnd`).
- **4 mùa & 6 ngày lễ Việt Nam** (tự tra Âm lịch offline **2025–2035**, không cần mạng):
  - Tuyết rơi / cánh hoa / lá vàng / bụi nắng + **nền đất** theo mùa & lễ hội ở đáy taskbar (đã bỏ dải mây phía trên cho thoáng mắt).
  - Phụ kiện đeo khít đúng tỉ lệ từng mẫu mèo (**15/15 rig riêng**), tự ẩn mũ phù thủy gốc của mẫu *Cổ Tích* khi đội mũ mùa/lễ.
- **Nhắc việc & Hẹn giờ** (100% offline):
  - **Đồng hồ đếm ngược tùy chỉnh** (`HH:MM:SS`, giờ + phút, nút nhanh `5p / 15p / 30p / 1h`, thanh tiến trình).
  - **Nghỉ mắt 20-20-20**.
  - **Lịch nhắc giờ** với **cần gạt bật/tắt**, lặp *Hàng ngày / 1 lần*, nút **Đã xong** và **+5 phút**.
  - **3 âm báo tổng hợp WAV** thuần Rust: *Chuông nhẹ*, *Tiếng mèo meo~*, *Chuông báo thức*.
- **Tiện ích hệ thống**:
  - Phím tắt toàn cục **`Ctrl + Alt + M`** ẩn/hiện nhanh (*Chế độ Họp*, CPU về 0%).
  - Tự ẩn khi chạy toàn màn hình / trình chiếu; phản ứng CPU cao & ngủ ban đêm.
  - **Tự mở cùng Windows** qua `HKCU\...\Run` (**không UAC**).
  - **Cập nhật online 1 chạm** từ GitHub Releases qua **HTTPS + đối chiếu SHA-256**, thay file nguyên tử kèm rollback an toàn.

## Tải & chạy nhanh
1. Tải `taskbar-cat.exe` tại trang [Releases mới nhất](https://github.com/bangnguyen152/taskbar-cat/releases/latest).
2. Đặt ở bất kỳ thư mục nào và mở trực tiếp (cài đặt lưu gọn trong `config.json` cạnh `.exe`, hoặc tự dự phòng sang `%AppData%\TaskbarCat\config.json` nếu thư mục chỉ đọc).
3. Bấm biểu tượng mèo ở khay hệ thống (góc phải dưới) để mở bảng điều khiển.
4. Khi có bản mới trên GitHub Releases, bấm nút **`↻`** ở góc trên phải bảng để tự tải & cập nhật.

## Tự biên dịch từ mã nguồn
Yêu cầu: Rust MSVC toolchain + Visual Studio 2022 Build Tools (Windows 10/11 SDK).

```powershell
cargo test
cargo build --release
```

File đầu ra: `target\release\taskbar-cat.exe` (đã bật `opt-level = "z"`, `lto = true`, `strip = true`, nhúng sẵn font **JetBrains Mono** tiếng Việt).

## Quyền riêng tư & bảo mật
- Không thu thập dữ liệu, không telemetry, không gọi API bên thứ ba.
- Kết nối mạng duy nhất là **HTTPS GET** tới GitHub Releases khi bạn chủ động bấm nút kiểm tra cập nhật **`↻`**.
- Mọi bản cập nhật đều bị từ chối nếu không phải HTTPS hoặc mã băm **SHA-256** không khớp `manifest.json`.
