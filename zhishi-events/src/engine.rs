//! 提醒调度引擎：由宿主定时（每秒）调用 `tick`，返回本刻应触发的提醒与整点报时。
//!
//! 规则（与规划一致，原型未覆盖的部分在此落地）：
//! - 定时事项 / 全天事项（按 `defaultTime`）在到点分钟触发；每小时事项在 `from..=to` 的每小时第 `minute` 分触发；
//! - 迟到 ≤ 5 分钟仍补响（含跨零点：会检查昨天的发生日），更早的静默跳过（视为已错过）；
//! - 同一「出现 × 时段」只触发一次（`fired` 去重，按日期清理旧键，不会无限增长）；
//! - 已勾选完成（当天键）的待办不触发；不提醒（`Remind::None`）的事项只记录不触发；
//! - 稍后提醒（`snooze`）到点后以原 key 重新触发，重复稍后按最后一次为准；
//! - 整点报时：`chime.on` 且当前小时在 `[from, to]`（含）内、分钟 == `chime.minute` 时整点触发一次。
//! - 本引擎只产出「应触发什么」，多个到期项由宿主合并成一个弹窗（只响一次声）。

use std::collections::HashSet;

use crate::day::Day;
use crate::model::{parse_hhmm, Repeat, StoreFile};
use crate::repeat::occurs_on;

/// 迟到补响窗口（分钟，含边界）。
pub const CATCHUP_MIN: i64 = 5;

fn slot_key(day: Day, event_id: &str, slot: &str) -> String {
    format!("{}|{}|{}", day.key(), event_id, slot)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DueItem {
    pub event_id: String,
    /// 在 `StoreFile.events` 中的下标（宿主渲染名称/类型用）
    pub event_index: usize,
    /// 这次提醒对应的发生日
    pub day: Day,
    /// 唯一键：`日期|事件id|时段`（时段 `t` = 当天一次；`h07` = 7 点档）
    pub key: String,
    /// 原定触发时刻（自 1970-01-01 起的本地分钟数）
    pub trigger_min: i64,
    /// 是否需要出声（`sound` / `both`）
    pub sound: bool,
    /// 是否由稍后提醒重新触发
    pub from_snooze: bool,
}

#[derive(Clone, Debug, Default)]
pub struct TickResult {
    pub due: Vec<DueItem>,
    /// 整点报时是否到点
    pub chime: bool,
}

#[derive(Clone, Debug)]
struct Snooze {
    event_id: String,
    day: Day,
    key: String,
    until_min: i64,
    sound: bool,
}

#[derive(Default)]
pub struct Engine {
    fired: HashSet<String>,
    chimes: HashSet<String>,
    snoozes: Vec<Snooze>,
    last_day: Option<Day>,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    /// 宿主每秒调用一次即可（同一分钟内多次调用不会重复触发）。
    pub fn tick(&mut self, store: &StoreFile, today: Day, h: u32, m: u32) -> TickResult {
        let now_min = today.local_min(h.min(23), m.min(59));
        self.prune(today);

        let mut due: Vec<DueItem> = Vec::new();
        let default_hm = store.default_time_hm();
        let yesterday = today.add_days(-1);

        for (idx, ev) in store.events.iter().enumerate() {
            if !ev.remind.alerts() {
                continue;
            }
            let sound = ev.remind.rings();
            // 检查「昨天 + 今天」两个发生日以覆盖跨零点的 5 分钟补响
            for occ_day in [yesterday, today] {
                if !occurs_on(ev, occ_day) {
                    continue;
                }
                if ev.is_todo() && ev.is_done_on(&occ_day.key()) {
                    continue;
                }
                match &ev.repeat {
                    Repeat::Hourly { minute, from, to } => {
                        let mm = (*minute).min(59);
                        let start = (*from).min(23);
                        let end = (*to).clamp(1, 24).min(23);
                        if end < start {
                            continue;
                        }
                        for hh in start..=end {
                            let trig = occ_day.local_min(hh, mm);
                            if trig <= now_min && trig >= now_min - CATCHUP_MIN {
                                push_due(&mut due, &mut self.fired, idx, ev.id.as_str(), occ_day, hh, "h", mm, sound);
                            }
                        }
                    }
                    _ => {
                        let (th, tm) = if ev.time.trim().is_empty() {
                            default_hm
                        } else {
                            parse_hhmm(&ev.time).unwrap_or(default_hm)
                        };
                        let trig = occ_day.local_min(th, tm);
                        if trig <= now_min && trig >= now_min - CATCHUP_MIN {
                            let slot = "t";
                            let key = slot_key(occ_day, ev.id.as_str(), slot);
                            if self.fired.insert(key.clone()) {
                                due.push(DueItem {
                                    event_id: ev.id.clone(),
                                    event_index: idx,
                                    day: occ_day,
                                    key,
                                    trigger_min: trig,
                                    sound,
                                    from_snooze: false,
                                });
                            }
                        }
                    }
                }
            }
        }

        // 稍后提醒到期
        let mut keep = Vec::new();
        for sn in self.snoozes.drain(..) {
            if sn.until_min > now_min {
                keep.push(sn);
                continue;
            }
            let Some((idx, ev)) = store.events.iter().enumerate().find(|(_, e)| e.id == sn.event_id) else {
                continue;
            };
            if ev.is_todo() && ev.is_done_on(&sn.day.key()) {
                continue;
            }
            due.push(DueItem {
                event_id: ev.id.clone(),
                event_index: idx,
                day: sn.day,
                key: sn.key.clone(),
                trigger_min: sn.until_min,
                sound: sn.sound,
                from_snooze: true,
            });
        }
        self.snoozes = keep;

        due.sort_by(|a, b| a.trigger_min.cmp(&b.trigger_min).then(a.event_index.cmp(&b.event_index)));

        // 整点报时（按小时去重）
        let mut chime = false;
        let c = &store.chime;
        let start = c.from.min(23);
        let end = c.to.min(23);
        if c.on && h <= 23 && h >= start && h <= end && m == c.minute.min(59) {
            if self.chimes.insert(format!("{}|{:02}", today.key(), h)) {
                chime = true;
            }
        }

        TickResult { due, chime }
    }

    /// 把某个到期项推迟 `minutes` 分钟后再次提醒。
    pub fn snooze(&mut self, item: &DueItem, now_min: i64, minutes: i64) {
        self.snoozes.push(Snooze {
            event_id: item.event_id.clone(),
            day: item.day,
            key: item.key.clone(),
            until_min: now_min + minutes.max(1),
            sound: item.sound,
        });
    }

    /// 当前是否有等待中的稍后提醒（宿主可据此保持托盘/唤醒）。
    pub fn has_pending_snooze(&self) -> bool {
        !self.snoozes.is_empty()
    }

    fn prune(&mut self, today: Day) {
        if self.last_day == Some(today) {
            return;
        }
        self.last_day = Some(today);
        // 键以 `YYYY-MM-DD|` 开头，按日期前缀清理前天及更早的记录
        let cutoff = today.add_days(-2).key();
        self.fired.retain(|k| k.as_str() >= cutoff.as_str());
        self.chimes.retain(|k| k.as_str() >= cutoff.as_str());
    }
}

#[allow(clippy::too_many_arguments)]
fn push_due(
    due: &mut Vec<DueItem>,
    fired: &mut HashSet<String>,
    idx: usize,
    event_id: &str,
    occ_day: Day,
    hh: u32,
    slot_prefix: &str,
    mm: u32,
    sound: bool,
) {
    let slot = format!("{slot_prefix}{hh:02}");
    let key = slot_key(occ_day, event_id, &slot);
    if fired.insert(key.clone()) {
        due.push(DueItem {
            event_id: event_id.to_string(),
            event_index: idx,
            day: occ_day,
            key,
            trigger_min: occ_day.local_min(hh, mm),
            sound,
            from_snooze: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Chime, Remind};
    use serde_json::{Value, json};

    fn ev(v: Value) -> crate::model::Event {
        serde_json::from_value(v).unwrap()
    }

    fn store(events: Vec<Value>, default_time: &str) -> StoreFile {
        StoreFile {
            v: 1,
            chime: Chime { on: false, ..Chime::default() },
            default_time: default_time.to_string(),
            events: events.into_iter().map(ev).collect(),
        }
    }

    fn reminder(id: &str, date: &str, time: &str, remind: &str, repeat: Value) -> Value {
        json!({
            "id": id, "type": "remind", "title": id, "cal": "solar", "date": date,
            "time": time, "remind": remind, "repeat": repeat, "note": ""
        })
    }

    #[test]
    fn fires_once_with_5min_catchup() {
        let st = store(vec![reminder("r1", "2026-12-28", "09:00", "popup", json!({"kind":"none"}))], "09:00");
        let day = Day::new(2026, 12, 28);

        let mut e = Engine::new();
        assert!(e.tick(&st, day, 8, 59).due.is_empty());
        let r = e.tick(&st, day, 9, 0);
        assert_eq!(r.due.len(), 1);
        assert_eq!(r.due[0].event_id, "r1");
        assert!(!r.due[0].sound);
        assert!(!r.due[0].from_snooze);
        // 同一分钟 / 之后不重复
        assert!(e.tick(&st, day, 9, 0).due.is_empty());
        assert!(e.tick(&st, day, 9, 2).due.is_empty());

        // 迟到 5 分钟（含）补响
        let mut e2 = Engine::new();
        assert_eq!(e2.tick(&st, day, 9, 5).due.len(), 1);
        // 迟到 6 分钟 → 错过
        let mut e3 = Engine::new();
        assert!(e3.tick(&st, day, 9, 6).due.is_empty());
        // 更晚也不会突然补响
        assert!(e3.tick(&st, day, 9, 7).due.is_empty());
    }

    #[test]
    fn all_day_uses_default_time_and_skip_rules() {
        // 全天 + 弹窗+响铃
        let st = store(
            vec![
                json!({"id":"a1","type":"todo","title":"全天待办","date":"2026-12-28","time":"","remind":"both","repeat":{"kind":"none"}}),
                // 不提醒 → 永不触发
                json!({"id":"n1","type":"memo","title":"纯记录","date":"2026-12-28","time":"09:00","remind":"none","repeat":{"kind":"none"}}),
                // 今天已完成的待办 → 不触发
                json!({"id":"d1","type":"todo","title":"已完成","date":"2026-12-28","time":"09:00","remind":"popup","repeat":{"kind":"none"},"done":{"2026-12-28": 123}}),
            ],
            "09:00",
        );
        let day = Day::new(2026, 12, 28);
        let mut e = Engine::new();
        assert!(e.tick(&st, day, 8, 59).due.is_empty());
        let r = e.tick(&st, day, 9, 0);
        assert_eq!(r.due.len(), 1);
        assert_eq!(r.due[0].event_id, "a1");
        assert!(r.due[0].sound);
    }

    #[test]
    fn repeating_event_only_fires_current_occurrence() {
        // 每天都发生，但只应触发今天的 1 次
        let st = store(vec![reminder("r1", "2026-01-01", "09:00", "popup", json!({"kind":"daily"}))], "09:00");
        let day = Day::new(2026, 12, 28);
        let mut e = Engine::new();
        let r = e.tick(&st, day, 9, 0);
        assert_eq!(r.due.len(), 1);
        assert_eq!(r.due[0].day, day);
    }

    #[test]
    fn hourly_range_is_inclusive() {
        // 每天 07:15 ~ 09:15 每小时一次
        let st = store(
            vec![reminder(
                "h1",
                "2026-12-27",
                "",
                "popup",
                json!({"kind":"hourly","minute":15,"from":7,"to":9}),
            )],
            "09:00",
        );
        let day = Day::new(2026, 12, 28);
        let mut e = Engine::new();
        assert!(e.tick(&st, day, 6, 15).due.is_empty());
        let r = e.tick(&st, day, 7, 15);
        assert_eq!(r.due.len(), 1);
        assert_eq!(r.due[0].key, "2026-12-28|h1|h07");
        assert_eq!(e.tick(&st, day, 7, 15).due.len(), 0);
        assert_eq!(e.tick(&st, day, 8, 15).due.len(), 1);
        let r = e.tick(&st, day, 9, 15);
        assert_eq!(r.due.len(), 1);
        assert_eq!(r.due[0].key, "2026-12-28|h1|h09");
        assert!(e.tick(&st, day, 10, 15).due.is_empty());

        // to=24 表示到 23 时止（含 23 时）
        let st24 = store(
            vec![reminder(
                "h2",
                "2026-12-27",
                "",
                "popup",
                json!({"kind":"hourly","minute":0,"from":0,"to":24}),
            )],
            "09:00",
        );
        let mut e = Engine::new();
        assert_eq!(e.tick(&st24, day, 0, 0).due.len(), 1);
        assert_eq!(e.tick(&st24, day, 23, 0).due.len(), 1);
        assert!(e.tick(&st24, day, 0, 1).due.is_empty());
    }

    #[test]
    fn midnight_catchup_checks_yesterday_occurrence() {
        // 每天 23:58 提醒，00:01 才启动 → 仍补响昨天那一轮
        let st = store(vec![reminder("r1", "2026-01-01", "23:58", "popup", json!({"kind":"daily"}))], "09:00");
        let mut e = Engine::new();
        let r = e.tick(&st, Day::new(2026, 12, 29), 0, 1);
        assert_eq!(r.due.len(), 1);
        assert_eq!(r.due[0].day, Day::new(2026, 12, 28));
        assert_eq!(r.due[0].key, "2026-12-28|r1|t");
    }

    #[test]
    fn snooze_refires_and_respects_completion() {
        let st = store(vec![reminder("r1", "2026-12-28", "09:00", "both", json!({"kind":"none"}))], "09:00");
        let day = Day::new(2026, 12, 28);
        let mut e = Engine::new();
        let r = e.tick(&st, day, 9, 0);
        assert_eq!(r.due.len(), 1);
        let item = r.due[0].clone();
        e.snooze(&item, day.local_min(9, 0), 10);
        assert!(e.has_pending_snooze());
        assert!(e.tick(&st, day, 9, 5).due.is_empty());
        let r = e.tick(&st, day, 9, 10);
        assert_eq!(r.due.len(), 1);
        assert!(r.due[0].from_snooze);
        assert_eq!(r.due[0].key, item.key);
        assert!(r.due[0].sound);
        assert!(!e.has_pending_snooze());
        assert!(e.tick(&st, day, 9, 11).due.is_empty());

        // 稍后期间把待办勾完成 → 到期不再提醒
        let mut st2 = st.clone();
        st2.events[0].kind = crate::model::EventKind::Todo;
        let mut e = Engine::new();
        let r = e.tick(&st2, day, 9, 0);
        let item = r.due[0].clone();
        e.snooze(&item, day.local_min(9, 0), 5);
        st2.events[0].done.insert(day.key(), 1);
        assert!(e.tick(&st2, day, 9, 5).due.is_empty());
        assert!(!e.has_pending_snooze());
    }

    #[test]
    fn chime_hours_and_once_per_hour() {
        let mut st = store(vec![], "09:00");
        st.chime = Chime { on: true, from: 7, to: 23, minute: 0, sound: "chime".into() };
        let day = Day::new(2026, 12, 28);
        let mut e = Engine::new();
        assert!(!e.tick(&st, day, 6, 0).chime);
        assert!(e.tick(&st, day, 7, 0).chime);
        assert!(!e.tick(&st, day, 7, 0).chime);
        assert!(!e.tick(&st, day, 7, 1).chime);
        assert!(e.tick(&st, day, 23, 0).chime);
        assert!(!e.tick(&st, day, 0, 0).chime);

        // to=24 覆盖 23 时；关闭后不响
        st.chime.to = 24;
        assert!(!e.tick(&st, day, 23, 0).chime); // 本小时已响过
        st.chime.on = false;
        assert!(!e.tick(&st, day, 22, 0).chime);

        // minute 可配置
        st.chime = Chime { on: true, from: 0, to: 24, minute: 30, sound: "bell".into() };
        let mut e2 = Engine::new();
        assert!(!e2.tick(&st, day, 7, 0).chime);
        assert!(e2.tick(&st, day, 7, 30).chime);
    }

    #[test]
    fn reminder_remind_none_never_fires() {
        let st = store(vec![reminder("r1", "2026-12-28", "09:00", "none", json!({"kind":"none"}))], "09:00");
        let day = Day::new(2026, 12, 28);
        let mut e = Engine::new();
        assert!(e.tick(&st, day, 9, 0).due.is_empty());
        assert!(!Remind::None.alerts());
    }
}
