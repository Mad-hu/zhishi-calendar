//! 天气 / 城市搜索 / 定位 API（Open-Meteo + IP 定位）。

use serde_json::Value;

use crate::calendar::Date;
use crate::net;
use crate::ui_settings::SgItem;
use crate::wx::{Current, Day, Hour, WxData};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct City {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub geo: bool,
}


pub fn default_city() -> City {
    City { name: "北京".into(), lat: 39.9042, lon: 116.4074, geo: false }
}

/// 快捷城市（与 ui_settings::QUICK_CITIES 一一对应）。
pub const QUICK: [(&str, f64, f64); 6] = [
    ("北京", 39.9042, 116.4074),
    ("上海", 31.2304, 121.4737),
    ("广州", 23.1291, 113.2644),
    ("深圳", 22.5431, 114.0579),
    ("杭州", 30.2741, 120.1551),
    ("成都", 30.5728, 104.0668),
];

pub fn quick_city(i: usize) -> Option<City> {
    QUICK.get(i).map(|(n, lat, lon)| City { name: (*n).into(), lat: *lat, lon: *lon, geo: false })
}

// ---------------------------------------------------------------------------
// 本地时间 HH:MM
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct SystemTime {
    year: u16,
    month: u16,
    dow: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    ms: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(st: *mut SystemTime);
}

pub fn local_hm() -> String {
    let mut st = SystemTime::default();
    unsafe { GetLocalTime(&mut st) };
    format!("{:02}:{:02}", st.hour, st.minute)
}

// ---------------------------------------------------------------------------
// JSON 小工具
// ---------------------------------------------------------------------------

fn f32_at(v: &Value, i: usize) -> Option<f32> {
    v.get(i).and_then(|x| x.as_f64()).map(|x| x as f32)
}

fn f32_of(v: &Value, k: &str) -> Option<f32> {
    v.get(k).and_then(|x| x.as_f64()).map(|x| x as f32)
}

fn i32_of(v: &Value, k: &str) -> Option<i32> {
    v.get(k).and_then(|x| x.as_f64()).map(|x| x as i32)
}

fn str_at(v: &Value, i: usize) -> Option<&str> {
    v.get(i).and_then(|x| x.as_str())
}

fn parse_iso_date(s: &str) -> Option<Date> {
    let mut it = s.split('-');
    let y = it.next()?.parse::<i32>().ok()?;
    let m = it.next()?.parse::<u32>().ok()?;
    let d = it.next()?.parse::<u32>().ok()?;
    Some(Date::new(y, m, d))
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// 天气预报
// ---------------------------------------------------------------------------

pub fn parse_weather(raw: &[u8], city_name: &str) -> Result<WxData, String> {
    let root: Value = serde_json::from_slice(raw).map_err(|_| "数据解析失败".to_string())?;
    let cur = root.get("current").ok_or_else(|| "数据解析失败".to_string())?;
    let time = cur.get("time").and_then(|v| v.as_str()).unwrap_or("");
    let current = Current {
        temp: f32_of(cur, "temperature_2m").ok_or_else(|| "数据解析失败".to_string())?,
        apparent: f32_of(cur, "apparent_temperature").unwrap_or(0.0),
        humidity: f32_of(cur, "relative_humidity_2m").unwrap_or(0.0),
        code: i32_of(cur, "weather_code").unwrap_or(0),
        wind_speed: f32_of(cur, "wind_speed_10m").unwrap_or(0.0),
        wind_dir_deg: f32_of(cur, "wind_direction_10m").unwrap_or(0.0),
        is_day: i32_of(cur, "is_day").unwrap_or(1) != 0,
    };

    // 日预报（7 天）
    let d = root.get("daily").ok_or_else(|| "数据解析失败".to_string())?;
    let d_time = d.get("time").and_then(|v| v.as_array()).ok_or_else(|| "数据解析失败".to_string())?;
    let d_code = d.get("weather_code").unwrap_or(&Value::Null);
    let d_max = d.get("temperature_2m_max").unwrap_or(&Value::Null);
    let d_min = d.get("temperature_2m_min").unwrap_or(&Value::Null);
    let d_rise = d.get("sunrise").unwrap_or(&Value::Null);
    let d_set = d.get("sunset").unwrap_or(&Value::Null);
    let d_uv = d.get("uv_index_max").unwrap_or(&Value::Null);
    let d_pop = d.get("precipitation_probability_max").unwrap_or(&Value::Null);
    let mut daily = Vec::new();
    for i in 0..d_time.len() {
        let Some(ds) = str_at(d.get("time").unwrap(), i) else { continue };
        let Some(date) = parse_iso_date(ds) else { continue };
        let hm = |v: &Value| -> String {
            str_at(v, i).and_then(|s| s.get(11..16)).unwrap_or("—").to_string()
        };
        daily.push(Day {
            date,
            code: f32_at(d_code, i).unwrap_or(0.0) as i32,
            tmax: f32_at(d_max, i).unwrap_or(0.0),
            tmin: f32_at(d_min, i).unwrap_or(0.0),
            sunrise: hm(d_rise),
            sunset: hm(d_set),
            uv: f32_at(d_uv, i),
            pop: f32_at(d_pop, i),
        });
    }
    if daily.is_empty() {
        return Err("数据解析失败".into());
    }

    // 逐小时
    let mut hourly = Vec::new();
    let mut hourly_start = 0usize;
    if let Some(h) = root.get("hourly") {
        let h_time = h.get("time").and_then(|v| v.as_array());
        let h_temp = h.get("temperature_2m").unwrap_or(&Value::Null);
        let h_code = h.get("weather_code").unwrap_or(&Value::Null);
        let h_pop = h.get("precipitation_probability").unwrap_or(&Value::Null);
        if let Some(times) = h_time {
            let base = if time.len() >= 13 { &time[..13] } else { time };
            for i in 0..times.len() {
                let Some(ts) = times[i].as_str() else { continue };
                let hour = ts.get(11..13).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
                if hourly_start == 0 && !base.is_empty() && ts.len() >= 13 && &ts[..13] == base {
                    hourly_start = i;
                }
                hourly.push(Hour {
                    hour,
                    temp: f32_at(h_temp, i).unwrap_or(0.0),
                    code: f32_at(h_code, i).unwrap_or(0.0) as i32,
                    pop: f32_at(h_pop, i),
                });
            }
        }
    }

    Ok(WxData {
        city: city_name.to_string(),
        current,
        daily,
        hourly,
        hourly_start,
        updated: local_hm(),
        stale: false,
    })
}

pub fn fetch_weather(city: &City) -> Result<WxData, String> {
    let path = format!(
        "/v1/forecast?latitude={:.4}&longitude={:.4}\
&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,wind_direction_10m,is_day\
&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset,uv_index_max,precipitation_probability_max\
&hourly=temperature_2m,weather_code,precipitation_probability&timezone=auto&forecast_days=7",
        city.lat, city.lon
    );
    let raw = net::get_https("api.open-meteo.com", &path, 8000)?;
    parse_weather(&raw, &city.name)
}

// ---------------------------------------------------------------------------
// 城市搜索（Open-Meteo Geocoding）
// ---------------------------------------------------------------------------

pub fn search_cities(q: &str) -> Result<Vec<SgItem>, String> {
    let path = format!("/v1/search?name={}&count=6&language=zh&format=json", url_encode(q));
    let raw = net::get_https("geocoding-api.open-meteo.com", &path, 8000).map_err(|_| "搜索失败，请检查网络".to_string())?;
    let root: Value = serde_json::from_slice(&raw).map_err(|_| "搜索失败，请检查网络".to_string())?;
    let mut list: Vec<(bool, SgItem)> = Vec::new();
    if let Some(arr) = root.get("results").and_then(|v| v.as_array()) {
        for r in arr {
            let Some(name) = r.get("name").and_then(|v| v.as_str()) else { continue };
            let (Some(lat), Some(lon)) = (
                r.get("latitude").and_then(|v| v.as_f64()),
                r.get("longitude").and_then(|v| v.as_f64()),
            ) else {
                continue;
            };
            let cn = r.get("country_code").and_then(|v| v.as_str()) == Some("CN");
            let mut parts: Vec<&str> = Vec::new();
            for key in ["admin1", "admin2"] {
                if let Some(v) = r.get(key).and_then(|v| v.as_str()) {
                    if !v.is_empty() && v != name && !parts.contains(&v) {
                        parts.push(v);
                    }
                }
            }
            let sub = if parts.is_empty() {
                r.get("country").and_then(|v| v.as_str()).unwrap_or("").to_string()
            } else {
                parts.join(" · ")
            };
            list.push((
                cn,
                SgItem {
                    name: name.to_string(),
                    sub,
                    lat,
                    lon,
                },
            ));
        }
    }
    list.sort_by_key(|(cn, _)| if *cn { 0 } else { 1 });
    Ok(list.into_iter().take(6).map(|(_, it)| it).collect())
}

// ---------------------------------------------------------------------------
// IP 定位（ipwho.is，失败再用 ipip.net 文本 + 地名编码）
// ---------------------------------------------------------------------------

fn clean_city(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_suffix('市').unwrap_or(s);
    s.to_string()
}

pub fn geolocate() -> Result<City, String> {
    if let Ok(raw) = net::get_https("ipwho.is", "/?lang=zh-CN", 5000) {
        if let Ok(v) = serde_json::from_slice::<Value>(&raw) {
            if v.get("success").and_then(|x| x.as_bool()) == Some(true) {
                let lat = v.get("latitude").and_then(|x| x.as_f64());
                let lon = v.get("longitude").and_then(|x| x.as_f64());
                let city = v.get("city").and_then(|x| x.as_str()).unwrap_or("");
                let region = v.get("region").and_then(|x| x.as_str()).unwrap_or("");
                let name = if !city.is_empty() {
                    clean_city(city)
                } else if !region.is_empty() {
                    clean_city(region)
                } else {
                    String::new()
                };
                if let (Some(lat), Some(lon)) = (lat, lon) {
                    if !name.is_empty() {
                        return Ok(City { name, lat, lon, geo: true });
                    }
                }
            }
        }
    }
    // 备用：ipip.net 文本 → 城市名 → geocoding
    let raw = net::get_https("myip.ipip.net", "/", 5000).map_err(|_| "定位失败".to_string())?;
    let s = String::from_utf8_lossy(&raw);
    let loc = s.split("来自于：").nth(1).unwrap_or("").trim();
    let parts: Vec<&str> = loc.split_whitespace().collect();
    if parts.len() >= 3 {
        let name = clean_city(parts[2]);
        if let Ok(list) = search_cities(&name) {
            if let Some(it) = list.first() {
                let n = if it.name.is_empty() { name.clone() } else { it.name.clone() };
                return Ok(City { name: n, lat: it.lat, lon: it.lon, geo: true });
            }
        }
    }
    Err("定位失败".into())
}
