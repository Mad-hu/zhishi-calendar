//! 列表分组查询：与 HTML 原型的列表分组 / 日历徽标 / 悬停气泡口径一致。

use crate::day::{days_between, Day};
use crate::model::{Event, EventKind, Repeat};
use crate::repeat::{next_date, occurs_on};

/// 当天未完成/未结束的事项（全部类型），用于日历徽标与悬停气泡。
pub fn open_items_on<'a>(events: &'a [Event], day: Day) -> Vec<&'a Event> {
    let key = day.key();
    events
        .iter()
        .filter(|ev| occurs_on(ev, day) && !(ev.is_todo() && ev.is_done_on(&key)))
        .collect()
}

/// 当天事项拆分为（未完成, 已完成待办）。
pub fn split_items_on<'a>(events: &'a [Event], day: Day) -> (Vec<&'a Event>, Vec<&'a Event>) {
    let key = day.key();
    let mut open = Vec::new();
    let mut done = Vec::new();
    for ev in events {
        if !occurs_on(ev, day) {
            continue;
        }
        if ev.is_todo() && ev.is_done_on(&key) {
            done.push(ev);
        } else {
            open.push(ev);
        }
    }
    (open, done)
}

/// 日历徽标数字：当天未完成事项数。
pub fn open_count(events: &[Event], day: Day) -> usize {
    open_items_on(events, day).len()
}

fn time_key(ev: &Event) -> &str {
    if ev.time.is_empty() { "00:00" } else { ev.time.as_str() }
}

fn is_actionable(ev: &Event) -> bool {
    ev.kind == EventKind::Todo || ev.kind == EventKind::Remind
}

#[derive(Clone, Debug)]
pub struct OverdueItem<'a> {
    pub ev: &'a Event,
    /// 逾期天数（正数）
    pub days: i64,
}

/// 已逾期：仅不重复的待办/提醒，日期早于今天；已完成的待办不算。
pub fn overdue<'a>(events: &'a [Event], today: Day) -> Vec<OverdueItem<'a>> {
    let mut rows = Vec::new();
    for ev in events {
        if !is_actionable(ev) || !matches!(ev.repeat, Repeat::None) {
            continue;
        }
        let Some(d) = Day::parse(&ev.date) else {
            continue;
        };
        let od = days_between(d, today);
        if od <= 0 {
            continue;
        }
        if ev.is_todo() && ev.is_done_on(&ev.date) {
            continue;
        }
        rows.push(OverdueItem { ev, days: od });
    }
    // 逾期最久的在前（与原型一致）
    rows.sort_by(|a, b| b.days.cmp(&a.days));
    rows
}

#[derive(Clone, Debug)]
pub struct UpItem<'a> {
    pub ev: &'a Event,
    pub date: Day,
    pub days: i64,
}

/// 即将到来：从明天起 `horizon` 天内（原型默认 30 天）的下一次待办/提醒。
pub fn upcoming<'a>(events: &'a [Event], today: Day, horizon: i64) -> Vec<UpItem<'a>> {
    let mut rows = Vec::new();
    let from = today.add_days(1);
    for ev in events {
        if !is_actionable(ev) {
            continue;
        }
        let Some(d) = next_date(ev, from) else {
            continue;
        };
        let dd = days_between(today, d);
        if dd > horizon {
            continue;
        }
        if ev.is_todo() && ev.is_done_on(&d.key()) {
            continue;
        }
        rows.push(UpItem { ev, date: d, days: dd });
    }
    rows.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| time_key(a.ev).cmp(time_key(b.ev))));
    rows
}

#[derive(Clone, Debug)]
pub struct AnnivItem<'a> {
    pub ev: &'a Event,
    pub date: Day,
    /// 距今天数（0 = 今天）
    pub days: i64,
}

/// 纪念日：各自的下一次（含今天），按临近排序。不重复且已过期的不显示（与原型一致）。
pub fn anniversaries<'a>(events: &'a [Event], today: Day) -> Vec<AnnivItem<'a>> {
    let mut rows = Vec::new();
    for ev in events {
        if ev.kind != EventKind::Anniv {
            continue;
        }
        let Some(d) = next_date(ev, today) else {
            continue;
        };
        rows.push(AnnivItem { ev, date: d, days: days_between(today, d) });
    }
    rows.sort_by(|a, b| a.days.cmp(&b.days));
    rows
}

/// 全部备忘：按日期倒序。
pub fn memos(events: &[Event]) -> Vec<&Event> {
    let mut rows: Vec<&Event> = events.iter().filter(|e| e.kind == EventKind::Memo).collect();
    rows.sort_by(|a, b| b.date.cmp(&a.date));
    rows
}

#[derive(Clone, Debug)]
pub struct DoneItem<'a> {
    pub ev: &'a Event,
    /// 完成的是哪一次出现（`YYYY-MM-DD`）
    pub key: String,
    pub ts: i64,
}

/// 「已完成」分组：
/// - 不重复待办：完成后长期保留（不再像原型最初那样次日消失），可随时恢复；
/// - 周期待办：只保留在 `[day_start_ms, day_end_ms)`（今天本地零点区间）勾选的按次记录。
/// 按完成时间倒序。
pub fn completed<'a>(events: &'a [Event], day_start_ms: i64, day_end_ms: i64) -> Vec<DoneItem<'a>> {
    let mut rows = Vec::new();
    for ev in events {
        if !ev.is_todo() || ev.done.is_empty() {
            continue;
        }
        if ev.is_repeating() {
            for (k, ts) in &ev.done {
                if *ts >= day_start_ms && *ts < day_end_ms {
                    rows.push(DoneItem { ev, key: k.clone(), ts: *ts });
                }
            }
        } else if let Some(ts) = ev.done.get(&ev.date) {
            rows.push(DoneItem { ev, key: ev.date.clone(), ts: *ts });
        }
    }
    rows.sort_by(|a, b| b.ts.cmp(&a.ts));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn ev(v: Value) -> Event {
        serde_json::from_value(v).unwrap()
    }

    fn base(id: &str, kind: &str, date: &str, repeat: Value) -> Value {
        json!({
            "id": id, "type": kind, "title": id, "cal": "solar", "date": date,
            "time": "", "remind": "popup", "repeat": repeat, "note": ""
        })
    }

    #[test]
    fn badge_and_open_items() {
        let today = Day::new(2026, 12, 28);
        let events = vec![
            ev(json!({"id":"t1","type":"todo","title":"交房租","date":"2026-12-28","time":"09:00","remind":"both","repeat":{"kind":"monthly","day":28}})),
            ev(base("t2", "todo", "2026-12-26", json!({"kind":"everyN","n":2}))),
            ev(json!({"id":"r1","type":"remind","title":"周会","date":"2026-12-28","time":"14:30","remind":"both","repeat":{"kind":"weekly","weekdays":[1]}})),
            ev(json!({"id":"m1","type":"memo","title":"书单","date":"2026-12-28","time":"","remind":"none","repeat":{"kind":"none"}})),
            ev(json!({"id":"a1","type":"anniv","title":"生日","date":"2026-12-28","time":"","remind":"none","repeat":{"kind":"yearly"}})),
            ev(json!({"id":"d1","type":"todo","title":"已完成的","date":"2026-12-28","time":"10:00","remind":"none","repeat":{"kind":"none"},"done":{"2026-12-28": 1000}})),
            ev(json!({"id":"d2","type":"todo","title":"昨天完成的","date":"2026-12-27","time":"10:00","remind":"none","repeat":{"kind":"none"},"done":{"2026-12-27": 1000}})),
        ];
        // 当天未完成：t1, t2, r1, m1, a1 = 5（d1 已完成排除；d2 不在今天）
        assert_eq!(open_count(&events, today), 5);
        let (open, done) = split_items_on(&events, today);
        assert_eq!(open.len(), 5);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].id, "d1");
    }

    #[test]
    fn groups() {
        let today = Day::new(2026, 12, 28);
        let events = vec![
            // 逾期不重复
            ev(base("o1", "todo", "2026-12-26", json!({"kind":"none"}))),
            ev(base("o2", "remind", "2026-12-27", json!({"kind":"none"}))),
            ev(base("o3", "todo", "2026-12-20", json!({"kind":"none"}))),
            // 已完成的逾期待办不显示
            ev(json!({"id":"o4","type":"todo","title":"o4","date":"2026-12-25","repeat":{"kind":"none"},"remind":"none","done":{"2026-12-25": 5}})),
            // 周期事项不进入逾期
            ev(base("o5", "todo", "2026-12-20", json!({"kind":"daily"}))),
            // 即将到来
            ev(base("u1", "todo", "2026-12-29", json!({"kind":"none"}))),
            ev(base("u2", "remind", "2027-01-05", json!({"kind":"none"}))),
            ev(base("u3", "todo", "2027-02-01", json!({"kind":"none"}))), // 超出 30 天
            // 未来待办已提前完成 → 即将到来不显示
            ev(json!({"id":"u4","type":"todo","title":"u4","date":"2026-12-30","repeat":{"kind":"none"},"remind":"none","done":{"2026-12-30": 5}})),
            // 纪念日
            ev(json!({"id":"a1","type":"anniv","title":"a1","date":"2026-12-30","remind":"none","repeat":{"kind":"yearly"}})),
            ev(json!({"id":"a2","type":"anniv","title":"a2","date":"2026-06-01","remind":"none","repeat":{"kind":"yearly"}})),
            // 备忘
            ev(base("m1", "memo", "2026-12-01", json!({"kind":"none"}))),
            ev(base("m2", "memo", "2026-12-20", json!({"kind":"none"}))),
            // 已完成
            ev(json!({"id":"c1","type":"todo","title":"c1","date":"2026-12-27","remind":"none","repeat":{"kind":"none"},"done":{"2026-12-27": 2000}})),
            ev(json!({"id":"c2","type":"todo","title":"c2","date":"2026-12-28","remind":"none","repeat":{"kind":"daily"},"done":{"2026-12-28": 3000}})),
            ev(json!({"id":"c3","type":"todo","title":"c3","date":"2026-12-27","remind":"none","repeat":{"kind":"daily"},"done":{"2026-12-27": 2500}})),
        ];
        let od = overdue(&events, today);
        let ids: Vec<&str> = od.iter().map(|x| x.ev.id.as_str()).collect();
        assert_eq!(ids, ["o3", "o1", "o2"]);
        assert_eq!(od[0].days, 8);
        assert_eq!(od[2].days, 1);

        // 即将到来（与原型一致：周期事项也取「下一次」，hourly 除外；超出 30 天 / 下次已提前完成的跳过）
        // o5(每天)、c2/c3(每天) 的下一次都是 12-29；u1 是 12-29；u2 是 2027-01-05；同一天按时间排序（均为全天，保持登记顺序）
        let up = upcoming(&events, today, 30);
        let ids: Vec<&str> = up.iter().map(|x| x.ev.id.as_str()).collect();
        assert_eq!(ids, ["o5", "u1", "c2", "c3", "u2"]);
        assert_eq!((up[0].date, up[0].days), (Day::new(2026, 12, 29), 1));
        assert_eq!((up[4].date, up[4].days), (Day::new(2027, 1, 5), 8));

        let an = anniversaries(&events, today);
        let ids: Vec<&str> = an.iter().map(|x| x.ev.id.as_str()).collect();
        assert_eq!(ids, ["a1", "a2"]);
        assert_eq!(an[0].days, 2);

        let mm = memos(&events);
        let ids: Vec<&str> = mm.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["m2", "m1"]);

        let dn = completed(&events, 2900, 4000);
        let ids: Vec<&str> = dn.iter().map(|x| x.ev.id.as_str()).collect();
        // 不重复待办完成后长期保留（o4 是 12-25 完成、u4 是提前完成），周期待办只留今天区间内勾选的（c2）
        assert_eq!(ids, ["c2", "c1", "o4", "u4"]);
        // 昨天完成的周期待办不出现
        assert!(!ids.contains(&"c3"));
    }
}
