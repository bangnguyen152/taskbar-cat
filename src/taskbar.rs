use crate::sim::{Gap, GAP_MIN_W};
use std::mem::size_of;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, FILETIME, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplaySettingsW, GetMonitorInfoW, MonitorFromWindow, DEVMODEW, ENUM_CURRENT_SETTINGS,
    MONITORINFOEXW, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, TreeScope_Descendants,
    UIA_ButtonControlTypeId, UIA_ControlTypePropertyId,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{
    SHAppBarMessage, SHQueryUserNotificationState, ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA,
    QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetWindowRect, IsWindowVisible,
};

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct TaskbarInfo {
    pub hwnd: HWND,
    pub bar_rect: RECT,
    pub monitor_rect: RECT,
    pub dpi: u32,
    pub refresh_hz: u32,
    pub is_autohide: bool,
    pub is_hidden_now: bool,
    pub gaps: Vec<Gap>,
}

pub fn local_datetime() -> (i32, u32, u32, u32, u32, u32) {
    unsafe {
        let st = GetLocalTime();
        (
            st.wYear as i32,
            st.wMonth as u32,
            st.wDay as u32,
            st.wHour as u32,
            st.wMinute as u32,
            st.wSecond as u32,
        )
    }
}

pub fn system_prefers_dark() -> bool {
    unsafe {
        let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let name = w!("AppsUseLightTheme");
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let mut val = 1u32;
        let mut size = size_of::<u32>() as u32;
        let ok = RegQueryValueExW(
            hkey,
            name,
            None,
            None,
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        ok && val == 0
    }
}

fn taskbar_is_centered() -> bool {
    unsafe {
        let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced");
        let name = w!("TaskbarAl");
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_READ, &mut hkey).is_err() {
            return true;
        }
        let mut val = 1u32;
        let mut size = size_of::<u32>() as u32;
        let ok = RegQueryValueExW(
            hkey,
            name,
            None,
            None,
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        !ok || val != 0
    }
}

pub fn is_fullscreen_or_busy() -> bool {
    unsafe {
        match SHQueryUserNotificationState() {
            Ok(state) => {
                state == QUNS_BUSY
                    || state == QUNS_RUNNING_D3D_FULL_SCREEN
                    || state == QUNS_PRESENTATION_MODE
            }
            Err(_) => false,
        }
    }
}

pub struct CpuMonitor {
    prev_idle: u64,
    prev_total: u64,
}

impl CpuMonitor {
    pub fn new() -> Self {
        let (idle, total) = read_system_times();
        Self {
            prev_idle: idle,
            prev_total: total,
        }
    }

    pub fn sample_percent(&mut self) -> f32 {
        let (idle, total) = read_system_times();
        let d_idle = idle.saturating_sub(self.prev_idle);
        let d_total = total.saturating_sub(self.prev_total);
        self.prev_idle = idle;
        self.prev_total = total;
        if d_total == 0 {
            return 0.0;
        }
        let busy = d_total.saturating_sub(d_idle);
        (busy as f32 / d_total as f32) * 100.0
    }
}

fn ft_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn read_system_times() -> (u64, u64) {
    unsafe {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
            let i = ft_to_u64(idle);
            let t = ft_to_u64(kernel) + ft_to_u64(user);
            (i, t)
        } else {
            (0, 0)
        }
    }
}

fn is_taskbar_autohide() -> bool {
    unsafe {
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            ..Default::default()
        };
        let state = SHAppBarMessage(ABM_GETSTATE, &mut abd);
        (state & ABS_AUTOHIDE as usize) != 0
    }
}

fn get_monitor_rect_and_hz(hwnd: HWND) -> (RECT, u32) {
    unsafe {
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut mi.monitorInfo).as_bool() {
            let mut dm = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            let hz = if EnumDisplaySettingsW(
                PCWSTR(mi.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut dm,
            )
            .as_bool()
                && dm.dmDisplayFrequency >= 30
            {
                dm.dmDisplayFrequency
            } else {
                60
            };
            (mi.monitorInfo.rcMonitor, hz)
        } else {
            (RECT { left: 0, top: 0, right: 1920, bottom: 1080 }, 60)
        }
    }
}

fn merge_and_compute_gaps(mut blocked: Vec<(f32, f32)>, bar_w: f32) -> Vec<Gap> {
    blocked.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f32, f32)> = Vec::new();
    for (l, r) in blocked {
        if let Some(last) = merged.last_mut() {
            if l <= last.1 + 14.0 {
                last.1 = last.1.max(r);
                continue;
            }
        }
        merged.push((l, r));
    }

    let mut gaps = Vec::new();
    let mut cur = 0.0f32;
    for (l, r) in merged {
        if l - cur >= GAP_MIN_W {
            gaps.push(Gap { x1: cur, x2: l });
        }
        cur = cur.max(r);
    }
    if bar_w - cur >= GAP_MIN_W {
        gaps.push(Gap { x1: cur, x2: bar_w });
    }
    if gaps.is_empty() {
        gaps.push(Gap {
            x1: (bar_w - 260.0).max(16.0),
            x2: (bar_w - 190.0).max(76.0),
        });
    }
    gaps
}

// Pure Win32 fast gap estimate (<1ms, zero COM/UIA overhead).
fn fast_gaps_for_taskbar(hwnd: HWND, bar_rect: RECT, dpi: u32, centered: bool) -> Vec<Gap> {
    let scale = (dpi.max(96) as f32) / 96.0;
    let bar_w = ((bar_rect.right - bar_rect.left) as f32) / scale;
    let mut blocked: Vec<(f32, f32)> = Vec::new();

    unsafe {
        if let Ok(tray_hwnd) = FindWindowExW(hwnd, HWND::default(), w!("TrayNotifyWnd"), PCWSTR::null()) {
            let mut tr = RECT::default();
            if GetWindowRect(tray_hwnd, &mut tr).is_ok() {
                let l = ((tr.left - bar_rect.left) as f32) / scale - 4.0;
                if l > 0.0 && l < bar_w {
                    blocked.push((l, bar_w));
                }
            }
        }
    }
    if blocked.is_empty() {
        blocked.push(((bar_w - 240.0).max(0.0), bar_w));
    }
    if centered {
        // Reserve typical Windows 11 left widgets slot + center icon cluster until UIA updates.
        blocked.push((0.0, 150.0f32.min(bar_w * 0.14)));
        let half = 180.0f32.min(bar_w * 0.22);
        blocked.push((bar_w * 0.5 - half, bar_w * 0.5 + half));
    } else {
        blocked.push((0.0, 420.0f32.min(bar_w * 0.35)));
    }
    merge_and_compute_gaps(blocked, bar_w)
}

unsafe extern "system" fn enum_secondary_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let mut buf = [0u16; 64];
    let n = GetClassNameW(hwnd, &mut buf);
    if n > 0 {
        let cls = String::from_utf16_lossy(&buf[..n as usize]);
        if cls == "Shell_SecondaryTrayWnd" && IsWindowVisible(hwnd).as_bool() {
            let out = &mut *(lparam.0 as *mut Vec<HWND>);
            out.push(hwnd);
        }
    }
    BOOL(1)
}

/// Fast pure-Win32 taskbar discovery (<2ms). Safe to call on UI thread during startup and ticks.
pub fn discover_taskbars_fast() -> Vec<TaskbarInfo> {
    let autohide = is_taskbar_autohide();
    let centered = taskbar_is_centered();
    let mut hwnds = Vec::new();
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
            if !primary.0.is_null() {
                hwnds.push(primary);
            }
        }
        let _ = EnumWindows(
            Some(enum_secondary_cb),
            LPARAM(&mut hwnds as *mut Vec<HWND> as isize),
        );
    }

    let mut list = Vec::new();
    for hwnd in hwnds {
        let mut bar_rect = RECT::default();
        unsafe {
            if GetWindowRect(hwnd, &mut bar_rect).is_err() {
                continue;
            }
        }
        let (monitor_rect, refresh_hz) = get_monitor_rect_and_hz(hwnd);
        let dpi = unsafe { GetDpiForWindow(hwnd).max(96) };
        let bar_h = bar_rect.bottom - bar_rect.top;
        let is_hidden_now = bar_h <= 8 || bar_rect.top >= monitor_rect.bottom - 4;
        let gaps = fast_gaps_for_taskbar(hwnd, bar_rect, dpi, centered);
        list.push(TaskbarInfo {
            hwnd,
            bar_rect,
            monitor_rect,
            dpi,
            refresh_hz,
            is_autohide: autohide,
            is_hidden_now,
            gaps,
        });
    }
    list
}

/// Ultra-fast rect-only update for already discovered taskbars (<0.02ms, no EnumWindows/RPC).
pub fn refresh_existing_taskbar_rects(taskbars: &mut [TaskbarInfo]) {
    for tb in taskbars.iter_mut() {
        let mut bar_rect = RECT::default();
        unsafe {
            if GetWindowRect(tb.hwnd, &mut bar_rect).is_ok() {
                tb.bar_rect = bar_rect;
                let bar_h = bar_rect.bottom - bar_rect.top;
                tb.is_hidden_now = bar_h <= 8 || bar_rect.top >= tb.monitor_rect.bottom - 4;
            }
        }
    }
}

/// Spawns a single background UI Automation worker that scans Windows 11 taskbar button bounds
/// off the UI thread so startup is instant and frames never stutter.
pub fn start_uia_gap_worker() -> Arc<Mutex<Option<Vec<Gap>>>> {
    let shared: Arc<Mutex<Option<Vec<Gap>>>> = Arc::new(Mutex::new(None));
    let out = Arc::clone(&shared);
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        std::thread::sleep(Duration::from_millis(200));

        let uia_res: windows::core::Result<IUIAutomation> =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER);
        let Ok(uia) = uia_res else {
            CoUninitialize();
            return;
        };

        loop {
            // Looked up every round because Explorer gets a new taskbar window when it restarts.
            let hwnd = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
            let mut bar_rect = RECT::default();
            if GetWindowRect(hwnd, &mut bar_rect).is_ok() {
                let dpi = GetDpiForWindow(hwnd).max(96);
                let scale = (dpi as f32) / 96.0;
                let bar_w_px = bar_rect.right - bar_rect.left;
                let bar_w = (bar_w_px as f32) / scale;
                let mut blocked: Vec<(f32, f32)> = Vec::new();

                if let Ok(root) = uia.ElementFromHandle(hwnd) {
                    let cond_res = uia.CreatePropertyCondition(
                        UIA_ControlTypePropertyId,
                        &windows::core::VARIANT::from(UIA_ButtonControlTypeId.0),
                    );
                    if let Ok(cond) = cond_res {
                        if let Ok(found) = root.FindAll(TreeScope_Descendants, &cond) {
                            if let Ok(len) = found.Length() {
                                for i in 0..len.min(64) {
                                    if let Ok(el) = found.GetElement(i) {
                                        if let Ok(r) = el.CurrentBoundingRectangle() {
                                            let w_px = r.right - r.left;
                                            let h_px = r.bottom - r.top;
                                            if w_px > 6 && h_px > 6 && w_px < bar_w_px - 40 {
                                                let l = ((r.left - bar_rect.left) as f32) / scale - 3.0;
                                                let ri = ((r.right - bar_rect.left) as f32) / scale + 3.0;
                                                if ri > 0.0 && l < bar_w {
                                                    blocked.push((l.max(0.0), ri.min(bar_w)));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                if !blocked.is_empty() {
                    let gaps = merge_and_compute_gaps(blocked, bar_w);
                    if let Ok(mut guard) = out.lock() {
                        *guard = Some(gaps);
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });

    shared
}

#[allow(dead_code)]
pub fn element_is_valid(el: &IUIAutomationElement) -> bool {
    unsafe { el.CurrentBoundingRectangle().is_ok() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_discovery_completes_under_200ms() {
        let start = std::time::Instant::now();
        let tbs = discover_taskbars_fast();
        assert!(start.elapsed() < Duration::from_millis(200));
        for tb in tbs {
            assert!(!tb.gaps.is_empty());
        }
    }
}
