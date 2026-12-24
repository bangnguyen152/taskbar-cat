use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    SetForegroundWindow, TrackPopupMenu, HICON, ICONINFO, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
};

pub const WM_TRAYICON: u32 = WM_APP + 10;

pub const MENU_OPEN_PANEL: u32 = 1001;
pub const MENU_DROP_FISH: u32 = 1002;
pub const MENU_DROP_YARN: u32 = 1003;
pub const MENU_MEETING: u32 = 1004;
pub const MENU_CHECK_UPDATE: u32 = 1005;
pub const MENU_QUIT: u32 = 1006;

pub struct TrayIcon {
    hwnd: HWND,
    hicon: HICON,
    added: bool,
}

impl TrayIcon {
    pub fn new(hwnd: HWND) -> Self {
        let hicon = create_cat_icon();
        let mut tray = Self { hwnd, hicon, added: false };
        tray.restore();
        tray
    }

    /// Adds the icon; also used after Explorer restarts and forgets it.
    pub fn restore(&mut self) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAYICON,
            hIcon: self.hicon,
            ..Default::default()
        };
        let tip: Vec<u16> = "Con Mèo Taskbar (Ctrl+Alt+M để ẩn nhanh)".encode_utf16().collect();
        let n = tip.len().min(nid.szTip.len() - 1);
        nid.szTip[..n].copy_from_slice(&tip[..n]);
        self.added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
    }

    pub fn show_context_menu(&self, meeting_on: bool) -> u32 {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return 0 };
            let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN_PANEL as usize, w!("Mở bảng điều khiển"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, MENU_DROP_FISH as usize, w!("Thả cá"));
            let _ = AppendMenuW(menu, MF_STRING, MENU_DROP_YARN as usize, w!("Thả cuộn len"));
            let meet_flags = if meeting_on { MF_STRING | MF_CHECKED } else { MF_STRING };
            let _ = AppendMenuW(menu, meet_flags, MENU_MEETING as usize, w!("Chế độ Họp (Ctrl+Alt+M)"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, MENU_CHECK_UPDATE as usize, w!("Kiểm tra cập nhật"));
            let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT as usize, w!("Thoát"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_LEFTALIGN,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            cmd.0 as u32
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            if self.added {
                let nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.hwnd,
                    uID: 1,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            if !self.hicon.0.is_null() {
                let _ = DestroyIcon(self.hicon);
            }
        }
    }
}

// Procedurally draw a crisp 32×32 ARGB cat icon (zero external .ico dependency).
fn create_cat_icon() -> HICON {
    const S: i32 = 32;
    let mut pixels = vec![0u32; (S * S) as usize];
    for y in 0..S {
        for x in 0..S {
            let fx = x as f32 - 15.5;
            let fy = y as f32 - 17.5;
            let head = (fx * fx) / (11.5 * 11.5) + (fy * fy) / (10.0 * 10.0) <= 1.0;
            let left_ear = (4..=14).contains(&y) && (5..=13).contains(&x) && (y - 4) >= (10 - x).abs();
            let right_ear = (4..=14).contains(&y) && (18..=26).contains(&x) && (y - 4) >= (x - 21).abs();
            if head || left_ear || right_ear {
                // Warm orange Fluent cat
                pixels[(y * S + x) as usize] = 0xFF_EE_92_40;
            }
        }
    }
    // Eyes
    for &(ex, ey) in &[(11, 16), (20, 16)] {
        for dy in 0..3 {
            for dx in 0..2 {
                pixels[((ey + dy) * S + (ex + dx)) as usize] = 0xFF_11_18_27;
            }
        }
    }
    // Nose
    for dx in -1..=1 {
        pixels[(20 * S + (16 + dx)) as usize] = 0xFF_F4_72_B6;
    }

    let mask = vec![0u8; (S * S / 8) as usize];
    unsafe {
        let color_bmp = CreateBitmap(S, S, 1, 32, Some(pixels.as_ptr() as *const _));
        let mask_bmp = CreateBitmap(S, S, 1, 1, Some(mask.as_ptr() as *const _));
        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let icon = CreateIconIndirect(&info).unwrap_or_default();
        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
        icon
    }
}
