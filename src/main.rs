#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod bubble;
mod config;
mod overlay;
mod panel;
mod renderer;
mod seasons;
mod sim;
mod sound;
mod styles;
mod taskbar;
mod tray;
mod updater;

use bubble::{BubbleAction, ReminderBubble};
use config::{
    load_config_from, resolve_config_path, save_config_to, AppConfig, ConfigLocation, MouseMode,
    ReminderItem, RepeatMode, ThemeMode,
};
use overlay::TaskbarOverlay;
use panel::{ControlPanel, PanelAction, PanelState, PanelTab};
use renderer::D2DRenderer;
use seasons::{cycle_season_mode, holiday_meta, resolve_season_mode, ToyKind};
use sim::{fmt_hms, Simulation};
use sound::{play_alert, play_ui_sfx, UiSfx};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use styles::STYLES;
use taskbar::{
    discover_taskbars_fast, is_fullscreen_or_busy, local_datetime, refresh_existing_taskbar_rects,
    start_uia_gap_worker, system_prefers_dark, CpuMonitor, TaskbarInfo,
};
use tray::{
    TrayIcon, MENU_CHECK_UPDATE, MENU_DROP_FISH, MENU_DROP_YARN, MENU_MEETING, MENU_OPEN_PANEL,
    MENU_QUIT, WM_TRAYICON,
};
use updater::{UpdateState, WM_UPDATE_RESTART};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CreateMutexW, CreateWaitableTimerExW, ReleaseMutex, SetWaitableTimer,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, RegisterHotKey, ReleaseCapture, SetCapture, UnregisterHotKey, MOD_ALT, MOD_CONTROL,
    VK_ESCAPE,
};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, HDC, PAINTSTRUCT};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DispatchMessageW, GetCursorPos, MsgWaitForMultipleObjects, PeekMessageW,
    PostQuitMessage, RegisterClassW, TranslateMessage, HTCLIENT, HTTRANSPARENT, MSG, PM_REMOVE,
    QS_ALLINPUT, WA_INACTIVE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_COMMAND, WM_CTLCOLOREDIT,
    WM_DESTROY, WM_ERASEBKGND, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT, WM_RBUTTONUP, WM_TIMER, WNDCLASSW,
};

const EN_KILLFOCUS: u16 = 0x0200;
const EN_CHANGE: u16 = 0x0300;

const HOTKEY_MEETING: i32 = 1;
const TIMER_ONE_SEC: usize = 1;
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

struct AppState {
    cfg_path: PathBuf,
    cfg_loc: ConfigLocation,
    cfg: AppConfig,
    sim: Simulation,
    renderer: D2DRenderer,
    overlays: Vec<TaskbarOverlay>,
    taskbars: Vec<TaskbarInfo>,
    uia_gaps: Arc<Mutex<Option<Vec<sim::Gap>>>>,
    panel: ControlPanel,
    bubble: ReminderBubble,
    tray: TrayIcon,
    cpu: CpuMonitor,
    upd_state: Arc<Mutex<UpdateState>>,
    system_dark: bool,
    fps_frames: u32,
    fps_last: Instant,
    measured_fps: u32,
    last_frame: Instant,
    fullscreen_busy: bool,
    sec_ticks: u32,
    overlay_dirty: bool,
    panel_closed_at: Instant,
    hover_suppress_until: Instant,
    house_hover_timer: f32,
    panel_leave_timer: f32,
    cursor_pt: windows::Win32::Foundation::POINT,
    relaunch_exe: Option<PathBuf>,
    house_drag_down: bool,
    house_drag_moved: bool,
    house_drag_start_x: f32,
    house_drag_offset_x: f32,
    quit: bool,
    last_date: (i32, u32, u32),
}

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

impl AppState {
    fn is_dark(&self) -> bool {
        match self.cfg.theme_mode {
            ThemeMode::Auto => self.system_dark,
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        }
    }

    fn accent(&self) -> u32 {
        let slot = self.cfg.selected_slot.min(self.cfg.cat_count - 1);
        let st = &STYLES[self.cfg.cats[slot].style_idx % STYLES.len()];
        if self.is_dark() {
            st.dark_accent
        } else {
            st.accent
        }
    }

    fn save(&self) {
        let _ = save_config_to(&self.cfg_path, &self.cfg);
    }

    fn primary_taskbar(&self) -> Option<&TaskbarInfo> {
        self.taskbars.first()
    }

    fn toggle_panel(&mut self) {
        self.toggle_panel_at(None);
    }

    fn sync_cat_name_field(&mut self) {
        let name = self.cfg.cats[self.cfg.selected_slot].name.clone();
        self.panel.set_cat_name_input(&name);
    }

    fn open_panel_at(&mut self, anchor_x: Option<f32>, activate: bool) {
        let Some(tb) = self.primary_taskbar().cloned() else { return };
        self.sync_cat_name_field();
        self.panel.begin_open(tb.bar_rect, tb.dpi, &self.renderer, anchor_x, activate);
        self.panel_leave_timer = 0.0;
        self.render_panel();
        self.overlay_dirty = true;
        self.sync_overlays_visibility();
    }

    fn close_panel_smooth(&mut self, suppress_hover_ms: u64) {
        if self.panel.is_open_or_opening() {
            if self.panel.tab == PanelTab::Cats {
                let s = self.cfg.selected_slot;
                let nm = self.panel.read_cat_name_input();
                if self.cfg.cats[s].name != nm {
                    self.cfg.cats[s].name = nm;
                    self.save();
                }
            }
            self.panel.begin_close();
            self.panel_closed_at = Instant::now();
            if suppress_hover_ms > 0 {
                self.hover_suppress_until = Instant::now() + Duration::from_millis(suppress_hover_ms);
            }
            self.overlay_dirty = true;
        }
    }

    fn toggle_panel_at(&mut self, anchor_x: Option<f32>) {
        if self.panel.is_open_or_opening() {
            self.close_panel_smooth(500);
        } else {
            self.open_panel_at(anchor_x, true);
        }
    }

    fn toggle_meeting(&mut self) {
        self.sim.meeting_mode = !self.sim.meeting_mode;
        if self.sim.meeting_mode {
            self.sim.active_reminder = None;
            self.bubble.hide();
        }
        self.sync_overlays_visibility();
        self.render_panel();
    }

    fn sync_overlays_visibility(&mut self) {
        for (i, ov) in self.overlays.iter_mut().enumerate() {
            if let Some(tb) = self.taskbars.get(i) {
                let show = !self.sim.meeting_mode && !self.fullscreen_busy && !tb.is_hidden_now;
                ov.sync_rect(&self.renderer, tb.bar_rect, tb.dpi, show);
            }
        }
    }

    fn render_panel(&mut self) {
        let fps = if self.sim.meeting_mode || self.cfg.is_static {
            0
        } else if self.cfg.eco_30fps {
            30
        } else {
            self.measured_fps
        };
        let dark = self.is_dark();
        let upd = self.upd_state.lock().map(|g| g.clone()).unwrap_or(UpdateState::Idle);
        self.panel.render(
            &self.renderer,
            &self.cfg,
            &self.sim,
            self.cfg_loc,
            &upd,
            self.last_date,
            fps,
            dark,
        );
    }

    fn refresh_taskbars_full(&mut self) {
        let mut tbs = discover_taskbars_fast();
        if let Ok(guard) = self.uia_gaps.lock() {
            if let Some(ref exact_gaps) = *guard {
                if let Some(first) = tbs.first_mut() {
                    first.gaps = exact_gaps.clone();
                }
            }
        }
        if !tbs.is_empty() {
            self.taskbars = tbs;
            while self.overlays.len() < self.taskbars.len() {
                let tb = &self.taskbars[self.overlays.len()];
                if let Ok(ov) = TaskbarOverlay::new(&self.renderer, tb.bar_rect, tb.dpi, tb.hwnd) {
                    self.overlays.push(ov);
                } else {
                    break;
                }
            }
            if self.overlays.len() > self.taskbars.len() {
                self.overlays.truncate(self.taskbars.len());
            }
            self.sim.set_gaps(self.taskbars[0].gaps.clone());
            self.sync_overlays_visibility();
        }
    }

    fn refresh_taskbars_fast(&mut self) {
        refresh_existing_taskbar_rects(&mut self.taskbars);
        if let Ok(guard) = self.uia_gaps.lock() {
            if let Some(ref exact_gaps) = *guard {
                if let Some(first) = self.taskbars.first_mut() {
                    if first.gaps != *exact_gaps {
                        first.gaps = exact_gaps.clone();
                        self.sim.set_gaps(first.gaps.clone());
                    }
                }
            }
        }
        self.sync_overlays_visibility();
    }

    fn handle_panel_action(&mut self, act: PanelAction) {
        let accent = self.accent();
        let (y, mo, d, h, mi, _) = local_datetime();
        match act {
            PanelAction::None => {}
            PanelAction::OpenCatsTab => {
                self.panel.view_state = PanelState::Normal;
                self.panel.tab = PanelTab::Cats;
                self.sync_cat_name_field();
            }
            PanelAction::ToggleTheme => {
                self.cfg.theme_mode = if self.is_dark() { ThemeMode::Light } else { ThemeMode::Dark };
                self.save();
            }
            PanelAction::CheckUpdate | PanelAction::RetryUpdate => {
                self.panel.view_state = PanelState::Updating;
                let busy = self
                    .upd_state
                    .lock()
                    .map(|g| {
                        matches!(
                            *g,
                            UpdateState::Checking
                                | UpdateState::Downloading { .. }
                                | UpdateState::Verifying { .. }
                                | UpdateState::Installing { .. }
                                | UpdateState::Ready(_)
                        )
                    })
                    .unwrap_or(false);
                if !busy {
                    self.start_update_check();
                }
            }
            PanelAction::StartUpdateDownload => {
                let manifest = self.upd_state.lock().ok().and_then(|g| match &*g {
                    UpdateState::Available(m) => Some(m.clone()),
                    _ => None,
                });
                if let Some(m) = manifest {
                    let notify_hwnd_raw = self.overlays.first().map(|o| o.hwnd.0 as isize).unwrap_or(0);
                    updater::spawn_download_flow(m, Arc::clone(&self.upd_state), notify_hwnd_raw);
                }
            }
            PanelAction::Close => {
                self.close_panel_smooth(600);
                return;
            }
            PanelAction::SelectTab(tb) => {
                if self.panel.tab == PanelTab::Cats && tb != PanelTab::Cats {
                    let s = self.cfg.selected_slot;
                    let nm = self.panel.read_cat_name_input();
                    if self.cfg.cats[s].name != nm {
                        self.cfg.cats[s].name = nm;
                        self.save();
                    }
                }
                self.panel.tab = tb;
                if tb == PanelTab::Cats {
                    self.sync_cat_name_field();
                }
            }
            PanelAction::SetCatCount(n) => {
                self.cfg.cat_count = n.clamp(1, 3);
                if self.cfg.selected_slot >= self.cfg.cat_count {
                    self.cfg.selected_slot = 0;
                }
                self.sync_cat_name_field();
                self.save();
            }
            PanelAction::SelectSlot(i) => {
                if i < self.cfg.cat_count {
                    if self.panel.tab == PanelTab::Cats {
                        let prev = self.cfg.selected_slot;
                        let nm = self.panel.read_cat_name_input();
                        self.cfg.cats[prev].name = nm;
                    }
                    self.cfg.selected_slot = i;
                    self.sync_cat_name_field();
                    self.save();
                }
            }
            PanelAction::SelectPalette(pi) => {
                let s = self.cfg.selected_slot;
                self.cfg.cats[s].pal_idx = pi;
                self.sim.sync_cats_from_config(&self.cfg);
                let cx = self.sim.cats[s].x;
                self.sim.emit_burst(cx, sim::FOOT_Y - 22.0, sim::ParticleKind::Spark, 5, accent);
                self.save();
            }
            PanelAction::SelectStyle(si) => {
                let s = self.cfg.selected_slot;
                self.cfg.cats[s].style_idx = si % STYLES.len();
                self.cfg.cats[s].pal_idx = 0;
                self.sim.sync_cats_from_config(&self.cfg);
                self.sim.cats[s].trigger_jump(10.0);
                let cx = self.sim.cats[s].x;
                self.sim.emit_burst(cx, sim::FOOT_Y - 22.0, sim::ParticleKind::Spark, 6, accent);
                self.save();
            }
            PanelAction::SaveCatName => {
                let s = self.cfg.selected_slot;
                let nm = self.panel.read_cat_name_input();
                self.cfg.cats[s].name = nm;
                self.sync_cat_name_field();
                self.sim.cats[s].trigger_jump(9.0);
                let cx = self.sim.cats[s].x;
                self.sim.emit_burst(cx, sim::FOOT_Y - 22.0, sim::ParticleKind::Heart, 4, accent);
                self.save();
            }
            PanelAction::SetSpeed(sp) => {
                self.cfg.speed = sp.clamp(0.5, 2.4);
                self.save();
            }
            PanelAction::ResetSpeed => {
                self.cfg.speed = 1.2;
                self.save();
            }
            PanelAction::SetMouseMode(mm) => {
                self.cfg.mouse_mode = mm;
                self.save();
            }
            PanelAction::DropFish => self.sim.drop_toy(ToyKind::Fish, None, accent),
            PanelAction::DropYarn => self.sim.drop_toy(ToyKind::Yarn, None, accent),
            PanelAction::DropHoliday => {
                let (_, hol) = resolve_season_mode(&self.cfg.season_mode, y, mo, d);
                let kind = hol.map(|hh| holiday_meta(hh).item_kind).unwrap_or(ToyKind::Gift);
                self.sim.drop_toy(kind, None, accent);
            }
            PanelAction::ToggleMeeting => self.toggle_meeting(),
            PanelAction::ToggleCrossApps => { self.cfg.cross_apps = !self.cfg.cross_apps; self.save(); }
            PanelAction::ToggleEco => { self.cfg.eco_30fps = !self.cfg.eco_30fps; self.save(); }
            PanelAction::ToggleStatic => { self.cfg.is_static = !self.cfg.is_static; self.save(); }
            PanelAction::ToggleCpu => { self.cfg.react_cpu = !self.cfg.react_cpu; self.save(); }
            PanelAction::ToggleNight => { self.cfg.react_night = !self.cfg.react_night; self.save(); }
            PanelAction::ToggleAutostart => {
                let next = !self.cfg.autostart;
                if autostart::set_autostart(next).is_ok() {
                    self.cfg.autostart = next;
                    self.save();
                }
            }
            PanelAction::ToggleSeasonFx => {
                self.cfg.season_fx = !self.cfg.season_fx;
                if !self.cfg.season_fx {
                    self.sim.weather.clear();
                }
                self.save();
            }
            PanelAction::CycleSeason => {
                self.cfg.season_mode = cycle_season_mode(&self.cfg.season_mode).to_string();
                self.sim.weather.clear();
                self.save();
            }
            PanelAction::CdHoursDelta(delta) => {
                let next = (self.cfg.countdown_hours as i32 + delta).clamp(0, 23) as u8;
                self.cfg.countdown_hours = next;
                if !self.sim.cd_running {
                    self.sim.cd_sec = (self.cfg.countdown_hours as u32) * 3600 + (self.cfg.countdown_mins as u32) * 60;
                }
                self.save();
            }
            PanelAction::CdMinsDelta(delta) => {
                let next = (self.cfg.countdown_mins as i32 + delta).clamp(0, 59) as u8;
                self.cfg.countdown_mins = next;
                if !self.sim.cd_running {
                    self.sim.cd_sec = (self.cfg.countdown_hours as u32) * 3600 + (self.cfg.countdown_mins as u32) * 60;
                }
                self.save();
            }
            PanelAction::CdPreset(ph, pm) => {
                self.sim.cd_running = false;
                self.cfg.countdown_hours = ph;
                self.cfg.countdown_mins = pm;
                self.sim.cd_sec = (ph as u32) * 3600 + (pm as u32) * 60;
                self.save();
            }
            PanelAction::CdToggle => {
                if !self.sim.cd_running && self.sim.cd_sec == 0 {
                    let cfg_s = (self.cfg.countdown_hours as u32) * 3600 + (self.cfg.countdown_mins as u32) * 60;
                    if cfg_s == 0 {
                        self.cfg.countdown_mins = 1;
                        self.sim.cd_sec = 60;
                    } else {
                        self.sim.cd_sec = cfg_s;
                    }
                }
                self.sim.cd_running = !self.sim.cd_running;
            }
            PanelAction::CdReset => {
                self.sim.cd_running = false;
                self.sim.cd_sec = (self.cfg.countdown_hours as u32) * 3600 + (self.cfg.countdown_mins as u32) * 60;
            }
            PanelAction::CdTest => {
                let total = ((self.cfg.countdown_hours as u32) * 3600 + (self.cfg.countdown_mins as u32) * 60).max(60);
                self.sim.trigger_reminder("Đếm ngược (Thử)", format!("Đã hết {}! Nghỉ tay một chút nhé.", fmt_hms(total)), "Đếm ngược", self.cfg.cat_count, accent);
                if self.cfg.sound_on { play_alert(self.cfg.sound_type); }
            }
            PanelAction::EyeToggle => self.sim.eye_running = !self.sim.eye_running,
            PanelAction::EyeTest => {
                self.sim.trigger_reminder("Nghỉ mắt 20-20-20", "Nhìn xa khoảng 6m trong 20 giây để dịu mắt nhé!", "20 phút", self.cfg.cat_count, accent);
                if self.cfg.sound_on { play_alert(self.cfg.sound_type); }
            }
            PanelAction::ToggleSound => { self.cfg.sound_on = !self.cfg.sound_on; self.save(); }
            PanelAction::CycleSound => {
                self.cfg.sound_type = self.cfg.sound_type.next();
                if self.cfg.sound_on { play_alert(self.cfg.sound_type); }
                self.save();
            }
            PanelAction::TestSound => play_alert(self.cfg.sound_type),
            PanelAction::ToggleReminder(id) => {
                if let Some(r) = self.cfg.reminders.iter_mut().find(|r| r.id == id) {
                    r.on = !r.on;
                    self.save();
                }
            }
            PanelAction::DeleteReminder(id) => {
                self.cfg.reminders.retain(|r| r.id != id);
                self.save();
            }
            PanelAction::ToggleNewRepeat => {
                self.panel.new_rem_repeat = match self.panel.new_rem_repeat {
                    RepeatMode::Daily => RepeatMode::Once,
                    RepeatMode::Once => RepeatMode::Daily,
                };
            }
            PanelAction::AddReminder => {
                let (time, text) = self.panel.read_reminder_inputs();
                let id = self.cfg.next_rem_id;
                self.cfg.next_rem_id += 1;
                self.cfg.reminders.push(ReminderItem {
                    id,
                    time,
                    text,
                    repeat: self.panel.new_rem_repeat,
                    on: true,
                    fired_key: String::new(),
                });
                self.cfg.reminders.sort_by(|a, b| a.time.cmp(&b.time));
                self.panel.clear_reminder_text();
                self.save();
            }
            PanelAction::DemoReminder => {
                let msg = self.cfg.reminders.iter().find(|r| r.on).map(|r| r.text.clone()).unwrap_or_else(|| "Uống 1 ly nước & giãn cơ!".to_string());
                self.sim.trigger_reminder(format!("Nhắc việc · {h:02}:{mi:02}"), msg, "Thử ngay", self.cfg.cat_count, accent);
                if self.cfg.sound_on { play_alert(self.cfg.sound_type); }
            }
            PanelAction::BackToNormal => {
                self.cfg.first_run = false;
                self.panel.view_state = PanelState::Normal;
                if let Ok(mut g) = self.upd_state.lock() {
                    let keep = matches!(
                        *g,
                        UpdateState::Downloading { .. }
                            | UpdateState::Verifying { .. }
                            | UpdateState::Installing { .. }
                            | UpdateState::Ready(_)
                    );
                    if !keep {
                        *g = UpdateState::Idle;
                    }
                }
                self.save();
            }
        }
        self.overlay_dirty = true;
        self.panel.sync_ime_inputs();
        self.render_panel();
    }

    fn start_update_check(&mut self) {
        let url = self.cfg.update_manifest_url.trim().to_string();
        if url.is_empty() {
            if let Ok(mut g) = self.upd_state.lock() {
                *g = UpdateState::UpToDate { current: APP_VERSION.to_string() };
            }
            return;
        }
        updater::spawn_check_flow(url, APP_VERSION.to_string(), Arc::clone(&self.upd_state));
    }

    fn on_one_second(&mut self) {
        self.sec_ticks = self.sec_ticks.wrapping_add(1);
        self.system_dark = system_prefers_dark();
        self.fullscreen_busy = is_fullscreen_or_busy();
        let (y, mo, d, h, mi, _) = local_datetime();
        self.last_date = (y, mo, d);
        self.sim.night = h >= 22 || h < 6;
        self.sim.cpu_high = self.cpu.sample_percent() >= 82.0;

        let accent = self.accent();
        if self.sim.tick_one_second(&mut self.cfg, y, mo, d, h, mi, accent) && self.cfg.sound_on {
            play_alert(self.cfg.sound_type);
        }
        if self.sec_ticks % 5 == 0 {
            self.refresh_taskbars_full();
        } else {
            self.refresh_taskbars_fast();
        }
        if self.panel.visible {
            self.render_panel();
        }
    }

    fn frame_interval(&self) -> Duration {
        let hz = self.primary_taskbar().map(|t| t.refresh_hz).unwrap_or(60);
        if self.panel.is_transitioning() {
            return Duration::from_secs_f32(1.0 / hz.clamp(60, 240) as f32);
        }
        let static_idle = self.cfg.is_static
            && !self.overlay_dirty
            && self.sim.toy.is_none()
            && self.sim.particles.is_empty()
            && self.sim.popups.is_empty()
            && !self.sim.cats.iter().any(|c| c.is_jumping);
        let target_fps = if static_idle {
            2
        } else if self.cfg.eco_30fps {
            30
        } else {
            hz.clamp(30, 60)
        };
        Duration::from_secs_f32(1.0 / target_fps as f32)
    }

    fn update_panel_hover(&mut self, dt: f32) {
        let Some(ov) = self.overlays.first() else { return };
        let Some(tb) = self.primary_taskbar().cloned() else { return };
        let logical_w = (ov.width_px as f32) / ov.scale;
        let lx = (self.cursor_pt.x - ov.x) as f32 / ov.scale;
        let ly = (self.cursor_pt.y - ov.y) as f32 / ov.scale;
        let hx = self.sim.house_x(logical_w, self.cfg.house_x);
        let over_house = !self.sim.meeting_mode
            && !self.house_drag_down
            && !self.house_drag_moved
            && self.sim.is_house_hit(logical_w, self.cfg.house_x, lx, ly);

        if over_house && Instant::now() >= self.hover_suppress_until {
            self.panel_leave_timer = 0.0;
            if !self.panel.is_open_or_opening() {
                self.house_hover_timer += dt;
                if self.house_hover_timer >= 0.08 {
                    self.house_hover_timer = 0.0;
                    self.open_panel_at(Some(hx), false);
                }
            }
            return;
        }

        self.house_hover_timer = 0.0;
        if !self.panel.is_open_or_opening() {
            self.panel_leave_timer = 0.0;
            return;
        }

        let wp = (panel::PANEL_W * self.panel.scale).round() as i32;
        let hp = (panel::PANEL_H * self.panel.scale).round() as i32;
        let pad = (14.0 * self.panel.scale).round() as i32;
        let px = self.cursor_pt.x;
        let py = self.cursor_pt.y;
        let in_panel = px >= self.panel.x - pad
            && px <= self.panel.x + wp + pad
            && py >= self.panel.y - pad
            && py <= self.panel.y + hp + pad + 8;

        let hx_px = ov.x + (hx * ov.scale).round() as i32;
        let bridge_half = (44.0 * ov.scale).round() as i32;
        let in_bridge = px >= hx_px - bridge_half
            && px <= hx_px + bridge_half
            && py >= self.panel.y + hp - 4
            && py <= tb.bar_rect.bottom;

        let focused = unsafe { GetFocus() };
        let editing_or_busy = self.panel.drag_speed
            || self.panel.view_state == PanelState::Updating
            || focused == self.panel.edit_time
            || focused == self.panel.edit_text
            || focused == self.panel.edit_cat_name;

        if in_panel || in_bridge || over_house || editing_or_busy {
            self.panel_leave_timer = 0.0;
        } else {
            self.panel_leave_timer += dt;
            if self.panel_leave_timer >= 0.28 {
                self.panel_leave_timer = 0.0;
                self.close_panel_smooth(0);
            }
        }
    }

    fn step_and_render(&mut self) {
        let now = Instant::now();
        let min_frame = self.frame_interval();
        if now.duration_since(self.last_frame) < min_frame {
            return;
        }
        let dt = now.duration_since(self.last_frame).as_secs_f32().clamp(0.001, 0.05);
        self.last_frame = now;

        self.fps_frames += 1;
        if now.duration_since(self.fps_last) >= Duration::from_millis(500) {
            let secs = now.duration_since(self.fps_last).as_secs_f32().max(0.001);
            self.measured_fps = (self.fps_frames as f32 / secs).round() as u32;
            self.fps_frames = 0;
            self.fps_last = now;
        }

        self.update_panel_hover(dt);
        if self.panel.visible && self.panel.step_animation(dt, !self.cfg.is_static) {
            self.render_panel();
        }

        let dark = self.is_dark();
        let accent = self.accent();
        let (season, holiday) = resolve_season_mode(&self.cfg.season_mode, self.last_date.0, self.last_date.1, self.last_date.2);

        let logical_w = self
            .primary_taskbar()
            .map(|tb| (tb.bar_rect.right - tb.bar_rect.left) as f32 / ((tb.dpi.max(96) as f32) / 96.0))
            .unwrap_or(1200.0);

        if !self.sim.meeting_mode && !self.fullscreen_busy {
            if let Some(tb) = self.primary_taskbar() {
                if !tb.is_hidden_now {
                    self.sim.update(&self.cfg, logical_w, dt, self.last_date.0, self.last_date.1, self.last_date.2, accent);
                }
            }
            for ov in &self.overlays {
                if ov.is_buried_under_owner() {
                    ov.ensure_topmost();
                }
                ov.render(&self.renderer, &self.sim, self.cfg.cat_count, self.cfg.season_fx, season, holiday, dark, self.panel.visible, accent, self.cfg.house_x, self.house_drag_moved);
            }
            self.overlay_dirty = false;
            if let Some(tb) = self.primary_taskbar().cloned() {
                let max_slot = self.cfg.cat_count.saturating_sub(1);
                if let Some(rem) = self.sim.active_reminder.clone() {
                    let ci = rem.cat_idx.min(max_slot);
                    let cname = self.cfg.cat_name(ci);
                    self.bubble.show_and_render(&self.renderer, tb.bar_rect, self.sim.cats[ci].x, tb.dpi, &rem, &cname, dark, accent);
                } else if let Some(q) = self.sim.ambient_quote.clone() {
                    let ci = q.cat_idx.min(max_slot);
                    let st_name = STYLES[self.sim.cats[ci].style_idx % STYLES.len()].name;
                    let speaker = format!("{} · {st_name}", self.cfg.cat_name(ci));
                    self.bubble.show_quote_and_render(&self.renderer, tb.bar_rect, self.sim.cats[ci].x, tb.dpi, &speaker, &q.text, dark, accent);
                } else {
                    self.bubble.hide();
                }
            } else {
                self.bubble.hide();
            }
        } else {
            self.bubble.hide();
        }
    }
}

unsafe extern "system" fn overlay_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => {
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            let hit = APP.with(|cell| {
                let Ok(b) = cell.try_borrow() else { return false };
                let Some(app) = b.as_ref() else { return false };
                if app.sim.meeting_mode {
                    return false;
                }
                if let Some(ov) = app.overlays.iter().find(|o| o.hwnd == hwnd) {
                    let lx = (x - ov.x) as f32 / ov.scale;
                    let ly = (y - ov.y) as f32 / ov.scale;
                    let logical_w = (ov.width_px as f32) / ov.scale;
                    // House button stays clickable even in Through mouse mode.
                    if app.sim.is_house_hit(logical_w, app.cfg.house_x, lx, ly) {
                        return true;
                    }
                    if app.cfg.mouse_mode == MouseMode::Through || ly < 22.0 {
                        return false;
                    }
                    let count = app.cfg.cat_count.clamp(1, 3);
                    for i in 0..count {
                        if (lx - app.sim.cats[i].x).abs() <= 26.0 {
                            return true;
                        }
                    }
                    if let Some(ref toy) = app.sim.toy {
                        if (lx - toy.x).abs() <= 16.0 && (ly - toy.y).abs() <= 16.0 {
                            return true;
                        }
                    }
                }
                false
            });
            LRESULT(if hit { HTCLIENT as isize } else { HTTRANSPARENT as isize })
        }
        WM_LBUTTONDOWN => {
            let lx_raw = (lparam.0 & 0xffff) as i16 as f32;
            let ly_raw = ((lparam.0 >> 16) & 0xffff) as i16 as f32;
            let mut capture_house = false;
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        let (scale, logical_w) = app
                            .overlays
                            .iter()
                            .find(|o| o.hwnd == hwnd)
                            .map(|o| (o.scale, (o.width_px as f32) / o.scale))
                            .unwrap_or((1.0, 1200.0));
                        let lx = lx_raw / scale;
                        let ly = ly_raw / scale;
                        if app.sim.is_house_hit(logical_w, app.cfg.house_x, lx, ly) {
                            let cur_hx = app.sim.house_x(logical_w, app.cfg.house_x);
                            app.house_drag_down = true;
                            app.house_drag_moved = false;
                            app.house_drag_start_x = lx;
                            app.house_drag_offset_x = lx - cur_hx;
                            capture_house = true;
                            return;
                        }
                        let accent = app.accent();
                        let count = app.cfg.cat_count;
                        app.sim.pet_cat_at(lx, count, accent);
                        app.overlay_dirty = true;
                    }
                }
            });
            if capture_house {
                SetCapture(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let lx_raw = (lparam.0 & 0xffff) as i16 as f32;
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        if !app.house_drag_down {
                            return;
                        }
                        let (scale, logical_w) = app
                            .overlays
                            .iter()
                            .find(|o| o.hwnd == hwnd)
                            .map(|o| (o.scale, (o.width_px as f32) / o.scale))
                            .unwrap_or((1.0, 1200.0));
                        let lx = lx_raw / scale;
                        if !app.house_drag_moved && (lx - app.house_drag_start_x).abs() > 5.0 {
                            app.house_drag_moved = true;
                        }
                        if app.house_drag_moved {
                            let max_x = (logical_w - 24.0).max(24.0);
                            let target_x = (lx - app.house_drag_offset_x).clamp(24.0, max_x);
                            let def_x = app.sim.default_house_x(logical_w);
                            if (target_x - def_x).abs() <= 10.0 {
                                app.cfg.house_x = None;
                            } else {
                                app.cfg.house_x = Some(target_x);
                            }
                            app.overlay_dirty = true;
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let mut release = false;
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        if !app.house_drag_down {
                            return;
                        }
                        release = true;
                        let moved = app.house_drag_moved;
                        app.house_drag_down = false;
                        app.house_drag_moved = false;
                        let logical_w = app
                            .overlays
                            .iter()
                            .find(|o| o.hwnd == hwnd)
                            .map(|o| (o.width_px as f32) / o.scale)
                            .unwrap_or(1200.0);
                        let cur_hx = app.sim.house_x(logical_w, app.cfg.house_x);
                        if moved {
                            app.save();
                            let accent = app.accent();
                            let lbl = if app.cfg.house_x.is_none() { "Cạnh nút Start" } else { "Đã đặt nhà" };
                            app.sim.emit_burst(cur_hx, sim::FOOT_Y - 22.0, sim::ParticleKind::Spark, 5, accent);
                            app.sim.add_popup(cur_hx, sim::FOOT_Y - 36.0, lbl, accent);
                            app.overlay_dirty = true;
                        } else if app.panel_closed_at.elapsed() > Duration::from_millis(240) {
                            app.toggle_panel_at(Some(cur_hx));
                        }
                    }
                }
            });
            if release {
                let _ = ReleaseCapture();
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        app.house_drag_down = false;
                        app.house_drag_moved = false;
                    }
                }
            });
            LRESULT(0)
        }
        WM_MBUTTONDOWN => {
            let lx_raw = (lparam.0 & 0xffff) as i16 as f32;
            let ly_raw = ((lparam.0 >> 16) & 0xffff) as i16 as f32;
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        let (scale, logical_w) = app
                            .overlays
                            .iter()
                            .find(|o| o.hwnd == hwnd)
                            .map(|o| (o.scale, (o.width_px as f32) / o.scale))
                            .unwrap_or((1.0, 1200.0));
                        let lx = lx_raw / scale;
                        let ly = ly_raw / scale;
                        let accent = app.accent();
                        if app.sim.is_house_hit(logical_w, app.cfg.house_x, lx, ly) {
                            app.cfg.house_x = None;
                            app.save();
                            let hx = app.sim.house_x(logical_w, None);
                            app.sim.add_popup(hx, sim::FOOT_Y - 36.0, "Cạnh nút Start", accent);
                            app.overlay_dirty = true;
                            return;
                        }
                        let kind = if app.sim.rng.next_f32() < 0.5 { ToyKind::Fish } else { ToyKind::Yarn };
                        app.sim.drop_toy(kind, Some(lx), accent);
                        app.overlay_dirty = true;
                    }
                }
            });
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        app.toggle_panel();
                    }
                }
            });
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 as i32 == HOTKEY_MEETING {
                APP.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut() {
                        if let Some(app) = b.as_mut() {
                            app.toggle_meeting();
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_ONE_SEC {
                APP.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut() {
                        if let Some(app) = b.as_mut() {
                            app.on_one_second();
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_TRAYICON => {
            let ev = (lparam.0 & 0xffff) as u32;
            if ev == WM_LBUTTONUP {
                APP.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut() {
                        if let Some(app) = b.as_mut() {
                            app.toggle_panel();
                        }
                    }
                });
            } else if ev == WM_RBUTTONUP {
                let cmd = APP.with(|cell| {
                    cell.try_borrow().ok().and_then(|b| b.as_ref().map(|a| a.tray.show_context_menu(a.sim.meeting_mode))).unwrap_or(0)
                });
                APP.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut() {
                        if let Some(app) = b.as_mut() {
                            let accent = app.accent();
                            match cmd {
                                MENU_OPEN_PANEL => app.toggle_panel(),
                                MENU_DROP_FISH => {
                                    app.sim.drop_toy(ToyKind::Fish, None, accent);
                                    app.overlay_dirty = true;
                                }
                                MENU_DROP_YARN => {
                                    app.sim.drop_toy(ToyKind::Yarn, None, accent);
                                    app.overlay_dirty = true;
                                }
                                MENU_MEETING => app.toggle_meeting(),
                                MENU_CHECK_UPDATE => {
                                    if let Some(tb) = app.primary_taskbar().cloned() {
                                        app.panel.set_visible(true, tb.bar_rect, tb.dpi, &app.renderer, None);
                                    }
                                    app.handle_panel_action(PanelAction::CheckUpdate);
                                }
                                MENU_QUIT => {
                                    app.save();
                                    app.quit = true;
                                    PostQuitMessage(0);
                                }
                                _ => {}
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_UPDATE_RESTART => {
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        app.save();
                        app.relaunch_exe = std::env::current_exe().ok();
                        app.quit = true;
                    }
                }
            });
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn panel_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_ACTIVATE => {
            if (wparam.0 & 0xffff) == WA_INACTIVE as usize {
                let other = HWND(lparam.0 as *mut _);
                APP.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut() {
                        if let Some(app) = b.as_mut() {
                            let is_child = other == app.panel.hwnd
                                || other == app.panel.edit_time
                                || other == app.panel.edit_text
                                || other == app.panel.edit_cat_name;
                            if !is_child && app.panel.is_open_or_opening() {
                                app.close_panel_smooth(0);
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == VK_ESCAPE.0 as usize {
                APP.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut() {
                        if let Some(app) = b.as_mut() {
                            if app.panel.is_open_or_opening() {
                                app.close_panel_smooth(500);
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let ctrl = HWND(lparam.0 as *mut _);
            let code = ((wparam.0 >> 16) & 0xffff) as u16;
            if code == EN_CHANGE || code == EN_KILLFOCUS {
                APP.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut() {
                        if let Some(app) = b.as_mut() {
                            if ctrl == app.panel.edit_cat_name && !app.panel.syncing_cat_name {
                                let s = app.cfg.selected_slot;
                                let nm = app.panel.read_cat_name_input();
                                if app.cfg.cats[s].name != nm {
                                    app.cfg.cats[s].name = nm;
                                    if code == EN_KILLFOCUS {
                                        app.save();
                                    }
                                    app.render_panel();
                                } else if code == EN_KILLFOCUS {
                                    app.save();
                                }
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let brush = APP.with(|cell| {
                let Ok(b) = cell.try_borrow() else { return None };
                let app = b.as_ref()?;
                let dark = app.is_dark();
                Some(app.panel.handle_ctlcolor_edit(HDC(wparam.0 as *mut _), dark))
            });
            if let Some(hb) = brush {
                LRESULT(hb.0 as isize)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xffff) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as f32;
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        let lx = x / app.panel.scale;
                        let ly = y / app.panel.scale;
                        let (act, rect) = app.panel.hit_test_with_rect(lx, ly);
                        if !matches!(act, PanelAction::None) {
                            app.panel.trigger_click_fx(lx, ly, rect);
                        }
                        if matches!(act, PanelAction::SetSpeed(_)) {
                            app.panel.drag_speed = true;
                            let sp = app.panel.speed_from_x(lx);
                            app.handle_panel_action(PanelAction::SetSpeed(sp));
                        } else if !matches!(act, PanelAction::None) {
                            let sfx = match &act {
                                PanelAction::DropFish | PanelAction::DropYarn | PanelAction::DropHoliday => Some(UiSfx::Toy),
                                PanelAction::CdTest | PanelAction::EyeTest | PanelAction::DemoReminder | PanelAction::TestSound | PanelAction::CycleSound => None,
                                PanelAction::ToggleCrossApps => Some(if !app.cfg.cross_apps { UiSfx::ToggleOn } else { UiSfx::ToggleOff }),
                                PanelAction::ToggleEco => Some(if !app.cfg.eco_30fps { UiSfx::ToggleOn } else { UiSfx::ToggleOff }),
                                PanelAction::ToggleStatic => Some(if !app.cfg.is_static { UiSfx::ToggleOn } else { UiSfx::ToggleOff }),
                                PanelAction::ToggleCpu => Some(if !app.cfg.react_cpu { UiSfx::ToggleOn } else { UiSfx::ToggleOff }),
                                PanelAction::ToggleNight => Some(if !app.cfg.react_night { UiSfx::ToggleOn } else { UiSfx::ToggleOff }),
                                PanelAction::ToggleAutostart => Some(if !app.cfg.autostart { UiSfx::ToggleOn } else { UiSfx::ToggleOff }),
                                PanelAction::ToggleSeasonFx => Some(if !app.cfg.season_fx { UiSfx::ToggleOn } else { UiSfx::ToggleOff }),
                                PanelAction::ToggleSound => Some(if !app.cfg.sound_on { UiSfx::ToggleOn } else { UiSfx::ToggleOff }),
                                PanelAction::ToggleMeeting => Some(if !app.sim.meeting_mode { UiSfx::ToggleOn } else { UiSfx::ToggleOff }),
                                PanelAction::ToggleReminder(id) => {
                                    let next_on = app.cfg.reminders.iter().find(|r| r.id == *id).map(|r| !r.on).unwrap_or(true);
                                    Some(if next_on { UiSfx::ToggleOn } else { UiSfx::ToggleOff })
                                }
                                _ => Some(UiSfx::Click),
                            };
                            let allow_sfx = app.cfg.sound_on || matches!(act, PanelAction::ToggleSound);
                            app.handle_panel_action(act);
                            if allow_sfx && app.cfg.sound_on {
                                if let Some(s) = sfx {
                                    play_ui_sfx(s);
                                }
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        if app.panel.drag_speed {
                            let x = (lparam.0 & 0xffff) as i16 as f32;
                            let sp = app.panel.speed_from_x(x / app.panel.scale);
                            app.handle_panel_action(PanelAction::SetSpeed(sp));
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        app.panel.drag_speed = false;
                    }
                }
            });
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        app.render_panel();
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn bubble_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xffff) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as f32;
            APP.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    if let Some(app) = b.as_mut() {
                        let act = app.bubble.hit_test(x / app.bubble.scale, y / app.bubble.scale);
                        match act {
                            BubbleAction::Done => {
                                app.sim.active_reminder = None;
                                app.sim.ambient_quote = None;
                                app.bubble.hide();
                                if app.cfg.sound_on {
                                    play_ui_sfx(UiSfx::Click);
                                }
                            }
                            BubbleAction::Snooze => {
                                let (_, _, _, h, mi, _) = local_datetime();
                                let accent = app.accent();
                                app.sim.snooze_active_reminder(&mut app.cfg, &format!("{h:02}:{mi:02}"), accent);
                                app.save();
                                app.bubble.hide();
                                if app.cfg.sound_on {
                                    play_ui_sfx(UiSfx::Click);
                                }
                            }
                            BubbleAction::None => {}
                        }
                    }
                }
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn register_classes() {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        for (name, proc_fn) in [
            (w!("TaskbarCatOverlay"), Some(overlay_wndproc as _)),
            (w!("TaskbarCatPanel"), Some(panel_wndproc as _)),
            (w!("TaskbarCatBubble"), Some(bubble_wndproc as _)),
        ] {
            let wc = WNDCLASSW {
                lpfnWndProc: proc_fn,
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(name.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
        }
    }
}

fn main() {
    let after_update = std::env::args().any(|a| a == "--updated");
    let max_attempts = if after_update { 40 } else { 20 };
    let mutex_handle = unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut held = None;
        for attempt in 0..max_attempts {
            if let Ok(h) = CreateMutexW(None, true, w!("Local\\TaskbarCat_SingleInstance")) {
                if GetLastError() != ERROR_ALREADY_EXISTS {
                    held = Some(h);
                    break;
                }
                let _ = CloseHandle(h);
            }
            if attempt + 1 < max_attempts {
                std::thread::sleep(Duration::from_millis(150));
            }
        }
        let Some(h) = held else {
            return;
        };
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        h
    };
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(dir) = cur_exe.parent() {
            let _ = std::fs::remove_file(dir.join("taskbar-cat.exe.bak"));
            let _ = std::fs::remove_file(dir.join("taskbar-cat.exe.old"));
        }
    }

    register_classes();

    let (cfg_path, cfg_loc) = resolve_config_path();
    let mut cfg = load_config_from(&cfg_path);
    cfg.autostart = autostart::is_autostart_enabled();
    let Ok(renderer) = D2DRenderer::new() else {
        unsafe { CoUninitialize() };
        return;
    };

    let taskbars = discover_taskbars_fast();
    let first_tb = taskbars.first().cloned().unwrap_or(TaskbarInfo {
        hwnd: HWND::default(),
        bar_rect: windows::Win32::Foundation::RECT { left: 0, top: 1032, right: 1920, bottom: 1080 },
        monitor_rect: windows::Win32::Foundation::RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
        dpi: 96,
        refresh_hz: 60,
        is_autohide: false,
        is_hidden_now: false,
        gaps: vec![sim::Gap { x1: 160.0, x2: 760.0 }],
    });
    let uia_gaps = start_uia_gap_worker(first_tb.hwnd.0 as isize);

    let mut overlays = Vec::new();
    for tb in &taskbars {
        if let Ok(ov) = TaskbarOverlay::new(&renderer, tb.bar_rect, tb.dpi, tb.hwnd) {
            overlays.push(ov);
        }
    }
    if overlays.is_empty() {
        if let Ok(ov) = TaskbarOverlay::new(&renderer, first_tb.bar_rect, first_tb.dpi, first_tb.hwnd) {
            overlays.push(ov);
        }
    }

    let host_hwnd = overlays.first().map(|o| o.hwnd).unwrap_or_default();
    let Ok(mut panel) = ControlPanel::new(&renderer, first_tb.dpi) else {
        unsafe { CoUninitialize() };
        return;
    };
    if cfg.first_run {
        panel.view_state = PanelState::Empty;
    }
    let Ok(bubble) = ReminderBubble::new(&renderer, first_tb.dpi) else {
        unsafe { CoUninitialize() };
        return;
    };
    let tray = TrayIcon::new(host_hwnd);

    let (y, mo, d, h, _, _) = local_datetime();
    let mut sim = Simulation::new(&cfg, (y as u64) * 10000 + (mo as u64) * 100 + d as u64 + 1337);
    sim.night = h >= 22 || h < 6;
    sim.set_gaps(first_tb.gaps.clone());

    unsafe {
        let _ = RegisterHotKey(host_hwnd, HOTKEY_MEETING, MOD_CONTROL | MOD_ALT, b'M' as u32);
        let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(host_hwnd, TIMER_ONE_SEC, 1000, None);
    }

    let app = AppState {
        cfg_path,
        cfg_loc,
        cfg,
        sim,
        renderer,
        overlays,
        taskbars,
        uia_gaps,
        panel,
        bubble,
        tray,
        cpu: CpuMonitor::new(),
        upd_state: Arc::new(Mutex::new(UpdateState::Idle)),
        system_dark: system_prefers_dark(),
        fps_frames: 0,
        fps_last: Instant::now(),
        measured_fps: 60,
        last_frame: Instant::now(),
        fullscreen_busy: is_fullscreen_or_busy(),
        sec_ticks: 0,
        overlay_dirty: true,
        panel_closed_at: Instant::now() - Duration::from_secs(10),
        hover_suppress_until: Instant::now() - Duration::from_secs(10),
        house_hover_timer: 0.0,
        panel_leave_timer: 0.0,
        cursor_pt: windows::Win32::Foundation::POINT::default(),
        relaunch_exe: None,
        house_drag_down: false,
        house_drag_moved: false,
        house_drag_start_x: 0.0,
        house_drag_offset_x: 0.0,
        quit: false,
        last_date: (y, mo, d),
    };
    APP.with(|cell| {
        *cell.borrow_mut() = Some(app);
        // Render Frame 1 immediately so cats + house + snow + ground show up on launch.
        if let Some(a) = cell.borrow_mut().as_mut() {
            let dark = a.is_dark();
            let accent = a.accent();
            let (season, holiday) = resolve_season_mode(&a.cfg.season_mode, a.last_date.0, a.last_date.1, a.last_date.2);
            for ov in &a.overlays {
                ov.render(&a.renderer, &a.sim, a.cfg.cat_count, a.cfg.season_fx, season, holiday, dark, false, accent, a.cfg.house_x, false);
                ov.ensure_topmost();
            }
            a.overlay_dirty = false;
        }
    });

    let frame_timer = unsafe {
        CreateWaitableTimerExW(
            None,
            PCWSTR::null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        )
        .ok()
    };

    let mut msg = MSG::default();
    loop {
        unsafe {
            let mut processed = 0u32;
            while processed < 64 && PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
                processed += 1;
            }
            let mut pt = windows::Win32::Foundation::POINT::default();
            if GetCursorPos(&mut pt).is_ok() {
                APP.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut() {
                        if let Some(app) = b.as_mut() {
                            app.cursor_pt = pt;
                            if let Some(ov) = app.overlays.first() {
                                let lx = (pt.x - ov.x) as f32 / ov.scale;
                                let ly = (pt.y - ov.y) as f32 / ov.scale;
                                app.sim.mouse_in = ly >= 0.0 && ly <= sim::CANVAS_H && lx >= 0.0 && lx <= (ov.width_px as f32 / ov.scale);
                                app.sim.mouse_x = lx;
                                app.sim.mouse_y = ly;
                            }
                        }
                    }
                });
            }
        }

        let (should_quit, rem_wait) = APP.with(|cell| {
            let Ok(mut b) = cell.try_borrow_mut() else { return (false, Duration::from_millis(8)) };
            let Some(app) = b.as_mut() else { return (true, Duration::from_millis(8)) };
            if app.quit {
                return (true, Duration::from_millis(0));
            }
            app.step_and_render();
            let interval = app.frame_interval();
            let elapsed = app.last_frame.elapsed();
            let rem = interval.saturating_sub(elapsed).clamp(Duration::from_millis(1), Duration::from_millis(50));
            (false, rem)
        });
        if should_quit {
            break;
        }
        let rem_ms = rem_wait.as_millis().clamp(1, 50) as u32;
        if let Some(timer) = frame_timer {
            unsafe {
                let due_100ns = (-(rem_wait.as_nanos() as i64 / 100)).min(-10_000);
                let _ = SetWaitableTimer(timer, &due_100ns, 0, None, None, false);
                let _ = MsgWaitForMultipleObjects(Some(&[timer]), false, rem_ms + 2, QS_ALLINPUT);
            }
        } else {
            unsafe {
                let _ = MsgWaitForMultipleObjects(None, false, rem_ms, QS_ALLINPUT);
            }
        }
    }

    unsafe {
        if let Some(timer) = frame_timer {
            let _ = CloseHandle(timer);
        }
        let _ = UnregisterHotKey(host_hwnd, HOTKEY_MEETING);
    }
    let relaunch_exe = APP.with(|cell| {
        let exe = cell.borrow().as_ref().and_then(|a| a.relaunch_exe.clone());
        *cell.borrow_mut() = None;
        exe
    });
    unsafe {
        let _ = ReleaseMutex(mutex_handle);
        let _ = CloseHandle(mutex_handle);
        CoUninitialize();
    }
    if let Some(exe) = relaunch_exe {
        let _ = updater::spawn_detached(&exe);
    }
}
