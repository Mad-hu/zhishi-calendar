//! 配置持久化：%APPDATA%\ZhishiCalendar\config.json（天气模式 + 指定城市 + 开机启动偏好），
//! 以及 HKCU\...\Run 开机启动项读写。

use std::ffi::c_void;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::api::City;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedConfig {
    /// "auto" | "city"
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub city: Option<City>,
    /// 开机自动启动偏好；None = 尚未设置（按默认开启处理）
    #[serde(default)]
    pub auto_start: Option<bool>,
}

fn default_mode() -> String {
    "auto".into()
}

impl Default for SavedConfig {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            city: None,
            auto_start: None,
        }
    }
}

impl SavedConfig {
    pub fn is_city(&self) -> bool {
        self.mode == "city"
    }
}

fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("ZhishiCalendar")
}

fn file() -> PathBuf {
    dir().join("config.json")
}

pub fn load() -> SavedConfig {
    std::fs::read(file())
        .ok()
        .and_then(|b| serde_json::from_slice::<SavedConfig>(&b).ok())
        .unwrap_or_default()
}

pub fn save(cfg: &SavedConfig) {
    let d = dir();
    if std::fs::create_dir_all(&d).is_err() {
        return;
    }
    if let Ok(b) = serde_json::to_vec_pretty(cfg) {
        let _ = std::fs::write(file(), b);
    }
}

// ---------------------------------------------------------------------------
// 开机启动：HKCU\Software\Microsoft\Windows\CurrentVersion\Run
// ---------------------------------------------------------------------------

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(hkey: *mut c_void, sub: *const u16, options: u32, sam: u32, result: *mut *mut c_void) -> i32;
    fn RegSetValueExW(hkey: *mut c_void, name: *const u16, reserved: u32, ty: u32, data: *const u8, cb: u32) -> i32;
    fn RegDeleteValueW(hkey: *mut c_void, name: *const u16) -> i32;
    fn RegCloseKey(hkey: *mut c_void) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

const HKEY_CURRENT_USER: usize = 0x8000_0001;
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_NAME: &str = "ZhishiCalendar";

fn open_run(sam: u32) -> *mut c_void {
    let sub = wide(RUN_KEY);
    let mut h: *mut c_void = std::ptr::null_mut();
    let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER as *mut c_void, sub.as_ptr(), 0, sam, &mut h) };
    if rc == 0 { h } else { std::ptr::null_mut() }
}

/// 写入或移除开机启动项；返回是否成功（移除时本就不存在也算成功）。
pub fn set_auto_start(enabled: bool) -> bool {
    let h = open_run(if enabled { 0x0002 /*KEY_SET_VALUE*/ } else { 0x0002 });
    if h.is_null() {
        return false;
    }
    let name = wide(RUN_NAME);
    let ok = if enabled {
        match std::env::current_exe() {
            Ok(p) => {
                let cmd = format!("\"{}\"", p.display());
                let w: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                unsafe {
                    RegSetValueExW(
                        h,
                        name.as_ptr(),
                        0,
                        1, /*REG_SZ*/
                        w.as_ptr() as *const u8,
                        (w.len() * 2) as u32,
                    ) == 0
                }
            }
            Err(_) => false,
        }
    } else {
        let rc = unsafe { RegDeleteValueW(h, name.as_ptr()) };
        rc == 0 || rc == 2 /*ERROR_FILE_NOT_FOUND*/
    };
    unsafe { RegCloseKey(h) };
    ok
}
