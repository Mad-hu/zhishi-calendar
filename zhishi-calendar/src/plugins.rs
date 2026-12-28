//! 插件宿主：按需 `LoadLibraryW` 加载 `plugins\zhishi-events.dll`，关闭时 `FreeLibrary` 卸载。
//! 插件只通过 C ABI（JSON in/out）与宿主通信，不引用宿主内部类型；未启用时宿主不加载 DLL，不占内存。

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::store;

/// 与 `zhishi-events` 约定的 ABI 版本。
pub const ABI_VERSION: u32 = 1;

type FnAbi = unsafe extern "C" fn() -> u32;
type FnCreate = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type FnDestroy = unsafe extern "C" fn(*mut c_void);
type FnCall = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> *mut c_char;
type FnFree = unsafe extern "C" fn(*mut c_char);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(file_name: *const u16) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
    fn GetProcAddress(module: *mut c_void, proc_name: *const c_char) -> *mut c_void;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 插件 DLL 路径：默认 `<exe 目录>\plugins\zhishi-events.dll`，可用 `ZHISHI_EVENTS_DLL` 覆盖（开发 / 测试）。
pub fn dll_path() -> PathBuf {
    if let Some(p) = std::env::var_os("ZHISHI_EVENTS_DLL") {
        return PathBuf::from(p);
    }
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    dir.join("plugins").join("zhishi-events.dll")
}

/// 插件数据目录：数据目录根（记事落盘为 `<数据目录>\notes.json`，可直接查看/手动编辑）。
pub fn data_dir() -> PathBuf {
    store::dir()
}

/// 已加载的记事插件实例（Drop 时销毁实例并卸载 DLL）。
pub struct Events {
    lib: *mut c_void,
    handle: *mut c_void,
    f_call: FnCall,
    f_free: FnFree,
    f_destroy: FnDestroy,
    /// DLL 文件大小（字节），用于设置页展示占用
    pub dll_bytes: usize,
}

impl Events {
    /// 尝试加载插件；DLL 缺失、ABI 不匹配或初始化失败时返回 None（不 panic）。
    pub fn load() -> Option<Self> {
        let path = dll_path();
        let dll_bytes = std::fs::metadata(&path).map(|m| m.len() as usize).unwrap_or(0);
        let wpath = wide(&path.to_string_lossy());
        let lib = unsafe { LoadLibraryW(wpath.as_ptr()) };
        if lib.is_null() {
            return None;
        }
        unsafe fn sym<T: Copy>(lib: *mut c_void, name: &[u8]) -> Option<T> {
            let p = unsafe { GetProcAddress(lib, name.as_ptr() as *const c_char) };
            if p.is_null() {
                None
            } else {
                // 函数指针与数据指针同宽（Windows x64）
                Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&p) })
            }
        }
        let f_abi: Option<FnAbi> = unsafe { sym(lib, b"ze_abi_version\0") };
        let f_create: Option<FnCreate> = unsafe { sym(lib, b"ze_create\0") };
        let f_destroy: Option<FnDestroy> = unsafe { sym(lib, b"ze_destroy\0") };
        let f_call: Option<FnCall> = unsafe { sym(lib, b"ze_call\0") };
        let f_free: Option<FnFree> = unsafe { sym(lib, b"ze_free\0") };
        let (Some(f_abi), Some(f_create), Some(f_destroy), Some(f_call), Some(f_free)) =
            (f_abi, f_create, f_destroy, f_call, f_free)
        else {
            unsafe { FreeLibrary(lib) };
            return None;
        };
        if unsafe { f_abi() } != ABI_VERSION {
            unsafe { FreeLibrary(lib) };
            return None;
        }
        let dir = data_dir();
        let Ok(dir_s) = CString::new(dir.to_string_lossy().to_string()) else {
            unsafe { FreeLibrary(lib) };
            return None;
        };
        let handle = unsafe { f_create(dir_s.as_ptr()) };
        if handle.is_null() {
            unsafe { FreeLibrary(lib) };
            return None;
        }
        Some(Self {
            lib,
            handle,
            f_call,
            f_free,
            f_destroy,
            dll_bytes,
        })
    }

    /// 调用插件操作；返回 JSON（异常时返回 `{"ok": false, "error": ...}`）。
    pub fn call(&self, op: &str, arg: &Value) -> Value {
        let Ok(cop) = CString::new(op) else {
            return json!({"ok": false, "error": "bad op"});
        };
        let Ok(carg) = CString::new(arg.to_string()) else {
            return json!({"ok": false, "error": "bad arg"});
        };
        unsafe {
            let raw = (self.f_call)(self.handle, cop.as_ptr(), carg.as_ptr());
            if raw.is_null() {
                return json!({"ok": false, "error": "null result"});
            }
            let text = CStr::from_ptr(raw).to_string_lossy().to_string();
            (self.f_free)(raw);
            serde_json::from_str::<Value>(&text).unwrap_or_else(|_| json!({"ok": false, "error": "bad json"}))
        }
    }

    pub fn ok(&self, op: &str, arg: &Value) -> bool {
        self.call(op, arg).get("ok").and_then(|v| v.as_bool()).unwrap_or(false)
    }
}

impl Drop for Events {
    fn drop(&mut self) {
        unsafe {
            if !self.handle.is_null() {
                (self.f_destroy)(self.handle);
            }
            if !self.lib.is_null() {
                FreeLibrary(self.lib);
            }
        }
    }
}

/// 设置页展示用：已加载时的内存说明文案。
pub fn mem_label(bytes: usize) -> String {
    if bytes >= 1024 * 1024 {
        format!("已加载 · 约 {:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("已加载 · 约 {} KB", (bytes / 1024).max(1))
    }
}
