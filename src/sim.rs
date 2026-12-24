use crate::config::{AppConfig, MouseMode, ReminderItem, RepeatMode, bond_level, ALL_DAYS};
use crate::seasons::{holiday_meta, resolve_season_mode, Holiday, Season, ToyKind};
use crate::styles::STYLES;

pub const MAX_JUMP_Y: f32 = 12.0;
pub const CANVAS_H: f32 = 76.0;
pub const FOOT_Y: f32 = 74.0;
pub const GAP_MIN_W: f32 = 56.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gap {
    pub x1: f32,
    pub x2: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatMood {
    Walk,
    Run,
    Sit,
    Happy,
    Sleep,
    Greet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GreetAction {
    None,
    Hi,
    HighFive,
    Nuzzle,
    Tag,
    Nap,
}

#[derive(Debug, Clone)]
pub struct CatState {
    pub idx: usize,
    pub style_idx: usize,
    pub pal_idx: usize,
    pub charm: u8,
    pub x: f32,
    pub vx: f32,
    pub dir: f32,
    pub mood: CatMood,
    pub mood_timer: f32,
    pub t: f32,
    pub active_gap_idx: usize,
    pub target_gap_idx: usize,
    pub crossing: bool,
    pub cross_target_x: f32,
    pub cross_cooldown: f32,
    pub greet_timer: f32,
    pub greet_cooldown: f32,
    pub greet_action: GreetAction,
    pub tag_timer: f32,
    pub tag_dir: f32,
    pub chasing_toy: bool,
    pub toy_ignore_timer: f32,
    pub opacity: f32,
    pub is_jumping: bool,
    pub jump_t: f32,
    pub jump_dur: f32,
    pub jump_peak: f32,
    pub jump_y: f32,
}

impl CatState {
    pub fn new(idx: usize, style_idx: usize, pal_idx: usize, start_x: f32) -> Self {
        Self {
            idx,
            style_idx,
            pal_idx,
            charm: 0,
            x: start_x,
            vx: 0.0,
            dir: if idx.is_multiple_of(2) { 1.0 } else { -1.0 },
            mood: CatMood::Walk,
            mood_timer: 2.0 + (idx as f32) * 0.6,
            t: (idx as f32) * 1.3,
            active_gap_idx: 0,
            target_gap_idx: 0,
            crossing: false,
            cross_target_x: 0.0,
            cross_cooldown: 0.0,
            greet_timer: 0.0,
            greet_cooldown: 0.0,
            greet_action: GreetAction::None,
            tag_timer: 0.0,
            tag_dir: 1.0,
            chasing_toy: false,
            toy_ignore_timer: 0.0,
            opacity: 1.0,
            is_jumping: false,
            jump_t: 0.0,
            jump_dur: 0.42,
            jump_peak: 10.0,
            jump_y: 0.0,
        }
    }

    pub fn trigger_jump(&mut self, peak: f32) -> bool {
        if self.is_jumping {
            return false;
        }
        self.is_jumping = true;
        self.jump_t = 0.0;
        self.jump_peak = peak.min(MAX_JUMP_Y);
        true
    }
}

#[derive(Debug, Clone)]
pub struct Toy {
    pub kind: ToyKind,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub life: f32,
    pub eating: f32,
    pub gap_idx: usize,
    pub bat_cooldown: f32,
    pub rot: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticleKind {
    Heart,
    Spark,
}

#[derive(Debug, Clone)]
pub struct Particle {
    pub kind: ParticleKind,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub life: f32,
    pub color: u32,
}

#[derive(Debug, Clone)]
pub struct Popup {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub color: u32,
    pub life: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherKind {
    Snow,
    Petal,
    Heart,
    Leaf,
    Mote,
}

#[derive(Debug, Clone)]
pub struct WeatherParticle {
    pub kind: WeatherKind,
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub vx: f32,
    pub vy: f32,
    pub rot: f32,
    pub vrot: f32,
    pub drift: f32,
    pub alpha: f32,
    pub color: u32,
}

#[derive(Debug, Clone)]
pub struct ActiveReminder {
    pub cat_idx: usize,
    pub title: String,
    pub msg: String,
    pub rep: String,
    pub raw_text: String,
}

#[derive(Debug, Clone)]
pub struct AmbientQuote {
    pub cat_idx: usize,
    pub text: String,
    pub ttl: f32,
}

const AMBIENT_QUOTES: &[&str] = &[
    "Uống một ngụm nước cho tỉnh táo nhé~",
    "Thẳng lưng lên nào, đừng gù vai nha!",
    "Nhìn xa 20 giây cho đỡ mỏi mắt đi bạn!",
    "Xoay cổ nhẹ một vòng cho thư giãn nào.",
    "Thả lỏng vai xuống một chút nha~",
    "Hít sâu... rồi thở ra thật chậm nào.",
    "Đứng dậy vươn vai 30 giây cho khỏe!",
    "Nhớ chớp mắt đều kẻo khô mắt nhé!",
    "Làm từng bước nhỏ rồi cũng tới đích.",
    "Hôm nay bạn đã cố gắng rất tốt rồi!",
    "Chậm một chút nhưng chắc chắn nhé~",
    "Mọi việc lớn đều bắt đầu từ bước đầu tiên.",
    "Nghỉ ngơi đúng lúc cũng là tiến bước.",
    "Tập trung 1 việc tại 1 thời điểm thôi nào!",
    "Bình tĩnh nhé, mọi chuyện đều có cách giải quyết.",
    "Đừng quên mỉm cười một cái nha!",
    "Nhớ bấm Ctrl+S lưu việc đang làm nhé!",
    "Dọn bớt tab trình duyệt cho đỡ rối nào~",
    "Kiểm tra lại lịch hẹn hôm nay chưa bạn?",
    "Gần xong rồi, cố thêm chút nữa thôi!",
    "Uống nước + vươn vai = hồi 100% năng lượng!",
    "Mèo đang cổ vũ bạn từ thanh taskbar đây~",
    "Ngủ đủ giấc thì ngày mai mới thật khỏe nhé!",
    "Tắt bớt thông báo phiền để làm việc sâu nha.",
];

#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9e37_79b9_7f4a_7c15 } else { seed })
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u64 << 24) as f32)
    }
}

pub fn fmt_sec(s: u32) -> String {
    format!("{:02}:{:02}", s / 60, s % 60)
}

pub fn fmt_hms(s: u32) -> String {
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sc = s % 60;
    format!("{h:02}:{m:02}:{sc:02}")
}

pub fn add_minutes_hhmm(hhmm: &str, add: u32) -> String {
    let mut parts = hhmm.split(':');
    let h: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let m: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let total = (h * 60 + m + add) % 1440;
    format!("{:02}:{:02}", total / 60, total % 60)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PomoPhase {
    Work,
    Break,
    LongBreak,
}

impl PomoPhase {
    pub fn label(self) -> &'static str {
        match self {
            PomoPhase::Work => "Tập trung",
            PomoPhase::Break => "Nghỉ ngắn",
            PomoPhase::LongBreak => "Nghỉ dài",
        }
    }

    pub fn seconds(self, cfg: &AppConfig) -> u32 {
        60 * match self {
            PomoPhase::Work => cfg.pomo_work as u32,
            PomoPhase::Break => cfg.pomo_break as u32,
            PomoPhase::LongBreak => cfg.pomo_break as u32 * 3,
        }
    }
}

pub const POMO_ROUNDS: u32 = 4;
const MAX_QUEUED: usize = 20;
/// Reminders missed for longer than this (e.g. laptop closed overnight) are not replayed.
const CATCH_UP_MIN: i64 = 12 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TickResult {
    /// Something new became visible, so play the alert sound.
    pub alert: bool,
    /// Config changed and must be saved.
    pub changed: bool,
}

/// Days since 1970-01-01 (Howard Hinnant's civil calendar algorithm).
fn day_number(y: i32, mo: u32, d: u32) -> i64 {
    let y = if mo <= 2 { y - 1 } else { y } as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((mo as i64 + 9) % 12) + 2) / 5 + d as i64 - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// 0 = Monday.
fn weekday(day: i64) -> u32 {
    (day + 3).rem_euclid(7) as u32
}

fn minute_of_day(hhmm: &str) -> Option<i64> {
    let (h, m) = hhmm.split_once(':')?;
    Some(h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?)
}

pub struct Simulation {
    pub cats: [CatState; 3],
    pub gaps: Vec<Gap>,
    pub toy: Option<Toy>,
    pub particles: Vec<Particle>,
    pub popups: Vec<Popup>,
    pub weather: Vec<WeatherParticle>,
    pub spread_init: bool,
    pub total_pets: u32,
    pub cpu_high: bool,
    pub night: bool,
    pub meeting_mode: bool,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub mouse_in: bool,
    pub cd_running: bool,
    pub cd_sec: u32,
    pub eye_running: bool,
    pub eye_sec: u32,
    pub active_reminder: Option<ActiveReminder>,
    pub queued: std::collections::VecDeque<ActiveReminder>,
    last_minute: Option<i64>,
    pub pomo_phase: PomoPhase,
    pub pomo_running: bool,
    pub pomo_sec: u32,
    pub pomo_done: u32,
    pub bond_gain: [u32; 3],
    pub ambient_quote: Option<AmbientQuote>,
    pub quote_cooldown: f32,
    pub time_sec: f32,
    pub rng: Rng,
}

impl Simulation {
    pub fn new(cfg: &AppConfig, seed: u64) -> Self {
        let cd_sec = (cfg.countdown_hours as u32) * 3600 + (cfg.countdown_mins as u32) * 60;
        Self {
            cats: [
                CatState::new(0, cfg.cats[0].style_idx, cfg.cats[0].pal_idx, 220.0),
                CatState::new(1, cfg.cats[1].style_idx, cfg.cats[1].pal_idx, 300.0),
                CatState::new(2, cfg.cats[2].style_idx, cfg.cats[2].pal_idx, 760.0),
            ],
            gaps: vec![Gap { x1: 120.0, x2: 500.0 }],
            toy: None,
            particles: Vec::new(),
            popups: Vec::new(),
            weather: Vec::new(),
            spread_init: false,
            total_pets: 0,
            cpu_high: false,
            night: false,
            meeting_mode: false,
            mouse_x: -999.0,
            mouse_y: -999.0,
            mouse_in: false,
            cd_running: false,
            cd_sec: cd_sec.max(60),
            eye_running: false,
            eye_sec: 20 * 60,
            active_reminder: None,
            queued: Default::default(),
            last_minute: None,
            pomo_phase: PomoPhase::Work,
            pomo_running: false,
            pomo_sec: PomoPhase::Work.seconds(cfg),
            pomo_done: 0,
            bond_gain: [0; 3],
            ambient_quote: None,
            quote_cooldown: 38.0,
            time_sec: 0.0,
            rng: Rng::new(seed),
        }
    }

    pub fn sync_cats_from_config(&mut self, cfg: &AppConfig) {
        for i in 0..3 {
            self.cats[i].style_idx = cfg.cats[i].style_idx % STYLES.len();
            self.cats[i].charm = cfg.cats[i].charm;
            self.cats[i].pal_idx = cfg.cats[i].pal_idx % STYLES[self.cats[i].style_idx].pals.len();
        }
    }

    pub fn set_gaps(&mut self, new_gaps: Vec<Gap>) {
        if new_gaps.is_empty() {
            return;
        }
        self.gaps = new_gaps;
        if !self.spread_init && self.gaps.len() >= 2 {
            self.spread_init = true;
            let right_idx = self.gaps.len() - 1;
            let g = self.gaps[right_idx];
            self.cats[2].active_gap_idx = right_idx;
            self.cats[2].target_gap_idx = right_idx;
            self.cats[2].x = (g.x1 + g.x2) * 0.5;
        }
        for c in &mut self.cats {
            c.active_gap_idx = c.active_gap_idx.min(self.gaps.len() - 1);
            c.target_gap_idx = c.target_gap_idx.min(self.gaps.len() - 1);
            if !c.crossing {
                let g = self.gaps[c.active_gap_idx];
                let min_x = g.x1 + 24.0;
                let max_x = g.x2 - 24.0;
                c.x = if min_x >= max_x {
                    (g.x1 + g.x2) * 0.5
                } else {
                    c.x.clamp(min_x, max_x)
                };
            }
        }
    }

    pub fn find_gap_index(&self, x: f32) -> Option<usize> {
        self.gaps
            .iter()
            .position(|g| x >= g.x1 + 12.0 && x <= g.x2 - 12.0)
    }

    pub fn is_inside_gap(&self, x: f32) -> bool {
        self.find_gap_index(x).is_some()
    }

    pub fn default_house_x(&self, logical_w: f32) -> f32 {
        let max_x = (logical_w - 24.0).max(24.0);
        if self.gaps.len() >= 2 {
            let g = self.gaps[0];
            (g.x2 - 20.0).max(g.x1 + 20.0).clamp(24.0, max_x)
        } else if let Some(g) = self.gaps.first() {
            (g.x1 + 24.0).min((g.x2 - 20.0).max(g.x1 + 20.0)).clamp(24.0, max_x)
        } else {
            (logical_w * 0.5 - 200.0).clamp(24.0, max_x)
        }
    }

    pub fn house_x(&self, logical_w: f32, custom_x: Option<f32>) -> f32 {
        let max_x = (logical_w - 24.0).max(24.0);
        custom_x.unwrap_or_else(|| self.default_house_x(logical_w)).clamp(24.0, max_x)
    }

    pub fn is_house_hit(&self, logical_w: f32, custom_x: Option<f32>, lx: f32, ly: f32) -> bool {
        (lx - self.house_x(logical_w, custom_x)).abs() <= 19.0 && (FOOT_Y - 30.0..=CANVAS_H).contains(&ly)
    }

    pub fn nearest_gap_index(&self, x: f32) -> usize {
        self.gaps
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let da = ((a.x1 + a.x2) * 0.5 - x).abs();
                let db = ((b.x1 + b.x2) * 0.5 - x).abs();
                da.total_cmp(&db)
            })
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn pick_cross_target(dest: Gap, enter_from_left: bool) -> f32 {
        let safe_min = dest.x1 + 24.0;
        let safe_max = dest.x2 - 24.0;
        if safe_min >= safe_max || (dest.x2 - dest.x1) < 100.0 {
            return (dest.x1 + dest.x2) * 0.5;
        }
        let target = if enter_from_left {
            dest.x1 + 48.0
        } else {
            dest.x2 - 48.0
        };
        target.clamp(safe_min, safe_max)
    }

    pub fn start_crossing(&mut self, cat_idx: usize, dest_idx: usize) {
        let Some(&dest) = self.gaps.get(dest_idx) else {
            return;
        };
        let c = &mut self.cats[cat_idx];
        c.target_gap_idx = dest_idx;
        c.cross_target_x = Self::pick_cross_target(dest, dest_idx > c.active_gap_idx);
        c.dir = if c.cross_target_x >= c.x { 1.0 } else { -1.0 };
        c.crossing = true;
        c.mood = CatMood::Run;
    }

    pub fn emit_burst(&mut self, x: f32, y: f32, kind: ParticleKind, count: usize, color: u32) {
        for _ in 0..count {
            let rx = (self.rng.next_f32() - 0.5) * 16.0;
            let vx = (self.rng.next_f32() - 0.5) * 44.0;
            let vy = -(16.0 + self.rng.next_f32() * 22.0);
            self.particles.push(Particle {
                kind,
                x: x + rx,
                y,
                vx,
                vy,
                life: 1.0,
                color: if kind == ParticleKind::Heart {
                    0xef4444
                } else {
                    color
                },
            });
        }
    }

    pub fn add_popup(&mut self, x: f32, y: f32, text: impl Into<String>, color: u32) {
        self.popups.push(Popup {
            x,
            y: y.max(16.0),
            text: text.into(),
            color,
            life: 1.0,
        });
    }

    pub fn drop_toy(&mut self, kind: ToyKind, at_x: Option<f32>, accent: u32) {
        if self.meeting_mode {
            self.meeting_mode = false;
        }
        let gap_idx = at_x
            .and_then(|x| self.find_gap_index(x))
            .unwrap_or_else(|| (self.rng.next_f32() * self.gaps.len() as f32) as usize % self.gaps.len());
        let g = self.gaps[gap_idx];
        let safe_min = g.x1 + 26.0;
        let safe_max = g.x2 - 26.0;
        let x = match at_x {
            Some(ax) if self.is_inside_gap(ax) => ax,
            _ if safe_min >= safe_max => (g.x1 + g.x2) * 0.5,
            _ => safe_min + self.rng.next_f32() * (safe_max - safe_min),
        };
        let vx = if kind == ToyKind::Yarn {
            if self.rng.next_f32() < 0.5 { 58.0 } else { -58.0 }
        } else {
            0.0
        };
        self.toy = Some(Toy {
            kind,
            x,
            y: 26.0,
            vx,
            vy: 0.0,
            life: if kind == ToyKind::Yarn { 11.0 } else { 12.0 },
            eating: 0.0,
            gap_idx,
            bat_cooldown: 0.0,
            rot: 0.0,
        });
        for c in &mut self.cats {
            c.toy_ignore_timer = 0.0;
            c.chasing_toy = false;
        }
        let (lbl, col) = match kind {
            ToyKind::Fish => ("Cá!", accent),
            ToyKind::Yarn => ("Len!", 0xf43f5e),
            ToyKind::Gift => ("Quà!", 0xef4444),
            ToyKind::Lixi => ("Lì xì!", 0xdc2626),
            ToyKind::Candy => ("Kẹo ♥", 0xec4899),
            ToyKind::Mooncake => ("Bánh!", 0xd97706),
            ToyKind::Pumpkin => ("Bí ngô!", 0xf97316),
            ToyKind::Firework => ("Pháo!", 0xeab308),
        };
        self.add_popup(x, 30.0, lbl, col);
    }

    pub fn pet_cat_at(&mut self, x: f32, count: usize, accent: u32) -> bool {
        let count = count.clamp(1, 3);
        let mut hit = None;
        for i in 0..count {
            if !self.cats[i].crossing && (x - self.cats[i].x).abs() <= 28.0 {
                hit = Some(i);
                break;
            }
        }
        if let Some(i) = hit {
            self.total_pets += 1;
            self.cats[i].mood = CatMood::Happy;
            self.cats[i].mood_timer = 1.4;
            let did_jump = self.cats[i].trigger_jump(10.0);
            let cx = self.cats[i].x;
            let word = STYLES[self.cats[i].style_idx].word;
            self.emit_burst(cx, FOOT_Y - 24.0, ParticleKind::Heart, if did_jump { 3 } else { 1 }, accent);
            if did_jump {
                self.bond_gain[i] += 1;
                self.add_popup(cx, FOOT_Y - 36.0, word, accent);
            }
            return true;
        }
        false
    }

    pub fn is_focusing(&self) -> bool {
        self.pomo_running && self.pomo_phase == PomoPhase::Work
    }

    /// Shows the reminder now, or queues it behind the current one / until meeting mode ends.
    pub fn trigger_reminder(&mut self, title: impl Into<String>, msg: impl Into<String>, rep: impl Into<String>, cat_count: usize, accent: u32) {
        let msg = msg.into();
        let rem = ActiveReminder { cat_idx: 0, title: title.into(), raw_text: msg.clone(), msg, rep: rep.into() };
        if self.queued.len() < MAX_QUEUED {
            self.queued.push_back(rem);
        }
        self.show_next_reminder(cat_count, accent);
    }

    /// Returns true when a queued reminder became visible.
    pub fn show_next_reminder(&mut self, cat_count: usize, accent: u32) -> bool {
        if self.meeting_mode || self.active_reminder.is_some() {
            return false;
        }
        let Some(mut rem) = self.queued.pop_front() else { return false };
        let count = cat_count.clamp(1, 3);
        let chosen = (self.rng.next_f32() * count as f32) as usize % count;
        rem.cat_idx = chosen;
        self.ambient_quote = None;
        self.active_reminder = Some(rem);
        if !self.is_inside_gap(self.cats[chosen].x) {
            let ni = self.nearest_gap_index(self.cats[chosen].x);
            self.start_crossing(chosen, ni);
        }
        self.cats[chosen].trigger_jump(9.0);
        let cx = self.cats[chosen].x;
        self.emit_burst(cx, FOOT_Y - 22.0, ParticleKind::Spark, 6, accent);
        true
    }

    pub fn dismiss_reminder(&mut self, cat_count: usize, accent: u32) {
        self.active_reminder = None;
        self.show_next_reminder(cat_count, accent);
    }

    /// Entering a meeting puts the visible reminder back in the queue instead of losing it.
    pub fn set_meeting(&mut self, on: bool, cat_count: usize, accent: u32) -> bool {
        self.meeting_mode = on;
        if on {
            if let Some(rem) = self.active_reminder.take() {
                self.queued.push_front(rem);
            }
            return false;
        }
        self.show_next_reminder(cat_count, accent)
    }

    pub fn snooze_active_reminder(&mut self, cfg: &mut AppConfig, now_hhmm: &str, accent: u32) {
        if let Some(rem) = self.active_reminder.take() {
            let id = cfg.next_rem_id;
            cfg.next_rem_id += 1;
            cfg.reminders.push(ReminderItem {
                id,
                time: add_minutes_hhmm(now_hhmm, 5),
                text: rem.raw_text,
                repeat: RepeatMode::Once,
                on: true,
                fired_key: String::new(),
                days: ALL_DAYS,
                snoozed: true,
            });
            cfg.reminders.sort_by(|a, b| a.time.cmp(&b.time));
            let cx = self.cats[rem.cat_idx.min(2)].x;
            self.add_popup(cx, 34.0, "+5 phút", accent);
            self.show_next_reminder(cfg.cat_count, accent);
        }
    }

    pub fn reset_pomodoro(&mut self, cfg: &AppConfig) {
        self.pomo_running = false;
        self.pomo_phase = PomoPhase::Work;
        self.pomo_done = 0;
        self.pomo_sec = PomoPhase::Work.seconds(cfg);
    }

    pub fn next_pomodoro_phase(&mut self, cfg: &AppConfig) {
        self.pomo_phase = if self.pomo_phase == PomoPhase::Work {
            self.pomo_done += 1;
            if self.pomo_done.is_multiple_of(POMO_ROUNDS) { PomoPhase::LongBreak } else { PomoPhase::Break }
        } else {
            PomoPhase::Work
        };
        self.pomo_sec = self.pomo_phase.seconds(cfg);
        for c in &mut self.cats {
            c.mood = CatMood::Walk;
            c.mood_timer = 2.0;
        }
    }

    #[cfg(test)]
    pub fn tick_one_second(&mut self, cfg: &mut AppConfig, y: i32, mo: u32, d: u32, h: u32, mi: u32, accent: u32) -> bool {
        self.tick(cfg, (y, mo, d, h, mi), 1, accent).alert
    }

    /// Advances reminders and timers. `elapsed` is real time in seconds, so late or
    /// skipped window timers (and sleep) cannot make the clocks drift.
    pub fn tick(&mut self, cfg: &mut AppConfig, now: (i32, u32, u32, u32, u32), elapsed: u32, accent: u32) -> TickResult {
        let mut out = TickResult::default();
        let had_active = self.active_reminder.is_some();
        let (y, mo, d, h, mi) = now;
        let now_min = day_number(y, mo, d) * 1440 + (h * 60 + mi) as i64;
        // Normally this range is a single minute; after sleep it covers everything we slept through.
        let from = match self.last_minute {
            Some(last) if last <= now_min && now_min - last <= CATCH_UP_MIN => last,
            Some(last) if last < now_min => now_min - CATCH_UP_MIN,
            _ => now_min,
        };
        self.last_minute = Some(now_min);

        let mut due: Vec<(i64, String, String, String)> = Vec::new();
        for r in cfg.reminders.iter_mut().filter(|r| r.on) {
            let Some(m) = minute_of_day(&r.time) else { continue };
            let hit = (from.div_euclid(1440)..=now_min.div_euclid(1440)).rev().find_map(|day| {
                let at = day * 1440 + m;
                let day_ok = r.repeat == RepeatMode::Once || r.days & (1 << weekday(day)) != 0;
                (day_ok && at >= from && at <= now_min).then_some(at)
            });
            let Some(at) = hit else { continue };
            let key = at.to_string();
            if r.fired_key == key {
                continue;
            }
            r.fired_key = key;
            if r.repeat == RepeatMode::Once {
                r.on = false;
            }
            let kind = if now_min - at >= 2 { "Nhắc lỡ" } else { "Nhắc việc" };
            due.push((at, format!("{kind} · {}", r.time), r.text.clone(), r.repeat_label()));
        }
        if !due.is_empty() {
            out.changed = true;
            cfg.reminders.retain(|r| r.on || !r.snoozed);
            due.sort_by_key(|x| x.0);
            for (_, title, text, rep) in due {
                self.trigger_reminder(title, text, rep, cfg.cat_count, accent);
            }
        }

        if self.cd_running {
            self.cd_sec = self.cd_sec.saturating_sub(elapsed);
            if self.cd_sec == 0 {
                self.cd_running = false;
                let total = ((cfg.countdown_hours as u32) * 3600 + (cfg.countdown_mins as u32) * 60).max(60);
                self.cd_sec = total;
                self.trigger_reminder("Hết giờ đếm ngược", format!("Đã hết {}! Nghỉ tay một chút nhé.", fmt_hms(total)), "Đếm ngược", cfg.cat_count, accent);
            }
        }
        if self.eye_running {
            self.eye_sec = self.eye_sec.saturating_sub(elapsed);
            if self.eye_sec == 0 {
                self.eye_sec = 20 * 60;
                self.trigger_reminder("Nghỉ mắt 20-20-20", "Hãy nhìn xa khoảng 6m trong 20 giây để dịu mắt nhé!", "20 phút", cfg.cat_count, accent);
            }
        }
        if self.pomo_running {
            self.pomo_sec = self.pomo_sec.saturating_sub(elapsed);
            if self.pomo_sec == 0 {
                self.next_pomodoro_phase(cfg);
                let mins = self.pomo_phase.seconds(cfg) / 60;
                let msg = match self.pomo_phase {
                    PomoPhase::Work => format!("Vào việc nào, {mins} phút tập trung. Mèo ngủ đây~"),
                    _ => format!("Xong một phiên! Nghỉ {mins} phút, chơi với mèo nhé."),
                };
                self.trigger_reminder(self.pomo_phase.label(), msg, "Pomodoro", cfg.cat_count, accent);
            }
        }
        let mut levelled = None;
        for (i, (cat, gain)) in cfg.cats.iter_mut().zip(self.bond_gain.iter_mut()).enumerate() {
            if *gain > 0 {
                let before = bond_level(cat.bond);
                cat.bond = cat.bond.saturating_add(std::mem::take(gain));
                out.changed = true;
                if bond_level(cat.bond) > before {
                    levelled = Some(i);
                }
            }
        }
        if let Some(i) = levelled {
            let x = self.cats[i].x;
            self.add_popup(x, 20.0, "Thân hơn rồi!", accent);
        }
        out.alert = !had_active && self.active_reminder.is_some();
        out
    }

    fn turn_away_losers(&mut self, count: usize, winner_idx: usize, ref_x: f32, ignore_sec: f32) {
        let mut to_pop = Vec::new();
        for i in 0..count {
            let o = &mut self.cats[i];
            if o.idx == winner_idx || !o.chasing_toy {
                continue;
            }
            o.chasing_toy = false;
            o.toy_ignore_timer = ignore_sec;
            let away_dir = if o.x < ref_x { -1.0 } else { 1.0 };
            o.dir = away_dir;
            o.vx = away_dir * 48.0;
            o.mood = CatMood::Walk;
            o.mood_timer = 2.2;
            let ox = o.x;
            if o.crossing {
                if let Some(gi) = self.gaps.iter().position(|g| ox >= g.x1 + 12.0 && ox <= g.x2 - 12.0) {
                    o.crossing = false;
                    o.active_gap_idx = gi;
                }
            }
            to_pop.push(ox);
        }
        for ox in to_pop {
            self.add_popup(ox, FOOT_Y - 34.0, "hụt~", 0x64748b);
        }
    }

    pub fn step_toy(&mut self, dt: f32, accent: u32) {
        let Some(mut t) = self.toy.take() else {
            return;
        };
        t.life -= dt;
        if t.bat_cooldown > 0.0 {
            t.bat_cooldown = (t.bat_cooldown - dt).max(0.0);
        }
        if t.y < FOOT_Y - 6.0 {
            t.vy += 320.0 * dt;
            t.y += t.vy * dt;
            if t.y >= FOOT_Y - 6.0 {
                t.y = FOOT_Y - 6.0;
                t.vy = if t.kind == ToyKind::Yarn { -t.vy * 0.35 } else { 0.0 };
            }
        }
        let mut spark_at = None;
        if t.kind == ToyKind::Yarn {
            t.gap_idx = t.gap_idx.min(self.gaps.len() - 1);
            let tg = self.gaps[t.gap_idx];
            let left_wall = tg.x1 + 8.0;
            let right_wall = tg.x2 - 8.0;
            t.x += t.vx * dt;
            t.vx *= 0.84f32.powf(dt);
            t.rot += (t.vx / 6.2) * dt;
            if t.x <= left_wall && t.vx < 0.0 {
                t.x = left_wall;
                t.vx = (t.vx.abs() * 0.92).max(64.0);
                t.vy = -48.0;
                t.bat_cooldown = t.bat_cooldown.max(0.22);
                spark_at = Some((left_wall + 2.0, t.y));
            } else if t.x >= right_wall && t.vx > 0.0 {
                t.x = right_wall;
                t.vx = -(t.vx.abs() * 0.92).max(64.0);
                t.vy = -48.0;
                t.bat_cooldown = t.bat_cooldown.max(0.22);
                spark_at = Some((right_wall - 2.0, t.y));
            }
        }
        if let Some((sx, sy)) = spark_at {
            self.emit_burst(sx, sy, ParticleKind::Spark, 2, accent);
        }
        if t.life > 0.0 {
            self.toy = Some(t);
        }
    }

    pub fn step_weather(&mut self, w: f32, dt: f32, season: Season, holiday: Option<Holiday>, cfg: &AppConfig) {
        if !cfg.season_fx {
            self.weather.clear();
            return;
        }
        if cfg.is_static {
            return;
        }
        let target_n = if cfg.eco_30fps {
            10
        } else if season == Season::Summer {
            14
        } else {
            22
        };
        if self.weather.len() > target_n {
            self.weather.truncate(target_n);
        }
        while self.weather.len() < target_n {
            let p = self.spawn_weather_particle(w, season, holiday, true);
            self.weather.push(p);
        }
        let tb_top = 28.0f32;
        for i in 0..self.weather.len() {
            let p = &mut self.weather[i];
            p.drift += dt * 2.1;
            match p.kind {
                WeatherKind::Snow => {
                    p.x += p.drift.sin() * 9.0 * dt;
                    p.y += p.vy * dt;
                }
                WeatherKind::Petal | WeatherKind::Leaf | WeatherKind::Heart => {
                    p.x += (p.vx + p.drift.sin() * 10.0) * dt;
                    p.y += p.vy * dt;
                    p.rot += p.vrot * dt;
                }
                WeatherKind::Mote => {
                    p.x += (p.vx + p.drift.sin() * 4.0) * dt;
                    p.y += p.vy * dt;
                    if p.y < tb_top + 2.0 {
                        self.weather[i] = self.spawn_weather_particle(w, season, holiday, false);
                        continue;
                    }
                }
            }
            if p.y > CANVAS_H - 2.0 || p.x > w + 10.0 || p.x < -10.0 {
                self.weather[i] = self.spawn_weather_particle(w, season, holiday, false);
            }
        }
    }

    fn spawn_weather_particle(&mut self, w: f32, season: Season, holiday: Option<Holiday>, random_y: bool) -> WeatherParticle {
        let y0 = if random_y { 28.0 + self.rng.next_f32() * 44.0 } else { 26.0 };
        match season {
            Season::Winter => WeatherParticle {
                kind: WeatherKind::Snow,
                x: self.rng.next_f32() * w,
                y: y0,
                r: 1.0 + self.rng.next_f32() * 1.6,
                vx: 0.0,
                vy: 12.0 + self.rng.next_f32() * 16.0,
                rot: 0.0,
                vrot: 0.0,
                drift: self.rng.next_f32() * std::f32::consts::TAU,
                alpha: 0.55 + self.rng.next_f32() * 0.4,
                color: 0xffffff,
            },
            Season::Spring => {
                let cols: &[u32] = match holiday {
                    Some(Holiday::Tet) => &[0xfacc15, 0xfb7185, 0xfde047],
                    Some(Holiday::Valentine) => &[0xf472b6, 0xfb7185, 0xfda4af],
                    _ => &[0xfbcfe8, 0xf9a8d4, 0xfde68a],
                };
                let kind = if holiday == Some(Holiday::Valentine) && self.rng.next_f32() < 0.45 {
                    WeatherKind::Heart
                } else {
                    WeatherKind::Petal
                };
                WeatherParticle {
                    kind,
                    x: self.rng.next_f32() * w,
                    y: y0,
                    r: 1.8 + self.rng.next_f32() * 1.6,
                    vx: 10.0 + self.rng.next_f32() * 12.0,
                    vy: 9.0 + self.rng.next_f32() * 10.0,
                    rot: self.rng.next_f32() * std::f32::consts::TAU,
                    vrot: (self.rng.next_f32() - 0.5) * 3.0,
                    drift: self.rng.next_f32() * std::f32::consts::TAU,
                    alpha: 0.65 + self.rng.next_f32() * 0.3,
                    color: cols[(self.rng.next_f32() * cols.len() as f32) as usize % cols.len()],
                }
            }
            Season::Autumn => {
                let cols = [0xf59e0b, 0xea580c, 0xdc2626, 0xeab308];
                WeatherParticle {
                    kind: WeatherKind::Leaf,
                    x: self.rng.next_f32() * w,
                    y: y0,
                    r: 2.2 + self.rng.next_f32() * 1.5,
                    vx: 8.0 + self.rng.next_f32() * 14.0,
                    vy: 10.0 + self.rng.next_f32() * 12.0,
                    rot: self.rng.next_f32() * std::f32::consts::TAU,
                    vrot: (self.rng.next_f32() - 0.5) * 3.5,
                    drift: self.rng.next_f32() * std::f32::consts::TAU,
                    alpha: 0.72 + self.rng.next_f32() * 0.25,
                    color: cols[(self.rng.next_f32() * cols.len() as f32) as usize % cols.len()],
                }
            }
            Season::Summer => WeatherParticle {
                kind: WeatherKind::Mote,
                x: self.rng.next_f32() * w,
                y: if random_y { 29.0 + self.rng.next_f32() * 44.0 } else { 32.0 + self.rng.next_f32() * 40.0 },
                r: 0.9 + self.rng.next_f32() * 1.4,
                vx: (self.rng.next_f32() - 0.5) * 9.0,
                vy: -(3.0 + self.rng.next_f32() * 6.0),
                rot: 0.0,
                vrot: 0.0,
                drift: self.rng.next_f32() * std::f32::consts::TAU,
                alpha: 0.25 + self.rng.next_f32() * 0.45,
                color: 0xfde68a,
            },
        }
    }

    pub fn update(&mut self, cfg: &AppConfig, w: f32, dt: f32, y: i32, mo: u32, d: u32, accent: u32) {
        if self.meeting_mode {
            return;
        }
        let dt = dt.clamp(0.001, 0.05);
        self.time_sec += dt;

        let (season, holiday) = resolve_season_mode(&cfg.season_mode, y, mo, d);
        self.step_weather(w, dt, season, holiday, cfg);
        self.step_toy(dt, accent);

        let count = cfg.cat_count.clamp(1, 3);
        let focusing = self.is_focusing();
        let mut losers_to_turn: Vec<(usize, f32, f32)> = Vec::new();
        let mut pending_bursts: Vec<(f32, f32, ParticleKind, usize, u32)> = Vec::new();
        let mut pending_popups: Vec<(f32, f32, String, u32)> = Vec::new();

        for i in 0..count {
            let toy_snapshot = self.toy.as_ref().map(|t| (t.kind, t.x, t.gap_idx, t.bat_cooldown));
            let t_gap = toy_snapshot.and_then(|(_, tx, _, _)| self.find_gap_index(tx));
            let m_gap = if self.mouse_in { self.find_gap_index(self.mouse_x) } else { None };
            let gaps_len = self.gaps.len();

            let mut need_cross_to: Option<usize> = None;
            let mut eaten = false;
            let mut yarn_bat: Option<(f32, f32)> = None;

            {
                let c = &mut self.cats[i];
                c.t += dt;
                if c.cross_cooldown > 0.0 { c.cross_cooldown = (c.cross_cooldown - dt).max(0.0); }
                if c.greet_cooldown > 0.0 { c.greet_cooldown = (c.greet_cooldown - dt).max(0.0); }
                if c.toy_ignore_timer > 0.0 { c.toy_ignore_timer = (c.toy_ignore_timer - dt).max(0.0); }
                if c.is_jumping {
                    c.jump_t += dt;
                    let u = c.jump_t / c.jump_dur;
                    if u >= 1.0 {
                        c.is_jumping = false;
                        c.jump_t = 0.0;
                        c.jump_y = 0.0;
                    } else {
                        c.jump_y = (std::f32::consts::PI * u).sin() * c.jump_peak;
                    }
                }

                let cur_gap = self.gaps[c.active_gap_idx];
                let min_x = cur_gap.x1 + 24.0;
                let max_x = cur_gap.x2 - 24.0;
                let was_crossing = c.crossing;
                let mut target_vx = 0.0f32;

                if c.greet_timer > 0.0 {
                    c.greet_timer -= dt;
                    c.mood = match c.greet_action {
                        GreetAction::Nap => CatMood::Sleep,
                        GreetAction::Nuzzle => CatMood::Happy,
                        _ => CatMood::Greet,
                    };
                    if c.greet_timer <= 0.0 {
                        c.greet_action = GreetAction::None;
                    }
                } else if c.tag_timer > 0.0 {
                    c.tag_timer -= dt;
                    c.dir = c.tag_dir;
                    c.mood = CatMood::Run;
                    target_vx = c.dir * 98.0 * cfg.speed;
                } else if c.crossing {
                    c.mood = CatMood::Run;
                    let dist = c.cross_target_x - c.x;
                    let dir = if dist >= 0.0 { 1.0 } else { -1.0 };
                    c.dir = dir;
                    let boost = if self.cpu_high && cfg.react_cpu { 1.35 } else { 1.0 };
                    target_vx = dir * 112.0 * cfg.speed * boost;
                    c.vx += (target_vx - c.vx) * (dt * 8.0).min(1.0);
                    let step = if c.vx.abs() < 28.0 { dir * 28.0 } else { c.vx };
                    c.x += step * dt;
                    if (dir > 0.0 && c.x >= c.cross_target_x) || (dir < 0.0 && c.x <= c.cross_target_x) {
                        c.x = c.cross_target_x;
                        c.crossing = false;
                        c.active_gap_idx = c.target_gap_idx;
                        c.cross_cooldown = 2.4;
                        c.mood = CatMood::Walk;
                        c.mood_timer = 2.6 + self.rng.next_f32() * 2.0;
                        c.dir = dir;
                    }
                } else if let (Some((t_kind, tx, t_gidx, bat_cd)), false) = (toy_snapshot, cfg.is_static) {
                    if c.toy_ignore_timer <= 0.0 {
                        c.chasing_toy = true;
                        if let Some(tg) = t_gap {
                            if tg != c.active_gap_idx && cfg.cross_apps && c.cross_cooldown <= 0.0 {
                                need_cross_to = Some(tg);
                            } else if tg == c.active_gap_idx {
                                let d = tx - c.x;
                                c.dir = if d >= 0.0 { 1.0 } else { -1.0 };
                                c.mood = CatMood::Run;
                                if d.abs() > 16.0 {
                                    target_vx = c.dir * 96.0 * cfg.speed;
                                } else if t_kind == ToyKind::Yarn {
                                    if bat_cd <= 0.0 {
                                        let tg_rect = self.gaps[t_gidx.min(gaps_len - 1)];
                                        let mut push_dir = c.dir;
                                        if (push_dir > 0.0 && tx > tg_rect.x2 - 20.0)
                                            || (push_dir < 0.0 && tx < tg_rect.x1 + 20.0)
                                        {
                                            push_dir = -push_dir;
                                        }
                                        let push_vx = push_dir * (118.0 + self.rng.next_f32() * 42.0);
                                        yarn_bat = Some((push_vx, -42.0));
                                        c.trigger_jump(8.0);
                                        pending_bursts.push((tx, FOOT_Y - 10.0, ParticleKind::Spark, 2, accent));
                                        c.chasing_toy = false;
                                        losers_to_turn.push((c.idx, tx, 2.2));
                                    }
                                } else {
                                    eaten = true;
                                }
                            }
                        }
                    } else {
                        c.chasing_toy = false;
                    }
                } else if self.active_reminder.as_ref().map(|r| r.cat_idx) == Some(c.idx) {
                    c.chasing_toy = false;
                    c.mood = CatMood::Happy;
                    if !c.is_jumping && (c.t * 3.8).sin() > 0.94 {
                        c.trigger_jump(7.0);
                    }
                } else if cfg.is_static {
                    c.chasing_toy = false;
                    c.mood = CatMood::Sit;
                } else if ((self.night && cfg.react_night) || focusing) && c.mood != CatMood::Happy {
                    c.chasing_toy = false;
                    c.mood = CatMood::Sleep;
                } else if self.mouse_in && matches!(cfg.mouse_mode, MouseMode::Chase | MouseMode::Avoid) && c.mood != CatMood::Happy {
                    c.chasing_toy = false;
                    let d = self.mouse_x - c.x;
                    if cfg.mouse_mode == MouseMode::Chase {
                        match m_gap {
                            Some(mg) if mg != c.active_gap_idx && cfg.cross_apps && c.cross_cooldown <= 0.0 => {
                                need_cross_to = Some(mg);
                            }
                            None => {
                                let edge_x = if self.mouse_x > cur_gap.x2 { max_x } else { min_x };
                                if min_x < max_x && (c.x - edge_x).abs() > 6.0 {
                                    c.dir = if edge_x > c.x { 1.0 } else { -1.0 };
                                    c.mood = CatMood::Run;
                                    target_vx = c.dir * 86.0 * cfg.speed;
                                } else {
                                    c.dir = if d >= 0.0 { 1.0 } else { -1.0 };
                                    c.mood = CatMood::Sit;
                                }
                            }
                            Some(_) if d.abs() > 14.0 => {
                                c.dir = if d > 0.0 { 1.0 } else { -1.0 };
                                c.mood = CatMood::Run;
                                target_vx = c.dir * 86.0 * cfg.speed;
                            }
                            _ => c.mood = CatMood::Sit,
                        }
                    } else if d.abs() < 95.0 {
                        c.dir = if d > 0.0 { -1.0 } else { 1.0 };
                        c.mood = CatMood::Run;
                        target_vx = c.dir * 90.0 * cfg.speed;
                    } else {
                        c.mood = CatMood::Sit;
                    }
                } else {
                    c.chasing_toy = false;
                    c.mood_timer -= dt;
                    if c.mood_timer <= 0.0 {
                        if self.cpu_high && cfg.react_cpu {
                            c.mood = CatMood::Run;
                            c.mood_timer = 3.0;
                        } else {
                            let r = self.rng.next_f32();
                            c.mood = if r < 0.42 { CatMood::Walk } else if r < 0.72 { CatMood::Run } else { CatMood::Sit };
                            c.mood_timer = 2.2 + self.rng.next_f32() * 2.6;
                            if self.rng.next_f32() < 0.32 {
                                c.dir *= -1.0;
                            }
                        }
                    }
                    if matches!(c.mood, CatMood::Walk | CatMood::Run) {
                        let boost = if self.cpu_high && cfg.react_cpu { 1.75 } else { 1.0 };
                        let base = if c.mood == CatMood::Run { 86.0 } else { 38.0 };
                        target_vx = c.dir * base * cfg.speed * boost;
                    }
                }

                if !was_crossing && !c.crossing {
                    c.vx += (target_vx - c.vx) * (dt * 8.0).min(1.0);
                    if c.vx.abs() > 0.5 {
                        c.x += c.vx * dt;
                    }
                    if min_x >= max_x {
                        if cfg.cross_apps && gaps_len >= 2 && c.cross_cooldown <= 0.0 {
                            if let Some((best_i, _)) = self
                                .gaps
                                .iter()
                                .enumerate()
                                .max_by(|(_, a), (_, b)| (a.x2 - a.x1).total_cmp(&(b.x2 - b.x1)))
                            {
                                if best_i != c.active_gap_idx {
                                    need_cross_to = Some(best_i);
                                }
                            }
                        }
                        if need_cross_to.is_none() {
                            c.x = (cur_gap.x1 + cur_gap.x2) * 0.5;
                            c.vx = 0.0;
                            c.mood = CatMood::Sit;
                        }
                    } else if c.x > max_x {
                        if cfg.cross_apps && c.active_gap_idx + 1 < gaps_len && c.cross_cooldown <= 0.0 && !self.mouse_in && self.toy.is_none() {
                            need_cross_to = Some(c.active_gap_idx + 1);
                        } else {
                            c.x = max_x;
                            c.dir = -1.0;
                            c.vx = -c.vx.abs() * 0.4;
                        }
                    } else if c.x < min_x {
                        if cfg.cross_apps && c.active_gap_idx > 0 && c.cross_cooldown <= 0.0 && !self.mouse_in && self.toy.is_none() {
                            need_cross_to = Some(c.active_gap_idx - 1);
                        } else {
                            c.x = min_x;
                            c.dir = 1.0;
                            c.vx = c.vx.abs() * 0.4;
                        }
                    }
                }
            }

            if let Some(dest) = need_cross_to {
                self.start_crossing(i, dest);
            }
            if let Some((pvx, pvy)) = yarn_bat {
                if let Some(t) = self.toy.as_mut() {
                    t.vx = pvx;
                    t.vy = pvy;
                    t.bat_cooldown = 0.45;
                }
            }
            if eaten {
                let mut done_info = None;
                if let Some(t) = self.toy.as_mut() {
                    t.eating += dt;
                    let is_fish = t.kind == ToyKind::Fish;
                    if t.eating >= if is_fish { 0.9 } else { 0.75 } {
                        done_info = Some((t.kind, t.x));
                    }
                }
                if let Some((k, tx)) = done_info {
                    self.bond_gain[i] += 3;
                    let (pkind, pcnt, text, col) = match k {
                        ToyKind::Fish => (ParticleKind::Heart, 4, "mlem~", accent),
                        ToyKind::Gift => { let m = holiday_meta(Holiday::Xmas); (ParticleKind::Spark, 6, m.popup, m.color) }
                        ToyKind::Lixi => { let m = holiday_meta(Holiday::Tet); (ParticleKind::Spark, 6, m.popup, m.color) }
                        ToyKind::Candy => { let m = holiday_meta(Holiday::Valentine); (ParticleKind::Heart, 6, m.popup, m.color) }
                        ToyKind::Mooncake => { let m = holiday_meta(Holiday::MidAutumn); (ParticleKind::Spark, 6, m.popup, m.color) }
                        ToyKind::Pumpkin => { let m = holiday_meta(Holiday::Halloween); (ParticleKind::Spark, 6, m.popup, m.color) }
                        ToyKind::Firework => { let m = holiday_meta(Holiday::VnHoliday); (ParticleKind::Spark, 6, m.popup, m.color) }
                        ToyKind::Yarn => (ParticleKind::Spark, 2, "", accent),
                    };
                    pending_bursts.push((tx, FOOT_Y - 12.0, pkind, pcnt, col));
                    pending_popups.push((self.cats[i].x, FOOT_Y - 34.0, text.to_string(), col));
                    self.cats[i].trigger_jump(if k == ToyKind::Fish { 10.0 } else { 11.0 });
                    self.cats[i].chasing_toy = false;
                    self.toy = None;
                    losers_to_turn.push((self.cats[i].idx, tx, 2.0));
                }
            }

            let on_icon = !self.is_inside_gap(self.cats[i].x);
            let target_op = if on_icon { 0.68 } else { 1.0 };
            self.cats[i].opacity += (target_op - self.cats[i].opacity) * (dt * 6.0).min(1.0);
        }

        for (w_idx, rx, ig) in losers_to_turn {
            self.turn_away_losers(count, w_idx, rx, ig);
        }
        for (px, py, pk, pc, pcol) in pending_bursts {
            self.emit_burst(px, py, pk, pc, pcol);
        }
        for (px, py, pt, pcol) in pending_popups {
            self.add_popup(px, py, pt, pcol);
        }

        // 5 hành động gặp nhau (xác suất ~40%)
        if count >= 2 {
            let actions = [
                GreetAction::Hi,
                GreetAction::HighFive,
                GreetAction::Nuzzle,
                GreetAction::Tag,
                GreetAction::Nap,
            ];
            for i in 0..count {
                for j in (i + 1)..count {
                    let ready = !self.cats[i].crossing
                        && !self.cats[j].crossing
                        && self.cats[i].greet_cooldown <= 0.0
                        && self.cats[j].greet_cooldown <= 0.0
                        && (self.cats[i].x - self.cats[j].x).abs() < 30.0;
                    if !ready {
                        continue;
                    }
                    if self.rng.next_f32() >= 0.40 {
                        self.cats[i].greet_cooldown = 2.4;
                        self.cats[j].greet_cooldown = 2.4;
                        continue;
                    }
                    let act = actions[(self.rng.next_f32() * actions.len() as f32) as usize % actions.len()];
                    let mid_x = (self.cats[i].x + self.cats[j].x) * 0.5;
                    self.cats[i].greet_cooldown = 5.5;
                    self.cats[j].greet_cooldown = 5.5;
                    let dir_i = if self.cats[j].x >= self.cats[i].x { 1.0 } else { -1.0 };
                    self.cats[i].dir = dir_i;
                    self.cats[j].dir = -dir_i;
                    match act {
                        GreetAction::Hi => {
                            self.cats[i].greet_action = act; self.cats[j].greet_action = act;
                            self.cats[i].greet_timer = 1.2; self.cats[j].greet_timer = 1.2;
                            self.emit_burst(mid_x, FOOT_Y - 26.0, ParticleKind::Heart, 2, accent);
                            self.add_popup(mid_x, FOOT_Y - 38.0, "chào~", accent);
                        }
                        GreetAction::HighFive => {
                            self.cats[i].greet_action = act; self.cats[j].greet_action = act;
                            self.cats[i].greet_timer = 0.8; self.cats[j].greet_timer = 0.8;
                            self.cats[i].trigger_jump(10.0); self.cats[j].trigger_jump(10.0);
                            self.emit_burst(mid_x, FOOT_Y - 26.0, ParticleKind::Spark, 5, accent);
                            self.add_popup(mid_x, FOOT_Y - 40.0, "đập tay!", accent);
                        }
                        GreetAction::Nuzzle => {
                            self.cats[i].greet_action = act; self.cats[j].greet_action = act;
                            self.cats[i].greet_timer = 1.4; self.cats[j].greet_timer = 1.4;
                            self.emit_burst(mid_x, FOOT_Y - 24.0, ParticleKind::Heart, 4, 0xef4444);
                            self.add_popup(mid_x, FOOT_Y - 38.0, "cọ má ♥", 0xef4444);
                        }
                        GreetAction::Tag => {
                            let rd = if self.rng.next_f32() < 0.5 { 1.0 } else { -1.0 };
                            self.cats[i].tag_dir = rd; self.cats[j].tag_dir = rd;
                            self.cats[i].tag_timer = 1.8; self.cats[j].tag_timer = 1.8;
                            self.cats[i].trigger_jump(11.0);
                            self.emit_burst(mid_x, FOOT_Y - 22.0, ParticleKind::Spark, 3, accent);
                            self.add_popup(mid_x, FOOT_Y - 40.0, "rượt!", accent);
                        }
                        GreetAction::Nap => {
                            self.cats[i].greet_action = act; self.cats[j].greet_action = act;
                            self.cats[i].greet_timer = 2.8; self.cats[j].greet_timer = 2.8;
                            self.add_popup(mid_x, FOOT_Y - 32.0, "zZz", accent);
                        }
                        GreetAction::None => {}
                    }
                }
            }
        }

        // Random ambient cat quote (~10s duration) when awake and no formal reminder is active.
        let sleeping_night = (self.night && cfg.react_night) || focusing;
        if let Some(ref mut q) = self.ambient_quote {
            q.ttl -= dt;
            if q.ttl <= 0.0 || self.active_reminder.is_some() || sleeping_night {
                self.ambient_quote = None;
            }
        } else if !cfg.is_static && self.active_reminder.is_none() && !sleeping_night {
            self.quote_cooldown -= dt;
            if self.quote_cooldown <= 0.0 {
                let chosen = (self.rng.next_f32() * count as f32) as usize % count;
                let q_idx = (self.rng.next_f32() * AMBIENT_QUOTES.len() as f32) as usize % AMBIENT_QUOTES.len();
                self.ambient_quote = Some(AmbientQuote {
                    cat_idx: chosen,
                    text: AMBIENT_QUOTES[q_idx].to_string(),
                    ttl: 10.0,
                });
                self.quote_cooldown = 75.0 + self.rng.next_f32() * 90.0;
                self.cats[chosen].trigger_jump(6.0);
            }
        }

        // Particles & popups
        self.particles.retain_mut(|pt| {
            pt.x += pt.vx * dt;
            pt.y += pt.vy * dt;
            pt.vy += 28.0 * dt;
            pt.life -= dt * 1.1;
            pt.life > 0.0
        });
        self.popups.retain_mut(|pp| {
            pp.y -= 18.0 * dt;
            pp.life -= dt * 0.95;
            pp.life > 0.0
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jump_is_bounded_and_does_not_stack() {
        let mut c = CatState::new(0, 1, 0, 200.0);
        assert!(c.trigger_jump(99.0));
        assert!((c.jump_peak - MAX_JUMP_Y).abs() < 1e-4);
        assert!(!c.trigger_jump(10.0));
    }

    #[test]
    fn crossing_is_smooth_without_teleport_over_1200_frames() {
        let mut cfg = AppConfig::default();
        cfg.cat_count = 1;
        cfg.cross_apps = true;
        let mut sim = Simulation::new(&cfg, 42);
        sim.set_gaps(vec![
            Gap { x1: 150.0, x2: 420.0 },
            Gap { x1: 720.0, x2: 960.0 },
        ]);
        sim.cats[0].x = 380.0;
        sim.start_crossing(0, 1);

        let mut max_dx = 0.0f32;
        let mut flips_during_cross = 0usize;
        let mut prev_x = sim.cats[0].x;
        let mut prev_dir = sim.cats[0].dir;
        for _ in 0..1200 {
            let was_cross = sim.cats[0].crossing;
            sim.update(&cfg, 1200.0, 1.0 / 120.0, 2026, 12, 22, 0x0067c0);
            let dx = (sim.cats[0].x - prev_x).abs();
            if dx > max_dx {
                max_dx = dx;
            }
            if was_cross && sim.cats[0].crossing && sim.cats[0].dir != prev_dir {
                flips_during_cross += 1;
            }
            prev_x = sim.cats[0].x;
            prev_dir = sim.cats[0].dir;
        }
        assert!(max_dx < 4.0, "teleport detected: max_dx={max_dx}");
        assert_eq!(flips_during_cross, 0);
    }

    #[test]
    fn yarn_bounces_cleanly_off_both_walls() {
        let cfg = AppConfig::default();
        let mut sim = Simulation::new(&cfg, 7);
        sim.set_gaps(vec![Gap { x1: 120.0, x2: 320.0 }]);
        sim.toy = Some(Toy {
            kind: ToyKind::Yarn,
            x: 260.0,
            y: FOOT_Y - 6.0,
            vx: 130.0,
            vy: 0.0,
            life: 11.0,
            eating: 0.0,
            gap_idx: 0,
            bat_cooldown: 0.0,
            rot: 0.0,
        });
        let mut hit_right = false;
        let mut hit_left = false;
        for _ in 0..300 {
            let prev_vx = sim.toy.as_ref().unwrap().vx;
            sim.step_toy(1.0 / 60.0, 0x0067c0);
            let t = sim.toy.as_ref().unwrap();
            if prev_vx > 0.0 && t.vx < 0.0 {
                hit_right = true;
                assert!(t.vx <= -64.0 && t.vy < 0.0);
            }
            if prev_vx < 0.0 && t.vx > 0.0 {
                hit_left = true;
                assert!(t.vx >= 64.0 && t.vy < 0.0);
            }
        }
        assert!(hit_right, "yarn did not bounce off right wall");
        assert!(hit_left, "yarn did not bounce off left wall");
    }

    #[test]
    fn meeting_actions_trigger_near_40_percent() {
        let mut cfg = AppConfig::default();
        cfg.cat_count = 2;
        let mut sim = Simulation::new(&cfg, 123456);
        sim.set_gaps(vec![Gap { x1: 100.0, x2: 500.0 }]);
        let mut triggered = 0usize;
        for _ in 0..1000 {
            sim.cats[0].x = 250.0;
            sim.cats[1].x = 260.0;
            sim.cats[0].crossing = false;
            sim.cats[1].crossing = false;
            sim.cats[0].greet_cooldown = 0.0;
            sim.cats[1].greet_cooldown = 0.0;
            sim.cats[0].greet_timer = 0.0;
            sim.cats[1].greet_timer = 0.0;
            sim.cats[0].tag_timer = 0.0;
            sim.cats[1].tag_timer = 0.0;
            sim.update(&cfg, 800.0, 0.016, 2026, 12, 22, 0x0067c0);
            if sim.cats[0].greet_timer > 0.0 || sim.cats[0].tag_timer > 0.0 {
                triggered += 1;
            }
        }
        assert!(
            (330..=470).contains(&triggered),
            "expected ~400/1000, got {triggered}"
        );
    }

    #[test]
    fn fmt_hms_and_countdown_fire_and_snooze() {
        assert_eq!(fmt_hms(0), "00:00:00");
        assert_eq!(fmt_hms(900), "00:15:00");
        assert_eq!(fmt_hms(5405), "01:30:05");
        assert_eq!(fmt_hms(86399), "23:59:59");
        assert_eq!(add_minutes_hhmm("23:58", 5), "00:03");

        let mut cfg = AppConfig::default();
        cfg.countdown_hours = 0;
        cfg.countdown_mins = 1;
        let mut sim = Simulation::new(&cfg, 9);
        sim.cd_running = true;
        sim.cd_sec = 2;
        assert!(!sim.tick_one_second(&mut cfg, 2026, 12, 22, 10, 0, 0x0067c0));
        assert!(sim.tick_one_second(&mut cfg, 2026, 12, 22, 10, 0, 0x0067c0));
        assert!(!sim.cd_running);
        assert_eq!(sim.cd_sec, 60);
        assert!(sim.active_reminder.is_some());

        assert_eq!(sim.active_reminder.as_ref().unwrap().rep, "Đếm ngược");
        let before = cfg.reminders.len();
        sim.snooze_active_reminder(&mut cfg, "10:00", 0x0067c0);
        assert_eq!(cfg.reminders.len(), before + 1);
        assert!(sim.active_reminder.is_none());
    }

    #[test]
    fn house_defaults_left_of_start_and_respects_custom_x() {
        let cfg = AppConfig::default();
        let mut sim = Simulation::new(&cfg, 1);
        sim.set_gaps(vec![
            Gap { x1: 120.0, x2: 360.0 },
            Gap { x1: 760.0, x2: 1120.0 },
        ]);
        let def_x = sim.house_x(1280.0, None);
        assert!((def_x - 340.0).abs() < 1e-3);
        assert!(sim.is_house_hit(1280.0, None, def_x, FOOT_Y - 10.0));
        assert!(!sim.is_house_hit(1280.0, None, def_x + 30.0, FOOT_Y - 10.0));
        assert!(!sim.is_house_hit(1280.0, None, def_x, 10.0));

        let custom_x = sim.house_x(1280.0, Some(850.0));
        assert!((custom_x - 850.0).abs() < 1e-3);
        assert!(sim.is_house_hit(1280.0, Some(850.0), 850.0, FOOT_Y - 10.0));
        assert!(!sim.is_house_hit(1280.0, Some(850.0), def_x, FOOT_Y - 10.0));
    }

    #[test]
    fn reminder_picks_random_cat_across_active_count() {
        let mut cfg = AppConfig::default();
        cfg.cat_count = 3;
        let mut sim = Simulation::new(&cfg, 99);
        let mut seen = [false; 3];
        for _ in 0..40 {
            sim.active_reminder = None;
            sim.trigger_reminder("Test", "Msg", "1 lần", cfg.cat_count, 0xf59e0b);
            let idx = sim.active_reminder.as_ref().unwrap().cat_idx;
            assert!(idx < 3);
            seen[idx] = true;
        }
        assert!(seen[0] && seen[1] && seen[2], "expected all 3 cats to be picked: {seen:?}");
    }

    #[test]
    fn ambient_quote_triggers_and_expires_after_10s() {
        let mut cfg = AppConfig::default();
        cfg.cat_count = 2;
        let mut sim = Simulation::new(&cfg, 77);
        sim.quote_cooldown = 0.02;
        sim.update(&cfg, 1200.0, 0.03, 2026, 12, 22, 0xf59e0b);
        let q = sim.ambient_quote.as_ref().expect("quote should trigger");
        assert!(q.cat_idx < 2);
        assert!((q.ttl - 10.0).abs() < 0.1);
        for _ in 0..220 {
            sim.update(&cfg, 1200.0, 0.05, 2026, 12, 22, 0xf59e0b);
        }
        assert!(sim.ambient_quote.is_none());
    }
}

#[cfg(test)]
mod reminder_tests {
    use super::*;

    const DAY: (i32, u32, u32) = (2026, 12, 24); // Thursday

    fn setup(items: &[(&str, &str)]) -> (Simulation, AppConfig) {
        let mut cfg = AppConfig::default();
        cfg.reminders = items
            .iter()
            .enumerate()
            .map(|(i, (time, text))| ReminderItem {
                id: i as u32 + 1,
                time: time.to_string(),
                text: text.to_string(),
                repeat: RepeatMode::Once,
                on: true,
                fired_key: String::new(),
                days: ALL_DAYS,
                snoozed: false,
            })
            .collect();
        (Simulation::new(&cfg, 1), cfg)
    }

    fn at(s: &mut Simulation, c: &mut AppConfig, h: u32, mi: u32) -> TickResult {
        s.tick(c, (DAY.0, DAY.1, DAY.2, h, mi), 1, 0)
    }

    fn shown(s: &Simulation) -> Option<&str> {
        s.active_reminder.as_ref().map(|r| r.raw_text.as_str())
    }

    #[test]
    fn calendar_helpers() {
        assert_eq!(day_number(1970, 1, 1), 0);
        assert_eq!(day_number(2000, 3, 1), 11_017);
        assert_eq!(weekday(day_number(2026, 12, 24)), 3);
        assert_eq!(weekday(day_number(2026, 12, 27)), 6);
    }

    #[test]
    fn meeting_holds_reminder_silently_until_it_ends() {
        let (mut s, mut c) = setup(&[("10:00", "A")]);
        s.set_meeting(true, 1, 0);
        assert!(!at(&mut s, &mut c, 10, 0).alert);
        assert_eq!(shown(&s), None);
        assert!(s.set_meeting(false, 1, 0));
        assert_eq!(shown(&s), Some("A"));
        s.set_meeting(true, 1, 0);
        s.set_meeting(false, 1, 0);
        assert_eq!(shown(&s), Some("A"), "a visible reminder survives a meeting");
    }

    #[test]
    fn same_minute_reminders_are_queued() {
        let (mut s, mut c) = setup(&[("10:00", "A"), ("10:00", "B")]);
        assert!(at(&mut s, &mut c, 10, 0).alert);
        assert!(!at(&mut s, &mut c, 10, 0).alert);
        assert_eq!(shown(&s), Some("A"));
        s.dismiss_reminder(1, 0);
        assert_eq!(shown(&s), Some("B"));
        s.dismiss_reminder(1, 0);
        assert_eq!(shown(&s), None);
    }

    #[test]
    fn reminder_missed_during_sleep_is_replayed_once() {
        let (mut s, mut c) = setup(&[("10:00", "A")]);
        at(&mut s, &mut c, 9, 59);
        let r = at(&mut s, &mut c, 11, 30);
        assert!(r.alert && r.changed);
        assert!(s.active_reminder.as_ref().unwrap().title.starts_with("Nhắc lỡ"));
        s.dismiss_reminder(1, 0);
        at(&mut s, &mut c, 11, 30);
        assert_eq!(shown(&s), None);
    }

    #[test]
    fn past_reminders_do_not_fire_at_startup() {
        let (mut s, mut c) = setup(&[("08:00", "A")]);
        assert!(!at(&mut s, &mut c, 9, 0).alert);
        assert!(c.reminders[0].on);
    }

    #[test]
    fn sleep_across_midnight() {
        let (mut s, mut c) = setup(&[("23:59", "A"), ("00:10", "B")]);
        at(&mut s, &mut c, 23, 58);
        s.tick(&mut c, (2026, 12, 25, 0, 30), 1, 0);
        assert_eq!(shown(&s), Some("A"));
        s.dismiss_reminder(1, 0);
        assert_eq!(shown(&s), Some("B"));
    }

    #[test]
    fn weekday_mask_is_respected() {
        let (mut s, mut c) = setup(&[("10:00", "A")]);
        c.reminders[0].repeat = RepeatMode::Daily;
        c.reminders[0].days = 0x60;
        assert!(!at(&mut s, &mut c, 10, 0).alert);
        assert!(s.tick(&mut c, (2026, 12, 26, 10, 0), 1, 0).alert);
        assert!(c.reminders[0].on);
    }

    #[test]
    fn snoozed_copy_disappears_after_firing() {
        let (mut s, mut c) = setup(&[("10:00", "A")]);
        at(&mut s, &mut c, 10, 0);
        s.snooze_active_reminder(&mut c, "10:00", 0);
        assert_eq!(c.reminders.len(), 2);
        assert!(at(&mut s, &mut c, 10, 5).alert);
        assert_eq!(shown(&s), Some("A"));
        assert_eq!(c.reminders.len(), 1);
    }

    #[test]
    fn timers_use_real_elapsed_time() {
        let (mut s, mut c) = setup(&[]);
        s.cd_running = true;
        s.cd_sec = 100;
        s.tick(&mut c, (2026, 12, 24, 9, 0), 40, 0);
        assert_eq!(s.cd_sec, 60);
        s.tick(&mut c, (2026, 12, 24, 9, 5), 300, 0);
        assert!(!s.cd_running && s.active_reminder.is_some());
    }

    #[test]
    fn pomodoro_cycles_and_long_break() {
        let (mut s, mut c) = setup(&[]);
        s.pomo_running = true;
        assert!(s.is_focusing());
        let mut breaks = Vec::new();
        for _ in 0..8 {
            let secs = s.pomo_sec;
            s.tick(&mut c, (2026, 12, 24, 9, 0), secs, 0);
            breaks.push(s.pomo_phase);
        }
        use PomoPhase::*;
        assert_eq!(breaks, [Break, Work, Break, Work, Break, Work, LongBreak, Work]);
        assert_eq!(LongBreak.seconds(&c), 15 * 60);
    }

    #[test]
    fn petting_raises_bond() {
        let (mut s, mut c) = setup(&[]);
        let x = s.cats[0].x;
        assert!(s.pet_cat_at(x, 1, 0));
        assert!(at(&mut s, &mut c, 9, 0).changed);
        assert_eq!(c.cats[0].bond, 1);
    }
}
