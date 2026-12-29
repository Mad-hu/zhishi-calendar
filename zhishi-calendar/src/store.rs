//! 配置持久化：`config.json`（天气模式 + 指定城市 + 外观/布局 + 报时与提醒 + 插件开关），
//! 以及 HKCU\...\Run 开机启动项读写。
//!
//! 配置与记事数据放在「数据目录」（见 [`dir`]）：默认是程序目录下的 `data\`
//! （`config.json` / `notes.json` 直接可见、可手动改，也方便配合 skills 让 AI 工具读写）；
//! 程序目录不可写时回退 `%APPDATA%\ZhishiCalendar`。设置 `ZHISHI_DATA` 时用它（测试/隔离实例）。
//!
//! 配置文件使用普通 JSON：程序保存设置时会整体重写，注释无法保留，因此不引入 JSON5。

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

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
    /// 外观："system"（默认，跟随系统）| "light" | "dark"
    #[serde(default = "default_theme")]
    pub theme: String,
    /// 布局："auto"（默认，可用高度不足时切左右）| "portrait" | "landscape"
    #[serde(default = "default_layout")]
    pub layout: String,
    /// 「记事」插件是否启用（默认关闭；关闭时不加载插件 DLL、不占内存）
    #[serde(default)]
    pub events_enabled: bool,
    /// 整点报时配置（宿主独立维护，记事插件关闭时也可用）
    #[serde(default)]
    pub chime: crate::evui::ChimeCfg,
    /// 全天事项默认提醒时刻（未设置时沿用旧值/09:00）
    #[serde(default)]
    pub default_time: Option<String>,
    /// 系统托盘图标是否显示（默认 true；隐藏后仍可左键点任务栏时钟弹日历、右键时钟打开设置/退出）
    #[serde(default)]
    pub tray_icon: Option<bool>,
    /// 皮肤："default"（经典，默认）| "vermilion" | "celadon" | "ink" | "lavender" | "custom"（自定义图片）
    #[serde(default = "default_skin")]
    pub skin: String,
    /// 自定义皮肤图片路径（皮肤为 custom 时生效；上传时复制到数据目录 skins/ 下）
    #[serde(default)]
    pub skin_file: Option<String>,
    /// 自定义图片浓度档位（0..4：淡雅/偏淡/适中/清晰/原图感，默认 2）
    #[serde(default)]
    pub skin_level: Option<u8>,
}

fn default_skin() -> String {
    "default".into()
}

fn default_mode() -> String {
    "auto".into()
}

fn default_theme() -> String {
    "system".into()
}

fn default_layout() -> String {
    "auto".into()
}

/// 布局偏好（0=自动，1=竖版，2=左右）→ 配置字符串。
pub fn layout_pref(i: u8) -> &'static str {
    match i {
        1 => "portrait",
        2 => "landscape",
        _ => "auto",
    }
}

/// 配置字符串 → 布局偏好索引。
pub fn layout_index(pref: &str) -> u8 {
    match pref {
        "portrait" => 1,
        "landscape" => 2,
        _ => 0,
    }
}

impl Default for SavedConfig {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            city: None,
            auto_start: None,
            theme: default_theme(),
            layout: default_layout(),
            events_enabled: false,
            chime: crate::evui::ChimeCfg::default(),
            default_time: None,
            tray_icon: None,
            skin: default_skin(),
            skin_file: None,
            skin_level: None,
        }
    }
}

impl SavedConfig {
    pub fn is_city(&self) -> bool {
        self.mode == "city"
    }
}

/// 旧版配置目录：%APPDATA%\ZhishiCalendar（数据目录不可写时的回退位置，也作为迁移来源）。
fn legacy_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("ZhishiCalendar")
}

/// 数据目录（配置、记事数据、技能文档的载体）：
/// 1. 环境变量 `ZHISHI_DATA`；
/// 2. 程序目录下的 `data\`（可创建并写入时；首次使用会把旧版 %APPDATA% 里的配置与记事复制过来）；
/// 3. 回退 `%APPDATA%\ZhishiCalendar`（程序装在只读目录、无法在程序目录旁写数据时）。
pub fn dir() -> PathBuf {
    static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
    DATA_DIR.get_or_init(resolve_dir).clone()
}

fn resolve_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("ZHISHI_DATA") {
        return PathBuf::from(d);
    }
    let legacy = legacy_dir();
    if let Some(portable) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("data")))
    {
        if ensure_writable(&portable) {
            if let Some(exe_dir) = portable.parent() {
                if should_migrate_legacy(exe_dir) {
                    migrate_legacy(&legacy, &portable, exe_dir);
                }
            }
            return portable;
        }
    }
    legacy
}

/// 确认目录可创建并实际可写（Program Files 等只读位置会失败，用于回退到 AppData）。
fn ensure_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".write-probe");
    match std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 判断是否需要从旧版位置迁移数据到程序目录 `data\`：
/// - 全新解压的便携包（目录旁没有旧插件数据、也不是覆盖安装的安装版）保持独立干净，**不拉取**系统里其它旧版 %APPDATA% 数据；
/// - 老便携版升级（`plugins/zhishi-events/data.json` 就在程序目录旁）与 Inno Setup 安装版覆盖升级（同级有 `unins*.exe`）执行迁移；
/// - 显式设置 `ZHISHI_MIGRATE_LEGACY=1` 可强制迁移。
fn should_migrate_legacy(exe_dir: &Path) -> bool {
    if std::env::var_os("ZHISHI_MIGRATE_LEGACY").is_some() {
        return true;
    }
    if exe_dir.join("plugins").join("zhishi-events").join("data.json").is_file() {
        return true;
    }
    if let Ok(entries) = std::fs::read_dir(exe_dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with("unins") && name.ends_with(".exe") {
                return true;
            }
        }
    }
    false
}

/// 首次切到程序目录 `data\` 时，把属于当前程序的旧数据复制到 `data\`（旧文件保留作备份，不删除，已有新文件不覆盖）。
/// `notes.json` 来源优先级：本程序目录旁老便携版 `plugins/zhishi-events/data.json` → 旧 `notes.json` → 旧 `%APPDATA%` 插件 `data.json`。
fn migrate_legacy(legacy: &Path, data: &Path, exe_dir: &Path) {
    let _ = std::fs::create_dir_all(data);
    let new_cfg = data.join("config.json");
    let old_cfg = legacy.join("config.json");
    if !new_cfg.exists() && old_cfg.is_file() {
        let _ = std::fs::copy(&old_cfg, &new_cfg);
    }
    let new_notes = data.join("notes.json");
    if !new_notes.exists() {
        let local_plugin_notes = exe_dir.join("plugins").join("zhishi-events").join("data.json");
        let old_root_notes = legacy.join("notes.json");
        let old_plugin_notes = legacy.join("plugins").join("zhishi-events").join("data.json");
        if local_plugin_notes.is_file() {
            let _ = std::fs::copy(&local_plugin_notes, &new_notes);
        } else if old_root_notes.is_file() {
            let _ = std::fs::copy(&old_root_notes, &new_notes);
        } else if old_plugin_notes.is_file() {
            let _ = std::fs::copy(&old_plugin_notes, &new_notes);
        }
    }
}

/// 配置文件路径（`<数据目录>\config.json`）。
pub fn config_path() -> PathBuf {
    dir().join("config.json")
}

/// 记事数据文件路径（`<数据目录>\notes.json`，供记事插件与外部工具共同读写）。
pub fn notes_path() -> PathBuf {
    dir().join("notes.json")
}

/// 文件指纹（修改时间纳秒 + 长度），用于发现手动 / 外部工具对配置或记事的修改。
pub fn file_sig(path: &Path) -> Option<(u128, u64)> {
    let md = std::fs::metadata(path).ok()?;
    let mtime = md.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some((mtime, md.len()))
}

/// 缓存目录：%LOCALAPPDATA%\ZhishiCalendar（更新包、天气/节假日缓存）；设置 ZHISHI_DATA 时共用该目录。
pub fn cache_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("ZHISHI_DATA") {
        return PathBuf::from(d);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("ZhishiCalendar")
}

/// 严格读取并解析配置（容忍 UTF-8 BOM）；文件缺失或 JSON 不合法时返回错误。
pub fn load_strict() -> Result<SavedConfig, String> {
    let raw = std::fs::read(config_path()).map_err(|e| e.to_string())?;
    let raw = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw);
    let mut cfg = serde_json::from_slice::<SavedConfig>(raw).map_err(|e| e.to_string())?;
    // 兼容旧配置（仅有 chime.file 时迁移进 chime.files）并校正取值范围
    cfg.chime.normalize();
    Ok(cfg)
}

/// 读取配置；文件损坏时先备份为 `config.json.invalid.bak` 再回退默认值，避免被下一次保存静默覆盖。
pub fn load() -> SavedConfig {
    match load_strict() {
        Ok(cfg) => cfg,
        Err(_) => {
            let path = config_path();
            if path.is_file() {
                let _ = std::fs::copy(&path, dir().join("config.json.invalid.bak"));
            }
            SavedConfig::default()
        }
    }
}

/// 深合并：对象逐键合并（外部工具只写了部分字段时，未写的字段沿用现有值），其它类型直接覆盖。
fn merge_value(base: &mut serde_json::Value, over: serde_json::Value) {
    match (base, over) {
        (serde_json::Value::Object(b), serde_json::Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(slot) => merge_value(slot, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (slot, v) => *slot = v,
    }
}

/// 读取指定配置文件并与 `base` 逐字段合并（容忍 UTF-8 BOM）。
pub fn load_merge_from(path: &Path, base: &SavedConfig) -> Result<SavedConfig, String> {
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    let raw = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw);
    let v: serde_json::Value = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
    if !v.is_object() {
        return Err("config.json 根节点必须是 JSON 对象".into());
    }
    let mut merged = serde_json::to_value(base).map_err(|e| e.to_string())?;
    merge_value(&mut merged, v);
    let mut cfg: SavedConfig = serde_json::from_value(merged).map_err(|e| e.to_string())?;
    cfg.chime.normalize();
    Ok(cfg)
}

/// 读取配置并与 `base` 逐字段合并（容忍 UTF-8 BOM）。
/// 用于热加载外部修改：只写了部分字段的 `config.json` 也可以安全生效，未写的字段保持现有值。
pub fn load_merge(base: &SavedConfig) -> Result<SavedConfig, String> {
    load_merge_from(&config_path(), base)
}

/// 原子写出配置（先写临时文件再替换），避免外部工具/热加载读到半截文件。
/// 若磁盘上的配置文件已被外部改坏（无法解析），先备份为 `config.json.external.bak` 再覆盖。
pub fn save(cfg: &SavedConfig) {
    let d = dir();
    if std::fs::create_dir_all(&d).is_err() {
        return;
    }
    let Ok(b) = serde_json::to_vec_pretty(cfg) else { return };
    let path = config_path();
    if path.is_file() && load_strict().is_err() {
        let _ = std::fs::copy(&path, d.join("config.json.external.bak"));
    }
    let tmp = d.join(format!("config.json.{}.tmp", std::process::id()));
    if std::fs::write(&tmp, &b).is_ok() {
        let _ = std::fs::rename(&tmp, path);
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

// ---------------------------------------------------------------------------
// 系统深浅色：HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme
// ---------------------------------------------------------------------------

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegQueryValueExW(
        hkey: *mut c_void,
        name: *const u16,
        reserved: *mut u32,
        ty: *mut u32,
        data: *mut u8,
        cb: *mut u32,
    ) -> i32;
}

/// 系统（应用）是否处于深色模式；读不到时按浅色处理。
pub fn system_dark_theme() -> bool {
    let sub = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let mut h: *mut c_void = std::ptr::null_mut();
    let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER as *mut c_void, sub.as_ptr(), 0, 0x0001 /*KEY_QUERY_VALUE*/, &mut h) };
    if rc != 0 || h.is_null() {
        return false;
    }
    let name = wide("AppsUseLightTheme");
    let mut ty: u32 = 0;
    let mut val: u32 = 1;
    let mut cb: u32 = 4;
    let rc = unsafe { RegQueryValueExW(h, name.as_ptr(), std::ptr::null_mut(), &mut ty, &mut val as *mut u32 as *mut u8, &mut cb) };
    unsafe { RegCloseKey(h) };
    rc == 0 && ty == 4 /*REG_DWORD*/ && val == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zhishi-store-{}", name));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn tray_icon_defaults_and_merge() {
        let root = tmp("tray_icon_merge");
        let p = root.join("config.json");
        // 默认：托盘图标 None（视为显示）
        let def = SavedConfig::default();
        assert_eq!(def.tray_icon, None);

        // 部分字段写入不应丢失其它键，tray_icon 可正常合并
        std::fs::write(&p, r#"{"tray_icon":false}"#).unwrap();
        let merged = load_merge_from(&p, &def).unwrap();
        assert_eq!(merged.tray_icon, Some(false));
        assert_eq!(merged.theme, "system");

        // 再次部分写入别的字段，tray_icon 保持 Some(false)
        let p2 = root.join("config.json");
        std::fs::write(&p2, r#"{"theme":"dark"}"#).unwrap();
        let merged2 = load_merge_from(&p2, &merged).unwrap();
        assert_eq!(merged2.tray_icon, Some(false));
        assert_eq!(merged2.theme, "dark");
    }

    #[test]
    fn fresh_portable_skips_appdata_migration() {
        let root = tmp("fresh_portable_gate");
        let legacy = root.join("appdata");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("config.json"), r#"{\"theme\":\"dark\"}"#).unwrap();
        std::fs::write(legacy.join("notes.json"), r#"{\"v\":1,\"events\":[1]}"#).unwrap();
        let exe_dir = root.join("portable_clean");
        std::fs::create_dir_all(&exe_dir).unwrap();
        assert!(!should_migrate_legacy(&exe_dir), "全新便携目录不应触发 APPDATA 迁移");

        // 出现安装版卸载器 unins000.exe -> 视为老安装版覆盖升级，允许迁移
        std::fs::write(exe_dir.join("unins000.exe"), b"").unwrap();
        assert!(should_migrate_legacy(&exe_dir));

        // 或者程序目录旁存在老便携插件 data.json -> 允许迁移
        std::fs::remove_file(exe_dir.join("unins000.exe")).unwrap();
        let local_old = exe_dir.join("plugins").join("zhishi-events");
        std::fs::create_dir_all(&local_old).unwrap();
        std::fs::write(local_old.join("data.json"), r#"{\"v\":1,\"events\":[{\"title\":\"local\"}]}"#).unwrap();
        assert!(should_migrate_legacy(&exe_dir));

        // 执行迁移时优先取本程序目录旁的老便携插件数据，而非 APPDATA 的旧数据
        let data = exe_dir.join("data");
        migrate_legacy(&legacy, &data, &exe_dir);
        let notes = std::fs::read_to_string(data.join("notes.json")).unwrap();
        assert!(notes.contains("local"), "应优先迁移本程序目录旁的旧插件数据: {notes}");
    }

    #[test]
    fn legacy_root_notes_preferred_over_old_plugin() {
        let root = tmp("mig_priority");
        let legacy = root.join("appdata");
        let exe_dir = root.join("app");
        std::fs::create_dir_all(legacy.join("plugins").join("zhishi-events")).unwrap();
        std::fs::create_dir_all(&exe_dir).unwrap();
        std::fs::write(exe_dir.join("unins000.exe"), b"").unwrap();
        std::fs::write(legacy.join("notes.json"), r#"{\"v\":1,\"events\":[{\"title\":\"root\"}]}"#).unwrap();
        std::fs::write(legacy.join("plugins").join("zhishi-events").join("data.json"), r#"{\"v\":1,\"events\":[{\"title\":\"old_plugin\"}]}"#).unwrap();
        assert!(should_migrate_legacy(&exe_dir));
        let data = exe_dir.join("data");
        migrate_legacy(&legacy, &data, &exe_dir);
        let notes = std::fs::read_to_string(data.join("notes.json")).unwrap();
        assert!(notes.contains("root"), "应优先取较新的 legacy/notes.json: {notes}");
    }

    #[test]
    fn migrate_legacy_copies_once() {
        let root = tmp("migrate");
        let legacy = root.join("appdata");
        let data = root.join("data");
        std::fs::create_dir_all(legacy.join("plugins").join("zhishi-events")).unwrap();
        std::fs::write(legacy.join("config.json"), r#"{"theme":"dark"}"#).unwrap();
        std::fs::write(
            legacy.join("plugins").join("zhishi-events").join("data.json"),
            r#"{"v":1,"events":[]}"#,
        )
        .unwrap();
        migrate_legacy(&legacy, &data, &root);
        assert_eq!(
            std::fs::read_to_string(data.join("config.json")).unwrap(),
            r#"{"theme":"dark"}"#
        );
        assert_eq!(
            std::fs::read_to_string(data.join("notes.json")).unwrap(),
            r#"{"v":1,"events":[]}"#
        );
        // 新位置已有文件时不覆盖
        std::fs::write(data.join("config.json"), r#"{"theme":"light"}"#).unwrap();
        std::fs::write(data.join("notes.json"), r#"{"v":1,"events":[1]}"#).unwrap();
        migrate_legacy(&legacy, &data, &root);
        assert_eq!(
            std::fs::read_to_string(data.join("config.json")).unwrap(),
            r#"{"theme":"light"}"#
        );
        assert_eq!(
            std::fs::read_to_string(data.join("notes.json")).unwrap(),
            r#"{"v":1,"events":[1]}"#
        );
        // 旧位置文件保留作备份
        assert!(legacy.join("config.json").is_file());
        assert!(legacy.join("plugins").join("zhishi-events").join("data.json").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn load_merge_partial_and_bom() {
        let root = tmp("merge");
        let path = root.join("config.json");
        let base = SavedConfig {
            theme: "dark".into(),
            events_enabled: true,
            chime: crate::evui::ChimeCfg {
                on: true,
                sound: "bell".into(),
                from: 8,
                ..Default::default()
            },
            ..Default::default()
        };
        // 只写部分字段 + BOM：未写的字段沿用 base，嵌套对象也逐键合并
        let mut raw = vec![0xEF, 0xBB, 0xBF];
        raw.extend_from_slice(br#"{"layout":"landscape","chime":{"sound":"wood"}}"#);
        std::fs::write(&path, raw).unwrap();
        let cfg = load_merge_from(&path, &base).unwrap();
        assert_eq!(cfg.layout, "landscape");
        assert_eq!(cfg.theme, "dark");
        assert!(cfg.events_enabled);
        assert_eq!(cfg.chime.sound, "wood");
        assert!(cfg.chime.on);
        assert_eq!(cfg.chime.from, 8);
        // 类型错误 / 非对象 / 语法错误 → Err（调用方保留内存配置）
        std::fs::write(&path, br#"{"theme":123}"#).unwrap();
        assert!(load_merge_from(&path, &base).is_err());
        std::fs::write(&path, b"[]").unwrap();
        assert!(load_merge_from(&path, &base).is_err());
        std::fs::write(&path, b"{oops").unwrap();
        assert!(load_merge_from(&path, &base).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
