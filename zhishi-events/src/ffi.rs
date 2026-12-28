//! 插件 C ABI：宿主 `LoadLibraryW` 后取导出表调用，插件不自行开线程、不依赖宿主内部类型。
//!
//! 导出函数（全部 `extern "C"`）：
//! - `ze_abi_version() -> u32`：ABI 版本号（当前 1），宿主不匹配时拒绝加载；
//! - `ze_create(data_dir_utf8) -> *mut Plugin`：打开（或初始化）数据目录，读写 `<data_dir>/notes.json`；
//! - `ze_destroy(plugin)`：释放实例（各写操作已即时落盘，销毁时不覆写磁盘，避免覆盖外部刚改的 JSON）；
//! - `ze_call(plugin, op, arg_json) -> *mut c_char`：调用一个操作，返回 JSON（`{"ok": true, ...}` 或 `{"ok": false, "error": "..."}`），
//!   返回值由 `ze_free` 释放；
//! - `ze_free(str)`：释放 `ze_call` 返回的字符串。
//!
//! 操作一览（`op`）：
//! - `info`：`{}` → 数量 / 音量设置等概览；
//! - `badge`：`{"from":"YYYY-MM-DD","to":"YYYY-MM-DD"}` → `{"counts":{"日期": 未完成数}}`（只含 >0 的日期）；
//! - `day`：`{"date":"YYYY-MM-DD"}` → 当天未完成 / 已完成事项（日历悬停气泡）；
//! - `list`：`{"today":"YYYY-MM-DD","dayStartMs":i64,"dayEndMs":i64}` → 列表分组项（记事窗口）；
//! - `get`：`{"id"}` → 单条完整事件（编辑回填）；
//! - `save`：`{"event": {...}}` → 新增或按 id 更新（空 id 自动生成），做规则规范化与落盘；
//! - `delete`：`{"id"}` → 删除并落盘；
//! - `toggle`：`{"id","key","done":bool,"nowMs":i64}` → 待办按出现日期勾选 / 取消；
//! - `tick`：`{"date":"YYYY-MM-DD","h":u32,"m":u32}` → 到点提醒（`due`）与整点报时（`chime`）；
//! - `snooze`：稍后提醒（`eventId, day, key, sound, now:{date,h,m}, minutes`）；
//! - `chime_set`：`{"chime":{...},"defaultTime":"HH:MM"}` → 规范化后保存并返回生效值。

use std::ffi::{CStr, CString, c_char, c_int};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::day::Day;
use crate::engine::{DueItem, Engine};
use crate::model::{Cal, Event, EventKind, Repeat, StoreFile, parse_hhmm};
use crate::query;

pub const ABI_VERSION: u32 = 1;

pub struct Plugin {
    path: PathBuf,
    store: StoreFile,
    engine: Engine,
    /// 上次读到 / 写出的文件指纹（mtime+length），用于发现外部编辑（AI 工具 / 手动修改）
    sig: Option<(u128, u64)>,
    /// 外部把文件改成了非法 JSON：保留内存数据，等文件修好或下次保存前先备份坏文件
    external_bad: bool,
}

fn err(msg: impl Into<String>) -> Value {
    json!({ "ok": false, "error": msg.into() })
}

impl Plugin {
    /// 打开数据目录：数据文件为 `<data_dir>/notes.json`。旧版 `<data_dir>/plugins/zhishi-events/data.json`
    /// 存在且新文件缺失时自动迁移一份到 `notes.json`（不删除旧文件）。
    pub fn open(data_dir: &Path) -> Self {
        let path = data_dir.join("notes.json");
        let legacy = data_dir.join("plugins").join("zhishi-events").join("data.json");
        if !path.exists() && legacy.is_file() {
            if std::fs::create_dir_all(data_dir).is_ok() {
                let _ = std::fs::copy(&legacy, &path);
            }
        }
        let store = StoreFile::load_or_default(&path);
        let sig = crate::model::file_sig(&path);
        Self {
            path,
            store,
            engine: Engine::new(),
            sig,
            external_bad: false,
        }
    }

    /// 外部工具 / 手动编辑后重新载入 `notes.json`：文件指纹变了且内容合法就热更新；
    /// 内容暂不合法则保留内存里的旧数据，等用户修好文件（不覆盖、不丢数据）。
    fn refresh_from_disk(&mut self) {
        let sig = crate::model::file_sig(&self.path);
        if sig == self.sig {
            return;
        }
        let Some(sig) = sig else { return };
        match std::fs::read_to_string(&self.path).ok().as_deref().and_then(StoreFile::parse_store) {
            Some(s) => {
                self.store = s;
                self.sig = Some(sig);
                self.external_bad = false;
            }
            None => {
                self.sig = Some(sig);
                self.external_bad = true;
            }
        }
    }

    /// 仅供测试：直接拿数据存储引用。
    #[cfg(test)]
    pub fn store(&self) -> &StoreFile {
        &self.store
    }

    fn persist(&mut self) -> (bool, Option<String>) {
        if self.external_bad {
            // 外部改坏的文件先留一份备份，避免程序保存时直接覆盖丢失
            let _ = std::fs::copy(&self.path, self.path.with_extension("json.external.bak"));
            self.external_bad = false;
        }
        match self.store.save_atomic(&self.path) {
            Ok(()) => {
                self.sig = crate::model::file_sig(&self.path);
                (true, None)
            }
            Err(e) => (false, Some(e.to_string())),
        }
    }

    fn find(&self, id: &str) -> Option<usize> {
        self.store.events.iter().position(|e| e.id == id)
    }

    fn next_id(&self) -> String {
        let mut max = 0u32;
        for ev in &self.store.events {
            if let Some(rest) = ev.id.strip_prefix('e') {
                if let Ok(n) = rest.parse::<u32>() {
                    max = max.max(n);
                }
            }
        }
        let mut n = max + 1;
        loop {
            let cand = format!("e{n}");
            if !self.store.events.iter().any(|e| e.id == cand) {
                return cand;
            }
            n += 1;
        }
    }

    /// 一条操作入口。宿主通过 `ze_call` 调用；单测也直接调它。
    pub fn handle(&mut self, op: &str, arg: Value) -> Value {
        self.refresh_from_disk();
        match op {
            "info" => self.op_info(),
            "badge" => self.op_badge(&arg),
            "day" => self.op_day(&arg),
            "list" => self.op_list(&arg),
            "get" => self.op_get(&arg),
            "save" => self.op_save(&arg),
            "delete" => self.op_delete(&arg),
            "toggle" => self.op_toggle(&arg),
            "tick" => self.op_tick(&arg),
            "snooze" => self.op_snooze(&arg),
            "chime_set" => self.op_chime_set(&arg),
            other => err(format!("unknown op: {other}")),
        }
    }

    fn op_info(&self) -> Value {
        json!({
            "ok": true,
            "count": self.store.events.len(),
            "chime": self.store.chime,
            "defaultTime": self.store.default_time,
        })
    }

    fn op_badge(&self, arg: &Value) -> Value {
        let from = arg.get("from").and_then(|v| v.as_str()).and_then(Day::parse);
        let to = arg.get("to").and_then(|v| v.as_str()).and_then(Day::parse);
        let (Some(a), Some(b)) = (from, to) else {
            return err("bad range");
        };
        let mut counts = serde_json::Map::new();
        let mut d = a;
        let mut guard = 0;
        while d <= b && guard < 800 {
            let n = query::open_count(&self.store.events, d);
            if n > 0 {
                counts.insert(d.key(), json!(n));
            }
            d = d.add_days(1);
            guard += 1;
        }
        json!({ "ok": true, "counts": counts })
    }

    fn op_day(&self, arg: &Value) -> Value {
        let Some(d) = arg.get("date").and_then(|v| v.as_str()).and_then(Day::parse) else {
            return err("bad date");
        };
        let (open, done) = query::split_items_on(&self.store.events, d);
        let mk = |ev: &Event| {
            json!({
                "id": ev.id,
                "title": ev.title,
                "type": ev.kind,
                "time": ev.time,
                "allDay": ev.time.trim().is_empty(),
                "remind": ev.remind,
                "repeat": ev.repeat,
                "cal": ev.cal,
                "note": ev.note,
            })
        };
        json!({
            "ok": true,
            "date": d.key(),
            "openCount": open.len(),
            "doneCount": done.len(),
            "open": open.iter().map(|e| mk(e)).collect::<Vec<_>>(),
            "done": done.iter().map(|e| mk(e)).collect::<Vec<_>>(),
        })
    }

    fn op_list(&self, arg: &Value) -> Value {
        let today = arg
            .get("today")
            .and_then(|v| v.as_str())
            .and_then(Day::parse)
            .unwrap_or_else(|| Day::new(2026, 1, 1));
        let tkey = today.key();
        let day_start = arg.get("dayStartMs").and_then(|v| v.as_i64()).unwrap_or(i64::MIN);
        let day_end = arg.get("dayEndMs").and_then(|v| v.as_i64()).unwrap_or(i64::MAX);
        let mut items: Vec<Value> = Vec::new();
        let base = |ev: &Event, group: &str, occ: &str| {
            json!({
                "group": group,
                "id": ev.id,
                "title": ev.title,
                "type": ev.kind,
                "date": occ,
                "cal": ev.cal,
                "lm": ev.lm,
                "ld": ev.ld,
                "time": ev.time,
                "remind": ev.remind,
                "repeat": ev.repeat,
                "note": ev.note,
            })
        };

        // 1) 已逾期（最久在前）
        for it in query::overdue(&self.store.events, today) {
            let mut v = base(it.ev, "overdue", &it.ev.date);
            v["days"] = json!(it.days);
            items.push(v);
        }
        // 2) 今天（跳过纪念日，纪念日单独在下方「纪念日」组；已完成待办只进「已完成」）
        let (open, _done) = query::split_items_on(&self.store.events, today);
        let mut todays: Vec<&Event> = open.into_iter().filter(|e| e.kind != EventKind::Anniv).collect();
        todays.sort_by(|a, b| {
            let ta = if a.time.is_empty() { "99:99" } else { a.time.as_str() };
            let tb = if b.time.is_empty() { "99:99" } else { b.time.as_str() };
            ta.cmp(tb)
        });
        for ev in todays {
            items.push(base(ev, "today", &tkey));
        }
        // 3) 即将到来（30 天内，不含今天）
        for it in query::upcoming(&self.store.events, today, 30) {
            let mut v = base(it.ev, "upcoming", &it.date.key());
            v["days"] = json!(it.days);
            items.push(v);
        }
        // 4) 纪念日（各自下一次，含今天）
        for it in query::anniversaries(&self.store.events, today) {
            let mut v = base(it.ev, "anniv", &it.date.key());
            v["days"] = json!(it.days);
            items.push(v);
        }
        // 5) 全部备忘（按日期倒序）
        for ev in query::memos(&self.store.events) {
            items.push(base(ev, "memo", &ev.date));
        }
        // 6) 已完成（按完成时间倒序）
        for it in query::completed(&self.store.events, day_start, day_end) {
            let mut v = base(it.ev, "done", &it.key);
            v["key"] = json!(it.key);
            v["ts"] = json!(it.ts);
            items.push(v);
        }

        json!({ "ok": true, "today": tkey, "items": items })
    }

    fn op_get(&self, arg: &Value) -> Value {
        let Some(id) = arg.get("id").and_then(|v| v.as_str()) else {
            return err("missing id");
        };
        match self.find(id) {
            Some(i) => json!({ "ok": true, "event": self.store.events[i] }),
            None => err("not found"),
        }
    }

    fn op_save(&mut self, arg: &Value) -> Value {
        let Some(raw) = arg.get("event").cloned() else {
            return err("missing event");
        };
        let Some(mut obj) = raw.as_object().cloned() else {
            return err("event must be object");
        };
        for (k, v) in [
            ("id", json!("")),
            ("type", json!("todo")),
            ("title", json!("")),
            ("date", json!("")),
            ("cal", json!("solar")),
            ("time", json!("")),
            ("remind", json!("none")),
            ("repeat", json!({"kind": "none"})),
            ("note", json!("")),
        ] {
            if !obj.contains_key(k) {
                obj.insert(k.to_string(), v);
            }
        }
        let mut ev: Event = match serde_json::from_value(Value::Object(obj)) {
            Ok(e) => e,
            Err(e) => return err(format!("bad event: {e}")),
        };
        if let Err(msg) = normalize_event(&mut ev) {
            return err(msg);
        }
        if ev.id.trim().is_empty() {
            ev.id = self.next_id();
        }
        let existing = self.find(&ev.id);
        // 新建时若调用方带了与旧数据冲突的 id 视为更新；否则追加
        match existing {
            Some(i) => self.store.events[i] = ev.clone(),
            None => self.store.events.push(ev.clone()),
        }
        let (saved, save_err) = self.persist();
        let mut out = json!({ "ok": true, "id": ev.id, "saved": saved, "event": ev });
        if let Some(e) = save_err {
            out["saveError"] = json!(e);
        }
        out
    }

    fn op_delete(&mut self, arg: &Value) -> Value {
        let Some(id) = arg.get("id").and_then(|v| v.as_str()) else {
            return err("missing id");
        };
        let Some(i) = self.find(id) else {
            return err("not found");
        };
        self.store.events.remove(i);
        let (saved, _e) = self.persist();
        json!({ "ok": true, "saved": saved })
    }

    fn op_toggle(&mut self, arg: &Value) -> Value {
        let Some(id) = arg.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()) else {
            return err("missing id");
        };
        let key = arg
            .get("key")
            .or_else(|| arg.get("date"))
            .and_then(|v| v.as_str())
            .and_then(Day::parse)
            .map(|d| d.key());
        let Some(key) = key else {
            return err("bad key");
        };
        let done = arg.get("done").and_then(|v| v.as_bool()).unwrap_or(true);
        let now_ms = arg.get("nowMs").and_then(|v| v.as_i64()).unwrap_or(0);
        let Some(i) = self.find(&id) else {
            return err("not found");
        };
        let ev = &mut self.store.events[i];
        if ev.kind != EventKind::Todo {
            return err("not a todo");
        }
        if done {
            ev.done.insert(key.clone(), now_ms);
        } else {
            ev.done.remove(&key);
        }
        let (saved, _e) = self.persist();
        json!({ "ok": true, "saved": saved, "id": id, "key": key, "done": done })
    }

    fn op_tick(&mut self, arg: &Value) -> Value {
        let Some(d) = arg.get("date").and_then(|v| v.as_str()).and_then(Day::parse) else {
            return err("bad date");
        };
        let h = arg.get("h").and_then(|v| v.as_u64()).unwrap_or(0).min(23) as u32;
        let m = arg.get("m").and_then(|v| v.as_u64()).unwrap_or(0).min(59) as u32;
        let res = self.engine.tick(&self.store, d, h, m);
        let due: Vec<Value> = res
            .due
            .iter()
            .map(|it| {
                let ev = self.store.events.get(it.event_index);
                json!({
                    "eventId": it.event_id,
                    "eventIndex": it.event_index,
                    "day": it.day.key(),
                    "key": it.key,
                    "triggerMin": it.trigger_min,
                    "sound": it.sound,
                    "fromSnooze": it.from_snooze,
                    "title": ev.map(|e| e.title.clone()).unwrap_or_default(),
                    "type": ev.map(|e| e.kind).unwrap_or(EventKind::Remind),
                    "time": ev.map(|e| e.time.clone()).unwrap_or_default(),
                })
            })
            .collect();
        json!({
            "ok": true,
            "due": due,
            "chime": res.chime,
            "chimeSound": self.store.chime.sound,
        })
    }

    fn op_snooze(&mut self, arg: &Value) -> Value {
        let Some(event_id) = arg.get("eventId").and_then(|v| v.as_str()) else {
            return err("missing eventId");
        };
        let Some(day) = arg.get("day").and_then(|v| v.as_str()).and_then(Day::parse) else {
            return err("bad day");
        };
        let key = arg.get("key").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let sound = arg.get("sound").and_then(|v| v.as_bool()).unwrap_or(false);
        let minutes = arg.get("minutes").and_then(|v| v.as_i64()).unwrap_or(10);
        let now = arg.get("now").cloned().unwrap_or(Value::Null);
        let now_day = now.get("date").and_then(|v| v.as_str()).and_then(Day::parse).unwrap_or(day);
        let nh = now.get("h").and_then(|v| v.as_u64()).unwrap_or(0).min(23) as u32;
        let nm = now.get("m").and_then(|v| v.as_u64()).unwrap_or(0).min(59) as u32;
        let item = DueItem {
            event_id: event_id.to_string(),
            event_index: 0,
            day,
            key,
            trigger_min: 0,
            sound,
            from_snooze: true,
        };
        self.engine.snooze(&item, now_day.local_min(nh, nm), minutes);
        json!({ "ok": true, "pending": self.engine.has_pending_snooze() })
    }

    fn op_chime_set(&mut self, arg: &Value) -> Value {
        if let Some(c) = arg.get("chime") {
            let mut ch = match serde_json::from_value::<crate::model::Chime>(c.clone()) {
                Ok(c) => c,
                Err(e) => return err(format!("bad chime: {e}")),
            };
            ch.from = ch.from.min(23);
            ch.to = ch.to.clamp(1, 24);
            if ch.to < ch.from {
                ch.to = (ch.from + 1).min(24);
            }
            ch.minute = ch.minute.min(59);
            if !matches!(ch.sound.as_str(), "chime" | "bell" | "wood") {
                ch.sound = "chime".into();
            }
            self.store.chime = ch;
        }
        if let Some(dt) = arg.get("defaultTime").and_then(|v| v.as_str()) {
            match parse_hhmm(dt) {
                Some((h, m)) => self.store.default_time = format!("{h:02}:{m:02}"),
                None => return err("bad defaultTime"),
            }
        }
        let (saved, _e) = self.persist();
        json!({
            "ok": true,
            "saved": saved,
            "chime": self.store.chime,
            "defaultTime": self.store.default_time,
        })
    }
}

/// 保存前规范化（与原型 `evSaveDraft` 的规则对齐）：
/// - 标题必填、日期合法、时间合法；
/// - 农历仅允许 不重复 / 每月 / 每年，收起 `lm/ld`；
/// - 每 N 天至少 2 天；每周至少一天；每月公历自动补 `day`；
/// - 每小时时段 `to >= from`，修正非法值；
/// - 非待办清空 `done`。
pub fn normalize_event(ev: &mut Event) -> Result<(), String> {
    ev.title = ev.title.trim().to_string();
    if ev.title.is_empty() {
        return Err("名称不能为空".into());
    }
    if ev.title.chars().count() > 80 {
        ev.title = ev.title.chars().take(80).collect();
    }
    let anchor = Day::parse(&ev.date).ok_or_else(|| "日期无效".to_string())?;
    ev.date = anchor.key();

    // 时间
    if !ev.time.trim().is_empty() {
        match parse_hhmm(&ev.time) {
            Some((h, m)) => ev.time = format!("{h:02}:{m:02}"),
            None => return Err("提醒时间格式无效".into()),
        }
    } else {
        ev.time.clear();
    }

    // 农历 / 周期
    if ev.cal == Cal::Lunar {
        let lm = ev.lm.unwrap_or(1).clamp(1, 12);
        let ld = ev.ld.unwrap_or(1).clamp(1, 30);
        ev.lm = Some(lm);
        ev.ld = Some(ld);
        match &ev.repeat {
            Repeat::None | Repeat::Monthly { .. } | Repeat::Yearly => {}
            _ => ev.repeat = Repeat::None,
        }
        if let Repeat::Monthly { .. } = ev.repeat {
            ev.repeat = Repeat::Monthly { day: None };
        }
    } else {
        ev.lm = None;
        ev.ld = None;
    }

    match &mut ev.repeat {
        Repeat::EveryN { n } => {
            if *n < 2 {
                *n = 2;
            }
        }
        Repeat::Weekly { weekdays } => {
            weekdays.retain(|w| *w <= 6);
            weekdays.sort_unstable();
            weekdays.dedup();
            if weekdays.is_empty() {
                weekdays.push(anchor.weekday_sun0());
            }
        }
        Repeat::Monthly { day } => {
            if ev.cal == Cal::Solar {
                let dd = day.unwrap_or(anchor.d).clamp(1, 31);
                *day = Some(dd);
            } else {
                *day = None;
            }
        }
        Repeat::Hourly { minute, from, to } => {
            *minute = (*minute).min(59);
            *from = (*from).min(23);
            *to = (*to).clamp(1, 24);
            if *to <= *from {
                if *from >= 23 {
                    *from = 22;
                    *to = 23;
                } else {
                    *to = (*from + 1).min(24);
                }
            }
        }
        _ => {}
    }

    if ev.kind != EventKind::Todo {
        ev.done.clear();
    } else {
        // 只保留合法日期键
        ev.done.retain(|k, _| Day::parse(k).is_some());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// C ABI
// ---------------------------------------------------------------------------

fn cstr_to_str<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(p) }.to_str().ok()
}

fn to_c_string(v: &Value) -> *mut c_char {
    let text = v.to_string();
    match CString::new(text) {
        Ok(c) => c.into_raw(),
        Err(_) => CString::new(r#"{"ok":false,"error":"interior nul"}"#).unwrap().into_raw(),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ze_abi_version() -> u32 {
    ABI_VERSION
}

/// 打开插件实例；`data_dir` 为 UTF-8 的插件专属数据目录（不存在会自动创建）。
// 所有 FFI 边界用 catch_unwind 兜住：外部手改的 notes.json 若触发插件内部意外 panic，
// 也只返回错误 JSON 给宿主，绝不让 panic 跨 extern "C" 边界把整个日历进程 abort 掉。

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ze_create(data_dir: *const c_char) -> *mut Plugin {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Some(dir) = cstr_to_str(data_dir) else {
            return std::ptr::null_mut();
        };
        let dir = PathBuf::from(dir);
        if std::fs::create_dir_all(&dir).is_err() {
            return std::ptr::null_mut();
        }
        Box::into_raw(Box::new(Plugin::open(&dir)))
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ze_destroy(plugin: *mut Plugin) {
    if plugin.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        drop(unsafe { Box::from_raw(plugin) });
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ze_call(plugin: *mut Plugin, op: *const c_char, arg_json: *const c_char) -> *mut c_char {
    if plugin.is_null() {
        return to_c_string(&err("null plugin"));
    }
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let plugin = unsafe { &mut *plugin };
        let Some(op) = cstr_to_str(op) else {
            return err("null op");
        };
        let arg_text = cstr_to_str(arg_json).unwrap_or("{}");
        let arg: Value = serde_json::from_str(arg_text).unwrap_or(Value::Null);
        let arg = if arg.is_null() { json!({}) } else { arg };
        plugin.handle(op, arg)
    }));
    match res {
        Ok(out) => to_c_string(&out),
        Err(_) => to_c_string(&err("plugin internal panic")),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ze_free(s: *mut c_char) {
    if s.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        drop(unsafe { CString::from_raw(s) });
    }));
}

/// 兼容旧 C 头文件的整型返回占位（未使用；保留避免链接告警）。
#[unsafe(no_mangle)]
pub extern "C" fn ze_abi_check(v: c_int) -> c_int {
    if v == ABI_VERSION as c_int { 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zhishi-events-ffi-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn save_list_day_badge_flow() {
        let dir = tmp_dir("flow");
        let mut p = Plugin::open(&dir);

        // 新建一条每月待办
        let r = p.handle(
            "save",
            json!({"event":{
                "title":" 交房租 ","type":"todo","cal":"solar","date":"2026-12-28",
                "time":"9:05","remind":"both","repeat":{"kind":"monthly"},
                "note":"每月自动转给房东"
            }}),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["id"], "e1");
        assert_eq!(r["event"]["title"], "交房租");
        assert_eq!(r["event"]["time"], "09:05");
        assert_eq!(r["event"]["repeat"]["day"], 28);

        // 农历纪念日：月/日补齐、周期受限为不重复
        let r = p.handle(
            "save",
            json!({"event":{
                "id":"e2","title":"奶奶生日","type":"anniv","cal":"lunar",
                "date":"2026-12-28","lm":12,"ld":2,"repeat":{"kind":"weekly","weekdays":[1]},
                "remind":"none"
            }}),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["event"]["repeat"]["kind"], "none");
        assert_eq!(r["event"]["lm"], 12);

        // 名称必填
        let r = p.handle("save", json!({"event":{"title":"  ","date":"2026-12-28"}}));
        assert_eq!(r["ok"], false);

        // 徽标：12 月 28 日 2 项（待办 + 纪念日）
        let r = p.handle("badge", json!({"from":"2026-12-27","to":"2026-12-29"}));
        assert_eq!(r["counts"]["2026-12-28"], 2);
        assert!(r["counts"].get("2026-12-27").is_none());

        // 悬停气泡当天明细
        let r = p.handle("day", json!({"date":"2026-12-28"}));
        assert_eq!(r["openCount"], 2);
        assert_eq!(r["doneCount"], 0);

        // 列表：今天 2 项（纪念日不进今天分组），纪念日单独一组
        let r = p.handle("list", json!({"today":"2026-12-28","dayStartMs":0,"dayEndMs":0}));
        let items = r["items"].as_array().unwrap();
        let today_n = items.iter().filter(|x| x["group"] == "today").count();
        let anniv_n = items.iter().filter(|x| x["group"] == "anniv").count();
        assert_eq!(today_n, 1, "{r}");
        assert_eq!(anniv_n, 1, "{r}");

        // 勾选完成 → 徽标减一、进已完成
        let r = p.handle("toggle", json!({"id":"e1","key":"2026-12-28","done":true,"nowMs":1000}));
        assert_eq!(r["ok"], true);
        let r = p.handle("badge", json!({"from":"2026-12-28","to":"2026-12-28"}));
        assert_eq!(r["counts"]["2026-12-28"], 1);
        let r = p.handle("list", json!({"today":"2026-12-28","dayStartMs":0,"dayEndMs":2000}));
        let done_n = r["items"].as_array().unwrap().iter().filter(|x| x["group"] == "done").count();
        assert_eq!(done_n, 1, "{r}");

        // 删除 + 重新打开（落盘持久化）
        let r = p.handle("delete", json!({"id":"e2"}));
        assert_eq!(r["ok"], true);
        drop(p);
        let p2 = Plugin::open(&dir);
        assert_eq!(p2.store().events.len(), 1);
        assert_eq!(p2.store().events[0].id, "e1");
        assert!(p2.store().events[0].done.contains_key("2026-12-28"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tick_snooze_and_chime_set() {
        let dir = tmp_dir("tick");
        let mut p = Plugin::open(&dir);
        let r = p.handle(
            "save",
            json!({"event":{
                "id":"r1","title":"周会","type":"remind","date":"2026-12-28","time":"14:30",
                "remind":"both","repeat":{"kind":"none"}
            }}),
        );
        assert_eq!(r["ok"], true);

        assert!(p.handle("tick", json!({"date":"2026-12-28","h":14,"m":29}))["due"].as_array().unwrap().is_empty());
        let r = p.handle("tick", json!({"date":"2026-12-28","h":14,"m":30}));
        let due = r["due"].as_array().unwrap();
        assert_eq!(due.len(), 1, "{r}");
        assert_eq!(due[0]["eventId"], "r1");
        assert_eq!(due[0]["title"], "周会");
        assert_eq!(due[0]["sound"], true);
        // 同一分钟不重复
        assert!(p.handle("tick", json!({"date":"2026-12-28","h":14,"m":30}))["due"].as_array().unwrap().is_empty());

        // 稍后 10 分钟
        let r = p.handle(
            "snooze",
            json!({"eventId":"r1","day":"2026-12-28","key":"2026-12-28|r1|t","sound":true,
                   "now":{"date":"2026-12-28","h":14,"m":30},"minutes":10}),
        );
        assert_eq!(r["ok"], true);
        assert!(p.handle("tick", json!({"date":"2026-12-28","h":14,"m":39}))["due"].as_array().unwrap().is_empty());
        let r = p.handle("tick", json!({"date":"2026-12-28","h":14,"m":40}));
        let due = r["due"].as_array().unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0]["fromSnooze"], true);

        // 整点报时配置规范化
        let r = p.handle("chime_set", json!({"chime":{"on":true,"from":23,"to":2,"minute":75,"sound":"bell"},"defaultTime":"8:5"}));
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["chime"]["minute"], 59);
        assert_eq!(r["chime"]["to"], 24);
        assert_eq!(r["defaultTime"], "08:05");
        let r = p.handle("chime_set", json!({"defaultTime":"99:99"}));
        assert_eq!(r["ok"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn external_edit_hot_reload_and_backup() {
        let dir = tmp_dir("extedit");
        let mut p = Plugin::open(&dir);
        let r = p.handle(
            "save",
            json!({"event":{"title":"原标题","type":"todo","date":"2026-12-28"}}),
        );
        assert_eq!(r["ok"], true, "{r}");
        let path = dir.join("notes.json");
        assert!(path.is_file(), "应落盘为 notes.json");

        // 模拟外部 AI 工具 / 手动编辑：改标题 + 追加一条新事项
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["events"][0]["title"] = json!("外部改过的标题");
        v["events"].as_array_mut().unwrap().push(json!({
            "id":"e9","type":"remind","title":"外部新增","date":"2026-12-29","time":"08:00","remind":"popup"
        }));
        // 换行/长度变化以更新指纹（NTFS 纳秒级 mtime，仍保证与上次不同）
        let text = serde_json::to_string_pretty(&v).unwrap();
        std::fs::write(&path, format!("{text}\n")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(15));

        let r = p.handle("get", json!({"id":"e1"}));
        assert_eq!(r["event"]["title"], "外部改过的标题", "{r}");
        let r = p.handle("badge", json!({"from":"2026-12-29","to":"2026-12-29"}));
        assert_eq!(r["counts"]["2026-12-29"], 1, "{r}");

        // 外部写成坏 JSON：保留内存数据不丢；程序保存前备份坏文件
        std::fs::write(&path, b"{ broken json").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(15));
        let r = p.handle("get", json!({"id":"e1"}));
        assert_eq!(r["ok"], true, "坏文件期间应保留内存数据: {r}");
        assert_eq!(r["event"]["title"], "外部改过的标题");
        let r = p.handle(
            "save",
            json!({"event":{"id":"e1","title":"界面改名","type":"todo","date":"2026-12-28"}}),
        );
        assert_eq!(r["ok"], true, "{r}");
        let bak = dir.join("notes.json.external.bak");
        assert!(bak.is_file(), "坏文件应先备份为 .external.bak");
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), "{ broken json");
        // 之后恢复为合法文件且外部再改，仍能热加载
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["events"][0]["title"] = json!("再次外部修改");
        std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(15));
        let r = p.handle("get", json!({"id":"e1"}));
        assert_eq!(r["event"]["title"], "再次外部修改", "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_legacy_data_json() {
        let dir = tmp_dir("legacy");
        let old = dir.join("plugins").join("zhishi-events");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(
            old.join("data.json"),
            r#"{"v":1,"defaultTime":"09:00","events":[{"id":"e1","type":"memo","title":"旧数据","date":"2026-12-28"}]}"#,
        )
        .unwrap();
        let p = Plugin::open(&dir);
        assert!(dir.join("notes.json").is_file());
        assert_eq!(p.store().events.len(), 1);
        assert_eq!(p.store().events[0].title, "旧数据");
        assert!(old.join("data.json").is_file(), "旧文件保留不删");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ffi_roundtrip() {
        let dir = tmp_dir("abi");
        let d = CString::new(dir.to_string_lossy().to_string()).unwrap();
        let op = CString::new("save").unwrap();
        let arg = CString::new(r#"{"event":{"title":"喝水","type":"todo","date":"2026-12-28"}}"#).unwrap();
        unsafe {
            assert_eq!(ze_abi_version(), ABI_VERSION);
            assert_eq!(ze_abi_check(1), 1);
            assert_eq!(ze_abi_check(9), 0);
            let p = ze_create(d.as_ptr());
            assert!(!p.is_null());
            let out = ze_call(p, op.as_ptr(), arg.as_ptr());
            let s = CStr::from_ptr(out).to_str().unwrap().to_string();
            ze_free(out);
            let v: Value = serde_json::from_str(&s).unwrap();
            assert_eq!(v["ok"], true, "{s}");
            ze_destroy(p);
            assert!(ze_create(std::ptr::null()).is_null());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
