//! 农历换算：复用 `tyme4rs`（与宿主农历口径一致）。

use tyme4rs::tyme::solar::SolarDay;

use crate::day::Day;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LunarDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub is_leap: bool,
    /// 该农历月的天数（29 或 30）。
    pub month_days: u32,
}

pub fn solar_to_lunar(d: Day) -> LunarDate {
    let l = SolarDay::from_ymd(d.y as isize, d.m as usize, d.d as usize).get_lunar_day();
    LunarDate {
        year: l.get_year() as i32,
        month: l.get_month().abs() as u32,
        day: l.get_day() as u32,
        is_leap: l.get_lunar_month().is_leap(),
        month_days: l.get_lunar_month().get_day_count() as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_lunar_dates() {
        // 2026 春节 = 正月初一
        let l = solar_to_lunar(Day::new(2026, 2, 17));
        assert_eq!((l.month, l.day, l.is_leap), (1, 1, false));
        assert!(l.month_days == 29 || l.month_days == 30);
        // 2025 闰六月初一
        let l = solar_to_lunar(Day::new(2025, 7, 25));
        assert_eq!((l.month, l.day, l.is_leap), (6, 1, true));
        // 2025 六月初一（非闰）
        let l = solar_to_lunar(Day::new(2025, 6, 25));
        assert_eq!((l.month, l.day, l.is_leap), (6, 1, false));
    }
}
