//! 记事独立窗口：列表 / 筛选 / 新建与编辑表单 / 提醒弹窗 / 完成确认 / 轻提示。
//!
//! 独立于主面板绘制：自己维护命中区、hover、文本焦点与滚动，插件调用通过 [`Act`] 交给宿主执行。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use windows_canvas::{ColorF, DrawingSession, Rect};

use crate::calendar::{day_info, days_in_month, Date, WEEK};
use crate::gfx::{Painter, Ts, W_BOLD, W_MEDIUM, W_NORMAL, W_SEMI};
use crate::icons;
use crate::theme::*;

pub const WIN_W: f32 = 500.0;
pub const WIN_H: f32 = 748.0;
const PAD: f32 = 22.0;
const CW: f32 = WIN_W - PAD * 2.0; // 内容宽 456

// ---------------------------------------------------------------------------
// 类型颜色 / 文案
// ---------------------------------------------------------------------------

pub fn kind_color(kind: &str) -> ColorF {
    let dark = is_dark();
    match kind {
        "todo" => {
            if dark {
                ColorF::from_rgb8(0x6d, 0xb4, 0xff)
            } else {
                ColorF::from_rgb8(0x00, 0x67, 0xc0)
            }
        }
        "remind" => {
            if dark {
                ColorF::from_rgb8(0xf0, 0xa8, 0x4a)
            } else {
                ColorF::from_rgb8(0xc9, 0x74, 0x0a)
            }
        }
        "anniv" => {
            if dark {
                ColorF::from_rgb8(0xf2, 0x84, 0xb8)
            } else {
                ColorF::from_rgb8(0xc4, 0x3d, 0x86)
            }
        }
        _ => {
            if dark {
                ColorF::from_rgb8(0x9a, 0xa3, 0xb2)
            } else {
                ColorF::from_rgb8(0x6b, 0x72, 0x80)
            }
        }
    }
}

fn kind_soft(kind: &str) -> ColorF {
    let c = kind_color(kind);
    ColorF::new(c.r, c.g, c.b, if is_dark() { 0.20 } else { 0.11 })
}

pub fn kind_label(kind: &str) -> &'static str {
    match kind {
        "todo" => "待办",
        "remind" => "提醒",
        "anniv" => "纪念日",
        _ => "备忘",
    }
}

fn kind_icon(kind: &str) -> &'static icons::Icon {
    match kind {
        "todo" => &icons::TODO_LIST,
        "remind" => &icons::BELL,
        "anniv" => &icons::HEART,
        _ => &icons::MEMO,
    }
}

/// 整点报时配置（宿主独立保存，不依赖记事插件）。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ChimeCfg {
    pub on: bool,
    pub from: u32,
    pub to: u32,
    pub minute: u32,
    /// "chime" 清脆钟声 | "bell" 叮咚 | "wood" 木质轻敲 | "custom" 本地音频
    pub sound: String,
    /// 当前选中的自定义音频文件路径（sound == "custom" 时使用）
    pub file: String,
    /// 用户添加过的自定义音频文件列表（作为音色选项展示，可删除）
    pub files: Vec<String>,
}

impl Default for ChimeCfg {
    fn default() -> Self {
        Self {
            on: false,
            from: 7,
            to: 23,
            minute: 0,
            sound: "chime".into(),
            file: String::new(),
            files: Vec::new(),
        }
    }
}

impl ChimeCfg {
    pub fn from_json(v: &Value) -> Self {
        let mut c = Self {
            on: v.get("on").and_then(|x| x.as_bool()).unwrap_or(false),
            from: v.get("from").and_then(|x| x.as_u64()).unwrap_or(7).min(23) as u32,
            to: v.get("to").and_then(|x| x.as_u64()).unwrap_or(23).clamp(1, 24) as u32,
            minute: v.get("minute").and_then(|x| x.as_u64()).unwrap_or(0).min(59) as u32,
            sound: v.get("sound").and_then(|x| x.as_str()).unwrap_or("chime").to_string(),
            file: v.get("file").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            files: Vec::new(),
        };
        c.normalize();
        c
    }
    pub fn normalize(&mut self) {
        self.from = self.from.min(23);
        self.to = self.to.clamp(1, 24);
        if self.to <= self.from {
            self.to = (self.from + 1).min(24);
        }
        self.minute = self.minute.min(59);
        if !matches!(self.sound.as_str(), "chime" | "bell" | "wood" | "custom") {
            self.sound = "chime".into();
        }
        // 清理自定义音频列表（去空、去重）；旧配置仅有 file 字段时迁移进列表
        let mut all = std::mem::take(&mut self.files);
        if !self.file.trim().is_empty() {
            all.push(self.file.clone());
        }
        let mut files: Vec<String> = Vec::new();
        for f in all {
            let t = f.trim().to_string();
            if !t.is_empty() && !files.contains(&t) {
                files.push(t);
            }
        }
        self.files = files;
        self.file = self.file.trim().to_string();
        if self.sound == "custom" && (self.file.is_empty() || !self.files.contains(&self.file)) {
            self.file.clear();
            self.sound = "chime".into();
        }
    }

    /// 添加（或复用已有的）自定义音频，并把它设为当前音色。
    pub fn add_file(&mut self, path: &str) {
        let t = path.trim().to_string();
        if t.is_empty() {
            return;
        }
        if !self.files.iter().any(|x| x == &t) {
            self.files.push(t.clone());
        }
        self.file = t;
        self.sound = "custom".into();
    }

    /// 从自定义音频列表移除；若删除的是当前选中项，则音色回退为内置清脆钟声。
    pub fn remove_file(&mut self, path: &str) {
        let t = path.trim();
        self.files.retain(|x| x != t);
        if self.file.trim() == t {
            self.file.clear();
            self.sound = "chime".into();
        }
        self.normalize();
    }

    pub fn to_json(&self) -> Value {
        serde_json::json!({"on": self.on, "from": self.from, "to": self.to, "minute": self.minute, "sound": self.sound, "file": self.file})
    }
}

/// 自定义音频的显示名：只保留歌曲 / 文件名（去掉目录与扩展名）。
pub fn audio_stem(path: &str) -> String {
    let p = path.trim();
    if p.is_empty() {
        return String::new();
    }
    let stem = std::path::Path::new(p)
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or(p);
    if stem.trim().is_empty() { p.to_string() } else { stem.to_string() }
}

/// 音色显示名（与原型一致）。
pub fn sound_label(kind: &str) -> &'static str {
    match kind {
        "bell" => "叮咚",
        "wood" => "木质轻敲",
        "custom" => "本地音频",
        _ => "清脆钟声",
    }
}

const KINDS: [&str; 4] = ["todo", "remind", "anniv", "memo"];
const REMINDS: [(&str, &str); 4] = [("none", "不提醒"), ("popup", "弹窗"), ("sound", "响铃"), ("both", "弹窗+响铃")];
const REPEATS: [(&str, &str); 7] = [
    ("none", "无重复"),
    ("daily", "每天"),
    ("everyN", "每N天"),
    ("weekly", "每周"),
    ("monthly", "每月"),
    ("yearly", "每年"),
    ("hourly", "每小时"),
];
const WEEK_ORDER: [usize; 7] = [1, 2, 3, 4, 5, 6, 0]; // 周一..周日
const WEEK_CN: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];
const LUNAR_MONTHS: [&str; 12] = ["正月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "冬月", "腊月"];
const LUNAR_DAYS: [&str; 30] = [
    "初一", "初二", "初三", "初四", "初五", "初六", "初七", "初八", "初九", "初十", "十一", "十二", "十三", "十四", "十五",
    "十六", "十七", "十八", "十九", "二十", "廿一", "廿二", "廿三", "廿四", "廿五", "廿六", "廿七", "廿八", "廿九", "三十",
];

fn lunar_month_name(m: u32) -> &'static str {
    LUNAR_MONTHS[(m.clamp(1, 12) - 1) as usize]
}

/// 从 `from` 起向后查找最近一次农历 `lm` 月 `ld` 日（非闰月）对应的公历日期。
fn lunar_to_solar(lm: u32, ld: u32, from: Date) -> Option<Date> {
    let mut d = from;
    for _ in 0..400 {
        let info = day_info(d);
        if !info.is_leap && info.lunar_month == lm as i32 && info.lunar_day == ld as i32 {
            return Some(d);
        }
        d = d.add_days(1);
    }
    None
}

fn lunar_day_name(d: u32) -> &'static str {
    LUNAR_DAYS[(d.clamp(1, 30) - 1) as usize]
}

fn remind_label(v: &str) -> &'static str {
    REMINDS.iter().find(|(k, _)| *k == v).map(|(_, l)| *l).unwrap_or("不提醒")
}

fn repeat_label(r: &Value) -> String {
    let kind = r.get("kind").and_then(|v| v.as_str()).unwrap_or("none");
    match kind {
        "daily" => "每天".into(),
        "everyN" => {
            let n = r.get("n").and_then(|v| v.as_u64()).unwrap_or(2);
            format!("每 {n} 天")
        }
        "weekly" => {
            let list: Vec<u32> = r
                .get("weekdays")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect())
                .unwrap_or_default();
            if list.len() == 5 && list.iter().all(|d| (1..=5).contains(d)) {
                "工作日".into()
            } else if list.len() == 2 && list.contains(&0) && list.contains(&6) {
                "周末".into()
            } else if list.is_empty() {
                "每周".into()
            } else {
                let mut s = String::from("每周");
                for (i, d) in WEEK_ORDER.iter().enumerate() {
                    if list.contains(&(*d as u32)) {
                        s.push_str(WEEK_CN[i]);
                    }
                }
                s
            }
        }
        "monthly" => "每月".into(),
        "yearly" => "每年".into(),
        "hourly" => "每小时".into(),
        _ => String::new(),
    }
}

pub fn parse_ymd(s: &str) -> Option<Date> {
    let mut it = s.trim().split('-');
    let y: i32 = it.next()?.parse().ok()?;
    let m: u32 = it.next()?.parse().ok()?;
    let d: u32 = it.next()?.parse().ok()?;
    if it.next().is_some() || !(1900..=2200).contains(&y) || !(1..=12).contains(&m) {
        return None;
    }
    if d < 1 || d > days_in_month(y, m) {
        return None;
    }
    Some(Date::new(y, m, d))
}

pub fn parse_hhmm(s: &str) -> Option<(u32, u32)> {
    let mut it = s.trim().split(':');
    let h: u32 = it.next()?.parse().ok()?;
    let m: u32 = it.next()?.parse().ok()?;
    if it.next().is_some() || h > 23 || m > 59 {
        return None;
    }
    Some((h, m))
}

fn date_cn(d: Date) -> String {
    format!("{}月{}日 {}", d.m, d.d, WEEK[d.weekday_sun0() as usize])
}

fn short_date(key: &str) -> String {
    match parse_ymd(key) {
        Some(d) => format!("{}月{}日", d.m, d.d),
        None => key.to_string(),
    }
}

// ---------------------------------------------------------------------------
// 数据
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub group: String,
    pub id: String,
    pub title: String,
    pub kind: String,
    pub date: String,
    pub cal: String,
    pub time: String,
    pub remind: String,
    pub repeat: Value,
    pub note: String,
    pub days: Option<i64>,
    pub key: Option<String>,
}

impl Item {
    fn from_json(v: &Value) -> Self {
        Self {
            group: v.get("group").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            id: v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            title: v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            kind: v.get("type").and_then(|x| x.as_str()).unwrap_or("todo").to_string(),
            date: v.get("date").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            cal: v.get("cal").and_then(|x| x.as_str()).unwrap_or("solar").to_string(),
            time: v.get("time").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            remind: v.get("remind").and_then(|x| x.as_str()).unwrap_or("none").to_string(),
            repeat: v.get("repeat").cloned().unwrap_or_else(|| serde_json::json!({"kind":"none"})),
            note: v.get("note").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            days: v.get("days").and_then(|x| x.as_i64()),
            key: v.get("key").and_then(|x| x.as_str()).map(|s| s.to_string()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Draft {
    pub id: Option<String>,
    pub kind: String,
    pub title: String,
    pub cal: String,
    pub date: String,
    pub lm: u32,
    pub ld: u32,
    pub time: String,
    pub remind: String,
    pub repeat: String,
    pub every_n: u32,
    pub weekdays: [bool; 7],
    pub month_day: u32,
    pub hour_min: u32,
    pub hour_from: u32,
    pub hour_to: u32,
    pub note: String,
    pub done: Value,
}

impl Draft {
    pub fn new(kind: &str, date: Date, default_time: &str) -> Self {
        let kind = if KINDS.contains(&kind) { kind } else { "todo" };
        let info = day_info(date);
        let mut d = Self {
            id: None,
            kind: kind.to_string(),
            title: String::new(),
            cal: "solar".into(),
            date: crate::ui::day_key(date),
            lm: info.lunar_month.clamp(1, 12) as u32,
            ld: info.lunar_day.clamp(1, 30) as u32,
            time: String::new(),
            remind: "popup".into(),
            repeat: "none".into(),
            every_n: 2,
            weekdays: [false; 7],
            month_day: date.d,
            hour_min: 0,
            hour_from: 7,
            hour_to: 23,
            note: String::new(),
            done: serde_json::json!({}),
        };
        d.weekdays[date.weekday_sun0() as usize] = true;
        match kind {
            "anniv" => {
                d.remind = "none".into();
                d.repeat = "yearly".into();
            }
            "memo" => {
                d.remind = "none".into();
            }
            "remind" => {
                d.remind = "both".into();
                d.time = default_time.to_string();
            }
            _ => {}
        }
        d
    }

    pub fn from_event(ev: &Value, today: Date) -> Self {
        let date_s = ev.get("date").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let anchor = parse_ymd(&date_s).unwrap_or(today);
        let info = day_info(anchor);
        let rep = ev.get("repeat").cloned().unwrap_or_else(|| serde_json::json!({"kind":"none"}));
        let rkind = rep.get("kind").and_then(|v| v.as_str()).unwrap_or("none").to_string();
        let mut weekdays = [false; 7];
        if let Some(arr) = rep.get("weekdays").and_then(|v| v.as_array()) {
            for x in arr {
                if let Some(n) = x.as_u64() {
                    if n < 7 {
                        weekdays[n as usize] = true;
                    }
                }
            }
        }
        if rkind != "weekly" {
            weekdays[anchor.weekday_sun0() as usize] = true;
        }
        Self {
            id: ev.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string()),
            kind: ev.get("type").and_then(|v| v.as_str()).unwrap_or("todo").to_string(),
            title: ev.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            cal: ev.get("cal").and_then(|v| v.as_str()).unwrap_or("solar").to_string(),
            date: if anchor.key() == 0 { crate::ui::day_key(today) } else { date_s },
            lm: ev.get("lm").and_then(|v| v.as_u64()).map(|n| n as u32).unwrap_or(info.lunar_month.clamp(1, 12) as u32),
            ld: ev.get("ld").and_then(|v| v.as_u64()).map(|n| n as u32).unwrap_or(info.lunar_day.clamp(1, 30) as u32),
            time: ev.get("time").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            remind: ev.get("remind").and_then(|v| v.as_str()).unwrap_or("none").to_string(),
            repeat: rkind,
            every_n: rep.get("n").and_then(|v| v.as_u64()).unwrap_or(2).max(2) as u32,
            weekdays,
            month_day: rep
                .get("day")
                .and_then(|v| v.as_u64())
                .map(|n| n as u32)
                .unwrap_or(anchor.d)
                .clamp(1, 31),
            hour_min: rep.get("minute").and_then(|v| v.as_u64()).unwrap_or(0).min(59) as u32,
            hour_from: rep.get("from").and_then(|v| v.as_u64()).unwrap_or(7).min(23) as u32,
            hour_to: rep.get("to").and_then(|v| v.as_u64()).unwrap_or(23).clamp(1, 24) as u32,
            note: ev.get("note").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            done: ev.get("done").cloned().unwrap_or_else(|| serde_json::json!({})),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut obj = serde_json::json!({
            "id": self.id.clone().unwrap_or_default(),
            "type": self.kind,
            "title": self.title.trim(),
            "cal": self.cal,
            "date": self.date.trim(),
            "time": self.time.trim(),
            "remind": self.remind,
            "note": self.note.trim(),
        });
        if self.cal == "lunar" {
            obj["lm"] = serde_json::json!(self.lm);
            obj["ld"] = serde_json::json!(self.ld);
        }
        let rep = match self.repeat.as_str() {
            "daily" => serde_json::json!({"kind":"daily"}),
            "everyN" => serde_json::json!({"kind":"everyN","n":self.every_n.max(2)}),
            "weekly" => {
                let wd: Vec<u32> = (0..7).filter(|i| self.weekdays[*i]).map(|i| i as u32).collect();
                serde_json::json!({"kind":"weekly","weekdays":wd})
            }
            "monthly" => {
                if self.cal == "lunar" {
                    serde_json::json!({"kind":"monthly"})
                } else {
                    serde_json::json!({"kind":"monthly","day":self.month_day.clamp(1, 31)})
                }
            }
            "yearly" => serde_json::json!({"kind":"yearly"}),
            "hourly" => serde_json::json!({"kind":"hourly","minute":self.hour_min,"from":self.hour_from,"to":self.hour_to}),
            _ => serde_json::json!({"kind":"none"}),
        };
        obj["repeat"] = rep;
        if self.kind == "todo" && self.done.as_object().map_or(false, |m| !m.is_empty()) {
            obj["done"] = self.done.clone();
        }
        obj
    }

    fn validation_error(&self) -> Option<&'static str> {
        if self.title.trim().is_empty() {
            return Some("请填写名称");
        }
        if parse_ymd(&self.date).is_none() {
            return Some("日期格式应为 YYYY-MM-DD");
        }
        if !self.time.trim().is_empty() && parse_hhmm(&self.time).is_none() {
            return Some("时间格式应为 HH:MM，或留空");
        }
        if self.repeat == "weekly" && !self.weekdays.iter().any(|x| *x) {
            return Some("每周重复至少选一天");
        }
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    All,
    Todo,
    Remind,
    Anniv,
    Memo,
}

/// 独立提醒弹窗卡片宽度（逻辑像素）
pub const POPUP_W: f32 = 400.0;

const FILTERS: [(Filter, &str); 5] = [
    (Filter::All, "全部"),
    (Filter::Todo, "待办"),
    (Filter::Remind, "提醒"),
    (Filter::Anniv, "纪念日"),
    (Filter::Memo, "备忘"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    List,
    Edit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    None,
    Title,
    Date,
    Time,
    Note,
}

/// 日期 / 时间 / 农历下拉的选择弹层类型
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    None,
    /// 公历月历
    Date,
    /// 农历月份下拉
    LunarMonth,
    /// 农历日期下拉（日期栏）
    LunarDay,
    /// 农历日期下拉（重复细则「农历每月」）
    MonthlyLd,
    /// 公历「每月几号」下拉
    MonthDay,
    /// 时间面板（时 / 分 / 设为全天）
    Time,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    EveryNPrev,
    EveryNNext,
    HMinPrev,
    HMinNext,
    HFromPrev,
    HFromNext,
    HToPrev,
    HToNext,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hot {
    None,
    Titlebar,
    Close,
    Filter(Filter),
    Add,
    Item(usize),
    DoneBtn(usize),
    Back,
    Save,
    Cancel,
    Delete,
    Field(Focus),
    Kind(usize),
    Cal(usize),
    Remind(usize),
    Repeat(usize),
    Weekday(usize),
    Quick(usize),
    Step(Step),
    /// 选择弹层背景（拦截下层控件命中）
    PickBg,
    /// 打开/收起选择弹层
    PickOpen(Pick),
    /// 日历翻页（±1 月 / ±12 月）
    CalNav(i32),
    CalToday,
    CalDay(usize),
    PickItem(u32),
    TimeHour(u32),
    TimeMin(u32),
    TimeClear,
    ConfirmOk,
    ConfirmCancel,
    Mask,
    PopupSnooze,
    PopupAck,
    PopupDone,
}

#[derive(Clone, Debug)]
pub struct Confirm {
    pub id: String,
    pub key: String,
    pub title: String,
    pub meta: String,
}

#[derive(Clone, Debug)]
pub struct PopupItem {
    pub event_id: String,
    pub day: String,
    pub key: String,
    pub title: String,
    pub kind: String,
    pub time: String,
    pub sound: bool,
    pub from_snooze: bool,
}

#[derive(Clone, Debug)]
pub struct Popup {
    pub items: Vec<PopupItem>,
    pub chime: bool,
    pub chime_sound: String,
    pub today: Date,
}

#[derive(Clone, Debug)]
pub enum Act {
    CloseWindow,
    RequestList,
    LoadEdit(String),
    Save(Draft),
    Delete(String),
    Toggle { id: String, key: String, done: bool, title: String },
    Snooze { event_id: String, day: String, key: String, sound: bool },
    PlaySound(String),
}

/// 字符索引 → UTF-8 字节偏移
fn char_to_byte(s: &str, idx: usize) -> usize {
    s.char_indices().nth(idx).map(|(b, _)| b).unwrap_or(s.len())
}

/// 单行输入框字符边界几何：x 为文本起始逻辑坐标，w 为可见宽度，xs 为各字符边界推进宽度，scroll 为当前水平滚动。
#[derive(Clone, Debug)]
struct FieldGeom {
    x: f32,
    xs: Vec<f32>,
    scroll: f32,
}

/// 备注多行折行后的单行几何：字符下标区间 [start, end) 与行内各字符边界 x 偏移
#[derive(Clone, Debug)]
struct NoteLineGeom {
    start: usize,
    end: usize,
    xs: Vec<f32>,
}

/// 备注自动折行：按 `\n` 分段（保留空行与末尾空行），段内按字符边界贪心折行。
/// `prefix` 为各字符边界累计宽度（长度 = 字符数 + 1，首元素为 0）。
fn wrap_note_ranges(text: &str, max_w: f32, prefix: &[f32]) -> Vec<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let pw = |idx: usize| prefix.get(idx).copied().unwrap_or(0.0);
    let mut lines = Vec::new();
    let mut p_start = 0usize;
    loop {
        let mut p_end = p_start;
        while p_end < n && chars[p_end] != '\n' {
            p_end += 1;
        }
        if p_end == p_start {
            lines.push((p_start, p_start));
        } else {
            let mut ls = p_start;
            while ls < p_end {
                let mut w = 0.0f32;
                let mut end = ls;
                while end < p_end {
                    let step = pw(end + 1) - pw(end);
                    if end > ls && w + step > max_w {
                        break;
                    }
                    w += step;
                    end += 1;
                }
                lines.push((ls, end));
                ls = end;
            }
        }
        if p_end >= n {
            break;
        }
        p_start = p_end + 1;
    }
    if lines.is_empty() {
        lines.push((0, 0));
    }
    lines
}

/// 光标字符下标映射到折行后的 (视觉行号, 行内列号)
fn note_caret_line_col(lines: &[NoteLineGeom], caret: usize) -> (usize, usize) {
    if lines.is_empty() {
        return (0, 0);
    }
    for (i, l) in lines.iter().enumerate() {
        let next_start = lines.get(i + 1).map(|n| n.start).unwrap_or(usize::MAX);
        let hit = if i + 1 == lines.len() {
            caret >= l.start && caret <= l.end
        } else {
            caret >= l.start && caret < next_start
        };
        if hit {
            let len = l.end.saturating_sub(l.start);
            return (i, caret.saturating_sub(l.start).min(len));
        }
    }
    let last = lines.len() - 1;
    let l = &lines[last];
    (last, caret.saturating_sub(l.start).min(l.end - l.start))
}

pub struct EvUi {
    pub opened: bool,
    pub today: Date,
    pub hms: (u32, u32, u32),
    pub default_time: String,
    pub items: Vec<Item>,
    pub count: usize,
    pub filter: Filter,
    pub mode: Mode,
    pub draft: Option<Draft>,
    pub focus: Focus,
    pub confirm: Option<Confirm>,
    pub popup: Option<Popup>,
    pub toast: Option<(String, f64)>,
    pub now: f64,
    pub list_scroll: f32,
    pub form_scroll: f32,
    pub list_max: f32,
    pub form_max: f32,
    pub hover: Option<Hot>,
    pub down: Option<Hot>,
    pub pointer: (f32, f32),
    pub hots: Vec<(Hot, Rect)>,
    pub acts: Vec<Act>,
    pub popup_only: bool,
    /// 当前绘制区域的命中裁剪（列表/表单滚动区），避免滚出可视区的卡片热区盖住固定栏
    pub hot_clip: Option<Rect>,
    /// 当前打开的日期/时间/下拉选择弹层
    pub pick: Pick,
    /// 日历弹层当前显示的年月
    pub pick_ym: (i32, u32),
    /// 选择弹层锚点（触发控件的位置，由 draw_editor 每帧记录）
    pick_anchor: Rect,
    /// 当前聚焦输入框的光标位置（逻辑坐标：x / 中心 y / 高度），用于输入法候选窗定位
    caret_pos: (f32, f32, f32),
    /// 光标闪烁相位起点（最近一次焦点或输入变化的时刻）
    caret_at: f64,
    /// 当前文本字段的光标位置（按字符计）
    caret: usize,
    /// 选区锚点（None = 无选区；与 caret 共同构成选区）
    sel_anchor: Option<usize>,
    /// 最近一帧各输入框的字符边界几何（Title/Date/Time/Note 索引）
    field_geoms: [Option<FieldGeom>; 4],
    /// 备注框多行折行几何与滚动状态
    note_lines: Vec<NoteLineGeom>,
    note_text_x: f32,
    note_first_y: f32,
    note_line_h: f32,
    note_scroll: f32,
    note_scroll_max: f32,
    /// 聚焦输入框的水平滚动偏移（文本超长时保持光标可见）
    edit_scroll: f32,
    /// 鼠标拖动选择中的字段与选区起点
    drag_field: Option<Focus>,
    drag_anchor: usize,
    /// 记事窗口是否为前台激活窗口（由宿主每帧同步；非前台时不闪烁光标、不驱动动画）
    pub active: bool,
}

impl Default for EvUi {
    fn default() -> Self {
        Self::new()
    }
}

impl EvUi {
    pub fn new() -> Self {
        Self {
            opened: false,
            today: Date::new(2026, 1, 1),
            hms: (0, 0, 0),
            default_time: "09:00".into(),
            items: Vec::new(),
            count: 0,
            filter: Filter::All,
            mode: Mode::List,
            draft: None,
            focus: Focus::None,
            confirm: None,
            popup: None,
            toast: None,
            now: 0.0,
            list_scroll: 0.0,
            form_scroll: 0.0,
            list_max: 0.0,
            form_max: 0.0,
            hover: None,
            down: None,
            pointer: (-1.0, -1.0),
            hots: Vec::new(),
            acts: Vec::new(),
            popup_only: false,
            hot_clip: None,
            pick: Pick::None,
            pick_ym: (2026, 1),
            pick_anchor: Rect::from_xywh(0.0, 0.0, 0.0, 0.0),
            caret_pos: (0.0, 0.0, 0.0),
            caret_at: 0.0,
            caret: 0,
            sel_anchor: None,
            field_geoms: [None, None, None, None],
            note_lines: Vec::new(),
            note_text_x: 0.0,
            note_first_y: 0.0,
            note_line_h: 20.0,
            note_scroll: 0.0,
            note_scroll_max: 0.0,
            edit_scroll: 0.0,
            drag_field: None,
            drag_anchor: 0,
            active: true,
        }
    }

    // ----------------------------------------------------------------------
    // 外部入口（宿主调用）
    // ----------------------------------------------------------------------

    pub fn set_today(&mut self, d: Date) {
        self.today = d;
    }

    pub fn set_info(&mut self, count: usize, default_time: &str) {
        self.count = count;
        if parse_hhmm(default_time).is_some() {
            self.default_time = default_time.trim().to_string();
        }
    }

    pub fn set_list(&mut self, res: &Value) {
        self.items.clear();
        if let Some(arr) = res.get("items").and_then(|v| v.as_array()) {
            for v in arr {
                self.items.push(Item::from_json(v));
            }
        }
    }

    pub fn open_list(&mut self) {
        self.opened = true;
        self.mode = Mode::List;
        self.draft = None;
        self.focus = Focus::None;
        self.confirm = None;
        self.popup = None;
        self.popup_only = false;
        self.pick = Pick::None;
        self.list_scroll = 0.0;
        self.caret_at = self.now;
        self.reset_caret_for(Focus::None);
    }

    pub fn open_new(&mut self, kind: &str, date: Option<Date>) {
        self.opened = true;
        self.mode = Mode::Edit;
        self.confirm = None;
        self.popup = None;
        self.popup_only = false;
        self.focus = Focus::Title;
        self.form_scroll = 0.0;
        self.pick = Pick::None;
        self.caret_at = self.now;
        let d = date.unwrap_or(self.today);
        self.draft = Some(Draft::new(kind, d, &self.default_time));
        self.reset_caret_for(Focus::Title);
    }

    pub fn open_edit(&mut self, ev: &Value) {
        self.opened = true;
        self.mode = Mode::Edit;
        self.confirm = None;
        self.popup = None;
        self.popup_only = false;
        self.focus = Focus::None;
        self.form_scroll = 0.0;
        self.pick = Pick::None;
        self.caret_at = self.now;
        self.draft = Some(Draft::from_event(ev, self.today));
        self.reset_caret_for(Focus::None);
    }

    pub fn show_popup(&mut self, popup: Popup, now: f64, opened_only_for_popup: bool) {
        self.opened = true;
        self.popup = Some(popup);
        self.popup_only = opened_only_for_popup;
        self.now = now;
        self.pick = Pick::None;
        self.caret_at = now;
    }

    pub fn toast(&mut self, msg: impl Into<String>, now: f64) {
        self.toast = Some((msg.into(), now));
    }

    pub fn trigger_close(&mut self) {
        self.opened = false;
        self.mode = Mode::List;
        self.draft = None;
        self.focus = Focus::None;
        self.confirm = None;
        self.popup = None;
        self.pick = Pick::None;
        self.reset_caret_for(Focus::None);
        self.dragging_reset();
    }

    /// 编辑态且有输入焦点或轻提示时，需要定时刷新（光标闪烁 / 提示消失）
    pub fn wants_anim(&self) -> bool {
        if self.toast.is_some() {
            return true;
        }
        self.active
            && self.mode == Mode::Edit
            && self.focus != Focus::None
            && self.popup.is_none()
            && self.confirm.is_none()
    }

    /// 下一帧需要等待的毫秒数（光标闪烁 / 轻提示消失），0 表示当前无需动画。
    /// 光标只在相位翻转时刷新，避免持续 40ms 重绘拖慢输入。
    pub fn anim_delay_ms(&self) -> u32 {
        if let Some((_, t)) = &self.toast {
            let left = (t + 2.6 - self.now).max(0.0);
            return ((left * 1000.0).ceil() as u32).clamp(20, 600);
        }
        if self.active
            && self.mode == Mode::Edit
            && self.focus != Focus::None
            && self.popup.is_none()
            && self.confirm.is_none()
        {
            let phase = (self.now - self.caret_at).rem_euclid(1.06);
            let next = if phase < 0.53 { 0.53 - phase } else { 1.06 - phase };
            return ((next * 1000.0).ceil() as u32 + 12).clamp(20, 560);
        }
        0
    }

    /// 输入法组合串 / 候选窗锚点（客户区逻辑坐标；无输入焦点时为 None）
    pub fn ime_point(&self) -> Option<(f32, f32)> {
        if !self.opened
            || self.mode != Mode::Edit
            || self.focus == Focus::None
            || self.popup.is_some()
            || self.confirm.is_some()
        {
            return None;
        }
        Some((self.caret_pos.0, self.caret_pos.1 + self.caret_pos.2 * 0.5 + 8.0))
    }

    /// 打开选择弹层（截图/交互共用）
    pub fn open_pick(&mut self, p: Pick) {
        self.pick = p;
        if p == Pick::Date {
            let dt = self
                .draft
                .as_ref()
                .and_then(|d| parse_ymd(&d.date))
                .unwrap_or(self.today);
            self.pick_ym = (dt.y, dt.m);
        }
    }

    /// 时间面板当前选中的（时, 分）：优先草稿时间，其次默认提醒时刻
    fn pick_time(&self) -> (u32, u32) {
        self.draft
            .as_ref()
            .and_then(|d| parse_hhmm(&d.time))
            .or_else(|| parse_hhmm(&self.default_time))
            .unwrap_or((9, 0))
    }

    fn caret_on(&self) -> bool {
        self.active && (self.now - self.caret_at).rem_euclid(1.06) < 0.53
    }

    fn dragging_reset(&mut self) {
        self.down = None;
        self.hover = None;
        self.pointer = (-1.0, -1.0);
    }

    // ----------------------------------------------------------------------
    // 命中与输入
    // ----------------------------------------------------------------------

    fn add_hot(&mut self, h: Hot, x: f32, y: f32, w: f32, hh: f32) {
        let mut r = Rect::from_xywh(x, y, w, hh);
        if let Some(c) = self.hot_clip {
            let l = r.left.max(c.left);
            let t = r.top.max(c.top);
            let rr = r.right.min(c.right);
            let b = r.bottom.min(c.bottom);
            if rr <= l || b <= t {
                return;
            }
            r = Rect::from_xywh(l, t, rr - l, b - t);
        }
        self.hots.push((h, r));
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hot> {
        for (h, r) in self.hots.iter().rev() {
            if x >= r.left && y >= r.top && x < r.right && y < r.bottom {
                return Some(*h);
            }
        }
        None
    }

    pub fn pointer_move(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        self.hover = self.hit(x, y);
        if let Some(f) = self.drag_field {
            if self.focus == f {
                if let Some(idx) = self.field_index_at(f, x, y) {
                    self.caret = idx;
                    self.sel_anchor = if idx != self.drag_anchor { Some(self.drag_anchor) } else { None };
                    self.caret_at = self.now;
                }
            }
        }
    }

    pub fn pointer_leave(&mut self) {
        self.pointer = (-1.0, -1.0);
        self.hover = None;
    }

    pub fn mouse_down(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        let h = self.hit(x, y);
        self.down = h;
        self.hover = h;
        self.drag_field = None;
        // 自由文本框（名称 / 备注）：按下即聚焦并按点击位置放置光标，支持拖拽选区
        if let Some(Hot::Field(f @ (Focus::Title | Focus::Note))) = h {
            if self.mode == Mode::Edit
                && self.popup.is_none()
                && self.confirm.is_none()
                && self.pick == Pick::None
                && self.draft.is_some()
            {
                self.focus = f;
                self.caret_at = self.now;
                if let Some(idx) = self.field_index_at(f, x, y) {
                    self.caret = idx;
                    self.sel_anchor = None;
                    self.drag_anchor = idx;
                    self.drag_field = Some(f);
                }
            }
        }
    }

    pub fn mouse_up(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        let up = self.hit(x, y);
        let down = self.down.take();
        self.hover = up;
        self.drag_field = None;
        match (down, up) {
            (Some(d), Some(u)) => {
                if d == u {
                    self.click(d);
                }
            }
            (None, None) => {
                // 点击空白处收起日期/时间弹层
                if self.pick != Pick::None {
                    self.pick = Pick::None;
                }
            }
            _ => {}
        }
    }

    fn hovered(&self, h: Hot) -> bool {
        self.hover == Some(h)
    }

    fn bump_toast(&mut self) {
        // 保持提示在触发时刻后 2.6 秒内可见
        if let Some((_, t)) = &self.toast {
            if self.now - *t > 2.6 {
                self.toast = None;
            }
        }
    }

    fn click(&mut self, h: Hot) {
        // 弹窗打开时只响应弹窗内按钮
        if self.popup.is_some() {
            match h {
                Hot::PopupAck => {
                    self.popup = None;
                    if self.popup_only {
                        self.popup_only = false;
                        self.trigger_close();
                        self.acts.push(Act::CloseWindow);
                    }
                }
                Hot::PopupSnooze => {
                    if let Some(p) = self.popup.take() {
                        for it in &p.items {
                            self.acts.push(Act::Snooze {
                                event_id: it.event_id.clone(),
                                day: it.day.clone(),
                                key: it.key.clone(),
                                sound: it.sound,
                            });
                        }
                    }
                    if self.popup_only {
                        self.popup_only = false;
                        self.trigger_close();
                        self.acts.push(Act::CloseWindow);
                    }
                }
                Hot::PopupDone => {
                    if let Some(p) = self.popup.take() {
                        if p.items.len() == 1 {
                            let it = &p.items[0];
                            // toggle 的 key 是发生日；弹窗里的 key 是引擎去重用的复合键（日期|id|时段）
                            let day_key = if it.day.is_empty() { it.key.clone() } else { it.day.clone() };
                            self.acts.push(Act::Toggle {
                                id: it.event_id.clone(),
                                key: day_key,
                                done: true,
                                title: it.title.clone(),
                            });
                        }
                    }
                    if self.popup_only {
                        self.popup_only = false;
                        self.trigger_close();
                        self.acts.push(Act::CloseWindow);
                    }
                }
                _ => {}
            }
            return;
        }
        // 确认框打开时只响应确认框按钮
        if let Some(c) = self.confirm.clone() {
            match h {
                Hot::ConfirmOk => {
                    self.confirm = None;
                    self.acts.push(Act::Toggle { id: c.id, key: c.key, done: true, title: c.title });
                }
                Hot::ConfirmCancel | Hot::Mask => {
                    self.confirm = None;
                }
                _ => {}
            }
            return;
        }
        // 日期/时间选择弹层打开时：只响应弹层内控件，点击其他区域只收起弹层
        if self.pick != Pick::None {
            let inside = matches!(
                h,
                Hot::PickBg
                    | Hot::PickOpen(_)
                    | Hot::CalNav(_)
                    | Hot::CalToday
                    | Hot::CalDay(_)
                    | Hot::PickItem(_)
                    | Hot::TimeHour(_)
                    | Hot::TimeMin(_)
                    | Hot::TimeClear
                    | Hot::Field(Focus::Date)
                    | Hot::Field(Focus::Time)
            );
            if !inside {
                self.pick = Pick::None;
                if !matches!(h, Hot::Save | Hot::Cancel | Hot::Back | Hot::Close | Hot::Delete | Hot::Titlebar) {
                    return;
                }
            }
        }

        match h {
            Hot::Close => {
                self.trigger_close();
                self.acts.push(Act::CloseWindow);
            }
            Hot::Mask => match self.mode {
                Mode::Edit => {
                    self.focus = Focus::None;
                    self.reset_caret_for(Focus::None);
                }
                Mode::List => {}
            },
            Hot::Filter(f) => {
                if self.filter != f {
                    self.filter = f;
                    self.list_scroll = 0.0;
                }
            }
            Hot::Add => {
                self.open_new("todo", None);
            }
            Hot::Item(i) => {
                if let Some(it) = self.items.get(i) {
                    let id = it.id.clone();
                    self.acts.push(Act::LoadEdit(id));
                }
            }
            Hot::DoneBtn(i) => {
                if let Some(it) = self.items.get(i).cloned() {
                    if it.kind != "todo" {
                        return;
                    }
                    let done = it.group == "done";
                    if done {
                        let key = it.key.clone().unwrap_or_else(|| it.date.clone());
                        self.acts.push(Act::Toggle { id: it.id.clone(), key, done: false, title: it.title.clone() });
                    } else {
                        let meta = format!("{} {}", short_date(&it.date), if it.time.is_empty() { "全天".into() } else { it.time.clone() });
                        self.confirm = Some(Confirm {
                            id: it.id.clone(),
                            key: it.date.clone(),
                            title: it.title.clone(),
                            meta,
                        });
                    }
                }
            }
            Hot::Back | Hot::Cancel => {
                self.mode = Mode::List;
                self.draft = None;
                self.focus = Focus::None;
                self.reset_caret_for(Focus::None);
                self.acts.push(Act::RequestList);
            }
            Hot::Save => {
                if let Some(d) = &self.draft {
                    if let Some(err) = d.validation_error() {
                        let msg = err.to_string();
                        self.toast(msg, self.now);
                        return;
                    }
                    self.acts.push(Act::Save(d.clone()));
                }
            }
            Hot::Delete => {
                let id = self.draft.as_ref().and_then(|d| d.id.clone());
                if let Some(id) = id {
                    self.mode = Mode::List;
                    self.draft = None;
                    self.focus = Focus::None;
                    self.reset_caret_for(Focus::None);
                    self.acts.push(Act::Delete(id));
                }
            }
            Hot::Field(f) => {
                self.caret_at = self.now;
                match f {
                    Focus::Date => {
                        if self.focus == Focus::Date && self.pick == Pick::Date {
                            self.pick = Pick::None;
                        } else {
                            self.focus = Focus::Date;
                            self.reset_caret_for(Focus::Date);
                            self.open_pick(Pick::Date);
                        }
                    }
                    Focus::Time => {
                        if self.focus == Focus::Time && self.pick == Pick::Time {
                            self.pick = Pick::None;
                        } else {
                            self.focus = Focus::Time;
                            self.reset_caret_for(Focus::Time);
                            self.open_pick(Pick::Time);
                        }
                    }
                    Focus::Title => {
                        if self.focus != Focus::Title {
                            self.focus = Focus::Title;
                            self.reset_caret_for(Focus::Title);
                        }
                        self.pick = Pick::None;
                    }
                    Focus::Note => {
                        if self.focus != Focus::Note {
                            self.focus = Focus::Note;
                            self.reset_caret_for(Focus::Note);
                        }
                        self.pick = Pick::None;
                    }
                    Focus::None => {}
                }
            }
            Hot::Kind(idx) => {
                if let Some(kind) = KINDS.get(idx) {
                    if let Some(d) = &mut self.draft {
                        if d.kind != *kind {
                            d.kind = (*kind).to_string();
                            match d.kind.as_str() {
                                "anniv" => {
                                    d.remind = "none".into();
                                    d.time.clear();
                                    // 纪念日默认按年重复；农历日期同样支持每年（如农历生日）
                                    d.repeat = "yearly".into();
                                }
                                "memo" => {
                                    d.remind = "none".into();
                                    d.time.clear();
                                    d.repeat = "none".into();
                                }
                                "remind" => {
                                    d.remind = "both".into();
                                    if d.time.trim().is_empty() {
                                        d.time = self.default_time.clone();
                                    }
                                    d.repeat = "none".into();
                                }
                                _ => {
                                    if d.remind == "none" {
                                        d.remind = "popup".into();
                                    }
                                    if matches!(d.repeat.as_str(), "yearly" | "monthly" | "hourly") {
                                        d.repeat = "none".into();
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Hot::Cal(idx) => {
                if let Some(d) = &mut self.draft {
                    let cal = if idx == 1 { "lunar" } else { "solar" };
                    if d.cal != cal {
                        d.cal = cal.to_string();
                        if cal == "lunar" {
                            if let Some(dt) = parse_ymd(&d.date) {
                                let info = day_info(dt);
                                d.lm = info.lunar_month.clamp(1, 12) as u32;
                                d.ld = info.lunar_day.clamp(1, 30) as u32;
                            }
                            if matches!(d.repeat.as_str(), "daily" | "everyN" | "weekly" | "hourly") {
                                d.repeat = "none".into();
                            }
                        } else if let Some(dt) = parse_ymd(&d.date) {
                            // 农历切回公历：把所选农历月/日换算为从当前日期起最近一次对应公历日期
                            if let Some(nd) = lunar_to_solar(d.lm, d.ld, dt) {
                                d.date = crate::ui::day_key(nd);
                                if d.repeat == "monthly" {
                                    d.month_day = nd.d;
                                }
                            }
                        }
                    }
                }
            }
            Hot::Remind(idx) => {
                if let (Some(d), Some((k, _))) = (&mut self.draft, REMINDS.get(idx)) {
                    d.remind = (*k).to_string();
                }
            }
            Hot::Repeat(idx) => {
                if let (Some(d), Some((k, _))) = (&mut self.draft, REPEATS.get(idx)) {
                    // 农历仅支持 不重复 / 每月 / 每年（与插件 normalize_event 规则一致）
                    let lunar_ok = d.cal != "lunar" || matches!(*k, "none" | "monthly" | "yearly");
                    if lunar_ok && d.repeat != *k {
                        d.repeat = (*k).to_string();
                        match *k {
                            "weekly" => {
                                if !d.weekdays.iter().any(|x| *x) {
                                    if let Some(dt) = parse_ymd(&d.date) {
                                        d.weekdays[dt.weekday_sun0() as usize] = true;
                                    }
                                }
                            }
                            "monthly" => {
                                if let Some(dt) = parse_ymd(&d.date) {
                                    d.month_day = dt.d;
                                    let info = day_info(dt);
                                    d.ld = info.lunar_day.clamp(1, 30) as u32;
                                }
                            }
                            "hourly" => {
                                if d.remind == "none" {
                                    d.remind = "popup".into();
                                }
                            }
                            "yearly" | "daily" | "everyN" | "none" => {}
                            _ => {}
                        }
                    }
                }
            }
            Hot::Weekday(idx) => {
                if let Some(d) = &mut self.draft {
                    if let Some(dow) = WEEK_ORDER.get(idx).copied() {
                        let before = d.weekdays;
                        d.weekdays[dow] = !d.weekdays[dow];
                        if !d.weekdays.iter().any(|x| *x) {
                            d.weekdays = before;
                        }
                    }
                }
            }
            Hot::Quick(idx) => {
                if let Some(d) = &mut self.draft {
                    d.weekdays = [false; 7];
                    if idx == 0 {
                        for w in 1..=5 {
                            d.weekdays[w] = true;
                        }
                    } else {
                        d.weekdays[0] = true;
                        d.weekdays[6] = true;
                    }
                }
            }
            Hot::Step(st) => self.apply_step(st),
            Hot::PickOpen(p) => {
                self.caret_at = self.now;
                if self.pick == p {
                    self.pick = Pick::None;
                } else {
                    match p {
                        Pick::Date => {
                            self.focus = Focus::Date;
                            self.reset_caret_for(Focus::Date);
                            self.open_pick(p);
                        }
                        Pick::Time => {
                            self.focus = Focus::Time;
                            self.reset_caret_for(Focus::Time);
                            self.open_pick(p);
                        }
                        _ => {
                            self.focus = Focus::None;
                            self.reset_caret_for(Focus::None);
                            self.open_pick(p);
                        }
                    }
                }
            }
            Hot::CalNav(d) => {
                if self.pick == Pick::Date {
                    let (y, m) = self.pick_ym;
                    let total = (y as i64) * 12 + (m as i64 - 1) + d as i64;
                    let ny = total.div_euclid(12).clamp(1900, 2100) as i32;
                    let nm = total.rem_euclid(12) as u32 + 1;
                    self.pick_ym = (ny, nm);
                }
            }
            Hot::CalToday => {
                if self.pick == Pick::Date {
                    let t = self.today;
                    if let Some(d) = &mut self.draft {
                        d.date = crate::ui::day_key(t);
                        if d.repeat == "monthly" {
                            d.month_day = t.d;
                        }
                    }
                    self.pick_ym = (t.y, t.m);
                    self.pick = Pick::None;
                }
            }
            Hot::CalDay(i) => {
                if self.pick == Pick::Date {
                    let (y, m) = self.pick_ym;
                    let first = Date::new(y, m, 1);
                    let start = first.add_days(-(first.weekday_mon0() as i64));
                    let dt = start.add_days(i as i64);
                    if let Some(d) = &mut self.draft {
                        d.date = crate::ui::day_key(dt);
                        if d.repeat == "monthly" {
                            d.month_day = dt.d;
                        }
                    }
                    self.pick_ym = (dt.y, dt.m);
                    self.pick = Pick::None;
                }
            }
            Hot::PickItem(v) => {
                if let Some(d) = &mut self.draft {
                    match self.pick {
                        Pick::LunarMonth => d.lm = v.clamp(1, 12),
                        Pick::LunarDay | Pick::MonthlyLd => d.ld = v.clamp(1, 30),
                        Pick::MonthDay => d.month_day = v.clamp(1, 31),
                        _ => {}
                    }
                }
                self.pick = Pick::None;
            }
            Hot::TimeHour(h) => {
                let min = self.pick_time().1;
                if let Some(d) = &mut self.draft {
                    d.time = format!("{:02}:{:02}", h.min(23), min);
                }
                self.caret_at = self.now;
            }
            Hot::TimeMin(m) => {
                let hour = self.pick_time().0;
                if let Some(d) = &mut self.draft {
                    d.time = format!("{:02}:{:02}", hour, m.min(59));
                }
                self.pick = Pick::None;
                self.caret_at = self.now;
            }
            Hot::TimeClear => {
                if let Some(d) = &mut self.draft {
                    d.time.clear();
                }
                self.pick = Pick::None;
                self.caret_at = self.now;
            }
            _ => {}
        }
    }

    fn apply_step(&mut self, st: Step) {
        let Some(d) = &mut self.draft else { return };
        match st {
            Step::EveryNPrev => d.every_n = (d.every_n.saturating_sub(1)).max(2),
            Step::EveryNNext => d.every_n = (d.every_n + 1).min(99),
            Step::HMinPrev => d.hour_min = if d.hour_min == 0 { 59 } else { d.hour_min - 1 },
            Step::HMinNext => d.hour_min = (d.hour_min + 1) % 60,
            Step::HFromPrev => d.hour_from = d.hour_from.saturating_sub(1),
            Step::HFromNext => d.hour_from = (d.hour_from + 1).min(23),
            Step::HToPrev => d.hour_to = d.hour_to.saturating_sub(1).max(1),
            Step::HToNext => d.hour_to = (d.hour_to + 1).min(24),
        }
    }

    fn focus_slot(f: Focus) -> usize {
        match f {
            Focus::Title => 0,
            Focus::Date => 1,
            Focus::Time => 2,
            _ => 3,
        }
    }

    fn field_text(&self, f: Focus) -> Option<&str> {
        let d = self.draft.as_ref()?;
        match f {
            Focus::Title => Some(&d.title),
            Focus::Note => Some(&d.note),
            Focus::Date => Some(&d.date),
            Focus::Time => Some(&d.time),
            Focus::None => None,
        }
    }

    fn field_len(&self, f: Focus) -> usize {
        self.field_text(f).map(|s| s.chars().count()).unwrap_or(0)
    }

    /// 焦点切换 / 关闭编辑时重置光标到字段末尾并清除选区
    fn reset_caret_for(&mut self, f: Focus) {
        self.caret = self.field_len(f);
        self.sel_anchor = None;
        self.edit_scroll = 0.0;
        self.note_scroll = 0.0;
        self.drag_field = None;
    }

    /// 当前是否聚焦在可编辑文本字段（供宿主分派 Ctrl+A/C/V/X 等剪贴板快捷键）
    pub fn text_focus_active(&self) -> bool {
        self.text_editing()
    }

    /// 当前是否处于可编辑文本状态（编辑表单、无弹层遮挡、有文本焦点）
    fn text_editing(&self) -> bool {
        self.mode == Mode::Edit
            && self.popup.is_none()
            && self.confirm.is_none()
            && self.focus != Focus::None
            && self.draft.is_some()
    }

    /// 当前字段选中的字符区间（按 chars 计，左闭右开）
    fn sel_range(&self, f: Focus) -> Option<(usize, usize)> {
        if self.focus != f {
            return None;
        }
        let a = self.sel_anchor?;
        let len = self.field_len(f);
        let (s, e) = if a <= self.caret { (a, self.caret) } else { (self.caret, a) };
        let (s, e) = (s.min(len), e.min(len));
        if s < e { Some((s, e)) } else { None }
    }

    fn delete_range(&mut self, f: Focus, start: usize, end: usize) {
        let Some(d) = &mut self.draft else { return };
        let s = match f {
            Focus::Title => &mut d.title,
            Focus::Note => &mut d.note,
            Focus::Date => &mut d.date,
            Focus::Time => &mut d.time,
            Focus::None => return,
        };
        let (b0, b1) = (char_to_byte(s, start), char_to_byte(s, end));
        if b0 < b1 && b1 <= s.len() {
            s.replace_range(b0..b1, "");
        }
    }

    /// 鼠标点击位置映射到字符边界索引（备注多行时同时考虑行坐标 y）
    fn field_index_at(&self, f: Focus, x: f32, y: f32) -> Option<usize> {
        if f == Focus::Note && !self.note_lines.is_empty() {
            let mut best_i = 0usize;
            let mut best_dy = f32::MAX;
            for (i, _) in self.note_lines.iter().enumerate() {
                let cy = self.note_first_y + i as f32 * self.note_line_h - self.note_scroll + self.note_line_h * 0.5;
                let dy = (cy - y).abs();
                if dy < best_dy {
                    best_dy = dy;
                    best_i = i;
                }
            }
            let ln = &self.note_lines[best_i];
            let lx = (x - self.note_text_x).max(0.0);
            let mut best_col = 0usize;
            let mut best_dx = f32::MAX;
            for (j, bx) in ln.xs.iter().enumerate() {
                let d = (bx - lx).abs();
                if d < best_dx {
                    best_dx = d;
                    best_col = j;
                }
            }
            return Some(ln.start + best_col);
        }
        let g = self.field_geoms[Self::focus_slot(f)].as_ref()?;
        let total = *g.xs.last().unwrap_or(&0.0);
        let local = (x - g.x + g.scroll).clamp(0.0, total);
        let mut best = 0usize;
        let mut best_d = f32::MAX;
        for (i, bx) in g.xs.iter().enumerate() {
            let d = (bx - local).abs();
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        Some(best)
    }

    pub fn key_down(&mut self, vk: u32) -> bool {
        self.key_down_mod(vk, false, false)
    }

    pub fn key_down_mod(&mut self, vk: u32, shift: bool, ctrl: bool) -> bool {
        self.bump_toast();
        const VK_BACK: u32 = 0x08;
        const VK_RETURN: u32 = 0x0D;
        const VK_ESCAPE: u32 = 0x1B;
        const VK_END: u32 = 0x23;
        const VK_HOME: u32 = 0x24;
        const VK_LEFT: u32 = 0x25;
        const VK_RIGHT: u32 = 0x27;
        const VK_DELETE: u32 = 0x2E;
        if vk == VK_ESCAPE {
            if self.popup.is_some() {
                self.click(Hot::PopupAck);
                return true;
            }
            if self.confirm.is_some() {
                self.confirm = None;
                return true;
            }
            if self.pick != Pick::None {
                self.pick = Pick::None;
                return true;
            }
            if self.mode == Mode::Edit {
                self.click(Hot::Back);
                return true;
            }
            return false;
        }
        if vk == VK_RETURN {
            if self.popup.is_some() {
                self.click(Hot::PopupAck);
                return true;
            }
            if self.confirm.is_some() {
                self.click(Hot::ConfirmOk);
                return true;
            }
            if self.pick != Pick::None {
                self.pick = Pick::None;
                return true;
            }
            // 备注框内回车为换行（输入法组字中宿主已提前把按键交还输入法，不会走到这里）
            if self.mode == Mode::Edit && self.focus == Focus::Note {
                self.insert_free_char(Focus::Note, '\n');
                return true;
            }
            if self.mode == Mode::Edit {
                self.click(Hot::Save);
                return true;
            }
            return false;
        }
        if self.popup.is_some() || self.confirm.is_some() {
            return matches!(vk, VK_BACK | VK_DELETE | VK_LEFT | VK_RIGHT | VK_HOME | VK_END) && self.mode == Mode::Edit;
        }
        if self.mode != Mode::Edit || self.focus == Focus::None || self.draft.is_none() {
            return false;
        }
        let f = self.focus;
        let free = matches!(f, Focus::Title | Focus::Note);
        match vk {
            VK_BACK => {
                self.caret_at = self.now;
                if free {
                    if let Some((s, e)) = self.sel_range(f) {
                        self.delete_range(f, s, e);
                        self.caret = s;
                        self.sel_anchor = None;
                    } else {
                        let c = self.caret.min(self.field_len(f));
                        if c > 0 {
                            self.delete_range(f, c - 1, c);
                            self.caret = c - 1;
                        }
                    }
                } else {
                    if let Some(d) = &mut self.draft {
                        match f {
                            Focus::Date => {
                                d.date.pop();
                            }
                            Focus::Time => {
                                d.time.pop();
                            }
                            _ => {}
                        }
                    }
                    self.caret = self.field_len(f);
                    self.sel_anchor = None;
                    if f == Focus::Date {
                        if let Some(dt) = self.draft.as_ref().and_then(|d| parse_ymd(&d.date)) {
                            self.pick_ym = (dt.y, dt.m);
                        }
                    }
                }
                true
            }
            VK_DELETE => {
                self.caret_at = self.now;
                if free {
                    if let Some((s, e)) = self.sel_range(f) {
                        self.delete_range(f, s, e);
                        self.caret = s;
                        self.sel_anchor = None;
                    } else {
                        let len = self.field_len(f);
                        let c = self.caret.min(len);
                        if c < len {
                            self.delete_range(f, c, c + 1);
                        }
                    }
                }
                true
            }
            0x26 | 0x28 if f == Focus::Note => {
                // 上 / 下键按视觉行移动，尽量保持当前 x 位置
                self.caret_at = self.now;
                if !self.note_lines.is_empty() {
                    let c = self.caret.min(self.field_len(Focus::Note));
                    let (cur_l, cur_col) = note_caret_line_col(&self.note_lines, c);
                    let cur_x = self.note_lines[cur_l]
                        .xs
                        .get(cur_col)
                        .copied()
                        .unwrap_or(0.0);
                    let nl = if vk == 0x26 {
                        cur_l.saturating_sub(1)
                    } else {
                        (cur_l + 1).min(self.note_lines.len() - 1)
                    };
                    let next_ln = &self.note_lines[nl];
                    let mut best_col = 0usize;
                    let mut best_dx = f32::MAX;
                    for (j, bx) in next_ln.xs.iter().enumerate() {
                        let d = (*bx - cur_x).abs();
                        if d < best_dx {
                            best_dx = d;
                            best_col = j;
                        }
                    }
                    let target = (next_ln.start + best_col).min(next_ln.end);
                    if shift {
                        let a = self.sel_anchor.unwrap_or(c);
                        self.caret = target;
                        self.sel_anchor = if target == a { None } else { Some(a) };
                    } else {
                        self.caret = target;
                        self.sel_anchor = None;
                    }
                }
                true
            }
            VK_LEFT | VK_RIGHT | VK_HOME | VK_END if free => {
                self.caret_at = self.now;
                let len = self.field_len(f);
                let c = self.caret.min(len);
                let sel = self.sel_range(f);
                let target = if ctrl {
                    match vk {
                        VK_LEFT | VK_HOME => 0,
                        VK_RIGHT | VK_END => len,
                        _ => c,
                    }
                } else if f == Focus::Note && matches!(vk, VK_HOME | VK_END) && !self.note_lines.is_empty() {
                    // 多行备注中 Home / End 跳到当前视觉行行首 / 行尾（Ctrl+Home/End 仍为全文首尾）
                    let (ln_idx, _) = note_caret_line_col(&self.note_lines, c);
                    if vk == VK_HOME { self.note_lines[ln_idx].start } else { self.note_lines[ln_idx].end }
                } else {
                    match vk {
                        VK_LEFT => c.saturating_sub(1),
                        VK_RIGHT => (c + 1).min(len),
                        VK_HOME => 0,
                        VK_END => len,
                        _ => c,
                    }
                };
                if shift {
                    let a = self.sel_anchor.unwrap_or(c);
                    self.caret = target;
                    self.sel_anchor = if target == a { None } else { Some(a) };
                } else {
                    self.caret = if let Some((s, e)) = sel {
                        match vk {
                            VK_LEFT | VK_HOME => s,
                            VK_RIGHT | VK_END => e,
                            _ => target,
                        }
                    } else {
                        target
                    };
                    self.sel_anchor = None;
                }
                true
            }
            _ => false,
        }
    }

    /// Ctrl+A：全选当前自由文本框
    pub fn select_all(&mut self) -> bool {
        if !self.text_editing() || !matches!(self.focus, Focus::Title | Focus::Note) {
            return false;
        }
        let len = self.field_len(self.focus);
        self.caret = len;
        self.sel_anchor = if len > 0 { Some(0) } else { None };
        self.caret_at = self.now;
        true
    }

    /// 当前选区文本（无选区返回 None）
    pub fn selected_text(&self) -> Option<String> {
        if !self.text_editing() || !matches!(self.focus, Focus::Title | Focus::Note) {
            return None;
        }
        let f = self.focus;
        let (s, e) = self.sel_range(f)?;
        let t = self.field_text(f)?;
        Some(t[char_to_byte(t, s)..char_to_byte(t, e)].to_string())
    }

    /// Ctrl+X：剪切选区并返回被剪文本
    pub fn cut_selection(&mut self) -> Option<String> {
        if !self.text_editing() || !matches!(self.focus, Focus::Title | Focus::Note) {
            return None;
        }
        let f = self.focus;
        let (s, e) = self.sel_range(f)?;
        let text = self.selected_text()?;
        self.delete_range(f, s, e);
        self.caret = s;
        self.sel_anchor = None;
        self.caret_at = self.now;
        Some(text)
    }

    /// Ctrl+V：粘贴文本（替换选区；按字段过滤字符并限制长度）；返回是否处理了按键
    pub fn paste_text(&mut self, raw: &str) -> bool {
        if !self.text_editing() {
            return false;
        }
        let f = self.focus;
        let free = matches!(f, Focus::Title | Focus::Note);
        let max: usize = match f {
            Focus::Title => 80,
            Focus::Note => 500,
            Focus::Date => 10,
            Focus::Time => 5,
            Focus::None => return true,
        };
        let cleaned: String = if f == Focus::Note {
            // 备注支持多行：保留换行（CRLF 归一为 LF），制表符/其它控制字符转空格
            let norm = raw.replace("\r\n", "\n").replace('\r', "\n");
            norm.chars()
                .map(|c| if c == '\n' { '\n' } else if c == '\t' || c.is_control() { ' ' } else { c })
                .collect()
        } else if free {
            let norm = raw.replace("\r\n", "\n").replace('\r', "\n");
            norm.chars()
                .map(|c| if c == '\n' || c == '\t' || c.is_control() { ' ' } else { c })
                .collect()
        } else if f == Focus::Date {
            raw.chars().filter(|c| c.is_ascii_digit() || *c == '-').collect()
        } else {
            raw.chars().filter(|c| c.is_ascii_digit() || *c == ':').collect()
        };
        if cleaned.is_empty() {
            return true;
        }
        let len = self.field_len(f);
        let (from, to) = if free {
            if let Some((s, e)) = self.sel_range(f) {
                (s, e)
            } else {
                let c = self.caret.min(len);
                (c, c)
            }
        } else {
            (len, len)
        };
        let room = max.saturating_sub(len - (to - from));
        let insert: String = cleaned.chars().take(room).collect();
        if insert.is_empty() {
            return true;
        }
        let added = insert.chars().count();
        let Some(d) = &mut self.draft else { return true };
        let s = match f {
            Focus::Title => &mut d.title,
            Focus::Note => &mut d.note,
            Focus::Date => &mut d.date,
            Focus::Time => &mut d.time,
            Focus::None => return true,
        };
        if free {
            let (b0, b1) = (char_to_byte(s, from), char_to_byte(s, to));
            s.replace_range(b0..b1, &insert);
        } else {
            s.push_str(&insert);
        }
        self.caret = from + added;
        self.sel_anchor = None;
        self.caret_at = self.now;
        if f == Focus::Date {
            if let Some(dt) = self.draft.as_ref().and_then(|d| parse_ymd(&d.date)) {
                self.pick_ym = (dt.y, dt.m);
                if let Some(d) = &mut self.draft {
                    if d.repeat == "monthly" {
                        d.month_day = dt.d;
                    }
                }
            }
        }
        true
    }

    pub fn char_input(&mut self, ch: char) {
        if self.mode != Mode::Edit || self.popup.is_some() || self.confirm.is_some() || self.draft.is_none() {
            return;
        }
        // 换行统一由 key_down_mod(VK_RETURN) 插入；WM_CHAR 的 \r/\n 忽略以免重复换行
        if ch.is_control() {
            return;
        }
        let f = self.focus;
        if f == Focus::None {
            return;
        }
        let accept = match f {
            Focus::Title => true,
            Focus::Note => ch != '\t',
            Focus::Date => ch.is_ascii_digit() || ch == '-',
            Focus::Time => ch.is_ascii_digit() || ch == ':',
            Focus::None => false,
        };
        if !accept {
            return;
        }
        self.insert_free_char(f, ch);
    }

    fn insert_free_char(&mut self, f: Focus, ch: char) {
        let free = matches!(f, Focus::Title | Focus::Note);
        let max: usize = match f {
            Focus::Title => 80,
            Focus::Note => 500,
            Focus::Date => 10,
            Focus::Time => 5,
            Focus::None => return,
        };
        self.caret_at = self.now;
        let len = self.field_len(f);
        let (from, to) = if free {
            if let Some((s, e)) = self.sel_range(f) {
                (s, e)
            } else {
                let c = self.caret.min(len);
                (c, c)
            }
        } else {
            (len, len)
        };
        if len - (to - from) + 1 > max {
            return;
        }
        let Some(d) = &mut self.draft else { return };
        let s = match f {
            Focus::Title => &mut d.title,
            Focus::Note => &mut d.note,
            Focus::Date => &mut d.date,
            Focus::Time => &mut d.time,
            Focus::None => return,
        };
        if free {
            let (b0, b1) = (char_to_byte(s, from), char_to_byte(s, to));
            let mut buf = [0u8; 4];
            s.replace_range(b0..b1, ch.encode_utf8(&mut buf));
            self.caret = from + 1;
        } else {
            s.push(ch);
            self.caret = len + 1;
        }
        self.sel_anchor = None;
        if f == Focus::Date {
            if let Some(dt) = self.draft.as_ref().and_then(|d| parse_ymd(&d.date)) {
                self.pick_ym = (dt.y, dt.m);
                if let Some(d) = &mut self.draft {
                    if d.repeat == "monthly" {
                        d.month_day = dt.d;
                    }
                }
            }
        }
    }

    pub fn wheel(&mut self, delta: f32) -> bool {
        if self.popup.is_some() || self.confirm.is_some() {
            return true;
        }
        if self.pick != Pick::None {
            // 滚动表单时收起选择弹层，避免锚点错位
            self.pick = Pick::None;
            return true;
        }
        match self.mode {
            Mode::List => {
                self.list_scroll = (self.list_scroll - delta * 0.4).clamp(0.0, self.list_max);
                self.hover = self.hit(self.pointer.0, self.pointer.1);
                true
            }
            Mode::Edit => {
                if self.hit(self.pointer.0, self.pointer.1) == Some(Hot::Field(Focus::Note))
                    && self.note_scroll_max > 0.5
                {
                    self.note_scroll = (self.note_scroll - delta * 0.4).clamp(0.0, self.note_scroll_max);
                    return true;
                }
                if self.form_max > 0.5 {
                    self.form_scroll = (self.form_scroll - delta * 0.4).clamp(0.0, self.form_max);
                    self.hover = self.hit(self.pointer.0, self.pointer.1);
                }
                true
            }
        }
    }

    pub fn take_acts(&mut self) -> Vec<Act> {
        std::mem::take(&mut self.acts)
    }

    // ----------------------------------------------------------------------
    // 绘制
    // ----------------------------------------------------------------------

    pub fn draw(&mut self, p: &Painter, s: &DrawingSession) {
        self.hots.clear();
        self.hot_clip = None;
        self.bump_toast();
        if !self.opened && self.popup.is_none() {
            return;
        }
        crate::ui::begin_glass_frame(WIN_W, WIN_H, self.pointer);
        // 窗口底色：与主面板一致（预设皮肤渐变 / 自定义图片 cover + 可读性底衬，统一 10px 圆角透明）
        crate::ui::draw_panel_backdrop(p, s, WIN_W, WIN_H);
        self.draw_header(p, s);
        match self.mode {
            Mode::List => self.draw_list(p, s),
            Mode::Edit => self.draw_editor(p, s),
        }
        // 日期 / 时间 / 下拉选择弹层（浮在表单之上，位于提示与弹窗之下）
        if self.mode == Mode::Edit && self.pick != Pick::None && self.confirm.is_none() && self.popup.is_none() {
            self.draw_picker(p, s);
        }
        // 轻提示
        if let Some((msg, _t)) = self.toast.clone() {
            let ts = Ts::new(12.0, W_NORMAL, 0.0);
            let tw = p.text_width(&ts, &msg);
            let w = (tw + 32.0).min(CW);
            let x = (WIN_W - w) / 2.0;
            let y = WIN_H - 64.0;
            p.shadow_rrect(s, x, y, w, 34.0, 17.0, 8.0, 4.0, pal().shadow(0.18));
            p.fill_rrect(s, x, y, w, 34.0, 17.0, if is_dark() { ColorF::from_rgb8(0x35, 0x3c, 0x48) } else { ColorF::from_rgb8(0x2c, 0x31, 0x39) });
            let th = p.text_height(&ts);
            p.text_center(s, WIN_W / 2.0, y + (34.0 - th) / 2.0, &msg, &ts, WHITE);
        }
        // 完成确认框
        if let Some(c) = self.confirm.clone() {
            self.draw_confirm(p, s, &c);
        }
        // 提醒弹窗
        if let Some(pop) = self.popup.clone() {
            self.draw_popup(p, s, &pop);
        }
        // 无边框记事窗口圆角外轮廓描边，避免浅色背景下边缘融入桌面
        crate::ui::draw_window_border(p, s, WIN_W, WIN_H);
    }

    fn draw_header(&mut self, p: &Painter, s: &DrawingSession) {
        // 标题栏拖动区域（按钮后登记会覆盖）
        self.add_hot(Hot::Titlebar, 0.0, 0.0, WIN_W - 60.0, 56.0);
        // 关闭按钮
        self.add_hot(Hot::Close, WIN_W - 52.0, 10.0, 36.0, 32.0);
        if self.hovered(Hot::Close) {
            p.fill_rrect(s, WIN_W - 52.0, 10.0, 36.0, 32.0, 8.0, pal().hover(0.07));
        }
        p.icon(s, &icons::CLOSE, WIN_W - 43.0, 19.0, 14.0, mix(pal().text2, pal().text, if self.hovered(Hot::Close) { 1.0 } else { 0.0 }));

        match self.mode {
            Mode::List => {
                let t_title = Ts::new(18.0, W_BOLD, 0.0).ls(0.3);
                p.text(s, PAD, 9.0, "记事", &t_title, pal().text);
                let sub = date_cn(self.today);
                let t_sub = Ts::new(11.5, W_NORMAL, 0.0);
                p.text(s, PAD, 34.0, &sub, &t_sub, pal().text3);
            }
            Mode::Edit => {
                self.add_hot(Hot::Back, 14.0, 10.0, 72.0, 34.0);
                if self.hovered(Hot::Back) {
                    p.fill_rrect(s, 14.0, 10.0, 72.0, 34.0, 9.0, pal().hover(0.06));
                }
                let t_back = Ts::new(13.0, W_MEDIUM, 0.0);
                p.icon(s, &icons::CHEV_LEFT, 20.0, 19.0, 16.0, pal().text2);
                p.text(s, 38.0, 19.0, "返回", &t_back, pal().text2);
                let editing = self.draft.as_ref().and_then(|d| d.id.as_ref()).is_some();
                let title = if editing { "编辑记事" } else { "新建记事" };
                let t_title = Ts::new(16.0, W_BOLD, 0.0);
                p.text_center(s, WIN_W / 2.0, 16.0, title, &t_title, pal().text);
            }
        }
    }

    fn filtered_indices(&self) -> Vec<usize> {
        let f = self.filter;
        self.items
            .iter()
            .enumerate()
            .filter(|(_, it)| match f {
                Filter::All => true,
                Filter::Todo => it.kind == "todo",
                Filter::Remind => it.kind == "remind",
                Filter::Anniv => it.kind == "anniv",
                Filter::Memo => it.kind == "memo",
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn draw_list(&mut self, p: &Painter, s: &DrawingSession) {
        // 顶部：筛选 chips + 新建按钮
        let row_y = 62.0f32;
        let t_chip = Ts::new(12.0, W_MEDIUM, 0.0);
        let mut x = PAD;
        for (f, label) in FILTERS {
            let w = p.text_width(&t_chip, label) + 20.0;
            self.add_hot(Hot::Filter(f), x, row_y, w, 30.0);
            let active = self.filter == f;
            let bg = if active {
                pal().accent_soft
            } else if self.hovered(Hot::Filter(f)) {
                pal().chip_soft_hover
            } else {
                pal().chip_soft
            };
            p.fill_rrect(s, x, row_y, w, 30.0, 9.0, bg);
            if active {
                p.inset_border(s, x, row_y, w, 30.0, 9.0, pal().accent_border, 1.0);
            }
            let th = p.text_height(&t_chip);
            p.text_center(s, x + w / 2.0, row_y + (30.0 - th) / 2.0, label, &t_chip, if active { pal().accent_text } else { pal().text2 });
            x += w + 7.0;
        }
        // 新建按钮
        let (bw, bh) = (86.0f32, 32.0f32);
        let bx = WIN_W - PAD - bw;
        let by = row_y - 1.0;
        self.add_hot(Hot::Add, bx, by, bw, bh);
        let hov = if self.hovered(Hot::Add) { pal().accent_hover } else { pal().accent };
        p.fill_rrect(s, bx, by, bw, bh, 9.0, hov);
        p.icon(s, &icons::PLUS, bx + 11.0, by + 8.0, 16.0, WHITE);
        let t_add = Ts::new(12.5, W_SEMI, 0.0);
        let th = p.text_height(&t_add);
        p.text(s, bx + 31.0, by + (bh - th) / 2.0, "新建", &t_add, WHITE);

        // 列表区
        let list_top = 106.0f32;
        let clip = Rect::from_xywh(0.0, list_top, WIN_W, WIN_H - list_top - 10.0);
        let idxs = self.filtered_indices();
        let card_h = 68.0f32;
        let gap = 8.0f32;
        let head_h = 28.0f32;

        // 先计算总高度（分组标题 + 卡片）
        let mut total = 8.0f32;
        let mut last_group = String::new();
        for &i in &idxs {
            let it = &self.items[i];
            if it.group != last_group {
                total += head_h;
                last_group = it.group.clone();
            }
            total += card_h + gap;
        }
        if idxs.is_empty() {
            total = 200.0;
        }
        let view_h = WIN_H - list_top - 10.0;
        self.list_max = (total + 10.0 - view_h).max(0.0);
        self.list_scroll = self.list_scroll.clamp(0.0, self.list_max);
        let scroll = self.list_scroll;
        self.hot_clip = Some(clip);

        s.with_clip(&clip, || {
            if idxs.is_empty() {
                let mut y = list_top + 60.0;
                let cx = WIN_W / 2.0;
                let cy = y + 32.0;
                p.fill_ellipse(s, cx, cy, 34.0, 34.0, pal().accent_soft);
                p.icon(s, &icons::NOTE, cx - 14.0, cy - 14.0, 28.0, pal().accent_text);
                y = cy + 54.0;
                let empty_msg = match self.filter {
                    Filter::All => "还没有记事，点右上角「新建」记一条吧",
                    Filter::Todo => "没有待办事项",
                    Filter::Remind => "没有提醒事项",
                    Filter::Anniv => "还没有纪念日",
                    Filter::Memo => "还没有备忘",
                };
                let t = Ts::new(13.0, W_NORMAL, 0.0);
                let th = p.text_height(&t);
                p.text_center(s, cx, y, empty_msg, &t, pal().text3);
                let _ = th;
                return;
            }
            let mut y = list_top + 8.0 - scroll;
            let mut last_group = String::new();
            for &i in &idxs {
                let it = self.items[i].clone();
                if it.group != last_group {
                    let gname = match it.group.as_str() {
                        "overdue" => "已逾期",
                        "today" => "今天",
                        "upcoming" => "即将到来",
                        "anniv" => "纪念日",
                        "memo" => "全部备忘",
                        "done" => "已完成",
                        _ => "",
                    };
                    let tg = Ts::new(12.0, W_SEMI, 0.0).ls(0.3);
                    let gh = p.text_height(&tg);
                    if y + head_h > list_top - 30.0 && y < WIN_H {
                        let gc = if it.group == "overdue" { pal().rest } else { pal().text3 };
                        p.text(s, PAD + 2.0, y + (head_h - gh) / 2.0 + 2.0, gname, &tg, gc);
                    }
                    y += head_h;
                    last_group = it.group.clone();
                }
                let card_y = y;
                y += card_h + gap;
                if card_y + card_h < list_top - 2.0 || card_y > WIN_H + 2.0 {
                    continue;
                }
                self.draw_card(p, s, i, &it, card_y, card_h);
            }
        });
        self.hot_clip = None;
    }

    fn draw_card(&mut self, p: &Painter, s: &DrawingSession, i: usize, it: &Item, y: f32, h: f32) {
        let x = PAD;
        let w = CW;
        let hovered = self.hovered(Hot::Item(i));
        self.add_hot(Hot::Item(i), x, y, w, h);
        // 卡片底（液态玻璃开启时走玻璃表面）
        p.shadow_rrect(s, x, y + 1.0, w, h, 14.0, 6.0, 3.0, pal().shadow(0.06));
        crate::ui::fill_card(p, s, x, y, w, h, 14.0);
        if hovered {
            p.fill_rrect(s, x, y, w, h, 14.0, pal().hover(0.035));
        }
        p.inset_border(s, x, y, w, h, 14.0, pal().line(0.07), 1.0);
        if it.group == "overdue" {
            // 左侧细条提示逾期
            p.fill_rrect(s, x, y + 12.0, 3.0, h - 24.0, 1.5, pal().rest);
        }

        // 类型图标圆底（已完成的待办用对勾，未完成的待办用空勾选框）
        let is_done = it.group == "done";
        let cx = x + 16.0;
        let cy = y + h / 2.0;
        let icon_soft = if is_done {
            pal().chip_soft
        } else {
            kind_soft(&it.kind)
        };
        let icon_fg = if is_done {
            pal().text3
        } else {
            kind_color(&it.kind)
        };
        p.fill_ellipse(s, cx + 13.0, cy, 14.0, 14.0, icon_soft);
        let icon = if is_done && it.kind == "todo" { &icons::CHECK } else { kind_icon(&it.kind) };
        p.icon(s, icon, cx + 5.0, cy - 8.0, 16.0, icon_fg);

        let text_left = x + 50.0;
        // 待办卡片右侧只有「完成/恢复」一个按钮并垂直居中；状态标签跟在标题后面同行显示，避免上下叠罗汉
        let (bw, bh) = (56.0f32, 28.0f32);
        let bx = x + w - 14.0 - bw;
        let by = y + (h - bh) / 2.0;
        let text_right = if it.kind == "todo" { bx - 10.0 } else { x + w - 14.0 };

        // 第一行：标题 + 紧随其后的状态标签
        let tag = match it.group.as_str() {
            "overdue" => format!("逾期 {} 天", it.days.unwrap_or(1)),
            "today" => "今天".into(),
            "upcoming" => format!("{} 天后", it.days.unwrap_or(1)),
            "anniv" => {
                let d = it.days.unwrap_or(0);
                if d == 0 {
                    "今天".into()
                } else {
                    format!("{d} 天后")
                }
            }
            "memo" => "备忘".into(),
            "done" => "已完成".into(),
            _ => String::new(),
        };
        let t_tag = Ts::new(10.5, W_SEMI, 0.0);
        let tag_w = if tag.is_empty() { 0.0 } else { p.text_width(&t_tag, &tag) + 16.0 };
        let tag_h = 19.0f32;
        let title_max = if tag.is_empty() {
            (text_right - text_left).max(30.0)
        } else {
            (text_right - text_left - tag_w - 8.0).max(30.0)
        };
        let t_name = Ts::new(15.0, W_SEMI, 0.0);
        let name_color = if is_done { pal().text3 } else { pal().text };
        let th_name = p.text_height(&t_name);
        let name_y = y + 10.0;
        let nw = p.text_trim(s, text_left, name_y, title_max, &it.title, &t_name, name_color);
        if is_done && nw > 0.0 {
            // 已完成名称加删除线
            let ly = name_y + th_name / 2.0;
            p.fill_rect(s, text_left, ly, nw, 1.2, pal().text3);
        }
        if !tag.is_empty() {
            let tag_x = text_left + nw + 8.0;
            let tag_y = name_y + (th_name - tag_h) / 2.0;
            let tag_bg = match it.group.as_str() {
                "overdue" => ColorF::new(pal().rest.r, pal().rest.g, pal().rest.b, 0.12),
                "today" => pal().accent_soft,
                _ => pal().chip_soft,
            };
            let tag_fg = match it.group.as_str() {
                "overdue" => pal().rest,
                "today" => pal().accent_text,
                "done" => pal().text3,
                _ => pal().text2,
            };
            p.fill_rrect(s, tag_x, tag_y, tag_w, tag_h, tag_h / 2.0, tag_bg);
            let th = p.text_height(&t_tag);
            p.text_center(s, tag_x + tag_w / 2.0, tag_y + (tag_h - th) / 2.0, &tag, &t_tag, tag_fg);
        }

        // 第二行：日期时间 · 重复 · 提醒（整行可用到按钮左侧）
        let mut parts: Vec<String> = Vec::new();
        if it.group == "done" {
            let k = it.key.as_deref().unwrap_or(&it.date);
            parts.push(format!("完成于 {}", short_date(k)));
        } else {
            let dpart = if it.group == "today" {
                if it.time.is_empty() {
                    "全天".to_string()
                } else {
                    it.time.clone()
                }
            } else if it.time.is_empty() {
                short_date(&it.date)
            } else {
                format!("{} {}", short_date(&it.date), it.time)
            };
            parts.push(dpart);
            if it.group != "anniv" {
                let rl = repeat_label(&it.repeat);
                if !rl.is_empty() {
                    parts.push(rl);
                }
            }
            if it.remind != "none" {
                parts.push(remind_label(&it.remind).to_string());
            }
        }
        let meta = parts.join(" · ");
        let t_meta = Ts::new(11.5, W_NORMAL, 0.0);
        p.text_trim(s, text_left, y + 37.0, (text_right - text_left).max(40.0), &meta, &t_meta, pal().text3);

        // 待办完成 / 恢复按钮（右侧垂直居中）
        if it.kind == "todo" {
            let hot = Hot::DoneBtn(i);
            self.add_hot(hot, bx, by, bw, bh);
            let hov = self.hovered(hot);
            let bh2 = if is_done {
                if hov {
                    pal().accent_soft_hover
                } else {
                    pal().chip_soft
                }
            } else if hov {
                pal().accent_hover
            } else {
                pal().accent
            };
            p.fill_rrect(s, bx, by, bw, bh, 8.0, bh2);
            let t_btn = Ts::new(12.0, W_SEMI, 0.0);
            let label = if is_done { "恢复" } else { "完成" };
            let th = p.text_height(&t_btn);
            p.text_center(
                s,
                bx + bw / 2.0,
                by + (bh - th) / 2.0,
                label,
                &t_btn,
                if is_done { pal().accent_text } else { WHITE },
            );
        }
    }

    fn draw_editor(&mut self, p: &Painter, s: &DrawingSession) {
        let Some(d) = self.draft.clone() else {
            self.mode = Mode::List;
            return;
        };
        // 底部操作栏（固定）
        let bar_y = WIN_H - 64.0;
        let editing = d.id.is_some();
        if editing {
            self.add_hot(Hot::Delete, PAD, bar_y, 84.0, 40.0);
            if self.hovered(Hot::Delete) {
                p.fill_rrect(s, PAD, bar_y, 84.0, 40.0, 10.0, ColorF::new(pal().rest.r, pal().rest.g, pal().rest.b, 0.10));
            }
            let t_del = Ts::new(13.0, W_MEDIUM, 0.0);
            p.icon(s, &icons::TRASH, PAD + 8.0, bar_y + 11.0, 17.0, pal().rest);
            let th = p.text_height(&t_del);
            p.text(s, PAD + 31.0, bar_y + (40.0 - th) / 2.0, "删除", &t_del, pal().rest);
        }
        // 取消
        let (cw, ch) = (84.0f32, 40.0f32);
        let save_w = 100.0f32;
        let sx = WIN_W - PAD - save_w;
        let cx = sx - 10.0 - cw;
        self.add_hot(Hot::Cancel, cx, bar_y, cw, ch);
        let ch2 = if self.hovered(Hot::Cancel) { pal().chip_soft_hover } else { pal().chip_soft };
        p.fill_rrect(s, cx, bar_y, cw, ch, 10.0, ch2);
        let t_btn = Ts::new(13.0, W_MEDIUM, 0.0);
        let th = p.text_height(&t_btn);
        p.text_center(s, cx + cw / 2.0, bar_y + (ch - th) / 2.0, "取消", &t_btn, pal().text2);
        // 保存
        self.add_hot(Hot::Save, sx, bar_y, save_w, ch);
        let sbg = if self.hovered(Hot::Save) { pal().accent_hover } else { pal().accent };
        p.fill_rrect(s, sx, bar_y, save_w, ch, 10.0, sbg);
        p.text_center(s, sx + save_w / 2.0, bar_y + (ch - th) / 2.0, "保存", &t_btn, WHITE);

        // 表单区（可滚动）
        let top = 58.0f32;
        let clip = Rect::from_xywh(0.0, top, WIN_W, bar_y - top - 6.0);
        let view_h = bar_y - top - 6.0;
        let lx = PAD;
        let ctrl_x = PAD + 58.0;
        let ctrl_w = WIN_W - PAD - ctrl_x;
        let t_label = Ts::new(12.5, W_MEDIUM, 0.0);
        // 预估内容高度
        let content_h = self.form_height(&d, p);
        self.form_max = (content_h - view_h).max(0.0);
        self.form_scroll = self.form_scroll.clamp(0.0, self.form_max);
        let scroll = self.form_scroll;
        self.hot_clip = Some(clip);

        s.with_clip(&clip, || {
            let mut y = top + 6.0 - scroll;
            let label = |p: &Painter, s: &DrawingSession, y: f32, text: &str| {
                let th = p.text_height(&t_label);
                p.text(s, lx, y + (40.0 - th) / 2.0, text, &t_label, pal().text3);
            };

            // 1) 名称
            label(p, s, y, "名称");
            self.add_hot(Hot::Field(Focus::Title), ctrl_x, y, ctrl_w, 42.0);
            self.draw_input(p, s, Focus::Title, ctrl_x, y, ctrl_w, 42.0, &d.title, "要做什么？", self.focus == Focus::Title, 15.0);
            y += 42.0 + 14.0;

            // 2) 类型
            label(p, s, y, "类型");
            let mut cx = ctrl_x;
            let t_chip = Ts::new(12.5, W_MEDIUM, 0.0);
            for (i, k) in KINDS.iter().enumerate() {
                let lab = kind_label(k);
                let w = p.text_width(&t_chip, lab) + 24.0;
                let active = d.kind == *k;
                let hot = Hot::Kind(i);
                self.add_hot(hot, cx, y + 4.0, w, 32.0);
                let bg = if active {
                    kind_soft(k)
                } else if self.hovered(hot) {
                    pal().chip_soft_hover
                } else {
                    pal().chip_soft
                };
                p.fill_rrect(s, cx, y + 4.0, w, 32.0, 9.0, bg);
                if active {
                    let c = kind_color(k);
                    p.inset_border(s, cx, y + 4.0, w, 32.0, 9.0, ColorF::new(c.r, c.g, c.b, 0.55), 1.2);
                }
                let th = p.text_height(&t_chip);
                p.text_center(s, cx + w / 2.0, y + 4.0 + (32.0 - th) / 2.0, lab, &t_chip, if active { kind_color(k) } else { pal().text2 });
                cx += w + 8.0;
            }
            y += 42.0 + 14.0;

            // 3) 日期
            label(p, s, y, "日期");
            let mut dx = ctrl_x;
            // 公历 / 农历
            for (i, lab) in ["公历", "农历"].iter().enumerate() {
                let w = 46.0f32;
                let active = (d.cal == "lunar") == (i == 1);
                let hot = Hot::Cal(i);
                self.add_hot(hot, dx, y + 5.0, w, 30.0);
                let bg = if active {
                    pal().accent_soft
                } else if self.hovered(hot) {
                    pal().chip_soft_hover
                } else {
                    pal().chip_soft
                };
                p.fill_rrect(s, dx, y + 5.0, w, 30.0, 8.0, bg);
                if active {
                    p.inset_border(s, dx, y + 5.0, w, 30.0, 8.0, pal().accent_border, 1.0);
                }
                let th = p.text_height(&t_chip);
                p.text_center(s, dx + w / 2.0, y + 5.0 + (30.0 - th) / 2.0, lab, &t_chip, if active { pal().accent_text } else { pal().text2 });
                dx += w + 6.0;
            }
            dx += 4.0;
            if d.cal == "lunar" {
                // 农历月 / 日：下拉选择
                let (bw, bh, by2) = (78.0f32, 36.0f32, y + 3.0);
                let hm = Hot::PickOpen(Pick::LunarMonth);
                self.add_hot(hm, dx, by2, bw, bh);
                self.pick_btn(p, s, dx, by2, bw, bh, lunar_month_name(d.lm), self.pick == Pick::LunarMonth, self.hovered(hm));
                if self.pick == Pick::LunarMonth {
                    self.pick_anchor = Rect::from_xywh(dx, by2, bw, bh);
                }
                dx += bw + 8.0;
                let hd = Hot::PickOpen(Pick::LunarDay);
                self.add_hot(hd, dx, by2, bw, bh);
                self.pick_btn(p, s, dx, by2, bw, bh, lunar_day_name(d.ld), self.pick == Pick::LunarDay, self.hovered(hd));
                if self.pick == Pick::LunarDay {
                    self.pick_anchor = Rect::from_xywh(dx, by2, bw, bh);
                }
            } else {
                let iw = 150.0f32;
                let dfocused = self.focus == Focus::Date;
                self.add_hot(Hot::Field(Focus::Date), dx, y + 3.0, iw, 36.0);
                self.draw_input(p, s, Focus::Date, dx, y + 3.0, iw, 36.0, &d.date, "YYYY-MM-DD", dfocused, 13.5);
                // 下拉箭头：提示点击弹出月历
                p.icon(s, &icons::CHEV_DOWN, dx + iw - 24.0, y + 3.0 + 12.0, 12.0, if dfocused { pal().accent_text } else { pal().text3 });
                if self.pick == Pick::Date {
                    self.pick_anchor = Rect::from_xywh(dx, y + 3.0, iw, 36.0);
                }
            }
            y += 42.0 + 14.0;

            // 4) 提醒时间
            label(p, s, y, "时间");
            let iw = 110.0f32;
            let tfocused = self.focus == Focus::Time;
            self.add_hot(Hot::Field(Focus::Time), ctrl_x, y + 3.0, iw, 36.0);
            self.draw_input(p, s, Focus::Time, ctrl_x, y + 3.0, iw, 36.0, &d.time, "HH:MM", tfocused, 13.5);
            p.icon(s, &icons::CHEV_DOWN, ctrl_x + iw - 24.0, y + 3.0 + 12.0, 12.0, if tfocused { pal().accent_text } else { pal().text3 });
            if self.pick == Pick::Time {
                self.pick_anchor = Rect::from_xywh(ctrl_x, y + 3.0, iw, 36.0);
            }
            let t_hint = Ts::new(11.5, W_NORMAL, 0.0);
            let hint = format!("留空 = 全天（默认 {} 提醒）", self.default_time);
            let th = p.text_height(&t_hint);
            p.text(s, ctrl_x + iw + 10.0, y + 3.0 + (36.0 - th) / 2.0, &hint, &t_hint, pal().text3);
            y += 42.0 + 14.0;

            // 5) 提醒方式
            label(p, s, y, "提醒");
            let mut rx = ctrl_x;
            for (i, (k, lab)) in REMINDS.iter().enumerate() {
                let w = p.text_width(&t_chip, lab) + 20.0;
                let active = d.remind == *k;
                let hot = Hot::Remind(i);
                self.add_hot(hot, rx, y + 5.0, w, 30.0);
                let bg = if active {
                    pal().accent_soft
                } else if self.hovered(hot) {
                    pal().chip_soft_hover
                } else {
                    pal().chip_soft
                };
                p.fill_rrect(s, rx, y + 5.0, w, 30.0, 8.0, bg);
                if active {
                    p.inset_border(s, rx, y + 5.0, w, 30.0, 8.0, pal().accent_border, 1.0);
                }
                let th = p.text_height(&t_chip);
                p.text_center(s, rx + w / 2.0, y + 5.0 + (30.0 - th) / 2.0, lab, &t_chip, if active { pal().accent_text } else { pal().text2 });
                rx += w + 8.0;
            }
            y += 42.0 + 14.0;

            // 6) 重复
            label(p, s, y, "重复");
            let mut px = ctrl_x;
            let t_rep = Ts::new(11.5, W_MEDIUM, 0.0);
            for (i, (k, lab)) in REPEATS.iter().enumerate() {
                // 农历仅支持 不重复 / 每月 / 每年
                if d.cal == "lunar" && !matches!(*k, "none" | "monthly" | "yearly") {
                    continue;
                }
                let w = p.text_width(&t_rep, lab) + 15.0;
                let active = d.repeat == *k;
                let hot = Hot::Repeat(i);
                self.add_hot(hot, px, y + 5.0, w, 30.0);
                let bg = if active {
                    pal().accent_soft
                } else if self.hovered(hot) {
                    pal().chip_soft_hover
                } else {
                    pal().chip_soft
                };
                p.fill_rrect(s, px, y + 5.0, w, 30.0, 8.0, bg);
                if active {
                    p.inset_border(s, px, y + 5.0, w, 30.0, 8.0, pal().accent_border, 1.0);
                }
                let th = p.text_height(&t_rep);
                p.text_center(s, px + w / 2.0, y + 5.0 + (30.0 - th) / 2.0, lab, &t_rep, if active { pal().accent_text } else { pal().text2 });
                px += w + 5.0;
            }
            y += 42.0 + 10.0;

            // 7) 重复细则
            match d.repeat.as_str() {
                "none" => {
                    let t = Ts::new(12.0, W_NORMAL, 0.0);
                    p.text(s, ctrl_x, y + 8.0, "仅这一天", &t, pal().text3);
                }
                "daily" => {
                    let t = Ts::new(12.0, W_NORMAL, 0.0);
                    p.text(s, ctrl_x, y + 8.0, "每天重复", &t, pal().text3);
                }
                "everyN" => {
                    let mut x = ctrl_x;
                    self.step_btn(p, s, x, y, Step::EveryNPrev, "−");
                    x += 30.0;
                    let t_val = Ts::new(13.0, W_SEMI, 0.0);
                    p.text_center(s, x + 24.0, y + 6.0, &format!("{}", d.every_n), &t_val, pal().text);
                    x += 48.0;
                    self.step_btn(p, s, x, y, Step::EveryNNext, "＋");
                    x += 34.0;
                    let t = Ts::new(12.5, W_NORMAL, 0.0);
                    p.text(s, x, y + 7.0, "天一次（至少 2 天）", &t, pal().text3);
                }
                "weekly" => {
                    let mut x = ctrl_x;
                    let t_wd = Ts::new(12.0, W_SEMI, 0.0);
                    for (pos, dow) in WEEK_ORDER.iter().enumerate() {
                        let (sw, sh) = (26.0f32, 28.0f32);
                        let hot = Hot::Weekday(pos);
                        self.add_hot(hot, x, y + 1.0, sw, sh);
                        let active = d.weekdays[*dow];
                        let bg = if active {
                            pal().accent
                        } else if self.hovered(hot) {
                            pal().chip_soft_hover
                        } else {
                            pal().chip_soft
                        };
                        p.fill_ellipse(s, x + sw / 2.0, y + 1.0 + sh / 2.0, sw / 2.0, sh / 2.0, bg);
                        let th = p.text_height(&t_wd);
                        p.text_center(s, x + sw / 2.0, y + 1.0 + (sh - th) / 2.0, WEEK_CN[pos], &t_wd, if active { WHITE } else { pal().text2 });
                        x += sw + 4.0;
                    }
                    x += 4.0;
                    for (qi, lab) in ["工作日", "周末"].iter().enumerate() {
                        let w = p.text_width(&t_rep, lab) + 14.0;
                        let hot = Hot::Quick(qi);
                        self.add_hot(hot, x, y + 2.0, w, 26.0);
                        let bg = if self.hovered(hot) { pal().chip_soft_hover } else { pal().chip_soft };
                        p.fill_rrect(s, x, y + 2.0, w, 26.0, 8.0, bg);
                        let th = p.text_height(&t_rep);
                        p.text_center(s, x + w / 2.0, y + 2.0 + (26.0 - th) / 2.0, lab, &t_rep, pal().text2);
                        x += w + 5.0;
                    }
                }
                "monthly" => {
                    let mut x = ctrl_x;
                    let t = Ts::new(12.5, W_NORMAL, 0.0);
                    if d.cal == "lunar" {
                        p.text(s, x, y + 8.0, "农历每月", &t, pal().text3);
                        x += 62.0;
                        let hot = Hot::PickOpen(Pick::MonthlyLd);
                        self.add_hot(hot, x, y, 76.0, 30.0);
                        self.pick_btn(p, s, x, y, 76.0, 30.0, lunar_day_name(d.ld), self.pick == Pick::MonthlyLd, self.hovered(hot));
                        if self.pick == Pick::MonthlyLd {
                            self.pick_anchor = Rect::from_xywh(x, y, 76.0, 30.0);
                        }
                    } else {
                        p.text(s, x, y + 8.0, "每月", &t, pal().text3);
                        x += 38.0;
                        let hot = Hot::PickOpen(Pick::MonthDay);
                        self.add_hot(hot, x, y, 84.0, 30.0);
                        self.pick_btn(p, s, x, y, 84.0, 30.0, &format!("{} 日", d.month_day), self.pick == Pick::MonthDay, self.hovered(hot));
                        if self.pick == Pick::MonthDay {
                            self.pick_anchor = Rect::from_xywh(x, y, 84.0, 30.0);
                        }
                        let t_hint = Ts::new(11.5, W_NORMAL, 0.0);
                        p.text(s, x + 94.0, y + 8.0, "当月没有该日时顺延月末", &t_hint, pal().text3);
                    }
                }
                "yearly" => {
                    let t = Ts::new(12.5, W_NORMAL, 0.0);
                    let msg = if d.cal == "lunar" {
                        format!("每年 农历{} {}", lunar_month_name(d.lm), lunar_day_name(d.ld))
                    } else {
                        match parse_ymd(&d.date) {
                            Some(dt) => format!("每年 {}月{}日", dt.m, dt.d),
                            None => "每年同一天".into(),
                        }
                    };
                    p.text(s, ctrl_x, y + 8.0, &msg, &t, pal().text3);
                }
                "hourly" => {
                    let mut x = ctrl_x;
                    let t = Ts::new(12.0, W_NORMAL, 0.0);
                    let t_val = Ts::new(12.5, W_SEMI, 0.0);
                    p.text(s, x, y + 7.0, "第", &t, pal().text3);
                    x += 22.0;
                    self.step_btn(p, s, x, y, Step::HMinPrev, "−");
                    x += 28.0;
                    p.text_center(s, x + 16.0, y + 6.0, &format!("{:02}", d.hour_min), &t_val, pal().text);
                    x += 34.0;
                    self.step_btn(p, s, x, y, Step::HMinNext, "＋");
                    x += 34.0;
                    p.text(s, x, y + 7.0, "分　", &t, pal().text3);
                    x += 36.0;
                    self.step_btn(p, s, x, y, Step::HFromPrev, "−");
                    x += 28.0;
                    p.text_center(s, x + 16.0, y + 6.0, &format!("{:02}", d.hour_from), &t_val, pal().text);
                    x += 34.0;
                    self.step_btn(p, s, x, y, Step::HFromNext, "＋");
                    x += 32.0;
                    p.text(s, x, y + 7.0, "时 至", &t, pal().text3);
                    x += 38.0;
                    self.step_btn(p, s, x, y, Step::HToPrev, "−");
                    x += 28.0;
                    p.text_center(s, x + 16.0, y + 6.0, &format!("{:02}", d.hour_to), &t_val, pal().text);
                    x += 34.0;
                    self.step_btn(p, s, x, y, Step::HToNext, "＋");
                    x += 30.0;
                    p.text(s, x, y + 7.0, "时", &t, pal().text3);
                }
                _ => {}
            }
            y += 38.0 + 12.0;

            // 8) 备注（加高输入区，与上方其他行拉开间距）
            const NOTE_H: f32 = 96.0;
            label(p, s, y, "备注");
            self.add_hot(Hot::Field(Focus::Note), ctrl_x, y, ctrl_w, NOTE_H);
            self.draw_input(p, s, Focus::Note, ctrl_x, y, ctrl_w, NOTE_H, &d.note, "添加备注…（可选）", self.focus == Focus::Note, 13.0);
        });
        self.hot_clip = None;
    }

    fn form_height(&self, d: &Draft, p: &Painter) -> f32 {
        // 顶部留白 6 + 名称/类型/日期/时间/提醒（42+14）×5 + 重复（42+10）+ 细则（38+12）+ 备注 96 + 底部留白 18
        let _ = (d, p);
        6.0 + (42.0 + 14.0) * 5.0 + (42.0 + 10.0) + (38.0 + 12.0) + 96.0 + 18.0
    }

    fn draw_input(
        &mut self,
        p: &Painter,
        s: &DrawingSession,
        focus: Focus,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text: &str,
        placeholder: &str,
        focused: bool,
        font: f32,
    ) {
        let bg = if focused {
            crate::ui::fill_card(p, s, x, y, w, h, 10.0);
            // 玻璃模式下 fill_card 已绘制底面，占位不再额外铺色
            ColorF::new(0.0, 0.0, 0.0, 0.0)
        } else {
            pal().chip_soft
        };
        if !focused || !crate::ui::glass_enabled() {
            p.fill_rrect(s, x, y, w, h, 10.0, bg);
        }
        if focused {
            p.inset_border(s, x, y, w, h, 10.0, pal().accent, 1.6);
        } else {
            p.inset_border(s, x, y, w, h, 10.0, pal().line(0.08), 1.0);
        }
        if focus == Focus::Note {
            self.draw_note_body(p, s, x, y, w, h, text, placeholder, focused, font);
            return;
        }
        let ts = Ts::new(font, W_NORMAL, 0.0);
        let th = p.text_height(&ts);
        let ty = y + (h - th) / 2.0;
        let text_x = x + 12.0;
        let vis_w = (w - 24.0).max(1.0);
        let xs = p.text_char_xs(&ts, text);
        let total = *xs.last().unwrap_or(&0.0);
        let nchars = xs.len().saturating_sub(1);
        let free = matches!(focus, Focus::Title | Focus::Note);
        let caret = if focused && free && self.focus == focus { self.caret.min(nchars) } else { nchars };
        // 聚焦输入框：横向滚动跟随光标（含末尾空格），超长文本也能看到光标移动
        if focused {
            let max_scroll = (total - vis_w).max(0.0);
            let cx = xs[caret.min(nchars)];
            if cx - self.edit_scroll > vis_w {
                self.edit_scroll = cx - vis_w;
            }
            if cx - self.edit_scroll < 0.0 {
                self.edit_scroll = cx;
            }
            self.edit_scroll = self.edit_scroll.clamp(0.0, max_scroll);
        }
        let scroll = if focused { self.edit_scroll } else { 0.0 };
        self.field_geoms[Self::focus_slot(focus)] = Some(FieldGeom { x: text_x, xs: xs.clone(), scroll });
        if text.is_empty() {
            if !placeholder.is_empty() {
                p.text(s, text_x, ty, placeholder, &ts, pal().placeholder);
            }
        } else if focused {
            if free && self.focus == focus {
                if let Some((a, b)) = self.sel_range(focus) {
                    let sx0 = (text_x - scroll + xs[a.min(nchars)]).max(text_x);
                    let sx1 = (text_x - scroll + xs[b.min(nchars)]).min(text_x + vis_w);
                    if sx1 > sx0 {
                        let ac = pal().accent;
                        p.fill_rect(s, sx0, ty - 3.0, sx1 - sx0, th + 6.0, ColorF::new(ac.r, ac.g, ac.b, 0.22));
                    }
                }
            }
            let clip = Rect::from_xywh(text_x - 1.0, y + 4.0, vis_w + 2.0, h - 8.0);
            p.text_clip(s, clip, text_x - scroll, ty, text, &ts, pal().text);
        } else {
            p.text_trim(s, text_x, ty, vis_w, text, &ts, pal().text);
        }
        if focused {
            // 光标位置：按字符边界定位（含末尾空格），按约 530ms 闪烁，并供输入法候选窗锚定
            let cx = (text_x - scroll + xs[caret.min(nchars)]).clamp(text_x, text_x + vis_w);
            self.caret_pos = (cx, ty + th / 2.0, th);
            if self.caret_on() {
                p.fill_rect(s, cx, ty - 2.0, 1.6, th + 4.0, pal().accent);
            }
        }
    }

    /// 备注多行输入区：按宽度自动折行 + 显式换行，支持多行选区高亮、行内光标、垂直滚动与 IME 锚点
    fn draw_note_body(
        &mut self,
        p: &Painter,
        s: &DrawingSession,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text: &str,
        placeholder: &str,
        focused: bool,
        font: f32,
    ) {
        let ts = Ts::new(font, W_NORMAL, 0.0);
        let th = p.text_height(&ts);
        let line_h = th + 6.0;
        let first_ty = y + (40.0 - th) / 2.0;
        let text_x = x + 12.0;
        let vis_w = (w - 24.0).max(1.0);
        let xs_full = p.text_char_xs(&ts, text);
        let ranges = wrap_note_ranges(text, vis_w, &xs_full);
        let chars: Vec<char> = text.chars().collect();
        let nchars = chars.len();

        let mut lines_geom: Vec<NoteLineGeom> = Vec::with_capacity(ranges.len());
        for (ls, le) in &ranges {
            let lx: Vec<f32> = (*ls..=*le).map(|idx| xs_full[idx] - xs_full[*ls]).collect();
            lines_geom.push(NoteLineGeom { start: *ls, end: *le, xs: lx });
        }

        self.note_text_x = text_x;
        self.note_first_y = first_ty;
        self.note_line_h = line_h;
        let inner_h = (h - 14.0).max(line_h);
        let total_h = lines_geom.len() as f32 * line_h;
        self.note_scroll_max = (total_h - inner_h).max(0.0);

        let caret = if focused { self.caret.min(nchars) } else { nchars };
        let (caret_line, caret_col) = note_caret_line_col(&lines_geom, caret);
        let mut scroll = self.note_scroll;
        if focused {
            let lt = caret_line as f32 * line_h;
            let lb = lt + line_h;
            if lt < scroll {
                scroll = lt;
            } else if lb > scroll + inner_h {
                scroll = lb - inner_h;
            }
        }
        scroll = scroll.clamp(0.0, self.note_scroll_max);
        self.note_scroll = scroll;

        let sel = if focused { self.sel_range(Focus::Note) } else { None };
        let draw_caret = focused && self.caret_on();
        let clip = Rect::from_xywh(text_x - 1.0, y + 5.0, vis_w + 2.0, h - 10.0);

        if !text.is_empty() || !placeholder.is_empty() {
            s.with_clip(&clip, || {
                if text.is_empty() {
                    p.text(s, text_x, first_ty - scroll, placeholder, &ts, pal().placeholder);
                    return;
                }
                if let Some((sa, sb)) = sel {
                    let ac = pal().accent;
                    for (i, ln) in lines_geom.iter().enumerate() {
                        let a = sa.max(ln.start);
                        let b = sb.min(ln.end);
                        let ly = first_ty + i as f32 * line_h - scroll;
                        if ly + line_h < y || ly > y + h {
                            continue;
                        }
                        if a < b {
                            let n = ln.xs.len().saturating_sub(1);
                            let x0 = text_x + ln.xs[(a - ln.start).min(n)];
                            let x1 = text_x + ln.xs[(b - ln.start).min(n)];
                            if x1 > x0 {
                                p.fill_rect(s, x0, ly - 3.0, x1 - x0, th + 6.0, ColorF::new(ac.r, ac.g, ac.b, 0.22));
                            }
                        }
                    }
                }
                for (i, ln) in lines_geom.iter().enumerate() {
                    let ly = first_ty + i as f32 * line_h - scroll;
                    if ly + line_h < y || ly > y + h {
                        continue;
                    }
                    let ls: String = chars[ln.start..ln.end].iter().collect();
                    if !ls.is_empty() {
                        p.text_clip(s, clip, text_x, ly, &ls, &ts, pal().text);
                    }
                }
            });
        }

        if focused {
            let ln = &lines_geom[caret_line];
            let cx = text_x + ln.xs.get(caret_col).copied().unwrap_or(0.0);
            let cty = first_ty + caret_line as f32 * line_h - scroll;
            self.caret_pos = (cx, cty + th / 2.0, th);
            if draw_caret {
                let cclip = Rect::from_xywh(text_x - 1.0, y + 5.0, vis_w + 2.0, h - 10.0);
                s.with_clip(&cclip, || {
                    p.fill_rect(s, cx, cty - 2.0, 1.6, th + 4.0, pal().accent);
                });
            }
        } else {
            self.caret_pos = (text_x, first_ty + th / 2.0, th);
        }
        self.note_lines = lines_geom;
    }

    fn step_btn(&mut self, p: &Painter, s: &DrawingSession, x: f32, y: f32, st: Step, label: &str) {
        let (w, h) = (24.0f32, 30.0f32);
        let hot = Hot::Step(st);
        self.add_hot(hot, x, y, w, h);
        let bg = if self.hovered(hot) { pal().chip_soft_hover } else { pal().chip_soft };
        p.fill_rrect(s, x, y, w, h, 8.0, bg);
        let ts = Ts::new(13.0, W_SEMI, 0.0);
        let th = p.text_height(&ts);
        p.text_center(s, x + w / 2.0, y + (h - th) / 2.0, label, &ts, pal().text2);
    }

    /// 带下拉箭头的选择按钮（农历月/日、每月几号）
    fn pick_btn(&self, p: &Painter, s: &DrawingSession, x: f32, y: f32, w: f32, h: f32, label: &str, active: bool, hover: bool) {
        let bg = if active {
            pal().surface
        } else if hover {
            pal().chip_soft_hover
        } else {
            pal().chip_soft
        };
        p.fill_rrect(s, x, y, w, h, 10.0, bg);
        if active {
            p.inset_border(s, x, y, w, h, 10.0, pal().accent, 1.4);
        } else {
            p.inset_border(s, x, y, w, h, 10.0, pal().line(0.08), 1.0);
        }
        let ts = Ts::new(13.0, W_MEDIUM, 0.0);
        let th = p.text_height(&ts);
        let fg = if active { pal().accent_text } else { pal().text };
        p.text(s, x + 12.0, y + (h - th) / 2.0, label, &ts, fg);
        p.icon(s, &icons::CHEV_DOWN, x + w - 22.0, y + (h - 12.0) / 2.0, 12.0, if active { pal().accent_text } else { pal().text3 });
    }

    /// 弹层定位：默认贴近触发控件下方，右侧/底部放不下时翻转或钳制
    fn pick_pos(a: Rect, pw: f32, ph: f32) -> (f32, f32) {
        let mut x = a.left;
        if x + pw > WIN_W - 10.0 {
            x = WIN_W - 10.0 - pw;
        }
        if x < 10.0 {
            x = 10.0;
        }
        let mut y = a.bottom + 6.0;
        if y + ph > WIN_H - 70.0 {
            y = a.top - 6.0 - ph;
        }
        if y < 10.0 {
            y = 10.0;
        }
        (x, y)
    }

    fn panel_bg(&mut self, p: &Painter, s: &DrawingSession, x: f32, y: f32, w: f32, h: f32) {
        p.shadow_rrect(s, x, y, w, h, 14.0, 10.0, 5.0, pal().shadow(0.22));
        crate::ui::fill_card_modal(p, s, x, y, w, h, 14.0);
        p.inset_border(s, x, y, w, h, 14.0, pal().line(0.12), 1.0);
        self.add_hot(Hot::PickBg, x, y, w, h);
    }

    fn draw_picker(&mut self, p: &Painter, s: &DrawingSession) {
        let Some(d) = self.draft.clone() else { return };
        let a = self.pick_anchor;
        match self.pick {
            Pick::Date => self.draw_calendar(p, s, &d, a),
            Pick::LunarMonth | Pick::LunarDay | Pick::MonthlyLd | Pick::MonthDay => self.draw_drop(p, s, &d, a),
            Pick::Time => self.draw_time_panel(p, s, a),
            Pick::None => {}
        }
    }

    fn draw_calendar(&mut self, p: &Painter, s: &DrawingSession, d: &Draft, anchor: Rect) {
        let (y, m) = self.pick_ym;
        let pad = 12.0f32;
        let pw = 316.0f32;
        let cell_w = (pw - pad * 2.0) / 7.0;
        let cell_h = 34.0f32;
        let grid_h = cell_h * 6.0;
        let ph = pad + 30.0 + 4.0 + 22.0 + 4.0 + grid_h + 6.0 + 28.0 + pad - 4.0;
        let (px, py) = Self::pick_pos(anchor, pw, ph);
        self.panel_bg(p, s, px, py, pw, ph);

        // 头部：« ‹ 2026年12月 › »
        let nav_y = py + pad;
        let nb = 28.0f32;
        let t_nav = Ts::new(14.0, W_MEDIUM, 0.0);
        let navs: [(Hot, &str); 4] = [
            (Hot::CalNav(-12), "«"),
            (Hot::CalNav(-1), "‹"),
            (Hot::CalNav(1), "›"),
            (Hot::CalNav(12), "»"),
        ];
        let xs = [
            px + pad,
            px + pad + nb + 2.0,
            px + pw - pad - nb * 2.0 - 2.0,
            px + pw - pad - nb,
        ];
        for (i, (hot, lab)) in navs.iter().enumerate() {
            let x = xs[i];
            self.add_hot(*hot, x, nav_y, nb, 30.0);
            if self.hovered(*hot) {
                p.fill_rrect(s, x, nav_y, nb, 30.0, 8.0, pal().chip_soft_hover);
            }
            match i {
                1 => p.icon(s, &icons::CHEV_LEFT, x + (nb - 14.0) / 2.0, nav_y + 8.0, 14.0, pal().text2),
                2 => p.icon(s, &icons::CHEV_RIGHT, x + (nb - 14.0) / 2.0, nav_y + 8.0, 14.0, pal().text2),
                _ => {
                    let th = p.text_height(&t_nav);
                    p.text_center(s, x + nb / 2.0, nav_y + (30.0 - th) / 2.0, lab, &t_nav, pal().text2);
                }
            }
        }
        let t_title = Ts::new(14.0, W_SEMI, 0.0);
        let title = format!("{y}年{m}月");
        let th = p.text_height(&t_title);
        p.text_center(s, px + pw / 2.0, nav_y + (30.0 - th) / 2.0, &title, &t_title, pal().text);

        // 星期头（周一起始，与重复-每周的顺序一致）
        let wy = py + pad + 30.0 + 4.0;
        let t_wk = Ts::new(11.5, W_MEDIUM, 0.0);
        let wth = p.text_height(&t_wk);
        for (i, lab) in ["一", "二", "三", "四", "五", "六", "日"].iter().enumerate() {
            let cx = px + pad + i as f32 * cell_w;
            p.text_center(s, cx + cell_w / 2.0, wy + (22.0 - wth) / 2.0, lab, &t_wk, pal().text3);
        }

        // 42 格日期
        let gy = wy + 22.0 + 4.0;
        let first = Date::new(y, m, 1);
        let start = first.add_days(-(first.weekday_mon0() as i64));
        let sel = parse_ymd(&d.date);
        let t_day = Ts::new(12.5, W_NORMAL, 0.0);
        let t_day_s = Ts::new(12.5, W_SEMI, 0.0);
        let dth = p.text_height(&t_day);
        for i in 0..42usize {
            let dt = start.add_days(i as i64);
            let cx = px + pad + (i % 7) as f32 * cell_w;
            let cy = gy + (i / 7) as f32 * cell_h;
            let hot = Hot::CalDay(i);
            self.add_hot(hot, cx, cy, cell_w, cell_h);
            let (ix, iy, iw, ih) = (cx + 4.0, cy + 2.0, cell_w - 8.0, cell_h - 4.0);
            let is_sel = sel == Some(dt);
            let in_month = dt.y == y && dt.m == m;
            let is_today = dt == self.today;
            if is_sel {
                p.fill_rrect(s, ix, iy, iw, ih, 9.0, pal().accent);
            } else if self.hovered(hot) {
                p.fill_rrect(s, ix, iy, iw, ih, 9.0, pal().chip_soft_hover);
            } else if is_today {
                p.inset_border(s, ix, iy, iw, ih, 9.0, pal().accent_border, 1.2);
            }
            let color = if is_sel {
                WHITE
            } else if is_today {
                pal().accent_text
            } else if in_month {
                pal().text
            } else {
                pal().text3
            };
            let ts = if is_sel || is_today { &t_day_s } else { &t_day };
            p.text_center(s, cx + cell_w / 2.0, cy + (cell_h - dth) / 2.0, &format!("{}", dt.d), ts, color);
        }

        // 底部：提示 + 今天
        let fy = py + ph - pad - 28.0 + 2.0;
        let t_hint = Ts::new(11.5, W_NORMAL, 0.0);
        let hth = p.text_height(&t_hint);
        p.text(s, px + pad, fy + (28.0 - hth) / 2.0, "点击日期选择", &t_hint, pal().text3);
        let bw = 60.0f32;
        let bx = px + pw - pad - bw;
        self.add_hot(Hot::CalToday, bx, fy, bw, 28.0);
        if self.hovered(Hot::CalToday) {
            p.fill_rrect(s, bx, fy, bw, 28.0, 8.0, pal().chip_soft_hover);
        } else {
            p.fill_rrect(s, bx, fy, bw, 28.0, 8.0, pal().chip_soft);
        }
        let t_today = Ts::new(12.0, W_MEDIUM, 0.0);
        let tth = p.text_height(&t_today);
        p.text_center(s, bx + bw / 2.0, fy + (28.0 - tth) / 2.0, "今天", &t_today, pal().accent_text);
    }

    /// 农历月 / 农历日 / 每月几号 下拉网格
    fn draw_drop(&mut self, p: &Painter, s: &DrawingSession, d: &Draft, anchor: Rect) {
        let (cols, count, cur, title): (usize, u32, u32, &str) = match self.pick {
            Pick::LunarMonth => (4, 12, d.lm, "农历月份"),
            Pick::LunarDay => (6, 30, d.ld, "农历日期"),
            Pick::MonthlyLd => (6, 30, d.ld, "农历每月"),
            Pick::MonthDay => (7, 31, d.month_day, "每月几号"),
            _ => return,
        };
        let pad = 10.0f32;
        let cell_w = match cols {
            4 => 56.0,
            6 => 48.0,
            _ => 38.0,
        };
        let cell_h = 32.0f32;
        let rows = (count as usize).div_ceil(cols);
        let pw = cols as f32 * cell_w + pad * 2.0;
        let ph = 28.0 + rows as f32 * cell_h + pad * 2.0 - 4.0;
        let (px, py) = Self::pick_pos(anchor, pw, ph);
        self.panel_bg(p, s, px, py, pw, ph);
        let t_title = Ts::new(11.0, W_MEDIUM, 0.0);
        p.text(s, px + pad + 2.0, py + pad, title, &t_title, pal().text3);
        let gy = py + pad + 24.0;
        for i in 0..count {
            let col = i as usize % cols;
            let row = i as usize / cols;
            let cx = px + pad + col as f32 * cell_w;
            let cy = gy + row as f32 * cell_h;
            let v = i + 1;
            let lab: String = match self.pick {
                Pick::LunarMonth => lunar_month_name(v).to_string(),
                Pick::LunarDay | Pick::MonthlyLd => lunar_day_name(v).to_string(),
                _ => format!("{v}"),
            };
            let hot = Hot::PickItem(v);
            self.add_hot(hot, cx, cy, cell_w, cell_h);
            let active = v == cur;
            if active {
                p.fill_rrect(s, cx + 2.0, cy + 1.0, cell_w - 4.0, cell_h - 2.0, 8.0, pal().accent_soft);
                p.inset_border(s, cx + 2.0, cy + 1.0, cell_w - 4.0, cell_h - 2.0, 8.0, pal().accent_border, 1.0);
            } else if self.hovered(hot) {
                p.fill_rrect(s, cx + 2.0, cy + 1.0, cell_w - 4.0, cell_h - 2.0, 8.0, pal().chip_soft_hover);
            }
            let ts = Ts::new(12.5, if active { W_SEMI } else { W_NORMAL }, 0.0);
            let th = p.text_height(&ts);
            p.text_center(s, cx + cell_w / 2.0, cy + (cell_h - th) / 2.0, &lab, &ts, if active { pal().accent_text } else { pal().text });
        }
    }

    fn time_cell(&mut self, p: &Painter, s: &DrawingSession, x: f32, y: f32, w: f32, h: f32, lab: &str, active: bool, hot: Hot) {
        self.add_hot(hot, x, y, w, h);
        if active {
            p.fill_rrect(s, x + 1.0, y + 1.0, w - 2.0, h - 2.0, 8.0, pal().accent);
        } else if self.hovered(hot) {
            p.fill_rrect(s, x + 1.0, y + 1.0, w - 2.0, h - 2.0, 8.0, pal().chip_soft_hover);
        }
        let ts = Ts::new(12.0, if active { W_SEMI } else { W_NORMAL }, 0.0);
        let th = p.text_height(&ts);
        p.text_center(s, x + w / 2.0, y + (h - th) / 2.0, lab, &ts, if active { WHITE } else { pal().text });
    }

    /// 时间面板：时（6×4）+ 分（5 分钟步进，6×2）+ 设为全天/完成
    fn draw_time_panel(&mut self, p: &Painter, s: &DrawingSession, anchor: Rect) {
        let (ch, cm) = self.pick_time();
        let pad = 14.0f32;
        let pw = 316.0f32;
        let cols = 6usize;
        let cell_w = (pw - pad * 2.0) / cols as f32;
        let cell_h = 30.0f32;
        let ph = pad + 20.0 + 4.0 * cell_h + 8.0 + 20.0 + 2.0 * cell_h + 8.0 + 30.0 + pad;
        let (px, py) = Self::pick_pos(anchor, pw, ph);
        self.panel_bg(p, s, px, py, pw, ph);
        let t_lab = Ts::new(11.5, W_MEDIUM, 0.0);
        let mut gy = py + pad;
        p.text(s, px + pad, gy, "时", &t_lab, pal().text3);
        gy += 20.0;
        for h in 0..24u32 {
            let cx = px + pad + (h as usize % cols) as f32 * cell_w;
            let cy = gy + (h as usize / cols) as f32 * cell_h;
            self.time_cell(p, s, cx, cy, cell_w, cell_h, &format!("{h:02}"), h == ch, Hot::TimeHour(h));
        }
        gy += 4.0 * cell_h + 8.0;
        p.text(s, px + pad, gy, "分", &t_lab, pal().text3);
        gy += 20.0;
        for (i, m) in (0..60u32).step_by(5).enumerate() {
            let cx = px + pad + (i % cols) as f32 * cell_w;
            let cy = gy + (i / cols) as f32 * cell_h;
            self.time_cell(p, s, cx, cy, cell_w, cell_h, &format!("{m:02}"), m == cm, Hot::TimeMin(m));
        }
        gy += 2.0 * cell_h + 8.0;
        // 底部：设为全天 • 完成
        let bh = 30.0f32;
        let t_b = Ts::new(12.0, W_MEDIUM, 0.0);
        let bth = p.text_height(&t_b);
        self.add_hot(Hot::TimeClear, px + pad, gy, 92.0, bh);
        p.fill_rrect(s, px + pad, gy, 92.0, bh, 9.0, if self.hovered(Hot::TimeClear) { pal().chip_soft_hover } else { pal().chip_soft });
        p.text_center(s, px + pad + 46.0, gy + (bh - bth) / 2.0, "设为全天", &t_b, pal().text2);
        let done_w = 72.0f32;
        let done_x = px + pw - pad - done_w;
        self.add_hot(Hot::PickOpen(Pick::Time), done_x, gy, done_w, bh);
        p.fill_rrect(s, done_x, gy, done_w, bh, 9.0, if self.hovered(Hot::PickOpen(Pick::Time)) { pal().accent_hover } else { pal().accent });
        p.text_center(s, done_x + done_w / 2.0, gy + (bh - bth) / 2.0, "完成", &t_b, WHITE);
    }

    fn draw_confirm(&mut self, p: &Painter, s: &DrawingSession, c: &Confirm) {
        p.fill_rrect(s, 0.0, 0.0, WIN_W, WIN_H, crate::ui::PANEL_CORNER_R, rgba(10, 18, 30, 0.42));
        self.add_hot(Hot::Mask, 0.0, 0.0, WIN_W, WIN_H);
        let w = 380.0f32;
        let h = 206.0f32;
        let x = (WIN_W - w) / 2.0;
        let y = (WIN_H - h) / 2.0;
        p.shadow_rrect(s, x, y, w, h, 18.0, 18.0, 8.0, pal().shadow(0.25));
        crate::ui::fill_card_modal(p, s, x, y, w, h, 18.0);
        p.inset_border(s, x, y, w, h, 18.0, pal().line(0.08), 1.0);
        let t_k = Ts::new(12.0, W_NORMAL, 0.0);
        let th = p.text_height(&t_k);
        p.text(s, x + 24.0, y + 22.0, "标记完成", &t_k, pal().text3);
        let t_t = Ts::new(16.5, W_SEMI, 0.0);
        p.text_trim(s, x + 24.0, y + 46.0, w - 48.0, &c.title, &t_t, pal().text);
        let t_m = Ts::new(12.0, W_NORMAL, 0.0);
        p.text(s, x + 24.0, y + 76.0, &c.meta, &t_m, pal().text2);
        let t_d = Ts::new(12.0, W_NORMAL, 0.0);
        p.text(s, x + 24.0, y + 100.0, "标记后仍可在「已完成」里恢复。", &t_d, pal().text3);
        // 按钮
        let (bw, bh) = (96.0f32, 38.0f32);
        let by = y + h - 24.0 - bh;
        let ok_x = x + w - 24.0 - bw;
        let cancel_x = ok_x - 10.0 - 84.0;
        self.add_hot(Hot::ConfirmCancel, cancel_x, by, 84.0, bh);
        p.fill_rrect(s, cancel_x, by, 84.0, bh, 10.0, if self.hovered(Hot::ConfirmCancel) { pal().chip_soft_hover } else { pal().chip_soft });
        let t_btn = Ts::new(13.0, W_MEDIUM, 0.0);
        let bth = p.text_height(&t_btn);
        p.text_center(s, cancel_x + 42.0, by + (bh - bth) / 2.0, "取消", &t_btn, pal().text2);
        self.add_hot(Hot::ConfirmOk, ok_x, by, bw, bh);
        p.fill_rrect(s, ok_x, by, bw, bh, 10.0, if self.hovered(Hot::ConfirmOk) { pal().accent_hover } else { pal().accent });
        p.text_center(s, ok_x + bw / 2.0, by + (bh - bth) / 2.0, "标记完成", &t_btn, WHITE);
        let _ = th;
    }

    /// 弹窗卡片逻辑尺寸（宽 400；单条/整点高 186，多条按行数增高）
    pub fn popup_card_size(pop: &Popup) -> (f32, f32) {
        let multi = pop.items.len() > 1;
        let mut extra = 0usize;
        if multi {
            extra = pop.items.iter().take(4).count();
            if pop.items.len() > 4 {
                extra += 1;
            }
        }
        let h = if multi { 162.0 + extra as f32 * 24.0 } else { 186.0 };
        (POPUP_W, h)
    }

    fn draw_popup(&mut self, p: &Painter, s: &DrawingSession, pop: &Popup) {
        p.fill_rrect(s, 0.0, 0.0, WIN_W, WIN_H, crate::ui::PANEL_CORNER_R, rgba(10, 18, 30, 0.46));
        self.add_hot(Hot::Mask, 0.0, 0.0, WIN_W, WIN_H);
        let (w, h) = Self::popup_card_size(pop);
        let x = (WIN_W - w) / 2.0;
        let y = (WIN_H - h) / 2.0;
        p.shadow_rrect(s, x, y, w, h, crate::ui::PANEL_CORNER_R, crate::ui::PANEL_CORNER_R, 9.0, pal().shadow(0.28));
        self.draw_popup_card(p, s, pop, x, y, w, h);
    }

    /// 独立提醒小窗口：整窗即弹窗卡片（不含遮罩与投影）
    pub fn draw_popup_window(&mut self, p: &Painter, s: &DrawingSession) {
        self.hots.clear();
        self.hot_clip = None;
        let Some(pop) = self.popup.clone() else { return };
        let (w, h) = Self::popup_card_size(&pop);
        crate::ui::begin_glass_frame(w, h, self.pointer);
        if crate::ui::glass_enabled() {
            crate::ui::draw_panel_backdrop(p, s, w, h);
        }
        self.draw_popup_card(p, s, &pop, 0.0, 0.0, w, h);
    }

    fn draw_popup_card(&mut self, p: &Painter, s: &DrawingSession, pop: &Popup, x: f32, y: f32, w: f32, h: f32) {
        let multi = pop.items.len() > 1;
        let single = pop.items.len() == 1;
        let item = pop.items.first();
        let kind = if pop.chime && pop.items.is_empty() {
            "remind"
        } else {
            item.map(|i| i.kind.as_str()).unwrap_or("remind")
        };
        let kicker = if pop.chime && pop.items.is_empty() {
            "整点报时".to_string()
        } else if multi {
            format!("{} 项事项到点提醒", pop.items.len())
        } else if kind == "remind" {
            "事项提醒".to_string()
        } else {
            format!("{}提醒", kind_label(kind))
        };
        let title = if pop.chime && pop.items.is_empty() {
            format!("{} 整点报时", format!("{:02}:{:02}", self.hms.0, self.hms.1))
        } else if multi {
            "该处理这些事项了".to_string()
        } else {
            item.map(|i| i.title.clone()).unwrap_or_else(|| "事项提醒".into())
        };
        let mut extra_lines = 0usize;
        if multi {
            extra_lines = pop.items.iter().take(4).count();
            if pop.items.len() > 4 {
                extra_lines += 1;
            }
        }
        crate::ui::fill_card_modal(p, s, x, y, w, h, crate::ui::PANEL_CORNER_R);
        p.inset_border(s, x, y, w, h, crate::ui::PANEL_CORNER_R, pal().line(0.08), 1.0);

        // 图标圆
        let icx = x + 42.0;
        let icy = y + 44.0;
        p.fill_ellipse(s, icx, icy, 22.0, 22.0, kind_soft(kind));
        p.icon(s, kind_icon(kind), icx - 11.0, icy - 11.0, 22.0, kind_color(kind));
        let t_k = Ts::new(11.5, W_SEMI, 0.0).ls(0.3);
        p.text(s, x + 76.0, y + 24.0, &kicker, &t_k, kind_color(kind));
        let t_t = Ts::new(18.0, W_SEMI, 0.0);
        p.text_trim(s, x + 76.0, y + 42.0, w - 100.0, &title, &t_t, pal().text);

        let t_m = Ts::new(12.0, W_NORMAL, 0.0);
        let mut my = y + 78.0;
        if multi {
            for (i, it) in pop.items.iter().take(4).enumerate() {
                let ly = my + i as f32 * 24.0;
                p.fill_ellipse(s, x + 78.0, ly + 9.0, 3.2, 3.2, kind_color(&it.kind));
                let t_line = Ts::new(13.0, W_MEDIUM, 0.0);
                let meta = if it.time.is_empty() { "全天".to_string() } else { it.time.clone() };
                let meta_w = p.text_width(&t_m, &meta);
                p.text_trim(s, x + 88.0, ly, w - 110.0 - meta_w - 8.0, &it.title, &t_line, pal().text);
                let mth = p.text_height(&t_m);
                p.text(s, x + w - 26.0 - meta_w, ly + 2.0, &meta, &t_m, pal().text3);
                let _ = mth;
            }
            if pop.items.len() > 4 {
                p.text(s, x + 88.0, my + 4.0 * 24.0, &format!("…还有 {} 项", pop.items.len() - 4), &t_m, pal().text3);
            }
            my += extra_lines as f32 * 24.0 + 8.0;
        } else if let Some(it) = item {
            let mut meta = format!(
                "{} {}",
                short_date(&it.day),
                if it.time.is_empty() { "全天".to_string() } else { it.time.clone() }
            );
            if it.from_snooze {
                meta.push_str(" · 稍后提醒");
            }
            p.text(s, x + 76.0, y + 78.0, &meta, &t_m, pal().text2);
            my = y + 106.0;
            if !it.title.is_empty() {
                // 备注/重复等附加信息保持简洁，这里仅显示时间行
            }
        } else if pop.chime {
            p.text(s, x + 76.0, y + 78.0, "整点报时已开启 · 可在 设置 → 功能 中调整", &t_m, pal().text2);
            my = y + 106.0;
        }
        let _ = my;

        // 底部按钮
        let by = y + h - 24.0 - 40.0;
        let (bh, bw_primary) = (40.0f32, 104.0f32);
        let ok_label = if single && item.map(|i| i.kind.as_str()) == Some("todo") { "完成" } else { "知道了" };
        let ok_x = x + w - 24.0 - bw_primary;
        // 稍后提醒（仅事项提醒，整点报时没有）
        if !pop.items.is_empty() {
            let sn_w = 100.0f32;
            let sn_x = ok_x - 10.0 - sn_w;
            self.add_hot(Hot::PopupSnooze, sn_x, by, sn_w, bh);
            p.fill_rrect(s, sn_x, by, sn_w, bh, 10.0, if self.hovered(Hot::PopupSnooze) { pal().chip_soft_hover } else { pal().chip_soft });
            let t_btn = Ts::new(12.5, W_MEDIUM, 0.0);
            let bth = p.text_height(&t_btn);
            p.text_center(s, sn_x + sn_w / 2.0, by + (bh - bth) / 2.0, "稍后 10 分钟", &t_btn, pal().text2);
        }
        let ok_hot = if single && item.map(|i| i.kind.as_str()) == Some("todo") { Hot::PopupDone } else { Hot::PopupAck };
        let ok_right = ok_x + bw_primary;
        self.add_hot(ok_hot, ok_x, by, bw_primary, bh);
        p.fill_rrect(s, ok_x, by, bw_primary, bh, 10.0, if self.hovered(ok_hot) { pal().accent_hover } else { pal().accent });
        let t_btn = Ts::new(13.0, W_SEMI, 0.0);
        let bth = p.text_height(&t_btn);
        p.text_center(s, ok_x + bw_primary / 2.0, by + (bh - bth) / 2.0, ok_label, &t_btn, WHITE);
        let _ = ok_right;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_draft() -> EvUi {
        let mut e = EvUi::new();
        e.today = Date::new(2026, 12, 25);
        e.open_new("todo", None);
        e
    }

    #[test]
    fn edit_space_selection_and_delete() {
        let mut e = new_draft();
        e.focus = Focus::Title;
        for ch in "hello world".chars() {
            e.char_input(ch);
        }
        assert_eq!(e.draft.as_ref().unwrap().title, "hello world");
        e.key_down(0x08);
        assert_eq!(e.draft.as_ref().unwrap().title, "hello worl");
        // Ctrl+A 全选后输入直接替换
        assert!(e.select_all());
        assert_eq!(e.selected_text().as_deref(), Some("hello worl"));
        e.char_input('中');
        assert_eq!(e.draft.as_ref().unwrap().title, "中");
        assert_eq!(e.sel_anchor, None);
        // 粘贴替换选区（换行/制表折叠为空格）
        assert!(e.select_all());
        assert!(e.paste_text("a\r\nb\tc"));
        assert_eq!(e.draft.as_ref().unwrap().title, "a b c");
        // Home / Shift+Right 选前 4 字符后 Delete
        e.key_down(0x24);
        assert_eq!(e.caret, 0);
        e.key_down_mod(0x27, true, false);
        e.key_down_mod(0x27, true, false);
        e.key_down_mod(0x27, true, false);
        e.key_down_mod(0x27, true, false);
        assert_eq!(e.selected_text().as_deref(), Some("a b "));
        e.key_down(0x2E);
        assert_eq!(e.draft.as_ref().unwrap().title, "c");
        assert_eq!(e.sel_anchor, None);
        // End / Shift+Home 选到末尾，退格删除选区
        e.key_down(0x23);
        e.key_down_mod(0x24, true, false);
        assert_eq!(e.selected_text().as_deref(), Some("c"));
        e.key_down(0x08);
        assert_eq!(e.draft.as_ref().unwrap().title, "");
    }

    #[test]
    fn note_wrap_and_multiline_editing() {
        // 折行计算：宽 4，字符宽 1；含中间空行
        let text = "abcde\n\n1234567890";
        let prefix: Vec<f32> = (0..=text.chars().count()).map(|i| i as f32).collect();
        let lines = wrap_note_ranges(text, 4.0, &prefix);
        assert_eq!(lines, vec![(0, 4), (4, 5), (6, 6), (7, 11), (11, 15), (15, 17)]);
        assert_eq!(wrap_note_ranges("", 4.0, &[0.0]), vec![(0, 0)]);
        assert_eq!(wrap_note_ranges("a\n", 4.0, &[0.0, 1.0, 2.0]), vec![(0, 1), (2, 2)]);

        let mut e = new_draft();
        e.focus = Focus::Note;
        e.paste_text("第一行\r\n第二行\t尾部\n");
        assert_eq!(e.draft.as_ref().unwrap().note, "第一行\n第二行 尾部\n");
        // 光标位于末尾（最后一行空行），回车插入换行而不是保存表单
        let len = e.field_len(Focus::Note);
        e.caret = len;
        assert!(e.key_down(0x0D));
        assert_eq!(e.mode, Mode::Edit);
        assert_eq!(e.draft.as_ref().unwrap().note.chars().last(), Some('\n'));
        assert_eq!(e.field_len(Focus::Note), len + 1);
        // char_input 的 \r/\n 被忽略，不会重复换行
        e.char_input('\r');
        e.char_input('\n');
        assert_eq!(e.field_len(Focus::Note), len + 1);
        // 退格删掉刚插入的换行
        e.key_down(0x08);
        assert_eq!(e.field_len(Focus::Note), len);
        // 普通字符输入到备注
        e.char_input('！');
        assert!(e.draft.as_ref().unwrap().note.ends_with("\n！"));
    }

    #[test]
    fn calendar_pick_and_nav() {
        let mut e = new_draft();
        e.draft.as_mut().unwrap().repeat = "monthly".into();
        e.open_pick(Pick::Date);
        assert_eq!(e.pick_ym, (2026, 12));
        e.click(Hot::CalNav(1));
        assert_eq!(e.pick_ym, (2027, 1));
        e.click(Hot::CalNav(-12));
        assert_eq!(e.pick_ym, (2026, 1));
        e.click(Hot::CalNav(12));
        e.click(Hot::CalNav(-1));
        assert_eq!(e.pick_ym, (2026, 12));
        // 2026-12-01 周二：周一起始网格里位于第 2 格（idx 1）
        e.click(Hot::CalDay(1));
        {
            let d = e.draft.as_ref().unwrap();
            assert_eq!(d.date, "2026-12-01");
            assert_eq!(d.month_day, 1);
        }
        assert_eq!(e.pick, Pick::None);
        // 点相邻月灰格也能选中并翻到该月
        e.open_pick(Pick::Date);
        e.click(Hot::CalDay(0));
        assert_eq!(e.draft.as_ref().unwrap().date, "2026-11-30");
        assert_eq!(e.pick_ym, (2026, 11));
        // 今天
        e.open_pick(Pick::Date);
        e.pick_ym = (2025, 1);
        e.click(Hot::CalToday);
        assert_eq!(e.draft.as_ref().unwrap().date, "2026-12-25");
        assert_eq!(e.pick, Pick::None);
    }

    #[test]
    fn lunar_dropdown_and_time_panel() {
        let mut e = new_draft();
        e.click(Hot::PickOpen(Pick::LunarMonth));
        assert_eq!(e.pick, Pick::LunarMonth);
        e.click(Hot::PickItem(12));
        assert_eq!(e.draft.as_ref().unwrap().lm, 12);
        assert_eq!(e.pick, Pick::None);
        e.click(Hot::PickOpen(Pick::LunarDay));
        e.click(Hot::PickItem(8));
        assert_eq!(e.draft.as_ref().unwrap().ld, 8);
        // 时间面板：草稿时间为空时以默认提醒时刻为起点
        e.default_time = "09:00".into();
        e.open_pick(Pick::Time);
        e.click(Hot::TimeHour(18));
        assert_eq!(e.draft.as_ref().unwrap().time, "18:00");
        assert_eq!(e.pick, Pick::Time);
        e.click(Hot::TimeMin(30));
        assert_eq!(e.draft.as_ref().unwrap().time, "18:30");
        assert_eq!(e.pick, Pick::None);
        e.open_pick(Pick::Time);
        e.click(Hot::TimeClear);
        assert!(e.draft.as_ref().unwrap().time.is_empty());
        // 再次点击已打开的时间字段应收起面板
        e.click(Hot::Field(Focus::Time));
        assert_eq!(e.pick, Pick::Time);
        e.click(Hot::Field(Focus::Time));
        assert_eq!(e.pick, Pick::None);
    }

    #[test]
    fn picker_blocks_background_clicks() {
        let mut e = new_draft();
        e.open_pick(Pick::Date);
        e.click(Hot::Kind(1));
        assert_eq!(e.pick, Pick::None);
        assert_eq!(e.draft.as_ref().unwrap().kind, "todo");
        // 弹层打开时点删除：只收起弹层，不触发删除/退出编辑
        e.open_pick(Pick::Date);
        e.acts.clear();
        e.click(Hot::Delete);
        assert_eq!(e.mode, Mode::Edit);
        assert!(e.acts.is_empty());
    }

    #[test]
    fn ime_point_follows_focus_and_picker_esc() {
        let mut e = new_draft();
        e.caret_pos = (120.0, 80.0, 42.0);
        assert_eq!(e.ime_point(), Some((120.0, 109.0)));
        e.open_pick(Pick::Time);
        assert!(e.key_down(0x1B));
        assert_eq!(e.pick, Pick::None);
        assert_eq!(e.mode, Mode::Edit);
        e.focus = Focus::None;
        assert_eq!(e.ime_point(), None);
    }
    #[test]
    fn space_caret_and_backspace_single_step() {
        let mut e = new_draft();
        for ch in "ab cd".chars() {
            e.char_input(ch);
        }
        assert_eq!(e.draft.as_ref().unwrap().title, "ab cd");
        assert_eq!(e.caret, 5);
        // 退格一次只删末尾字符（含空格也能一步删掉）
        assert!(e.key_down(0x08));
        assert_eq!(e.draft.as_ref().unwrap().title, "ab c");
        assert_eq!(e.caret, 4);
        // 中间插入
        e.key_down_mod(0x24, false, false); // Home
        e.key_down_mod(0x27, false, false); // Right
        e.char_input('X');
        assert_eq!(e.draft.as_ref().unwrap().title, "aXb c");
        assert_eq!(e.caret, 2);
        // Delete 删光标后字符
        assert!(e.key_down(0x2E));
        assert_eq!(e.draft.as_ref().unwrap().title, "aX c");
        // Shift+End 选区 → 退格删选区
        assert!(e.key_down_mod(0x23, true, false));
        assert_eq!(e.selected_text().as_deref(), Some(" c"));
        assert!(e.key_down_mod(0x08, false, false));
        assert_eq!(e.draft.as_ref().unwrap().title, "aX");
    }

    #[test]
    fn select_all_copy_cut_paste() {
        let mut e = new_draft();
        e.draft.as_mut().unwrap().title = "你好 世界".into();
        e.focus = Focus::Title;
        e.caret = 0;
        e.sel_anchor = None;
        assert!(e.select_all());
        assert_eq!(e.selected_text().as_deref(), Some("你好 世界"));
        // 全选后输入替换
        e.char_input('新');
        assert_eq!(e.draft.as_ref().unwrap().title, "新");
        assert_eq!(e.caret, 1);
        // 粘贴替换与过滤
        e.draft.as_mut().unwrap().title = "old".into();
        e.select_all();
        assert!(e.paste_text("第一行\n第二行"));
        assert_eq!(e.draft.as_ref().unwrap().title, "第一行 第二行");
        e.key_down_mod(0x24, false, false);
        assert!(e.key_down_mod(0x27, true, false));
        assert_eq!(e.cut_selection().as_deref(), Some("第"));
        assert_eq!(e.draft.as_ref().unwrap().title, "一行 第二行");
        assert_eq!(e.caret, 0);
        // 日期字段粘贴只保留数字与连字符
        e.focus = Focus::Date;
        e.draft.as_mut().unwrap().date.clear();
        assert!(e.paste_text("2026-12-25abc"));
        assert_eq!(e.draft.as_ref().unwrap().date, "2026-12-25");
    }

    #[test]
    fn chime_custom_files_normalize_add_remove() {
        use super::*;
        // 旧配置只有 file 字段 → normalize 迁移进 files
        let mut c: ChimeCfg = serde_json::from_str(r#"{"on":true,"sound":"custom","file":"D:\\Music\\晴天.mp3"}"#).unwrap();
        c.normalize();
        assert_eq!(c.files, vec!["D:\\Music\\晴天.mp3".to_string()]);
        assert_eq!(c.sound, "custom");
        assert_eq!(audio_stem(&c.file), "晴天");
        assert_eq!(audio_stem("D:\\Music\\Taylor Swift - Love Story.wav"), "Taylor Swift - Love Story");
        // 添加第二个并去重
        c.add_file("D:\\Music\\Love Story.wav");
        c.add_file("D:\\Music\\晴天.mp3");
        assert_eq!(c.files.len(), 2);
        assert_eq!(c.file, "D:\\Music\\晴天.mp3");
        assert_eq!(c.sound, "custom");
        // 删除非选中项：当前音色不变
        c.remove_file("D:\\Music\\Love Story.wav");
        assert_eq!(c.files.len(), 1);
        assert_eq!(c.sound, "custom");
        // 删除选中项：回退内置音色，清空当前文件
        c.remove_file("D:\\Music\\晴天.mp3");
        assert!(c.files.is_empty());
        assert!(c.file.is_empty());
        assert_eq!(c.sound, "chime");
        // custom 但当前文件为空 → 回退
        c.sound = "custom".into();
        c.normalize();
        assert_eq!(c.sound, "chime");
        // 空串 / 重复项被清理
        c.files = vec!["  ".into(), "a.mp3".into(), "a.mp3".into()];
        c.normalize();
        assert_eq!(c.files, vec!["a.mp3".to_string()]);
    }

    #[test]
    fn note_window_and_popup_have_transparent_rounded_corners() {
        crate::ui::ensure_thread_com();
        let device = windows_canvas::GpuDevice::new_warp().expect("warp device");
        let p = crate::gfx::Painter::new(&device);

        // 1) 记事窗口：四角圆弧外 alpha=0，中心不透明
        let rt = device
            .create_render_target(WIN_W.round() as u32, WIN_H.round() as u32)
            .expect("ev render target");
        let mut e = EvUi::new();
        e.today = Date::new(2026, 12, 29);
        e.opened = true;
        rt.draw(|s| {
            s.clear(windows_canvas::ColorF::new(0.0, 0.0, 0.0, 0.0));
            e.draw(&p, s);
            Ok(())
        })
        .expect("draw ev");
        let px = rt.read_pixels().expect("read ev pixels");
        let alpha_at = |buf: &[u8], w: u32, x: u32, y: u32| buf[((y * w + x) * 4 + 3) as usize];
        let (w0, h0) = (rt.width(), rt.height());
        assert_eq!(alpha_at(&px, w0, 0, 0), 0, "note top-left corner should be transparent");
        assert_eq!(alpha_at(&px, w0, w0 - 1, 0), 0, "note top-right corner should be transparent");
        assert_eq!(alpha_at(&px, w0, 0, h0 - 1), 0, "note bottom-left corner should be transparent");
        assert_eq!(alpha_at(&px, w0, w0 - 1, h0 - 1), 0, "note bottom-right corner should be transparent");
        assert!(alpha_at(&px, w0, w0 / 2, h0 / 2) >= 250, "note center should be opaque");
        drop(rt);

        // 2) 提醒弹窗：四角圆弧外 alpha=0，卡片内部不透明
        let pop = Popup {
            items: Vec::new(),
            chime: true,
            chime_sound: "chime".into(),
            today: Date::new(2026, 12, 29),
        };
        let (pw, ph) = EvUi::popup_card_size(&pop);
        let pw_px = pw.round() as u32;
        let ph_px = ph.round() as u32;
        let prt = device.create_render_target(pw_px, ph_px).expect("pop render target");
        let mut pu = EvUi::new();
        pu.today = Date::new(2026, 12, 29);
        pu.popup = Some(pop);
        prt.draw(|s| {
            s.clear(windows_canvas::ColorF::new(0.0, 0.0, 0.0, 0.0));
            pu.draw_popup_window(&p, s);
            Ok(())
        })
        .expect("draw pop");
        let ppx = prt.read_pixels().expect("read pop pixels");
        assert_eq!(alpha_at(&ppx, pw_px, 0, 0), 0, "popup top-left corner should be transparent");
        assert_eq!(alpha_at(&ppx, pw_px, pw_px - 1, ph_px - 1), 0, "popup bottom-right corner should be transparent");
        assert!(alpha_at(&ppx, pw_px, pw_px / 2, ph_px / 2) >= 250, "popup center should be opaque");
        drop(prt);
        crate::ui::clear_skin_bitmap_cache();
    }
}
