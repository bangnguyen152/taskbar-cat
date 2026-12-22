#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub fn label(self) -> &'static str {
        match self {
            Season::Spring => "Xuân",
            Season::Summer => "Hạ",
            Season::Autumn => "Thu",
            Season::Winter => "Đông",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holiday {
    Xmas,
    Tet,
    Valentine,
    MidAutumn,
    Halloween,
    VnHoliday,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToyKind {
    Fish,
    Yarn,
    Gift,
    Lixi,
    Candy,
    Mooncake,
    Pumpkin,
    Firework,
}

#[allow(dead_code)]
pub struct HolidayMeta {
    pub label: &'static str,
    pub short_btn: &'static str,
    pub item_kind: ToyKind,
    pub popup: &'static str,
    pub color: u32,
    pub season: Season,
}

pub fn holiday_meta(h: Holiday) -> HolidayMeta {
    match h {
        Holiday::Xmas => HolidayMeta {
            label: "Giáng Sinh",
            short_btn: "Quà",
            item_kind: ToyKind::Gift,
            popup: "Noel ♥",
            color: 0xef4444,
            season: Season::Winter,
        },
        Holiday::Tet => HolidayMeta {
            label: "Tết Nguyên Đán",
            short_btn: "Lì xì",
            item_kind: ToyKind::Lixi,
            popup: "Chúc Tết!",
            color: 0xdc2626,
            season: Season::Spring,
        },
        Holiday::Valentine => HolidayMeta {
            label: "Valentine",
            short_btn: "Kẹo",
            item_kind: ToyKind::Candy,
            popup: "Yêu~ ♥",
            color: 0xec4899,
            season: Season::Spring,
        },
        Holiday::MidAutumn => HolidayMeta {
            label: "Trung Thu",
            short_btn: "Bánh",
            item_kind: ToyKind::Mooncake,
            popup: "Trung Thu!",
            color: 0xd97706,
            season: Season::Autumn,
        },
        Holiday::Halloween => HolidayMeta {
            label: "Halloween",
            short_btn: "Bí ngô",
            item_kind: ToyKind::Pumpkin,
            popup: "Ú òa!",
            color: 0xf97316,
            season: Season::Autumn,
        },
        Holiday::VnHoliday => HolidayMeta {
            label: "Lễ VN",
            short_btn: "Pháo",
            item_kind: ToyKind::Firework,
            popup: "Chúc mừng!",
            color: 0xeab308,
            season: Season::Summer,
        },
    }
}

pub const SEASON_CYCLE: &[&str] = &[
    "auto",
    "spring",
    "summer",
    "autumn",
    "winter",
    "xmas",
    "tet",
    "valentine",
    "midautumn",
    "halloween",
    "vn_holiday",
];

// Bảng tra Âm lịch Việt Nam (UTC+7) 2025–2035
const LUNAR_TET: &[(i32, u32, u32)] = &[
    (2025, 1, 29),
    (2026, 2, 17),
    (2027, 2, 6),
    (2028, 1, 26),
    (2029, 2, 13),
    (2030, 2, 2),
    (2031, 1, 23),
    (2032, 2, 11),
    (2033, 1, 31),
    (2034, 2, 19),
    (2035, 2, 8),
];

const LUNAR_MIDAUTUMN: &[(i32, u32, u32)] = &[
    (2025, 10, 6),
    (2026, 9, 25),
    (2027, 9, 15),
    (2028, 10, 3),
    (2029, 9, 22),
    (2030, 9, 12),
    (2031, 10, 1),
    (2032, 9, 19),
    (2033, 9, 8),
    (2034, 9, 27),
    (2035, 9, 16),
];

// Howard Hinnant civil-from-days inverse for exact whole-day differences without external crates.
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let m = m as i64;
    let d = d as i64;
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = m + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn find_diff(table: &[(i32, u32, u32)], y: i32, m: u32, d: u32, target_y: i32) -> i64 {
    if let Some(&(_, tm, td)) = table.iter().find(|&&(ry, _, _)| ry == target_y) {
        days_from_civil(y, m, d) - days_from_civil(target_y, tm, td)
    } else {
        999
    }
}

pub fn detect_season_holiday(y: i32, m: u32, d: u32) -> (Season, Option<Holiday>) {
    let season = match m {
        2..=4 => Season::Spring,
        5..=7 => Season::Summer,
        8..=10 => Season::Autumn,
        _ => Season::Winter,
    };

    let tet_diff = find_diff(LUNAR_TET, y, m, d, y);
    let tet_next = find_diff(LUNAR_TET, y, m, d, y + 1);
    let holiday = if (-2..=4).contains(&tet_diff) || (-2..=4).contains(&tet_next) {
        Some(Holiday::Tet)
    } else if m == 12 && (20..=26).contains(&d) {
        Some(Holiday::Xmas)
    } else if m == 2 && (13..=15).contains(&d) {
        Some(Holiday::Valentine)
    } else {
        let ma_diff = find_diff(LUNAR_MIDAUTUMN, y, m, d, y);
        if (-2..=1).contains(&ma_diff) {
            Some(Holiday::MidAutumn)
        } else if (m == 10 && d >= 29) || (m == 11 && d == 1) {
            Some(Holiday::Halloween)
        } else if (m == 1 && d == 1) || (m == 4 && d == 30) || (m == 9 && d == 2) {
            Some(Holiday::VnHoliday)
        } else {
            None
        }
    };

    (season, holiday)
}

pub fn resolve_season_mode(mode: &str, y: i32, m: u32, d: u32) -> (Season, Option<Holiday>) {
    match mode {
        "spring" => (Season::Spring, None),
        "summer" => (Season::Summer, None),
        "autumn" => (Season::Autumn, None),
        "winter" => (Season::Winter, None),
        "xmas" => (Season::Winter, Some(Holiday::Xmas)),
        "tet" => (Season::Spring, Some(Holiday::Tet)),
        "valentine" => (Season::Spring, Some(Holiday::Valentine)),
        "midautumn" => (Season::Autumn, Some(Holiday::MidAutumn)),
        "halloween" => (Season::Autumn, Some(Holiday::Halloween)),
        "vn_holiday" => (Season::Summer, Some(Holiday::VnHoliday)),
        _ => detect_season_holiday(y, m, d),
    }
}

pub fn has_headwear(season_fx: bool, season: Season, holiday: Option<Holiday>) -> bool {
    if !season_fx {
        return false;
    }
    match holiday {
        Some(Holiday::Xmas | Holiday::Tet | Holiday::Halloween) => true,
        Some(_) => false,
        None => matches!(season, Season::Summer | Season::Winter),
    }
}

pub fn season_display_label(season_fx: bool, season: Season, holiday: Option<Holiday>) -> String {
    if !season_fx {
        return "Tắt hiệu ứng".to_string();
    }
    match holiday {
        Some(h) => format!("{} · {}", season.label(), holiday_meta(h).label),
        None => format!("Mùa {}", season.label()),
    }
}

pub fn cycle_season_mode(current: &str) -> &'static str {
    let idx = SEASON_CYCLE.iter().position(|&m| m == current).unwrap_or(0);
    SEASON_CYCLE[(idx + 1) % SEASON_CYCLE.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lunar_and_solar_dates_2025_2035() {
        let cases = [
            (2026, 12, 22, Season::Winter, Some(Holiday::Xmas)),
            (2026, 2, 17, Season::Spring, Some(Holiday::Tet)),
            (2026, 2, 15, Season::Spring, Some(Holiday::Tet)),
            (2026, 2, 14, Season::Spring, Some(Holiday::Valentine)),
            (2026, 9, 25, Season::Autumn, Some(Holiday::MidAutumn)),
            (2026, 10, 31, Season::Autumn, Some(Holiday::Halloween)),
            (2026, 6, 15, Season::Summer, None),
            (2026, 9, 2, Season::Autumn, Some(Holiday::VnHoliday)),
            (2026, 4, 30, Season::Spring, Some(Holiday::VnHoliday)),
            (2026, 1, 1, Season::Winter, Some(Holiday::VnHoliday)),
            (2030, 2, 2, Season::Spring, Some(Holiday::Tet)),
            (2025, 1, 29, Season::Winter, Some(Holiday::Tet)),
            (2035, 9, 16, Season::Autumn, Some(Holiday::MidAutumn)),
            (2026, 3, 10, Season::Spring, None),
        ];
        for (y, m, d, es, eh) in cases {
            assert_eq!(
                detect_season_holiday(y, m, d),
                (es, eh),
                "date {y}-{m:02}-{d:02}"
            );
        }
    }

    #[test]
    fn headwear_matches_story_hat_replacement() {
        assert!(has_headwear(true, Season::Winter, Some(Holiday::Xmas)));
        assert!(has_headwear(true, Season::Spring, Some(Holiday::Tet)));
        assert!(has_headwear(true, Season::Autumn, Some(Holiday::Halloween)));
        assert!(has_headwear(true, Season::Summer, None));
        assert!(has_headwear(true, Season::Winter, None));
        assert!(!has_headwear(true, Season::Spring, None));
        assert!(!has_headwear(true, Season::Autumn, None));
        assert!(!has_headwear(true, Season::Spring, Some(Holiday::Valentine)));
        assert!(!has_headwear(true, Season::Autumn, Some(Holiday::MidAutumn)));
        assert!(!has_headwear(true, Season::Summer, Some(Holiday::VnHoliday)));
        assert!(!has_headwear(false, Season::Winter, Some(Holiday::Xmas)));
    }
}
