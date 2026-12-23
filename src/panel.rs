use crate::config::{AppConfig, ConfigLocation, MouseMode, RepeatMode};
use crate::overlay::LayeredSurface;
use crate::renderer::{
    bind_dc, cf, draw_seasonal_accessory, draw_style_cat, el, hex_cf, make_brush, rf, rrf,
    D2DRenderer, TextAlign,
};
use crate::seasons::{
    has_headwear, holiday_meta, resolve_season_mode, season_display_label,
};
use crate::sim::{fmt_hms, fmt_sec, CatMood, CatState, Simulation};
use crate::styles::STYLES;
use crate::updater::UpdateState;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    ID2D1RenderTarget, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, SetBkColor, SetBkMode, SetTextColor,
    DEFAULT_CHARSET, DEFAULT_QUALITY, FW_NORMAL, HBRUSH, HDC, HFONT, OPAQUE, OUT_DEFAULT_PRECIS,
    CLIP_DEFAULT_PRECIS, DEFAULT_PITCH, FF_DONTCARE,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetWindowTextW, SendMessageW, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowPos, SetWindowTextW, ShowWindow, ES_AUTOHSCROLL,
    HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE,
    SW_SHOW, SW_SHOWNA, SW_SHOWNOACTIVATE, WS_BORDER, WS_CHILD, WS_CLIPCHILDREN, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_TABSTOP, WM_SETFONT,
};

pub const PANEL_W: f32 = 496.0;
pub const PANEL_H: f32 = 552.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTab {
    Ctrl,
    Cats,
    Rem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelState {
    Normal,
    Empty,
    Updating,
}

#[derive(Debug, Clone)]
pub enum PanelAction {
    None,
    OpenCatsTab,
    ToggleTheme,
    CheckUpdate,
    StartUpdateDownload,
    RetryUpdate,
    Close,
    SelectTab(PanelTab),
    SetCatCount(usize),
    SelectSlot(usize),
    SelectPalette(usize),
    SelectStyle(usize),
    SaveCatName,
    SetSpeed(f32),
    ResetSpeed,
    SetMouseMode(MouseMode),
    DropFish,
    DropYarn,
    DropHoliday,
    ToggleMeeting,
    ToggleCrossApps,
    ToggleEco,
    ToggleStatic,
    ToggleCpu,
    ToggleNight,
    ToggleAutostart,
    ToggleSeasonFx,
    CycleSeason,
    CdHoursDelta(i32),
    CdMinsDelta(i32),
    CdPreset(u8, u8),
    CdToggle,
    CdReset,
    CdTest,
    EyeToggle,
    EyeTest,
    ToggleSound,
    CycleSound,
    TestSound,
    ToggleReminder(u32),
    DeleteReminder(u32),
    ToggleNewRepeat,
    AddReminder,
    DemoReminder,
    BackToNormal,
}

#[derive(Debug, Clone)]
struct HitRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    action: PanelAction,
}

#[derive(Debug, Clone)]
struct PanelRipple {
    x: f32,
    y: f32,
    t: f32,
    dur: f32,
}

#[derive(Debug, Clone)]
struct PressFlash {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    t: f32,
    dur: f32,
}

impl HitRect {
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

unsafe fn make_edit_font(scale: f32) -> HFONT {
    let height = -(14.0 * scale).round() as i32;
    CreateFontW(
        height,
        0,
        0,
        0,
        FW_NORMAL.0 as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        DEFAULT_QUALITY.0 as u32,
        (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
        w!("Google Sans"),
    )
}

pub struct ControlPanel {
    pub hwnd: HWND,
    pub edit_time: HWND,
    pub edit_text: HWND,
    pub edit_cat_name: HWND,
    pub syncing_cat_name: bool,
    pub edit_font: HFONT,
    pub brush_edit_dark: HBRUSH,
    pub brush_edit_light: HBRUSH,
    pub surface: LayeredSurface,
    pub x: i32,
    pub y: i32,
    pub scale: f32,
    pub visible: bool,
    pub anim_open: f32,
    pub anim_target: f32,
    anim_vel: f32,
    pub tab: PanelTab,
    pub view_state: PanelState,
    pub new_rem_repeat: RepeatMode,
    pub thumb_pos: f32,
    pub bg_time: f32,
    last_bg_draw: Instant,
    pub drag_speed: bool,
    ripples: Vec<PanelRipple>,
    press_flash: Option<PressFlash>,
    ime_applied: Option<(u8, i32)>,
    last_font_scale_pct: i32,
    last_dark: Option<bool>,
    hits: Vec<HitRect>,
}

impl ControlPanel {
    pub fn new(renderer: &D2DRenderer, dpi: u32) -> Result<Self> {
        let scale = (dpi.max(96) as f32) / 96.0;
        let wp = (PANEL_W * scale).round() as i32;
        let hp = (PANEL_H * scale).round() as i32;
        let hinst = unsafe { GetModuleHandleW(None)? };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("TaskbarCatPanel"),
                w!("Con Mèo Taskbar"),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                wp,
                hp,
                None,
                None,
                hinst,
                None,
            )?
        };
        unsafe {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const _ as *const _,
                std::mem::size_of_val(&corner) as u32,
            );
        }

        // Native Win32 EDIT child controls for full Vietnamese IME (EVKey / UniKey) support.
        let edit_time = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                w!("16:30"),
                WS_CHILD
                    | WS_BORDER
                    | WS_TABSTOP
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                74,
                30,
                hwnd,
                None,
                hinst,
                None,
            )?
        };
        let edit_text = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                w!("Uống nước & giãn cơ"),
                WS_CHILD
                    | WS_BORDER
                    | WS_TABSTOP
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                226,
                30,
                hwnd,
                None,
                hinst,
                None,
            )?
        };
        let edit_cat_name = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                w!(""),
                WS_CHILD
                    | WS_BORDER
                    | WS_TABSTOP
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                294,
                24,
                hwnd,
                None,
                hinst,
                None,
            )?
        };
        let (edit_font, brush_edit_dark, brush_edit_light) = unsafe {
            let font = make_edit_font(scale);
            let _ = SendMessageW(edit_time, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
            let _ = SendMessageW(edit_text, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
            let _ = SendMessageW(edit_cat_name, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
            // EM_SETLIMITTEXT = 0x00C5
            let _ = SendMessageW(
                edit_cat_name,
                0x00C5,
                WPARAM(crate::config::MAX_CAT_NAME_CHARS),
                LPARAM(0),
            );
            let _ = ShowWindow(edit_time, SW_HIDE);
            let _ = ShowWindow(edit_text, SW_HIDE);
            let _ = ShowWindow(edit_cat_name, SW_HIDE);
            // #272b33 in BGR = 0x00332b27
            let bd = CreateSolidBrush(COLORREF(0x00332b27));
            let bl = CreateSolidBrush(COLORREF(0x00ffffff));
            (font, bd, bl)
        };

        let surface = LayeredSurface::new(renderer, wp, hp)?;
        Ok(Self {
            hwnd,
            edit_time,
            edit_text,
            edit_cat_name,
            syncing_cat_name: false,
            edit_font,
            brush_edit_dark,
            brush_edit_light,
            surface,
            x: 0,
            y: 0,
            scale,
            visible: false,
            anim_open: 0.0,
            anim_target: 0.0,
            anim_vel: 0.0,
            tab: PanelTab::Ctrl,
            view_state: PanelState::Normal,
            new_rem_repeat: RepeatMode::Daily,
            thumb_pos: 0.0,
            bg_time: 0.0,
            last_bg_draw: Instant::now(),
            drag_speed: false,
            ripples: Vec::new(),
            press_flash: None,
            ime_applied: Some((0, (scale * 100.0).round() as i32)),
            last_font_scale_pct: (scale * 100.0).round() as i32,
            last_dark: None,
            hits: Vec::new(),
        })
    }

    pub fn handle_ctlcolor_edit(&self, hdc: HDC, dark: bool) -> HBRUSH {
        unsafe {
            SetBkMode(hdc, OPAQUE);
            if dark {
                SetTextColor(hdc, COLORREF(0x00f9f5f1)); // #f1f5f9
                SetBkColor(hdc, COLORREF(0x00332b27)); // #272b33
                self.brush_edit_dark
            } else {
                SetTextColor(hdc, COLORREF(0x002a170f)); // #0f172a
                SetBkColor(hdc, COLORREF(0x00ffffff));
                self.brush_edit_light
            }
        }
    }

    pub fn read_reminder_inputs(&self) -> (String, String) {
        let read_w = |h: HWND| -> String {
            let mut buf = [0u16; 128];
            let n = unsafe { GetWindowTextW(h, &mut buf) };
            String::from_utf16_lossy(&buf[..n.max(0) as usize]).trim().to_string()
        };
        let t = read_w(self.edit_time);
        let txt = read_w(self.edit_text);
        let time = if t.len() == 5 && t.as_bytes()[2] == b':' { t } else { "16:30".to_string() };
        let text = if txt.is_empty() { "Nghỉ mắt 30 giây".to_string() } else { txt };
        (time, text)
    }

    pub fn clear_reminder_text(&self) {
        unsafe {
            let _ = SetWindowTextW(self.edit_text, PCWSTR(w!("").as_ptr()));
        }
    }

    pub fn read_cat_name_input(&self) -> String {
        let mut buf = [0u16; 64];
        let n = unsafe { GetWindowTextW(self.edit_cat_name, &mut buf) };
        let raw = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        crate::config::sanitize_cat_name(&raw)
    }

    pub fn set_cat_name_input(&mut self, name: &str) {
        self.syncing_cat_name = true;
        let mut wide: Vec<u16> = name.encode_utf16().collect();
        wide.push(0);
        unsafe {
            let _ = SetWindowTextW(self.edit_cat_name, PCWSTR(wide.as_ptr()));
        }
        self.syncing_cat_name = false;
    }

    pub fn position_above_tray(&mut self, bar_rect: RECT, dpi: u32, renderer: &D2DRenderer, anchor_x_logical: Option<f32>) {
        let scale = (dpi.max(96) as f32) / 96.0;
        let wp = (PANEL_W * scale).round() as i32;
        let hp = (PANEL_H * scale).round() as i32;
        self.scale = scale;
        let _ = self.surface.resize_if_needed(renderer, wp, hp);
        let margin = (14.0 * scale).round() as i32;
        let raw_x = match anchor_x_logical {
            Some(hx) => bar_rect.left + (hx * scale).round() as i32 - wp / 2,
            None => bar_rect.right - wp - margin,
        };
        let min_x = bar_rect.left + margin;
        let max_x = (bar_rect.right - wp - margin).max(min_x);
        self.x = raw_x.clamp(min_x, max_x);
        self.y = (bar_rect.top - hp - margin).max(8);
        unsafe {
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, self.x, self.y, wp, hp, SWP_NOACTIVATE);
        }
    }

    pub fn is_open_or_opening(&self) -> bool {
        self.visible && self.anim_target > 0.5
    }

    pub fn is_transitioning(&self) -> bool {
        self.visible
            && ((self.anim_open - self.anim_target).abs() > 0.002
                || self.anim_vel.abs() > 0.02
                || self.is_animating()
                || !self.ripples.is_empty()
                || self.press_flash.is_some())
    }

    pub fn apply_window_pose(&self) {
        if !self.visible {
            return;
        }
        let alpha = (self.anim_open.clamp(0.0, 1.0) * 255.0).round() as u8;
        let slide_y = ((1.0 - self.anim_open) * 24.0 * self.scale).round() as i32;
        unsafe {
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), alpha, LWA_ALPHA);
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                self.x,
                self.y + slide_y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
            );
        }
    }

    pub fn begin_open(
        &mut self,
        bar_rect: RECT,
        dpi: u32,
        renderer: &D2DRenderer,
        anchor_x_logical: Option<f32>,
        activate: bool,
    ) {
        let was_visible = self.visible;
        self.position_above_tray(bar_rect, dpi, renderer, anchor_x_logical);
        self.visible = true;
        self.anim_target = 1.0;
        if !was_visible {
            self.anim_open = 0.02;
            self.anim_vel = 0.0;
            self.apply_window_pose();
            unsafe {
                let _ = ShowWindow(self.hwnd, if activate { SW_SHOW } else { SW_SHOWNOACTIVATE });
                let wp = (PANEL_W * self.scale).round() as i32;
                let hp = (PANEL_H * self.scale).round() as i32;
                let slide_y = ((1.0 - self.anim_open) * 24.0 * self.scale).round() as i32;
                let flags = if activate {
                    SWP_SHOWWINDOW
                } else {
                    SWP_NOACTIVATE | SWP_SHOWWINDOW
                };
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, self.x, self.y + slide_y, wp, hp, flags);
                if activate {
                    let _ = SetForegroundWindow(self.hwnd);
                }
            }
        } else if activate {
            unsafe {
                let _ = SetForegroundWindow(self.hwnd);
            }
        }
        self.sync_ime_inputs();
    }

    pub fn begin_close(&mut self) {
        if self.visible {
            self.anim_target = 0.0;
            self.drag_speed = false;
            self.sync_ime_inputs();
        }
    }

    #[allow(dead_code)]
    pub fn set_visible(&mut self, show: bool, bar_rect: RECT, dpi: u32, renderer: &D2DRenderer, anchor_x_logical: Option<f32>) {
        if show {
            self.begin_open(bar_rect, dpi, renderer, anchor_x_logical, true);
        } else {
            self.begin_close();
        }
    }

    pub fn hit_test_with_rect(&self, lx: f32, ly: f32) -> (PanelAction, Option<(f32, f32, f32, f32)>) {
        for h in self.hits.iter().rev() {
            if h.contains(lx, ly) {
                return (h.action.clone(), Some((h.x, h.y, h.w, h.h)));
            }
        }
        (PanelAction::None, None)
    }

    pub fn trigger_click_fx(&mut self, lx: f32, ly: f32, rect: Option<(f32, f32, f32, f32)>) {
        self.ripples.push(PanelRipple { x: lx, y: ly, t: 0.0, dur: 0.34 });
        if self.ripples.len() > 6 {
            self.ripples.remove(0);
        }
        if let Some((x, y, w, h)) = rect {
            self.press_flash = Some(PressFlash { x, y, w, h, t: 0.0, dur: 0.20 });
        }
    }

    pub fn speed_from_x(&self, lx: f32) -> f32 {
        let track_x = 164.0f32;
        let track_w = 250.0f32;
        let pct = ((lx - track_x) / track_w).clamp(0.0, 1.0);
        0.5 + pct * (2.4 - 0.5)
    }

    fn target_thumb(&self) -> f32 {
        match self.tab {
            PanelTab::Ctrl => 0.0,
            PanelTab::Cats => 1.0,
            PanelTab::Rem => 2.0,
        }
    }

    #[allow(dead_code)]
    pub fn is_animating(&self) -> bool {
        (self.target_thumb() - self.thumb_pos).abs() > 0.004
    }

    pub fn step_animation(&mut self, dt: f32, allow_bg_anim: bool) -> bool {
        if !self.visible {
            return false;
        }
        let mut redraw = false;
        let was_settled = (self.anim_open - self.anim_target).abs() <= 0.002 && self.anim_vel.abs() <= 0.02;
        if !was_settled {
            if self.anim_target > 0.5 {
                // Snappy damped spring pop-out ("nảy ra") synced to monitor FPS.
                let force = (1.0 - self.anim_open) * 380.0 - self.anim_vel * 26.0;
                self.anim_vel += force * dt;
                self.anim_open = (self.anim_open + self.anim_vel * dt).clamp(0.0, 1.06);
                if (1.0 - self.anim_open).abs() < 0.002 && self.anim_vel.abs() < 0.02 {
                    self.anim_open = 1.0;
                    self.anim_vel = 0.0;
                }
            } else {
                // Smooth exponential glide-down fade-out.
                let k = 1.0 - (-18.0 * dt).exp();
                self.anim_open += (0.0 - self.anim_open) * k;
                self.anim_vel = 0.0;
                if self.anim_open <= 0.015 {
                    self.anim_open = 0.0;
                    self.visible = false;
                    self.sync_ime_inputs();
                    unsafe {
                        let _ = ShowWindow(self.hwnd, SW_HIDE);
                    }
                    return false;
                }
            }
            self.apply_window_pose();
            self.sync_ime_inputs();
            redraw = true;
        }
        if allow_bg_anim || self.view_state == PanelState::Updating {
            self.bg_time += dt;
            let interval_ms = if self.view_state == PanelState::Updating { 20 } else { 33 };
            if self.last_bg_draw.elapsed() >= Duration::from_millis(interval_ms) {
                redraw = true;
            }
        }
        let target = self.target_thumb();
        let diff = target - self.thumb_pos;
        if diff.abs() > 0.004 {
            let alpha = 1.0 - (-22.0 * dt).exp();
            self.thumb_pos += diff * alpha;
            if (target - self.thumb_pos).abs() <= 0.004 {
                self.thumb_pos = target;
            }
            redraw = true;
        } else if self.thumb_pos != target {
            self.thumb_pos = target;
            redraw = true;
        }
        if !self.ripples.is_empty() {
            for r in &mut self.ripples {
                r.t += dt;
            }
            self.ripples.retain(|r| r.t < r.dur);
            redraw = true;
        }
        if let Some(ref mut f) = self.press_flash {
            f.t += dt;
            if f.t >= f.dur {
                self.press_flash = None;
            }
            redraw = true;
        }
        redraw
    }

    pub fn sync_ime_inputs(&mut self) {
        let can_show = self.visible
            && self.anim_target > 0.5
            && self.anim_open >= 0.92
            && self.view_state == PanelState::Normal;
        let mode: u8 = if !can_show {
            0
        } else {
            match self.tab {
                PanelTab::Rem => 1,
                PanelTab::Cats => 2,
                PanelTab::Ctrl => 0,
            }
        };
        let scale_pct = (self.scale * 100.0).round() as i32;
        let key = (mode, scale_pct);
        if self.ime_applied == Some(key) {
            return;
        }
        self.ime_applied = Some(key);

        unsafe {
            if scale_pct != self.last_font_scale_pct {
                self.last_font_scale_pct = scale_pct;
                let old = self.edit_font;
                let nf = make_edit_font(self.scale);
                self.edit_font = nf;
                let _ = SendMessageW(self.edit_time, WM_SETFONT, WPARAM(nf.0 as usize), LPARAM(1));
                let _ = SendMessageW(self.edit_text, WM_SETFONT, WPARAM(nf.0 as usize), LPARAM(1));
                let _ = SendMessageW(self.edit_cat_name, WM_SETFONT, WPARAM(nf.0 as usize), LPARAM(1));
                if !old.0.is_null() {
                    let _ = DeleteObject(old);
                }
            }
            if mode == 1 {
                let tx = (16.0 * self.scale).round() as i32;
                let ty = (436.0 * self.scale).round() as i32;
                let tw = (74.0 * self.scale).round() as i32;
                let th = (30.0 * self.scale).round() as i32;
                let mx = (96.0 * self.scale).round() as i32;
                let mw = (226.0 * self.scale).round() as i32;
                // Always pass SWP_NOZORDER | SWP_NOACTIVATE so WM_PAINT never swaps child Z-order.
                let _ = SetWindowPos(
                    self.edit_time,
                    HWND::default(),
                    tx,
                    ty,
                    tw,
                    th,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                let _ = SetWindowPos(
                    self.edit_text,
                    HWND::default(),
                    mx,
                    ty,
                    mw,
                    th,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                let _ = ShowWindow(self.edit_cat_name, SW_HIDE);
                let _ = ShowWindow(self.edit_time, SW_SHOWNA);
                let _ = ShowWindow(self.edit_text, SW_SHOWNA);
            } else if mode == 2 {
                let nx = (84.0 * self.scale).round() as i32;
                let ny = (149.0 * self.scale).round() as i32;
                let nw = (294.0 * self.scale).round() as i32;
                let nh = (24.0 * self.scale).round() as i32;
                let _ = SetWindowPos(
                    self.edit_cat_name,
                    HWND::default(),
                    nx,
                    ny,
                    nw,
                    nh,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                let _ = ShowWindow(self.edit_time, SW_HIDE);
                let _ = ShowWindow(self.edit_text, SW_HIDE);
                let _ = ShowWindow(self.edit_cat_name, SW_SHOWNA);
            } else {
                let _ = ShowWindow(self.edit_time, SW_HIDE);
                let _ = ShowWindow(self.edit_text, SW_HIDE);
                let _ = ShowWindow(self.edit_cat_name, SW_HIDE);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        renderer: &D2DRenderer,
        cfg: &AppConfig,
        sim: &Simulation,
        cfg_loc: ConfigLocation,
        upd_state: &UpdateState,
        date_ymd: (i32, u32, u32),
        fps: u32,
        dark: bool,
    ) {
        if !self.visible {
            return;
        }
        if self.last_dark != Some(dark) {
            self.last_dark = Some(dark);
            unsafe {
                let dm = if dark { 1i32 } else { 0i32 };
                let _ = DwmSetWindowAttribute(
                    self.hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    &dm as *const _ as *const _,
                    std::mem::size_of_val(&dm) as u32,
                );
            }
        }
        self.sync_ime_inputs();

        let wp = (PANEL_W * self.scale).round() as i32;
        let hp = (PANEL_H * self.scale).round() as i32;
        let Ok(rt) = self.surface.dc_rt.cast::<ID2D1RenderTarget>() else { return };

        self.hits.clear();
        let active_cat = &cfg.cats[cfg.selected_slot.min(cfg.cat_count - 1)];
        let st = &STYLES[active_cat.style_idx % STYLES.len()];
        let accent = if dark { st.dark_accent } else { st.accent };
        let (season, holiday) = resolve_season_mode(&cfg.season_mode, date_ymd.0, date_ymd.1, date_ymd.2);
        let hmeta = holiday.map(holiday_meta);

        // Theme palette
        let panel_bg = if dark { hex_cf(0x1c1e26, 0.96) } else { hex_cf(0xfafbfe, 0.97) };
        let head_bg = if dark { hex_cf(0xffffff, 0.03) } else { hex_cf(0xffffff, 0.55) };
        let card_bg = if dark { hex_cf(0xffffff, 0.065) } else { hex_cf(0xffffff, 0.72) };
        let card_elev = if dark { hex_cf(0xffffff, 0.13) } else { hex_cf(0xffffff, 0.96) };
        let track_bg = if dark { hex_cf(0xffffff, 0.10) } else { hex_cf(0x787880, 0.15) };
        let border = if dark { hex_cf(0xffffff, 0.11) } else { hex_cf(0x0f172a, 0.09) };
        let ink = if dark { hex_cf(0xf1f5f9, 1.0) } else { hex_cf(0x0f172a, 1.0) };
        let muted = if dark { hex_cf(0x9aa8bc, 1.0) } else { hex_cf(0x516075, 1.0) };
        let green = if dark { hex_cf(0x30d158, 1.0) } else { hex_cf(0x34c759, 1.0) };
        let warn = if dark { hex_cf(0xfacc15, 1.0) } else { hex_cf(0x9d5d00, 1.0) };
        let err_c = if dark { hex_cf(0xff99a4, 1.0) } else { hex_cf(0xc42b1c, 1.0) };
        let acc_cf = hex_cf(accent, 1.0);
        let acc_soft = hex_cf(accent, if dark { 0.20 } else { 0.13 });
        let acc_fg = if dark { hex_cf(0x0b1220, 1.0) } else { hex_cf(0xffffff, 1.0) };

        unsafe {
            rt.BeginDraw();
            rt.SetDpi(96.0, 96.0);
            let s = (0.91 + 0.09 * self.anim_open).clamp(0.88, 1.03);
            let ox = (PANEL_W * 0.5 * (1.0 - s)) * self.scale;
            let oy = (PANEL_H * (1.0 - s)) * self.scale;
            rt.SetTransform(&windows::Foundation::Numerics::Matrix3x2 {
                M11: s * self.scale,
                M22: s * self.scale,
                M31: ox,
                M32: oy,
                ..Default::default()
            });
            rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

            let (Ok(b_panel), Ok(b_head), Ok(b_card), Ok(b_elev), Ok(b_track), Ok(b_bd), Ok(b_ink), Ok(b_mut), Ok(b_grn), Ok(b_acc), Ok(b_asoft), Ok(b_afg), Ok(b_wht)) = (
                make_brush(&rt, panel_bg),
                make_brush(&rt, head_bg),
                make_brush(&rt, card_bg),
                make_brush(&rt, card_elev),
                make_brush(&rt, track_bg),
                make_brush(&rt, border),
                make_brush(&rt, ink),
                make_brush(&rt, muted),
                make_brush(&rt, green),
                make_brush(&rt, acc_cf),
                make_brush(&rt, acc_soft),
                make_brush(&rt, acc_fg),
                make_brush(&rt, hex_cf(0xffffff, 1.0)),
            ) else {
                let _ = rt.EndDraw(None, None);
                return;
            };

            let draw_text = |txt: &str, x: f32, y: f32, w: f32, h: f32, sz: f32, bold: bool, align: TextAlign, b: &_| {
                if let Ok(fmt) = renderer.text_format(sz, bold, align) {
                    let wt: Vec<u16> = txt.encode_utf16().collect();
                    rt.DrawText(&wt, &fmt, &rf(x, y, w, h), b, Default::default(), Default::default());
                }
            };

            let draw_mono = |txt: &str, x: f32, y: f32, w: f32, h: f32, sz: f32, bold: bool, align: TextAlign, b: &_| {
                if let Ok(fmt) = renderer.text_format_mono(sz, bold, align) {
                    let wt: Vec<u16> = txt.encode_utf16().collect();
                    rt.DrawText(&wt, &fmt, &rf(x, y, w, h), b, Default::default(), Default::default());
                }
            };

            let draw_switch = |x: f32, y: f32, on: bool, mini: bool| {
                let (sw, sh, kr) = if mini { (28.0, 16.0, 6.0) } else { (34.0, 19.0, 7.2) };
                rt.FillRoundedRectangle(&rrf(x, y, sw, sh, sh * 0.5), if on { &b_grn } else { &b_track });
                let kx = if on { x + sw - kr - 2.2 } else { x + kr + 2.2 };
                rt.FillEllipse(&el(kx, y + sh * 0.5, kr, kr), &b_wht);
            };

            // Shell + animated ambient aurora background
            let shell_rr = rrf(0.5, 0.5, PANEL_W - 1.0, PANEL_H - 1.0, 22.0);
            rt.FillRoundedRectangle(&shell_rr, &b_panel);
            {
                let t = self.bg_time;
                let draw_orb = |cx: f32, cy: f32, rx: f32, ry: f32, hex: u32, peak_a: f32| {
                    let stops = [
                        D2D1_GRADIENT_STOP { position: 0.0, color: hex_cf(hex, peak_a) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: hex_cf(hex, 0.0) },
                    ];
                    if let Ok(col) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                        let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                            center: crate::renderer::pt(cx, cy),
                            gradientOriginOffset: crate::renderer::pt(0.0, 0.0),
                            radiusX: rx,
                            radiusY: ry,
                        };
                        if let Ok(rb) = rt.CreateRadialGradientBrush(&props, None, &col) {
                            rt.FillRoundedRectangle(&shell_rr, &rb);
                        }
                    }
                };
                let sec_col = match holiday {
                    Some(crate::seasons::Holiday::Tet) | Some(crate::seasons::Holiday::VnHoliday) => 0xf59e0b,
                    Some(crate::seasons::Holiday::Valentine) => 0xf472b6,
                    Some(crate::seasons::Holiday::Halloween) => 0xa855f7,
                    Some(crate::seasons::Holiday::Xmas) => 0x38bdf8,
                    _ => match season {
                        crate::seasons::Season::Winter => 0x38bdf8,
                        crate::seasons::Season::Spring => 0xf472b6,
                        crate::seasons::Season::Summer => 0xfbbf24,
                        crate::seasons::Season::Autumn => 0xf97316,
                    },
                };
                let (a1, a2, a3) = if dark { (0.20, 0.15, 0.11) } else { (0.14, 0.11, 0.08) };
                draw_orb(130.0 + (t * 0.45).sin() * 76.0, 125.0 + (t * 0.33).cos() * 48.0, 220.0, 190.0, accent, a1);
                draw_orb(370.0 + (t * 0.38).cos() * 70.0, 420.0 + (t * 0.49).sin() * 58.0, 235.0, 200.0, sec_col, a2);
                draw_orb(250.0 + (t * 0.27).sin() * 95.0, 275.0 + (t * 0.41).cos() * 68.0, 190.0, 175.0, 0x818cf8, a3);

                // Subtle slow-rising micro-bokeh sparkles behind cards.
                if let Ok(sb) = make_brush(&rt, hex_cf(accent, 0.1)) {
                    for i in 0..14u32 {
                        let fi = i as f32;
                        let speed = 0.032 + (fi * 0.007) % 0.028;
                        let u = (fi * 0.217 + t * speed) % 1.0;
                        let sx = 24.0 + ((fi * 73.1 + (t * 0.5 + fi).sin() * 14.0) % (PANEL_W - 48.0)).abs();
                        let sy = (PANEL_H - 24.0) - u * (PANEL_H - 48.0);
                        let r = 1.1 + (i % 3) as f32 * 0.48;
                        let fade = (u * std::f32::consts::PI).sin().clamp(0.0, 1.0);
                        let col = if i % 2 == 0 { accent } else { sec_col };
                        sb.SetColor(&hex_cf(col, fade * if dark { 0.18 } else { 0.13 }));
                        rt.FillEllipse(&el(sx, sy, r, r), &sb);
                    }
                }
            }
            rt.FillRoundedRectangle(&rrf(0.5, 0.5, PANEL_W - 1.0, 64.0, 22.0), &b_head);
            rt.DrawRoundedRectangle(&shell_rr, &b_bd, 1.0, None);
            rt.FillRectangle(&rf(1.0, 64.0, PANEL_W - 2.0, 0.8), &b_bd);

            // Header live cat avatar (click -> tab Chọn mèo)
            rt.FillRoundedRectangle(&rrf(16.0, 12.0, 40.0, 40.0, 12.0), &b_asoft);
            rt.DrawRoundedRectangle(&rrf(16.0, 12.0, 40.0, 40.0, 12.0), &b_bd, 0.7, None);
            draw_style_cat(&rt, renderer, active_cat.style_idx, active_cat.pal_idx, 36.0, 48.0, 0.78, 1.0, 0.4, CatMood::Sit, 0.0, 0.0, dark, has_headwear(cfg.season_fx, season, holiday));
            if cfg.season_fx {
                let mut prev = windows::Foundation::Numerics::Matrix3x2::default();
                rt.GetTransform(&mut prev);
                rt.SetTransform(&windows::Foundation::Numerics::Matrix3x2 { M11: 0.78 * self.scale, M22: 0.78 * self.scale, M31: 36.0 * self.scale, M32: 48.0 * self.scale, ..Default::default() });
                let mut fc = CatState::new(0, active_cat.style_idx, active_cat.pal_idx, 0.0);
                fc.jump_y = crate::sim::FOOT_Y;
                fc.mood = CatMood::Sit;
                draw_seasonal_accessory(&rt, renderer, &fc, season, holiday, 0.4);
                rt.SetTransform(&prev);
            }
            rt.FillEllipse(&el(55.0, 51.0, 5.0, 5.0), &b_acc);
            self.hits.push(HitRect { x: 16.0, y: 12.0, w: 40.0, h: 40.0, action: PanelAction::OpenCatsTab });

            // Header title & dynamic subtitle
            draw_text("Con Mèo Taskbar", 66.0, 12.0, 260.0, 24.0, 16.5, true, TextAlign::Left, &b_ink);
            let sub = if sim.meeting_mode {
                "Chế độ Họp · Đang ẩn mèo".to_string()
            } else if cfg.season_fx {
                let right = hmeta.as_ref().map(|m| m.label.to_string()).unwrap_or_else(|| format!("Mùa {}", season.label()));
                format!("{} bé · {right}", cfg.cat_count)
            } else {
                format!("{} bé · 15 loại mèo", cfg.cat_count)
            };
            draw_text(&sub, 66.0, 36.0, 280.0, 18.0, 12.0, false, TextAlign::Left, &b_mut);

            // Header circular icon buttons
            let hbtns = [
                (376.0, if dark { "☀" } else { "☾" }, PanelAction::ToggleTheme),
                (412.0, "↻", PanelAction::CheckUpdate),
                (448.0, "×", PanelAction::Close),
            ];
            for (bx, lbl, act) in hbtns {
                rt.FillEllipse(&el(bx + 16.0, 32.0, 16.0, 16.0), &b_card);
                rt.DrawEllipse(&el(bx + 16.0, 32.0, 16.0, 16.0), &b_bd, 0.7, None);
                draw_text(lbl, bx, 16.0, 32.0, 32.0, 15.0, true, TextAlign::Center, &b_ink);
                self.hits.push(HitRect { x: bx, y: 16.0, w: 32.0, h: 32.0, action: act });
            }

            // Sliding segmented 3-tab bar
            let nav_x = 16.0f32;
            let nav_y = 72.0f32;
            let nav_w = PANEL_W - 32.0;
            let tab_w = (nav_w - 6.0) / 3.0;
            if self.view_state == PanelState::Normal {
                rt.FillRoundedRectangle(&rrf(nav_x, nav_y, nav_w, 38.0, 12.0), &b_track);
                rt.DrawRoundedRectangle(&rrf(nav_x, nav_y, nav_w, 38.0, 12.0), &b_bd, 0.6, None);
                let thumb_x = nav_x + 3.0 + self.thumb_pos * tab_w;
                rt.FillRoundedRectangle(&rrf(thumb_x, nav_y + 3.0, tab_w, 32.0, 10.0), &b_elev);

                let tabs = [
                    (0, "Điều khiển", PanelTab::Ctrl),
                    (1, "Chọn mèo", PanelTab::Cats),
                    (2, "Nhắc việc", PanelTab::Rem),
                ];
                for (i, label, tb) in tabs {
                    let tx = nav_x + 3.0 + (i as f32) * tab_w;
                    let active = self.tab == tb;
                    draw_text(label, tx, nav_y + 3.0, tab_w, 32.0, 13.0, active, TextAlign::Center, if active { &b_ink } else { &b_mut });
                    if tb == PanelTab::Rem && (sim.cd_running || sim.eye_running) {
                        rt.FillEllipse(&el(tx + tab_w - 20.0, nav_y + 19.0, 3.0, 3.0), &b_acc);
                    }
                    self.hits.push(HitRect { x: tx, y: nav_y, w: tab_w, h: 38.0, action: PanelAction::SelectTab(tb) });
                }
            }

            // Content body area (y = 118..513)
            match self.view_state {
                PanelState::Normal => match self.tab {
                    PanelTab::Ctrl => {
                        // Group 1: Hero cat count + slots + fur swatches
                        rt.FillRoundedRectangle(&rrf(16.0, 118.0, PANEL_W - 32.0, 88.0, 16.0), &b_card);
                        rt.DrawRoundedRectangle(&rrf(16.0, 118.0, PANEL_W - 32.0, 88.0, 16.0), &b_bd, 0.7, None);
                        rt.FillRectangle(&rf(26.0, 162.0, PANEL_W - 52.0, 0.7), &b_bd);

                        draw_text("Số bé trên taskbar", 26.0, 123.0, 180.0, 16.0, 11.0, false, TextAlign::Left, &b_mut);
                        let active_name = cfg.cat_name(cfg.selected_slot);
                        let summary = if cfg.cat_count > 1 {
                            format!("Đang chỉnh: {active_name} ({})", st.name)
                        } else if !active_cat.name.trim().is_empty() {
                            format!("{active_name} · {} · {}", st.name, st.pals[active_cat.pal_idx].name)
                        } else {
                            format!("{} · {}", st.name, st.pals[active_cat.pal_idx].name)
                        };
                        draw_text(&summary, 26.0, 140.0, 290.0, 19.0, 11.8, true, TextAlign::Left, &b_ink);
                        if cfg.cat_count > 1 {
                            for i in 0..cfg.cat_count {
                                let sx = 228.0 + (i as f32) * 33.0;
                                let sel = i == cfg.selected_slot;
                                rt.FillRoundedRectangle(&rrf(sx, 123.0, 29.0, 18.0, 9.0), if sel { &b_acc } else { &b_track });
                                draw_text(&format!("B{}", i + 1), sx, 123.0, 29.0, 18.0, 10.2, true, TextAlign::Center, if sel { &b_afg } else { &b_mut });
                                self.hits.push(HitRect { x: sx, y: 123.0, w: 29.0, h: 18.0, action: PanelAction::SelectSlot(i) });
                            }
                        }

                        // Count mini-seg
                        rt.FillRoundedRectangle(&rrf(334.0, 127.0, 136.0, 26.0, 9.0), &b_track);
                        for i in 0..3 {
                            let n = i + 1;
                            let bx = 336.0 + (i as f32) * 44.0;
                            let act = cfg.cat_count == n;
                            if act {
                                rt.FillRoundedRectangle(&rrf(bx, 129.0, 44.0, 22.0, 7.0), &b_elev);
                            }
                            draw_text(&format!("{n} bé"), bx, 129.0, 44.0, 22.0, 11.2, act, TextAlign::Center, if act { &b_ink } else { &b_mut });
                            self.hits.push(HitRect { x: bx, y: 127.0, w: 44.0, h: 26.0, action: PanelAction::SetCatCount(n) });
                        }

                        // Swatches row
                        draw_text(&format!("Màu lông ({})", st.name), 26.0, 167.0, 220.0, 16.0, 11.0, false, TextAlign::Left, &b_mut);
                        draw_text(st.pals[active_cat.pal_idx].name, 26.0, 184.0, 220.0, 19.0, 12.0, true, TextAlign::Left, &b_ink);
                        for (i, pal) in st.pals.iter().enumerate() {
                            let cx = 342.0 + (i as f32) * 28.0;
                            let cy = 184.0;
                            if let Ok(pb) = make_brush(&rt, cf(pal.a)) {
                                if i == active_cat.pal_idx {
                                    rt.FillEllipse(&el(cx, cy, 13.0, 13.0), &b_acc);
                                    rt.FillEllipse(&el(cx, cy, 11.2, 11.2), &b_elev);
                                }
                                rt.FillEllipse(&el(cx, cy, 9.6, 9.6), &pb);
                            }
                            self.hits.push(HitRect { x: cx - 13.0, y: cy - 13.0, w: 26.0, h: 26.0, action: PanelAction::SelectPalette(i) });
                        }

                        // Group 2: Speed slider + 4 mouse modes
                        rt.FillRoundedRectangle(&rrf(16.0, 214.0, PANEL_W - 32.0, 74.0, 16.0), &b_card);
                        rt.DrawRoundedRectangle(&rrf(16.0, 214.0, PANEL_W - 32.0, 74.0, 16.0), &b_bd, 0.7, None);
                        draw_text("Tốc độ chạy", 26.0, 221.0, 130.0, 24.0, 12.0, false, TextAlign::Left, &b_mut);
                        let pct = ((cfg.speed - 0.5) / (2.4 - 0.5)).clamp(0.0, 1.0);
                        rt.FillRoundedRectangle(&rrf(164.0, 230.0, 250.0, 6.0, 3.0), &b_track);
                        rt.FillRoundedRectangle(&rrf(164.0, 230.0, (250.0 * pct).max(6.0), 6.0, 3.0), &b_acc);
                        let kx = 164.0 + 250.0 * pct;
                        rt.FillEllipse(&el(kx, 233.0, 8.5, 8.5), &b_wht);
                        rt.DrawEllipse(&el(kx, 233.0, 8.5, 8.5), &b_bd, 0.8, None);
                        self.hits.push(HitRect { x: 156.0, y: 219.0, w: 266.0, h: 28.0, action: PanelAction::SetSpeed(cfg.speed) });
                        draw_mono(&format!("{:.1}×", cfg.speed), 420.0, 221.0, 48.0, 24.0, 12.5, true, TextAlign::Right, &b_acc);
                        self.hits.push(HitRect { x: 418.0, y: 219.0, w: 52.0, h: 28.0, action: PanelAction::ResetSpeed });

                        rt.FillRoundedRectangle(&rrf(26.0, 252.0, PANEL_W - 52.0, 28.0, 9.0), &b_track);
                        let mmodes = [
                            (MouseMode::Normal, "Bình thường"),
                            (MouseMode::Chase, "Đuổi chuột"),
                            (MouseMode::Avoid, "Né chuột"),
                            (MouseMode::Through, "Xuyên chuột"),
                        ];
                        let mw = (PANEL_W - 56.0) / 4.0;
                        for (i, (mm, lbl)) in mmodes.iter().enumerate() {
                            let mx = 28.0 + (i as f32) * mw;
                            let act = cfg.mouse_mode == *mm;
                            if act {
                                rt.FillRoundedRectangle(&rrf(mx, 254.0, mw, 24.0, 7.0), &b_elev);
                            }
                            draw_text(lbl, mx, 254.0, mw, 24.0, 11.0, act, TextAlign::Center, if act { &b_ink } else { &b_mut });
                            self.hits.push(HitRect { x: mx, y: 252.0, w: mw, h: 28.0, action: PanelAction::SetMouseMode(*mm) });
                        }

                        // 4 Quick Action Tiles
                        let hol_lbl = hmeta.as_ref().map(|m| m.short_btn).unwrap_or("Quà");
                        let tiles = [
                            ("Cá", 0x38bdf8, PanelAction::DropFish, false),
                            ("Len", 0xf43f5e, PanelAction::DropYarn, false),
                            (hol_lbl, accent, PanelAction::DropHoliday, false),
                            ("Họp", 0xf59e0b, PanelAction::ToggleMeeting, sim.meeting_mode),
                        ];
                        let qgap = 8.0f32;
                        let qw = (PANEL_W - 32.0 - 3.0 * qgap) / 4.0;
                        for (i, (lbl, col, act, active)) in tiles.into_iter().enumerate() {
                            let qx = 16.0 + (i as f32) * (qw + qgap);
                            let qy = 296.0;
                            if active {
                                if let Ok(wb) = make_brush(&rt, hex_cf(0xf59e0b, 0.22)) {
                                    rt.FillRoundedRectangle(&rrf(qx, qy, qw, 54.0, 14.0), &wb);
                                }
                                if let Ok(ws) = make_brush(&rt, warn) {
                                    rt.DrawRoundedRectangle(&rrf(qx, qy, qw, 54.0, 14.0), &ws, 0.9, None);
                                }
                            } else {
                                rt.FillRoundedRectangle(&rrf(qx, qy, qw, 54.0, 14.0), &b_card);
                                rt.DrawRoundedRectangle(&rrf(qx, qy, qw, 54.0, 14.0), &b_bd, 0.7, None);
                            }
                            if let Ok(ib) = make_brush(&rt, hex_cf(col, 0.22)) {
                                rt.FillRoundedRectangle(&rrf(qx + qw * 0.5 - 14.0, qy + 7.0, 28.0, 24.0, 8.0), &ib);
                            }
                            if let Ok(ic) = make_brush(&rt, hex_cf(col, 1.0)) {
                                let cx = qx + qw * 0.5;
                                let cy = qy + 19.0;
                                match i {
                                    0 => {
                                        rt.FillEllipse(&el(cx + 1.0, cy, 5.2, 3.0), &ic);
                                        rt.DrawLine(crate::renderer::pt(cx - 4.0, cy), crate::renderer::pt(cx - 7.4, cy - 2.9), &ic, 1.5, &renderer.stroke_round);
                                        rt.DrawLine(crate::renderer::pt(cx - 4.0, cy), crate::renderer::pt(cx - 7.4, cy + 2.9), &ic, 1.5, &renderer.stroke_round);
                                        if let Ok(eye) = make_brush(&rt, hex_cf(0x0f172a, 1.0)) {
                                            rt.FillEllipse(&el(cx + 3.6, cy - 0.6, 0.9, 0.9), &eye);
                                        }
                                    }
                                    1 => {
                                        rt.FillEllipse(&el(cx, cy, 4.8, 4.8), &ic);
                                        if let Ok(wht) = make_brush(&rt, hex_cf(0xffffff, 0.78)) {
                                            rt.DrawLine(crate::renderer::pt(cx - 2.8, cy - 1.7), crate::renderer::pt(cx + 2.8, cy + 1.7), &wht, 1.1, &renderer.stroke_round);
                                            rt.DrawLine(crate::renderer::pt(cx - 1.4, cy - 3.3), crate::renderer::pt(cx + 2.4, cy - 0.7), &wht, 1.0, &renderer.stroke_round);
                                        }
                                        rt.DrawLine(crate::renderer::pt(cx + 4.0, cy + 2.8), crate::renderer::pt(cx + 7.2, cy + 3.9), &ic, 1.2, &renderer.stroke_round);
                                    }
                                    2 => {
                                        rt.FillRoundedRectangle(&rrf(cx - 5.0, cy - 4.2, 10.0, 8.8, 1.6), &ic);
                                        if let Ok(rib) = make_brush(&rt, hex_cf(0xfacc15, 1.0)) {
                                            rt.FillRectangle(&rf(cx - 0.9, cy - 4.2, 1.8, 8.8), &rib);
                                            rt.FillRectangle(&rf(cx - 5.0, cy - 0.7, 10.0, 1.6), &rib);
                                        }
                                    }
                                    _ => {
                                        rt.DrawEllipse(&el(cx, cy, 5.8, 3.4), &ic, 1.3, None);
                                        rt.FillEllipse(&el(cx, cy, 2.0, 2.0), &ic);
                                        if active {
                                            rt.DrawLine(crate::renderer::pt(cx - 5.4, cy + 3.6), crate::renderer::pt(cx + 5.4, cy - 3.6), &ic, 1.4, &renderer.stroke_round);
                                        }
                                    }
                                }
                            }
                            draw_text(lbl, qx, qy + 33.0, qw, 18.0, 11.5, true, TextAlign::Center, if active { &b_ink } else { &b_mut });
                            self.hits.push(HitRect { x: qx, y: qy, w: qw, h: 54.0, action: act });
                        }

                        // 7 Toggle Switches
                        let tw = (PANEL_W - 32.0 - 8.0) / 2.0;
                        let toggles = [
                            (16.0, 358.0, tw, "Xuyên app giữa", cfg.cross_apps, PanelAction::ToggleCrossApps),
                            (16.0 + tw + 8.0, 358.0, tw, "Tiết kiệm 30 FPS", cfg.eco_30fps, PanelAction::ToggleEco),
                            (16.0, 391.0, tw, "Tắt chuyển động", cfg.is_static, PanelAction::ToggleStatic),
                            (16.0 + tw + 8.0, 391.0, tw, "Phản ứng CPU", cfg.react_cpu, PanelAction::ToggleCpu),
                            (16.0, 424.0, tw, "Ngủ ban đêm", cfg.react_night, PanelAction::ToggleNight),
                            (16.0 + tw + 8.0, 424.0, tw, "Tự mở (không UAC)", cfg.autostart, PanelAction::ToggleAutostart),
                            (16.0, 457.0, PANEL_W - 32.0, "Hiệu ứng mùa, nền đất & phụ kiện", cfg.season_fx, PanelAction::ToggleSeasonFx),
                        ];
                        for (tx, ty, w, lbl, on, act) in toggles {
                            rt.FillRoundedRectangle(&rrf(tx, ty, w, 29.0, 11.0), &b_card);
                            rt.DrawRoundedRectangle(&rrf(tx, ty, w, 29.0, 11.0), &b_bd, 0.6, None);
                            draw_text(lbl, tx + 12.0, ty, w - 58.0, 29.0, 11.5, on, TextAlign::Left, if on { &b_ink } else { &b_mut });
                            draw_switch(tx + w - 44.0, ty + 5.0, on, false);
                            self.hits.push(HitRect { x: tx, y: ty, w, h: 29.0, action: act });
                        }

                        // Status Pill + clickable Season Pill
                        rt.FillRoundedRectangle(&rrf(16.0, 492.0, PANEL_W - 32.0, 21.0, 10.5), &b_card);
                        rt.FillEllipse(&el(26.0, 502.5, 3.2, 3.2), &b_grn);
                        let gtxt = if sim.gaps.len() >= 2 {
                            format!("{} vùng trống · {}", sim.gaps.len(), if cfg.cross_apps { "Chạy xuyên" } else { "Giữ 1 vùng" })
                        } else {
                            "1 vùng trống".to_string()
                        };
                        draw_text(&gtxt, 35.0, 492.0, 220.0, 21.0, 10.8, false, TextAlign::Left, &b_mut);
                        let slbl = season_display_label(cfg.season_fx, season, holiday);
                        draw_text(&slbl, 255.0, 492.0, 214.0, 21.0, 10.8, true, TextAlign::Right, &b_acc);
                        self.hits.push(HitRect { x: 255.0, y: 490.0, w: 225.0, h: 25.0, action: PanelAction::CycleSeason });
                    }
                    PanelTab::Cats => {
                        let active_name = cfg.cat_name(cfg.selected_slot);
                        draw_text(&format!("Gán cho: {active_name} · {}", st.name), 16.0, 116.0, 260.0, 24.0, 12.2, true, TextAlign::Left, &b_acc);
                        let pill_w = 60.0f32;
                        let pill_gap = 6.0f32;
                        let start_x = PANEL_W - 16.0 - (cfg.cat_count as f32) * pill_w - ((cfg.cat_count.saturating_sub(1)) as f32) * pill_gap;
                        for i in 0..cfg.cat_count {
                            let sx = start_x + (i as f32) * (pill_w + pill_gap);
                            let sel = i == cfg.selected_slot;
                            let nm = cfg.cat_name(i);
                            let short_nm: String = if nm.chars().count() > 7 {
                                format!("{}…", nm.chars().take(6).collect::<String>())
                            } else {
                                nm
                            };
                            rt.FillRoundedRectangle(&rrf(sx, 116.0, pill_w, 24.0, 12.0), if sel { &b_acc } else { &b_card });
                            draw_text(&short_nm, sx + 2.0, 116.0, pill_w - 4.0, 24.0, 10.6, true, TextAlign::Center, if sel { &b_afg } else { &b_mut });
                            self.hits.push(HitRect { x: sx, y: 116.0, w: pill_w, h: 24.0, action: PanelAction::SelectSlot(i) });
                        }
                        // Inline cat name editor bar (native Win32 EDIT sits at x=84..378, y=149..173)
                        rt.FillRoundedRectangle(&rrf(16.0, 144.0, PANEL_W - 32.0, 34.0, 11.0), &b_card);
                        rt.DrawRoundedRectangle(&rrf(16.0, 144.0, PANEL_W - 32.0, 34.0, 11.0), &b_bd, 0.7, None);
                        draw_text("Tên bé", 26.0, 144.0, 54.0, 34.0, 11.6, true, TextAlign::Left, &b_mut);
                        rt.FillRoundedRectangle(&rrf(386.0, 149.0, 84.0, 24.0, 10.0), &b_acc);
                        draw_text("Lưu tên", 386.0, 149.0, 84.0, 24.0, 11.2, true, TextAlign::Center, &b_afg);
                        self.hits.push(HitRect { x: 386.0, y: 149.0, w: 84.0, h: 24.0, action: PanelAction::SaveCatName });

                        // 5×3 grid of all 15 cat styles
                        let gap = 6.0f32;
                        let cell_w = (PANEL_W - 32.0 - 4.0 * gap) / 5.0;
                        let cell_h = 90.0f32;
                        for (i, s) in STYLES.iter().enumerate() {
                            let col = i % 5;
                            let row = i / 5;
                            let cx = 16.0 + (col as f32) * (cell_w + gap);
                            let cy = 184.0 + (row as f32) * (cell_h + gap);
                            let sel = i == active_cat.style_idx;
                            rt.FillRoundedRectangle(&rrf(cx, cy, cell_w, cell_h, 13.0), if sel { &b_asoft } else { &b_card });
                            rt.DrawRoundedRectangle(&rrf(cx, cy, cell_w, cell_h, 13.0), if sel { &b_acc } else { &b_bd }, if sel { 1.6 } else { 0.7 }, None);
                            draw_mono(&format!("{:02}", i + 1), cx + 6.0, cy + 3.0, 24.0, 14.0, 9.8, true, TextAlign::Left, &b_mut);
                            if sel {
                                rt.FillEllipse(&el(cx + cell_w - 11.0, cy + 10.0, 6.8, 6.8), &b_acc);
                                draw_text("✓", cx + cell_w - 18.0, cy + 3.0, 14.0, 14.0, 9.2, true, TextAlign::Center, &b_afg);
                            }
                            draw_style_cat(&rt, renderer, i, 0, cx + cell_w * 0.5, cy + 63.0, 0.90, 1.0, 0.4, CatMood::Sit, 0.0, 0.0, dark, false);
                            draw_text(s.name, cx + 2.0, cy + 69.0, cell_w - 4.0, 18.0, 10.8, sel, TextAlign::Center, if sel { &b_ink } else { &b_mut });
                            self.hits.push(HitRect { x: cx, y: cy, w: cell_w, h: cell_h, action: PanelAction::SelectStyle(i) });
                        }
                        // Bottom color bar
                        rt.FillRoundedRectangle(&rrf(16.0, 472.0, PANEL_W - 32.0, 38.0, 12.0), &b_card);
                        rt.DrawRoundedRectangle(&rrf(16.0, 472.0, PANEL_W - 32.0, 38.0, 12.0), &b_bd, 0.7, None);
                        draw_text(&format!("Màu lông: {}", st.pals[active_cat.pal_idx].name), 28.0, 472.0, 260.0, 38.0, 12.2, true, TextAlign::Left, &b_ink);
                        for (i, pal) in st.pals.iter().enumerate() {
                            let sx = 344.0 + (i as f32) * 28.0;
                            let sy = 491.0;
                            if let Ok(pb) = make_brush(&rt, cf(pal.a)) {
                                if i == active_cat.pal_idx {
                                    rt.FillEllipse(&el(sx, sy, 13.0, 13.0), &b_acc);
                                    rt.FillEllipse(&el(sx, sy, 11.0, 11.0), &b_elev);
                                }
                                rt.FillEllipse(&el(sx, sy, 9.4, 9.4), &pb);
                            }
                            self.hits.push(HitRect { x: sx - 13.0, y: sy - 13.0, w: 26.0, h: 26.0, action: PanelAction::SelectPalette(i) });
                        }
                    }
                    PanelTab::Rem => {
                        let cfg_cd_sec = ((cfg.countdown_hours as u32) * 3600 + (cfg.countdown_mins as u32) * 60).max(60);
                        // Countdown card (left)
                        let cw = 264.0f32;
                        rt.FillRoundedRectangle(&rrf(16.0, 118.0, cw, 116.0, 15.0), if sim.cd_running { &b_asoft } else { &b_card });
                        rt.DrawRoundedRectangle(&rrf(16.0, 118.0, cw, 116.0, 15.0), if sim.cd_running { &b_acc } else { &b_bd }, 0.8, None);
                        draw_text("Đếm ngược", 26.0, 124.0, 120.0, 18.0, 11.5, false, TextAlign::Left, &b_mut);
                        let cd_st = if sim.cd_running { "Đang chạy" } else if sim.cd_sec < cfg_cd_sec { "Tạm dừng" } else { "Sẵn sàng" };
                        draw_text(cd_st, 150.0, 124.0, 120.0, 18.0, 11.2, sim.cd_running, TextAlign::Right, if sim.cd_running { &b_grn } else { &b_mut });
                        draw_mono(&fmt_hms(sim.cd_sec), 26.0, 142.0, 240.0, 28.0, 20.0, true, TextAlign::Left, &b_ink);

                        // Hours / mins steppers + presets
                        let mut draw_step = |x: f32, val: String, dec: PanelAction, inc: PanelAction| {
                            rt.FillRoundedRectangle(&rrf(x, 174.0, 62.0, 23.0, 7.0), &b_track);
                            draw_text("-", x, 174.0, 18.0, 23.0, 12.0, true, TextAlign::Center, &b_ink);
                            draw_mono(&val, x + 18.0, 174.0, 26.0, 23.0, 10.5, true, TextAlign::Center, &b_ink);
                            draw_text("+", x + 44.0, 174.0, 18.0, 23.0, 12.0, true, TextAlign::Center, &b_ink);
                            self.hits.push(HitRect { x, y: 174.0, w: 19.0, h: 23.0, action: dec });
                            self.hits.push(HitRect { x: x + 43.0, y: 174.0, w: 19.0, h: 23.0, action: inc });
                        };
                        draw_step(26.0, format!("{}h", cfg.countdown_hours), PanelAction::CdHoursDelta(-1), PanelAction::CdHoursDelta(1));
                        draw_step(92.0, format!("{}p", cfg.countdown_mins), PanelAction::CdMinsDelta(-1), PanelAction::CdMinsDelta(1));
                        for (i, (ph, pm, lbl)) in [(0, 5, "5p"), (0, 15, "15p"), (0, 30, "30p"), (1, 0, "1h")].into_iter().enumerate() {
                            let px = 158.0 + (i as f32) * 29.0;
                            rt.FillRoundedRectangle(&rrf(px, 174.0, 27.0, 23.0, 10.0), &b_elev);
                            draw_text(lbl, px, 174.0, 27.0, 23.0, 10.0, true, TextAlign::Center, &b_mut);
                            self.hits.push(HitRect { x: px, y: 174.0, w: 27.0, h: 23.0, action: PanelAction::CdPreset(ph, pm) });
                        }
                        // Countdown buttons
                        let cdbtns = [
                            (26.0, 98.0, if sim.cd_running { "Tạm dừng" } else { "Bắt đầu" }, true, PanelAction::CdToggle),
                            (130.0, 74.0, "Đặt lại", false, PanelAction::CdReset),
                            (210.0, 60.0, "Test", false, PanelAction::CdTest),
                        ];
                        for (bx, bw, lbl, pri, act) in cdbtns {
                            rt.FillRoundedRectangle(&rrf(bx, 202.0, bw, 24.0, 12.0), if pri { &b_acc } else { &b_elev });
                            draw_text(lbl, bx, 202.0, bw, 24.0, 11.0, true, TextAlign::Center, if pri { &b_afg } else { &b_ink });
                            self.hits.push(HitRect { x: bx, y: 202.0, w: bw, h: 24.0, action: act });
                        }
                        let cd_pct = (sim.cd_sec as f32 / cfg_cd_sec as f32).clamp(0.0, 1.0);
                        rt.FillRectangle(&rf(16.0, 231.0, cw, 3.0), &b_track);
                        rt.FillRectangle(&rf(16.0, 231.0, cw * cd_pct, 3.0), &b_acc);

                        // Eye break card (right)
                        let ex = 288.0f32;
                        let ew = 192.0f32;
                        rt.FillRoundedRectangle(&rrf(ex, 118.0, ew, 116.0, 15.0), if sim.eye_running { &b_asoft } else { &b_card });
                        rt.DrawRoundedRectangle(&rrf(ex, 118.0, ew, 116.0, 15.0), if sim.eye_running { &b_acc } else { &b_bd }, 0.8, None);
                        draw_text("Nghỉ mắt 20-20-20", ex + 10.0, 124.0, 134.0, 18.0, 11.2, false, TextAlign::Left, &b_mut);
                        draw_text(if sim.eye_running { "Chạy" } else { "Tắt" }, ex + 142.0, 124.0, 40.0, 18.0, 10.8, sim.eye_running, TextAlign::Right, if sim.eye_running { &b_grn } else { &b_mut });
                        draw_mono(&fmt_sec(sim.eye_sec), ex + 10.0, 142.0, ew - 20.0, 28.0, 20.0, true, TextAlign::Left, &b_ink);
                        draw_text("Nhìn xa 6m trong 20s", ex + 10.0, 174.0, ew - 20.0, 20.0, 10.8, false, TextAlign::Left, &b_mut);
                        rt.FillRoundedRectangle(&rrf(ex + 10.0, 202.0, 108.0, 24.0, 12.0), &b_acc);
                        draw_text(if sim.eye_running { "Tạm dừng" } else { "Bắt đầu" }, ex + 10.0, 202.0, 108.0, 24.0, 11.0, true, TextAlign::Center, &b_afg);
                        self.hits.push(HitRect { x: ex + 10.0, y: 202.0, w: 108.0, h: 24.0, action: PanelAction::EyeToggle });
                        rt.FillRoundedRectangle(&rrf(ex + 124.0, 202.0, 58.0, 24.0, 12.0), &b_elev);
                        draw_text("Test", ex + 124.0, 202.0, 58.0, 24.0, 11.0, true, TextAlign::Center, &b_ink);
                        self.hits.push(HitRect { x: ex + 124.0, y: 202.0, w: 58.0, h: 24.0, action: PanelAction::EyeTest });
                        let eye_pct = (sim.eye_sec as f32 / (20.0 * 60.0)).clamp(0.0, 1.0);
                        rt.FillRectangle(&rf(ex, 231.0, ew, 3.0), &b_track);
                        rt.FillRectangle(&rf(ex, 231.0, ew * eye_pct, 3.0), &b_acc);

                        // Sound bar
                        rt.FillRoundedRectangle(&rrf(16.0, 242.0, PANEL_W - 32.0, 36.0, 12.0), &b_card);
                        rt.DrawRoundedRectangle(&rrf(16.0, 242.0, PANEL_W - 32.0, 36.0, 12.0), &b_bd, 0.7, None);
                        draw_switch(26.0, 252.0, cfg.sound_on, true);
                        draw_text("Âm báo", 62.0, 242.0, 60.0, 36.0, 11.5, true, TextAlign::Left, if cfg.sound_on { &b_ink } else { &b_mut });
                        self.hits.push(HitRect { x: 22.0, y: 243.0, w: 100.0, h: 34.0, action: PanelAction::ToggleSound });
                        rt.FillRoundedRectangle(&rrf(128.0, 246.0, 264.0, 28.0, 8.0), &b_elev);
                        draw_text(&format!("{} ▾", cfg.sound_type.label()), 138.0, 246.0, 244.0, 28.0, 11.5, false, TextAlign::Left, &b_ink);
                        self.hits.push(HitRect { x: 128.0, y: 246.0, w: 264.0, h: 28.0, action: PanelAction::CycleSound });
                        rt.FillRoundedRectangle(&rrf(398.0, 246.0, 74.0, 28.0, 14.0), &b_elev);
                        draw_text("Thử âm", 398.0, 246.0, 74.0, 28.0, 11.0, true, TextAlign::Center, &b_acc);
                        self.hits.push(HitRect { x: 398.0, y: 246.0, w: 74.0, h: 28.0, action: PanelAction::TestSound });

                        // Reminder rows (pill toggle switches — NO checkboxes!)
                        let max_show = 4;
                        for (idx, r) in cfg.reminders.iter().take(max_show).enumerate() {
                            let ry = 286.0 + (idx as f32) * 36.0;
                            rt.FillRoundedRectangle(&rrf(16.0, ry, PANEL_W - 32.0, 32.0, 11.0), &b_card);
                            rt.DrawRoundedRectangle(&rrf(16.0, ry, PANEL_W - 32.0, 32.0, 11.0), &b_bd, 0.6, None);
                            draw_mono(&r.time, 26.0, ry, 54.0, 32.0, 12.5, true, TextAlign::Left, if r.on { &b_acc } else { &b_mut });
                            draw_text(&r.text, 84.0, ry, 232.0, 32.0, 11.5, false, TextAlign::Left, if r.on { &b_ink } else { &b_mut });
                            let rep = if r.repeat == RepeatMode::Daily { "Hàng ngày" } else { "1 lần" };
                            rt.FillRoundedRectangle(&rrf(322.0, ry + 6.0, 72.0, 20.0, 10.0), &b_track);
                            draw_text(rep, 322.0, ry + 6.0, 72.0, 20.0, 10.0, false, TextAlign::Center, &b_mut);
                            draw_switch(402.0, ry + 8.0, r.on, true);
                            self.hits.push(HitRect { x: 398.0, y: ry, w: 38.0, h: 32.0, action: PanelAction::ToggleReminder(r.id) });
                            draw_text("×", 444.0, ry, 26.0, 32.0, 14.5, true, TextAlign::Center, &b_mut);
                            self.hits.push(HitRect { x: 442.0, y: ry, w: 28.0, h: 32.0, action: PanelAction::DeleteReminder(r.id) });
                        }
                        if cfg.reminders.is_empty() {
                            draw_text("Chưa có lịch nhắc — thêm ở bên dưới.", 16.0, 320.0, PANEL_W - 32.0, 28.0, 12.0, false, TextAlign::Center, &b_mut);
                        }

                        // Native EDIT inputs are positioned at y = 436; render Repeat & Add buttons.
                        rt.FillRoundedRectangle(&rrf(328.0, 436.0, 74.0, 30.0, 9.0), &b_track);
                        let rep_lbl = if self.new_rem_repeat == RepeatMode::Daily { "Hàng ngày" } else { "1 lần" };
                        draw_text(rep_lbl, 328.0, 436.0, 74.0, 30.0, 10.5, false, TextAlign::Center, &b_ink);
                        self.hits.push(HitRect {
                            x: 328.0, y: 436.0, w: 74.0, h: 30.0,
                            action: PanelAction::ToggleNewRepeat,
                        });
                        rt.FillRoundedRectangle(&rrf(408.0, 436.0, 72.0, 30.0, 15.0), &b_acc);
                        draw_text("+ Thêm", 408.0, 436.0, 72.0, 30.0, 11.5, true, TextAlign::Center, &b_afg);
                        self.hits.push(HitRect { x: 408.0, y: 436.0, w: 72.0, h: 30.0, action: PanelAction::AddReminder });

                        rt.FillRoundedRectangle(&rrf(16.0, 474.0, PANEL_W - 32.0, 34.0, 17.0), &b_elev);
                        rt.DrawRoundedRectangle(&rrf(16.0, 474.0, PANEL_W - 32.0, 34.0, 17.0), &b_bd, 0.7, None);
                        draw_text("Thử nhắc việc ngay (có âm báo)", 16.0, 474.0, PANEL_W - 32.0, 34.0, 12.0, true, TextAlign::Center, &b_ink);
                        self.hits.push(HitRect { x: 16.0, y: 474.0, w: PANEL_W - 32.0, h: 34.0, action: PanelAction::DemoReminder });
                    }
                },
                PanelState::Empty => {
                    rt.FillRoundedRectangle(&rrf(16.0, 76.0, PANEL_W - 32.0, 434.0, 16.0), &b_card);
                    draw_text("LẦN CHẠY ĐẦU", 36.0, 204.0, 240.0, 22.0, 12.0, true, TextAlign::Left, &b_grn);
                    draw_text("Chưa có lịch nhắc hay dữ liệu", 36.0, 232.0, PANEL_W - 72.0, 28.0, 16.5, true, TextAlign::Left, &b_ink);
                    draw_text("Mèo đã sẵn sàng chạy trên taskbar. Hãy chọn 1–3 bé, thả cá hoặc thêm lịch nhắc nhé!", 36.0, 268.0, PANEL_W - 72.0, 52.0, 12.8, false, TextAlign::Left, &b_mut);
                    rt.FillRoundedRectangle(&rrf(36.0, 330.0, 180.0, 34.0, 17.0), &b_acc);
                    draw_text("Bắt đầu sử dụng", 36.0, 330.0, 180.0, 34.0, 12.0, true, TextAlign::Center, &b_afg);
                    self.hits.push(HitRect { x: 36.0, y: 330.0, w: 180.0, h: 34.0, action: PanelAction::BackToNormal });
                }
                PanelState::Updating => {
                    let cur_ver = env!("CARGO_PKG_VERSION");
                    let t = self.bg_time;

                    // Determine visual theme & step index for the unified Update Center
                    let (is_err, is_ok, is_busy, step_idx, target_ver) = match upd_state {
                        UpdateState::Idle | UpdateState::Checking => (false, false, true, 0usize, None),
                        UpdateState::UpToDate { .. } => (false, true, false, 4usize, None),
                        UpdateState::Available(m) => (false, false, false, 1usize, Some(m.version.as_str())),
                        UpdateState::Downloading { version, .. } => (false, false, true, 1usize, Some(version.as_str())),
                        UpdateState::Verifying { version } => (false, false, true, 2usize, Some(version.as_str())),
                        UpdateState::Installing { version } => (false, false, true, 3usize, Some(version.as_str())),
                        UpdateState::Ready(v) => (false, true, false, 4usize, Some(v.as_str())),
                        UpdateState::Error(_) => (true, false, false, 0usize, None),
                    };

                    let status_col = if is_err {
                        err_c
                    } else if is_ok {
                        hex_cf(0x34d399, 1.0)
                    } else {
                        hex_cf(accent, 1.0)
                    };
                    let b_st = make_brush(&rt, status_col).unwrap_or_else(|_| b_acc.clone());
                    let b_st_soft = make_brush(
                        &rt,
                        D2D1_COLOR_F {
                            r: status_col.r,
                            g: status_col.g,
                            b: status_col.b,
                            a: if dark { 0.16 } else { 0.12 },
                        },
                    )
                    .unwrap_or_else(|_| b_asoft.clone());

                    // 1. Top Hero Card (y = 76..190)
                    rt.FillRoundedRectangle(&rrf(16.0, 76.0, PANEL_W - 32.0, 114.0, 16.0), &b_card);
                    rt.DrawRoundedRectangle(
                        &rrf(16.0, 76.0, PANEL_W - 32.0, 114.0, 16.0),
                        if is_err || is_ok { &b_st } else { &b_bd },
                        if is_err || is_ok { 0.9 } else { 0.7 },
                        None,
                    );

                    // Animated circular status emblem on left (center 64, 133)
                    let ecx = 64.0f32;
                    let ecy = 133.0f32;
                    let pulse = 1.0 + 0.05 * (t * 3.2).sin();
                    rt.FillEllipse(&el(ecx, ecy, 29.0 * pulse, 29.0 * pulse), &b_st_soft);
                    rt.DrawEllipse(&el(ecx, ecy, 25.0, 25.0), &b_bd, 1.0, None);

                    if is_busy {
                        // Smooth spinning arc ring (14 segments)
                        let segs = 14;
                        let base_a = t * 4.4;
                        for k in 0..segs {
                            let frac = k as f32 / segs as f32;
                            let a0 = base_a + frac * 3.8;
                            let a1 = a0 + 0.28;
                            let p0 = crate::renderer::pt(ecx + a0.cos() * 25.0, ecy + a0.sin() * 25.0);
                            let p1 = crate::renderer::pt(ecx + a1.cos() * 25.0, ecy + a1.sin() * 25.0);
                            if let Ok(sb) = make_brush(
                                &rt,
                                D2D1_COLOR_F {
                                    r: status_col.r,
                                    g: status_col.g,
                                    b: status_col.b,
                                    a: (0.2 + 0.8 * frac).clamp(0.0, 1.0),
                                },
                            ) {
                                rt.DrawLine(p0, p1, &sb, 2.8, &renderer.stroke_round);
                            }
                        }
                        // Inner download arrow
                        rt.DrawLine(crate::renderer::pt(ecx, ecy - 8.0), crate::renderer::pt(ecx, ecy + 7.0), &b_st, 2.2, &renderer.stroke_round);
                        rt.DrawLine(crate::renderer::pt(ecx - 6.0, ecy + 2.0), crate::renderer::pt(ecx, ecy + 8.0), &b_st, 2.2, &renderer.stroke_round);
                        rt.DrawLine(crate::renderer::pt(ecx + 6.0, ecy + 2.0), crate::renderer::pt(ecx, ecy + 8.0), &b_st, 2.2, &renderer.stroke_round);
                    } else if is_ok {
                        rt.FillEllipse(&el(ecx, ecy, 22.0, 22.0), &b_st);
                        rt.DrawLine(crate::renderer::pt(ecx - 8.0, ecy + 1.0), crate::renderer::pt(ecx - 2.0, ecy + 7.0), &b_wht, 2.6, &renderer.stroke_round);
                        rt.DrawLine(crate::renderer::pt(ecx - 2.0, ecy + 7.0), crate::renderer::pt(ecx + 9.0, ecy - 6.0), &b_wht, 2.6, &renderer.stroke_round);
                    } else if is_err {
                        rt.FillEllipse(&el(ecx, ecy, 22.0, 22.0), &b_st);
                        rt.DrawLine(crate::renderer::pt(ecx, ecy - 8.0), crate::renderer::pt(ecx, ecy + 2.0), &b_wht, 2.8, &renderer.stroke_round);
                        rt.FillEllipse(&el(ecx, ecy + 7.5, 1.8, 1.8), &b_wht);
                    } else {
                        // Update available: happy bouncing cat emblem!
                        let bounce = ((t * 4.0).sin().abs()) * 3.5;
                        draw_style_cat(&rt, renderer, active_cat.style_idx, active_cat.pal_idx, ecx, ecy + 18.0 - bounce, 0.78, 1.0, t, CatMood::Happy, 0.0, 0.0, dark, false);
                    }

                    // Hero text + version pill comparison
                    let (kicker, headline) = match upd_state {
                        UpdateState::Idle | UpdateState::Checking => ("TRUNG TÂM CẬP NHẬT", "Đang kiểm tra phiên bản mới..."),
                        UpdateState::Available(_) => ("CÓ BẢN CẬP NHẬT MỚI", "Sẵn sàng nâng cấp ngay"),
                        UpdateState::Downloading { .. } => ("ĐANG TẢI XUỐNG", "Đang tải tệp cài đặt qua HTTPS"),
                        UpdateState::Verifying { .. } => ("ĐANG XÁC THỰC", "Đối chiếu chữ ký SHA-256"),
                        UpdateState::Installing { .. } => ("ĐANG CÀI ĐẶT", "Thay thế tệp nguyên tử an toàn"),
                        UpdateState::Ready(_) => ("HOÀN TẤT", "Cập nhật xong — đang khởi động lại"),
                        UpdateState::UpToDate { .. } => ("ĐÃ MỚI NHẤT", "Bạn đang dùng phiên bản mới nhất"),
                        UpdateState::Error(_) => ("CẬP NHẬT THẤT BẠI", "Không thể hoàn tất cập nhật"),
                    };
                    draw_text(kicker, 108.0, 92.0, 340.0, 16.0, 10.5, true, TextAlign::Left, &b_st);
                    draw_text(headline, 108.0, 110.0, 356.0, 26.0, 16.0, true, TextAlign::Left, &b_ink);

                    // Version comparison pills
                    rt.FillRoundedRectangle(&rrf(108.0, 144.0, 74.0, 24.0, 12.0), &b_track);
                    draw_mono(&format!("v{cur_ver}"), 108.0, 144.0, 74.0, 24.0, 11.2, true, TextAlign::Center, &b_mut);
                    if let Some(nv) = target_ver {
                        draw_text("→", 184.0, 144.0, 22.0, 24.0, 13.0, true, TextAlign::Center, &b_mut);
                        rt.FillRoundedRectangle(&rrf(208.0, 144.0, 82.0, 24.0, 12.0), &b_st_soft);
                        rt.DrawRoundedRectangle(&rrf(208.0, 144.0, 82.0, 24.0, 12.0), &b_st, 0.8, None);
                        draw_mono(&format!("v{nv}"), 208.0, 144.0, 82.0, 24.0, 11.4, true, TextAlign::Center, &b_st);
                    } else if is_ok {
                        rt.FillRoundedRectangle(&rrf(190.0, 144.0, 98.0, 24.0, 12.0), &b_st_soft);
                        draw_text("✓ Mới nhất", 190.0, 144.0, 98.0, 24.0, 11.0, true, TextAlign::Center, &b_grn);
                    } else if is_busy {
                        draw_text("GitHub Releases · HTTPS", 192.0, 144.0, 220.0, 24.0, 11.2, false, TextAlign::Left, &b_mut);
                    }

                    // 2. 4-Step Visual Pipeline Stepper (y = 198..258)
                    rt.FillRoundedRectangle(&rrf(16.0, 198.0, PANEL_W - 32.0, 60.0, 14.0), &b_card);
                    rt.DrawRoundedRectangle(&rrf(16.0, 198.0, PANEL_W - 32.0, 60.0, 14.0), &b_bd, 0.6, None);
                    let steps = ["Kiểm tra", "Tải về", "SHA-256", "Cài đặt"];
                    let sx0 = 66.0f32;
                    let s_span = (PANEL_W - 132.0) / 3.0;
                    let sy = 219.0f32;
                    // Connector lines
                    for i in 0..3 {
                        let x1 = sx0 + (i as f32) * s_span + 11.0;
                        let x2 = sx0 + ((i + 1) as f32) * s_span - 11.0;
                        let done = !is_err && step_idx > i;
                        rt.DrawLine(
                            crate::renderer::pt(x1, sy),
                            crate::renderer::pt(x2, sy),
                            if done { &b_grn } else { &b_track },
                            2.4,
                            &renderer.stroke_round,
                        );
                    }
                    for (i, slbl) in steps.iter().enumerate() {
                        let nx = sx0 + (i as f32) * s_span;
                        let done = !is_err && step_idx > i;
                        let active = !is_err && step_idx == i && (is_busy || matches!(upd_state, UpdateState::Available(_)));
                        if done {
                            rt.FillEllipse(&el(nx, sy, 9.5, 9.5), &b_grn);
                            draw_text("✓", nx - 8.0, sy - 8.0, 16.0, 16.0, 9.5, true, TextAlign::Center, &b_wht);
                        } else if active {
                            let rp = 12.0 + 2.0 * (t * 4.5).sin();
                            rt.FillEllipse(&el(nx, sy, rp, rp), &b_asoft);
                            rt.FillEllipse(&el(nx, sy, 8.5, 8.5), &b_acc);
                            draw_mono(&format!("{}", i + 1), nx - 8.0, sy - 8.0, 16.0, 16.0, 9.2, true, TextAlign::Center, &b_afg);
                        } else {
                            rt.FillEllipse(&el(nx, sy, 8.5, 8.5), &b_track);
                            draw_mono(&format!("{}", i + 1), nx - 8.0, sy - 8.0, 16.0, 16.0, 9.0, false, TextAlign::Center, &b_mut);
                        }
                        draw_text(
                            slbl,
                            nx - 42.0,
                            234.0,
                            84.0,
                            18.0,
                            10.6,
                            done || active,
                            TextAlign::Center,
                            if done { &b_grn } else if active { &b_ink } else { &b_mut },
                        );
                    }

                    // 3. Context Detail Card (y = 266..440)
                    rt.FillRoundedRectangle(&rrf(16.0, 266.0, PANEL_W - 32.0, 174.0, 16.0), &b_card);
                    rt.DrawRoundedRectangle(
                        &rrf(16.0, 266.0, PANEL_W - 32.0, 174.0, 16.0),
                        if is_err { &b_st } else { &b_bd },
                        0.7,
                        None,
                    );

                    match upd_state {
                        UpdateState::Available(m) => {
                            draw_text(&format!("Có gì mới ở v{}", m.version), 32.0, 278.0, 260.0, 22.0, 13.0, true, TextAlign::Left, &b_ink);
                            rt.FillRoundedRectangle(&rrf(354.0, 278.0, 110.0, 21.0, 10.5), &b_asoft);
                            draw_text("HTTPS · SHA-256", 354.0, 278.0, 110.0, 21.0, 9.8, true, TextAlign::Center, &b_acc);

                            rt.FillRoundedRectangle(&rrf(30.0, 308.0, PANEL_W - 60.0, 96.0, 11.0), &b_elev);
                            let notes = if m.notes.trim().is_empty() {
                                "Cải thiện hiệu năng, độ mượt và sửa lỗi nhỏ."
                            } else {
                                m.notes.trim()
                            };
                            draw_text(notes, 42.0, 316.0, PANEL_W - 84.0, 80.0, 12.0, false, TextAlign::Left, &b_ink);
                            draw_text("Cấu hình, tên các bé mèo & lịch nhắc của bạn sẽ được giữ nguyên.", 32.0, 412.0, PANEL_W - 64.0, 20.0, 11.0, false, TextAlign::Left, &b_mut);
                        }
                        UpdateState::Downloading { downloaded, total, .. } => {
                            let pct = if *total > 0 {
                                ((*downloaded as f32 / *total as f32) * 100.0).clamp(0.0, 100.0)
                            } else {
                                0.0
                            };
                            draw_text("Tiến độ tải xuống", 32.0, 286.0, 200.0, 22.0, 12.8, true, TextAlign::Left, &b_ink);
                            draw_mono(&format!("{:.0}%", pct), 360.0, 284.0, 104.0, 24.0, 15.0, true, TextAlign::Right, &b_acc);

                            // Progress bar track + fill + animated shimmer
                            let bx = 32.0f32;
                            let by = 320.0f32;
                            let bw = PANEL_W - 64.0;
                            rt.FillRoundedRectangle(&rrf(bx, by, bw, 12.0, 6.0), &b_track);
                            let fw = if *total > 0 { (bw * (pct / 100.0)).max(12.0) } else { bw * 0.35 };
                            let fx = if *total > 0 { bx } else { bx + ((t * 180.0) % (bw - fw)) };
                            rt.FillRoundedRectangle(&rrf(fx, by, fw, 12.0, 6.0), &b_acc);
                            if *total > 0 && fw > 36.0 {
                                let shim_x = bx + ((t * 210.0) % (fw - 28.0));
                                if let Ok(sh) = make_brush(&rt, hex_cf(0xffffff, 0.32)) {
                                    rt.FillRoundedRectangle(&rrf(shim_x, by + 2.0, 28.0, 8.0, 4.0), &sh);
                                }
                            }
                            let dl_mb = (*downloaded as f64) / (1024.0 * 1024.0);
                            let stat = if *total > 0 {
                                let tot_mb = (*total as f64) / (1024.0 * 1024.0);
                                format!("{dl_mb:.2} MB / {tot_mb:.2} MB")
                            } else {
                                format!("Đã tải {dl_mb:.2} MB...")
                            };
                            draw_mono(&stat, 32.0, 344.0, 240.0, 20.0, 11.8, true, TextAlign::Left, &b_mut);
                            draw_text("GitHub Releases", 290.0, 344.0, 174.0, 20.0, 11.2, false, TextAlign::Right, &b_mut);
                            draw_text("Sau khi tải xong, app sẽ tự đối chiếu SHA-256 và thay file nguyên tử có bản sao lưu.", 32.0, 382.0, PANEL_W - 64.0, 40.0, 11.4, false, TextAlign::Left, &b_mut);
                        }
                        UpdateState::Idle | UpdateState::Checking | UpdateState::Verifying { .. } | UpdateState::Installing { .. } => {
                            let (st_title, st_desc, fixed_pct) = match upd_state {
                                UpdateState::Verifying { .. } => ("Đang kiểm tra mã băm SHA-256", "Đảm bảo tệp tải về nguyên vẹn, không bị chỉnh sửa trước khi cài.", Some(86.0f32)),
                                UpdateState::Installing { .. } => ("Đang hoán đổi tệp an toàn", "Tự động sao lưu bản cũ (.bak) và thay thế tệp thực thi mới.", Some(96.0f32)),
                                _ => ("Đang kết nối GitHub Releases", "Kiểm tra manifest.json mới nhất qua kết nối HTTPS bảo mật...", None),
                            };
                            draw_text(st_title, 32.0, 290.0, PANEL_W - 64.0, 22.0, 13.0, true, TextAlign::Left, &b_ink);
                            let bx = 32.0f32;
                            let by = 326.0f32;
                            let bw = PANEL_W - 64.0;
                            rt.FillRoundedRectangle(&rrf(bx, by, bw, 10.0, 5.0), &b_track);
                            if let Some(p) = fixed_pct {
                                rt.FillRoundedRectangle(&rrf(bx, by, bw * (p / 100.0), 10.0, 5.0), &b_acc);
                            } else {
                                let seg_w = bw * 0.32;
                                let u = (t * 0.85) % 1.0;
                                let ease = 0.5 - 0.5 * (u * std::f32::consts::TAU).cos();
                                rt.FillRoundedRectangle(&rrf(bx + ease * (bw - seg_w), by, seg_w, 10.0, 5.0), &b_acc);
                            }
                            draw_text(st_desc, 32.0, 354.0, PANEL_W - 64.0, 56.0, 11.8, false, TextAlign::Left, &b_mut);
                        }
                        UpdateState::Ready(v) => {
                            draw_text(&format!("Đã cài đặt thành công v{v}!"), 32.0, 290.0, PANEL_W - 64.0, 24.0, 13.5, true, TextAlign::Left, &b_grn);
                            rt.FillRoundedRectangle(&rrf(32.0, 326.0, PANEL_W - 64.0, 10.0, 5.0), &b_grn);
                            draw_text("Ứng dụng sẽ tự đóng và mở lại phiên bản mới trong giây lát. Mọi cài đặt đều được giữ nguyên.", 32.0, 354.0, PANEL_W - 64.0, 56.0, 11.8, false, TextAlign::Left, &b_mut);
                        }
                        UpdateState::UpToDate { .. } => {
                            let rows = [
                                ("Phiên bản hiện tại", format!("v{cur_ver}")),
                                ("Nguồn cập nhật", "GitHub Releases (HTTPS)".to_string()),
                                ("Cơ chế bảo mật", "SHA-256 · Hoàn tác tự động".to_string()),
                            ];
                            for (i, (k, v)) in rows.iter().enumerate() {
                                let ry = 282.0 + (i as f32) * 46.0;
                                rt.FillRoundedRectangle(&rrf(30.0, ry, PANEL_W - 60.0, 38.0, 10.0), &b_elev);
                                draw_text(k, 42.0, ry, 180.0, 38.0, 11.8, false, TextAlign::Left, &b_mut);
                                draw_text(v, 224.0, ry, 230.0, 38.0, 12.0, true, TextAlign::Right, &b_ink);
                            }
                        }
                        UpdateState::Error(msg) => {
                            draw_text("Chi tiết lỗi", 32.0, 280.0, 200.0, 20.0, 12.2, true, TextAlign::Left, &b_st);
                            rt.FillRoundedRectangle(&rrf(30.0, 306.0, PANEL_W - 60.0, 86.0, 11.0), &b_st_soft);
                            draw_text(msg, 42.0, 314.0, PANEL_W - 84.0, 70.0, 11.8, true, TextAlign::Left, &b_ink);
                            draw_text("Bản hiện tại, tên các bé mèo và lịch nhắc của bạn hoàn toàn an toàn.", 32.0, 404.0, PANEL_W - 64.0, 24.0, 11.2, false, TextAlign::Left, &b_mut);
                        }
                    }

                    // 4. Bottom Action Bar (y = 452..494)
                    match upd_state {
                        UpdateState::Available(_) => {
                            rt.FillRoundedRectangle(&rrf(16.0, 452.0, 268.0, 40.0, 20.0), &b_acc);
                            draw_text("Cập nhật ngay", 16.0, 452.0, 268.0, 40.0, 13.0, true, TextAlign::Center, &b_afg);
                            self.hits.push(HitRect { x: 16.0, y: 452.0, w: 268.0, h: 40.0, action: PanelAction::StartUpdateDownload });

                            rt.FillRoundedRectangle(&rrf(294.0, 452.0, 186.0, 40.0, 20.0), &b_elev);
                            rt.DrawRoundedRectangle(&rrf(294.0, 452.0, 186.0, 40.0, 20.0), &b_bd, 0.7, None);
                            draw_text("Để sau", 294.0, 452.0, 186.0, 40.0, 12.5, true, TextAlign::Center, &b_ink);
                            self.hits.push(HitRect { x: 294.0, y: 452.0, w: 186.0, h: 40.0, action: PanelAction::BackToNormal });
                        }
                        UpdateState::Error(_) => {
                            rt.FillRoundedRectangle(&rrf(16.0, 452.0, 226.0, 40.0, 20.0), &b_acc);
                            draw_text("Thử lại", 16.0, 452.0, 226.0, 40.0, 13.0, true, TextAlign::Center, &b_afg);
                            self.hits.push(HitRect { x: 16.0, y: 452.0, w: 226.0, h: 40.0, action: PanelAction::RetryUpdate });

                            rt.FillRoundedRectangle(&rrf(252.0, 452.0, 228.0, 40.0, 20.0), &b_elev);
                            rt.DrawRoundedRectangle(&rrf(252.0, 452.0, 228.0, 40.0, 20.0), &b_bd, 0.7, None);
                            draw_text("Quay lại", 252.0, 452.0, 228.0, 40.0, 12.5, true, TextAlign::Center, &b_ink);
                            self.hits.push(HitRect { x: 252.0, y: 452.0, w: 228.0, h: 40.0, action: PanelAction::BackToNormal });
                        }
                        UpdateState::UpToDate { .. } => {
                            rt.FillRoundedRectangle(&rrf(16.0, 452.0, 226.0, 40.0, 20.0), &b_elev);
                            rt.DrawRoundedRectangle(&rrf(16.0, 452.0, 226.0, 40.0, 20.0), &b_bd, 0.7, None);
                            draw_text("Kiểm tra lại", 16.0, 452.0, 226.0, 40.0, 12.5, true, TextAlign::Center, &b_ink);
                            self.hits.push(HitRect { x: 16.0, y: 452.0, w: 226.0, h: 40.0, action: PanelAction::RetryUpdate });

                            rt.FillRoundedRectangle(&rrf(252.0, 452.0, 228.0, 40.0, 20.0), &b_acc);
                            draw_text("Quay lại", 252.0, 452.0, 228.0, 40.0, 13.0, true, TextAlign::Center, &b_afg);
                            self.hits.push(HitRect { x: 252.0, y: 452.0, w: 228.0, h: 40.0, action: PanelAction::BackToNormal });
                        }
                        UpdateState::Ready(_) => {
                            rt.FillRoundedRectangle(&rrf(16.0, 452.0, PANEL_W - 32.0, 40.0, 20.0), &b_st_soft);
                            draw_text("Đang khởi động lại phiên bản mới...", 16.0, 452.0, PANEL_W - 32.0, 40.0, 12.5, true, TextAlign::Center, &b_grn);
                        }
                        _ => {
                            rt.FillRoundedRectangle(&rrf(16.0, 452.0, PANEL_W - 32.0, 40.0, 20.0), &b_elev);
                            rt.DrawRoundedRectangle(&rrf(16.0, 452.0, PANEL_W - 32.0, 40.0, 20.0), &b_bd, 0.7, None);
                            draw_text("Ẩn xuống nền", 16.0, 452.0, PANEL_W - 32.0, 40.0, 12.5, true, TextAlign::Center, &b_ink);
                            self.hits.push(HitRect { x: 16.0, y: 452.0, w: PANEL_W - 32.0, h: 40.0, action: PanelAction::BackToNormal });
                        }
                    }
                }
            }

            // Footer
            rt.FillRectangle(&rf(1.0, PANEL_H - 34.0, PANEL_W - 2.0, 0.8), &b_bd);
            draw_text(cfg_loc.footer_label(), 16.0, PANEL_H - 33.0, 270.0, 32.0, 11.2, false, TextAlign::Left, &b_mut);
            let foot_r = format!("{fps} FPS · {} ♥", sim.total_pets);
            draw_mono(&foot_r, 296.0, PANEL_H - 33.0, 184.0, 32.0, 11.2, true, TextAlign::Right, &b_grn);

            // Button press highlight + expanding ripple rings
            if let Some(ref f) = self.press_flash {
                let u = (f.t / f.dur).clamp(0.0, 1.0);
                let a = (1.0 - u) * (1.0 - u);
                let rad = (f.h * 0.45).min(14.0);
                if let (Ok(fill_b), Ok(ring_b)) = (
                    make_brush(&rt, hex_cf(accent, a * if dark { 0.24 } else { 0.18 })),
                    make_brush(&rt, hex_cf(accent, a * 0.72)),
                ) {
                    rt.FillRoundedRectangle(&rrf(f.x, f.y, f.w, f.h, rad), &fill_b);
                    rt.DrawRoundedRectangle(&rrf(f.x, f.y, f.w, f.h, rad), &ring_b, 1.4, None);
                }
            }
            for r in &self.ripples {
                let u = (r.t / r.dur).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - u).powi(3);
                let rad = 5.0 + ease * 36.0;
                let a = (1.0 - u).powf(1.5);
                if let (Ok(rb), Ok(fb)) = (
                    make_brush(&rt, hex_cf(accent, a * 0.52)),
                    make_brush(&rt, hex_cf(accent, a * 0.16)),
                ) {
                    rt.FillEllipse(&el(r.x, r.y, rad * 0.65, rad * 0.65), &fb);
                    rt.DrawEllipse(&el(r.x, r.y, rad, rad), &rb, 1.6 * (1.0 - u * 0.5), None);
                }
            }

            if rt.EndDraw(None, None).is_err() {
                let _ = bind_dc(&self.surface.dc_rt, self.surface.hdc_mem, wp, hp);
            }
        }
        self.last_bg_draw = Instant::now();

        // BitBlt straight from memory DC to window DC.
        unsafe {
            let hdc_dst = windows::Win32::Graphics::Gdi::GetDC(self.hwnd);
            let _ = windows::Win32::Graphics::Gdi::BitBlt(
                hdc_dst,
                0,
                0,
                wp,
                hp,
                self.surface.hdc_mem,
                0,
                0,
                windows::Win32::Graphics::Gdi::SRCCOPY,
            );
            windows::Win32::Graphics::Gdi::ReleaseDC(self.hwnd, hdc_dst);
        }
    }
}

impl Drop for ControlPanel {
    fn drop(&mut self) {
        unsafe {
            if !self.edit_font.0.is_null() {
                let _ = DeleteObject(self.edit_font);
            }
            if !self.brush_edit_dark.0.is_null() {
                let _ = DeleteObject(self.brush_edit_dark);
            }
            if !self.brush_edit_light.0.is_null() {
                let _ = DeleteObject(self.brush_edit_light);
            }
            let _ = DestroyWindow(self.edit_time);
            let _ = DestroyWindow(self.edit_text);
            let _ = DestroyWindow(self.edit_cat_name);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
