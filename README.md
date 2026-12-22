# Con Mèo Taskbar (`taskbar-cat`)

[![Release](https://img.shields.io/github/v/release/bangnguyen152/taskbar-cat?color=f59e0b&label=Phiên%20bản)](https://github.com/bangnguyen152/taskbar-cat/releases/latest)
![Windows 11](https://img.shields.io/badge/Windows%2011-Win32%20%2B%20Direct2D-0078D4)
![Rust](https://img.shields.io/badge/Rust-Portable%20.exe-ea580c)
![No UAC](https://img.shields.io/badge/Quyền%20Admin-Không%20cần%20UAC-30d158)

Ứng dụng mèo chạy trên thanh **Taskbar Windows 11** viết thuần bằng **Rust + Win32 + Direct2D/DirectWrite** — 1 file portable `.exe` duy nhất (nhúng sẵn bộ font **Google Sans** & **JetBrains Mono** tiếng Việt), không cần cài đặt, không cần quyền Admin, hỗ trợ **DPI 100–200%**, **đa màn hình**, và **tự ẩn taskbar**.

<p align="center">
  <img src="docs/images/hero-banner.png" alt="Con Mèo Taskbar — Giao diện chính trên Windows 11" width="100%" />
</p>

## Bảng điều khiển 3 tab (Nền động Aurora & Font Google Sans)

<p align="center">
  <img src="docs/images/panel-tabs.png" alt="Bảng điều khiển 3 tab: Điều khiển, Chọn mèo (15 loại), Nhắc việc" width="100%" />
</p>

- **15 loại mèo trong 1 app**, mỗi loại **5 màu lông**, nuôi đồng thời **1–3 bé** với **5 hành động gặp nhau** ngẫu nhiên (~40% xác suất: *chào~, đập tay, cọ má, rượt đuổi, ngủ cùng*).
- **Giao diện 3 tab** sắc nét với font **Google Sans** + đồng hồ **JetBrains Mono** và **hiệu ứng nền aurora chuyển động mượt** (tự dừng khi đóng panel hoặc bật *Tắt chuyển động*).

## 4 mùa & 6 ngày lễ Việt Nam (Âm lịch offline 2025–2035)

<p align="center">
  <img src="docs/images/seasons-holidays.png" alt="4 mùa và 6 ngày lễ Việt Nam trên thanh Taskbar" width="100%" />
</p>

- Tự động đổi **hiệu ứng thời tiết** (tuyết rơi, hoa mai/đào, lá thu, bụi nắng), **nền đất ở đáy taskbar**, **trang trí ngôi nhà mèo**, và **phụ kiện đeo khít 15/15 mẫu mèo** theo mùa & lễ hội Việt Nam (*Tết Nguyên Đán, Valentine, Trung Thu, Halloween, Giáng Sinh, Lễ lớn VN*) — tra Âm lịch hoàn toàn offline.

## Tương tác trực quan trên Taskbar & Ngôi nhà mèo

<p align="center">
  <img src="docs/images/taskbar-interactions.png" alt="Ngôi nhà kéo-thả, chạy xuyên app, ngủ ban đêm zZz và bong bóng nhắc việc" width="100%" />
</p>

- **Ngôi nhà tai mèo trên taskbar**:
  - Mặc định đặt ngay **cạnh bên trái nút Windows Start**.
  - **Bấm nhanh** vào ngôi nhà để mở/đóng bảng điều khiển (ngay phía trên ngôi nhà); **bấm ra bất kỳ chỗ nào bên ngoài** hoặc **`Esc`** để tự đóng.
  - **Giữ & kéo-thả** ngôi nhà sang trái/phải đến vị trí bất kỳ (tự lưu trong `config.json`, tự hút nam châm khi kéo về gần nút Start); **bấm chuột giữa** vào nhà để đặt lại cạnh nút Start.
- **Chuyển động mượt & chống nháy taskbar**:
  - Quét vùng trống thật bằng **UI Automation** trên luồng nền (khởi động tức thì `< 20ms`), chạy mượt với high-resolution waitable timer **60 FPS** (có chế độ tiết kiệm **30 FPS**).
  - Xuyên mượt qua cụm app ở giữa (làm mờ nhẹ khi đi sau icon), tự thoát khe trống hẹp `< 48px`.
  - Bấm vào mèo nhảy 1 nhịp gọn trong taskbar; chuột giữa thả **cá**, **cuộn len** (tự bật ngược khi chạm vật cản), hoặc **đồ lễ**.
  - Bấm vào app hay thanh taskbar **không bị nháy đè** (overlay gắn owner trực tiếp vào `Shell_TrayWnd`).
- **Nhắc việc & Tiện ích hệ thống** (100% offline):
  - **Đồng hồ đếm ngược tùy chỉnh** (`HH:MM:SS`, giờ + phút, nút nhanh `5p / 15p / 30p / 1h`), **Nghỉ mắt 20-20-20**, và **lịch nhắc giờ** (cần gạt bật/tắt, lặp *Hàng ngày / 1 lần*, nút **Đã xong** & **+5 phút**).
  - **3 âm báo tổng hợp WAV** thuần Rust: *Chuông nhẹ*, *Tiếng mèo meo~*, *Chuông báo thức*.
  - **Ngủ ban đêm** (`22:00–06:00`) có chữ **`zZ`** bay nhẹ trên đầu mèo; phím tắt toàn cục **`Ctrl + Alt + M`** ẩn nhanh (*Chế độ Họp*, CPU về 0%).
  - **Tự mở cùng Windows** qua `HKCU\...\Run` (**không UAC**).
  - **Cập nhật online 1 chạm** từ GitHub Releases qua **HTTPS + đối chiếu SHA-256**, thay file nguyên tử có rollback và tự khởi động lại sạch sẽ.

## Tải & chạy nhanh
1. Tải `taskbar-cat.exe` tại trang [Releases mới nhất](https://github.com/bangnguyen152/taskbar-cat/releases/latest).
2. Đặt ở bất kỳ thư mục nào và mở trực tiếp (cài đặt lưu gọn trong `config.json` cạnh `.exe`, hoặc tự dự phòng sang `%AppData%\TaskbarCat\config.json` nếu thư mục chỉ đọc).
3. Bấm vào **ngôi nhà mèo** cạnh nút Windows (hoặc biểu tượng mèo ở khay hệ thống) để mở bảng điều khiển.
4. Khi có bản mới trên GitHub Releases, bấm nút **`↻`** ở góc trên phải bảng để tự tải, kiểm tra SHA-256 và tự khởi động lại lên bản mới.

## Tự biên dịch từ mã nguồn
Yêu cầu: Rust MSVC toolchain + Visual Studio 2022 Build Tools (Windows 10/11 SDK).

```powershell
cargo test
cargo build --release
```

File đầu ra: `target\release\taskbar-cat.exe` (đã bật `opt-level = "z"`, `lto = true`, `strip = true`, nhúng sẵn font **Google Sans** & **JetBrains Mono** tiếng Việt).

## Quyền riêng tư & bảo mật
- Không thu thập dữ liệu, không telemetry, không gọi API bên thứ ba.
- Kết nối mạng duy nhất là **HTTPS GET** tới GitHub Releases khi bạn chủ động bấm nút kiểm tra cập nhật **`↻`**.
- Mọi bản cập nhật đều bị từ chối nếu không phải HTTPS hoặc mã băm **SHA-256** không khớp `manifest.json`.
