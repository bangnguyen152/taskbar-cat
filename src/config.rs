use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[derive(Default)]
pub enum ThemeMode {
    #[default]
    Auto,
    Light,
    Dark,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[derive(Default)]
pub enum MouseMode {
    #[default]
    Normal,
    Chase,
    Avoid,
    Through,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[derive(Default)]
pub enum SoundType {
    #[default]
    Chime,
    Meow,
    Bell,
}


impl SoundType {
    pub fn label(self) -> &'static str {
        match self {
            SoundType::Chime => "Chuông nhẹ",
            SoundType::Meow => "Tiếng mèo meo~",
            SoundType::Bell => "Chuông báo thức",
        }
    }

    pub fn next(self) -> Self {
        match self {
            SoundType::Chime => SoundType::Meow,
            SoundType::Meow => SoundType::Bell,
            SoundType::Bell => SoundType::Chime,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[derive(Default)]
pub enum RepeatMode {
    #[default]
    Daily,
    Once,
}


pub const MAX_CAT_NAME_CHARS: usize = 16;

pub fn sanitize_cat_name(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_CAT_NAME_CHARS)
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatSlotConfig {
    pub style_idx: usize,
    pub pal_idx: usize,
    #[serde(default)]
    pub name: String,
    /// Friendship points earned by petting and feeding.
    #[serde(default)]
    pub bond: u32,
    /// Selected accessory (index into BOND_CHARMS).
    #[serde(default)]
    pub charm: u8,
}

/// Points needed for each friendship level.
pub const BOND_STEPS: [u32; 5] = [0, 10, 30, 75, 150];
pub const BOND_NAMES: [&str; 5] = ["Mới quen", "Quen hơi", "Thân", "Rất thân", "Tri kỷ"];
/// (label, friendship level that unlocks it)
pub const BOND_CHARMS: [(&str, usize); 4] = [("Không", 0), ("Nơ", 1), ("Vòng hoa", 2), ("Vương miện", 3)];

pub fn bond_level(points: u32) -> usize {
    BOND_STEPS.iter().rposition(|&s| points >= s).unwrap_or(0)
}

pub const ALL_DAYS: u8 = 0x7f;

fn all_days() -> u8 {
    ALL_DAYS
}

/// Accepts "9:30", "09:30", "9h30", "9h" and returns zero-padded "HH:MM".
pub fn parse_hhmm(raw: &str) -> Option<String> {
    let t = raw.trim().to_lowercase().replace('h', ":");
    let (h, m) = t.split_once(':')?;
    let m = if m.is_empty() { "0" } else { m };
    let digits = |s: &str| (1..=2).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(h) || !digits(m) {
        return None;
    }
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReminderItem {
    pub id: u32,
    pub time: String,
    pub text: String,
    pub repeat: RepeatMode,
    pub on: bool,
    #[serde(default)]
    pub fired_key: String,
    /// Weekday mask for repeating reminders, bit 0 = Monday.
    #[serde(default = "all_days")]
    pub days: u8,
    /// Created by "+5 phút"; removed as soon as it fires.
    #[serde(default)]
    pub snoozed: bool,
}

impl ReminderItem {
    pub fn repeat_label(&self) -> String {
        const DAYS: [&str; 7] = ["T2", "T3", "T4", "T5", "T6", "T7", "CN"];
        if self.snoozed {
            return "Hoãn 5 phút".to_string();
        }
        if self.repeat == RepeatMode::Once {
            return "Một lần".to_string();
        }
        match self.days & ALL_DAYS {
            ALL_DAYS => "Hàng ngày".to_string(),
            0x1f => "T2 đến T6".to_string(),
            0x60 => "Cuối tuần".to_string(),
            d => DAYS.iter().enumerate().filter(|(i, _)| d & (1 << i) != 0).map(|(_, n)| *n).collect::<Vec<_>>().join(", "),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigLocation {
    Portable,
    AppDataFallback,
}

impl ConfigLocation {
    pub fn footer_label(self) -> &'static str {
        match self {
            ConfigLocation::Portable => "Portable · cạnh file .exe",
            ConfigLocation::AppDataFallback => "Dự phòng · %AppData%\\TaskbarCat",
        }
    }
}

pub const DEFAULT_MANIFEST_URL: &str =
    "https://github.com/bangnguyen152/taskbar-cat/releases/latest/download/manifest.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme_mode: ThemeMode,
    pub cat_count: usize,
    pub selected_slot: usize,
    pub cats: [CatSlotConfig; 3],
    pub speed: f32,
    pub mouse_mode: MouseMode,
    pub cross_apps: bool,
    pub eco_30fps: bool,
    pub is_static: bool,
    pub react_cpu: bool,
    pub react_night: bool,
    pub season_fx: bool,
    pub season_mode: String,
    pub autostart: bool,
    pub sound_on: bool,
    pub sound_type: SoundType,
    pub countdown_hours: u8,
    pub countdown_mins: u8,
    pub pomo_work: u8,
    pub pomo_break: u8,
    pub reminders: Vec<ReminderItem>,
    pub next_rem_id: u32,
    pub first_run: bool,
    pub update_manifest_url: String,
    pub house_x: Option<f32>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::Auto,
            cat_count: 1,
            selected_slot: 0,
            cats: [
                CatSlotConfig { style_idx: 1, pal_idx: 0, name: String::new(), bond: 0, charm: 0 }, // Fluent
                CatSlotConfig { style_idx: 2, pal_idx: 0, name: String::new(), bond: 0, charm: 0 }, // Chibi
                CatSlotConfig { style_idx: 0, pal_idx: 0, name: String::new(), bond: 0, charm: 0 }, // Pixel
            ],
            speed: 1.15,
            mouse_mode: MouseMode::Normal,
            cross_apps: true,
            eco_30fps: false,
            is_static: false,
            react_cpu: true,
            react_night: true,
            season_fx: true,
            season_mode: "auto".to_string(),
            autostart: false,
            sound_on: true,
            sound_type: SoundType::Chime,
            countdown_hours: 0,
            countdown_mins: 15,
            pomo_work: 25,
            pomo_break: 5,
            reminders: vec![
                ReminderItem {
                    id: 1,
                    time: "09:30".to_string(),
                    text: "Uống 1 ly nước".to_string(),
                    repeat: RepeatMode::Daily,
                    on: true,
                    fired_key: String::new(),
                    days: ALL_DAYS,
                    snoozed: false,
                },
                ReminderItem {
                    id: 2,
                    time: "14:00".to_string(),
                    text: "Đứng dậy giãn cơ 2 phút".to_string(),
                    repeat: RepeatMode::Daily,
                    on: true,
                    fired_key: String::new(),
                    days: ALL_DAYS,
                    snoozed: false,
                },
                ReminderItem {
                    id: 3,
                    time: "16:00".to_string(),
                    text: "Kiểm tra tiến độ".to_string(),
                    repeat: RepeatMode::Once,
                    on: true,
                    fired_key: String::new(),
                    days: ALL_DAYS,
                    snoozed: false,
                },
            ],
            next_rem_id: 4,
            first_run: false,
            update_manifest_url: DEFAULT_MANIFEST_URL.to_string(),
            house_x: None,
        }
    }
}

impl AppConfig {
    pub fn cat_name(&self, slot: usize) -> String {
        let idx = slot.min(self.cats.len().saturating_sub(1));
        let trimmed = self.cats[idx].name.trim();
        if trimmed.is_empty() {
            format!("Bé {}", idx + 1)
        } else {
            trimmed.to_string()
        }
    }

    pub fn sanitize(&mut self) {
        self.cat_count = self.cat_count.clamp(1, 3);
        if self.selected_slot >= self.cat_count {
            self.selected_slot = 0;
        }
        for c in &mut self.cats {
            c.style_idx %= crate::styles::STYLES.len();
            c.pal_idx %= crate::styles::STYLES[c.style_idx].pals.len();
            c.name = sanitize_cat_name(&c.name);
            let charm = (c.charm as usize).min(BOND_CHARMS.len() - 1);
            c.charm = if bond_level(c.bond) >= BOND_CHARMS[charm].1 { charm as u8 } else { 0 };
        }
        self.speed = self.speed.clamp(0.5, 2.4);
        self.countdown_hours = self.countdown_hours.min(23);
        self.countdown_mins = self.countdown_mins.min(59);
        self.pomo_work = self.pomo_work.clamp(5, 90);
        self.pomo_break = self.pomo_break.clamp(1, 30);
        for r in &mut self.reminders {
            match parse_hhmm(&r.time) {
                Some(t) => r.time = t,
                None => r.on = false,
            }
            r.days &= ALL_DAYS;
            if r.days == 0 {
                r.days = ALL_DAYS;
            }
        }
        if self.season_mode.is_empty() {
            self.season_mode = "auto".to_string();
        }
        if self.next_rem_id == 0 {
            self.next_rem_id = self.reminders.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        }
        if self.update_manifest_url.trim().is_empty() {
            self.update_manifest_url = DEFAULT_MANIFEST_URL.to_string();
        }
        if let Some(x) = self.house_x {
            if !x.is_finite() || x < 0.0 {
                self.house_x = None;
            }
        }
    }
}

fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(".taskbar_cat_write_probe");
    match fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub fn resolve_config_path_with(exe_dir: &Path, appdata_dir: &Path) -> (PathBuf, ConfigLocation) {
    if dir_is_writable(exe_dir) {
        (exe_dir.join("config.json"), ConfigLocation::Portable)
    } else {
        let target_dir = appdata_dir.join("TaskbarCat");
        let _ = fs::create_dir_all(&target_dir);
        (target_dir.join("config.json"), ConfigLocation::AppDataFallback)
    }
}

pub fn resolve_config_path() -> (PathBuf, ConfigLocation) {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let appdata = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| exe_dir.clone());
    resolve_config_path_with(&exe_dir, &appdata)
}

fn keep_broken_copy(path: &Path) {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = fs::copy(path, path.with_file_name(format!("config.hong-{ts}.json")));
}

/// Keeps every field that still parses and falls back to defaults for the rest.
fn salvage_config(raw: &str) -> AppConfig {
    let mut good = AppConfig::default();
    let Ok(serde_json::Value::Object(fields)) = serde_json::from_str(raw) else {
        return good;
    };
    for (key, value) in fields {
        let Ok(serde_json::Value::Object(mut all)) = serde_json::to_value(&good) else { break };
        all.insert(key, value);
        if let Ok(next) = serde_json::from_value(serde_json::Value::Object(all)) {
            good = next;
        }
    }
    good
}

pub fn load_config_from(path: &Path) -> AppConfig {
    let Ok(raw) = fs::read_to_string(path) else {
        return AppConfig::default();
    };
    let mut cfg: AppConfig = match serde_json::from_str(&raw) {
        Ok(c) => c,
        Err(_) => {
            // Never let the next save destroy the only copy of the user's data.
            keep_broken_copy(path);
            salvage_config(&raw)
        }
    };
    cfg.sanitize();
    cfg
}

pub fn save_config_to(path: &Path, cfg: &AppConfig) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json.as_bytes())?;
    // On Windows this replaces the target in one step, so a crash never leaves us without a config.
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_sanitize() {
        let mut cfg = AppConfig::default();
        cfg.cat_count = 9;
        cfg.speed = 9.0;
        cfg.countdown_hours = 40;
        cfg.countdown_mins = 99;
        cfg.cats[0].style_idx = 100;
        cfg.sanitize();
        assert_eq!(cfg.cat_count, 3);
        assert!((cfg.speed - 2.4).abs() < 1e-4);
        assert_eq!(cfg.countdown_hours, 23);
        assert_eq!(cfg.countdown_mins, 59);
        assert!(cfg.cats[0].style_idx < crate::styles::STYLES.len());

        let json = serde_json::to_string(&cfg).unwrap();
        let parsed: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.cat_count, 3);
        assert_eq!(parsed.reminders.len(), 3);
    }

    #[test]
    fn invalid_json_falls_back_to_default() {
        let dir = std::env::temp_dir().join("taskbar_cat_cfg_test_invalid");
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("config.json");
        fs::write(&p, b"{not valid json!!!").unwrap();
        let loaded = load_config_from(&p);
        assert_eq!(loaded.cat_count, 1);
        assert_eq!(loaded.countdown_mins, 15);
        let kept = fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("config.hong-"));
        assert!(kept, "broken config must be kept for recovery");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_bad_field_keeps_the_rest() {
        let cfg = salvage_config(r#"{"cat_count":2,"theme_mode":"neon","countdown_mins":42}"#);
        assert_eq!((cfg.cat_count, cfg.countdown_mins), (2, 42));
        assert_eq!(cfg.theme_mode, ThemeMode::Auto);
    }

    #[test]
    fn save_replaces_existing_file() {
        let dir = std::env::temp_dir().join("taskbar_cat_cfg_test_save");
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("config.json");
        let mut cfg = AppConfig::default();
        save_config_to(&p, &cfg).unwrap();
        cfg.cat_count = 3;
        save_config_to(&p, &cfg).unwrap();
        assert_eq!(load_config_from(&p).cat_count, 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn time_input_is_normalised_or_rejected() {
        assert_eq!(parse_hhmm("9:30").as_deref(), Some("09:30"));
        assert_eq!(parse_hhmm(" 9h5 ").as_deref(), Some("09:05"));
        assert_eq!(parse_hhmm("14h").as_deref(), Some("14:00"));
        for bad in ["99:99", "24:00", "abc", "", "9", "12:345", "+1:20"] {
            assert_eq!(parse_hhmm(bad), None, "{bad}");
        }
    }

    #[test]
    fn bond_levels_and_locked_charm() {
        assert_eq!([0, 9, 10, 74, 150, 9999].map(bond_level), [0, 0, 1, 2, 4, 4]);
        let mut cfg = AppConfig::default();
        cfg.cats[0].charm = 3;
        cfg.cats[1].charm = 3;
        cfg.cats[1].bond = 80;
        cfg.sanitize();
        assert_eq!((cfg.cats[0].charm, cfg.cats[1].charm), (0, 3));
    }

    #[test]
    fn portable_path_uses_writable_exe_dir() {
        let exe_dir = std::env::temp_dir().join("taskbar_cat_cfg_test_portable");
        let appdata_dir = std::env::temp_dir().join("taskbar_cat_cfg_test_appdata");
        let _ = fs::create_dir_all(&exe_dir);
        let (path, loc) = resolve_config_path_with(&exe_dir, &appdata_dir);
        assert_eq!(loc, ConfigLocation::Portable);
        assert_eq!(path, exe_dir.join("config.json"));
        let _ = fs::remove_dir_all(&exe_dir);
        let _ = fs::remove_dir_all(&appdata_dir);
    }

    #[test]
    fn cat_names_sanitize_and_fallback() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.cat_name(0), "Bé 1");
        assert_eq!(cfg.cat_name(2), "Bé 3");

        cfg.cats[0].name = "  Mochi Mướp\n  ".to_string();
        cfg.cats[1].name = "Tên Mèo Quá Dài Hơn Mười Sáu Ký Tự".to_string();
        cfg.cats[2].name = "   ".to_string();
        cfg.sanitize();

        assert_eq!(cfg.cat_name(0), "Mochi Mướp");
        assert_eq!(cfg.cats[1].name.chars().count(), MAX_CAT_NAME_CHARS);
        assert_eq!(cfg.cat_name(2), "Bé 3");

        // Backward compatibility: JSON without "name" field in cats still parses cleanly.
        let legacy = r#"{"cats":[{"style_idx":1,"pal_idx":0},{"style_idx":2,"pal_idx":0},{"style_idx":0,"pal_idx":0}]}"#;
        let parsed: AppConfig = serde_json::from_str(legacy).unwrap();
        assert_eq!(parsed.cat_name(0), "Bé 1");
    }
}
