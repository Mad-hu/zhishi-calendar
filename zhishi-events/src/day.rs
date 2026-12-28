//! 本地公历日期工具（纯计算，不依赖时区；星期采用 JS `getDay()` 约定：0 = 周日）。
//! 与宿主 `zhishi-calendar/src/calendar.rs` 的算法保持一致。

/// `YYYY-MM-DD` 公历日期。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
pub struct Day {
    pub y: i32,
    pub m: u32,
    pub d: u32,
}

impl Day {
    pub const fn new(y: i32, m: u32, d: u32) -> Self {
        Self { y, m, d }
    }

    /// 固定宽度键：`YYYY-MM-DD`。
    pub fn key(self) -> String {
        format!("{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }

    /// 解析 `YYYY-MM-DD`（宽松：月日可一位数）。
    pub fn parse(s: &str) -> Option<Self> {
        let mut it = s.trim().split('-');
        let y: i32 = it.next()?.parse().ok()?;
        let m: u32 = it.next()?.parse().ok()?;
        let d: u32 = it.next()?.parse().ok()?;
        if it.next().is_some() || !(1..=12).contains(&m) || d < 1 || d > days_in_month(y, m) {
            return None;
        }
        Some(Self { y, m, d })
    }

    /// 自 1970-01-01 起的天数。
    pub fn days(self) -> i64 {
        days_from_civil(self.y, self.m, self.d)
    }

    pub fn from_days(z: i64) -> Self {
        let (y, m, d) = civil_from_days(z);
        Self { y, m, d }
    }

    pub fn add_days(self, n: i64) -> Self {
        Self::from_days(self.days() + n)
    }

    /// 星期：0 = 周日 … 6 = 周六（与 JS `Date.getDay()` 一致）。
    pub fn weekday_sun0(self) -> u32 {
        (self.days() + 4).rem_euclid(7) as u32
    }

    /// 星期：0 = 周一 … 6 = 周日（日历网格用）。
    pub fn weekday_mon0(self) -> u32 {
        (self.days() + 3).rem_euclid(7) as u32
    }

    /// 本地分钟序号（自 1970-01-01 00:00 起，按自然日 × 1440），用于提醒调度比较。
    pub fn local_min(self, h: u32, m: u32) -> i64 {
        self.days() * 1440 + h as i64 * 60 + m as i64
    }
}

/// `to - from` 的天数（与 JS `evDaysDiff(from, to)` 一致）。
pub fn days_between(from: Day, to: Day) -> i64 {
    to.days() - from.days()
}

/// 从 1970-01-01 起的天数（Howard Hinnant 算法）。
pub fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400) as u64;
    let m = m as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

pub fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    if m <= 2 {
        y += 1;
    }
    (y as i32, m, d)
}

pub fn is_leap_year(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if is_leap_year(y) {
                29
            } else {
                28
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_weekday() {
        let d = Day::new(2026, 12, 28);
        assert_eq!(d.key(), "2026-12-28");
        assert_eq!(Day::parse("2026-12-28"), Some(d));
        assert_eq!(Day::parse("2026-2-29"), None);
        assert_eq!(Day::parse("2026-12-28-x"), None);
        assert_eq!(d.weekday_sun0(), 1); // 周一
        assert_eq!(Day::new(1970, 1, 1).weekday_sun0(), 4); // 周四
        // 跨年加减
        assert_eq!(Day::new(2026, 12, 31).add_days(1), Day::new(2027, 1, 1));
        assert_eq!(Day::new(2026, 1, 1).add_days(-1), Day::new(2025, 12, 31));
        assert_eq!(days_between(Day::new(2026, 12, 28), Day::new(2027, 1, 2)), 5);
        assert_eq!(days_between(Day::new(2027, 1, 2), Day::new(2026, 12, 28)), -5);
        assert_eq!(d.local_min(9, 30), d.days() * 1440 + 570);
    }

    #[test]
    fn month_days() {
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2028, 2), 29);
        assert_eq!(days_in_month(2026, 4), 30);
    }
}
