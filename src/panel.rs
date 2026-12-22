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
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetWindowTextW, SetWindowPos, SetWindowTextW, ShowWindow,
    ES_AUTOHSCROLL, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WS_BORDER,
    WS_CHILD, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_TABSTOP,
};

pub const PANEL_W: f32 = 428.0;
pub const PANEL_H: f32 = 468.0;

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
    Error,
}

#[derive(Debug, Clone)]
pub enum PanelAction {
    None,
    OpenCatsTab,
    ToggleTheme,
    CheckUpdate,
    Close,
    SelectTab(PanelTab),
    SetCatCount(usize),
    SelectSlot(usize),
    SelectPalette(usize),
    SelectStyle(usize),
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

impl HitRect {
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

pub struct ControlPanel {
    pub hwnd: HWND,
    pub edit_time: HWND,
    pub edit_text: HWND,
    pub surface: LayeredSurface,
    pub x: i32,
    pub y: i32,
    pub scale: f32,
    pub visible: bool,
    pub tab: PanelTab,
    pub view_state: PanelState,
    pub new_rem_repeat: RepeatMode,
    pub thumb_pos: f32,
    pub drag_speed: bool,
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
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("TaskbarCatPanel"),
                w!("Con Mèo Taskbar"),
                WS_POPUP,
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
                WS_CHILD | WS_BORDER | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                64,
                24,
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
                WS_CHILD | WS_BORDER | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                190,
                24,
                hwnd,
                None,
                hinst,
                None,
            )?
        };
        unsafe {
            let _ = ShowWindow(edit_time, SW_HIDE);
            let _ = ShowWindow(edit_text, SW_HIDE);
        }

        let surface = LayeredSurface::new(renderer, wp, hp)?;
        Ok(Self {
            hwnd,
            edit_time,
            edit_text,
            surface,
            x: 0,
            y: 0,
            scale,
            visible: false,
            tab: PanelTab::Ctrl,
            view_state: PanelState::Normal,
            new_rem_repeat: RepeatMode::Daily,
            thumb_pos: 0.0,
            drag_speed: false,
            hits: Vec::new(),
        })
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

    pub fn position_above_tray(&mut self, bar_rect: RECT, dpi: u32, renderer: &D2DRenderer) {
        let scale = (dpi.max(96) as f32) / 96.0;
        let wp = (PANEL_W * scale).round() as i32;
        let hp = (PANEL_H * scale).round() as i32;
        self.scale = scale;
        let _ = self.surface.resize_if_needed(renderer, wp, hp);
        let margin = (14.0 * scale).round() as i32;
        self.x = (bar_rect.right - wp - margin).max(bar_rect.left + margin);
        self.y = (bar_rect.top - hp - margin).max(8);
        unsafe {
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, self.x, self.y, wp, hp, SWP_NOACTIVATE);
        }
    }

    pub fn set_visible(&mut self, show: bool, bar_rect: RECT, dpi: u32, renderer: &D2DRenderer) {
        self.visible = show;
        if show {
            self.position_above_tray(bar_rect, dpi, renderer);
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
                let wp = (PANEL_W * self.scale).round() as i32;
                let hp = (PANEL_H * self.scale).round() as i32;
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, self.x, self.y, wp, hp, SWP_SHOWWINDOW);
            }
        } else {
            unsafe {
                let _ = ShowWindow(self.edit_time, SW_HIDE);
                let _ = ShowWindow(self.edit_text, SW_HIDE);
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    pub fn hit_test(&self, lx: f32, ly: f32) -> PanelAction {
        for h in self.hits.iter().rev() {
            if h.contains(lx, ly) {
                return h.action.clone();
            }
        }
        PanelAction::None
    }

    pub fn speed_from_x(&self, lx: f32) -> f32 {
        let track_x = 186.0f32;
        let track_w = 180.0f32;
        let pct = ((lx - track_x) / track_w).clamp(0.0, 1.0);
        0.5 + pct * (2.4 - 0.5)
    }

    pub fn sync_ime_inputs(&self) {
        let show = self.visible && self.view_state == PanelState::Normal && self.tab == PanelTab::Rem;
        unsafe {
            if show {
                let tx = (14.0 * self.scale).round() as i32;
                let ty = (368.0 * self.scale).round() as i32;
                let tw = (66.0 * self.scale).round() as i32;
                let th = (24.0 * self.scale).round() as i32;
                let mx = (84.0 * self.scale).round() as i32;
                let mw = (196.0 * self.scale).round() as i32;
                let _ = SetWindowPos(self.edit_time, HWND::default(), tx, ty, tw, th, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                let _ = SetWindowPos(self.edit_text, HWND::default(), mx, ty, mw, th, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                let _ = ShowWindow(self.edit_time, SW_SHOW);
                let _ = ShowWindow(self.edit_text, SW_SHOW);
            } else {
                let _ = ShowWindow(self.edit_time, SW_HIDE);
                let _ = ShowWindow(self.edit_text, SW_HIDE);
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
        unsafe {
            let dm = if dark { 1i32 } else { 0i32 };
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dm as *const _ as *const _,
                std::mem::size_of_val(&dm) as u32,
            );
        }
        self.sync_ime_inputs();

        let target_thumb = match self.tab {
            PanelTab::Ctrl => 0.0,
            PanelTab::Cats => 1.0,
            PanelTab::Rem => 2.0,
        };
        self.thumb_pos += (target_thumb - self.thumb_pos) * 0.35;
        if (target_thumb - self.thumb_pos).abs() < 0.01 {
            self.thumb_pos = target_thumb;
        }

        let wp = (PANEL_W * self.scale).round() as i32;
        let hp = (PANEL_H * self.scale).round() as i32;
        if bind_dc(&self.surface.dc_rt, self.surface.hdc_mem, wp, hp).is_err() {
            return;
        }
        let Ok(rt) = self.surface.dc_rt.cast::<ID2D1RenderTarget>() else { return };

        self.hits.clear();
        let active_cat = &cfg.cats[cfg.selected_slot.min(cfg.cat_count - 1)];
        let st = &STYLES[active_cat.style_idx % STYLES.len()];
        let accent = if dark { st.dark_accent } else { st.accent };
        let (season, holiday) = resolve_season_mode(&cfg.season_mode, date_ymd.0, date_ymd.1, date_ymd.2);
        let hmeta = holiday.map(holiday_meta);

        // Theme palette
        let panel_bg = if dark { hex_cf(0x1c1e26, 0.94) } else { hex_cf(0xfafbfe, 0.95) };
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
            rt.SetTransform(&windows::Foundation::Numerics::Matrix3x2 { M11: self.scale, M22: self.scale, ..Default::default() });
            rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

            let (Ok(b_panel), Ok(b_head), Ok(b_card), Ok(b_elev), Ok(b_track), Ok(b_bd), Ok(b_ink), Ok(b_mut), Ok(b_grn), Ok(b_acc), Ok(b_asoft), Ok(b_afg)) = (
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

            let draw_switch = |x: f32, y: f32, on: bool, mini: bool| {
                let (sw, sh, kr) = if mini { (26.0, 15.0, 5.5) } else { (32.0, 18.0, 7.0) };
                rt.FillRoundedRectangle(&rrf(x, y, sw, sh, sh * 0.5), if on { &b_grn } else { &b_track });
                let kx = if on { x + sw - kr - 2.0 } else { x + kr + 2.0 };
                if let Ok(bw) = make_brush(&rt, hex_cf(0xffffff, 1.0)) {
                    rt.FillEllipse(&el(kx, y + sh * 0.5, kr, kr), &bw);
                }
            };

            // Shell
            rt.FillRoundedRectangle(&rrf(0.5, 0.5, PANEL_W - 1.0, PANEL_H - 1.0, 20.0), &b_panel);
            rt.FillRoundedRectangle(&rrf(0.5, 0.5, PANEL_W - 1.0, 56.0, 20.0), &b_head);
            rt.DrawRoundedRectangle(&rrf(0.5, 0.5, PANEL_W - 1.0, PANEL_H - 1.0, 20.0), &b_bd, 1.0, None);
            rt.FillRectangle(&rf(1.0, 56.0, PANEL_W - 2.0, 0.8), &b_bd);

            // Header live cat avatar (click -> tab Chọn mèo)
            rt.FillRoundedRectangle(&rrf(14.0, 10.0, 36.0, 36.0, 11.0), &b_asoft);
            rt.DrawRoundedRectangle(&rrf(14.0, 10.0, 36.0, 36.0, 11.0), &b_bd, 0.7, None);
            draw_style_cat(&rt, renderer, active_cat.style_idx, active_cat.pal_idx, 32.0, 42.0, 0.72, 1.0, 0.4, CatMood::Sit, 0.0, 0.0, dark, has_headwear(cfg.season_fx, season, holiday));
            if cfg.season_fx {
                let mut prev = windows::Foundation::Numerics::Matrix3x2::default();
                rt.GetTransform(&mut prev);
                rt.SetTransform(&windows::Foundation::Numerics::Matrix3x2 { M11: 0.72 * self.scale, M22: 0.72 * self.scale, M31: 32.0 * self.scale, M32: 42.0 * self.scale, ..Default::default() });
                let mut fc = CatState::new(0, active_cat.style_idx, active_cat.pal_idx, 0.0);
                fc.jump_y = crate::sim::FOOT_Y;
                fc.mood = CatMood::Sit;
                draw_seasonal_accessory(&rt, renderer, &fc, season, holiday, 0.4);
                rt.SetTransform(&prev);
            }
            rt.FillEllipse(&el(49.0, 45.0, 4.5, 4.5), &b_acc);
            self.hits.push(HitRect { x: 14.0, y: 10.0, w: 36.0, h: 36.0, action: PanelAction::OpenCatsTab });

            // Header title & dynamic subtitle
            draw_text("Con Mèo Taskbar", 60.0, 11.0, 210.0, 18.0, 12.0, true, TextAlign::Left, &b_ink);
            let sub = if sim.meeting_mode {
                "Chế độ Họp · Đang ẩn mèo".to_string()
            } else if cfg.season_fx {
                let right = hmeta.as_ref().map(|m| m.label.to_string()).unwrap_or_else(|| format!("Mùa {}", season.label()));
                format!("{} bé · {right}", cfg.cat_count)
            } else {
                format!("{} bé · 15 loại mèo", cfg.cat_count)
            };
            draw_text(&sub, 60.0, 29.0, 230.0, 15.0, 9.0, false, TextAlign::Left, &b_mut);

            // Header circular icon buttons
            let hbtns = [
                (323.0, if dark { "☀" } else { "☾" }, PanelAction::ToggleTheme),
                (355.0, "↻", PanelAction::CheckUpdate),
                (387.0, "×", PanelAction::Close),
            ];
            for (bx, lbl, act) in hbtns {
                rt.FillEllipse(&el(bx + 13.5, 28.0, 13.5, 13.5), &b_card);
                rt.DrawEllipse(&el(bx + 13.5, 28.0, 13.5, 13.5), &b_bd, 0.7, None);
                draw_text(lbl, bx, 14.5, 27.0, 27.0, 12.0, true, TextAlign::Center, &b_ink);
                self.hits.push(HitRect { x: bx, y: 14.5, w: 27.0, h: 27.0, action: act });
            }

            // Sliding segmented 3-tab bar
            let nav_x = 13.0f32;
            let nav_y = 64.0f32;
            let nav_w = PANEL_W - 26.0;
            let tab_w = (nav_w - 6.0) / 3.0;
            if self.view_state == PanelState::Normal {
                rt.FillRoundedRectangle(&rrf(nav_x, nav_y, nav_w, 32.0, 11.0), &b_track);
                rt.DrawRoundedRectangle(&rrf(nav_x, nav_y, nav_w, 32.0, 11.0), &b_bd, 0.6, None);
                let thumb_x = nav_x + 3.0 + self.thumb_pos * tab_w;
                rt.FillRoundedRectangle(&rrf(thumb_x, nav_y + 3.0, tab_w, 26.0, 8.5), &b_elev);

                let tabs = [
                    (0, "Điều khiển", PanelTab::Ctrl),
                    (1, "Chọn mèo", PanelTab::Cats),
                    (2, "Nhắc việc", PanelTab::Rem),
                ];
                for (i, label, tb) in tabs {
                    let tx = nav_x + 3.0 + (i as f32) * tab_w;
                    let active = self.tab == tb;
                    draw_text(label, tx, nav_y + 3.0, tab_w, 26.0, 10.0, active, TextAlign::Center, if active { &b_ink } else { &b_mut });
                    if tb == PanelTab::Rem && (sim.cd_running || sim.eye_running) {
                        rt.FillEllipse(&el(tx + tab_w - 22.0, nav_y + 16.0, 2.5, 2.5), &b_acc);
                    }
                    self.hits.push(HitRect { x: tx, y: nav_y, w: tab_w, h: 32.0, action: PanelAction::SelectTab(tb) });
                }
            }

            // Content body area (y = 104..432)
            match self.view_state {
                PanelState::Normal => match self.tab {
                    PanelTab::Ctrl => {
                        // Group 1: Hero cat count + slots + fur swatches
                        rt.FillRoundedRectangle(&rrf(13.0, 105.0, PANEL_W - 26.0, 74.0, 14.0), &b_card);
                        rt.DrawRoundedRectangle(&rrf(13.0, 105.0, PANEL_W - 26.0, 74.0, 14.0), &b_bd, 0.7, None);
                        rt.FillRectangle(&rf(22.0, 142.0, PANEL_W - 44.0, 0.7), &b_bd);

                        draw_text("Số bé trên taskbar", 23.0, 110.0, 120.0, 14.0, 9.2, false, TextAlign::Left, &b_mut);
                        let summary = if cfg.cat_count > 1 {
                            format!("Đang chỉnh: Bé {} ({})", cfg.selected_slot + 1, st.name)
                        } else {
                            format!("{} · {}", st.name, st.pals[active_cat.pal_idx].name)
                        };
                        draw_text(&summary, 23.0, 123.0, 175.0, 16.0, 9.4, true, TextAlign::Left, &b_ink);
                        if cfg.cat_count > 1 {
                            for i in 0..cfg.cat_count {
                                let sx = 198.0 + (i as f32) * 30.0;
                                let sel = i == cfg.selected_slot;
                                rt.FillRoundedRectangle(&rrf(sx, 110.0, 27.0, 15.0, 7.5), if sel { &b_acc } else { &b_track });
                                draw_text(&format!("B{}", i + 1), sx, 110.0, 27.0, 15.0, 7.6, true, TextAlign::Center, if sel { &b_afg } else { &b_mut });
                                self.hits.push(HitRect { x: sx, y: 110.0, w: 27.0, h: 15.0, action: PanelAction::SelectSlot(i) });
                            }
                        }

                        // Count mini-seg
                        rt.FillRoundedRectangle(&rrf(288.0, 113.0, 116.0, 23.0, 8.0), &b_track);
                        for i in 0..3 {
                            let n = i + 1;
                            let bx = 290.0 + (i as f32) * 37.3;
                            let act = cfg.cat_count == n;
                            if act {
                                rt.FillRoundedRectangle(&rrf(bx, 115.0, 37.0, 19.0, 6.0), &b_elev);
                            }
                            draw_text(&format!("{n} bé"), bx, 115.0, 37.0, 19.0, 8.8, act, TextAlign::Center, if act { &b_ink } else { &b_mut });
                            self.hits.push(HitRect { x: bx, y: 113.0, w: 37.0, h: 23.0, action: PanelAction::SetCatCount(n) });
                        }

                        // Swatches row
                        draw_text(&format!("Màu lông ({})", st.name), 23.0, 146.0, 190.0, 14.0, 9.0, false, TextAlign::Left, &b_mut);
                        draw_text(st.pals[active_cat.pal_idx].name, 23.0, 159.0, 190.0, 15.0, 9.4, true, TextAlign::Left, &b_ink);
                        for (i, pal) in st.pals.iter().enumerate() {
                            let cx = 290.0 + (i as f32) * 26.0;
                            let cy = 160.5;
                            if let Ok(pb) = make_brush(&rt, cf(pal.a)) {
                                if i == active_cat.pal_idx {
                                    rt.FillEllipse(&el(cx, cy, 11.8, 11.8), &b_acc);
                                    rt.FillEllipse(&el(cx, cy, 10.2, 10.2), &b_elev);
                                }
                                rt.FillEllipse(&el(cx, cy, 8.8, 8.8), &pb);
                            }
                            self.hits.push(HitRect { x: cx - 11.0, y: cy - 11.0, w: 22.0, h: 22.0, action: PanelAction::SelectPalette(i) });
                        }

                        // Group 2: Speed slider + 4 mouse modes
                        rt.FillRoundedRectangle(&rrf(13.0, 185.0, PANEL_W - 26.0, 62.0, 14.0), &b_card);
                        rt.DrawRoundedRectangle(&rrf(13.0, 185.0, PANEL_W - 26.0, 62.0, 14.0), &b_bd, 0.7, None);
                        draw_text("Tốc độ chạy", 23.0, 193.0, 120.0, 18.0, 9.4, false, TextAlign::Left, &b_mut);
                        let pct = ((cfg.speed - 0.5) / (2.4 - 0.5)).clamp(0.0, 1.0);
                        rt.FillRoundedRectangle(&rrf(186.0, 199.0, 180.0, 6.0, 3.0), &b_track);
                        rt.FillRoundedRectangle(&rrf(186.0, 199.0, (180.0 * pct).max(6.0), 6.0, 3.0), &b_acc);
                        let kx = 186.0 + 180.0 * pct;
                        if let Ok(bw) = make_brush(&rt, hex_cf(0xffffff, 1.0)) {
                            rt.FillEllipse(&el(kx, 202.0, 7.5, 7.5), &bw);
                            rt.DrawEllipse(&el(kx, 202.0, 7.5, 7.5), &b_bd, 0.8, None);
                        }
                        self.hits.push(HitRect { x: 180.0, y: 190.0, w: 192.0, h: 24.0, action: PanelAction::SetSpeed(cfg.speed) });
                        draw_text(&format!("{:.1}×", cfg.speed), 370.0, 192.0, 34.0, 20.0, 9.6, true, TextAlign::Right, &b_acc);
                        self.hits.push(HitRect { x: 370.0, y: 190.0, w: 36.0, h: 22.0, action: PanelAction::ResetSpeed });

                        rt.FillRoundedRectangle(&rrf(23.0, 217.0, PANEL_W - 46.0, 24.0, 8.0), &b_track);
                        let mmodes = [
                            (MouseMode::Normal, "Bình thường"),
                            (MouseMode::Chase, "Đuổi chuột"),
                            (MouseMode::Avoid, "Né chuột"),
                            (MouseMode::Through, "Xuyên chuột"),
                        ];
                        let mw = (PANEL_W - 50.0) / 4.0;
                        for (i, (mm, lbl)) in mmodes.iter().enumerate() {
                            let mx = 25.0 + (i as f32) * mw;
                            let act = cfg.mouse_mode == *mm;
                            if act {
                                rt.FillRoundedRectangle(&rrf(mx, 219.0, mw, 20.0, 6.0), &b_elev);
                            }
                            draw_text(lbl, mx, 219.0, mw, 20.0, 8.5, act, TextAlign::Center, if act { &b_ink } else { &b_mut });
                            self.hits.push(HitRect { x: mx, y: 217.0, w: mw, h: 24.0, action: PanelAction::SetMouseMode(*mm) });
                        }

                        // 4 Quick Action Tiles
                        let hol_lbl = hmeta.as_ref().map(|m| m.short_btn).unwrap_or("Quà");
                        let tiles = [
                            ("Cá", 0x38bdf8, PanelAction::DropFish, false),
                            ("Len", 0xf43f5e, PanelAction::DropYarn, false),
                            (hol_lbl, accent, PanelAction::DropHoliday, false),
                            ("Họp", 0xf59e0b, PanelAction::ToggleMeeting, sim.meeting_mode),
                        ];
                        let qgap = 6.0f32;
                        let qw = (PANEL_W - 26.0 - 3.0 * qgap) / 4.0;
                        for (i, (lbl, col, act, active)) in tiles.into_iter().enumerate() {
                            let qx = 13.0 + (i as f32) * (qw + qgap);
                            let qy = 253.0;
                            if active {
                                if let Ok(wb) = make_brush(&rt, hex_cf(0xf59e0b, 0.22)) {
                                    rt.FillRoundedRectangle(&rrf(qx, qy, qw, 44.0, 13.0), &wb);
                                }
                                if let Ok(ws) = make_brush(&rt, warn) {
                                    rt.DrawRoundedRectangle(&rrf(qx, qy, qw, 44.0, 13.0), &ws, 0.9, None);
                                }
                            } else {
                                rt.FillRoundedRectangle(&rrf(qx, qy, qw, 44.0, 13.0), &b_card);
                                rt.DrawRoundedRectangle(&rrf(qx, qy, qw, 44.0, 13.0), &b_bd, 0.7, None);
                            }
                            if let Ok(ib) = make_brush(&rt, hex_cf(col, 0.22)) {
                                rt.FillRoundedRectangle(&rrf(qx + qw * 0.5 - 12.0, qy + 6.0, 24.0, 21.0, 7.0), &ib);
                            }
                            if let Ok(ic) = make_brush(&rt, hex_cf(col, 1.0)) {
                                let cx = qx + qw * 0.5;
                                let cy = qy + 16.5;
                                match i {
                                    0 => {
                                        // Mini fish icon
                                        rt.FillEllipse(&el(cx + 1.0, cy, 4.6, 2.7), &ic);
                                        rt.DrawLine(crate::renderer::pt(cx - 3.6, cy), crate::renderer::pt(cx - 6.6, cy - 2.6), &ic, 1.4, &renderer.stroke_round);
                                        rt.DrawLine(crate::renderer::pt(cx - 3.6, cy), crate::renderer::pt(cx - 6.6, cy + 2.6), &ic, 1.4, &renderer.stroke_round);
                                        if let Ok(eye) = make_brush(&rt, hex_cf(0x0f172a, 1.0)) {
                                            rt.FillEllipse(&el(cx + 3.2, cy - 0.6, 0.8, 0.8), &eye);
                                        }
                                    }
                                    1 => {
                                        // Mini yarn ball with thread
                                        rt.FillEllipse(&el(cx, cy, 4.3, 4.3), &ic);
                                        if let Ok(wht) = make_brush(&rt, hex_cf(0xffffff, 0.78)) {
                                            rt.DrawLine(crate::renderer::pt(cx - 2.6, cy - 1.5), crate::renderer::pt(cx + 2.6, cy + 1.5), &wht, 1.0, &renderer.stroke_round);
                                            rt.DrawLine(crate::renderer::pt(cx - 1.2, cy - 3.0), crate::renderer::pt(cx + 2.2, cy - 0.6), &wht, 0.9, &renderer.stroke_round);
                                        }
                                        rt.DrawLine(crate::renderer::pt(cx + 3.6, cy + 2.5), crate::renderer::pt(cx + 6.4, cy + 3.5), &ic, 1.1, &renderer.stroke_round);
                                    }
                                    2 => {
                                        // Mini gift box with ribbon
                                        rt.FillRoundedRectangle(&rrf(cx - 4.4, cy - 3.6, 8.8, 7.8, 1.4), &ic);
                                        if let Ok(rib) = make_brush(&rt, hex_cf(0xfacc15, 1.0)) {
                                            rt.FillRectangle(&rf(cx - 0.8, cy - 3.6, 1.6, 7.8), &rib);
                                            rt.FillRectangle(&rf(cx - 4.4, cy - 0.6, 8.8, 1.5), &rib);
                                        }
                                    }
                                    _ => {
                                        // Mini eye icon (Meeting mode)
                                        rt.DrawEllipse(&el(cx, cy, 5.2, 3.0), &ic, 1.2, None);
                                        rt.FillEllipse(&el(cx, cy, 1.8, 1.8), &ic);
                                        if active {
                                            rt.DrawLine(crate::renderer::pt(cx - 4.8, cy + 3.2), crate::renderer::pt(cx + 4.8, cy - 3.2), &ic, 1.3, &renderer.stroke_round);
                                        }
                                    }
                                }
                            }
                            draw_text(lbl, qx, qy + 28.0, qw, 13.0, 8.6, true, TextAlign::Center, if active { &b_ink } else { &b_mut });
                            self.hits.push(HitRect { x: qx, y: qy, w: qw, h: 44.0, action: act });
                        }

                        // 7 Toggle Switches
                        let tw = (PANEL_W - 26.0 - 5.0) / 2.0;
                        let toggles = [
                            (13.0, 303.0, tw, "Xuyên app giữa", cfg.cross_apps, PanelAction::ToggleCrossApps),
                            (13.0 + tw + 5.0, 303.0, tw, "Tiết kiệm 30 FPS", cfg.eco_30fps, PanelAction::ToggleEco),
                            (13.0, 333.0, tw, "Tắt chuyển động", cfg.is_static, PanelAction::ToggleStatic),
                            (13.0 + tw + 5.0, 333.0, tw, "Phản ứng CPU", cfg.react_cpu, PanelAction::ToggleCpu),
                            (13.0, 363.0, tw, "Ngủ ban đêm", cfg.react_night, PanelAction::ToggleNight),
                            (13.0 + tw + 5.0, 363.0, tw, "Tự mở (không UAC)", cfg.autostart, PanelAction::ToggleAutostart),
                            (13.0, 393.0, PANEL_W - 26.0, "Hiệu ứng mùa, nền đất & phụ kiện", cfg.season_fx, PanelAction::ToggleSeasonFx),
                        ];
                        for (tx, ty, w, lbl, on, act) in toggles {
                            rt.FillRoundedRectangle(&rrf(tx, ty, w, 25.0, 10.0), &b_card);
                            rt.DrawRoundedRectangle(&rrf(tx, ty, w, 25.0, 10.0), &b_bd, 0.6, None);
                            draw_text(lbl, tx + 9.0, ty, w - 50.0, 25.0, 8.8, on, TextAlign::Left, if on { &b_ink } else { &b_mut });
                            draw_switch(tx + w - 40.0, ty + 3.5, on, false);
                            self.hits.push(HitRect { x: tx, y: ty, w, h: 25.0, action: act });
                        }

                        // Status Pill + clickable Season Pill
                        rt.FillRoundedRectangle(&rrf(13.0, 422.0, PANEL_W - 26.0, 15.0, 7.5), &b_card);
                        rt.FillEllipse(&el(21.0, 429.5, 2.8, 2.8), &b_grn);
                        let gtxt = if sim.gaps.len() >= 2 {
                            format!("{} vùng trống · {}", sim.gaps.len(), if cfg.cross_apps { "Chạy xuyên" } else { "Giữ 1 vùng" })
                        } else {
                            "1 vùng trống".to_string()
                        };
                        draw_text(&gtxt, 28.0, 422.0, 190.0, 15.0, 8.2, false, TextAlign::Left, &b_mut);
                        let slbl = season_display_label(cfg.season_fx, season, holiday);
                        draw_text(&slbl, 220.0, 422.0, 186.0, 15.0, 8.2, true, TextAlign::Right, &b_acc);
                        self.hits.push(HitRect { x: 220.0, y: 420.0, w: 194.0, h: 19.0, action: PanelAction::CycleSeason });
                    }
                    PanelTab::Cats => {
                        draw_text(&format!("Gán cho: Bé {} · {}", cfg.selected_slot + 1, st.name), 15.0, 104.0, 220.0, 20.0, 9.2, true, TextAlign::Left, &b_acc);
                        for i in 0..cfg.cat_count {
                            let sx = 282.0 + (i as f32) * 44.0;
                            let sel = i == cfg.selected_slot;
                            rt.FillRoundedRectangle(&rrf(sx, 104.0, 40.0, 20.0, 10.0), if sel { &b_acc } else { &b_card });
                            draw_text(&format!("Bé {}", i + 1), sx, 104.0, 40.0, 20.0, 8.6, true, TextAlign::Center, if sel { &b_afg } else { &b_mut });
                            self.hits.push(HitRect { x: sx, y: 104.0, w: 40.0, h: 20.0, action: PanelAction::SelectSlot(i) });
                        }
                        // 5×3 grid of all 15 cat styles
                        let gap = 5.0f32;
                        let cell_w = (PANEL_W - 26.0 - 4.0 * gap) / 5.0;
                        let cell_h = 84.0f32;
                        for (i, s) in STYLES.iter().enumerate() {
                            let col = i % 5;
                            let row = i / 5;
                            let cx = 13.0 + (col as f32) * (cell_w + gap);
                            let cy = 130.0 + (row as f32) * (cell_h + gap);
                            let sel = i == active_cat.style_idx;
                            rt.FillRoundedRectangle(&rrf(cx, cy, cell_w, cell_h, 12.0), if sel { &b_asoft } else { &b_card });
                            rt.DrawRoundedRectangle(&rrf(cx, cy, cell_w, cell_h, 12.0), if sel { &b_acc } else { &b_bd }, if sel { 1.5 } else { 0.7 }, None);
                            draw_text(&format!("{:02}", i + 1), cx + 5.0, cy + 3.0, 20.0, 12.0, 7.2, true, TextAlign::Left, &b_mut);
                            if sel {
                                rt.FillEllipse(&el(cx + cell_w - 9.0, cy + 9.0, 6.0, 6.0), &b_acc);
                                draw_text("✓", cx + cell_w - 15.0, cy + 3.0, 12.0, 12.0, 7.4, true, TextAlign::Center, &b_afg);
                            }
                            draw_style_cat(&rt, renderer, i, 0, cx + cell_w * 0.5, cy + 61.0, 0.85, 1.0, 0.4, CatMood::Sit, 0.0, 0.0, dark, false);
                            draw_text(s.name, cx + 2.0, cy + 66.0, cell_w - 4.0, 15.0, 7.6, sel, TextAlign::Center, if sel { &b_ink } else { &b_mut });
                            self.hits.push(HitRect { x: cx, y: cy, w: cell_w, h: cell_h, action: PanelAction::SelectStyle(i) });
                        }
                        // Bottom color bar
                        rt.FillRoundedRectangle(&rrf(13.0, 398.0, PANEL_W - 26.0, 32.0, 11.0), &b_card);
                        rt.DrawRoundedRectangle(&rrf(13.0, 398.0, PANEL_W - 26.0, 32.0, 11.0), &b_bd, 0.7, None);
                        draw_text(&format!("Màu lông: {}", st.pals[active_cat.pal_idx].name), 22.0, 398.0, 200.0, 32.0, 9.0, true, TextAlign::Left, &b_ink);
                        for (i, pal) in st.pals.iter().enumerate() {
                            let sx = 290.0 + (i as f32) * 26.0;
                            let sy = 414.0;
                            if let Ok(pb) = make_brush(&rt, cf(pal.a)) {
                                if i == active_cat.pal_idx {
                                    rt.FillEllipse(&el(sx, sy, 11.5, 11.5), &b_acc);
                                    rt.FillEllipse(&el(sx, sy, 9.8, 9.8), &b_elev);
                                }
                                rt.FillEllipse(&el(sx, sy, 8.4, 8.4), &pb);
                            }
                            self.hits.push(HitRect { x: sx - 11.0, y: sy - 11.0, w: 22.0, h: 22.0, action: PanelAction::SelectPalette(i) });
                        }
                    }
                    PanelTab::Rem => {
                        let cfg_cd_sec = ((cfg.countdown_hours as u32) * 3600 + (cfg.countdown_mins as u32) * 60).max(60);
                        // Countdown card (left)
                        let cw = 228.0f32;
                        rt.FillRoundedRectangle(&rrf(13.0, 105.0, cw, 92.0, 13.0), if sim.cd_running { &b_asoft } else { &b_card });
                        rt.DrawRoundedRectangle(&rrf(13.0, 105.0, cw, 92.0, 13.0), if sim.cd_running { &b_acc } else { &b_bd }, 0.8, None);
                        draw_text("Đếm ngược", 22.0, 110.0, 100.0, 14.0, 8.6, false, TextAlign::Left, &b_mut);
                        let cd_st = if sim.cd_running { "Đang chạy" } else if sim.cd_sec < cfg_cd_sec { "Tạm dừng" } else { "Sẵn sàng" };
                        draw_text(cd_st, 128.0, 110.0, 104.0, 14.0, 8.4, sim.cd_running, TextAlign::Right, if sim.cd_running { &b_grn } else { &b_mut });
                        draw_text(&fmt_hms(sim.cd_sec), 22.0, 124.0, 180.0, 22.0, 15.0, true, TextAlign::Left, &b_ink);

                        // Hours / mins steppers + presets
                        let mut draw_step = |x: f32, val: String, dec: PanelAction, inc: PanelAction| {
                            rt.FillRoundedRectangle(&rrf(x, 149.0, 52.0, 18.0, 6.0), &b_track);
                            draw_text("-", x, 149.0, 14.0, 18.0, 10.0, true, TextAlign::Center, &b_ink);
                            draw_text(&val, x + 14.0, 149.0, 24.0, 18.0, 8.4, true, TextAlign::Center, &b_ink);
                            draw_text("+", x + 38.0, 149.0, 14.0, 18.0, 10.0, true, TextAlign::Center, &b_ink);
                            self.hits.push(HitRect { x, y: 149.0, w: 16.0, h: 18.0, action: dec });
                            self.hits.push(HitRect { x: x + 36.0, y: 149.0, w: 16.0, h: 18.0, action: inc });
                        };
                        draw_step(22.0, format!("{}h", cfg.countdown_hours), PanelAction::CdHoursDelta(-1), PanelAction::CdHoursDelta(1));
                        draw_step(78.0, format!("{}p", cfg.countdown_mins), PanelAction::CdMinsDelta(-1), PanelAction::CdMinsDelta(1));
                        for (i, (ph, pm, lbl)) in [(0, 5, "5p"), (0, 15, "15p"), (0, 30, "30p"), (1, 0, "1h")].into_iter().enumerate() {
                            let px = 135.0 + (i as f32) * 25.0;
                            rt.FillRoundedRectangle(&rrf(px, 149.0, 23.0, 18.0, 9.0), &b_elev);
                            draw_text(lbl, px, 149.0, 23.0, 18.0, 7.6, true, TextAlign::Center, &b_mut);
                            self.hits.push(HitRect { x: px, y: 149.0, w: 23.0, h: 18.0, action: PanelAction::CdPreset(ph, pm) });
                        }
                        // Countdown buttons
                        let cdbtns = [
                            (22.0, 84.0, if sim.cd_running { "Tạm dừng" } else { "Bắt đầu" }, true, PanelAction::CdToggle),
                            (110.0, 64.0, "Đặt lại", false, PanelAction::CdReset),
                            (178.0, 54.0, "Test", false, PanelAction::CdTest),
                        ];
                        for (bx, bw, lbl, pri, act) in cdbtns {
                            rt.FillRoundedRectangle(&rrf(bx, 171.0, bw, 20.0, 10.0), if pri { &b_acc } else { &b_elev });
                            draw_text(lbl, bx, 171.0, bw, 20.0, 8.2, true, TextAlign::Center, if pri { &b_afg } else { &b_ink });
                            self.hits.push(HitRect { x: bx, y: 171.0, w: bw, h: 20.0, action: act });
                        }
                        let cd_pct = (sim.cd_sec as f32 / cfg_cd_sec as f32).clamp(0.0, 1.0);
                        rt.FillRectangle(&rf(13.0, 194.5, cw, 2.5), &b_track);
                        rt.FillRectangle(&rf(13.0, 194.5, cw * cd_pct, 2.5), &b_acc);

                        // Eye break card (right)
                        let ex = 247.0f32;
                        let ew = 168.0f32;
                        rt.FillRoundedRectangle(&rrf(ex, 105.0, ew, 92.0, 13.0), if sim.eye_running { &b_asoft } else { &b_card });
                        rt.DrawRoundedRectangle(&rrf(ex, 105.0, ew, 92.0, 13.0), if sim.eye_running { &b_acc } else { &b_bd }, 0.8, None);
                        draw_text("Nghỉ mắt 20-20-20", ex + 9.0, 110.0, 115.0, 14.0, 8.2, false, TextAlign::Left, &b_mut);
                        draw_text(if sim.eye_running { "Chạy" } else { "Tắt" }, ex + 120.0, 110.0, 39.0, 14.0, 8.0, sim.eye_running, TextAlign::Right, if sim.eye_running { &b_grn } else { &b_mut });
                        draw_text(&fmt_sec(sim.eye_sec), ex + 9.0, 124.0, ew - 18.0, 22.0, 15.0, true, TextAlign::Left, &b_ink);
                        draw_text("Nhìn xa 6m trong 20s", ex + 9.0, 149.0, ew - 18.0, 16.0, 8.0, false, TextAlign::Left, &b_mut);
                        rt.FillRoundedRectangle(&rrf(ex + 9.0, 171.0, 90.0, 20.0, 10.0), &b_acc);
                        draw_text(if sim.eye_running { "Tạm dừng" } else { "Bắt đầu" }, ex + 9.0, 171.0, 90.0, 20.0, 8.2, true, TextAlign::Center, &b_afg);
                        self.hits.push(HitRect { x: ex + 9.0, y: 171.0, w: 90.0, h: 20.0, action: PanelAction::EyeToggle });
                        rt.FillRoundedRectangle(&rrf(ex + 104.0, 171.0, 55.0, 20.0, 10.0), &b_elev);
                        draw_text("Test", ex + 104.0, 171.0, 55.0, 20.0, 8.2, true, TextAlign::Center, &b_ink);
                        self.hits.push(HitRect { x: ex + 104.0, y: 171.0, w: 55.0, h: 20.0, action: PanelAction::EyeTest });
                        let eye_pct = (sim.eye_sec as f32 / (20.0 * 60.0)).clamp(0.0, 1.0);
                        rt.FillRectangle(&rf(ex, 194.5, ew, 2.5), &b_track);
                        rt.FillRectangle(&rf(ex, 194.5, ew * eye_pct, 2.5), &b_acc);

                        // Sound bar
                        rt.FillRoundedRectangle(&rrf(13.0, 203.0, PANEL_W - 26.0, 30.0, 11.0), &b_card);
                        rt.DrawRoundedRectangle(&rrf(13.0, 203.0, PANEL_W - 26.0, 30.0, 11.0), &b_bd, 0.7, None);
                        draw_switch(22.0, 210.5, cfg.sound_on, true);
                        draw_text("Âm báo", 53.0, 203.0, 50.0, 30.0, 8.8, true, TextAlign::Left, if cfg.sound_on { &b_ink } else { &b_mut });
                        self.hits.push(HitRect { x: 18.0, y: 204.0, w: 84.0, h: 28.0, action: PanelAction::ToggleSound });
                        rt.FillRoundedRectangle(&rrf(110.0, 207.0, 224.0, 22.0, 7.0), &b_elev);
                        draw_text(&format!("{} ▾", cfg.sound_type.label()), 118.0, 207.0, 208.0, 22.0, 8.8, false, TextAlign::Left, &b_ink);
                        self.hits.push(HitRect { x: 110.0, y: 207.0, w: 224.0, h: 22.0, action: PanelAction::CycleSound });
                        rt.FillRoundedRectangle(&rrf(340.0, 207.0, 68.0, 22.0, 11.0), &b_elev);
                        draw_text("Thử âm", 340.0, 207.0, 68.0, 22.0, 8.4, true, TextAlign::Center, &b_acc);
                        self.hits.push(HitRect { x: 340.0, y: 207.0, w: 68.0, h: 22.0, action: PanelAction::TestSound });

                        // Reminder rows (pill toggle switches — NO checkboxes!)
                        let max_show = 4;
                        for (idx, r) in cfg.reminders.iter().take(max_show).enumerate() {
                            let ry = 239.0 + (idx as f32) * 31.0;
                            rt.FillRoundedRectangle(&rrf(13.0, ry, PANEL_W - 26.0, 27.0, 10.0), &b_card);
                            rt.DrawRoundedRectangle(&rrf(13.0, ry, PANEL_W - 26.0, 27.0, 10.0), &b_bd, 0.6, None);
                            draw_text(&r.time, 22.0, ry, 42.0, 27.0, 10.2, true, TextAlign::Left, if r.on { &b_acc } else { &b_mut });
                            draw_text(&r.text, 66.0, ry, 212.0, 27.0, 9.0, false, TextAlign::Left, if r.on { &b_ink } else { &b_mut });
                            let rep = if r.repeat == RepeatMode::Daily { "Hàng ngày" } else { "1 lần" };
                            rt.FillRoundedRectangle(&rrf(282.0, ry + 6.0, 62.0, 15.0, 7.5), &b_track);
                            draw_text(rep, 282.0, ry + 6.0, 62.0, 15.0, 7.4, false, TextAlign::Center, &b_mut);
                            draw_switch(352.0, ry + 6.0, r.on, true);
                            self.hits.push(HitRect { x: 348.0, y: ry, w: 36.0, h: 27.0, action: PanelAction::ToggleReminder(r.id) });
                            draw_text("×", 388.0, ry, 20.0, 27.0, 11.0, true, TextAlign::Center, &b_mut);
                            self.hits.push(HitRect { x: 386.0, y: ry, w: 24.0, h: 27.0, action: PanelAction::DeleteReminder(r.id) });
                        }
                        if cfg.reminders.is_empty() {
                            draw_text("Chưa có lịch nhắc — thêm ở bên dưới.", 14.0, 260.0, PANEL_W - 28.0, 24.0, 9.2, false, TextAlign::Center, &b_mut);
                        }

                        // Native EDIT inputs are positioned at y = 368; render Add button & Demo button.
                        rt.FillRoundedRectangle(&rrf(286.0, 368.0, 60.0, 24.0, 8.0), &b_track);
                        let rep_lbl = if self.new_rem_repeat == RepeatMode::Daily { "Hàng ngày" } else { "1 lần" };
                        draw_text(rep_lbl, 286.0, 368.0, 60.0, 24.0, 7.8, false, TextAlign::Center, &b_ink);
                        self.hits.push(HitRect {
                            x: 286.0, y: 368.0, w: 60.0, h: 24.0,
                            action: PanelAction::ToggleNewRepeat,
                        });
                        rt.FillRoundedRectangle(&rrf(352.0, 368.0, 63.0, 24.0, 12.0), &b_acc);
                        draw_text("+ Thêm", 352.0, 368.0, 63.0, 24.0, 8.6, true, TextAlign::Center, &b_afg);
                        self.hits.push(HitRect { x: 352.0, y: 368.0, w: 63.0, h: 24.0, action: PanelAction::AddReminder });

                        rt.FillRoundedRectangle(&rrf(13.0, 398.0, PANEL_W - 26.0, 28.0, 14.0), &b_elev);
                        rt.DrawRoundedRectangle(&rrf(13.0, 398.0, PANEL_W - 26.0, 28.0, 14.0), &b_bd, 0.7, None);
                        draw_text("Thử nhắc việc ngay (có âm báo)", 13.0, 398.0, PANEL_W - 26.0, 28.0, 9.2, true, TextAlign::Center, &b_ink);
                        self.hits.push(HitRect { x: 13.0, y: 398.0, w: PANEL_W - 26.0, h: 28.0, action: PanelAction::DemoReminder });
                    }
                },
                PanelState::Empty => {
                    rt.FillRoundedRectangle(&rrf(14.0, 74.0, PANEL_W - 28.0, 350.0, 15.0), &b_card);
                    draw_text("LẦN CHẠY ĐẦU", 30.0, 190.0, 200.0, 18.0, 9.4, true, TextAlign::Left, &b_grn);
                    draw_text("Chưa có lịch nhắc hay dữ liệu", 30.0, 214.0, 368.0, 24.0, 13.0, true, TextAlign::Left, &b_ink);
                    draw_text("Mèo đã sẵn sàng chạy trên taskbar. Hãy chọn 1–3 bé, thả cá hoặc thêm lịch nhắc nhé!", 30.0, 244.0, 368.0, 44.0, 10.0, false, TextAlign::Left, &b_mut);
                    rt.FillRoundedRectangle(&rrf(30.0, 298.0, 150.0, 30.0, 15.0), &b_acc);
                    draw_text("Bắt đầu sử dụng", 30.0, 298.0, 150.0, 30.0, 9.5, true, TextAlign::Center, &b_afg);
                    self.hits.push(HitRect { x: 30.0, y: 298.0, w: 150.0, h: 30.0, action: PanelAction::BackToNormal });
                }
                PanelState::Updating => {
                    rt.FillRoundedRectangle(&rrf(14.0, 74.0, PANEL_W - 28.0, 350.0, 15.0), &b_card);
                    let pct = match upd_state { UpdateState::Downloading(p) => *p, UpdateState::Ready(_) => 100, _ => 42 };
                    if let Ok(wb) = make_brush(&rt, warn) {
                        draw_text("CẬP NHẬT", 30.0, 180.0, 200.0, 18.0, 9.4, true, TextAlign::Left, &wb);
                    }
                    let title = match upd_state {
                        UpdateState::UpToDate => "Bạn đang dùng bản mới nhất (v1.0.0)".to_string(),
                        UpdateState::Ready(v) => format!("Sẵn sàng cập nhật v{v}"),
                        _ => format!("Đang kiểm tra / tải ({pct}%)"),
                    };
                    draw_text(&title, 30.0, 204.0, 368.0, 24.0, 12.2, true, TextAlign::Left, &b_ink);
                    rt.FillRoundedRectangle(&rrf(30.0, 238.0, 368.0, 8.0, 4.0), &b_track);
                    rt.FillRoundedRectangle(&rrf(30.0, 238.0, 368.0 * (pct as f32 / 100.0), 8.0, 4.0), &b_acc);
                    draw_text("Kiểm tra HTTPS + đối chiếu SHA-256 + thay file nguyên tử", 30.0, 254.0, 368.0, 30.0, 9.2, false, TextAlign::Left, &b_mut);
                    rt.FillRoundedRectangle(&rrf(30.0, 294.0, 120.0, 28.0, 14.0), &b_elev);
                    draw_text("Đóng", 30.0, 294.0, 120.0, 28.0, 9.2, true, TextAlign::Center, &b_ink);
                    self.hits.push(HitRect { x: 30.0, y: 294.0, w: 120.0, h: 28.0, action: PanelAction::BackToNormal });
                }
                PanelState::Error => {
                    rt.FillRoundedRectangle(&rrf(14.0, 74.0, PANEL_W - 28.0, 350.0, 15.0), &b_card);
                    if let Ok(eb) = make_brush(&rt, err_c) {
                        rt.DrawRoundedRectangle(&rrf(14.0, 74.0, PANEL_W - 28.0, 350.0, 15.0), &eb, 1.0, None);
                        draw_text("LỖI CẬP NHẬT", 30.0, 180.0, 200.0, 18.0, 9.4, true, TextAlign::Left, &eb);
                    }
                    let msg = match upd_state {
                        UpdateState::Error(e) => e.as_str(),
                        _ => "Không thể kết nối hoặc mã băm SHA-256 không khớp.",
                    };
                    draw_text(msg, 30.0, 206.0, 368.0, 62.0, 10.0, true, TextAlign::Left, &b_ink);
                    draw_text("Bản hiện tại và lịch nhắc của bạn hoàn toàn an toàn.", 30.0, 270.0, 368.0, 24.0, 9.2, false, TextAlign::Left, &b_mut);
                    rt.FillRoundedRectangle(&rrf(30.0, 304.0, 110.0, 28.0, 14.0), &b_acc);
                    draw_text("Đóng", 30.0, 304.0, 110.0, 28.0, 9.2, true, TextAlign::Center, &b_afg);
                    self.hits.push(HitRect { x: 30.0, y: 304.0, w: 110.0, h: 28.0, action: PanelAction::BackToNormal });
                }
            }

            // Footer
            rt.FillRectangle(&rf(1.0, PANEL_H - 28.0, PANEL_W - 2.0, 0.8), &b_bd);
            draw_text(cfg_loc.footer_label(), 14.0, PANEL_H - 27.0, 210.0, 26.0, 8.6, false, TextAlign::Left, &b_mut);
            let foot_r = format!("{fps} FPS · {} ♥", sim.total_pets);
            draw_text(&foot_r, 230.0, PANEL_H - 27.0, 184.0, 26.0, 8.6, true, TextAlign::Right, &b_grn);

            let _ = rt.EndDraw(None, None);
        }

        // Present via UpdateLayeredWindow-less BitBlt using DC? For WS_POPUP non-layered,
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
            let _ = DestroyWindow(self.edit_time);
            let _ = DestroyWindow(self.edit_text);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
