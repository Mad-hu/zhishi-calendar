//! 数据模型与持久化：字段与 HTML 原型 `localStorage['mdcal.ev.v1']` 的 JSON 结构一致，
//! 方便用原型产出的数据直接联调；落盘为数据目录根下的 `notes.json`
//! （便携/安装版在 `<程序目录>\data\notes.json`，可手动或配合 skills 由 AI 工具直接编辑）。

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// 解析 `HH:MM`（宽松，允许 `9:05`）；非法返回 None。
pub fn parse_hhmm(s: &str) -> Option<(u32, u32)> {
    let mut it = s.trim().split(':');
    let h: u32 = it.next()?.parse().ok()?;
    let m: u32 = it.next()?.parse().ok()?;
    if it.next().is_some() || h > 23 || m > 59 {
        return None;
    }
    Some((h, m))
}

/// 文件指纹（修改时间纳秒 + 长度），用于检测外部工具 / 手动修改。
pub fn file_sig(path: &Path) -> Option<(u128, u64)> {
    let md = std::fs::metadata(path).ok()?;
    let mtime = md.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some((mtime, md.len()))
}

// ---------------------------------------------------------------------------
// 枚举
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Cal {
    #[default]
    Solar,
    Lunar,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default, Hash)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    #[default]
    Todo,
    Remind,
    Anniv,
    Memo,
}

impl EventKind {
    pub fn label(self) -> &'static str {
        match self {
            EventKind::Todo => "待办",
            EventKind::Remind => "提醒",
            EventKind::Anniv => "纪念日",
            EventKind::Memo => "备忘",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Remind {
    #[default]
    None,
    Popup,
    Sound,
    Both,
}

impl Remind {
    /// 是否需要提醒（弹窗或响铃）。
    pub fn alerts(self) -> bool {
        !matches!(self, Remind::None)
    }
    /// 是否需要出声。
    pub fn rings(self) -> bool {
        matches!(self, Remind::Sound | Remind::Both)
    }
}

fn default_every_n() -> u32 {
    2
}
fn default_hour_from() -> u32 {
    7
}
fn default_hour_to() -> u32 {
    23
}

/// 周期规则。序列化为 `{"kind": "...", ...}`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Repeat {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "daily")]
    Daily,
    #[serde(rename = "everyN")]
    EveryN {
        #[serde(default = "default_every_n")]
        n: u32,
    },
    #[serde(rename = "weekly")]
    Weekly {
        #[serde(default)]
        weekdays: Vec<u32>,
    },
    #[serde(rename = "monthly")]
    Monthly {
        /// 公历：每月第几天（1..=31）；农历月重复不使用该字段（用 `ld`）。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        day: Option<u32>,
    },
    #[serde(rename = "yearly")]
    Yearly,
    #[serde(rename = "hourly")]
    Hourly {
        #[serde(default)]
        minute: u32,
        #[serde(default = "default_hour_from")]
        from: u32,
        #[serde(default = "default_hour_to")]
        to: u32,
    },
}

impl Default for Repeat {
    fn default() -> Self {
        Repeat::None
    }
}

// ---------------------------------------------------------------------------
// 事件
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: EventKind,
    pub title: String,
    #[serde(default)]
    pub cal: Cal,
    /// 公历锚点日期 `YYYY-MM-DD`；农历事件这里存「下一次（或创建时）对应的公历日」。
    pub date: String,
    /// 农历月（1..=12），仅 `cal == Lunar` 时有意义。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lm: Option<u32>,
    /// 农历日（1..=30），仅 `cal == Lunar` 时有意义。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ld: Option<u32>,
    /// 提醒时刻 `HH:MM`；空串 = 全天（按 defaultTime 提醒）。
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub remind: Remind,
    #[serde(default)]
    pub repeat: Repeat,
    #[serde(default)]
    pub note: String,
    /// 待办按次完成记录：出现日期键 `YYYY-MM-DD` → 完成时间戳（Unix 毫秒）。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub done: BTreeMap<String, i64>,
}

impl Event {
    pub fn is_todo(&self) -> bool {
        self.kind == EventKind::Todo
    }

    pub fn is_repeating(&self) -> bool {
        !matches!(self.repeat, Repeat::None)
    }

    /// 某个出现日期（`YYYY-MM-DD`）是否已勾选完成。
    pub fn is_done_on(&self, key: &str) -> bool {
        self.done.contains_key(key)
    }

    pub fn time_hm(&self) -> Option<(u32, u32)> {
        parse_hhmm(&self.time)
    }

    pub fn lunar_lm(&self) -> u32 {
        self.lm.unwrap_or(1).clamp(1, 12)
    }

    pub fn lunar_ld(&self) -> u32 {
        self.ld.unwrap_or(1).clamp(1, 30)
    }
}

// ---------------------------------------------------------------------------
// 设置 / 文件
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Chime {
    pub on: bool,
    /// 起始小时（0..=23，含）
    pub from: u32,
    /// 结束小时（1..=24，含；24 等价于 23 时）
    pub to: u32,
    /// 每小时第几分钟（0..=59）
    pub minute: u32,
    /// 音色：`chime` 叮咚 / `bell` 钟声 / `wood` 木鱼
    pub sound: String,
}

impl Chime {
    /// 规范外部手改的取值范围（只收敛数值与枚举，不丢任何事项）。
    pub fn normalize(&mut self) {
        self.from = self.from.min(23);
        self.to = self.to.clamp(1, 24);
        if self.to <= self.from {
            self.to = (self.from + 1).min(24);
        }
        self.minute = self.minute.min(59);
        if !matches!(self.sound.as_str(), "chime" | "bell" | "wood") {
            self.sound = "chime".to_string();
        }
    }
}

impl Default for Chime {
    fn default() -> Self {
        Self {
            on: true,
            from: 7,
            to: 23,
            minute: 0,
            sound: "chime".to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StoreFile {
    pub v: u32,
    pub chime: Chime,
    /// 全天事项的默认提醒时刻 `HH:MM`
    pub default_time: String,
    pub events: Vec<Event>,
}

impl Default for StoreFile {
    fn default() -> Self {
        Self {
            v: 1,
            chime: Chime::default(),
            default_time: "09:00".to_string(),
            events: Vec::new(),
        }
    }
}

impl StoreFile {
    pub fn default_time_hm(&self) -> (u32, u32) {
        parse_hhmm(&self.default_time).unwrap_or((9, 0))
    }

    /// 解析数据文件文本（容忍 UTF-8 BOM；版本不符视为无效）。
    pub fn parse_store(text: &str) -> Option<Self> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut s = serde_json::from_str::<StoreFile>(text).ok().filter(|s| s.v == 1)?;
        s.chime.normalize();
        if parse_hhmm(&s.default_time).is_none() {
            s.default_time = "09:00".to_string();
        }
        Some(s)
    }

    /// 读取数据文件；不存在 / 损坏 / 版本不符时返回默认空数据（损坏文件先备份，不静默覆盖）。
    pub fn load_or_default(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        match Self::parse_store(&text) {
            Some(s) => s,
            None => {
                // 文件存在但解析失败（损坏 / 版本不符）：先备份原文件再回退空数据，避免下次保存直接覆盖丢失
                let bak = path.with_extension("json.corrupt.bak");
                let _ = std::fs::rename(path, bak);
                Self::default()
            }
        }
    }

    /// 原子写入（先写同目录临时文件再替换），避免断电/崩溃写坏数据。
    pub fn save_atomic(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // 临时文件名带进程号：避免插件与外部 AI 脚本同时写同一文件时互相截断同一个 .tmp
        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(&tmp, text.as_bytes())?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_time() {
        assert_eq!(parse_hhmm("09:05"), Some((9, 5)));
        assert_eq!(parse_hhmm("9:5"), Some((9, 5)));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("09:60"), None);
        assert_eq!(parse_hhmm(""), None);
        assert_eq!(parse_hhmm("09:00:00"), None);
    }

    #[test]
    fn json_compat_with_prototype() {
        // 与 index.html 原型 localStorage 数据结构一致
        let json = r#"{
            "v": 1,
            "chime": { "on": true, "from": 7, "to": 23, "minute": 0, "sound": "chime" },
            "defaultTime": "09:00",
            "events": [
                { "id": "e1", "type": "todo", "title": "交房租", "cal": "solar", "date": "2026-12-28",
                  "time": "09:00", "remind": "both", "repeat": { "kind": "monthly", "day": 28 },
                  "note": "每月自动转给房东", "done": {} },
                { "id": "e3", "type": "remind", "title": "项目周会", "cal": "solar", "date": "2026-12-28",
                  "time": "14:30", "remind": "both", "repeat": { "kind": "weekly", "weekdays": [1] }, "note": "" },
                { "id": "e7", "type": "anniv", "title": "奶奶生日", "cal": "lunar", "date": "2027-01-09",
                  "lm": 12, "ld": 2, "time": "", "remind": "none", "repeat": { "kind": "yearly" }, "note": "提前订蛋糕" },
                { "id": "e2", "type": "todo", "title": "给绿植浇水", "cal": "solar", "date": "2026-12-26",
                  "time": "", "remind": "popup", "repeat": { "kind": "everyN", "n": 2 }, "note": "", "done": {} },
                { "id": "e9", "type": "remind", "title": "每小时喝水", "cal": "solar", "date": "2026-12-28",
                  "time": "", "remind": "popup", "repeat": { "kind": "hourly", "minute": 0, "from": 7, "to": 23 }, "note": "" }
            ]
        }"#;
        let s: StoreFile = serde_json::from_str(json).unwrap();
        assert_eq!(s.v, 1);
        assert_eq!(s.default_time, "09:00");
        assert_eq!(s.events.len(), 5);
        assert_eq!(s.events[0].kind, EventKind::Todo);
        assert_eq!(s.events[0].remind, Remind::Both);
        assert_eq!(s.events[0].repeat, Repeat::Monthly { day: Some(28) });
        assert_eq!(s.events[1].repeat, Repeat::Weekly { weekdays: vec![1] });
        assert_eq!(s.events[2].cal, Cal::Lunar);
        assert_eq!((s.events[2].lm, s.events[2].ld), (Some(12), Some(2)));
        assert_eq!(s.events[3].repeat, Repeat::EveryN { n: 2 });
        assert_eq!(
            s.events[4].repeat,
            Repeat::Hourly {
                minute: 0,
                from: 7,
                to: 23
            }
        );
        // 往返序列化字段名不变
        let back = serde_json::to_value(&s).unwrap();
        assert!(back["defaultTime"].is_string());
        assert_eq!(back["events"][0]["repeat"]["kind"], "monthly");
        assert_eq!(back["events"][1]["repeat"]["kind"], "weekly");
        assert_eq!(back["events"][2]["type"], "anniv");
        assert_eq!(back["events"][3]["repeat"]["kind"], "everyN");
        // 缺省字段容错
        let e: Event = serde_json::from_str(r#"{"id":"x","type":"memo","title":"t","date":"2026-12-28"}"#).unwrap();
        assert_eq!(e.remind, Remind::None);
        assert_eq!(e.repeat, Repeat::None);
        assert_eq!(e.cal, Cal::Solar);
    }

    #[test]
    fn store_roundtrip() {
        let dir = std::env::temp_dir().join("zhishi-events-test");
        let path = dir.join("data.json");
        let _ = std::fs::remove_file(&path);
        let mut s = StoreFile::default();
        s.events.push(Event {
            id: "a".into(),
            kind: EventKind::Todo,
            title: "测试".into(),
            cal: Cal::Solar,
            date: "2026-12-28".into(),
            lm: None,
            ld: None,
            time: "09:00".into(),
            remind: Remind::Popup,
            repeat: Repeat::None,
            note: String::new(),
            done: BTreeMap::new(),
        });
        s.save_atomic(&path).unwrap();
        let back = StoreFile::load_or_default(&path);
        assert_eq!(back.events.len(), 1);
        assert_eq!(back.events[0].title, "测试");
        assert_eq!(back.default_time, "09:00");
        // 损坏文件回退默认
        std::fs::write(&path, b"{not json").unwrap();
        assert!(StoreFile::load_or_default(&path).events.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
