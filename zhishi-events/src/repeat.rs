//! 周期判定与下一次出现日期。规则与 HTML 原型一致，并包含审计补充的农历边界：
//! - 公历每月 31 号在无 31 天的月份顺延到月末；
//! - 公历每年 2 月 29 日在非闰年按 2 月 28 日；
//! - 农历每年/每月忽略闰月（不重复触发）；
//! - 农历「三十」在只有 29 天的小月按廿九触发。

use crate::day::{days_in_month, Day};
use crate::lunar::solar_to_lunar;
use crate::model::{Cal, Event, Repeat};

/// 该事件在 `day` 是否发生（含起止边界：开始日期之前不发生）。
pub fn occurs_on(ev: &Event, day: Day) -> bool {
    if matches!(ev.repeat, Repeat::None) {
        return day.key() == ev.date;
    }
    let Some(anchor) = Day::parse(&ev.date) else {
        return false;
    };
    let diff = day.days() - anchor.days();
    if diff < 0 {
        return false;
    }
    match &ev.repeat {
        Repeat::None => false,
        Repeat::Daily => true,
        // n 为 0 时回退为 2 天（与原型 `r.n || 2` 一致）
        Repeat::EveryN { n } => {
            let step = if *n == 0 { 2 } else { (*n).max(1) };
            diff % step as i64 == 0
        }
        Repeat::Weekly { weekdays } => weekdays.contains(&day.weekday_sun0()),
        Repeat::Monthly { day: rule_day } => {
            if ev.cal == Cal::Lunar {
                let l = solar_to_lunar(day);
                if l.is_leap {
                    return false;
                }
                let target = ev.lunar_ld().min(l.month_days);
                l.day == target
            } else {
                let target = rule_day.unwrap_or(anchor.d).min(days_in_month(day.y, day.m));
                day.d == target
            }
        }
        Repeat::Yearly => {
            if ev.cal == Cal::Lunar {
                let l = solar_to_lunar(day);
                if l.is_leap || l.month != ev.lunar_lm() {
                    return false;
                }
                l.day == ev.lunar_ld().min(l.month_days)
            } else if anchor.m == 2 && anchor.d == 29 {
                let leap = (day.y % 4 == 0 && day.y % 100 != 0) || day.y % 400 == 0;
                day.m == 2 && day.d == if leap { 29 } else { 28 }
            } else {
                day.m == anchor.m && day.d == anchor.d
            }
        }
        Repeat::Hourly { .. } => true,
    }
}

/// 从 `from`（含）起下一次出现的日期；每小时周期没有「日期」概念，返回 None。
/// 扫描上限 420 天（农历年最长约 385 天，足够覆盖到下一次同月日）。
pub fn next_date(ev: &Event, from: Day) -> Option<Day> {
    if matches!(ev.repeat, Repeat::Hourly { .. }) {
        return None;
    }
    for i in 0..420 {
        let d = from.add_days(i);
        if occurs_on(ev, d) {
            return Some(d);
        }
    }
    None
}

/// 从 `from`（含）起下一次农历 `lm` 月 `ld` 日（忽略闰月；小月按月末）；最多扫描 800 天。
pub fn lunar_next(from: Day, lm: u32, ld: u32) -> Option<Day> {
    for i in 0..800 {
        let d = from.add_days(i);
        let l = solar_to_lunar(d);
        if !l.is_leap && l.month == lm && l.day == ld.min(l.month_days) {
            return Some(d);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn ev(v: Value) -> Event {
        serde_json::from_value(v).unwrap()
    }

    fn raw(id: &str, date: &str, repeat: Value) -> Value {
        json!({
            "id": id, "type": "todo", "title": id, "cal": "solar", "date": date,
            "time": "09:00", "remind": "popup", "repeat": repeat, "note": ""
        })
    }

    #[test]
    fn none_only_on_date() {
        let e = ev(raw("a", "2026-12-28", json!({"kind":"none"})));
        assert!(occurs_on(&e, Day::new(2026, 12, 28)));
        assert!(!occurs_on(&e, Day::new(2026, 12, 27)));
        assert!(!occurs_on(&e, Day::new(2026, 12, 29)));
    }

    #[test]
    fn daily_everyn_weekly() {
        let e = ev(raw("a", "2026-12-28", json!({"kind":"daily"})));
        assert!(!occurs_on(&e, Day::new(2026, 12, 27)));
        assert!(occurs_on(&e, Day::new(2026, 12, 28)));
        assert!(occurs_on(&e, Day::new(2027, 3, 1)));

        let e = ev(raw("b", "2026-12-28", json!({"kind":"everyN","n":2})));
        assert!(!occurs_on(&e, Day::new(2026, 12, 27)));
        assert!(occurs_on(&e, Day::new(2026, 12, 28)));
        assert!(!occurs_on(&e, Day::new(2026, 12, 29)));
        assert!(occurs_on(&e, Day::new(2026, 12, 30)));
        // n 为 0 时回退为 2 天
        let e = ev(raw("c", "2026-12-28", json!({"kind":"everyN","n":0})));
        assert!(occurs_on(&e, Day::new(2026, 12, 30)));
        assert!(!occurs_on(&e, Day::new(2026, 12, 29)));

        // 2026-12-28 是周一；每周一、三
        let e = ev(raw("d", "2026-12-28", json!({"kind":"weekly","weekdays":[1,3]})));
        assert!(occurs_on(&e, Day::new(2026, 12, 28)));
        assert!(!occurs_on(&e, Day::new(2026, 12, 29)));
        assert!(occurs_on(&e, Day::new(2026, 12, 30)));
        assert_eq!(next_date(&e, Day::new(2026, 12, 29)), Some(Day::new(2026, 12, 30)));
    }

    #[test]
    fn solar_monthly_31_falls_back_to_month_end() {
        let e = ev(raw("a", "2026-01-31", json!({"kind":"monthly","day":31})));
        assert!(occurs_on(&e, Day::new(2026, 1, 31)));
        assert!(occurs_on(&e, Day::new(2026, 2, 28)));
        assert!(!occurs_on(&e, Day::new(2026, 2, 27)));
        assert!(occurs_on(&e, Day::new(2026, 3, 31)));
        assert!(!occurs_on(&e, Day::new(2026, 3, 30)));
        assert!(occurs_on(&e, Day::new(2026, 4, 30)));
        assert!(occurs_on(&e, Day::new(2028, 2, 29)));
        assert!(!occurs_on(&e, Day::new(2028, 2, 28)));
        // 没有显式 day 时取锚点日
        let e2 = ev(raw("b", "2026-01-15", json!({"kind":"monthly"})));
        assert!(occurs_on(&e2, Day::new(2026, 2, 15)));
        assert_eq!(next_date(&e, Day::new(2026, 2, 1)), Some(Day::new(2026, 2, 28)));
    }

    #[test]
    fn solar_yearly_feb29() {
        let e = ev(raw("a", "2024-02-29", json!({"kind":"yearly"})));
        assert!(occurs_on(&e, Day::new(2024, 2, 29)));
        assert!(occurs_on(&e, Day::new(2025, 2, 28)));
        assert!(!occurs_on(&e, Day::new(2025, 3, 1)));
        assert!(occurs_on(&e, Day::new(2027, 2, 28)));
        assert!(occurs_on(&e, Day::new(2028, 2, 29)));
        assert!(!occurs_on(&e, Day::new(2028, 2, 28)));
        assert_eq!(next_date(&e, Day::new(2028, 3, 1)), Some(Day::new(2029, 2, 28)));

        let e = ev(raw("b", "2026-12-28", json!({"kind":"yearly"})));
        assert!(occurs_on(&e, Day::new(2027, 12, 28)));
        assert!(!occurs_on(&e, Day::new(2027, 12, 27)));
        assert!(!occurs_on(&e, Day::new(2026, 12, 27)));
    }

    #[test]
    fn lunar_yearly_skips_leap_month() {
        let mut v = raw("a", "2025-06-25", json!({"kind":"yearly"}));
        v["cal"] = json!("lunar");
        v["lm"] = json!(6);
        v["ld"] = json!(1);
        let e = ev(v);
        // 2025-06-25 = 六月初一（正常月）→ 触发
        assert!(occurs_on(&e, Day::new(2025, 6, 25)));
        // 2025-07-25 = 闰六月初一 → 不应触发
        assert!(!occurs_on(&e, Day::new(2025, 7, 25)));
        // 下一次是 2026 年的六月初一（非闰月）
        let n = next_date(&e, Day::new(2025, 6, 26)).expect("next lunar birthday");
        let l = solar_to_lunar(n);
        assert_eq!((l.month, l.day, l.is_leap), (6, 1, false));
        assert!(n > Day::new(2025, 7, 25));
        // 锚点之前不发生
        assert!(!occurs_on(&e, Day::new(2025, 6, 24)));
    }

    #[test]
    fn lunar_monthly_day30_falls_back_on_short_month() {
        let mut v = raw("a", "2026-01-01", json!({"kind":"monthly"}));
        v["cal"] = json!("lunar");
        v["ld"] = json!(30);
        let e = ev(v);
        // 找一个腊月只有 29 天的年份，验证腊月廿九触发
        let mut checked_short = false;
        let mut d = Day::new(2026, 1, 1);
        for _ in 0..1500 {
            let l = solar_to_lunar(d);
            if l.month == 12 && !l.is_leap && l.month_days == 29 {
                if l.day == 29 {
                    assert!(occurs_on(&e, d), "腊月廿九应触发: {}", d.key());
                    checked_short = true;
                }
                if l.day == 28 {
                    assert!(!occurs_on(&e, d), "腊月廿八不应触发: {}", d.key());
                }
            }
            d = d.add_days(1);
        }
        assert!(checked_short, "测试区间内应找到 29 天的腊月");
        // 农历每月：闰月不重复触发（2025 闰六月的任意一天都不触发）
        let mut v = raw("b", "2025-01-01", json!({"kind":"monthly"}));
        v["cal"] = json!("lunar");
        v["ld"] = json!(1);
        let e2 = ev(v);
        assert!(!occurs_on(&e2, Day::new(2025, 7, 25))); // 闰六月初一
        assert!(occurs_on(&e2, Day::new(2025, 6, 25))); // 六月初一
    }

    #[test]
    fn lunar_yearly_day30_falls_back_and_next_lunar() {
        // 找 2026..2028 里腊月为 29 天的年份
        let mut short_day: Option<Day> = None;
        let mut d = Day::new(2026, 1, 1);
        while d < Day::new(2029, 1, 1) {
            let l = solar_to_lunar(d);
            if l.month == 12 && !l.is_leap && l.month_days == 29 && l.day == 29 {
                short_day = Some(d);
                break;
            }
            d = d.add_days(1);
        }
        let short_day = short_day.expect("应存在腊月 29 天的年份");
        let mut v = raw("a", "2026-01-01", json!({"kind":"yearly"}));
        v["cal"] = json!("lunar");
        v["lm"] = json!(12);
        v["ld"] = json!(30);
        let e = ev(v);
        assert!(occurs_on(&e, short_day), "小月应顺延廿九触发: {}", short_day.key());

        let n = lunar_next(Day::new(2025, 7, 1), 6, 1).unwrap();
        let l = solar_to_lunar(n);
        assert_eq!((l.month, l.day, l.is_leap), (6, 1, false));
        assert!(n > Day::new(2025, 7, 25));
        let n30 = lunar_next(Day::new(2026, 1, 1), 12, 30).unwrap();
        let l30 = solar_to_lunar(n30);
        assert_eq!(l30.month, 12);
        assert_eq!(l30.day, 30.min(l30.month_days));
        assert!(!l30.is_leap);
    }

    #[test]
    fn hourly_always_occurs_after_anchor() {
        let e = ev(raw("a", "2026-12-28", json!({"kind":"hourly","minute":0,"from":7,"to":23})));
        assert!(!occurs_on(&e, Day::new(2026, 12, 27)));
        assert!(occurs_on(&e, Day::new(2026, 12, 28)));
        assert!(occurs_on(&e, Day::new(2027, 1, 5)));
        assert_eq!(next_date(&e, Day::new(2026, 12, 28)), None);
    }
}
