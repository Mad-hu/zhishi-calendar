//! 法定节假日在线数据：
//! 启动时优先读取本地缓存（`%LOCALAPPDATA%\ZhishiCalendar\holidays.json`），
//! 有数据且覆盖下一年时不再重复请求；缺失或过期时从仓库拉取一次并写回本地。
//! 拉取失败（离线 / 网络异常）时直接回退内置数据与已有缓存。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::calendar;
use crate::net;
use crate::store;

/// 一段法定假期（含首尾）。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HolidaySpan {
    pub start: String,
    pub end: String,
    #[serde(default)]
    pub name: String,
}

/// `data/holidays.json`（随仓库发布）与本地缓存共用格式。
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct HolidayData {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub plan: Vec<HolidaySpan>,
    #[serde(default)]
    pub work: Vec<String>,
    /// 本地缓存写入时间（Unix 秒）；在线文件不带该字段
    #[serde(default)]
    pub fetched_at: u64,
}

/// 在线数据地址：优先 jsDelivr 国内可用的节点，其次 gh-proxy 镜像（国内直连 GitHub raw 不稳）。
const URLS: [&str; 3] = [
    "https://gcore.jsdelivr.net/gh/Mad-hu/zhishi-calendar@main/data/holidays.json",
    "https://testingcf.jsdelivr.net/gh/Mad-hu/zhishi-calendar@main/data/holidays.json",
    "https://gh-proxy.com/https://raw.githubusercontent.com/Mad-hu/zhishi-calendar/main/data/holidays.json",
];

fn cache_file() -> PathBuf {
    store::cache_dir().join("holidays.json")
}

impl HolidayData {
    /// 解析成日历内核使用的键值：((起, 止) 列表, 调休上班日列表)。
    pub fn to_keys(&self) -> Option<(Vec<(i32, i32)>, Vec<i32>)> {
        let mut rest = Vec::with_capacity(self.plan.len());
        for sp in &self.plan {
            let a = calendar::parse_day_key(&sp.start)?;
            let b = calendar::parse_day_key(&sp.end)?;
            if a > b {
                return None;
            }
            rest.push((a, b));
        }
        let mut work = Vec::with_capacity(self.work.len());
        for w in &self.work {
            work.push(calendar::parse_day_key(w)?);
        }
        Some((rest, work))
    }

    /// 数据有效：至少有一段合法假期，且全部日期字段可解析、起止顺序正确。
    pub fn valid(&self) -> bool {
        match self.to_keys() {
            Some((rest, _)) => !rest.is_empty() || !self.work.is_empty(),
            None => false,
        }
    }

    /// 已覆盖的最大年份（含调休日）。
    pub fn max_year(&self) -> i32 {
        let ys = self
            .plan
            .iter()
            .flat_map(|sp| [&sp.start, &sp.end])
            .chain(self.work.iter())
            .filter_map(|s| s.get(..4).and_then(|y| y.parse::<i32>().ok()));
        ys.max().unwrap_or(0)
    }
}

pub fn load_cache() -> Option<HolidayData> {
    let raw = std::fs::read(cache_file()).ok()?;
    let d: HolidayData = serde_json::from_slice(&raw).ok()?;
    if d.valid() {
        Some(d)
    } else {
        None
    }
}

pub fn save_cache(d: &HolidayData) {
    let f = cache_file();
    if let Some(dir) = f.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(b) = serde_json::to_vec_pretty(d) {
        let _ = std::fs::write(f, b);
    }
}

/// 应用数据到日历内核（立即生效，下次 rebuild 生效于界面）。
pub fn apply(d: &HolidayData) {
    if let Some((rest, work)) = d.to_keys() {
        calendar::set_online_holidays(&rest, &work);
    }
}

/// 启动时调用：读取本地缓存并应用；返回是否还需要在线拉取。
/// 已有数据且覆盖到 `today_year + 1` 时不再请求（有数据不再重复拉）。
pub fn init(today_year: i32) -> bool {
    match load_cache() {
        Some(d) => {
            apply(&d);
            d.max_year() < today_year + 1
        }
        None => true,
    }
}

/// 在线拉取一次（后台线程，栈 128KB）。成功时结果里带原始数据（未写缓存）。
pub fn spawn_fetch(send: impl FnOnce(Result<HolidayData, String>) + Send + 'static) {
    let _ = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            let mut last = String::from("获取失败");
            for u in URLS {
                match net::get_url(u, 8000, 256 * 1024) {
                    Ok(raw) => match serde_json::from_slice::<HolidayData>(&raw) {
                        Ok(d) if d.valid() => {
                            send(Ok(d));
                            return;
                        }
                        Ok(_) => last = "节假日数据无效".into(),
                        Err(_) => last = "节假日数据解析失败".into(),
                    },
                    Err(e) => last = e,
                }
            }
            send(Err(last));
        });
}

/// 写入缓存并生效。
pub fn store_online(d: &HolidayData) {
    let mut d2 = d.clone();
    d2.fetched_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|x| x.as_secs())
        .unwrap_or(0);
    save_cache(&d2);
    apply(&d2);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::{Date, is_rest, is_work_adjust};

    #[test]
    fn parse_data_and_apply() {
        let raw = r#"{
            "version": 1,
            "updated": "2028-11-01",
            "source": "test",
            "plan": [
                {"start": "2028-01-01", "end": "2028-01-03", "name": "元旦"},
                {"start": "2028-10-01", "end": "2028-10-07", "name": "国庆节"}
            ],
            "work": ["2028-09-30", "2028-01-08"]
        }"#;
        let d: HolidayData = serde_json::from_str(raw).expect("parse");
        assert!(d.valid());
        assert_eq!(d.max_year(), 2028);
        apply(&d);
        assert!(is_rest(Date::new(2028, 1, 2)));
        assert!(is_rest(Date::new(2028, 10, 7)));
        assert!(!is_rest(Date::new(2028, 1, 4)));
        assert!(is_work_adjust(Date::new(2028, 9, 30)));
        assert!(is_work_adjust(Date::new(2028, 1, 8)));
        assert!(!is_work_adjust(Date::new(2028, 9, 29)));
        // 内置数据仍然有效
        assert!(is_rest(Date::new(2026, 2, 17)));
        // 清理全局状态，避免影响其它测试
        calendar::set_online_holidays(&[], &[]);
    }

    #[test]
    fn rejects_invalid_data() {
        let empty: HolidayData = serde_json::from_str::<HolidayData>(r#"{"plan": []}"#).unwrap();
        assert!(!empty.valid());
        let bad: HolidayData =
            serde_json::from_str(r#"{"plan": [{"start": "2028-10-07", "end": "2028-10-01"}], "work": []}"#).unwrap();
        assert!(!bad.valid());
        let bad2: HolidayData =
            serde_json::from_str(r#"{"plan": [{"start": "2028-13-40", "end": "2028-13-41"}], "work": []}"#).unwrap();
        assert!(!bad2.valid());
        assert!(!bad2.valid() && bad.to_keys().is_none());
    }
}
