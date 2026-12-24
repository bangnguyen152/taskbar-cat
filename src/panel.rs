use crate::config::{
    bond_level, parse_hhmm, AppConfig, ConfigLocation, MouseMode, ReminderItem, RepeatMode, ALL_DAYS,
    BOND_CHARMS, BOND_NAMES, BOND_STEPS,
};
use crate::overlay::LayeredSurface;
use crate::renderer::{
    bind_dc, cf, draw_seasonal_accessory, draw_style_cat, draw_toy, el, hex_cf, make_brush, mat_mul,
    mat_scale, mat_translate, pt, rf, rrf,
    D2DRenderer, TextAlign,
};
use crate::seasons::{
    has_headwear, holiday_meta, resolve_season_mode, season_display_label, ToyKind,
};
use crate::sim::{fmt_hms, fmt_sec, CatMood, CatState, PomoPhase, Simulation, Toy, POMO_ROUNDS};
use crate::styles::STYLES;
use crate::updater::UpdateState;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{ID2D1RenderTarget, D2D1_ANTIALIAS_MODE_ALIASED};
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
    SW_SHOW, SW_SHOWNA, SW_SHOWNOACTIVATE, WS_CHILD, WS_CLIPCHILDREN, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_TABSTOP, WM_SETFONT,
};

// Input field background as 0x00BBGGRR, matching `input_bg` in render().
const EDIT_BG_DARK: u32 = 0x001c1918;
const EDIT_BG_LIGHT: u32 = 0x00e9eef0;

pub const PANEL_W: f32 = 496.0;
pub const PANEL_H: f32 = 620.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTab {
    Ctrl,
    Cats,
    Rem,
    Focus,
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
    EyeToggle,
    ToggleSound,
    CycleSound,
    TestSound,
    ToggleReminder(u32),
    DeleteReminder(u32),
    SetNewRepeat(RepeatMode),
    ToggleNewDay(u8),
    EditReminder(u32),
    CancelEdit,
    SelectCharm(u8),
    PomoToggle,
    PomoSkip,
    PomoReset,
    PomoWorkDelta(i32),
    PomoBreakDelta(i32),
    /// 0 = time, 1 = reminder text, 2 = cat name
    FocusEdit(u8),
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
    /// Visible band (top, bottom) when the item lives in a scrolling list.
    clip: Option<(f32, f32)>,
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
        px >= self.x
            && px <= self.x + self.w
            && py >= self.y
            && py <= self.y + self.h
            && self.clip.is_none_or(|(top, bottom)| py >= top && py <= bottom)
    }
}

fn short_name(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_string();
    }
    format!("{}…", name.chars().take(max - 1).collect::<String>().trim_end())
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
    pub new_rem_days: u8,
    pub editing_rem: Option<u32>,
    pub rem_error: Option<&'static str>,
    pub scroll: f32,
    scroll_max: f32,
    pub kb_focus: Option<usize>,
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
            let _ = SendMessageW(edit_time, 0x00C5, WPARAM(5), LPARAM(0));
            let _ = SendMessageW(edit_text, 0x00C5, WPARAM(80), LPARAM(0));
            let _ = SendMessageW(
                edit_cat_name,
                0x00C5,
                WPARAM(crate::config::MAX_CAT_NAME_CHARS),
                LPARAM(0),
            );
            let _ = ShowWindow(edit_time, SW_HIDE);
            let _ = ShowWindow(edit_text, SW_HIDE);
            let _ = ShowWindow(edit_cat_name, SW_HIDE);
            let bd = CreateSolidBrush(COLORREF(EDIT_BG_DARK));
            let bl = CreateSolidBrush(COLORREF(EDIT_BG_LIGHT));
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
            new_rem_days: ALL_DAYS,
            editing_rem: None,
            rem_error: None,
            scroll: 0.0,
            scroll_max: 0.0,
            kb_focus: None,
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
                SetBkColor(hdc, COLORREF(EDIT_BG_DARK));
                self.brush_edit_dark
            } else {
                SetTextColor(hdc, COLORREF(0x002a170f)); // #0f172a
                SetBkColor(hdc, COLORREF(EDIT_BG_LIGHT));
                self.brush_edit_light
            }
        }
    }

    pub fn read_reminder_inputs(&self) -> std::result::Result<(String, String), &'static str> {
        let read_w = |h: HWND| -> String {
            let mut buf = [0u16; 128];
            let n = unsafe { GetWindowTextW(h, &mut buf) };
            String::from_utf16_lossy(&buf[..n.max(0) as usize]).trim().to_string()
        };
        let time = parse_hhmm(&read_w(self.edit_time)).ok_or("Giờ chưa đúng, ví dụ 9:30 hoặc 14h.")?;
        let text = read_w(self.edit_text);
        if text.is_empty() {
            return Err("Bạn chưa ghi cần nhắc việc gì.");
        }
        if self.new_rem_repeat == RepeatMode::Daily && self.new_rem_days == 0 {
            return Err("Chọn ít nhất một ngày trong tuần.");
        }
        Ok((time, text))
    }

    fn set_edit(hwnd: HWND, text: &str) {
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let _ = SetWindowTextW(hwnd, PCWSTR(wide.as_ptr()));
        }
    }

    pub fn begin_edit(&mut self, r: &ReminderItem) {
        self.editing_rem = Some(r.id);
        self.rem_error = None;
        self.new_rem_repeat = r.repeat;
        self.new_rem_days = r.days;
        Self::set_edit(self.edit_time, &r.time);
        Self::set_edit(self.edit_text, &r.text);
    }

    pub fn end_edit(&mut self) {
        self.editing_rem = None;
        self.rem_error = None;
        Self::set_edit(self.edit_text, "");
    }

    pub fn select_tab(&mut self, tab: PanelTab, selected_style: usize) {
        self.tab = tab;
        self.kb_focus = None;
        // Clamped to the real range during render.
        self.scroll = if tab == PanelTab::Cats { ((selected_style / 5) as f32 - 1.0).max(0.0) * 98.0 } else { 0.0 };
    }

    pub fn scroll_by(&mut self, dy: f32) {
        self.scroll = (self.scroll + dy).clamp(0.0, self.scroll_max);
    }

    /// Moves keyboard focus to the next control and scrolls it into view.
    pub fn move_focus(&mut self, back: bool) {
        let n = self.hits.len();
        if n == 0 {
            return;
        }
        let i = match (self.kb_focus, back) {
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
            (None, false) => 0,
            (None, true) => n - 1,
        };
        self.kb_focus = Some(i);
        let h = &self.hits[i];
        if let Some((top, bottom)) = h.clip {
            let dy = if h.y < top { h.y - top - 4.0 } else { (h.y + h.h + 4.0 - bottom).max(0.0) };
            self.scroll_by(dy);
        }
    }

    pub fn focused_action(&self) -> PanelAction {
        self.kb_focus.and_then(|i| self.hits.get(i)).map(|h| h.action.clone()).unwrap_or(PanelAction::None)
    }

    pub fn edit_by_index(&self, i: u8) -> HWND {
        match i {
            0 => self.edit_time,
            1 => self.edit_text,
            _ => self.edit_cat_name,
        }
    }

    pub fn owns(&self, hwnd: HWND) -> bool {
        [self.hwnd, self.edit_time, self.edit_text, self.edit_cat_name].contains(&hwnd)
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
            self.kb_focus = None;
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
            PanelTab::Focus => 3.0,
        }
    }

    #[allow(dead_code)]
    pub fn is_animating(&self) -> bool {
        (self.target_thumb() - self.thumb_pos).abs() > 0.004
    }

    pub fn step_animation(&mut self, dt: f32) -> bool {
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
        // Only the update screen has moving parts; the rest redraws when something changes.
        if self.view_state == PanelState::Updating {
            self.bg_time += dt;
            if self.last_bg_draw.elapsed() >= Duration::from_millis(20) {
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
                PanelTab::Ctrl | PanelTab::Focus => 0,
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
                let tx = (36.0 * self.scale).round() as i32;
                let ty = (451.0 * self.scale).round() as i32;
                let tw = (56.0 * self.scale).round() as i32;
                let th = (26.0 * self.scale).round() as i32;
                let mx = (112.0 * self.scale).round() as i32;
                let mw = (348.0 * self.scale).round() as i32;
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
                let nx = (80.0 * self.scale).round() as i32;
                let ny = (152.0 * self.scale).round() as i32;
                let nw = (288.0 * self.scale).round() as i32;
                let nh = (26.0 * self.scale).round() as i32;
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
        let panel_bg = if dark { hex_cf(0x202124, 1.0) } else { hex_cf(0xf5f3ef, 1.0) };
        let card_bg = if dark { hex_cf(0x2a2b2f, 1.0) } else { hex_cf(0xffffff, 1.0) };
        let card_elev = if dark { hex_cf(0x3b3c42, 1.0) } else { hex_cf(0xedeae4, 1.0) };
        let thumb_bg = if dark { hex_cf(0x45464d, 1.0) } else { hex_cf(0xffffff, 1.0) };
        let track_bg = if dark { hex_cf(0x18191c, 1.0) } else { hex_cf(0xe4e0d8, 1.0) };
        let input_bg = if dark { hex_cf(0x18191c, 1.0) } else { hex_cf(0xf0eee9, 1.0) };
        let border = if dark { hex_cf(0xffffff, 0.09) } else { hex_cf(0x2b2620, 0.11) };
        let ink = if dark { hex_cf(0xf2f1ee, 1.0) } else { hex_cf(0x23211e, 1.0) };
        let muted = if dark { hex_cf(0xadaeb4, 1.0) } else { hex_cf(0x635e57, 1.0) };
        let green = if dark { hex_cf(0x30d158, 1.0) } else { hex_cf(0x34c759, 1.0) };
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

            let (Ok(b_panel), Ok(b_card), Ok(b_elev), Ok(b_track), Ok(b_bd), Ok(b_ink), Ok(b_mut), Ok(b_grn), Ok(b_acc), Ok(b_asoft), Ok(b_afg), Ok(b_wht), Ok(b_thumb), Ok(b_input)) = (
                make_brush(&rt, panel_bg),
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
                make_brush(&rt, thumb_bg),
                make_brush(&rt, input_bg),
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

            macro_rules! hit {
                ($x:expr, $y:expr, $w:expr, $h:expr, $act:expr) => {
                    self.hits.push(HitRect { x: $x, y: $y, w: $w, h: $h, action: $act, clip: None })
                };
            }

            let draw_switch = |x: f32, y: f32, on: bool| {
                rt.FillRoundedRectangle(&rrf(x, y, 34.0, 19.0, 9.5), if on { &b_grn } else { &b_elev });
                rt.FillEllipse(&el(if on { x + 24.5 } else { x + 9.5 }, y + 9.5, 7.0, 7.0), &b_wht);
            };
            let card = |x: f32, y: f32, w: f32, h: f32| {
                rt.FillRoundedRectangle(&rrf(x + 0.5, y + 0.5, w - 1.0, h - 1.0, 10.0), &b_card);
                rt.DrawRoundedRectangle(&rrf(x + 0.5, y + 0.5, w - 1.0, h - 1.0, 10.0), &b_bd, 0.8, None);
            };
            let button = |x: f32, y: f32, w: f32, h: f32, lbl: &str, primary: bool| {
                rt.FillRoundedRectangle(&rrf(x, y, w, h, 7.0), if primary { &b_acc } else { &b_elev });
                draw_text(lbl, x, y, w, h, 12.5, primary, TextAlign::Center, if primary { &b_afg } else { &b_ink });
            };
            let seg = |x: f32, y: f32, w: f32, h: f32, lbl: &str, on: bool| {
                if on {
                    rt.FillRoundedRectangle(&rrf(x, y, w, h, 6.0), &b_thumb);
                }
                draw_text(lbl, x, y, w, h, 12.5, on, TextAlign::Center, if on { &b_ink } else { &b_mut });
            };
            let stepper = |x: f32, y: f32, w: f32, val: &str| {
                rt.FillRoundedRectangle(&rrf(x, y, w, 30.0, 7.0), &b_elev);
                let my = y + 15.0;
                rt.DrawLine(pt(x + 12.0, my), pt(x + 21.0, my), &b_ink, 1.8, &renderer.stroke_round);
                rt.DrawLine(pt(x + w - 21.0, my), pt(x + w - 12.0, my), &b_ink, 1.8, &renderer.stroke_round);
                rt.DrawLine(pt(x + w - 16.5, my - 4.5), pt(x + w - 16.5, my + 4.5), &b_ink, 1.8, &renderer.stroke_round);
                draw_text(val, x + 28.0, y, w - 56.0, 30.0, 13.0, true, TextAlign::Center, &b_ink);
            };
            let chevron = |x: f32, y: f32, dx: f32| {
                rt.DrawLine(pt(x - 2.5 + dx, y - 4.5), pt(x + 2.0 + dx, y), &b_mut, 1.6, &renderer.stroke_round);
                rt.DrawLine(pt(x + 2.0 + dx, y), pt(x - 2.5 + dx, y + 4.5), &b_mut, 1.6, &renderer.stroke_round);
            };
            let swatches = |cy: f32| {
                for (i, pal) in st.pals.iter().enumerate() {
                    let cx = 343.5 + (i as f32) * 28.0;
                    let (Ok(main), Ok(second)) = (make_brush(&rt, cf(pal.a)), make_brush(&rt, cf(pal.b))) else { continue };
                    if i == active_cat.pal_idx {
                        rt.DrawEllipse(&el(cx, cy, 12.4, 12.4), &b_acc, 2.0, None);
                    }
                    rt.FillEllipse(&el(cx, cy, 9.4, 9.4), &main);
                    rt.FillEllipse(&el(cx + 3.6, cy + 3.6, 3.6, 3.6), &second);
                    rt.DrawEllipse(&el(cx, cy, 9.4, 9.4), &b_bd, 1.0, None);
                }
            };
            let scrollbar = |top: f32, bottom: f32, pos: f32, max: f32| {
                if max > 0.0 {
                    let view = bottom - top;
                    let len = (view * view / (view + max)).max(28.0);
                    rt.FillRoundedRectangle(&rrf(475.0, top, 5.0, view, 2.5), &b_track);
                    rt.FillRoundedRectangle(&rrf(475.0, top + (view - len) * pos / max, 5.0, len, 2.5), &b_mut);
                }
            };

            let shell_rr = rrf(0.5, 0.5, PANEL_W - 1.0, PANEL_H - 1.0, 10.0);
            rt.FillRoundedRectangle(&shell_rr, &b_panel);
            rt.DrawRoundedRectangle(&shell_rr, &b_bd, 1.0, None);

            // Header live cat avatar (click -> tab Chọn mèo)
            rt.FillRoundedRectangle(&rrf(16.0, 12.0, 40.0, 40.0, 12.0), &b_asoft);
            rt.DrawRoundedRectangle(&rrf(16.0, 12.0, 40.0, 40.0, 12.0), &b_bd, 0.7, None);
            draw_style_cat(&rt, renderer, active_cat.style_idx, active_cat.pal_idx, 36.0, 48.0, 0.78, 1.0, 0.4, CatMood::Sit, 0.0, 0.0, dark, active_cat.charm > 0 || has_headwear(cfg.season_fx, season, holiday));
            if cfg.season_fx || active_cat.charm > 0 {
                let mut prev = windows::Foundation::Numerics::Matrix3x2::default();
                rt.GetTransform(&mut prev);
                rt.SetTransform(&windows::Foundation::Numerics::Matrix3x2 { M11: 0.78 * self.scale, M22: 0.78 * self.scale, M31: 36.0 * self.scale, M32: 48.0 * self.scale, ..Default::default() });
                let mut fc = CatState::new(0, active_cat.style_idx, active_cat.pal_idx, 0.0);
                fc.jump_y = crate::sim::FOOT_Y;
                fc.mood = CatMood::Sit;
                fc.charm = active_cat.charm;
                draw_seasonal_accessory(&rt, renderer, &fc, cfg.season_fx, season, holiday, 0.4);
                rt.SetTransform(&prev);
            }
            hit!(16.0, 12.0, 40.0, 40.0, PanelAction::OpenCatsTab);

            // Header title & dynamic subtitle
            draw_text("Con Mèo Taskbar", 66.0, 12.0, 260.0, 24.0, 16.5, true, TextAlign::Left, &b_ink);
            let sub = if sim.meeting_mode {
                "Đang họp, mèo trốn rồi".to_string()
            } else if cfg.season_fx {
                let right = hmeta.as_ref().map(|m| m.label.to_string()).unwrap_or_else(|| format!("Mùa {}", season.label()));
                format!("{} bé · {right}", cfg.cat_count)
            } else {
                format!("{} bé · {} loại mèo", cfg.cat_count, STYLES.len())
            };
            draw_text(&sub, 66.0, 36.0, 280.0, 18.0, 12.0, false, TextAlign::Left, &b_mut);

            // Header circular icon buttons
            let hbtns = [
                (376.0, if dark { "" } else { "☾" }, PanelAction::ToggleTheme),
                (412.0, "↻", PanelAction::CheckUpdate),
                (448.0, "×", PanelAction::Close),
            ];
            for (bx, lbl, act) in hbtns {
                rt.FillEllipse(&el(bx + 16.0, 32.0, 16.0, 16.0), &b_card);
                rt.DrawEllipse(&el(bx + 16.0, 32.0, 16.0, 16.0), &b_bd, 0.7, None);
                draw_text(lbl, bx, 16.0, 32.0, 32.0, 15.0, true, TextAlign::Center, &b_ink);
                hit!(bx, 16.0, 32.0, 32.0, act);
            }
            if dark {
                // Sun, drawn by hand because the bundled font has no such glyph
                rt.FillEllipse(&el(392.0, 32.0, 3.6, 3.6), &b_ink);
                for i in 0..8 {
                    let (sn, cs) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                    rt.DrawLine(pt(392.0 + cs * 6.0, 32.0 + sn * 6.0), pt(392.0 + cs * 8.0, 32.0 + sn * 8.0), &b_ink, 1.6, &renderer.stroke_round);
                }
            }

            // Tabs with a sliding underline
            if self.view_state == PanelState::Normal {
                let tab_w = (PANEL_W - 32.0) / 4.0;
                rt.FillRectangle(&rf(1.0, 102.0, PANEL_W - 2.0, 0.8), &b_bd);
                let tabs = [
                    ("Điều khiển", PanelTab::Ctrl),
                    ("Chọn mèo", PanelTab::Cats),
                    ("Nhắc việc", PanelTab::Rem),
                    ("Tập trung", PanelTab::Focus),
                ];
                for (i, (label, tb)) in tabs.into_iter().enumerate() {
                    let tx = 16.0 + i as f32 * tab_w;
                    let active = self.tab == tb;
                    draw_text(label, tx, 66.0, tab_w, 35.0, 13.5, active, TextAlign::Center, if active { &b_ink } else { &b_mut });
                    if tb == PanelTab::Focus && (sim.cd_running || sim.eye_running || sim.pomo_running) {
                        rt.FillEllipse(&el(tx + tab_w - 12.0, 83.0, 3.0, 3.0), &b_acc);
                    }
                    hit!(tx, 66.0, tab_w, 36.0, PanelAction::SelectTab(tb));
                }
                rt.FillRoundedRectangle(&rrf(16.0 + self.thumb_pos * tab_w + 22.0, 100.0, tab_w - 44.0, 3.0, 1.5), &b_acc);
            }

            // Content body area (y = 118..513)
            match self.view_state {
                PanelState::Normal => match self.tab {
                    PanelTab::Ctrl => {
                        // How many cats, which one is being edited, fur colour
                        card(16.0, 112.0, 464.0, 94.0);
                        draw_text("Số bé trên taskbar", 28.0, 118.0, 220.0, 32.0, 13.5, false, TextAlign::Left, &b_ink);
                        rt.FillRoundedRectangle(&rrf(318.0, 119.0, 150.0, 30.0, 8.0), &b_track);
                        for i in 0..3 {
                            let n = i + 1;
                            let bx = 320.0 + (i as f32) * 48.7;
                            seg(bx, 121.0, 48.7, 26.0, &format!("{n} bé"), cfg.cat_count == n);
                            hit!(bx, 119.0, 48.7, 30.0, PanelAction::SetCatCount(n));
                        }
                        rt.FillRectangle(&rf(28.0, 156.0, 440.0, 0.8), &b_bd);
                        if cfg.cat_count > 1 {
                            for i in 0..cfg.cat_count {
                                let bx = 28.0 + (i as f32) * 94.0;
                                button(bx, 167.0, 88.0, 28.0, &short_name(&cfg.cat_name(i), 9), i == cfg.selected_slot);
                                hit!(bx, 167.0, 88.0, 28.0, PanelAction::SelectSlot(i));
                            }
                        } else {
                            draw_text(&format!("{} · {}", cfg.cat_name(0), st.name), 28.0, 164.0, 290.0, 34.0, 13.5, true, TextAlign::Left, &b_ink);
                        }
                        swatches(181.0);
                        for i in 0..st.pals.len() {
                            hit!(330.0 + (i as f32) * 28.0, 168.0, 27.0, 27.0, PanelAction::SelectPalette(i));
                        }

                        // Speed and mouse behaviour
                        card(16.0, 214.0, 464.0, 88.0);
                        draw_text("Tốc độ chạy", 28.0, 220.0, 130.0, 32.0, 13.5, false, TextAlign::Left, &b_ink);
                        let pct = ((cfg.speed - 0.5) / (2.4 - 0.5)).clamp(0.0, 1.0);
                        rt.FillRoundedRectangle(&rrf(164.0, 234.0, 250.0, 5.0, 2.5), &b_track);
                        rt.FillRoundedRectangle(&rrf(164.0, 234.0, (250.0 * pct).max(5.0), 5.0, 2.5), &b_acc);
                        let kx = 164.0 + 250.0 * pct;
                        rt.FillEllipse(&el(kx, 236.5, 8.5, 8.5), &b_acc);
                        rt.FillEllipse(&el(kx, 236.5, 3.6, 3.6), &b_card);
                        hit!(156.0, 222.0, 266.0, 29.0, PanelAction::SetSpeed(cfg.speed));
                        draw_mono(&format!("{:.1}×", cfg.speed), 420.0, 220.0, 48.0, 32.0, 13.0, true, TextAlign::Right, &b_ink);
                        hit!(424.0, 222.0, 46.0, 29.0, PanelAction::ResetSpeed);
                        rt.FillRoundedRectangle(&rrf(28.0, 260.0, 440.0, 32.0, 8.0), &b_track);
                        for (i, (mm, lbl)) in [
                            (MouseMode::Normal, "Mặc kệ chuột"),
                            (MouseMode::Chase, "Đuổi chuột"),
                            (MouseMode::Avoid, "Né chuột"),
                            (MouseMode::Through, "Bấm xuyên"),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let bx = 30.0 + (i as f32) * 109.0;
                            seg(bx, 262.0, 109.0, 28.0, lbl, cfg.mouse_mode == mm);
                            hit!(bx, 260.0, 109.0, 32.0, PanelAction::SetMouseMode(mm));
                        }

                        // Things to throw at the cats, drawn with the same art as on the taskbar
                        let gift = hmeta.as_ref().map(|m| m.item_kind).unwrap_or(ToyKind::Gift);
                        let gift_lbl = hmeta.as_ref().map(|m| m.short_btn).unwrap_or("Quà");
                        let tiles = [
                            (Some(ToyKind::Fish), "Thả cá", PanelAction::DropFish),
                            (Some(ToyKind::Yarn), "Cuộn len", PanelAction::DropYarn),
                            (Some(gift), gift_lbl, PanelAction::DropHoliday),
                            (None, if sim.meeting_mode { "Hết họp" } else { "Đang họp" }, PanelAction::ToggleMeeting),
                        ];
                        for (i, (toy, lbl, act)) in tiles.into_iter().enumerate() {
                            let bx = 16.0 + (i as f32) * 118.0;
                            card(bx, 310.0, 110.0, 62.0);
                            if let Some(kind) = toy {
                                let mut prev = windows::Foundation::Numerics::Matrix3x2::default();
                                rt.GetTransform(&mut prev);
                                rt.SetTransform(&mat_mul(mat_mul(mat_scale(1.35, 1.35), mat_translate(bx + 55.0, 332.0)), prev));
                                draw_toy(&rt, renderer, &Toy { kind, x: 0.0, y: 0.0, vx: 0.0, vy: 0.0, life: 1.0, eating: 0.0, gap_idx: 0, bat_cooldown: 0.0, rot: 0.4 });
                                rt.SetTransform(&prev);
                            } else {
                                // Closed or open eye
                                let (cx, cy) = (bx + 55.0, 332.0);
                                let b = if sim.meeting_mode { &b_acc } else { &b_ink };
                                rt.DrawEllipse(&el(cx, cy, 11.0, 6.5), b, 1.8, None);
                                rt.FillEllipse(&el(cx, cy, 3.4, 3.4), b);
                                rt.DrawLine(pt(cx - 10.0, cy + 8.0), pt(cx + 10.0, cy - 8.0), b, 2.0, &renderer.stroke_round);
                            }
                            draw_text(lbl, bx, 347.0, 110.0, 22.0, 12.5, false, TextAlign::Center, &b_ink);
                            hit!(bx, 310.0, 110.0, 62.0, act);
                        }

                        // Switches
                        card(16.0, 380.0, 464.0, 152.0);
                        let rows = [
                            ("Chạy xuyên qua app", cfg.cross_apps, PanelAction::ToggleCrossApps),
                            ("Tiết kiệm (30 FPS)", cfg.eco_30fps, PanelAction::ToggleEco),
                            ("Đứng yên một chỗ", cfg.is_static, PanelAction::ToggleStatic),
                            ("Chạy nhanh khi CPU cao", cfg.react_cpu, PanelAction::ToggleCpu),
                            ("Ngủ ban đêm", cfg.react_night, PanelAction::ToggleNight),
                            ("Mở cùng Windows", cfg.autostart, PanelAction::ToggleAutostart),
                            ("Hiệu ứng theo mùa", cfg.season_fx, PanelAction::ToggleSeasonFx),
                        ];
                        for (i, (lbl, on, act)) in rows.into_iter().enumerate() {
                            let bx = 28.0 + (i % 2) as f32 * 232.0;
                            let by = 384.0 + (i / 2) as f32 * 36.0;
                            if i % 2 == 0 && i > 0 {
                                rt.FillRectangle(&rf(28.0, by, 440.0, 0.8), &b_bd);
                            }
                            draw_text(lbl, bx, by, 166.0, 36.0, 13.0, false, TextAlign::Left, &b_ink);
                            draw_switch(bx + 174.0, by + 8.5, on);
                            hit!(bx - 4.0, by + 1.0, 216.0, 34.0, act);
                        }
                        let slbl = season_display_label(cfg.season_fx, season, holiday);
                        draw_text(&slbl, 260.0, 492.0, 190.0, 36.0, 13.0, true, TextAlign::Left, &b_acc);
                        chevron(458.0, 510.0, 0.0);
                        hit!(256.0, 493.0, 216.0, 34.0, PanelAction::CycleSeason);

                        let room = if sim.gaps.len() > 1 {
                            format!("Taskbar đang có {} khoảng trống cho mèo chạy.", sim.gaps.len())
                        } else {
                            "Taskbar đang có 1 khoảng trống cho mèo chạy.".to_string()
                        };
                        draw_text(&room, 28.0, 540.0, 440.0, 32.0, 12.5, false, TextAlign::Left, &b_mut);
                    }
                    PanelTab::Cats => {
                        if cfg.cat_count > 1 {
                            for i in 0..cfg.cat_count {
                                let bx = 16.0 + (i as f32) * 100.0;
                                button(bx, 112.0, 94.0, 28.0, &short_name(&cfg.cat_name(i), 10), i == cfg.selected_slot);
                                hit!(bx, 112.0, 94.0, 28.0, PanelAction::SelectSlot(i));
                            }
                        } else {
                            draw_text("Bé của bạn", 28.0, 112.0, 200.0, 28.0, 13.5, true, TextAlign::Left, &b_ink);
                        }
                        draw_text(st.name, 330.0, 112.0, 138.0, 28.0, 13.0, false, TextAlign::Right, &b_mut);

                        // Name editor: a native EDIT sits on top of the input box
                        card(16.0, 146.0, 464.0, 38.0);
                        draw_text("Tên", 28.0, 146.0, 44.0, 38.0, 13.0, false, TextAlign::Left, &b_mut);
                        rt.FillRoundedRectangle(&rrf(72.0, 151.0, 304.0, 28.0, 6.0), &b_input);
                        hit!(72.0, 151.0, 304.0, 28.0, PanelAction::FocusEdit(2));
                        button(388.0, 151.0, 82.0, 28.0, "Lưu tên", true);
                        hit!(388.0, 151.0, 82.0, 28.0, PanelAction::SaveCatName);

                        // Friendship
                        let level = bond_level(active_cat.bond);
                        card(16.0, 190.0, 464.0, 56.0);
                        draw_text(BOND_NAMES[level], 28.0, 193.0, 90.0, 24.0, 13.5, true, TextAlign::Left, &b_ink);
                        let (lo, hi) = (BOND_STEPS[level], BOND_STEPS.get(level + 1).copied());
                        let count = hi.map(|h| format!("{}/{h} ♥", active_cat.bond)).unwrap_or_else(|| format!("{} ♥", active_cat.bond));
                        draw_text(&count, 100.0, 193.0, 84.0, 24.0, 12.0, false, TextAlign::Right, &b_mut);
                        let frac = hi.map(|h| (active_cat.bond - lo) as f32 / (h - lo) as f32).unwrap_or(1.0);
                        rt.FillRoundedRectangle(&rrf(28.0, 217.0, 156.0, 5.0, 2.5), &b_track);
                        rt.FillRoundedRectangle(&rrf(28.0, 217.0, (156.0 * frac).max(5.0), 5.0, 2.5), &b_acc);
                        draw_text("Vuốt ve, cho ăn để thân", 28.0, 224.0, 164.0, 18.0, 12.0, false, TextAlign::Left, &b_mut);
                        let mut bx = 200.0f32;
                        for (i, (lbl, need)) in BOND_CHARMS.iter().enumerate() {
                            let w = [54.0, 38.0, 74.0, 90.0][i];
                            let open = level >= *need;
                            if open {
                                button(bx, 196.0, w, 26.0, lbl, active_cat.charm as usize == i);
                                hit!(bx, 196.0, w, 26.0, PanelAction::SelectCharm(i as u8));
                            } else {
                                rt.DrawRoundedRectangle(&rrf(bx, 196.0, w, 26.0, 7.0), &b_bd, 1.0, None);
                                draw_text(lbl, bx, 196.0, w, 26.0, 12.5, false, TextAlign::Center, &b_mut);
                            }
                            bx += w + 4.0;
                        }
                        let next = BOND_CHARMS.iter().find(|(_, need)| level < *need);
                        let hint = next
                            .map(|(lbl, need)| format!("{lbl} mở khi đạt mức {}", BOND_NAMES[*need]))
                            .unwrap_or_else(|| "Đã mở hết phụ kiện".to_string());
                        draw_text(&hint, 200.0, 224.0, 268.0, 18.0, 12.0, false, TextAlign::Left, &b_mut);

                        // Scrollable grid
                        let (top, bottom) = (254.0f32, 526.0f32);
                        let (cell_w, cell_h, pitch) = (86.0f32, 92.0f32, 98.0f32);
                        let rows = STYLES.len().div_ceil(5) as f32;
                        self.scroll_max = (rows * pitch - 6.0 - (bottom - top)).max(0.0);
                        self.scroll = self.scroll.clamp(0.0, self.scroll_max);
                        rt.PushAxisAlignedClip(&rf(0.0, top, PANEL_W, bottom - top), D2D1_ANTIALIAS_MODE_ALIASED);
                        for (i, s) in STYLES.iter().enumerate() {
                            let cx = 16.0 + (i % 5) as f32 * (cell_w + 6.0);
                            let cy = top + (i / 5) as f32 * pitch - self.scroll;
                            self.hits.push(HitRect { x: cx, y: cy, w: cell_w, h: cell_h, action: PanelAction::SelectStyle(i), clip: Some((top, bottom)) });
                            if cy + cell_h < top || cy > bottom {
                                continue;
                            }
                            let sel = i == active_cat.style_idx;
                            rt.FillRoundedRectangle(&rrf(cx + 1.0, cy + 1.0, cell_w - 2.0, cell_h - 2.0, 10.0), if sel { &b_asoft } else { &b_card });
                            rt.DrawRoundedRectangle(&rrf(cx + 1.0, cy + 1.0, cell_w - 2.0, cell_h - 2.0, 10.0), if sel { &b_acc } else { &b_bd }, if sel { 2.0 } else { 0.8 }, None);
                            let pal = if sel { active_cat.pal_idx } else { 0 };
                            draw_style_cat(&rt, renderer, i, pal, cx + cell_w * 0.5 + 1.0, cy + 61.0, 1.1, 1.0, 0.4, CatMood::Sit, 0.0, 0.0, dark, false);
                            draw_text(s.name, cx + 2.0, cy + 67.0, cell_w - 4.0, 20.0, 12.5, sel, TextAlign::Center, &b_ink);
                        }
                        rt.PopAxisAlignedClip();
                        scrollbar(top, bottom, self.scroll, self.scroll_max);

                        card(16.0, 534.0, 464.0, 38.0);
                        draw_text(&format!("Màu lông: {}", st.pals[active_cat.pal_idx].name), 28.0, 534.0, 280.0, 38.0, 13.0, false, TextAlign::Left, &b_ink);
                        swatches(553.0);
                        for i in 0..st.pals.len() {
                            hit!(330.0 + (i as f32) * 28.0, 540.0, 27.0, 27.0, PanelAction::SelectPalette(i));
                        }
                    }
                    PanelTab::Rem => {
                        card(16.0, 112.0, 464.0, 38.0);
                        draw_switch(28.0, 121.5, cfg.sound_on);
                        draw_text("Âm báo", 72.0, 112.0, 62.0, 38.0, 13.0, false, TextAlign::Left, &b_ink);
                        hit!(22.0, 114.0, 112.0, 34.0, PanelAction::ToggleSound);
                        button(140.0, 117.0, 236.0, 28.0, "", false);
                        draw_text(cfg.sound_type.label(), 152.0, 117.0, 196.0, 28.0, 13.0, false, TextAlign::Left, &b_ink);
                        chevron(362.0, 131.0, 0.0);
                        hit!(140.0, 117.0, 236.0, 28.0, PanelAction::CycleSound);
                        button(384.0, 117.0, 86.0, 28.0, "Nghe thử", false);
                        hit!(384.0, 117.0, 86.0, 28.0, PanelAction::TestSound);

                        let waiting = sim.queued.len();
                        let title = if waiting > 0 {
                            format!("{} lời nhắc, {waiting} đang chờ hiện", cfg.reminders.len())
                        } else {
                            format!("{} lời nhắc", cfg.reminders.len())
                        };
                        draw_text(&title, 28.0, 154.0, 280.0, 28.0, 13.5, true, TextAlign::Left, &b_ink);
                        draw_text("Hiện thử một cái", 340.0, 154.0, 128.0, 28.0, 12.5, false, TextAlign::Right, &b_acc);
                        hit!(340.0, 156.0, 132.0, 24.0, PanelAction::DemoReminder);

                        let (top, bottom) = (184.0f32, 428.0f32);
                        let pitch = 52.0f32;
                        self.scroll_max = (cfg.reminders.len() as f32 * pitch - 6.0 - (bottom - top)).max(0.0);
                        self.scroll = self.scroll.clamp(0.0, self.scroll_max);
                        rt.PushAxisAlignedClip(&rf(0.0, top, PANEL_W, bottom - top), D2D1_ANTIALIAS_MODE_ALIASED);
                        for (i, r) in cfg.reminders.iter().enumerate() {
                            let ry = top + i as f32 * pitch - self.scroll;
                            let clip = Some((top, bottom));
                            self.hits.push(HitRect { x: 16.0, y: ry, w: 346.0, h: 46.0, action: PanelAction::EditReminder(r.id), clip });
                            self.hits.push(HitRect { x: 366.0, y: ry + 6.0, w: 46.0, h: 34.0, action: PanelAction::ToggleReminder(r.id), clip });
                            self.hits.push(HitRect { x: 424.0, y: ry + 6.0, w: 34.0, h: 34.0, action: PanelAction::DeleteReminder(r.id), clip });
                            if ry + 46.0 < top || ry > bottom {
                                continue;
                            }
                            let editing = self.editing_rem == Some(r.id);
                            rt.FillRoundedRectangle(&rrf(17.0, ry + 0.5, 450.0, 45.0, 10.0), if editing { &b_asoft } else { &b_card });
                            rt.DrawRoundedRectangle(&rrf(17.0, ry + 0.5, 450.0, 45.0, 10.0), if editing { &b_acc } else { &b_bd }, 0.8, None);
                            let main = if r.on { &b_ink } else { &b_mut };
                            draw_mono(&r.time, 28.0, ry, 60.0, 46.0, 16.0, true, TextAlign::Left, main);
                            draw_text(&short_name(&r.text, 38), 94.0, ry + 4.0, 266.0, 21.0, 13.0, false, TextAlign::Left, main);
                            draw_text(&r.repeat_label(), 94.0, ry + 23.0, 266.0, 18.0, 12.0, false, TextAlign::Left, &b_mut);
                            draw_switch(372.0, ry + 13.5, r.on);
                            let (dx, dy) = (441.0, ry + 23.0);
                            rt.DrawLine(pt(dx - 4.5, dy - 4.5), pt(dx + 4.5, dy + 4.5), &b_mut, 1.7, &renderer.stroke_round);
                            rt.DrawLine(pt(dx - 4.5, dy + 4.5), pt(dx + 4.5, dy - 4.5), &b_mut, 1.7, &renderer.stroke_round);
                        }
                        rt.PopAxisAlignedClip();
                        scrollbar(top, bottom, self.scroll, self.scroll_max);
                        if cfg.reminders.is_empty() {
                            draw_text("Chưa có lời nhắc nào. Thêm một cái ở dưới nhé.", 16.0, 280.0, 464.0, 40.0, 13.0, false, TextAlign::Center, &b_mut);
                        }

                        // Add / edit form
                        card(16.0, 436.0, 464.0, 136.0);
                        rt.FillRoundedRectangle(&rrf(28.0, 448.0, 70.0, 32.0, 6.0), &b_input);
                        rt.FillRoundedRectangle(&rrf(104.0, 448.0, 364.0, 32.0, 6.0), &b_input);
                        hit!(28.0, 448.0, 70.0, 32.0, PanelAction::FocusEdit(0));
                        hit!(104.0, 448.0, 364.0, 32.0, PanelAction::FocusEdit(1));
                        rt.FillRoundedRectangle(&rrf(28.0, 488.0, 154.0, 30.0, 8.0), &b_track);
                        for (i, (mode, lbl)) in [(RepeatMode::Daily, "Lặp lại"), (RepeatMode::Once, "Một lần")].into_iter().enumerate() {
                            let bx = 30.0 + i as f32 * 75.0;
                            seg(bx, 490.0, 75.0, 26.0, lbl, self.new_rem_repeat == mode);
                            hit!(bx, 488.0, 75.0, 30.0, PanelAction::SetNewRepeat(mode));
                        }
                        if self.new_rem_repeat == RepeatMode::Daily {
                            for (i, lbl) in ["T2", "T3", "T4", "T5", "T6", "T7", "CN"].into_iter().enumerate() {
                                let bx = 192.0 + i as f32 * 39.6;
                                button(bx, 488.0, 36.0, 30.0, lbl, self.new_rem_days & (1 << i) != 0);
                                hit!(bx, 488.0, 36.0, 30.0, PanelAction::ToggleNewDay(i as u8));
                            }
                        } else {
                            draw_text("Nhắc xong sẽ tự tắt.", 196.0, 488.0, 270.0, 30.0, 12.5, false, TextAlign::Left, &b_mut);
                        }
                        let editing = self.editing_rem.is_some();
                        if let Some(msg) = self.rem_error {
                            if let Ok(be) = make_brush(&rt, err_c) {
                                draw_text(msg, 28.0, 526.0, if editing { 220.0 } else { 290.0 }, 36.0, 12.5, false, TextAlign::Left, &be);
                            }
                        } else {
                            let tip = if editing { "Đang sửa lời nhắc." } else { "Bấm vào một lời nhắc ở trên để sửa." };
                            draw_text(tip, 28.0, 526.0, 290.0, 36.0, 12.5, false, TextAlign::Left, &b_mut);
                        }
                        if editing {
                            button(268.0, 528.0, 90.0, 32.0, "Bỏ sửa", false);
                            hit!(268.0, 528.0, 90.0, 32.0, PanelAction::CancelEdit);
                            button(364.0, 528.0, 104.0, 32.0, "Lưu", true);
                            hit!(364.0, 528.0, 104.0, 32.0, PanelAction::AddReminder);
                        } else {
                            button(336.0, 528.0, 132.0, 32.0, "Thêm lời nhắc", true);
                            hit!(336.0, 528.0, 132.0, 32.0, PanelAction::AddReminder);
                        }
                    }
                    PanelTab::Focus => {
                        // Pomodoro
                        card(16.0, 112.0, 464.0, 216.0);
                        let phase = sim.pomo_phase;
                        let begun = sim.pomo_running || sim.pomo_done > 0 || sim.pomo_sec != phase.seconds(cfg);
                        draw_text(phase.label(), 28.0, 120.0, 200.0, 26.0, 14.0, true, TextAlign::Left, &b_ink);
                        draw_mono(&fmt_sec(sim.pomo_sec), 28.0, 144.0, 230.0, 60.0, 48.0, true, TextAlign::Left, if sim.pomo_running { &b_acc } else { &b_ink });
                        let done_in_set = if phase == PomoPhase::LongBreak { POMO_ROUNDS } else { sim.pomo_done % POMO_ROUNDS };
                        for i in 0..POMO_ROUNDS {
                            let cx = 34.0 + i as f32 * 18.0;
                            if i < done_in_set {
                                rt.FillEllipse(&el(cx, 215.0, 5.0, 5.0), &b_acc);
                            } else {
                                rt.DrawEllipse(&el(cx, 215.0, 4.5, 4.5), &b_mut, 1.2, None);
                            }
                        }
                        draw_text(&format!("{} phiên đã xong", sim.pomo_done), 108.0, 204.0, 160.0, 22.0, 12.5, false, TextAlign::Left, &b_mut);
                        let mood = if sim.is_focusing() {
                            CatMood::Sleep
                        } else if sim.pomo_running {
                            CatMood::Happy
                        } else {
                            CatMood::Sit
                        };
                        draw_style_cat(&rt, renderer, active_cat.style_idx, active_cat.pal_idx, 384.0, 214.0, 2.5, 1.0, 0.4, mood, 0.0, 0.0, dark, false);
                        button(28.0, 236.0, 130.0, 36.0, if sim.pomo_running { "Tạm dừng" } else if begun { "Tiếp tục" } else { "Bắt đầu" }, true);
                        hit!(28.0, 236.0, 130.0, 36.0, PanelAction::PomoToggle);
                        button(166.0, 236.0, 110.0, 36.0, if phase == PomoPhase::Work { "Nghỉ luôn" } else { "Làm tiếp" }, false);
                        hit!(166.0, 236.0, 110.0, 36.0, PanelAction::PomoSkip);
                        button(284.0, 236.0, 90.0, 36.0, "Làm lại", false);
                        hit!(284.0, 236.0, 90.0, 36.0, PanelAction::PomoReset);
                        draw_text("Tập trung", 28.0, 284.0, 70.0, 32.0, 13.0, false, TextAlign::Left, &b_mut);
                        stepper(96.0, 285.0, 126.0, &format!("{} phút", cfg.pomo_work));
                        hit!(96.0, 285.0, 32.0, 30.0, PanelAction::PomoWorkDelta(-5));
                        hit!(190.0, 285.0, 32.0, 30.0, PanelAction::PomoWorkDelta(5));
                        draw_text("Nghỉ", 246.0, 284.0, 40.0, 32.0, 13.0, false, TextAlign::Left, &b_mut);
                        stepper(284.0, 285.0, 126.0, &format!("{} phút", cfg.pomo_break));
                        hit!(284.0, 285.0, 32.0, 30.0, PanelAction::PomoBreakDelta(-1));
                        hit!(378.0, 285.0, 32.0, 30.0, PanelAction::PomoBreakDelta(1));

                        // Countdown
                        card(16.0, 336.0, 464.0, 122.0);
                        draw_text("Đếm ngược", 28.0, 342.0, 160.0, 26.0, 14.0, true, TextAlign::Left, &b_ink);
                        draw_mono(&fmt_hms(sim.cd_sec), 28.0, 368.0, 180.0, 38.0, 28.0, true, TextAlign::Left, if sim.cd_running { &b_acc } else { &b_ink });
                        button(28.0, 416.0, 96.0, 30.0, if sim.cd_running { "Tạm dừng" } else { "Bắt đầu" }, true);
                        hit!(28.0, 416.0, 96.0, 30.0, PanelAction::CdToggle);
                        button(130.0, 416.0, 70.0, 30.0, "Đặt lại", false);
                        hit!(130.0, 416.0, 70.0, 30.0, PanelAction::CdReset);
                        stepper(216.0, 350.0, 120.0, &format!("{} giờ", cfg.countdown_hours));
                        hit!(216.0, 350.0, 32.0, 30.0, PanelAction::CdHoursDelta(-1));
                        hit!(304.0, 350.0, 32.0, 30.0, PanelAction::CdHoursDelta(1));
                        stepper(344.0, 350.0, 124.0, &format!("{} phút", cfg.countdown_mins));
                        hit!(344.0, 350.0, 32.0, 30.0, PanelAction::CdMinsDelta(-1));
                        hit!(436.0, 350.0, 32.0, 30.0, PanelAction::CdMinsDelta(1));
                        for (i, (ph, pm, lbl)) in [(0, 5, "5 phút"), (0, 15, "15 phút"), (0, 30, "30 phút"), (1, 0, "1 giờ")].into_iter().enumerate() {
                            let bx = 216.0 + i as f32 * 64.0;
                            button(bx, 416.0, 60.0, 30.0, lbl, false);
                            hit!(bx, 416.0, 60.0, 30.0, PanelAction::CdPreset(ph, pm));
                        }

                        // Eye rest
                        card(16.0, 466.0, 464.0, 66.0);
                        draw_text("Nghỉ mắt 20-20-20", 28.0, 472.0, 220.0, 26.0, 14.0, true, TextAlign::Left, &b_ink);
                        draw_text("Mỗi 20 phút, nhìn xa 6 m trong 20 giây", 28.0, 498.0, 250.0, 24.0, 12.5, false, TextAlign::Left, &b_mut);
                        draw_mono(&fmt_sec(sim.eye_sec), 284.0, 466.0, 76.0, 66.0, 20.0, true, TextAlign::Right, if sim.eye_running { &b_acc } else { &b_ink });
                        button(374.0, 483.0, 94.0, 32.0, if sim.eye_running { "Tắt" } else { "Bật" }, !sim.eye_running);
                        hit!(374.0, 483.0, 94.0, 32.0, PanelAction::EyeToggle);
                        draw_text("Lúc bạn tập trung mèo sẽ ngủ. Đến giờ nghỉ mèo dậy chơi cùng.", 28.0, 540.0, 440.0, 32.0, 12.5, false, TextAlign::Left, &b_mut);
                    }
                },
                PanelState::Empty => {
                    rt.FillRoundedRectangle(&rrf(16.0, 76.0, PANEL_W - 32.0, 500.0, 10.0), &b_card);
                    draw_text("Chào bạn!", 36.0, 204.0, 240.0, 22.0, 12.0, true, TextAlign::Left, &b_grn);
                    draw_text("Mèo đã lên taskbar rồi", 36.0, 232.0, PANEL_W - 72.0, 28.0, 16.5, true, TextAlign::Left, &b_ink);
                    draw_text("Chọn 1 đến 3 bé, thả cá cho mèo ăn, hoặc thêm vài lời nhắc để mèo gọi bạn đúng giờ.", 36.0, 268.0, PANEL_W - 72.0, 52.0, 12.8, false, TextAlign::Left, &b_mut);
                    rt.FillRoundedRectangle(&rrf(36.0, 330.0, 180.0, 34.0, 8.0), &b_acc);
                    draw_text("Bắt đầu", 36.0, 330.0, 180.0, 34.0, 12.0, true, TextAlign::Center, &b_afg);
                    hit!(36.0, 330.0, 180.0, 34.0, PanelAction::BackToNormal);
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
                    rt.FillRoundedRectangle(&rrf(16.0, 76.0, PANEL_W - 32.0, 114.0, 10.0), &b_card);
                    rt.DrawRoundedRectangle(
                        &rrf(16.0, 76.0, PANEL_W - 32.0, 114.0, 10.0),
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
                            let p0 = pt(ecx + a0.cos() * 25.0, ecy + a0.sin() * 25.0);
                            let p1 = pt(ecx + a1.cos() * 25.0, ecy + a1.sin() * 25.0);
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
                        rt.DrawLine(pt(ecx, ecy - 8.0), pt(ecx, ecy + 7.0), &b_st, 2.2, &renderer.stroke_round);
                        rt.DrawLine(pt(ecx - 6.0, ecy + 2.0), pt(ecx, ecy + 8.0), &b_st, 2.2, &renderer.stroke_round);
                        rt.DrawLine(pt(ecx + 6.0, ecy + 2.0), pt(ecx, ecy + 8.0), &b_st, 2.2, &renderer.stroke_round);
                    } else if is_ok {
                        rt.FillEllipse(&el(ecx, ecy, 22.0, 22.0), &b_st);
                        rt.DrawLine(pt(ecx - 8.0, ecy + 1.0), pt(ecx - 2.0, ecy + 7.0), &b_wht, 2.6, &renderer.stroke_round);
                        rt.DrawLine(pt(ecx - 2.0, ecy + 7.0), pt(ecx + 9.0, ecy - 6.0), &b_wht, 2.6, &renderer.stroke_round);
                    } else if is_err {
                        rt.FillEllipse(&el(ecx, ecy, 22.0, 22.0), &b_st);
                        rt.DrawLine(pt(ecx, ecy - 8.0), pt(ecx, ecy + 2.0), &b_wht, 2.8, &renderer.stroke_round);
                        rt.FillEllipse(&el(ecx, ecy + 7.5, 1.8, 1.8), &b_wht);
                    } else {
                        // Update available: happy bouncing cat emblem!
                        let bounce = ((t * 4.0).sin().abs()) * 3.5;
                        draw_style_cat(&rt, renderer, active_cat.style_idx, active_cat.pal_idx, ecx, ecy + 18.0 - bounce, 0.78, 1.0, t, CatMood::Happy, 0.0, 0.0, dark, false);
                    }

                    // Hero text + version pill comparison
                    let (kicker, headline) = match upd_state {
                        UpdateState::Idle | UpdateState::Checking => ("Cập nhật", "Đang kiểm tra phiên bản mới..."),
                        UpdateState::Available(_) => ("Có bản mới", "Sẵn sàng nâng cấp ngay"),
                        UpdateState::Downloading { .. } => ("Đang tải", "Đang tải tệp cài đặt qua HTTPS"),
                        UpdateState::Verifying { .. } => ("Đang kiểm tra", "Đối chiếu mã băm SHA-256"),
                        UpdateState::Installing { .. } => ("Đang cài", "Đang thay file, bản cũ được giữ lại"),
                        UpdateState::Ready(_) => ("Xong", "Cập nhật xong — đang khởi động lại"),
                        UpdateState::UpToDate { .. } => ("Cập nhật", "Bạn đang dùng phiên bản mới nhất"),
                        UpdateState::Error(_) => ("Có lỗi", "Không thể hoàn tất cập nhật"),
                    };
                    draw_text(kicker, 108.0, 92.0, 340.0, 16.0, 12.0, true, TextAlign::Left, &b_st);
                    draw_text(headline, 108.0, 110.0, 356.0, 26.0, 16.0, true, TextAlign::Left, &b_ink);

                    // Version comparison pills
                    rt.FillRoundedRectangle(&rrf(108.0, 144.0, 104.0, 24.0, 12.0), &b_track);
                    draw_mono(&format!("v{cur_ver}"), 108.0, 144.0, 104.0, 24.0, 12.0, true, TextAlign::Center, &b_mut);
                    if let Some(nv) = target_ver {
                        draw_text("→", 214.0, 144.0, 22.0, 24.0, 13.0, true, TextAlign::Center, &b_mut);
                        rt.FillRoundedRectangle(&rrf(238.0, 144.0, 104.0, 24.0, 12.0), &b_st_soft);
                        rt.DrawRoundedRectangle(&rrf(238.0, 144.0, 104.0, 24.0, 12.0), &b_st, 0.8, None);
                        draw_mono(&format!("v{nv}"), 238.0, 144.0, 104.0, 24.0, 12.0, true, TextAlign::Center, &b_st);
                    } else if is_ok {
                        rt.FillRoundedRectangle(&rrf(220.0, 144.0, 90.0, 24.0, 12.0), &b_st_soft);
                        draw_text("Mới nhất", 220.0, 144.0, 90.0, 24.0, 12.0, true, TextAlign::Center, &b_grn);
                    } else if is_busy {
                        draw_text("GitHub Releases · HTTPS", 222.0, 144.0, 220.0, 24.0, 12.0, false, TextAlign::Left, &b_mut);
                    }

                    // 2. 4-Step Visual Pipeline Stepper (y = 198..258)
                    rt.FillRoundedRectangle(&rrf(16.0, 198.0, PANEL_W - 32.0, 60.0, 10.0), &b_card);
                    rt.DrawRoundedRectangle(&rrf(16.0, 198.0, PANEL_W - 32.0, 60.0, 10.0), &b_bd, 0.6, None);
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
                            pt(x1, sy),
                            pt(x2, sy),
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
                            draw_text("✓", nx - 8.0, sy - 8.0, 16.0, 16.0, 12.0, true, TextAlign::Center, &b_wht);
                        } else if active {
                            let rp = 12.0 + 2.0 * (t * 4.5).sin();
                            rt.FillEllipse(&el(nx, sy, rp, rp), &b_asoft);
                            rt.FillEllipse(&el(nx, sy, 8.5, 8.5), &b_acc);
                            draw_mono(&format!("{}", i + 1), nx - 8.0, sy - 8.0, 16.0, 16.0, 12.0, true, TextAlign::Center, &b_afg);
                        } else {
                            rt.FillEllipse(&el(nx, sy, 8.5, 8.5), &b_track);
                            draw_mono(&format!("{}", i + 1), nx - 8.0, sy - 8.0, 16.0, 16.0, 12.0, false, TextAlign::Center, &b_mut);
                        }
                        draw_text(
                            slbl,
                            nx - 42.0,
                            234.0,
                            84.0,
                            18.0,
                            12.0,
                            done || active,
                            TextAlign::Center,
                            if done { &b_grn } else if active { &b_ink } else { &b_mut },
                        );
                    }

                    // 3. Context Detail Card (y = 266..506)
                    rt.FillRoundedRectangle(&rrf(16.0, 266.0, PANEL_W - 32.0, 240.0, 10.0), &b_card);
                    rt.DrawRoundedRectangle(
                        &rrf(16.0, 266.0, PANEL_W - 32.0, 240.0, 10.0),
                        if is_err { &b_st } else { &b_bd },
                        0.7,
                        None,
                    );

                    match upd_state {
                        UpdateState::Available(m) => {
                            draw_text(&format!("Có gì mới ở v{}", m.version), 32.0, 278.0, 260.0, 22.0, 13.0, true, TextAlign::Left, &b_ink);
                            rt.FillRoundedRectangle(&rrf(354.0, 278.0, 110.0, 21.0, 10.5), &b_asoft);
                            draw_text("HTTPS · SHA-256", 354.0, 278.0, 110.0, 21.0, 12.0, true, TextAlign::Center, &b_acc);

                            rt.FillRoundedRectangle(&rrf(30.0, 308.0, PANEL_W - 60.0, 96.0, 11.0), &b_elev);
                            let notes = if m.notes.trim().is_empty() {
                                "Cải thiện hiệu năng, độ mượt và sửa lỗi nhỏ."
                            } else {
                                m.notes.trim()
                            };
                            draw_text(notes, 42.0, 316.0, PANEL_W - 84.0, 80.0, 12.0, false, TextAlign::Left, &b_ink);
                            draw_text("Cấu hình, tên các bé mèo & lịch nhắc của bạn sẽ được giữ nguyên.", 32.0, 412.0, PANEL_W - 64.0, 20.0, 12.0, false, TextAlign::Left, &b_mut);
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
                            draw_mono(&stat, 32.0, 344.0, 240.0, 20.0, 12.0, true, TextAlign::Left, &b_mut);
                            draw_text("GitHub Releases", 290.0, 344.0, 174.0, 20.0, 12.0, false, TextAlign::Right, &b_mut);
                            draw_text("Tải xong, app sẽ đối chiếu SHA-256 rồi mới thay file. Bản cũ được giữ lại phòng khi cần quay về.", 32.0, 382.0, PANEL_W - 64.0, 40.0, 12.0, false, TextAlign::Left, &b_mut);
                        }
                        UpdateState::Idle | UpdateState::Checking | UpdateState::Verifying { .. } | UpdateState::Installing { .. } => {
                            let (st_title, st_desc, fixed_pct) = match upd_state {
                                UpdateState::Verifying { .. } => ("Đang kiểm tra mã băm SHA-256", "Đảm bảo tệp tải về nguyên vẹn, không bị chỉnh sửa trước khi cài.", Some(86.0f32)),
                                UpdateState::Installing { .. } => ("Đang hoán đổi tệp an toàn", "Bản cũ được giữ lại cho tới khi bản mới chạy ổn.", Some(96.0f32)),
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
                            draw_text(st_desc, 32.0, 354.0, PANEL_W - 64.0, 56.0, 12.0, false, TextAlign::Left, &b_mut);
                        }
                        UpdateState::Ready(v) => {
                            draw_text(&format!("Đã cài đặt thành công v{v}!"), 32.0, 290.0, PANEL_W - 64.0, 24.0, 13.5, true, TextAlign::Left, &b_grn);
                            rt.FillRoundedRectangle(&rrf(32.0, 326.0, PANEL_W - 64.0, 10.0, 5.0), &b_grn);
                            draw_text("Ứng dụng sẽ tự đóng và mở lại phiên bản mới trong giây lát. Mọi cài đặt đều được giữ nguyên.", 32.0, 354.0, PANEL_W - 64.0, 56.0, 12.0, false, TextAlign::Left, &b_mut);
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
                                draw_text(k, 42.0, ry, 180.0, 38.0, 12.0, false, TextAlign::Left, &b_mut);
                                draw_text(v, 224.0, ry, 230.0, 38.0, 12.0, true, TextAlign::Right, &b_ink);
                            }
                        }
                        UpdateState::Error(msg) => {
                            draw_text("Chi tiết lỗi", 32.0, 280.0, 200.0, 20.0, 12.2, true, TextAlign::Left, &b_st);
                            rt.FillRoundedRectangle(&rrf(30.0, 306.0, PANEL_W - 60.0, 86.0, 11.0), &b_st_soft);
                            draw_text(msg, 42.0, 314.0, PANEL_W - 84.0, 70.0, 12.0, true, TextAlign::Left, &b_ink);
                            draw_text("Bản hiện tại, tên các bé mèo và lịch nhắc của bạn hoàn toàn an toàn.", 32.0, 404.0, PANEL_W - 64.0, 24.0, 12.0, false, TextAlign::Left, &b_mut);
                        }
                    }

                    // 4. Bottom Action Bar (y = 518..558)
                    match upd_state {
                        UpdateState::Available(_) => {
                            rt.FillRoundedRectangle(&rrf(16.0, 518.0, 268.0, 40.0, 8.0), &b_acc);
                            draw_text("Cập nhật ngay", 16.0, 518.0, 268.0, 40.0, 13.0, true, TextAlign::Center, &b_afg);
                            hit!(16.0, 518.0, 268.0, 40.0, PanelAction::StartUpdateDownload);

                            rt.FillRoundedRectangle(&rrf(294.0, 518.0, 186.0, 40.0, 8.0), &b_elev);
                            rt.DrawRoundedRectangle(&rrf(294.0, 518.0, 186.0, 40.0, 8.0), &b_bd, 0.7, None);
                            draw_text("Để sau", 294.0, 518.0, 186.0, 40.0, 12.5, true, TextAlign::Center, &b_ink);
                            hit!(294.0, 518.0, 186.0, 40.0, PanelAction::BackToNormal);
                        }
                        UpdateState::Error(_) => {
                            rt.FillRoundedRectangle(&rrf(16.0, 518.0, 226.0, 40.0, 8.0), &b_acc);
                            draw_text("Thử lại", 16.0, 518.0, 226.0, 40.0, 13.0, true, TextAlign::Center, &b_afg);
                            hit!(16.0, 518.0, 226.0, 40.0, PanelAction::RetryUpdate);

                            rt.FillRoundedRectangle(&rrf(252.0, 518.0, 228.0, 40.0, 8.0), &b_elev);
                            rt.DrawRoundedRectangle(&rrf(252.0, 518.0, 228.0, 40.0, 8.0), &b_bd, 0.7, None);
                            draw_text("Quay lại", 252.0, 518.0, 228.0, 40.0, 12.5, true, TextAlign::Center, &b_ink);
                            hit!(252.0, 518.0, 228.0, 40.0, PanelAction::BackToNormal);
                        }
                        UpdateState::UpToDate { .. } => {
                            rt.FillRoundedRectangle(&rrf(16.0, 518.0, 226.0, 40.0, 8.0), &b_elev);
                            rt.DrawRoundedRectangle(&rrf(16.0, 518.0, 226.0, 40.0, 8.0), &b_bd, 0.7, None);
                            draw_text("Kiểm tra lại", 16.0, 518.0, 226.0, 40.0, 12.5, true, TextAlign::Center, &b_ink);
                            hit!(16.0, 518.0, 226.0, 40.0, PanelAction::RetryUpdate);

                            rt.FillRoundedRectangle(&rrf(252.0, 518.0, 228.0, 40.0, 8.0), &b_acc);
                            draw_text("Quay lại", 252.0, 518.0, 228.0, 40.0, 13.0, true, TextAlign::Center, &b_afg);
                            hit!(252.0, 518.0, 228.0, 40.0, PanelAction::BackToNormal);
                        }
                        UpdateState::Ready(_) => {
                            rt.FillRoundedRectangle(&rrf(16.0, 518.0, PANEL_W - 32.0, 40.0, 8.0), &b_st_soft);
                            draw_text("Đang khởi động lại phiên bản mới...", 16.0, 518.0, PANEL_W - 32.0, 40.0, 12.5, true, TextAlign::Center, &b_grn);
                        }
                        _ => {
                            rt.FillRoundedRectangle(&rrf(16.0, 518.0, PANEL_W - 32.0, 40.0, 8.0), &b_elev);
                            rt.DrawRoundedRectangle(&rrf(16.0, 518.0, PANEL_W - 32.0, 40.0, 8.0), &b_bd, 0.7, None);
                            draw_text("Ẩn xuống nền", 16.0, 518.0, PANEL_W - 32.0, 40.0, 12.5, true, TextAlign::Center, &b_ink);
                            hit!(16.0, 518.0, PANEL_W - 32.0, 40.0, PanelAction::BackToNormal);
                        }
                    }
                }
            }

            // Footer
            rt.FillRectangle(&rf(1.0, PANEL_H - 34.0, PANEL_W - 2.0, 0.8), &b_bd);
            draw_text(cfg_loc.footer_label(), 28.0, PANEL_H - 33.0, 260.0, 32.0, 12.0, false, TextAlign::Left, &b_mut);
            let foot_r = format!("v{} · {fps} FPS", env!("CARGO_PKG_VERSION"));
            draw_text(&foot_r, 296.0, PANEL_H - 33.0, 172.0, 32.0, 12.0, false, TextAlign::Right, &b_mut);

            // Keyboard focus ring
            if let Some(h) = self.kb_focus.and_then(|i| self.hits.get(i)) {
                let (top, bottom) = h.clip.unwrap_or((0.0, PANEL_H));
                rt.PushAxisAlignedClip(&rf(0.0, top, PANEL_W, bottom - top), D2D1_ANTIALIAS_MODE_ALIASED);
                rt.DrawRoundedRectangle(&rrf(h.x - 1.0, h.y - 1.0, h.w + 2.0, h.h + 2.0, 8.0), &b_ink, 2.0, None);
                rt.PopAxisAlignedClip();
            }

            // Press highlight and ripple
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
