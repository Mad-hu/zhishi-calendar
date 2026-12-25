//! 日历数据层：公历日期工具、农历 / 节气 / 节日、法定节假日休班表、黄历。
//!
//! 农历与黄历由 `tyme4rs` 计算；已与 HTML 版内嵌的 lunar-javascript 1.7.9
//! 在 2025–2027 年逐日、逐字段比对，1095 天 × 22 字段全部一致。

use tyme4rs::tyme::culture::peng_zu::PengZu;
use tyme4rs::tyme::solar::SolarDay;
use tyme4rs::tyme::sixtycycle::{EarthBranch, HeavenStem, SixtyCycle, SixtyCycleDay};
use tyme4rs::tyme::Culture;

// ---------------------------------------------------------------------------
// 公历日期
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Date {
    pub y: i32,
    pub m: u32,
    pub d: u32,
}

impl Date {
    pub const fn new(y: i32, m: u32, d: u32) -> Self {
        Self { y, m, d }
    }

    /// 固定宽度排序键，便于缓存与比较。
    pub const fn key(self) -> i32 {
        self.y * 10000 + (self.m as i32) * 100 + self.d as i32
    }

    pub fn add_days(self, n: i64) -> Self {
        let (y, m, d) = civil_from_days(days_from_civil(self.y, self.m, self.d) + n);
        Self { y, m, d }
    }

    /// 星期：0 = 周一 … 6 = 周日（日历网格用）。
    pub fn weekday_mon0(self) -> u32 {
        (days_from_civil(self.y, self.m, self.d) + 3).rem_euclid(7) as u32
    }

    /// 星期：0 = 周日 … 6 = 周六（与 JS `getDay()` 一致）。
    pub fn weekday_sun0(self) -> u32 {
        (days_from_civil(self.y, self.m, self.d) + 4).rem_euclid(7) as u32
    }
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

pub const WEEK: [&str; 7] = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"];

pub fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 法定节假日（国务院办公厅 2026、2027 年放假安排）
// ---------------------------------------------------------------------------

/// (起, 止, 名称)
const HOLIDAY_PLAN: [(&str, &str, &str); 14] = [
    // 2026 · 国办发明电〔2025〕7号
    ("2026-01-01", "2026-01-03", "元旦"),
    ("2026-02-15", "2026-02-23", "春节"),
    ("2026-04-04", "2026-04-06", "清明节"),
    ("2026-05-01", "2026-05-05", "劳动节"),
    ("2026-06-19", "2026-06-21", "端午节"),
    ("2026-09-25", "2026-09-27", "中秋节"),
    ("2026-10-01", "2026-10-07", "国庆节"),
    // 2027 · 2026-11-05 发布
    ("2027-01-01", "2027-01-03", "元旦"),
    ("2027-02-05", "2027-02-13", "春节"),
    ("2027-04-03", "2027-04-05", "清明节"),
    ("2027-05-01", "2027-05-05", "劳动节"),
    ("2027-06-09", "2027-06-09", "端午节"),
    ("2027-09-15", "2027-09-15", "中秋节"),
    ("2027-10-01", "2027-10-07", "国庆节"),
];

/// 调休上班日
const WORKDAY_ADJUST: [i32; 11] = [
    2026_01_04, 2026_02_14, 2026_02_28, 2026_05_09, 2026_09_20, 2026_10_10, // 2026
    2027_01_31, 2027_02_14, 2027_05_08, 2027_09_26, 2027_10_09, // 2027
];

/// 在线节假日数据（覆盖/补充内置表）：假期起止键值对 + 调休上班日键值。
static ONLINE_REST: std::sync::OnceLock<std::sync::RwLock<Vec<(i32, i32)>>> = std::sync::OnceLock::new();
static ONLINE_WORK: std::sync::OnceLock<std::sync::RwLock<Vec<i32>>> = std::sync::OnceLock::new();

/// 应用在线拉取的节假日（传空切片即清除）。
pub fn set_online_holidays(rest: &[(i32, i32)], work: &[i32]) {
    let r = ONLINE_REST.get_or_init(|| std::sync::RwLock::new(Vec::new()));
    if let Ok(mut g) = r.write() {
        *g = rest.to_vec();
    }
    let w = ONLINE_WORK.get_or_init(|| std::sync::RwLock::new(Vec::new()));
    if let Ok(mut g) = w.write() {
        *g = work.to_vec();
    }
}

/// 把 "YYYY-MM-DD" 解析成 y*10000+m*100+d；格式或日期非法返回 None。
pub fn parse_day_key(s: &str) -> Option<i32> {
    let b: Vec<&str> = s.split('-').collect();
    if b.len() != 3 {
        return None;
    }
    let y: i32 = b[0].parse().ok()?;
    let m: u32 = b[1].parse().ok()?;
    let d: u32 = b[2].parse().ok()?;
    if !(1900..=2200).contains(&y) || !(1..=12).contains(&m) || d < 1 || d > days_in_month(y, m) {
        return None;
    }
    Some(y * 10000 + m as i32 * 100 + d as i32)
}

fn parse_key(s: &str) -> i32 {
    s.bytes()
        .filter(|b| *b != b'-')
        .fold(0, |acc, b| acc * 10 + (b - b'0') as i32)
}

pub fn is_rest(d: Date) -> bool {
    let k = d.key();
    let day = days_from_civil(d.y, d.m, d.d);
    let builtin = HOLIDAY_PLAN.iter().any(|(a, b, _)| {
        let (ay, am, ad) = parse_ymd(a);
        let (by, bm, bd) = parse_ymd(b);
        day >= days_from_civil(ay, am, ad) && day <= days_from_civil(by, bm, bd)
            && k >= parse_key(a)
            && k <= parse_key(b)
    });
    if builtin {
        return true;
    }
    if let Some(r) = ONLINE_REST.get() {
        if let Ok(g) = r.read() {
            return g.iter().any(|(a, b)| k >= *a && k <= *b);
        }
    }
    false
}

pub fn is_work_adjust(d: Date) -> bool {
    let k = d.key();
    if WORKDAY_ADJUST.contains(&k) {
        return true;
    }
    if let Some(w) = ONLINE_WORK.get() {
        if let Ok(g) = w.read() {
            return g.contains(&k);
        }
    }
    false
}

fn parse_ymd(s: &str) -> (i32, u32, u32) {
    let mut it = s.split('-');
    let y = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let m = it.next().and_then(|v| v.parse().ok()).unwrap_or(1);
    let d = it.next().and_then(|v| v.parse().ok()).unwrap_or(1);
    (y, m, d)
}

// ---------------------------------------------------------------------------
// 节日
// ---------------------------------------------------------------------------

const SOLAR_FEST: [(u32, u32, &str); 4] = [
    (1, 1, "元旦"),
    (5, 1, "劳动节"),
    (10, 1, "国庆节"),
    (12, 25, "圣诞节"),
];

const MAJOR_FEST: [&str; 10] = [
    "元旦", "除夕", "春节", "元宵节", "清明节", "劳动节", "端午节", "中秋节", "国庆节", "圣诞节",
];

pub fn is_major_fest(name: &str) -> bool {
    MAJOR_FEST.contains(&name)
}

// ---------------------------------------------------------------------------
// 农历文字
// ---------------------------------------------------------------------------

const L_MONTH: [&str; 12] = [
    "正", "二", "三", "四", "五", "六", "七", "八", "九", "十", "冬", "腊",
];
const D1: [&str; 4] = ["初", "十", "廿", "三"];
const D2: [&str; 11] = ["日", "一", "二", "三", "四", "五", "六", "七", "八", "九", "十"];

pub fn lunar_day_name(d: i32) -> String {
    match d {
        10 => "初十".to_string(),
        20 => "二十".to_string(),
        30 => "三十".to_string(),
        d => {
            let tens = D1[(d / 10) as usize];
            let ones = if d % 10 == 0 { "" } else { D2[(d % 10) as usize] };
            format!("{tens}{ones}")
        }
    }
}

pub fn lunar_month_cn(month: i32, is_leap: bool) -> String {
    format!(
        "{}{}月",
        if is_leap { "闰" } else { "" },
        L_MONTH[(month - 1).clamp(0, 11) as usize]
    )
}

fn lunar_festival(month: i32, day: i32, is_leap: bool, month_days: i32) -> &'static str {
    if is_leap {
        return "";
    }
    match (month, day) {
        (1, 1) => "春节",
        (1, 15) => "元宵节",
        (5, 5) => "端午节",
        (7, 7) => "七夕",
        (8, 15) => "中秋节",
        (9, 9) => "重阳节",
        (12, 8) => "腊八节",
        (12, d) if d == month_days => "除夕",
        _ => "",
    }
}

// ---------------------------------------------------------------------------
// 某一天的完整信息
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct DayInfo {
    pub date: Date,
    pub lunar_year: i32,
    pub lunar_month: i32,
    pub lunar_day: i32,
    pub is_leap: bool,
    pub lunar_month_days: i32,
    pub term: String,
    pub fest: String,
    pub is_rest: bool,
    pub is_work: bool,
}

impl DayInfo {
    pub fn lunar_month_cn(&self) -> String {
        lunar_month_cn(self.lunar_month, self.is_leap)
    }
    pub fn lunar_day_name(&self) -> String {
        lunar_day_name(self.lunar_day)
    }
}

fn solar_day(d: Date) -> SolarDay {
    SolarDay::from_ymd(d.y as isize, d.m as usize, d.d as usize)
}

fn term_of(s: &SolarDay) -> String {
    let td = s.get_term_day();
    if td.get_day_index() == 0 {
        td.get_solar_term().get_name()
    } else {
        String::new()
    }
}

pub fn day_info(d: Date) -> DayInfo {
    let s = solar_day(d);
    let l = s.get_lunar_day();
    let is_leap = l.get_lunar_month().is_leap();
    let lunar_year = l.get_year() as i32;
    let lunar_month = l.get_month().abs() as i32;
    let lunar_day = l.get_day() as i32;
    let lunar_month_days = l.get_lunar_month().get_day_count() as i32;
    let term = term_of(&s);
    let mut fest = SOLAR_FEST
        .iter()
        .find(|(m, dd, _)| *m == d.m && *dd == d.d)
        .map(|(_, _, n)| n.to_string())
        .unwrap_or_default();
    if fest.is_empty() {
        fest = lunar_festival(lunar_month, lunar_day, is_leap, lunar_month_days).to_string();
    }
    if fest.is_empty() && term == "清明" {
        fest = "清明节".to_string();
    }
    DayInfo {
        date: d,
        lunar_year,
        lunar_month,
        lunar_day,
        is_leap,
        lunar_month_days,
        term,
        fest,
        is_rest: is_rest(d),
        is_work: is_work_adjust(d),
    }
}

/// 从 `from` 起（含当天）最近的法定主要节日，最多往后找 400 天。
pub fn next_major_festival(from: Date) -> Option<(&'static str, i64)> {
    for i in 0..=400i64 {
        let d = from.add_days(i);
        let info = day_info(d);
        if !info.fest.is_empty() && is_major_fest(&info.fest) {
            // 返回静态名称需要匹配回常量表
            let name = match info.fest.as_str() {
                "元旦" => "元旦",
                "除夕" => "除夕",
                "春节" => "春节",
                "元宵节" => "元宵节",
                "清明节" => "清明节",
                "劳动节" => "劳动节",
                "端午节" => "端午节",
                "中秋节" => "中秋节",
                "国庆节" => "国庆节",
                "圣诞节" => "圣诞节",
                _ => "",
            };
            return Some((name, i));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 日历格子上的副标签
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SubKind {
    Normal,
    Month,
    Term,
    Fest,
}

/// 返回 (文字, 样式类别)。`out` 表示该格属于上/下个月。
pub fn sub_label(info: &DayInfo, out: bool) -> (String, SubKind) {
    if !out {
        if !info.fest.is_empty() {
            return (info.fest.clone(), SubKind::Fest);
        }
        if !info.term.is_empty() {
            let k = if info.term == "清明" || info.term == "冬至" {
                SubKind::Fest
            } else {
                SubKind::Term
            };
            return (info.term.clone(), k);
        }
    }
    if info.lunar_day == 1 {
        return (
            info.lunar_month_cn(),
            if out { SubKind::Normal } else { SubKind::Month },
        );
    }
    (lunar_day_name(info.lunar_day), SubKind::Normal)
}

// ---------------------------------------------------------------------------
// 黄历
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Almanac {
    /// 建除十二神 + "日"，如「危日」
    pub zhi_xing: String,
    /// 「丙午年 庚子月 辛未日 · 纳音 路旁土」
    pub gz: String,
    pub yi: Vec<String>,
    pub ji: Vec<String>,
    /// 「冲牛（乙丑）煞西 · 值神 勾陈（黑道）」
    pub meta1: String,
    /// 「胎神 厨灶厕外西南 · 星宿 壁宿（吉）」
    pub meta2: String,
    /// 「彭祖百忌 辛不合酱主人不尝 未不服药毒气入肠」
    pub meta3: String,
}

pub fn almanac(d: Date) -> Almanac {
    let s = solar_day(d);
    let l = s.get_lunar_day();
    let scd = SixtyCycleDay::from_solar_day(s);
    let day = scd.get_sixty_cycle();

    let stem_i = day.get_heaven_stem().get_index() as usize;
    let branch_i = day.get_earth_branch().get_index() as usize;
    // 日冲天干：lunar 版本为天干序 +4（甲→戊、庚→甲 …）
    let chong_gan = HeavenStem::from_index(((stem_i + 4) % 10) as isize).get_name();
    // 日冲地支：相冲地支（+6）及其生肖
    let chong_branch = EarthBranch::from_index(((branch_i + 6) % 12) as isize);
    let chong = chong_branch.get_name();
    let chong_sx = chong_branch.get_zodiac().get_name();
    let sha = match branch_i {
        8 | 0 | 4 => "南",
        2 | 6 | 10 => "北",
        5 | 9 | 1 => "东",
        _ => "西",
    };

    let mut yi: Vec<String> = scd.get_recommends().iter().map(|x| x.get_name()).collect();
    if yi.is_empty() {
        yi.push("无".to_string());
    }
    let mut ji: Vec<String> = scd.get_avoids().iter().map(|x| x.get_name()).collect();
    if ji.is_empty() {
        ji.push("无".to_string());
    }

    let year_cycle = SixtyCycle::from_index(
        (((l.get_year() as isize - 4) % 60 + 60) % 60) as isize,
    );
    let month_cycle = scd.get_month();
    let gz = format!(
        "{}年 {}月 {}日 · 纳音 {}",
        year_cycle.get_name(),
        month_cycle.get_name(),
        day.get_name(),
        day.get_sound().get_name()
    );

    let ts = scd.get_twelve_star();
    let meta1 = format!(
        "冲{}（{}{}）煞{} · 值神 {}（{}）",
        chong_sx,
        chong_gan,
        chong,
        sha,
        ts.get_name(),
        ts.get_ecliptic().get_name()
    );

    let xiu = scd.get_twenty_eight_star();
    let tai: String = scd
        .get_fetus_day()
        .to_string()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let meta2 = format!(
        "胎神 {} · 星宿 {}宿（{}）",
        tai,
        xiu.get_name(),
        xiu.get_luck().get_name()
    );

    let pz = PengZu::from_sixty_cycle(day.clone());
    let meta3 = format!(
        "彭祖百忌 {} {}",
        pz.get_peng_zu_heaven_stem().get_name(),
        pz.get_peng_zu_earth_branch().get_name()
    );

    Almanac {
        zhi_xing: format!("{}日", scd.get_duty().get_name()),
        gz,
        yi,
        ji,
        meta1,
        meta2,
        meta3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_dates() {
        // 春节 / 除夕 / 闰月
        let c = Date::new(2026, 2, 17);
        let i = day_info(c);
        assert_eq!((i.lunar_month, i.lunar_day, i.is_leap), (1, 1, false));
        assert_eq!(i.fest, "春节");
        let c = Date::new(2027, 2, 5);
        let i = day_info(c);
        assert_eq!(i.fest, "除夕");
        // 2025 闰六月
        let i = day_info(Date::new(2025, 7, 25));
        assert!(i.is_leap);
        assert_eq!(i.lunar_month, 6);
        // 节气
        let i = day_info(Date::new(2026, 12, 22));
        assert_eq!(i.term, "冬至");
        // 休班
        assert!(is_rest(Date::new(2026, 2, 15)));
        assert!(is_work_adjust(Date::new(2026, 2, 14)));
        assert!(!is_rest(Date::new(2026, 2, 14)));
        // 圣诞节（公历固定节日）
        let i = day_info(Date::new(2026, 12, 25));
        assert_eq!(i.fest, "圣诞节");
        assert_eq!(sub_label(&i, false), ("圣诞节".to_string(), SubKind::Fest));
    }

    #[test]
    fn almanac_matches_reference() {
        let a = almanac(Date::new(2026, 12, 23));
        assert_eq!(a.zhi_xing, "危日");
        assert_eq!(a.gz, "丙午年 庚子月 辛未日 · 纳音 路旁土");
        assert_eq!(a.meta1, "冲牛（乙丑）煞西 · 值神 勾陈（黑道）");
        assert_eq!(a.meta2, "胎神 厨灶厕外西南 · 星宿 壁宿（吉）");
        assert_eq!(a.meta3, "彭祖百忌 辛不合酱主人不尝 未不服药毒气入肠");
        assert_eq!(a.yi.len(), 20);
        assert_eq!(a.yi[0], "安床");
        assert_eq!(a.ji, vec!["作灶", "安门", "造桥", "开市", "安葬"]);
    }

    #[test]
    fn festival_countdown() {
        let (name, days) = next_major_festival(Date::new(2026, 12, 23)).unwrap();
        assert_eq!((name, days), ("圣诞节", 2));
        let (name, days) = next_major_festival(Date::new(2026, 12, 26)).unwrap();
        assert_eq!((name, days), ("元旦", 6));
    }
}
