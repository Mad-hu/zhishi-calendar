#![windows_subsystem = "windows"]
#![recursion_limit = "512"]

use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;

use windows_canvas::{GpuDevice, Matrix3x2};
use windows_window::{Window, run_with};

use zhishi_calendar::api;
use zhishi_calendar::calendar::Date;
use zhishi_calendar::evui::{self, EvUi};
use zhishi_calendar::gfx::Painter;
use zhishi_calendar::holiday::{self, HolidayData};
use zhishi_calendar::interact::{Act, Hot};
use zhishi_calendar::plugins;
use zhishi_calendar::store;
use zhishi_calendar::theme;
use zhishi_calendar::ui::{EvTip, Ui, WxView};
use zhishi_calendar::ui_settings::{SgItem, StTab, WxMode};
use zhishi_calendar::ui_wx::WxTab;
use zhishi_calendar::update::{self, UpdateEvent, UpdateUi};
use zhishi_calendar::wx::WxData;

const W: i32 = 372;
const H: i32 = 668;
const WM_APP_TICK: u32 = 0x8001;
const WM_APP_NET: u32 = 0x8002;

/// 后台网络任务完成后唤醒界面线程。
static APP_HWND: AtomicIsize = AtomicIsize::new(0);
/// 单实例唤醒消息（避免在消息回调里借用 App 状态）。
static SHOW_MSG: AtomicU32 = AtomicU32::new(0);
/// 资源管理器（Explorer）重启后广播的 `TaskbarCreated` 消息：收到后重新注册托盘图标。
static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);
/// 任务栏时钟点击后通知主窗口切换面板显隐（由时钟 DLL 发送）。
const TOGGLE_MSG: u32 = 0x8006;
/// 任务栏时钟右键后通知主窗口弹出菜单（由时钟 DLL 发送）。
const CLOCK_MENU_MSG: u32 = 0x8008;
/// 外部请求正常退出（安装包 / 更新助手通过 `zhishi-calendar.exe --exit` 触发）。
const WM_APP_EXIT: u32 = 0x8009;
/// 外部触发重载用的注册窗口消息名（与 ZhishiCalendarShow 同为广播机制：多实例同时运行也不会漏通知）。
const RELOAD_MSG_NAME: &str = "ZhishiCalendarReload";
static RELOAD_MSG: AtomicU32 = AtomicU32::new(0);

/// 任务栏时钟屏幕热区 (left, top, right, bottom)，每 3 秒刷新；用于低级鼠标钩子拦截时钟点击。
static CLOCK_RECT: [AtomicI32; 4] = [
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
];
/// 当前任务栏时钟窗口句柄（仅记录，热区已经缓存到 CLOCK_RECT）。
static CLOCK_HWND: AtomicIsize = AtomicIsize::new(0);
/// 低级鼠标钩子：记录左/右键按下是否发生在时钟热区内。
static LL_LEFT: AtomicU32 = AtomicU32::new(0);
static LL_RIGHT: AtomicU32 = AtomicU32::new(0);
static MOUSE_HOOK: AtomicIsize = AtomicIsize::new(0);
/// 右键菜单正打开（TrackPopupMenu 嵌套消息循环期间）：低级鼠标钩子一律放行，避免吞掉菜单内点击
static MENU_OPEN: AtomicU32 = AtomicU32::new(0);
/// 系统模态文件对话框打开中计数：>0 时主面板不因失焦/外部鼠标点击而自动收起
static FILE_DIALOG_OPEN: AtomicU32 = AtomicU32::new(0);

struct FileDialogScope;
impl FileDialogScope {
    fn enter() -> Self {
        FILE_DIALOG_OPEN.fetch_add(1, Ordering::SeqCst);
        Self
    }
}
impl Drop for FileDialogScope {
    fn drop(&mut self) {
        FILE_DIALOG_OPEN.fetch_sub(1, Ordering::SeqCst);
    }
}

/// 主面板自动收起判定（模态文件对话框打开期间一律不收起，避免把对话框属主隐藏导致对话框被吞）。
fn can_auto_hide_panel(visible: bool, was_active: bool, dragging: bool, menu_open: bool, ctx_open: bool, file_dialog_open: bool) -> bool {
    visible && was_active && !dragging && !menu_open && !ctx_open && !file_dialog_open
}
/// 日历右键快捷菜单正打开（同上，菜单期间不放行面板失活自动收起）
static CTX_MENU_OPEN: AtomicU32 = AtomicU32::new(0);
/// 本帧是否需要重绘。只有会改变自绘内容的窗口消息才置 true；
/// 输入法组字/TSF 通知等无关消息与线程消息不重绘，避免 Present 等垂直同步把消息循环拖到 60fps。
static NEED_PAINT: AtomicBool = AtomicBool::new(true);

#[repr(C)]
struct MsllHookStruct {
    pt: Point,
    mouse_data: u32,
    flags: u32,
    time: u32,
    extra_info: usize,
}

type ClockInstallFn = unsafe extern "system" fn() -> isize;
type ClockUninstallFn = unsafe extern "system" fn(isize);
type ClockDetachFn = unsafe extern "system" fn();

fn wake_ui() {
    NEED_PAINT.store(true, Ordering::Relaxed);
    let h = APP_HWND.load(Ordering::Relaxed);
    if h != 0 {
        unsafe { PostMessageW(h as *mut c_void, WM_APP_NET, 0, 0) };
    }
}

enum NetMsg {
    Wx {
        seq: u64,
        city: api::City,
        res: Result<WxData, String>,
    },
    Search {
        seq: u64,
        q: String,
        res: Result<Vec<SgItem>, String>,
    },
    Located {
        seq: u64,
        res: Result<api::City, String>,
    },
    Update(UpdateEvent),
    /// 在线节假日拉取结果（成功时写缓存并刷新界面）
    Holiday(Result<HolidayData, String>),
}
const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

const WM_NCHITTEST: u32 = 0x0084;
const WM_SETCURSOR: u32 = 0x0020;
const WM_TIMER: u32 = 0x0113;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_KEYUP: u32 = 0x0101;
const WM_SYSKEYUP: u32 = 0x0105;
const WM_IME_STARTCOMPOSITION: u32 = 0x010D;
const WM_IME_ENDCOMPOSITION: u32 = 0x010E;
const WM_IME_COMPOSITION: u32 = 0x010F;
const WM_IME_SETCONTEXT: u32 = 0x0281;
const WM_IME_NOTIFY: u32 = 0x0282;
const WM_IME_CONTROL: u32 = 0x0283;
const WM_IME_COMPOSITIONFULL: u32 = 0x0284;
const WM_IME_SELECT: u32 = 0x0285;
const WM_IME_CHAR: u32 = 0x0286;
const WM_IME_REQUEST: u32 = 0x0288;
const GCS_COMPSTR: u32 = 0x0008;
const GCS_RESULTSTR: u32 = 0x0800;

const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_SHOWWINDOW: u32 = 0x0040;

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

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct OpenFileNameW {
    l_struct_size: u32,
    hwnd_owner: *mut c_void,
    h_instance: *mut c_void,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: usize,
    lpfn_hook: usize,
    lp_template_name: *const u16,
    pv_reserved: *mut c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

#[repr(C)]
struct TrackMouseEventArg {
    cb_size: u32,
    flags: u32,
    hwnd_track: *mut c_void,
    hover_time: u32,
}

const TME_LEAVE: u32 = 0x0000_0002;

#[repr(C)]
struct CompositionForm {
    dw_style: u32,
    pt_current_pos: Point,
    rc_area: WinRect,
}

#[repr(C)]
struct CandidateForm {
    dw_index: u32,
    dw_style: u32,
    pt_current_pos: Point,
    rc_area: WinRect,
}

const CFS_POINT: u32 = 0x0002;
const CFS_CANDIDATEPOS: u32 = 0x0040;

#[link(name = "user32")]
unsafe extern "system" {
    fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn GetLocalTime(st: *mut SystemTime);
    fn GetDpiForWindow(hwnd: *mut c_void) -> u32;
    fn GetDpiForSystem() -> u32;
    fn SetWindowPos(
        hwnd: *mut c_void,
        insert_after: *mut c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn GetCursorPos(pt: *mut Point) -> i32;
    fn WindowFromPoint(pt: Point) -> *mut c_void;
    fn GetCurrentProcessId() -> u32;
    fn GetWindowRect(hwnd: *mut c_void, rect: *mut WinRect) -> i32;
    fn SetCapture(hwnd: *mut c_void) -> *mut c_void;
    fn ReleaseCapture() -> i32;
    fn TrackMouseEvent(tme: *mut TrackMouseEventArg) -> i32;
    fn SetCursor(cur: *mut c_void) -> *mut c_void;
    fn LoadCursorW(hinstance: *mut c_void, name: *const u16) -> *mut c_void;
    fn SetTimer(hwnd: *mut c_void, id: usize, elapse: u32, func: *mut c_void) -> usize;
    fn KillTimer(hwnd: *mut c_void, id: usize) -> i32;
    fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
    fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
    fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    fn DestroyWindow(hwnd: *mut c_void) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn SystemParametersInfoW(action: u32, param: u32, pv: *mut c_void, winini: u32) -> i32;
    fn CreatePopupMenu() -> *mut c_void;
    fn AppendMenuW(menu: *mut c_void, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(menu: *mut c_void, flags: u32, x: i32, y: i32, reserved: i32, hwnd: *mut c_void, rect: *const c_void) -> i32;
    fn DestroyMenu(menu: *mut c_void) -> i32;
    fn LoadImageW(hinst: *mut c_void, name: *const u16, ty: u32, cx: i32, cy: i32, flags: u32) -> *mut c_void;
    fn LoadIconW(hinst: *mut c_void, name: *const u16) -> *mut c_void;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
    fn FindWindowExW(parent: *mut c_void, after: *mut c_void, class: *const u16, title: *const u16) -> *mut c_void;
    fn GetPropW(hwnd: *mut c_void, name: *const u16) -> *mut c_void;
    fn RemovePropW(hwnd: *mut c_void, name: *const u16) -> *mut c_void;
    fn GetForegroundWindow() -> *mut c_void;
    fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
    fn AttachThreadInput(id_attach: u32, id_attach_to: u32, attach: i32) -> i32;
    fn GetAsyncKeyState(vk: i32) -> i16;
    fn EnumChildWindows(hwnd: *mut c_void, cb: usize, lparam: isize) -> i32;
    fn GetClassNameW(hwnd: *mut c_void, buf: *mut u16, n: i32) -> i32;
    fn SetWindowsHookExW(idhook: i32, proc: usize, hmod: *mut c_void, tid: u32) -> isize;
    fn UnhookWindowsHookEx(hhk: isize) -> i32;
    fn CallNextHookEx(hhk: isize, ncode: i32, wparam: usize, lparam: isize) -> isize;
    fn OpenClipboard(hwnd: *mut c_void) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn IsClipboardFormatAvailable(format: u32) -> i32;
    fn GetClipboardData(format: u32) -> *mut c_void;
    fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(msg: u32, data: *mut NotifyIconData) -> i32;
    fn ShellExecuteW(
        hwnd: *mut c_void,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: *mut c_void, attr: u32, pv: *const c_void, cb: u32) -> i32;
}

#[link(name = "imm32")]
unsafe extern "system" {
    fn ImmGetContext(hwnd: *mut c_void) -> *mut c_void;
    fn ImmReleaseContext(hwnd: *mut c_void, himc: *mut c_void) -> i32;
    fn ImmSetCompositionWindow(himc: *mut c_void, form: *const CompositionForm) -> i32;
    fn ImmSetCandidateWindow(himc: *mut c_void, form: *const CandidateForm) -> i32;
    fn ImmGetCompositionStringW(himc: *mut c_void, index: u32, buf: *mut c_void, len: u32) -> i32;
}

#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundW(sound: *const u16, hmod: *mut c_void, flags: u32) -> i32;
    fn mciSendStringW(cmd: *const u16, ret: *mut u16, ret_len: u32, callback: *mut c_void) -> u32;
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
}

const IDC_ARROW: *const u16 = 32512 as *const u16;
const IDC_IBEAM: *const u16 = 32513 as *const u16;
const IDC_SIZEALL: *const u16 = 32646 as *const u16;
const IDC_HAND: *const u16 = 32649 as *const u16;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn SetProcessWorkingSetSize(h: *mut c_void, min: usize, max: usize) -> i32;
    fn CreateMutexW(attrs: *const c_void, owner: i32, name: *const u16) -> *mut c_void;
    fn GetLastError() -> u32;
    fn SetLastError(err: u32);
    fn GetCurrentThreadId() -> u32;
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(hmod: *mut c_void, name: *const u8) -> *mut c_void;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalLock(mem: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(mem: *mut c_void) -> i32;
    fn GlobalFree(mem: *mut c_void) -> *mut c_void;
}

#[repr(C)]
struct NotifyIconData {
    cb_size: u32,
    hwnd: *mut c_void,
    u_id: u32,
    u_flags: u32,
    u_callback_message: u32,
    h_icon: *mut c_void,
    sz_tip: [u16; 128],
    dw_state: u32,
    dw_state_mask: u32,
    sz_info: [u16; 256],
    u_version: u32,
    sz_info_title: [u16; 64],
    dw_info_flags: u32,
    guid_item: [u8; 16],
    h_balloon_icon: *mut c_void,
}

const WM_APP_TRAY: u32 = 0x8003;
const WM_ACTIVATE: u32 = 0x0006;
const WM_CLOSE: u32 = 0x0010;
const WM_NULL: u32 = 0x0000;
const NIM_ADD: u32 = 0;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 0x01;
const NIF_ICON: u32 = 0x02;
const NIF_TIP: u32 = 0x04;
const NIM_MODIFY: u32 = 1;
const NIF_INFO: u32 = 0x10;
const NIIF_INFO: u32 = 0x01;
const NIIF_NOSOUND: u32 = 0x10;
const NIN_BALLOONUSERCLICK: u32 = 0x0405;
const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const SW_SHOWNOACTIVATE: i32 = 4;
const HWND_TOPMOST: *mut c_void = -1isize as *mut c_void;
const HWND_NOTOPMOST: *mut c_void = -2isize as *mut c_void;

fn wide16(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn set_tip(dst: &mut [u16; 128], s: &str) {
    for (i, c) in s.encode_utf16().take(dst.len() - 1).enumerate() {
        dst[i] = c;
    }
}

/// 把内嵌 ico 落到本地文件并加载为托盘图标。
fn load_tray_icon() -> *mut c_void {
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("ZhishiCalendar");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("app.ico");
    let _ = std::fs::write(&path, include_bytes!("../assets/icon.ico"));
    let pw = wide16(&path.to_string_lossy());
    unsafe {
        let sm = GetSystemMetrics(49); // SM_CXSMICON
        let h = LoadImageW(std::ptr::null_mut(), pw.as_ptr(), 1 /*IMAGE_ICON*/, sm.max(16), sm.max(16), 0x10 /*LR_LOADFROMFILE*/);
        if !h.is_null() {
            return h;
        }
        LoadIconW(std::ptr::null_mut(), 32512 as *const u16)
    }
}

fn add_tray_icon(hwnd: *mut c_void) {
    // 每次注册都重新载入图标：Explorer 重启后旧托盘注册已失效，必须以新的 NIM_ADD 重新注册
    let hicon = load_tray_icon();
    let mut nid: NotifyIconData = unsafe { std::mem::zeroed() };
    nid.cb_size = std::mem::size_of::<NotifyIconData>() as u32;
    nid.hwnd = hwnd;
    nid.u_id = 1;
    nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.u_callback_message = WM_APP_TRAY;
    nid.h_icon = hicon;
    set_tip(&mut nid.sz_tip, concat!("知时日历 v", env!("CARGO_PKG_VERSION")));
    unsafe {
        // 图标已存在（如重复同步）时 NIM_ADD 会失败，退回 NIM_MODIFY 确保状态与提示同步
        let mut ok = Shell_NotifyIconW(NIM_ADD, &mut nid) != 0 || Shell_NotifyIconW(NIM_MODIFY, &mut nid) != 0;
        // 资源管理器忙碌 / 刚重启的瞬间可能暂时拒绝注册：短暂重试几次，避免托盘图标永久缺失
        let mut tries = 0;
        while !ok && tries < 10 {
            std::thread::sleep(std::time::Duration::from_millis(120));
            ok = Shell_NotifyIconW(NIM_ADD, &mut nid) != 0 || Shell_NotifyIconW(NIM_MODIFY, &mut nid) != 0;
            tries += 1;
        }
    }
}

fn remove_tray_icon(hwnd: *mut c_void) {
    let mut nid: NotifyIconData = unsafe { std::mem::zeroed() };
    nid.cb_size = std::mem::size_of::<NotifyIconData>() as u32;
    nid.hwnd = hwnd;
    nid.u_id = 1;
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &mut nid);
    }
}

/// 外部工具主动触发一次重载：向当前会话广播注册消息 `ZhishiCalendarReload`，所有运行中的日历实例都会收到。
/// 无需后台监听线程或事件句柄，不发端口、不留文件锁；日历未运行时消息自然丢弃，下次启动读取文件即可。
fn broadcast_reload() {
    unsafe {
        let msg = RegisterWindowMessageW(wide16(RELOAD_MSG_NAME).as_ptr());
        if msg != 0 {
            PostMessageW(0xFFFF as *mut c_void, msg, 0, 0); // HWND_BROADCAST
        }
    }
}

fn set_utf16(dst: &mut [u16], s: &str) {
    for (i, c) in s.encode_utf16().take(dst.len().saturating_sub(1)).enumerate() {
        dst[i] = c;
    }
}

/// 通过托盘图标发一条 Windows 系统通知（Win10/11 以 toast 形式出现在通知中心；
/// 静音由应用自己的提示音负责，避免双重声音）。
fn notify_windows(title: &str, body: &str) {
    let h = APP_HWND.load(Ordering::Relaxed);
    if h == 0 || body.trim().is_empty() {
        return;
    }
    let mut nid: NotifyIconData = unsafe { std::mem::zeroed() };
    nid.cb_size = std::mem::size_of::<NotifyIconData>() as u32;
    nid.hwnd = h as *mut c_void;
    nid.u_id = 1;
    nid.u_flags = NIF_INFO;
    set_utf16(&mut nid.sz_info_title, title);
    set_utf16(&mut nid.sz_info, body);
    nid.dw_info_flags = NIIF_INFO | NIIF_NOSOUND;
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &mut nid);
    }
}

/// 提醒弹窗在屏幕工作区中的位置：水平居中、垂直略偏上（避开右下角 Windows 通知）。
fn popup_origin(rc: &WinRect, pw: i32, ph: i32) -> (i32, i32) {
    let x = rc.left + ((rc.right - rc.left - pw) / 2).max(0);
    let y = rc.top + ((rc.bottom - rc.top - ph) * 42 / 100).max(0);
    (x, y)
}

/// 主屏工作区（去掉任务栏）的逻辑高度（DIP）。
fn work_area_h_logical(scale: f32) -> f32 {
    let mut rc = WinRect::default();
    unsafe { SystemParametersInfoW(0x0030 /*SPI_GETWORKAREA*/, 0, &mut rc as *mut WinRect as *mut c_void, 0) };
    let h = (rc.bottom - rc.top) as f32 / scale.max(0.1);
    if h > 100.0 {
        h
    } else {
        1080.0
    }
}

/// 让系统把本进程不常用的物理页换出（工作集裁剪）。
fn trim_working_set() {
    unsafe {
        SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// 当前本地日期时间；ZHISHI_NOW="YYYY-MM-DD HH:MM:SS" 可固定用于离屏截图比对。
fn now_parts() -> (Date, (u32, u32, u32)) {
    if let Ok(s) = std::env::var("ZHISHI_NOW") {
        let b: Vec<&str> = s.split(|c| c == '-' || c == ' ' || c == ':').collect();
        if b.len() >= 6 {
            let n = |i: usize| b[i].trim().parse::<i32>().unwrap_or(0);
            let (y, m, d, hh, mm, ss) = (n(0), n(1) as u32, n(2) as u32, n(3) as u32, n(4) as u32, n(5) as u32);
            return (Date::new(y, m, d), (hh, mm, ss));
        }
    }
    let mut st = SystemTime::default();
    unsafe { GetLocalTime(&mut st) };
    (
        Date::new(st.year as i32, st.month as u32, st.day as u32),
        (st.hour as u32, st.minute as u32, st.second as u32),
    )
}

/// DPI 倍数（96 DPI = 100% 缩放），限制在合理范围避免异常值。
fn dpi_scale(dpi: u32) -> f32 {
    if dpi == 0 {
        1.0
    } else {
        (dpi as f32 / 96.0).clamp(0.5, 4.0)
    }
}

/// 把逻辑 DIP 尺寸换算为物理像素。
fn dpi_pixels(dip: i32, scale: f32) -> i32 {
    (dip as f32 * scale).round() as i32
}

/// 本地日期时间对应的毫秒时间戳（以本地时间直接按 UTC 纪元折算，仅用于插件内部的日区间/完成时间比较）。
fn local_epoch_ms(d: Date, h: u32, m: u32, s: u32) -> i64 {
    zhishi_calendar::calendar::days_from_civil(d.y, d.m, d.d) * 86_400_000
        + (h as i64) * 3_600_000
        + (m as i64) * 60_000
        + (s as i64) * 1_000
}

/// 某本地日期的 `[零点, 次日零点)` 毫秒区间。
fn day_bounds_ms(d: Date) -> (i64, i64) {
    let start = local_epoch_ms(d, 0, 0, 0);
    (start, start + 86_400_000)
}

/// 按原型 `evBeep` 的合成参数生成内置音色 WAV（16bit 单声道 44.1kHz）：
/// chime=清脆钟声 (987.8 / 1318.5Hz)、bell=叮咚 (880 / 1174.7Hz)、wood=木质轻敲 (440 / 330Hz)。
fn synth_tone_wav(kind: &str) -> Vec<u8> {
    let notes: &[(f64, f64)] = match kind {
        "bell" => &[(880.0, 0.0), (1174.7, 0.18)],
        "wood" => &[(440.0, 0.0), (330.0, 0.14)],
        _ => &[(987.8, 0.0), (1318.5, 0.16)],
    };
    let sr = 44100u32;
    let total = (0.72 * sr as f64) as usize;
    let mut pcm = vec![0f64; total];
    for &(freq, dt) in notes {
        let s0 = (dt * sr as f64) as usize;
        let len = (0.47 * sr as f64) as usize;
        for i in 0..len {
            let idx = s0 + i;
            if idx >= total {
                break;
            }
            let t = i as f64 / sr as f64;
            // 包络：0.02s 淡入到 0.20，随后 0.42s 指数衰减到接近 0（对应原型 Gain 曲线）
            let env = if t < 0.02 {
                0.20 * (t / 0.02)
            } else if t <= 0.44 {
                0.20 * (0.0005f64 / 0.20).powf((t - 0.02) / 0.42)
            } else {
                0.0
            };
            pcm[idx] += env * (std::f64::consts::TAU * freq * t).sin();
        }
    }
    let data_len = (total * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sr.to_le_bytes());
    out.extend_from_slice(&(sr * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for v in pcm {
        let s = (v.clamp(-1.0, 1.0) * 32767.0) as i16;
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// 内置音色 WAV 缓存路径（首次使用时生成到缓存目录，避免每次启动重复合成）。
fn builtin_wav_path(kind: &str) -> Option<std::path::PathBuf> {
    let kind = match kind {
        "bell" => "bell",
        "wood" => "wood",
        _ => "chime",
    };
    let dir = store::cache_dir().join("sounds");
    let path = dir.join(format!("{kind}.wav"));
    if !path.is_file() {
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::write(&path, synth_tone_wav(kind)).ok()?;
    }
    Some(path)
}

fn mci_close() {
    let cmd = wide16("close zhishi_audio");
    unsafe {
        mciSendStringW(cmd.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut());
    }
}

/// 查询当前 MCI 音频总时长（毫秒）。
fn mci_query_length() -> Option<u64> {
    let cmd = wide16("status zhishi_audio length");
    let mut buf = [0u16; 64];
    let rc = unsafe { mciSendStringW(cmd.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, std::ptr::null_mut()) };
    if rc != 0 {
        return None;
    }
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).trim().parse::<u64>().ok()
}

/// 用 MCI 播放常见音频文件（mp3 / wma / m4a 等，取决于系统解码器），返回时长（毫秒）。
fn play_mci_file(path: &std::path::Path) -> Option<u64> {
    let p = path.to_string_lossy().replace('"', "");
    let mut ok = unsafe {
        let cmd = wide16(&format!("open \"{p}\" type mpegvideo alias zhishi_audio"));
        mciSendStringW(cmd.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) == 0
    };
    if !ok {
        let cmd = wide16(&format!("open \"{p}\" alias zhishi_audio"));
        ok = unsafe { mciSendStringW(cmd.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) == 0 };
    }
    if !ok {
        return None;
    }
    let play = wide16("play zhishi_audio");
    let started = unsafe { mciSendStringW(play.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) == 0 };
    if !started {
        mci_close();
        return None;
    }
    Some(mci_query_length().unwrap_or(1500))
}

fn stop_bg_audio() {
    unsafe {
        PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
    }
    mci_close();
}

fn play_wav_file(path: &std::path::Path) {
    let w = wide16(&path.to_string_lossy());
    unsafe {
        // SND_FILENAME(0x20000) | SND_ASYNC(0x1) | SND_NODEFAULT(0x2)
        PlaySoundW(w.as_ptr(), std::ptr::null_mut(), 0x0002_0000 | 0x0001 | 0x0002);
    }
}

/// 读取 WAV 时长（毫秒）：解析 RIFF 的 fmt（byteRate）与 data 块大小，解析失败返回 None。
fn wav_duration_ms(path: &std::path::Path) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let mut head = [0u8; 12];
    f.read_exact(&mut head).ok()?;
    if &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return None;
    }
    let total = f.metadata().ok()?.len();
    let mut byte_rate: u32 = 0;
    let mut pos: u64 = 12;
    while pos + 8 <= total {
        f.seek(SeekFrom::Start(pos)).ok()?;
        let mut ch = [0u8; 8];
        f.read_exact(&mut ch).ok()?;
        let sz = u32::from_le_bytes([ch[4], ch[5], ch[6], ch[7]]) as u64;
        let body = pos + 8;
        if &ch[0..4] == b"fmt " && sz >= 16 {
            let mut fmt = [0u8; 16];
            f.read_exact(&mut fmt).ok()?;
            byte_rate = u32::from_le_bytes([fmt[8], fmt[9], fmt[10], fmt[11]]);
        } else if &ch[0..4] == b"data" {
            if byte_rate == 0 {
                return None;
            }
            let avail = sz.min(total.saturating_sub(body));
            let ms = avail.saturating_mul(1000) / byte_rate as u64;
            return Some(ms.max(1));
        }
        pos = body + sz + (sz & 1);
    }
    None
}

/// 内置三音色合成 WAV 的固定时长（秒 0.72）。
const BUILTIN_SOUND_MS: u64 = 720;

/// 播放提示音：内置三音色按原型合成；custom 播放用户选择的本地音频文件（读取失败回退内置钟声）。
/// 返回预计播放时长（毫秒），供「试听 / 停止」按钮在播放结束后复位。
fn play_audio(kind: &str, file: &str) -> u64 {
    stop_bg_audio();
    if kind == "custom" {
        let raw = file.trim();
        if !raw.is_empty() {
            let p = std::path::PathBuf::from(raw);
            if p.is_file() {
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if ext == "wav" {
                    play_wav_file(&p);
                    return wav_duration_ms(&p).unwrap_or(BUILTIN_SOUND_MS);
                }
                if let Some(ms) = play_mci_file(&p) {
                    return ms.max(1);
                }
            }
        }
    }
    if let Some(path) = builtin_wav_path(kind) {
        play_wav_file(&path);
    }
    BUILTIN_SOUND_MS
}

/// 弹出系统文件选择框选择本地提示音，返回所选路径（取消返回 None）。
fn pick_audio_dialog(owner: *mut c_void) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let filter: Vec<u16> = "音频文件\0*.wav;*.mp3;*.wma;*.m4a;*.aac;*.flac;*.ogg\0所有文件\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "选择提示音音频".encode_utf16().chain(std::iter::once(0)).collect();
    let def_ext: Vec<u16> = "mp3".encode_utf16().chain(std::iter::once(0)).collect();
    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: owner,
        h_instance: std::ptr::null_mut(),
        lpstr_filter: filter.as_ptr(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: buf.as_mut_ptr(),
        n_max_file: buf.len() as u32,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: title.as_ptr(),
        flags: 0x0000_0008 | 0x0000_1000 | 0x0000_0800, // NOCHANGEDIR | FILEMUSTEXIST | PATHMUSTEXIST
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: def_ext.as_ptr(),
        l_cust_data: 0,
        lpfn_hook: 0,
        lp_template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buf[..end]))
}

/// 弹出系统文件选择框选择自定义皮肤背景图片（取消返回 None）。
fn pick_skin_dialog(owner: *mut c_void) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let filter: Vec<u16> = "图片文件\0*.png;*.jpg;*.jpeg;*.bmp;*.webp;*.gif;*.tif;*.tiff\0PNG 图片\0*.png\0JPEG 图片\0*.jpg;*.jpeg\0所有文件\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "选择背景图片".encode_utf16().chain(std::iter::once(0)).collect();
    let def_ext: Vec<u16> = "png".encode_utf16().chain(std::iter::once(0)).collect();
    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: owner,
        h_instance: std::ptr::null_mut(),
        lpstr_filter: filter.as_ptr(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: buf.as_mut_ptr(),
        n_max_file: buf.len() as u32,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: title.as_ptr(),
        flags: 0x0000_0008 | 0x0000_1000 | 0x0000_0800, // NOCHANGEDIR | FILEMUSTEXIST | PATHMUSTEXIST
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: def_ext.as_ptr(),
        l_cust_data: 0,
        lpfn_hook: 0,
        lp_template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buf[..end]))
}

fn write_bmp(path: &std::path::Path, w: u32, h: u32, bgra: &[u8]) -> std::io::Result<()> {
    let row = w as usize * 4;
    let data_size = row * h as usize;
    let mut out = Vec::with_capacity(54 + data_size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + data_size) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..h as usize).rev() {
        let line = &bgra[y * row..(y + 1) * row];
        for px in line.chunks_exact(4) {
            // 预乘 alpha 叠到白色背景上，避免离屏 BMP 透明圆角显示成黑角
            let inv = 255u32 - px[3] as u32;
            out.extend_from_slice(&[
                (px[0] as u32 + inv).min(255) as u8,
                (px[1] as u32 + inv).min(255) as u8,
                (px[2] as u32 + inv).min(255) as u8,
                255,
            ]);
        }
    }
    std::fs::write(path, out)
}

// ---------------------------------------------------------------------------
// 离屏截图（用于与参考图逐像素比对）
// ---------------------------------------------------------------------------

fn capture(path: &str) -> windows_canvas::Result<()> {
    let scale: f32 = std::env::var("ZHISHI_SCALE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .map(|v| v.clamp(1.0, 4.0))
        .unwrap_or(1.0);
    let state = std::env::var("ZHISHI_STATE").unwrap_or_default();
    let cfg0 = store::load();
    // 外观模式（ZHISHI_THEME：system/auto|light|dark|custom，或配置）+ 自定义明暗基准（ZHISHI_CUSTOM_BASE）
    let env_theme = std::env::var("ZHISHI_THEME").ok().filter(|v| !v.is_empty());
    let env_base = std::env::var("ZHISHI_CUSTOM_BASE").ok().filter(|v| !v.is_empty());
    let pref = env_theme.clone().unwrap_or_else(|| cfg0.theme.clone());
    let app_mode = theme::theme_index(&pref);
    let app_base = match env_base.as_deref() {
        Some("light") => theme::APP_LIGHT,
        Some("dark") => theme::APP_DARK,
        Some("auto") | Some("system") => theme::APP_AUTO,
        _ => theme::theme_index(cfg0.custom_base.as_deref().unwrap_or("system")),
    };
    theme::apply_appearance(app_mode, app_base);
    let device = GpuDevice::new_warp()?;
    let painter = Painter::new(&device);
    let (today, hms) = now_parts();
    let mut ui = Ui::new(today, hms);
    ui.hms = hms;
    // 预设颜色（ZHISHI_PRESET 覆盖配置；旧版 ZHISHI_SKIN=预设名亦兼容为预设颜色）
    let preset_override = std::env::var("ZHISHI_PRESET")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| {
            std::env::var("ZHISHI_SKIN")
                .ok()
                .filter(|v| theme::SKIN_PRESETS.iter().any(|(k, _)| *k == v))
        });
    theme::set_accent_preset(preset_override.as_deref().unwrap_or_else(|| cfg0.accent_preset.as_deref().unwrap_or("default")));
    // 背景图离屏测试支持：ZHISHI_SKIN（default/custom）/ ZHISHI_SKIN_FILE（自定义图片路径）
    let skin_name = std::env::var("ZHISHI_SKIN")
        .ok()
        .filter(|v| v == "custom" || v == "default")
        .unwrap_or_else(|| cfg0.skin.clone());
    theme::set_skin(&skin_name);
    let mut gallery: Vec<std::path::PathBuf> = cfg0.skin_images.iter().map(std::path::PathBuf::from).collect();
    // 离屏截图：ZHISHI_SKIN_IMAGES 用分号分隔多张自定义皮肤图，覆盖配置中的图库（用于验证多图图库 UI）
    if let Ok(v) = std::env::var("ZHISHI_SKIN_IMAGES") {
        gallery = v
            .split(';')
            .map(|part| part.trim())
            .filter(|part| !part.is_empty())
            .map(std::path::PathBuf::from)
            .collect();
    }
    if let Some(f) = &cfg0.skin_file {
        let pb = std::path::PathBuf::from(f);
        if !gallery.contains(&pb) {
            gallery.insert(0, pb);
        }
    }
    let skin_file = std::env::var("ZHISHI_SKIN_FILE")
        .ok()
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| cfg0.skin_file.as_ref().map(std::path::PathBuf::from));
    if let Some(pb) = &skin_file {
        if !gallery.contains(pb) {
            gallery.insert(0, pb.clone());
        }
    }
    theme::set_skin_gallery(gallery);
    theme::set_custom_skin_file(skin_file);
    // 浓度：ZHISHI_SKIN_LEVEL_PCT（0..100）优先，其次旧档位 ZHISHI_SKIN_LEVEL（0..4），最后配置
    let skin_pct = std::env::var("ZHISHI_SKIN_LEVEL_PCT")
        .ok()
        .and_then(|s| s.parse::<u8>().ok())
        .or_else(|| {
            std::env::var("ZHISHI_SKIN_LEVEL")
                .ok()
                .and_then(|s| s.parse::<u8>().ok())
                .map(|lv| lv.min(4) * 25)
        })
        .or(cfg0.skin_level_pct)
        .or_else(|| cfg0.skin_level.map(|lv| lv.min(4) * 25))
        .unwrap_or(50);
    zhishi_calendar::ui::set_skin_level_pct(skin_pct.min(100));
    ui.tray_icon = cfg0.tray_icon.unwrap_or(true);
    // 液态玻璃特效：配置优先，离屏截图冒烟可用 ZHISHI_GLASS=1/0 覆盖
    ui.glass = match std::env::var("ZHISHI_GLASS").ok().as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => cfg0.glass,
    };
    zhishi_calendar::ui::set_glass_enabled(ui.glass);
    // 外观自定义样式（文字角色颜色 / 字号 / 透明度）：配置为主，离屏冒烟可用环境变量覆盖
    let env_u8 = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<u8>().ok());
    let sz_env = env_u8("ZHISHI_STYLE_TEXT_SIZE");
    let bg_env = env_u8("ZHISHI_STYLE_BG_ALPHA");
    let ca_env = env_u8("ZHISHI_STYLE_CARD_ALPHA");
    let mut env_style_touched = sz_env.is_some() || bg_env.is_some() || ca_env.is_some();
    theme::set_style_text_size(sz_env.or(cfg0.style_text_size).unwrap_or(100));
    theme::set_style_bg_alpha(bg_env.or(cfg0.style_bg_alpha).unwrap_or(100));
    theme::set_style_card_alpha(ca_env.or(cfg0.style_card_alpha).unwrap_or(100));
    for (i, id) in theme::ROLE_IDS.iter().enumerate() {
        let c = cfg0.style_colors.get(*id).and_then(|s| theme::RoleColor::parse(s));
        theme::set_role_color(i, c);
    }
    // ZHISHI_STYLE_COLORS="h2=#112233,accent=#ff8800cc" 或 ZHISHI_ROLE_ACCENT=#RRGGBB
    if let Ok(v) = std::env::var("ZHISHI_STYLE_COLORS") {
        for part in v.split(',') {
            if let Some((k, val)) = part.split_once('=') {
                if let Some(i) = theme::ROLE_IDS.iter().position(|id| *id == k.trim()) {
                    if let Some(c) = theme::RoleColor::parse(val) {
                        theme::set_role_color(i, Some(c));
                        env_style_touched = true;
                    }
                }
            }
        }
    }
    for (i, id) in theme::ROLE_IDS.iter().enumerate() {
        let key = format!("ZHISHI_ROLE_{}", id.to_ascii_uppercase());
        if let Ok(val) = std::env::var(&key) {
            if let Some(c) = theme::RoleColor::parse(&val) {
                theme::set_role_color(i, Some(c));
                env_style_touched = true;
            }
        }
    }
    // 传了自定义样式环境变量而当前不是自定义模式 → 自动进入自定义（沿用当前明暗基准）
    if env_style_touched && !theme::custom_on() {
        let base_now = if app_mode == theme::APP_CUSTOM { app_base } else { app_mode };
        theme::apply_appearance(theme::APP_CUSTOM, base_now);
    }
    // 离屏截图/调试：ZHISHI_POINTER="x,y" 模拟指针位置（用于验证液态玻璃卡片高光跟随）
    if let Ok(v) = std::env::var("ZHISHI_POINTER") {
        if let Some((x, y)) = v.split_once(',') {
            if let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                ui.pointer = (x, y);
            }
        }
    }
    ui.chime = cfg0.chime.clone();
    ui.default_time = cfg0.default_time.clone().unwrap_or_else(|| "09:00".into());
    ui.theme = theme::app_mode();
    if let Ok(v) = std::env::var("ZHISHI_LAYOUT") {
        match v.as_str() {
            "landscape" => {
                ui.landscape = true;
                ui.layout = 2;
            }
            "portrait" => {
                ui.landscape = false;
                ui.layout = 1;
            }
            _ => {}
        }
    }
    // 静态截图：跳过所有入场动画
    ui.pop = zhishi_calendar::anim::OneShot::done();
    ui.al_anim = zhishi_calendar::anim::OneShot::done();
    ui.picker_anim = zhishi_calendar::anim::OneShot::done();
    ui.settings_anim = zhishi_calendar::anim::OneShot::done();
    ui.now = 0.0;

    // 截图/验收：ZHISHI_UPDATE=checking|uptodate|downloading|ready|failed 指定更新状态；
    // about 页默认展示「已是最新版本」
    match std::env::var("ZHISHI_UPDATE").ok().as_deref() {
        Some("checking") => ui.update = UpdateUi::Checking,
        Some("downloading") => ui.update = UpdateUi::Downloading { version: "1.2.0".into() },
        Some("ready") => {
            ui.update = UpdateUi::Ready {
                version: "1.2.0".into(),
                notes_url: zhishi_calendar::REPO_URL.into(),
            }
        }
        Some("failed") => ui.update = UpdateUi::Failed { msg: "网络异常".into() },
        Some("uptodate") => ui.update = UpdateUi::UpToDate,
        _ => {
            if state == "about" {
                ui.update = UpdateUi::UpToDate;
            }
        }
    }

    let with_wx = matches!(
        state.as_str(),
        "ok" | "hover" | "wxc" | "wxw" | "wxw_h" | "wxw_small" | "wxw_h_small" | "pick_y" | "pick_m" | "evtip"
    );
    if with_wx {
        ui.wx = zhishi_calendar::ui::WxView::Ok(zhishi_calendar::wx::mock());
    } else if std::env::var("ZHISHI_WX").as_deref() != Ok("loading") {
        ui.wx = zhishi_calendar::ui::WxView::Error {
            city: "北京".into(),
            msg: String::new(),
        };
        ui.geo_failed = true;
    }

    if state == "hover" {
        ui.hover_wx = true;
    }

    // 记事插件截图：ZHISHI_EVENTS=1 时真实加载插件 DLL（ZHISHI_EVENTS_DLL 指定路径），按当前月填充徽标
    let mut _ev_holder: Option<plugins::Events> = None;
    if std::env::var("ZHISHI_EVENTS").as_deref() == Ok("1") {
        if let Some(ev) = plugins::Events::load() {
            let info = ev.call("info", &serde_json::json!({}));
            ui.ev_count = info.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if let Some(dt) = info.get("defaultTime").and_then(|v| v.as_str()) {
                ui.default_time = dt.to_string();
            }
            ui.ev_mem = plugins::mem_label(ev.dll_bytes);
            ui.events_on = true;
            let first = Date::new(ui.view_y, ui.view_m, 1);
            let start = first.add_days(-(first.weekday_mon0() as i64));
            let end = start.add_days(41);
            let res = ev.call(
                "badge",
                &serde_json::json!({
                    "from": zhishi_calendar::ui::day_key(start),
                    "to": zhishi_calendar::ui::day_key(end),
                }),
            );
            if let Some(map) = res.get("counts").and_then(|v| v.as_object()) {
                for (k, v) in map {
                    if let Some(n) = v.as_u64() {
                        ui.ev_counts.insert(k.clone(), n as u32);
                    }
                }
            }
            _ev_holder = Some(ev);
        }
    }

    // 记事独立窗口截图：ZHISHI_STATE=evwin|evnew|evpopup|evchime|evconfirm|evcal|evlunar|evtime（配 ZHISHI_EVENTS=1 用真实数据）
    let ev_state = matches!(
        state.as_str(),
        "evwin" | "evnew" | "evpopup" | "evchime" | "evconfirm" | "evcal" | "evlunar" | "evtime"
    );
    let mut evui: Option<EvUi> = None;
    if ev_state {
        let mut e = EvUi::new();
        e.today = today;
        e.hms = hms;
        e.now = 0.0;
        if let Some(holder) = _ev_holder.as_ref() {
            let info = holder.call("info", &serde_json::json!({}));
            e.set_info(
                info.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                info.get("defaultTime").and_then(|v| v.as_str()).unwrap_or("09:00"),
            );
            let (ds, de) = day_bounds_ms(today);
            let res = holder.call(
                "list",
                &serde_json::json!({
                    "today": zhishi_calendar::ui::day_key(today),
                    "dayStartMs": ds,
                    "dayEndMs": de,
                }),
            );
            e.set_list(&res);
        }
        match state.as_str() {
            "evwin" => e.open_list(),
            "evnew" => e.open_new("remind", None),
            "evpopup" => {
                e.open_list();
                e.show_popup(
                    evui::Popup {
                        items: vec![evui::PopupItem {
                            event_id: "e1".into(),
                            day: zhishi_calendar::ui::day_key(today),
                            key: format!("{}|e1|t", zhishi_calendar::ui::day_key(today)),
                            title: std::env::var("ZHISHI_SHOT_TITLE").unwrap_or_else(|_| "交房租".into()),
                            kind: "todo".into(),
                            time: std::env::var("ZHISHI_SHOT_TIME").unwrap_or_else(|_| "09:00".into()),
                            sound: true,
                            from_snooze: false,
                        }],
                        chime: false,
                        chime_sound: "chime".into(),
                        today,
                    },
                    0.0,
                    false,
                );
            }
            "evchime" => {
                e.open_list();
                e.show_popup(
                    evui::Popup {
                        items: Vec::new(),
                        chime: true,
                        chime_sound: "chime".into(),
                        today,
                    },
                    0.0,
                    false,
                );
            }
            "evconfirm" => {
                e.open_list();
                e.confirm = Some(evui::Confirm {
                    id: "e1".into(),
                    key: zhishi_calendar::ui::day_key(today),
                    title: "交房租".into(),
                    meta: "12月25日 09:00".into(),
                });
            }
            "evcal" => {
                e.open_new("remind", None);
                e.focus = evui::Focus::Date;
                e.open_pick(evui::Pick::Date);
            }
            "evlunar" => {
                e.open_new("remind", None);
                if let Some(d) = e.draft.as_mut() {
                    d.cal = "lunar".into();
                    d.lm = 12;
                    d.ld = 8;
                }
                e.focus = evui::Focus::None;
                e.open_pick(evui::Pick::LunarDay);
            }
            "evtime" => {
                e.open_new("remind", None);
                e.focus = evui::Focus::Time;
                e.open_pick(evui::Pick::Time);
            }
            _ => {}
        }
        // README 宣传截图预填草稿（仅在 ZHISHI_CAPTURE 离屏模式生效）
        if let Some(d) = e.draft.as_mut() {
            let mut changed = false;
            if let Ok(t) = std::env::var("ZHISHI_SHOT_TITLE") {
                d.title = t;
                changed = true;
            }
            if let Ok(n) = std::env::var("ZHISHI_SHOT_NOTE") {
                d.note = n;
                changed = true;
            }
            if let Ok(tm) = std::env::var("ZHISHI_SHOT_TIME") {
                d.time = tm;
                changed = true;
            }
            if changed {
                e.focus = evui::Focus::None;
            }
        }
        evui = Some(e);
    }

    // 日历悬停气泡截图：ZHISHI_STATE=evtip + ZHISHI_EVENTS=1，悬停今天格子并填充当天事项
    if state == "evtip" && ui.events_on {
        if let Some(ev) = _ev_holder.as_ref() {
            let res = ev.call(
                "day",
                &serde_json::json!({ "date": zhishi_calendar::ui::day_key(today) }),
            );
            if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                let open_count = res.get("openCount").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let done_count = res.get("doneCount").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let mut items = Vec::new();
                if let Some(arr) = res.get("open").and_then(|v| v.as_array()) {
                    for v in arr {
                        items.push((
                            v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            v.get("type").and_then(|x| x.as_str()).unwrap_or("todo").to_string(),
                            v.get("time").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        ));
                    }
                }
                ui.ev_tip = Some(EvTip {
                    date: today,
                    open_count,
                    done_count,
                    items,
                });
            }
        }
        if let Some(idx) = ui.cells.iter().position(|c| c.date == today) {
            ui.hover = Some(Hot::Cell(idx));
        }
    }

    let settings_state = matches!(
        state.as_str(),
        "settings"
            | "settings_city"
            | "settings_sug"
            | "settings_sug6"
            | "about"
            | "settings_help"
            | "features"
            | "appearance_tab"
            | "cp_open"
            | "skin_tab"
            | "style_tab"
            | "features_pick"
            | "features_hour"
            | "features_custom"
            | "features_del"
            | "features_play"
            | "features_chime_off"
    );
    if settings_state {
        use zhishi_calendar::ui_settings::{Settings, StTab, WxMode};
        let mut st = Settings::new(WxMode::Auto, "北京");
        st.geo_failed = true;
        ui.geo_failed = true;
        let auto_on = std::env::var("ZHISHI_AUTOSTART").as_deref() != Ok("0");
        ui.auto_start = auto_on;
        st.auto_start = auto_on;
        st.tray_icon = ui.tray_icon;
        st.glass = ui.glass;
        st.ev_on = ui.events_on;
        st.ev_mem = ui.ev_mem.clone();
        st.ev_count = ui.ev_count;
        st.chime = ui.chime.clone();
        match state.as_str() {
            "skin_tab" | "style_tab" | "appearance_tab" | "cp_open" => {
                st.tab = StTab::Appearance;
            }
            "settings_city" => {
                st.mode = WxMode::City;
            }
            "features" | "features_pick" | "features_hour" | "features_custom" | "features_del" | "features_play" | "features_chime_off" => {
                st.tab = StTab::Features;
                st.chime.on = true;
                if state == "features_custom" || state == "features_del" {
                    st.chime.files = vec![
                        r"D:\Music\周杰伦 - 晴天.mp3".to_string(),
                        r"D:\Music\Taylor Swift - Love Story.wav".to_string(),
                        r"D:\Music\夜的钢琴曲五.flac".to_string(),
                    ];
                    st.chime.sound = "custom".into();
                    st.chime.file = st.chime.files[0].clone();
                }
                if state == "features_del" {
                    st.confirm_del = Some(st.chime.files[0].clone());
                }
                if state == "features_chime_off" {
                    st.chime.on = false;
                }
                if state == "features_pick" {
                    st.pick = Some(zhishi_calendar::ui_settings::StPickKind::EndHour);
                } else if state == "features_hour" {
                    st.pick = Some(zhishi_calendar::ui_settings::StPickKind::StartHour);
                }
            }
            "settings_sug" => {
                st.mode = WxMode::City;
                st.query = "上".into();
                st.focus = true;
                st.suggest = Some(Vec::new());
            }
            "settings_sug6" => {
                st.mode = WxMode::City;
                st.query = "上".into();
                st.focus = true;
                let items = [
                    ("上海", "上海市"),
                    ("上饶", "江西省"),
                    ("上虞", "浙江省"),
                    ("上杭", "福建省"),
                    ("上栗", "江西省"),
                    ("上蔡", "河南省"),
                ];
                st.suggest = Some(
                    items
                        .iter()
                        .map(|(n, sub)| SgItem {
                            name: (*n).into(),
                            sub: (*sub).into(),
                            lat: 0.0,
                            lon: 0.0,
                        })
                        .collect(),
                );
            }
            "about" => {
                st.tab = StTab::About;
            }
            _ => {}
        }
        if let Ok(v) = std::env::var("ZHISHI_SCROLL") {
            st.scroll = v.parse::<f32>().unwrap_or(0.0);
        }
        ui.settings = Some(st);
        // 颜色选择器打开态：ZHISHI_STATE=cp_open 或 ZHISHI_CP_OPEN=1 + ZHISHI_CP_ROLE=accent|h1|h2|body|special|muted
        let cp_req = state == "cp_open" || std::env::var("ZHISHI_CP_OPEN").as_deref() == Ok("1");
        if cp_req {
            let spec = std::env::var("ZHISHI_CP_ROLE").unwrap_or_else(|_| "accent".into());
            let role = theme::ROLE_IDS
                .iter()
                .position(|id| *id == spec.as_str())
                .map(|i| i as u8)
                .or_else(|| spec.parse::<u8>().ok())
                .unwrap_or(theme::ROLE_ACCENT as u8)
                .min(theme::ROLE_COUNT as u8 - 1);
            ui.cp = Some(zhishi_calendar::ui::CpState::for_role(role));
        }
        if state == "features_play" {
            ui.sound_playing = true;
            ui.sound_until = ui.now + 60.0;
        }
        if state == "settings_help" {
            ui.hover = Some(zhishi_calendar::interact::Hot::Help);
        }
    }
    match state.as_str() {
        "pick_y" | "pick_m" => {
            use zhishi_calendar::ui::{Picker, PickerKind};
            let kind = if state == "pick_y" { PickerKind::Year } else { PickerKind::Month };
            ui.picker = Some(Picker {
                kind,
                base: ui.view_y.div_euclid(12) * 12,
            });
        }
        "wxw_small" | "wxw_h_small" => {
            use zhishi_calendar::ui::WxModal;
            let tab = if state == "wxw_small" { WxTab::Daily } else { WxTab::Hourly };
            ui.wxw = Some(WxModal {
                tab,
                anim: zhishi_calendar::anim::OneShot::done(),
                spin: None,
            });
        }
        _ => {}
    }

    let (lw, lh): (f32, f32) = match state.as_str() {
        "wxc" => (236.0, 270.0),
        "wxw" => (452.0, 440.0),
        "wxw_h" => (452.0, 378.0),
        "evwin" | "evnew" | "evpopup" | "evchime" | "evconfirm" | "evcal" | "evlunar" | "evtime" => {
            (evui::WIN_W, evui::WIN_H)
        }
        _ => (ui.panel_w(), zhishi_calendar::ui::panel_height(&painter, &ui)),
    };
    let pw = dpi_pixels(lw as i32, scale) as u32;
    let ph = (lh * scale).round() as u32;
    let rt = device.create_render_target(pw, ph)?;
    rt.draw(|s| {
        s.clear(windows_canvas::ColorF::new(0.0, 0.0, 0.0, 0.0));
        s.set_transform(&Matrix3x2::scale(scale, scale));
        match state.as_str() {
            "wxc" => {
                if let zhishi_calendar::ui::WxView::Ok(w) = &ui.wx {
                    zhishi_calendar::ui_wx::draw_wx_card(&painter, s, 0.0, 0.0, w, false, false);
                }
            }
            "wxw" | "wxw_h" => {
                if let zhishi_calendar::ui::WxView::Ok(w) = &ui.wx {
                    let tab = if state == "wxw" { WxTab::Daily } else { WxTab::Hourly };
                    zhishi_calendar::ui_wx::draw_wx_window(&painter, s, &ui, 0.0, 0.0, 452.0, w, tab, false, false);
                }
            }
            "evwin" | "evnew" | "evpopup" | "evchime" | "evconfirm" | "evcal" | "evlunar" | "evtime" => {
                if let Some(e) = evui.as_mut() {
                    e.draw(&painter, s);
                }
            }
            _ => zhishi_calendar::ui::draw(&painter, s, &ui),
        }
        Ok(())
    })?;
    let px = rt.read_pixels()?;
    if write_bmp(std::path::Path::new(path), pw, ph, &px).is_err() {
        let _ = std::fs::write(
            std::env::temp_dir().join("zhishi-proto-error.log"),
            "write_bmp failed",
        );
    }
    zhishi_calendar::ui::clear_skin_bitmap_cache();
    Ok(())
}

// ---------------------------------------------------------------------------
// 运行态
// ---------------------------------------------------------------------------

struct App {
    ui: Ui,
    t0: Instant,
    hwnd: *mut c_void,
    scale: f32,
    cur_dpi: u32,
    dragging: bool,
    drag_cursor: (i32, i32),
    drag_win: (i32, i32),
    tracking: bool,
    timer_ms: i32,
    /// 当前逻辑面板宽度（竖版 372 / 左右布局 744）
    panel_w: f32,
    /// 当前逻辑面板高度（内容超出 668 时增长）
    panel_h: f32,

    // 网络 / 持久化
    cfg: store::SavedConfig,
        /// 上次见到的 `config.json` 文件指纹（外部修改对比）
    cfg_sig: Option<(u128, u64)>,
    /// 上次同步的 `notes.json` 文件指纹
    notes_sig: Option<(u128, u64)>,
    city: api::City,
    mock_mode: bool,
    tx: Sender<NetMsg>,
    rx: Receiver<NetMsg>,
    seq_wx: u64,
    seq_geo: u64,
    seq_search: u64,
    last_fetch: Option<Instant>,
    wx_loading: bool,

    // 托盘 / 显隐
    visible: bool,
    was_active: bool,
    last_hide: Option<Instant>,
    last_toggle: Option<Instant>,

    // 任务栏时钟接管（注入 explorer 的时钟子类化 DLL）
    clock_dll: *mut c_void,
    clock_install: Option<ClockInstallFn>,
    clock_uninstall: Option<ClockUninstallFn>,
    clock_detach: Option<ClockDetachFn>,
    clock_hook: isize,
    last_clock_check: f64,

    /// 上次检查系统深浅色（跟随系统时周期刷新）
    last_theme_check: Option<Instant>,
    /// 「记事」插件实例（启用后才加载 DLL；关闭即卸载）
    events: Option<plugins::Events>,
    /// 日历徽标缓存对应的年月（`view_y, view_m`）
    ev_range: Option<(i32, u32)>,
    /// 记事独立窗口状态与窗口句柄
    ev: EvUi,
    ev_hwnd: *mut c_void,
    ev_dragging: bool,
    ev_drag_cursor: (i32, i32),
    ev_drag_win: (i32, i32),
    ev_tracking: bool,
    /// 记事窗口是否已定位（首次显示居中，之后保留用户拖动后的位置）
    ev_positioned: bool,
    /// 记事窗口当前是否处于置顶（到点弹窗期间临时置顶，弹窗关闭后恢复普通层级）
    ev_topmost: bool,
    /// 到点提醒独立弹窗（自己的小窗口，不弹出记事本窗口）
    pop: EvUi,
    pop_hwnd: *mut c_void,
    pop_showing: bool,
    pop_tracking: bool,
    pop_scale: f32,
    /// 记事窗口所在显示器的缩放（跨屏时可能与主窗口不同）
    ev_scale: f32,
    /// 上次提醒 tick 的本地分钟（避免同一分钟重复调用插件 / 重复整点报时）
    last_tick_min: Option<i64>,
    /// 请求打开自定义提示音文件选择框（在借用释放后的渲染循环里执行模态对话框）
    pending_audio_pick: bool,
    /// 请求打开自定义皮肤图片选择框（同样在渲染循环借用释放后执行）
    pending_skin_pick: bool,
    /// 待延迟重试删除的自定义皮肤图片副本：(路径, 已重试次数)。删除瞬间位图缓存 / 合成器可能仍持有文件句柄
    pending_skin_deletes: Vec<(std::path::PathBuf, u8)>,
    /// 日历悬停气泡缓存对应的日期键
    ev_tip_key: Option<String>,
    /// 正在退出：已还原时钟并卸载钩子，禁止任何再次附着（消息循环收尾还会再跑一帧 render）
    quitting: bool,

    // 自动更新
    update_zip: Option<(String, std::path::PathBuf)>,
    update_started: bool,
    /// 残留「已接管」属性的清理重试次数（先等旧 DLL 自行还原，多次无效后直接清属性）
    stale_detach_tries: u8,
}

impl App {
    fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }

    fn sync_now(&mut self) {
        let n = self.now();
        self.ui.now = n;
        self.ev.now = n;
        self.pop.now = n;
    }

    /// 刷新当前显示月份的日历徽标（插件未加载时清空）；`force` 忽略年月缓存。
    fn ev_refresh_counts(&mut self, force: bool) {
        let Some(ev) = self.events.as_ref() else {
            if !self.ui.ev_counts.is_empty() {
                self.ui.ev_counts.clear();
                self.ui.rebuild();
            }
            self.ev_range = None;
            return;
        };
        let key = (self.ui.view_y, self.ui.view_m);
        if !force && self.ev_range == Some(key) {
            return;
        }
        let first = Date::new(key.0, key.1, 1);
        let start = first.add_days(-(first.weekday_mon0() as i64));
        let end = start.add_days(41);
        let arg = serde_json::json!({
            "from": zhishi_calendar::ui::day_key(start),
            "to": zhishi_calendar::ui::day_key(end),
        });
        let res = ev.call("badge", &arg);
        let mut counts = std::collections::HashMap::new();
        if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
            if let Some(map) = res.get("counts").and_then(|v| v.as_object()) {
                for (k, v) in map {
                    if let Some(n) = v.as_u64() {
                        if n > 0 {
                            counts.insert(k.clone(), n as u32);
                        }
                    }
                }
            }
        }
        if counts != self.ui.ev_counts {
            self.ui.ev_counts = counts;
            self.ui.rebuild();
        }
        self.ev_range = Some(key);
    }

    /// 内部保存配置并同步指纹，避免下一轮每秒检查把自己刚写的文件误判为外部修改而多跑一遍重载。
    fn save_cfg(&mut self) {
        store::save(&self.cfg);
        self.cfg_sig = store::file_sig(&store::config_path());
    }

    /// 自定义文字颜色 / 字号 / 透明度生效后，若主题因 mark_custom 进入了自定义模式，
    /// 把外观模式与明暗基准同步回配置（并更新设置页分段选中态）。
    fn sync_custom_mode(&mut self) {
        if theme::custom_on() && self.cfg.theme != "custom" {
            let base = theme::custom_base();
            self.cfg.custom_base = Some(theme::theme_pref(base).to_string());
            self.cfg.theme = "custom".into();
            self.ui.theme = theme::APP_CUSTOM;
        }
    }

    /// 把用户选择的皮肤图片复制到数据目录 `skins/` 下并启用 custom 皮肤。
    /// 复制而非引用原图路径，避免用户移动/删除原图或 U 盘拔出后皮肤失效。
    fn apply_skin_image(&mut self, src: &str) -> Result<(), String> {
        let src_p = std::path::Path::new(src);
        let meta = std::fs::metadata(src_p).map_err(|e| format!("无法读取图片：{e}"))?;
        if !meta.is_file() {
            return Err("所选路径不是文件".into());
        }
        if meta.len() > 40 * 1024 * 1024 {
            return Err("图片过大（请选 40MB 以内的图片）".into());
        }
        let ext = src_p
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif" | "tif" | "tiff") {
            return Err("不支持的图片格式（支持 PNG/JPG/BMP/WebP/GIF/TIFF）".into());
        }

        let mut gallery = effective_skin_gallery(&self.cfg);
        if gallery.len() >= theme::MAX_SKIN_IMAGES {
            return Err(format!(
                "最多保存 {} 张自定义背景图，请先删除不用的图片",
                theme::MAX_SKIN_IMAGES
            ));
        }
        let skins_dir = store::dir().join("skins");
        std::fs::create_dir_all(&skins_dir).map_err(|e| format!("无法创建 skins 目录：{e}"))?;
        // 每次上传写入一个独立的新文件名：正在显示旧图时，旧文件可能仍被位图缓存持有句柄，
        // 绝不直接覆盖/重命名它，从而避免“另一个程序正在使用此文件”导致添加失败。
        let keep_name = new_skin_file_name(&ext);
        let tmp_file = skins_dir.join(format!("{keep_name}.part"));
        std::fs::copy(src_p, &tmp_file).map_err(|e| format!("复制图片失败：{e}"))?;
        let dst = skins_dir.join(&keep_name);
        if dst.exists() {
            let _ = std::fs::remove_file(&dst);
        }
        std::fs::rename(&tmp_file, &dst).map_err(|e| format!("保存背景图片失败：{e}"))?;

        let dst_str = dst.to_string_lossy().into_owned();
        gallery.retain(|p| p != &dst);
        gallery.push(dst.clone());
        if gallery.len() > theme::MAX_SKIN_IMAGES {
            gallery.truncate(theme::MAX_SKIN_IMAGES);
        }
        self.cfg.skin_images = gallery
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        self.cfg.skin_file = Some(dst_str);
        self.cfg.skin = "custom".into();
        theme::set_skin_gallery(gallery.clone());
        theme::set_custom_skin_file(Some(dst));
        theme::set_skin("custom");
        self.save_cfg();
        // 清理 skins 目录中未被图库引用的历史残留副本（被占用时忽略失败，不影响新图立即生效）
        let keep_names: Vec<String> = gallery
            .iter()
            .filter_map(|p| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()))
            .collect();
        if let Ok(rd) = std::fs::read_dir(&skins_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                    if is_orphan_skin_copy(name, &keep_names) {
                        let _ = std::fs::remove_file(&p);
                    }
                }
            }
        }
        Ok(())
    }

    /// 启用 / 关闭记事插件：启用时 `LoadLibraryW` 加载 DLL，关闭时立即卸载并释放内存。
    fn ev_set_enabled(&mut self, on: bool) {
        self.cfg.events_enabled = on;
        self.save_cfg();
        if on {
            if self.events.is_none() {
                match plugins::Events::load() {
                    Some(ev) => {
                        self.ui.ev_mem = plugins::mem_label(ev.dll_bytes);
                        self.ui.events_on = true;
                        self.events = Some(ev);
                        self.last_tick_min = None;
                        self.ev_sync_info();
                        self.ev_push_settings();
                    }
                    None => {
                        // DLL 缺失 / ABI 不符 / 数据目录不可写：回退为关闭，避免开关显示与状态不符
                        self.cfg.events_enabled = false;
                        self.save_cfg();
                        self.ui.events_on = false;
                        self.ui.ev_mem = "未加载 · 0 占用".into();
                        self.ui.ev_count = 0;
                        if let Some(st) = &mut self.ui.settings {
                            st.ev_on = false;
                        }
                        self.ev_refresh_counts(true);
                        wake_ui();
                        return;
                    }
                }
            }
            self.ui.events_on = true;
            self.ev_refresh_counts(true);
        } else {
            self.pop_hide();
            self.ev_hide_window();
            self.ev.trigger_close();
            self.ev.items.clear();
            self.ev.count = 0;
            self.ev_tip_key = None;
            self.ui.ev_tip = None;
            self.last_tick_min = None;
            self.events = None;
            self.ui.events_on = false;
            self.ui.ev_mem = "未加载 · 0 占用".into();
            self.ui.ev_count = 0;
            self.ev_refresh_counts(true);
        }
        if let Some(st) = &mut self.ui.settings {
            st.ev_on = self.ui.events_on;
            st.ev_mem = self.ui.ev_mem.clone();
            st.ev_count = self.ui.ev_count;
            st.chime = self.ui.chime.clone();
        }
        wake_ui();
    }

    // ------------------------------------------------------------------
    // 记事插件宿主联动
    // ------------------------------------------------------------------

    /// 从插件 `info` 同步条数（整点报时配置由宿主独立维护，不再从插件读取）。
    fn ev_sync_info(&mut self) {
        let info = match self.events.as_ref() {
            Some(ev) => ev.call("info", &serde_json::json!({})),
            None => return,
        };
        if !info.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
            return;
        }
        let count = info.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        self.ui.ev_count = count;
        // 首次升级迁移：宿主配置尚未记录全天提醒时刻时，沿用旧版存在插件里的值
        if self.cfg.default_time.is_none() {
            if let Some(dt) = info.get("defaultTime").and_then(|v| v.as_str()) {
                if evui::parse_hhmm(dt).is_some() {
                    self.ui.default_time = dt.to_string();
                    self.cfg.default_time = Some(self.ui.default_time.clone());
                    self.save_cfg();
                }
            }
        }
        self.ev.set_info(count, &self.ui.default_time);
        self.ev.default_time = self.ui.default_time.clone();
        if let Some(st) = &mut self.ui.settings {
            st.ev_count = count;
            st.chime = self.ui.chime.clone();
        }
        self.notes_sig = store::file_sig(&store::notes_path());
    }

    /// 把全天提醒时刻同步给插件，并关闭插件内部的整点报时（报时由宿主独立负责，避免双响）。
    fn ev_push_settings(&mut self) {
        if let Some(ev) = self.events.as_ref() {
            let arg = serde_json::json!({
                "chime": {"on": false, "from": 7, "to": 23, "minute": 0, "sound": "chime"},
                "defaultTime": self.ui.default_time,
            });
            let _ = ev.call("chime_set", &arg);
        }
    }

    /// 重新拉取记事列表填进记事窗口（不改变当前模式）。
    fn ev_reload_list(&mut self) {
        let (today, hms) = now_parts();
        self.ev.set_today(today);
        self.ev.hms = hms;
        let (ds, de) = day_bounds_ms(today);
        let res = match self.events.as_ref() {
            Some(ev) => ev.call(
                "list",
                &serde_json::json!({
                    "today": zhishi_calendar::ui::day_key(today),
                    "dayStartMs": ds,
                    "dayEndMs": de,
                }),
            ),
            None => return,
        };
        if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
            self.ev.set_list(&res);
        }
        self.notes_sig = store::file_sig(&store::notes_path());
    }

    /// 记事数据变更后：同步条数、刷新日历徽标、失效悬停气泡并触发重绘。
    fn ev_after_mutation(&mut self) {
        self.ev_sync_info();
        self.ev_refresh_counts(true);
        self.ev_tip_key = None;
        self.ui.ev_tip = None;
        wake_ui();
    }

    /// 首次显示居中定位；`popup=true` 时置顶（到点提醒/整点报时），否则回到普通层级。
    fn ev_show_window(&mut self, popup: bool) {
        let hwnd = self.ev_hwnd;
        if hwnd.is_null() {
            return;
        }
        self.ev_topmost = popup;
        let sc = self.scale;
        let w = dpi_pixels(evui::WIN_W.round() as i32, sc);
        let h = (evui::WIN_H * sc).round() as i32;
        unsafe {
            if !self.ev_positioned {
                let mut rc = WinRect::default();
                SystemParametersInfoW(0x0030 /*SPI_GETWORKAREA*/, 0, &mut rc as *mut WinRect as *mut c_void, 0);
                let x = rc.left + ((rc.right - rc.left - w) / 2).max(0);
                let y = rc.top + ((rc.bottom - rc.top - h) / 2).max(0);
                SetWindowPos(
                    hwnd,
                    if popup { HWND_TOPMOST } else { HWND_NOTOPMOST },
                    x,
                    y,
                    w,
                    h,
                    SWP_SHOWWINDOW,
                );
                self.ev_positioned = true;
            } else {
                SetWindowPos(
                    hwnd,
                    if popup { HWND_TOPMOST } else { HWND_NOTOPMOST },
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
            }
            ShowWindow(hwnd, SW_SHOW);
            // 后台弹出（到点提醒）时直接 SetForegroundWindow 可能被系统拒绝：临时挂接当前前台线程的输入队列
            let fg = GetForegroundWindow();
            let my_tid = GetCurrentThreadId();
            let fg_tid = if fg.is_null() { 0 } else { GetWindowThreadProcessId(fg, std::ptr::null_mut()) };
            let attached = fg_tid != 0 && fg_tid != my_tid && AttachThreadInput(my_tid, fg_tid, 1) != 0;
            SetForegroundWindow(hwnd);
            if attached {
                AttachThreadInput(my_tid, fg_tid, 0);
            }
        }
        wake_ui();
    }

    fn ev_hide_window(&mut self) {
        let hwnd = self.ev_hwnd;
        if !hwnd.is_null() {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
        }
        if self.ev_dragging {
            unsafe { ReleaseCapture() };
        }
        self.ev_topmost = false;
        self.ev_dragging = false;
        self.ev_tracking = false;
        self.ev.pointer_leave();
        self.ev.down = None;
    }

    /// 打开记事窗口：`kind=Some` 新建指定类型（`date` 为预填日期），否则打开列表。
    fn open_events(&mut self, kind: Option<&str>, date: Option<Date>) {
        if !self.ui.events_on || self.events.is_none() {
            self.open_settings_features();
            return;
        }
        self.sync_now();
        self.ev_sync_info();
        self.ev_reload_list();
        match kind {
            Some(k) => self.ev.open_new(k, date),
            None => self.ev.open_list(),
        }
        self.ev_show_window(false);
    }

    /// 打开设置并切到「功能」页（启用插件 / 记事插件设置入口）。
    fn open_settings_features(&mut self) {
        self.sync_now();
        self.show_panel();
        self.ui.open_settings();
        if let Some(st) = &mut self.ui.settings {
            st.tab = StTab::Features;
            st.scroll = 0.0;
        }
        wake_ui();
    }

    /// 每分钟一次：宿主整点报时（独立于记事插件）+ 插件到点提醒，合并弹窗/响铃/系统通知。
    fn ev_tick(&mut self) {
        let (today, hms) = now_parts();
        let stamp = zhishi_calendar::calendar::days_from_civil(today.y, today.m, today.d) * 1440
            + (hms.0 as i64) * 60
            + hms.1 as i64;
        if self.last_tick_min == Some(stamp) {
            return;
        }
        self.last_tick_min = Some(stamp);

        // 整点报时：宿主独立调度（记事插件关闭时也生效）
        let chime_cfg = self.ui.chime.clone();
        let chime = chime_cfg.on
            && hms.0 <= 23
            && hms.0 >= chime_cfg.from.min(23)
            && hms.0 <= chime_cfg.to.min(23)
            && hms.1 == chime_cfg.minute.min(59);

        let mut items: Vec<evui::PopupItem> = Vec::new();
        if self.ui.events_on {
            let res = match self.events.as_ref() {
                Some(ev) => Some(ev.call(
                    "tick",
                    &serde_json::json!({
                        "date": zhishi_calendar::ui::day_key(today),
                        "h": hms.0,
                        "m": hms.1,
                    }),
                )),
                None => None,
            };
            if let Some(res) = res {
                if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                    let due: Vec<serde_json::Value> = res
                        .get("due")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();
                    let s = |v: &serde_json::Value, k: &str| -> String {
                        v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
                    };
                    for d in &due {
                        let sound = d.get("sound").and_then(|v| v.as_bool()).unwrap_or(false);
                        items.push(evui::PopupItem {
                            event_id: s(d, "eventId"),
                            day: s(d, "day"),
                            key: s(d, "key"),
                            title: s(d, "title"),
                            kind: {
                                let k = s(d, "type");
                                if k.is_empty() { "remind".to_string() } else { k }
                            },
                            time: s(d, "time"),
                            sound,
                            from_snooze: d.get("fromSnooze").and_then(|v| v.as_bool()).unwrap_or(false),
                        });
                    }
                }
            }
        }
        if items.is_empty() && !chime {
            return;
        }
        let ring = chime || items.iter().any(|i| i.sound);
        let chime_sound = chime_cfg.sound.clone();

        // Windows 系统通知（与提醒弹窗、提示音同时发出）
        let note_title = if chime && items.is_empty() {
            "知时日历 · 整点报时".to_string()
        } else {
            "知时日历 · 事项提醒".to_string()
        };
        let mut note_body = if !items.is_empty() {
            if items.len() == 1 {
                let it = &items[0];
                format!(
                    "{}（{}）",
                    it.title,
                    if it.time.is_empty() { "全天".to_string() } else { it.time.clone() }
                )
            } else {
                let names: Vec<String> = items.iter().take(3).map(|i| i.title.clone()).collect();
                let more = if items.len() > 3 {
                    format!(" 等 {} 项", items.len())
                } else {
                    String::new()
                };
                format!("{} 项事项到点提醒：{}{}", items.len(), names.join("、"), more)
            }
        } else {
            format!("现在是 {:02}:{:02} 整点", hms.0, hms.1)
        };
        if chime && !items.is_empty() {
            note_body.push_str(" · 整点报时");
        }
        notify_windows(&note_title, &note_body);

        // 已有未关闭的提醒弹窗：合并展示（旧项在前），避免新到点的事项把未处理的旧提醒顶掉
        if let Some(old) = self.pop.popup.as_ref() {
            let mut merged: Vec<evui::PopupItem> = old.items.clone();
            for it in items {
                if !merged.iter().any(|m| m.key == it.key) {
                    merged.push(it);
                }
            }
            items = merged;
        }

        let now = self.now();
        let popup = evui::Popup {
            items,
            chime,
            chime_sound,
            today,
        };
        // 提醒只弹出自己的小窗口，不打开/拉出记事本窗口
        self.pop.set_today(today);
        self.pop.hms = hms;
        self.pop.now = now;
        self.pop.show_popup(popup, now, true);
        self.pop_show();
        if ring {
            // 与原型一致：事项响铃沿用整点报时设置的音色（含自定义本地音频）
            self.ui.sound_playing = false;
            self.ui.sound_until = 0.0;
            play_audio(&chime_cfg.sound, &chime_cfg.file);
        }
    }

    /// 显示/更新独立提醒弹窗（屏幕工作区居中，置顶且不抢焦点）。
    fn pop_show(&mut self) {
        let hwnd = self.pop_hwnd;
        if hwnd.is_null() || self.pop.popup.is_none() {
            return;
        }
        self.pop_showing = true;
        let sc = unsafe {
            let d = GetDpiForWindow(hwnd);
            if d != 0 { dpi_scale(d) } else { self.scale }
        };
        self.pop_scale = sc;
        let (wl, hl) = self
            .pop
            .popup
            .as_ref()
            .map(EvUi::popup_card_size)
            .unwrap_or((evui::POPUP_W, 186.0));
        let pw = (wl * sc).round().max(1.0) as i32;
        let ph = (hl * sc).round().max(1.0) as i32;
        let mut rc = WinRect::default();
        unsafe {
            SystemParametersInfoW(0x0030 /*SPI_GETWORKAREA*/, 0, &mut rc as *mut WinRect as *mut c_void, 0);
        }
        let (x, y) = popup_origin(&rc, pw, ph);
        unsafe {
            SetWindowPos(hwnd, HWND_TOPMOST, x, y, pw, ph, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        wake_ui();
    }

    /// 隐藏提醒弹窗并清空其状态。
    fn pop_hide(&mut self) {
        let hwnd = self.pop_hwnd;
        if !hwnd.is_null() {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
        }
        self.pop_showing = false;
        self.pop_tracking = false;
        self.pop.popup = None;
        self.pop.pointer_leave();
        self.pop.down = None;
    }

    /// 处理提醒弹窗按钮产生的动作（稍后提醒 / 完成 / 知道了）。
    fn flush_pop_acts(&mut self) {
        let acts = self.pop.take_acts();
        for act in acts {
            match act {
                evui::Act::CloseWindow => self.pop_hide(),
                evui::Act::Snooze { event_id, day, key, sound } => {
                    let (today, hms) = now_parts();
                    let res = match self.events.as_ref() {
                        Some(ev) => ev.call(
                            "snooze",
                            &serde_json::json!({
                                "eventId": event_id,
                                "day": day,
                                "key": key,
                                "sound": sound,
                                "minutes": 10,
                                "now": {
                                    "date": zhishi_calendar::ui::day_key(today),
                                    "h": hms.0,
                                    "m": hms.1,
                                },
                            }),
                        ),
                        None => serde_json::Value::Null,
                    };
                    if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) && self.ev.opened {
                        let now = self.now();
                        self.ev.toast("已稍后提醒：10 分钟后", now);
                    }
                }
                evui::Act::Toggle { id, key, done, title } => {
                    let (today, hms) = now_parts();
                    let now_ms = local_epoch_ms(today, hms.0, hms.1, hms.2);
                    let res = match self.events.as_ref() {
                        Some(ev) => ev.call(
                            "toggle",
                            &serde_json::json!({
                                "id": id,
                                "key": key,
                                "done": done,
                                "nowMs": now_ms,
                            }),
                        ),
                        None => serde_json::Value::Null,
                    };
                    if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                        if self.ev.opened {
                            self.ev_reload_list();
                        }
                        self.ev_after_mutation();
                        if self.ev.opened {
                            let msg = if done {
                                if title.is_empty() {
                                    "已完成".to_string()
                                } else {
                                    format!("已完成「{}」", title)
                                }
                            } else {
                                "已恢复为未完成".to_string()
                            };
                            let now = self.now();
                            self.ev.toast(msg, now);
                        }
                    } else if self.ev.opened {
                        let msg = res
                            .get("error")
                            .and_then(|v| v.as_str())
                            .unwrap_or("操作失败")
                            .to_string();
                        let now = self.now();
                        self.ev.toast(msg, now);
                    }
                }
                _ => {}
            }
        }
        if self.pop.popup.is_none() && self.pop_showing {
            self.pop_hide();
        }
    }

    /// 日历格子悬停气泡：按悬停日期查插件 `day`，填充 `ui.ev_tip`（仅在日期变化时查询）。
    fn ev_sync_tip(&mut self) {
        let want = if self.ui.events_on
            && self.events.is_some()
            && self.ui.settings.is_none()
            && self.ui.wxw.is_none()
        {
            match self.ui.hover {
                Some(Hot::Cell(i)) => self.ui.cells.get(i).map(|c| c.date),
                _ => None,
            }
        } else {
            None
        };
        let key = want.map(zhishi_calendar::ui::day_key);
        if key == self.ev_tip_key {
            return;
        }
        self.ev_tip_key = key.clone();
        self.ui.ev_tip = None;
        let (Some(key), Some(date)) = (key, want) else { return };
        let res = match self.events.as_ref() {
            Some(ev) => ev.call("day", &serde_json::json!({ "date": key })),
            None => return,
        };
        if !res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
            return;
        }
        let open_count = res.get("openCount").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let done_count = res.get("doneCount").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        if open_count == 0 {
            return;
        }
        let mut items = Vec::new();
        if let Some(arr) = res.get("open").and_then(|v| v.as_array()) {
            for v in arr {
                items.push((
                    v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    v.get("type").and_then(|x| x.as_str()).unwrap_or("todo").to_string(),
                    v.get("time").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                ));
            }
        }
        self.ui.ev_tip = Some(EvTip {
            date,
            open_count,
            done_count,
            items,
        });
    }

    /// 处理记事窗口交互产生的动作。
    fn flush_ev_acts(&mut self) {
        let acts = self.ev.take_acts();
        for act in acts {
            match act {
                evui::Act::CloseWindow => self.ev_hide_window(),
                evui::Act::RequestList => self.ev_reload_list(),
                evui::Act::LoadEdit(id) => {
                    let res = match self.events.as_ref() {
                        Some(ev) => ev.call("get", &serde_json::json!({ "id": id })),
                        None => serde_json::Value::Null,
                    };
                    if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                        if let Some(evv) = res.get("event") {
                            self.ev.open_edit(evv);
                        }
                    } else {
                        let msg = res
                            .get("error")
                            .and_then(|v| v.as_str())
                            .unwrap_or("打开失败")
                            .to_string();
                        let now = self.now();
                        self.ev.toast(msg, now);
                    }
                }
                evui::Act::Save(draft) => {
                    let added = draft.id.is_none();
                    let res = match self.events.as_ref() {
                        Some(ev) => ev.call("save", &serde_json::json!({ "event": draft.to_json() })),
                        None => serde_json::Value::Null,
                    };
                    if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                        self.ev.mode = evui::Mode::List;
                        self.ev.draft = None;
                        self.ev.focus = evui::Focus::None;
                        self.ev_reload_list();
                        self.ev_after_mutation();
                        let now = self.now();
                        self.ev.toast(if added { "已添加记事" } else { "已保存" }, now);
                    } else {
                        let msg = res
                            .get("error")
                            .and_then(|v| v.as_str())
                            .unwrap_or("保存失败")
                            .to_string();
                        let now = self.now();
                        self.ev.toast(msg, now);
                    }
                }
                evui::Act::Delete(id) => {
                    let res = match self.events.as_ref() {
                        Some(ev) => ev.call("delete", &serde_json::json!({ "id": id })),
                        None => serde_json::Value::Null,
                    };
                    if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                        self.ev_reload_list();
                        self.ev_after_mutation();
                        let now = self.now();
                        self.ev.toast("已删除", now);
                    } else {
                        let msg = res
                            .get("error")
                            .and_then(|v| v.as_str())
                            .unwrap_or("删除失败")
                            .to_string();
                        let now = self.now();
                        self.ev.toast(msg, now);
                    }
                }
                evui::Act::Toggle { id, key, done, title } => {
                    let (today, hms) = now_parts();
                    let now_ms = local_epoch_ms(today, hms.0, hms.1, hms.2);
                    let res = match self.events.as_ref() {
                        Some(ev) => ev.call(
                            "toggle",
                            &serde_json::json!({
                                "id": id,
                                "key": key,
                                "done": done,
                                "nowMs": now_ms,
                            }),
                        ),
                        None => serde_json::Value::Null,
                    };
                    if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                        self.ev_reload_list();
                        self.ev_after_mutation();
                        let msg = if done {
                            if title.is_empty() {
                                "已完成".to_string()
                            } else {
                                format!("已完成「{}」", title)
                            }
                        } else {
                            "已恢复为未完成".to_string()
                        };
                        let now = self.now();
                        self.ev.toast(msg, now);
                    } else {
                        let msg = res
                            .get("error")
                            .and_then(|v| v.as_str())
                            .unwrap_or("操作失败")
                            .to_string();
                        let now = self.now();
                        self.ev.toast(msg, now);
                    }
                }
                evui::Act::Snooze {
                    event_id,
                    day,
                    key,
                    sound,
                } => {
                    let (today, hms) = now_parts();
                    let res = match self.events.as_ref() {
                        Some(ev) => ev.call(
                            "snooze",
                            &serde_json::json!({
                                "eventId": event_id,
                                "day": day,
                                "key": key,
                                "sound": sound,
                                "minutes": 10,
                                "now": {
                                    "date": zhishi_calendar::ui::day_key(today),
                                    "h": hms.0,
                                    "m": hms.1,
                                },
                            }),
                        ),
                        None => serde_json::Value::Null,
                    };
                    if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                        let now = self.now();
                        self.ev.toast("已稍后提醒：10 分钟后", now);
                    }
                }
                evui::Act::PlaySound(sound) => {
                    let file = self.ui.chime.file.clone();
                    self.ui.sound_playing = false;
                    self.ui.sound_until = 0.0;
                    play_audio(&sound, &file);
                }
            }
        }
    }

    /// 指定布局偏好（0=自动 1=竖版 2=左右）下实际是否使用左右布局。
    fn landscape_for(&self, layout: u8) -> bool {
        match layout {
            1 => false,
            2 => true,
            _ => work_area_h_logical(self.scale) < H as f32 + 24.0,
        }
    }

    fn cursor(&self) -> *mut c_void {
        unsafe {
            if self.dragging {
                return LoadCursorW(std::ptr::null_mut(), IDC_SIZEALL);
            }
            let c = match self.ui.hover {
                Some(Hot::Titlebar) => LoadCursorW(std::ptr::null_mut(), IDC_SIZEALL),
                Some(Hot::StInput) => LoadCursorW(std::ptr::null_mut(), IDC_IBEAM),
                Some(
                    Hot::SettingsBtn
                    | Hot::SkinBtn
                    | Hot::CloseBtn
                    | Hot::EventsBtn
                    | Hot::StEvSw
                    | Hot::StChimeSw
                    | Hot::StChimeFrom
                    | Hot::StChimeTo
                    | Hot::StChimeSound(_)
                    | Hot::StChimeCustom(_)
                    | Hot::StChimeCustomDel(_)
                    | Hot::StChimeTest
                    | Hot::StChimeFile
                    | Hot::StDataDir
                    | Hot::StSkills
                    | Hot::TrayIcon
                    | Hot::Glass
                    | Hot::StReloadCfg
                    | Hot::StReloadNotes
                    | Hot::StPickMask
                    | Hot::StPickVal(_)
                    | Hot::StDelCancel
                    | Hot::StDelOk
                    | Hot::WxTrigger
                    | Hot::YearBtn
                    | Hot::MonthBtn
                    | Hot::PrevBtn
                    | Hot::TodayBtn
                    | Hot::NextBtn
                    | Hot::Cell(_)
                    | Hot::PickerNav(_)
                    | Hot::PickerCell(_)
                    | Hot::StClose
                    | Hot::StTab(_)
                    | Hot::Opt(_)
                    | Hot::StChip(_)
                    | Hot::SgItem(_)
                    | Hot::AutoStart
                    | Hot::Theme(_)
                    | Hot::Layout(_)
                    | Hot::StAccent(_)
                    | Hot::StColorChip(_)
                    | Hot::StSkinPick(_)
                    | Hot::StSkinUpload
                    | Hot::StSkinDelete(_)
                    | Hot::StStyleSlider(_)
                    | Hot::CpPanel
                    | Hot::CpSv
                    | Hot::CpHue
                    | Hot::CpAlpha
                    | Hot::CpHex
                    | Hot::CpAlphaInput
                    | Hot::CpReset
                    | Hot::CpDone
                    | Hot::Help
                    | Hot::RepoLink
                    | Hot::UpdateAction
                    | Hot::WxwLoc
                    | Hot::WxwClose
                    | Hot::WxwRefresh
                    | Hot::WxwTab(_),
                ) => LoadCursorW(std::ptr::null_mut(), IDC_HAND),
                _ => LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            };
            c
        }
    }

    fn request_wx(&mut self, city: api::City) {
        self.seq_wx += 1;
        let seq = self.seq_wx;
        let tx = self.tx.clone();
        let c2 = city.clone();
        // 同城刷新保留旧数据；换城或首次进入 Loading 态
        let same = match &self.ui.wx {
            WxView::Ok(w) => w.city == city.name,
            WxView::Loading { city: c } => *c == city.name,
            _ => false,
        };
        if !same {
            // 有本地缓存先展示缓存（秒开/离线可用），后台请求成功后替换
            match api::cached_weather(&city) {
                Some(w) => self.ui.wx = WxView::Ok(w),
                None => {
                    self.ui.wx = WxView::Loading {
                        city: city.name.clone(),
                    }
                }
            }
        }
        self.ui.city_name = city.name.clone();
        self.city = city.clone();
        self.wx_loading = true;
        let spawn = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || {
                let res = api::fetch_weather(&c2);
                let _ = tx.send(NetMsg::Wx { seq, city: c2, res });
                wake_ui();
            });
        let _ = spawn;
    }

    fn request_locate(&mut self) {
        self.seq_wx += 1; // 作废进行中的天气请求
        self.seq_geo += 1;
        let seq = self.seq_geo;
        let tx = self.tx.clone();
        self.ui.wx = WxView::Loading {
            city: "定位中…".into(),
        };
        self.ui.city_name = "定位中…".into();
        self.wx_loading = true;
        let spawn = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || {
                let res = api::geolocate();
                let _ = tx.send(NetMsg::Located { seq, res });
                wake_ui();
            });
        let _ = spawn;
    }

    fn request_search(&mut self, q: String) {
        self.seq_search += 1;
        let seq = self.seq_search;
        let tx = self.tx.clone();
        let q2 = q.clone();
        let spawn = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || {
                let res = api::search_cities(&q2);
                let _ = tx.send(NetMsg::Search { seq, q: q2, res });
                wake_ui();
            });
        let _ = spawn;
    }

    fn drain_net(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                NetMsg::Wx { seq, city, res } => {
                    if seq != self.seq_wx {
                        continue;
                    }
                    self.wx_loading = false;
                    self.last_fetch = Some(Instant::now());
                    match res {
                        Ok(w) => {
                            self.ui.wx = WxView::Ok(w);
                            self.ui.geo_failed = false;
                            if let Some(st) = &mut self.ui.settings {
                                st.geo_failed = false;
                            }
                        }
                        Err(msg) => {
                            let keep_stale = matches!(&self.ui.wx, WxView::Ok(w) if w.city == city.name);
                            if keep_stale {
                                if let WxView::Ok(w) = &mut self.ui.wx {
                                    w.stale = true;
                                }
                            } else {
                                self.ui.wx = WxView::Error {
                                    city: city.name.clone(),
                                    msg,
                                };
                            }
                        }
                    }
                }
                NetMsg::Search { seq, q, res } => {
                    if seq != self.seq_search {
                        continue;
                    }
                    if let Some(st) = &mut self.ui.settings {
                        if st.query.trim() == q {
                            st.suggest = Some(res.unwrap_or_default());
                        }
                    }
                }
                NetMsg::Located { seq, res } => {
                    if seq != self.seq_geo {
                        continue;
                    }
                    match res {
                        Ok(c) => {
                            self.ui.geo_failed = false;
                            if let Some(st) = &mut self.ui.settings {
                                st.geo_failed = false;
                                st.city_name = c.name.clone();
                            }
                            self.request_wx(c);
                        }
                        Err(_) => {
                            self.ui.geo_failed = true;
                            if let Some(st) = &mut self.ui.settings {
                                st.geo_failed = true;
                            }
                            let c = api::default_city();
                            if let Some(st) = &mut self.ui.settings {
                                st.city_name = c.name.clone();
                            }
                            self.request_wx(c);
                        }
                    }
                }
                NetMsg::Holiday(res) => {
                    if let Ok(d) = res {
                        holiday::store_online(&d);
                        self.ui.rebuild();
                    }
                }
                NetMsg::Update(ev) => match ev {
                    UpdateEvent::Checking => {
                        self.ui.update = UpdateUi::Checking;
                    }
                    UpdateEvent::UpToDate => {
                        self.ui.update = UpdateUi::UpToDate;
                        self.update_zip = None;
                    }
                    UpdateEvent::Downloading { version } => {
                        self.ui.update = UpdateUi::Downloading { version };
                    }
                    UpdateEvent::Ready { version, notes_url, zip_path } => {
                        self.ui.update = UpdateUi::Ready { version: version.clone(), notes_url };
                        self.update_zip = Some((version, zip_path));
                    }
                    UpdateEvent::Failed { msg } => {
                        self.ui.update = UpdateUi::Failed { msg };
                    }
                },
            }
        }
    }

    /// 在线拉取一次节假日数据（本地无缓存或未覆盖下一年时；失败静默回退内置数据）。
    fn request_holiday_check(&mut self) {
        let tx = self.tx.clone();
        holiday::spawn_fetch(move |res| {
            let _ = tx.send(NetMsg::Holiday(res));
            wake_ui();
        });
    }

    /// 启动后后台检查更新（商店版不检查，由商店负责更新）。
    fn request_update_check(&mut self) {
        if cfg!(feature = "store") {
            return;
        }
        if self.update_started && matches!(self.ui.update, UpdateUi::Checking | UpdateUi::Downloading { .. } | UpdateUi::Ready { .. }) {
            return;
        }
        self.update_started = true;
        self.ui.update = UpdateUi::Checking;
        let tx = self.tx.clone();
        update::spawn_update_check(move |ev| {
            let _ = tx.send(NetMsg::Update(ev));
            wake_ui();
        });
    }

    /// 点击「立即更新」：把当前 exe 复制为更新助手，助手等待本进程退出后替换文件并重启。
    fn apply_update(&mut self) {
        let Some((_, zip)) = self.update_zip.clone() else {
            self.request_update_check();
            return;
        };
        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(_) => {
                self.ui.update = UpdateUi::Failed { msg: "无法定位程序路径".into() };
                return;
            }
        };
        let Some(target) = exe.parent() else {
            return;
        };
        let dir = update::update_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            self.ui.update = UpdateUi::Failed { msg: "无法创建更新目录".into() };
            return;
        }
        let helper = dir.join("zhishi-updater.exe");
        if std::fs::copy(&exe, &helper).is_err() {
            self.ui.update = UpdateUi::Failed { msg: "无法准备更新程序".into() };
            return;
        }
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new(&helper);
        cmd.arg("--apply-update")
            .arg(&zip)
            .arg(target)
            .arg(std::process::id().to_string())
            .creation_flags(0x0800_0000 /*CREATE_NO_WINDOW*/);
        match cmd.spawn() {
            Ok(_) => {
                // 助手已启动：正常退出（恢复任务栏时钟、卸载钩子），由助手替换文件并重新拉起
                self.stop_clock();
                remove_tray_icon(self.hwnd);
                windows_window::quit();
                unsafe { DestroyWindow(self.hwnd) };
            }
            Err(_) => {
                self.ui.update = UpdateUi::Failed { msg: "无法启动更新程序".into() };
            }
        }
    }

    /// 显示面板：贴在主屏工作区右下角（任务栏上方）。
    fn show_panel(&mut self) {
        let mut rc = WinRect::default();
        unsafe { SystemParametersInfoW(0x0030 /*SPI_GETWORKAREA*/, 0, &mut rc as *mut WinRect as *mut c_void, 0) };
        let px_w = dpi_pixels(self.panel_w.round() as i32, self.scale);
        let px_h = (self.panel_h * self.scale).round() as i32;
        let margin = (8.0 * self.scale).round() as i32;
        let x = (rc.right - px_w - margin).max(rc.left);
        let y = (rc.bottom - px_h - margin).max(rc.top);
        unsafe {
            // 后台弹出时直接 SetForegroundWindow 可能被系统拒绝：临时挂接当前前台线程的输入队列
            let fg = GetForegroundWindow();
            let my_tid = GetCurrentThreadId();
            let fg_tid = if fg.is_null() { 0 } else { GetWindowThreadProcessId(fg, std::ptr::null_mut()) };
            let attached = fg_tid != 0 && fg_tid != my_tid && AttachThreadInput(my_tid, fg_tid, 1) != 0;
            SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, px_w, px_h, 0x0040 /*SWP_SHOWWINDOW*/);
            ShowWindow(self.hwnd, SW_SHOW);
            SetForegroundWindow(self.hwnd);
            if attached {
                AttachThreadInput(my_tid, fg_tid, 0);
            }
            // 守卫定时器：在面板外按下鼠标即自动收起（不依赖窗口激活状态）
            SetTimer(self.hwnd, 2, 60, std::ptr::null_mut());
        }
        self.visible = true;
        self.was_active = true;
    }

    fn hide_panel(&mut self) {
        unsafe {
            KillTimer(self.hwnd, 2);
            ShowWindow(self.hwnd, SW_HIDE);
        }
        self.visible = false;
        self.was_active = false;
        self.last_hide = Some(Instant::now());
        self.ui.pointer_leave();
        self.ui.hover = None;
    }

    /// 把外部修改后的配置应用到运行态（只处理发生变化的字段）。
    fn apply_cfg(&mut self, new: store::SavedConfig) {
        let mut new = new;
        // 兼容旧字段：外部只改 `skin_level`（0..4 档位）而没改 `skin_level_pct` 时，以档位为准折算百分比
        // （深合并会把内存里旧的 `skin_level_pct` 带进来，不这样处理旧字段修改会失效）
        if new.skin_level != self.cfg.skin_level && new.skin_level_pct == self.cfg.skin_level_pct {
            if let Some(lv) = new.skin_level {
                new.skin_level_pct = Some(lv.min(4) * 25);
            }
        }
        normalize_cfg_skin(&mut new);
        // 外部只改自定义样式项（文字色 / 字号 / 页面透明度 / 卡片透明度）而没显式改 theme 时，
        // 自动进入「自定义」外观模式并沿用当前明暗基准（与界面里改动自定义项的行为一致）
        let style_changed = self.cfg.style_colors != new.style_colors
            || self.cfg.style_text_size != new.style_text_size
            || self.cfg.style_bg_alpha != new.style_bg_alpha
            || self.cfg.style_card_alpha != new.style_card_alpha;
        let auto_custom = style_changed && self.cfg.theme == new.theme && new.theme != "custom";
        if auto_custom {
            let base = match new.theme.as_str() {
                "light" => "light",
                "dark" => "dark",
                _ => "system",
            };
            new.theme = "custom".into();
            new.custom_base = Some(base.into());
        }
        let old = std::mem::replace(&mut self.cfg, new.clone());
        let mut changed = false;

        // 外观模式（自动 / 浅色 / 深色 / 自定义 + 自定义明暗基准）
        if old.theme != new.theme || old.custom_base != new.custom_base {
            let mode = theme::theme_index(&new.theme);
            let base = theme::theme_index(new.custom_base.as_deref().unwrap_or("system"));
            theme::apply_appearance(mode, base);
            self.ui.theme = mode;
            changed = true;
        }

        // 预设颜色 / 自定义文字角色颜色（与外观模式独立）
        if old.accent_preset != new.accent_preset || old.style_colors != new.style_colors {
            sync_style_globals(&new);
            changed = true;
        }

        // 皮肤（自定义背景图开关 / 图片路径 / 浓度 / 图库列表）
        if old.skin != new.skin
            || old.skin_file != new.skin_file
            || old.skin_level != new.skin_level
            || old.skin_level_pct != new.skin_level_pct
            || old.skin_images != new.skin_images
        {
            sync_skin_globals(&new);
            changed = true;
        }

        // 自定义样式：文字大小 / 页面透明度 / 卡片透明度
        if old.style_text_size != new.style_text_size
            || old.style_bg_alpha != new.style_bg_alpha
            || old.style_card_alpha != new.style_card_alpha
        {
            sync_style_globals(&new);
            changed = true;
        }

        // 布局
        if old.layout != new.layout {
            self.ui.layout = store::layout_index(&new.layout);
            let land = self.landscape_for(self.ui.layout);
            if self.ui.landscape != land {
                self.ui.landscape = land;
                self.ui.pointer_leave();
                self.ui.hover = None;
            }
            if let Some(st) = &mut self.ui.settings {
                st.scroll = 0.0;
            }
            changed = true;
        }

        // 开机自启
        if old.auto_start != new.auto_start {
            let on = new.auto_start.unwrap_or(true);
            self.ui.auto_start = on;
            if let Some(st) = &mut self.ui.settings {
                st.auto_start = on;
            }
            if std::env::var_os("ZHISHI_DATA").is_none() {
                store::set_auto_start(on);
            }
            changed = true;
        }

        // 天气位置
        let city_key = |c: &Option<api::City>| c.as_ref().map(|c| (c.name.clone(), c.lat, c.lon));
        if old.mode != new.mode || city_key(&old.city) != city_key(&new.city) {
            if new.is_city() {
                let c = new.city.clone().unwrap_or_else(api::default_city);
                self.ui.wx_mode = WxMode::City;
                self.ui.city_name = c.name.clone();
                if let Some(st) = &mut self.ui.settings {
                    st.mode = WxMode::City;
                    st.city_name = c.name.clone();
                }
                if !self.mock_mode {
                    self.request_wx(c);
                }
            } else {
                self.ui.wx_mode = WxMode::Auto;
                if let Some(st) = &mut self.ui.settings {
                    st.mode = WxMode::Auto;
                }
                if !self.mock_mode {
                    self.request_locate();
                }
            }
            changed = true;
        }

        // 记事插件开关
        if old.events_enabled != new.events_enabled {
            self.ev_set_enabled(new.events_enabled);
            changed = true;
        }

        // 整点报时 / 全天默认提醒时刻
        let chime_key = |c: &evui::ChimeCfg| serde_json::to_value(c).ok();
        if chime_key(&old.chime) != chime_key(&new.chime) || old.default_time != new.default_time {
            if !new.chime.on && self.ui.sound_playing {
                stop_bg_audio();
                self.ui.sound_playing = false;
                self.ui.sound_until = 0.0;
            }
            self.ui.chime = new.chime.clone();
            self.ui.default_time = new
                .default_time
                .clone()
                .unwrap_or_else(|| "09:00".into());
            self.ev_push_settings();
            self.ev.set_info(self.ui.ev_count, &self.ui.default_time);
            self.ev.default_time = self.ui.default_time.clone();
            if let Some(st) = &mut self.ui.settings {
                st.chime = self.ui.chime.clone();
            }
            self.ev_tip_key = None;
            changed = true;
        }

        // 系统托盘图标显隐
        if old.tray_icon.unwrap_or(true) != new.tray_icon.unwrap_or(true) {
            let on = new.tray_icon.unwrap_or(true);
            self.ui.tray_icon = on;
            self.set_tray_icon_visible(on);
            if let Some(st) = &mut self.ui.settings {
                st.tray_icon = on;
            }
            changed = true;
        }

        // 液态玻璃特效开关（全局同步：主面板 / 设置 / 记事窗口 / 提醒弹窗）
        if old.glass != new.glass {
            self.ui.glass = new.glass;
            zhishi_calendar::ui::set_glass_enabled(new.glass);
            if let Some(st) = &mut self.ui.settings {
                st.glass = new.glass;
            }
            changed = true;
        }

        if changed {
            wake_ui();
        }
        // 自动进入自定义模式时把 theme / custom_base 写回磁盘，保证 AI 下次读取到一致状态
        if auto_custom {
            self.save_cfg();
        }
    }

    /// 立即添加或移除系统托盘图标。
    fn set_tray_icon_visible(&mut self, on: bool) {
        if on {
            add_tray_icon(self.hwnd);
        } else {
            remove_tray_icon(self.hwnd);
        }
    }

    /// 重载磁盘外部文件：`do_cfg` 重读系统配置 `config.json`，`do_notes` 重读待办数据 `notes.json`。
    fn reload_external(&mut self, do_cfg: bool, do_notes: bool) {
        if do_cfg {
            self.cfg_sig = store::file_sig(&store::config_path());
            if let Ok(new_cfg) = store::load_merge(&self.cfg) {
                self.apply_cfg(new_cfg);
            }
            if let Some(st) = &mut self.ui.settings {
                st.auto_start = self.ui.auto_start;
                st.tray_icon = self.ui.tray_icon;
                st.glass = self.ui.glass;
                st.ev_on = self.ui.events_on;
                st.chime = self.ui.chime.clone();
            }
        }
        if do_notes {
            self.notes_sig = store::file_sig(&store::notes_path());
            if self.events.is_some() {
                self.ev_sync_info();
                self.ev_reload_list();
                self.ev_refresh_counts(true);
            }
            self.ev_tip_key = None;
            self.ui.ev_tip = None;
        }
        wake_ui();
    }

    /// 用资源管理器打开数据目录（配置 / 记事数据 / skills 所在位置）。
    fn open_data_dir(&mut self) {
        let d = store::dir();
        let _ = std::fs::create_dir_all(&d);
        let op = wide16("open");
        let path = wide16(&d.display().to_string());
        unsafe {
            ShellExecuteW(
                self.hwnd,
                op.as_ptr(),
                path.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            );
        }
    }

    /// 在资源管理器中定位 AI 技能说明（`<程序目录>\skills\zhishi-calendar\SKILL.md`，其次数据目录），
    /// 缺失时打开数据目录。
    fn open_skills(&mut self) {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(store::dir);
        let mut skill = exe_dir
            .join("skills")
            .join("zhishi-calendar")
            .join("SKILL.md");
        if !skill.is_file() {
            skill = store::dir()
                .join("skills")
                .join("zhishi-calendar")
                .join("SKILL.md");
        }
        if !skill.is_file() {
            self.open_data_dir();
            return;
        }
        let op = wide16("open");
        let exe = wide16("explorer.exe");
        let arg = wide16(&format!("/select,\"{}\"", skill.display()));
        unsafe {
            ShellExecuteW(
                self.hwnd,
                op.as_ptr(),
                exe.as_ptr(),
                arg.as_ptr(),
                std::ptr::null(),
                1,
            );
        }
    }

    fn flush_acts(&mut self) {
        let acts = self.ui.take_acts();
        for a in acts {
            match a {
                Act::CloseWindow => {
                    self.hide_panel();
                }
                Act::Refresh => {
                    let city = self.city.clone();
                    self.request_wx(city);
                }
                Act::Locate => self.request_locate(),
                Act::SetModeCity => {
                    let c = self.cfg.city.clone().unwrap_or_else(api::default_city);
                    if let Some(st) = &mut self.ui.settings {
                        st.city_name = c.name.clone();
                    }
                    self.request_wx(c);
                }
                Act::PickChip(i) => {
                    if let Some(c) = api::quick_city(i) {
                        self.cfg.mode = "city".into();
                        self.cfg.city = Some(c.clone());
                        self.save_cfg();
                        self.ui.wx_mode = WxMode::City;
                        self.request_wx(c);
                    }
                }
                Act::PickSuggest { name, lat, lon } => {
                    let c = api::City {
                        name,
                        lat,
                        lon,
                        geo: false,
                    };
                    self.cfg.mode = "city".into();
                    self.cfg.city = Some(c.clone());
                    self.save_cfg();
                    self.ui.wx_mode = WxMode::City;
                    self.request_wx(c);
                }
                Act::SearchCity(q) => self.request_search(q),
                Act::OpenRepo => {
                    let op = wide16("open");
                    let url = wide16(zhishi_calendar::REPO_URL);
                    unsafe {
                        ShellExecuteW(
                            self.hwnd,
                            op.as_ptr(),
                            url.as_ptr(),
                            std::ptr::null(),
                            std::ptr::null(),
                            1, // SW_SHOWNORMAL
                        );
                    }
                }
                Act::OpenDataDir => self.open_data_dir(),
                Act::OpenSkills => self.open_skills(),
                Act::SetTrayIcon(v) => {
                    self.cfg.tray_icon = Some(v);
                    self.save_cfg();
                    self.ui.tray_icon = v;
                    self.set_tray_icon_visible(v);
                    if let Some(st) = &mut self.ui.settings {
                        st.tray_icon = v;
                    }
                }
                Act::SetGlass(v) => {
                    self.cfg.glass = v;
                    self.save_cfg();
                    self.ui.glass = v;
                    zhishi_calendar::ui::set_glass_enabled(v);
                    if let Some(st) = &mut self.ui.settings {
                        st.glass = v;
                    }
                    wake_ui();
                }
                Act::ReloadCfg => self.reload_external(true, false),
                Act::ReloadNotes => self.reload_external(false, true),
                Act::SetAutoStart(v) => {
                    self.cfg.auto_start = Some(v);
                    self.save_cfg();
                    store::set_auto_start(v);
                }
                Act::SetTheme(i) => {
                    let i = i.min(theme::APP_CUSTOM);
                    let base = if i == theme::APP_CUSTOM {
                        if self.cfg.theme == "custom" {
                            theme::theme_index(self.cfg.custom_base.as_deref().unwrap_or("system"))
                        } else {
                            theme::theme_index(&self.cfg.theme)
                        }
                    } else {
                        i
                    };
                    if i == theme::APP_CUSTOM {
                        // 进入自定义：沿用切换前的明暗基准（自动→跟随系统 / 浅色 / 深色）
                        self.cfg.custom_base = Some(theme::theme_pref(base).to_string());
                    }
                    self.cfg.theme = theme::theme_pref(i).to_string();
                    theme::apply_appearance(i, base);
                    self.ui.theme = i;
                    self.save_cfg();
                    wake_ui();
                }
                Act::SetLayout(i) => {
                    self.cfg.layout = store::layout_pref(i).to_string();
                    self.save_cfg();
                    self.ui.layout = i;
                    // 立即生效：按新布局重算横/竖版并重置设置滚动
                    let land = self.landscape_for(i);
                    if self.ui.landscape != land {
                        self.ui.landscape = land;
                        self.ui.pointer_leave();
                    }
                    if let Some(st) = &mut self.ui.settings {
                        st.scroll = 0.0;
                    }
                    wake_ui();
                }
                Act::UpdateAction => {
                    if matches!(self.ui.update, UpdateUi::Ready { .. }) && self.update_zip.is_some() {
                        self.apply_update();
                    } else {
                        self.update_started = false;
                        self.request_update_check();
                    }
                }
                Act::SetEventsEnabled(v) => self.ev_set_enabled(v),
                Act::OpenEvents => self.open_events(None, None),
                Act::ChimeSet => {
                    if !self.ui.chime.on && self.ui.sound_playing {
                        stop_bg_audio();
                        self.ui.sound_playing = false;
                        self.ui.sound_until = 0.0;
                    }
                    self.cfg.chime = self.ui.chime.clone();
                    self.cfg.default_time = Some(self.ui.default_time.clone());
                    self.save_cfg();
                    self.ev_push_settings();
                    self.ev.set_info(self.ui.ev_count, &self.ui.default_time);
                    self.ev.default_time = self.ui.default_time.clone();
                    if let Some(st) = &mut self.ui.settings {
                        st.chime = self.ui.chime.clone();
                    }
                    self.ev_tip_key = None;
                    wake_ui();
                }
                Act::ChimeTest(sound) => {
                    if self.ui.sound_playing {
                        // 播放中再次点击：停止试听，按钮恢复为「试听」
                        stop_bg_audio();
                        self.ui.sound_playing = false;
                        self.ui.sound_until = 0.0;
                    } else {
                        let file = if sound == "custom" {
                            self.ui.chime.file.clone()
                        } else {
                            String::new()
                        };
                        // 时长封顶 30 分钟，避免异常元数据导致按钮长期停在「停止」
                        let ms = play_audio(&sound, &file).min(30 * 60 * 1000);
                        let now = self.now();
                        self.ui.sound_playing = true;
                        self.ui.sound_until = now + ms as f64 / 1000.0 + 0.06;
                    }
                    wake_ui();
                }
                Act::StopAudio => {
                    if self.ui.sound_playing {
                        stop_bg_audio();
                        self.ui.sound_playing = false;
                        self.ui.sound_until = 0.0;
                        wake_ui();
                    }
                }
                Act::ChimePickFile => {
                    self.pending_audio_pick = true;
                }
                Act::SetAccentPreset(i) => {
                    let idx = (i as usize).min(theme::SKIN_PRESETS.len() - 1);
                    let id = theme::SKIN_PRESETS[idx].0;
                    self.cfg.accent_preset = Some(id.to_string());
                    // 选择预设颜色会清除自定义「强调文字」覆盖（不改外观模式）
                    self.cfg.style_colors.remove(theme::ROLE_IDS[theme::ROLE_ACCENT]);
                    theme::set_accent_preset(id);
                    theme::set_role_color(theme::ROLE_ACCENT, None);
                    self.save_cfg();
                    wake_ui();
                }
                Act::SetSkin(i) => {
                    self.ui.skin_err = None;
                    let gallery = effective_skin_gallery(&self.cfg);
                    if let Some(p) = gallery.get(i as usize).cloned() {
                        let ps = p.to_string_lossy().into_owned();
                        self.cfg.skin_file = Some(ps);
                        self.cfg.skin = "custom".into();
                        theme::set_skin_gallery(gallery);
                        theme::set_custom_skin_file(Some(p));
                        theme::set_skin("custom");
                        self.save_cfg();
                    }
                    wake_ui();
                }
                Act::SkinPickFile => {
                    self.pending_skin_pick = true;
                }
                Act::DeleteSkinImage(i) => {
                    let gallery = effective_skin_gallery(&self.cfg);
                    if let Some(p) = gallery.get(i as usize).cloned() {
                        let ps = p.to_string_lossy().into_owned();
                        let remaining: Vec<std::path::PathBuf> =
                            gallery.into_iter().filter(|x| x != &p).collect();
                        // 删除的是当前正在使用的图片：回退为纯色 / 预设底（避免引用已删除文件）
                        if self.cfg.skin_file.as_deref() == Some(ps.as_str()) {
                            self.cfg.skin = "default".into();
                            self.cfg.skin_file = None;
                            theme::set_custom_skin_file(None);
                            theme::set_skin("default");
                        }
                        self.cfg.skin_images = remaining
                            .iter()
                            .map(|x| x.to_string_lossy().into_owned())
                            .collect();
                        theme::set_skin_gallery(remaining);
                        // 释放缩略图 / 背景位图缓存中可能仍持有的文件句柄，再删除磁盘副本；
                        // 若仍被上一帧合成器占用则入延迟队列，由守卫定时器清缓存后重试删除
                        zhishi_calendar::ui::clear_skin_bitmap_cache();
                        if std::fs::remove_file(&p).is_err() && p.exists() {
                            self.pending_skin_deletes.push((p.clone(), 0));
                        }
                        self.ui.skin_err = None;
                        self.save_cfg();
                        wake_ui();
                    }
                }
                Act::SetSkinLevelPct(pct) => {
                    let p = pct.min(100);
                    self.cfg.skin_level_pct = Some(p);
                    self.cfg.skin_level = Some(((p as f32 / 25.0).round() as u8).min(4));
                    zhishi_calendar::ui::set_skin_level_pct(p);
                    self.save_cfg();
                    wake_ui();
                }
                Act::SetRoleColor { role, color } => {
                    let r = (role as usize).min(theme::ROLE_COUNT - 1);
                    match color {
                        Some(c) => {
                            theme::set_role_color(r, Some(c));
                            self.cfg.style_colors.insert(theme::ROLE_IDS[r].to_string(), c.to_hex8());
                        }
                        None => {
                            theme::set_role_color(r, None);
                            self.cfg.style_colors.remove(theme::ROLE_IDS[r]);
                        }
                    }
                    self.sync_custom_mode();
                    self.save_cfg();
                    wake_ui();
                }
                Act::SetStyleTextSize(pct) => {
                    let p = pct.clamp(90, 115);
                    self.cfg.style_text_size = Some(p);
                    theme::set_style_text_size(p);
                    self.sync_custom_mode();
                    self.save_cfg();
                    wake_ui();
                }
                Act::SetStyleBgAlpha(pct) => {
                    let p = pct.min(100);
                    self.cfg.style_bg_alpha = Some(p);
                    theme::set_style_bg_alpha(p);
                    self.sync_custom_mode();
                    self.save_cfg();
                    wake_ui();
                }
                Act::SetStyleCardAlpha(pct) => {
                    let p = pct.min(100);
                    self.cfg.style_card_alpha = Some(p);
                    theme::set_style_card_alpha(p);
                    self.sync_custom_mode();
                    self.save_cfg();
                    wake_ui();
                }
            }
        }
    }

    fn set_timer(&mut self, ms: u32) {
        let want = if ms == 0 { 0 } else { 1 };
        let ms_i = if ms == 0 { 0 } else { ms as i32 };
        if self.timer_ms == ms_i {
            return;
        }
        unsafe {
            if want == 0 {
                KillTimer(self.hwnd, 1);
            } else if self.timer_ms == 0 {
                SetTimer(self.hwnd, 1, ms, std::ptr::null_mut());
            } else {
                KillTimer(self.hwnd, 1);
                SetTimer(self.hwnd, 1, ms, std::ptr::null_mut());
            }
        }
        self.timer_ms = ms_i;
    }

    /// 确保任务栏时钟已被接管：DLL 缺失/任务栏重建/explorer 重启时自动重试。
    fn ensure_clock(&mut self, now: f64) {
        if self.quitting || now - self.last_clock_check < 3.0 {
            return;
        }
        self.last_clock_check = now;
        unsafe {
            // 逐级查找任务栏时钟窗口（Win10: TrayNotifyWnd 下；Win11 可能直接挂在 Shell_TrayWnd 下）
            let clock = find_clock_window();
            CLOCK_HWND.store(clock as isize, Ordering::Relaxed);
            update_clock_rect(clock);
            if clock.is_null() {
                return;
            }
            let prop = wide16("ZhishiClockOn");
            if !GetPropW(clock, prop.as_ptr()).is_null() {
                if self.clock_hook != 0 {
                    // 本实例已接管
                    return;
                }
                // 属性还在但本实例未接管：多为上次进程被强杀（安装/更新/任务管理器）留下的残留标志。
                // 先请可能仍驻留的旧 DLL 自行还原（0x8007 同步处理完会清掉属性）；若旧 DLL 已不在、
                // 消息没人处理，重试两次后直接移除残留属性并继续附着，否则会被误判为已接管而永不恢复。
                if self.stale_detach_tries < 2 {
                    self.stale_detach_tries += 1;
                    self.last_clock_check = now - 2.4; // 约 0.6s 后重试
                    PostMessageW(clock, 0x8007, 0, 0);
                    return;
                }
                RemovePropW(clock, prop.as_ptr());
                self.stale_detach_tries = 0;
            } else {
                self.stale_detach_tries = 0;
            }
            if self.clock_dll.is_null() {
                let dll_name = std::env::var("ZHISHI_CLOCK_DLL").unwrap_or_else(|_| "zhishi_clock.dll".into());
                let path = match std::env::current_exe() {
                    Ok(p) => match p.parent() {
                        Some(d) => d.join(dll_name),
                        None => return,
                    },
                    Err(_) => return,
                };
                let pw = wide16(&path.to_string_lossy());
                let h = LoadLibraryW(pw.as_ptr());
                if h.is_null() {
                    return;
                }
                self.clock_dll = h;
                let p_install = GetProcAddress(h, b"zhishi_clock_install\0".as_ptr());
                let p_uninstall = GetProcAddress(h, b"zhishi_clock_uninstall\0".as_ptr());
                let p_detach = GetProcAddress(h, b"zhishi_clock_detach\0".as_ptr());
                self.clock_install = if p_install.is_null() {
                    None
                } else {
                    Some(std::mem::transmute::<*mut c_void, ClockInstallFn>(p_install))
                };
                self.clock_uninstall = if p_uninstall.is_null() {
                    None
                } else {
                    Some(std::mem::transmute::<*mut c_void, ClockUninstallFn>(p_uninstall))
                };
                self.clock_detach = if p_detach.is_null() {
                    None
                } else {
                    Some(std::mem::transmute::<*mut c_void, ClockDetachFn>(p_detach))
                };
            }
            if self.clock_hook != 0 {
                if let Some(f) = self.clock_uninstall {
                    f(self.clock_hook);
                }
                self.clock_hook = 0;
            }
            if let Some(f) = self.clock_install {
                let hk = f();
                self.clock_hook = hk;
                if hk != 0 {
                    PostMessageW(clock, 0x8005, 0, 0);
                }
            }
        }
    }

    /// 退出前恢复任务栏时钟原样并卸载钩子。
    fn stop_clock(&mut self) {
        self.quitting = true;
        unsafe {
            let hk = MOUSE_HOOK.swap(0, Ordering::Relaxed);
            if hk != 0 {
                UnhookWindowsHookEx(hk);
            }
            if let Some(f) = self.clock_detach {
                f();
            }
            if self.clock_hook != 0 {
                if let Some(f) = self.clock_uninstall {
                    f(self.clock_hook);
                }
                self.clock_hook = 0;
            }
        }
    }
}

/// 查找任务栏时钟窗口：先试常见层级，再递归枚举 Shell_TrayWnd 子树。
unsafe fn find_clock_window() -> *mut c_void {
    let tray = FindWindowW(wide16("Shell_TrayWnd").as_ptr(), std::ptr::null());
    if tray.is_null() {
        return std::ptr::null_mut();
    }
    let cls = wide16("TrayClockWClass");
    let c = FindWindowExW(tray, std::ptr::null_mut(), cls.as_ptr(), std::ptr::null());
    if !c.is_null() {
        return c;
    }
    let notify = FindWindowExW(tray, std::ptr::null_mut(), wide16("TrayNotifyWnd").as_ptr(), std::ptr::null());
    if !notify.is_null() {
        let c = FindWindowExW(notify, std::ptr::null_mut(), cls.as_ptr(), std::ptr::null());
        if !c.is_null() {
            return c;
        }
    }
    let mut found: *mut c_void = std::ptr::null_mut();
    EnumChildWindows(
        tray,
        enum_find_clock_cb as usize,
        &mut found as *mut *mut c_void as isize,
    );
    found
}

unsafe extern "system" fn enum_find_clock_cb(hwnd: *mut c_void, lparam: isize) -> i32 {
    let mut buf = [0u16; 48];
    let n = GetClassNameW(hwnd, buf.as_mut_ptr(), 48);
    if n > 0 && String::from_utf16_lossy(&buf[..n as usize]) == "TrayClockWClass" {
        *(lparam as *mut *mut c_void) = hwnd;
        return 0;
    }
    1
}

/// 刷新时钟热区缓存：优先取时钟窗口矩形；找不到或尺寸异常时按任务栏右下角估算（Win11 XAML 任务栏兜底）。
unsafe fn update_clock_rect(clock: *mut c_void) {
    let mut ok = false;
    if !clock.is_null() {
        let mut r = WinRect::default();
        if GetWindowRect(clock, &mut r) != 0 && r.right - r.left >= 8 && r.bottom - r.top >= 8 {
            CLOCK_RECT[0].store(r.left, Ordering::Relaxed);
            CLOCK_RECT[1].store(r.top, Ordering::Relaxed);
            CLOCK_RECT[2].store(r.right, Ordering::Relaxed);
            CLOCK_RECT[3].store(r.bottom, Ordering::Relaxed);
            ok = true;
        }
    }
    if ok {
        return;
    }
    let tray = FindWindowW(wide16("Shell_TrayWnd").as_ptr(), std::ptr::null());
    if tray.is_null() {
        for v in CLOCK_RECT.iter() {
            v.store(0, Ordering::Relaxed);
        }
        return;
    }
    let mut tr = WinRect::default();
    if GetWindowRect(tray, &mut tr) == 0 {
        for v in CLOCK_RECT.iter() {
            v.store(0, Ordering::Relaxed);
        }
        return;
    }
    let tw = tr.right - tr.left;
    let th = tr.bottom - tr.top;
    if tw < th * 4 || th < 24 || th > 128 {
        // 只支持底部水平任务栏的估算；竖直/自动隐藏任务栏时放弃热区
        for v in CLOCK_RECT.iter() {
            v.store(0, Ordering::Relaxed);
        }
        return;
    }
    // Win11 任务栏右下角：时钟位于最右端（避开最右侧显示桌面窄条），宽度约 2.5 倍任务栏高度
    let right = tr.right - (th / 8).max(2);
    let left = right - (th * 5 / 2);
    CLOCK_RECT[0].store(left, Ordering::Relaxed);
    CLOCK_RECT[1].store(tr.top, Ordering::Relaxed);
    CLOCK_RECT[2].store(right, Ordering::Relaxed);
    CLOCK_RECT[3].store(tr.bottom, Ordering::Relaxed);
}

/// 低级鼠标钩子：在时钟热区内按下/抬起时吞掉事件并通知主窗口。
/// 不依赖时钟窗口过程，Win10（GDI 时钟）与 Win11（XAML 任务栏）通用；DLL 子类化点击作为 Win10 兜底。
unsafe extern "system" fn ll_mouse_proc(ncode: i32, wparam: usize, lparam: isize) -> isize {
    if ncode >= 0 && lparam != 0 {
        let info = &*(lparam as *const MsllHookStruct);
        let (l, t, r, b) = (
            CLOCK_RECT[0].load(Ordering::Relaxed),
            CLOCK_RECT[1].load(Ordering::Relaxed),
            CLOCK_RECT[2].load(Ordering::Relaxed),
            CLOCK_RECT[3].load(Ordering::Relaxed),
        );
        if r > l && b > t {
            let inside = info.pt.x >= l && info.pt.x < r && info.pt.y >= t && info.pt.y < b;
            if inside {
                // 菜单打开期间，或光标下的窗口是本程序自己的窗口（右键菜单 / 面板 / 按钮）时放行：
                // 否则菜单或面板落在时钟热区内时点击会被钩子吞掉，表现为「点不动」。
                let mut pass = MENU_OPEN.load(Ordering::Relaxed) != 0;
                if !pass {
                    let under = WindowFromPoint(info.pt);
                    if !under.is_null() {
                        let mut pid: u32 = 0;
                        GetWindowThreadProcessId(under, &mut pid);
                        pass = pid == GetCurrentProcessId();
                    }
                }
                if pass {
                    LL_LEFT.store(0, Ordering::Relaxed);
                    LL_RIGHT.store(0, Ordering::Relaxed);
                    return CallNextHookEx(0, ncode, wparam, lparam);
                }
            }
            let app = APP_HWND.load(Ordering::Relaxed) as *mut c_void;
            match wparam as u32 {
                // 0x0201 WM_LBUTTONDOWN / 0x0203 WM_LBUTTONDBLCLK
                0x0201 | 0x0203 => {
                    LL_LEFT.store(inside as u32, Ordering::Relaxed);
                    if inside {
                        return 1;
                    }
                }
                // 0x0202 WM_LBUTTONUP
                0x0202 => {
                    let down_inside = LL_LEFT.swap(0, Ordering::Relaxed) != 0;
                    if down_inside {
                        if inside && !app.is_null() {
                            PostMessageW(app, TOGGLE_MSG, 0, 0);
                        }
                        return 1;
                    }
                }
                // 0x0204 WM_RBUTTONDOWN / 0x0206 WM_RBUTTONDBLCLK
                0x0204 | 0x0206 => {
                    LL_RIGHT.store(inside as u32, Ordering::Relaxed);
                    if inside {
                        return 1;
                    }
                }
                // 0x0205 WM_RBUTTONUP
                0x0205 => {
                    let down_inside = LL_RIGHT.swap(0, Ordering::Relaxed) != 0;
                    if down_inside {
                        if inside && !app.is_null() {
                            PostMessageW(app, CLOCK_MENU_MSG, 0, 0);
                        }
                        return 1;
                    }
                }
                _ => {}
            }
        }
    }
    CallNextHookEx(0, ncode, wparam, lparam)
}

fn lp_xy(lparam: isize) -> (i32, i32) {
    let x = (lparam & 0xffff) as i16 as i32;
    let y = ((lparam >> 16) & 0xffff) as i16 as i32;
    (x, y)
}

/// 托盘图标 / 任务栏时钟右键菜单：显示日历、设置、退出。
fn show_app_menu(app: &Rc<RefCell<App>>, hwnd: *mut c_void) {
    // 菜单已打开时忽略重复请求（例如双击右键 / 嵌套消息循环里再次收到菜单消息）
    if MENU_OPEN.swap(1, Ordering::Relaxed) != 0 {
        return;
    }
    unsafe {
        let menu = CreatePopupMenu();
        let w1 = wide16("显示日历");
        let w2 = wide16("设置…");
        let w3 = wide16("退出");
        AppendMenuW(menu, 0, 1, w1.as_ptr());
        AppendMenuW(menu, 0, 2, w2.as_ptr());
        AppendMenuW(menu, 0x0800 /*MF_SEPARATOR*/, 0, std::ptr::null());
        AppendMenuW(menu, 0, 3, w3.as_ptr());
        let mut pt = Point::default();
        GetCursorPos(&mut pt);
        // 菜单需要焦点：临时挂接前台线程输入队列后置前，随即解除（挂接期间弹菜单会把光标状态留给任务栏线程）
        let fg = GetForegroundWindow();
        let my_tid = GetCurrentThreadId();
        let fg_tid = if fg.is_null() { 0 } else { GetWindowThreadProcessId(fg, std::ptr::null_mut()) };
        let attached = fg_tid != 0 && fg_tid != my_tid && AttachThreadInput(my_tid, fg_tid, 1) != 0;
        SetForegroundWindow(hwnd);
        if attached {
            AttachThreadInput(my_tid, fg_tid, 0);
        }
        let cmd = TrackPopupMenu(
            menu,
            0x0100 /*TPM_RETURNCMD*/ | 0x0002 /*TPM_RIGHTBUTTON*/ | 0x0020 /*TPM_BOTTOMALIGN*/,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        MENU_OPEN.store(0, Ordering::Relaxed);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        if let Ok(mut a) = app.try_borrow_mut() {
            match cmd {
                1 => {
                    a.sync_now();
                    if a.visible {
                        a.hide_panel();
                    } else {
                        a.show_panel();
                    }
                }
                2 => {
                    a.sync_now();
                    a.show_panel();
                    a.ui.open_settings();
                }
                3 => {
                    a.stop_clock();
                    remove_tray_icon(hwnd);
                    windows_window::quit();
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
        }
    }
}

/// Windows 原生样式文本为 ANSI 还是 UTF-16 取决于宏；这里菜单用 Unicode 版本（AppendMenuW）。
/// 日历右键快捷菜单：新建待办/提醒/纪念日/备忘、打开记事窗口、记事插件设置；插件未开启时提供启用入口。
fn show_ctx_menu(app: &Rc<RefCell<App>>, hwnd: *mut c_void, date: Date) {
    if CTX_MENU_OPEN.swap(1, Ordering::Relaxed) != 0 {
        return;
    }
    let events_on = {
        let a = app.borrow();
        a.ui.events_on && a.events.is_some()
    };
    let wd = zhishi_calendar::calendar::WEEK[date.weekday_sun0() as usize];
    let head = format!("{}月{}日 {}", date.m, date.d, wd);
    let head = if events_on {
        head
    } else {
        format!("{head} · 记事未开启")
    };
    unsafe {
        let menu = CreatePopupMenu();
        const MF_GRAYED: u32 = 0x0001;
        const MF_SEPARATOR: u32 = 0x0800;
        let w_head = wide16(&head);
        AppendMenuW(menu, MF_GRAYED, 0, w_head.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        if events_on {
            for (id, label) in [
                (101, "新建待办…"),
                (102, "新建提醒…"),
                (103, "新建纪念日…"),
                (104, "新建备忘…"),
            ] {
                let w = wide16(label);
                AppendMenuW(menu, 0, id, w.as_ptr());
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            let w1 = wide16("打开记事窗口");
            AppendMenuW(menu, 0, 110, w1.as_ptr());
            let w2 = wide16("记事插件设置…");
            AppendMenuW(menu, 0, 111, w2.as_ptr());
        } else {
            let w = wide16("启用记事插件…");
            AppendMenuW(menu, 0, 120, w.as_ptr());
        }
        let mut pt = Point::default();
        GetCursorPos(&mut pt);
        // 菜单需要焦点：挂接前台线程输入队列后置前，随即解除（同托盘菜单）
        let fg = GetForegroundWindow();
        let my_tid = GetCurrentThreadId();
        let fg_tid = if fg.is_null() { 0 } else { GetWindowThreadProcessId(fg, std::ptr::null_mut()) };
        let attached = fg_tid != 0 && fg_tid != my_tid && AttachThreadInput(my_tid, fg_tid, 1) != 0;
        SetForegroundWindow(hwnd);
        if attached {
            AttachThreadInput(my_tid, fg_tid, 0);
        }
        let cmd = TrackPopupMenu(
            menu,
            0x0100 /*TPM_RETURNCMD*/ | 0x0002 /*TPM_RIGHTBUTTON*/,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        CTX_MENU_OPEN.store(0, Ordering::Relaxed);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        if let Ok(mut a) = app.try_borrow_mut() {
            match cmd {
                101..=104 => {
                    let kind = match cmd {
                        101 => "todo",
                        102 => "remind",
                        103 => "anniv",
                        _ => "memo",
                    };
                    a.sync_now();
                    a.open_events(Some(kind), Some(date));
                }
                110 => {
                    a.sync_now();
                    a.open_events(None, None);
                }
                111 | 120 => a.open_settings_features(),
                _ => {}
            }
        }
    }
}

/// 读取输入法组字串 / 上屏结果串（UTF-16 → String）；无内容返回空串。
fn ime_composition_string(hwnd: *mut c_void, which: u32) -> String {
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc.is_null() {
            return String::new();
        }
        let need = ImmGetCompositionStringW(himc, which, std::ptr::null_mut(), 0);
        let mut out = String::new();
        if need > 0 {
            let mut buf = vec![0u16; need as usize / 2 + 1];
            let got = ImmGetCompositionStringW(himc, which, buf.as_mut_ptr() as *mut c_void, (buf.len() * 2) as u32);
            if got > 0 {
                out = String::from_utf16_lossy(&buf[..got as usize / 2]);
            }
        }
        ImmReleaseContext(hwnd, himc);
        out
    }
}

/// 当前是否处于输入法组字状态（拼音尚未上屏）。
fn ime_composing(hwnd: *mut c_void) -> bool {
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc.is_null() {
            return false;
        }
        let len = ImmGetCompositionStringW(himc, GCS_COMPSTR, std::ptr::null_mut(), 0);
        ImmReleaseContext(hwnd, himc);
        len > 0
    }
}

/// 记事独立窗口的消息处理（与主面板共用线程消息循环，按 hwnd 分发到各自 wndproc）。
/// 输入法组合窗 / 候选窗跟随记事窗口输入框光标（客户区坐标 → 物理像素）
fn ime_sync(a: &App, hwnd: *mut c_void) {
    let Some((lx, ly)) = a.ev.ime_point() else { return };
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc.is_null() {
            return;
        }
        let pt = Point {
            x: (lx * a.ev_scale).round() as i32,
            y: (ly * a.ev_scale).round() as i32,
        };
        let cf = CompositionForm {
            dw_style: CFS_POINT,
            pt_current_pos: pt,
            rc_area: WinRect::default(),
        };
        ImmSetCompositionWindow(himc, &cf);
        for idx in 0..4u32 {
            let cand = CandidateForm {
                dw_index: idx,
                dw_style: CFS_CANDIDATEPOS,
                pt_current_pos: pt,
                rc_area: WinRect::default(),
            };
            ImmSetCandidateWindow(himc, &cand);
        }
        ImmReleaseContext(hwnd, himc);
    }
}

const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;

/// 读取系统剪贴板中的 Unicode 文本（失败或无文本时返回 None）。
fn clipboard_get_text() -> Option<String> {
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let mut out = None;
        if IsClipboardFormatAvailable(CF_UNICODETEXT) != 0 {
            let h = GetClipboardData(CF_UNICODETEXT);
            if !h.is_null() {
                let p = GlobalLock(h) as *const u16;
                if !p.is_null() {
                    let mut len = 0usize;
                    while *p.add(len) != 0 && len < 1_000_000 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(p, len);
                    out = Some(String::from_utf16_lossy(slice));
                    GlobalUnlock(h);
                }
            }
        }
        CloseClipboard();
        out
    }
}

/// 把文本写入系统剪贴板（覆盖原内容）。
fn clipboard_set_text(text: &str) -> bool {
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        EmptyClipboard();
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = wide.len() * std::mem::size_of::<u16>();
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes);
        let mut ok = false;
        if !h.is_null() {
            let p = GlobalLock(h) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                GlobalUnlock(h);
                if !SetClipboardData(CF_UNICODETEXT, h).is_null() {
                    ok = true;
                } else {
                    GlobalFree(h);
                }
            } else {
                GlobalFree(h);
            }
        }
        CloseClipboard();
        ok
    }
}

fn handle_ev_message(
    app: &Rc<RefCell<App>>,
    hwnd: *mut c_void,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    NEED_PAINT.store(true, Ordering::Relaxed);
    match msg {
        WM_NCHITTEST => {
            // 圆角外四角透明区点击穿透给下方窗口
            let sx = (lparam & 0xffff) as i16 as i32;
            let sy = ((lparam >> 16) & 0xffff) as i16 as i32;
            let mut rc = WinRect::default();
            if unsafe { GetWindowRect(hwnd, &mut rc) } != 0 {
                let scale = app.try_borrow().map(|a| a.ev_scale).unwrap_or(1.0);
                let w = (rc.right - rc.left) as f32 / scale;
                let h = (rc.bottom - rc.top) as f32 / scale;
                let px = (sx - rc.left) as f32 / scale;
                let py = (sy - rc.top) as f32 / scale;
                if px >= 0.0
                    && py >= 0.0
                    && px <= w
                    && py <= h
                    && zhishi_calendar::ui::outside_rounded_corners(px, py, w, h)
                {
                    return Some(-1); // HTTRANSPARENT
                }
            }
            None
        }
        WM_CLOSE => {
            if let Ok(mut a) = app.try_borrow_mut() {
                a.sync_now();
                a.ev.trigger_close();
                a.ev_hide_window();
            }
            Some(0)
        }
        WM_MOUSEMOVE => {
            let Ok(mut a) = app.try_borrow_mut() else { return Some(0) };
            if a.ev_dragging {
                let mut pt = Point::default();
                unsafe { GetCursorPos(&mut pt) };
                let dx = pt.x - a.ev_drag_cursor.0;
                let dy = pt.y - a.ev_drag_cursor.1;
                unsafe {
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        a.ev_drag_win.0 + dx,
                        a.ev_drag_win.1 + dy,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                return Some(0);
            }
            if !a.ev_tracking {
                let mut tme = TrackMouseEventArg {
                    cb_size: std::mem::size_of::<TrackMouseEventArg>() as u32,
                    flags: TME_LEAVE,
                    hwnd_track: hwnd,
                    hover_time: 0,
                };
                unsafe { TrackMouseEvent(&mut tme) };
                a.ev_tracking = true;
            }
            let (px, py) = lp_xy(lparam);
            let sc = a.ev_scale;
            a.sync_now();
            a.ev.pointer_move(px as f32 / sc, py as f32 / sc);
            a.flush_ev_acts();
            Some(0)
        }
        WM_MOUSELEAVE => {
            if let Ok(mut a) = app.try_borrow_mut() {
                a.ev_tracking = false;
                if !a.ev_dragging {
                    a.ev.pointer_leave();
                }
            }
            None
        }
        WM_LBUTTONDOWN => {
            let Ok(mut a) = app.try_borrow_mut() else { return Some(0) };
            let (px, py) = lp_xy(lparam);
            let sc = a.ev_scale;
            let (lx, ly) = (px as f32 / sc, py as f32 / sc);
            a.sync_now();
            if a.ev.hit(lx, ly) == Some(evui::Hot::Titlebar) && !a.ev_dragging {
                let mut pt = Point::default();
                unsafe { GetCursorPos(&mut pt) };
                let mut rc = WinRect::default();
                unsafe { GetWindowRect(hwnd, &mut rc) };
                a.ev_dragging = true;
                a.ev_drag_cursor = (pt.x, pt.y);
                a.ev_drag_win = (rc.left, rc.top);
                a.ev.down = Some(evui::Hot::Titlebar);
                a.ev.pointer = (lx, ly);
                a.ev.hover = Some(evui::Hot::Titlebar);
                unsafe { SetCapture(hwnd) };
            } else {
                a.ev.mouse_down(lx, ly);
                a.flush_ev_acts();
            }
            Some(0)
        }
        WM_LBUTTONUP => {
            let Ok(mut a) = app.try_borrow_mut() else { return Some(0) };
            let (px, py) = lp_xy(lparam);
            let sc = a.ev_scale;
            let (lx, ly) = (px as f32 / sc, py as f32 / sc);
            a.sync_now();
            let was_drag = a.ev_dragging;
            a.ev_dragging = false;
            if was_drag {
                a.ev.down = None;
                unsafe { ReleaseCapture() };
                a.ev.pointer_move(lx, ly);
            } else {
                a.ev.mouse_up(lx, ly);
            }
            a.flush_ev_acts();
            Some(0)
        }
        WM_MOUSEWHEEL => {
            let Ok(mut a) = app.try_borrow_mut() else { return Some(0) };
            a.sync_now();
            let delta = (((wparam >> 16) & 0xffff) as i16) as f32;
            if a.ev.wheel(delta) {
                a.flush_ev_acts();
            }
            Some(0)
        }
        WM_SETCURSOR => {
            if (lparam & 0xffff) == 1 {
                let a = app.borrow();
                let cur = if a.ev_dragging {
                    unsafe { LoadCursorW(std::ptr::null_mut(), IDC_SIZEALL) }
                } else {
                    match a.ev.hover {
                        Some(evui::Hot::Titlebar) => unsafe { LoadCursorW(std::ptr::null_mut(), IDC_SIZEALL) },
                        Some(evui::Hot::Field(_)) => unsafe { LoadCursorW(std::ptr::null_mut(), IDC_IBEAM) },
                        Some(evui::Hot::PickBg) | Some(evui::Hot::None) | None => unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) },
                        _ => unsafe { LoadCursorW(std::ptr::null_mut(), IDC_HAND) },
                    }
                };
                unsafe { SetCursor(cur) };
                NEED_PAINT.store(false, Ordering::Relaxed);
                return Some(1);
            }
            None
        }
        WM_KEYDOWN => {
            let Ok(mut a) = app.try_borrow_mut() else { return Some(0) };
            a.sync_now();
            // 输入法组字中：回车选词 / 退格删拼音 / Esc 取消组字都交给输入法，不能触发保存或删字
            if a.ev.mode == evui::Mode::Edit && ime_composing(hwnd) {
                NEED_PAINT.store(false, Ordering::Relaxed);
                return None;
            }
            let vk = wparam as u32;
            let ctrl = unsafe { GetAsyncKeyState(0x11) } as u16 & 0x8000 != 0;
            let shift = unsafe { GetAsyncKeyState(0x10) } as u16 & 0x8000 != 0;
            let handled = if ctrl && a.ev.text_focus_active() {
                match vk {
                    // Ctrl+A 全选
                    0x41 => a.ev.select_all(),
                    // Ctrl+C 复制
                    0x43 => {
                        if let Some(t) = a.ev.selected_text() {
                            clipboard_set_text(&t);
                        }
                        true
                    }
                    // Ctrl+X 剪切
                    0x58 => {
                        if let Some(t) = a.ev.cut_selection() {
                            clipboard_set_text(&t);
                        }
                        true
                    }
                    // Ctrl+V 粘贴
                    0x56 => {
                        if let Some(t) = clipboard_get_text() {
                            a.ev.paste_text(&t);
                        }
                        true
                    }
                    _ => a.ev.key_down_mod(vk, shift, ctrl),
                }
            } else {
                a.ev.key_down_mod(vk, shift, ctrl)
            };
            a.flush_ev_acts();
            if handled {
                Some(0)
            } else if vk == 0x1B {
                a.ev.trigger_close();
                a.ev_hide_window();
                Some(0)
            } else {
                if a.ev.toast.is_none() {
                    NEED_PAINT.store(false, Ordering::Relaxed);
                }
                None
            }
        }
        WM_IME_STARTCOMPOSITION => {
            // 仅定位组合窗/候选窗；组字过程由输入法自行绘制，字符未上屏前无需重绘本窗口
            if let Ok(a) = app.try_borrow() {
                ime_sync(&a, hwnd);
            }
            NEED_PAINT.store(false, Ordering::Relaxed);
            None
        }
        WM_IME_COMPOSITION => {
            // 上屏结果由我们整段取走并一次插入（只重绘一次）；纯组字更新只同步候选窗位置
            let mut took = false;
            if (lparam as u32 & GCS_RESULTSTR) != 0 {
                let result = ime_composition_string(hwnd, GCS_RESULTSTR);
                if !result.is_empty() {
                    if let Ok(mut a) = app.try_borrow_mut() {
                        a.sync_now();
                        for ch in result.chars() {
                            a.ev.char_input(ch);
                        }
                        a.flush_ev_acts();
                        took = true;
                    }
                }
            }
            if let Ok(a) = app.try_borrow() {
                ime_sync(&a, hwnd);
            }
            if took {
                Some(0)
            } else {
                NEED_PAINT.store(false, Ordering::Relaxed);
                None
            }
        }
        WM_IME_ENDCOMPOSITION | WM_IME_SETCONTEXT | WM_IME_NOTIFY | WM_IME_CONTROL | WM_IME_COMPOSITIONFULL | WM_IME_SELECT | WM_IME_CHAR | WM_IME_REQUEST | WM_KEYUP | WM_SYSKEYUP => {
            NEED_PAINT.store(false, Ordering::Relaxed);
            None
        }
        WM_CHAR => {
            let Ok(mut a) = app.try_borrow_mut() else { return Some(0) };
            a.sync_now();
            if let Some(ch) = char::from_u32(wparam as u32) {
                a.ev.char_input(ch);
                a.flush_ev_acts();
            }
            Some(0)
        }
        other => {
            // 输入法 / TSF 等系统注册消息（0xC000+）不改变自绘内容，跳过重绘
            if other >= 0xC000 {
                NEED_PAINT.store(false, Ordering::Relaxed);
            }
            None
        }
    }
}

/// 提醒弹窗小窗口的消息处理（仅弹窗按钮交互；无边框、不抢焦点）。
fn handle_pop_message(
    app: &Rc<RefCell<App>>,
    hwnd: *mut c_void,
    msg: u32,
    _wparam: usize,
    lparam: isize,
) -> Option<isize> {
    NEED_PAINT.store(true, Ordering::Relaxed);
    match msg {
        WM_NCHITTEST => {
            let sx = (lparam & 0xffff) as i16 as i32;
            let sy = ((lparam >> 16) & 0xffff) as i16 as i32;
            let mut rc = WinRect::default();
            if unsafe { GetWindowRect(hwnd, &mut rc) } != 0 {
                let scale = app.try_borrow().map(|a| a.pop_scale.max(0.1)).unwrap_or(1.0);
                let w = (rc.right - rc.left) as f32 / scale;
                let h = (rc.bottom - rc.top) as f32 / scale;
                let px = (sx - rc.left) as f32 / scale;
                let py = (sy - rc.top) as f32 / scale;
                if px >= 0.0
                    && py >= 0.0
                    && px <= w
                    && py <= h
                    && zhishi_calendar::ui::outside_rounded_corners(px, py, w, h)
                {
                    return Some(-1); // HTTRANSPARENT
                }
            }
            None
        }
        WM_CLOSE => {
            if let Ok(mut a) = app.try_borrow_mut() {
                a.pop_hide();
            }
            Some(0)
        }
        WM_MOUSELEAVE => {
            if let Ok(mut a) = app.try_borrow_mut() {
                a.pop_tracking = false;
                a.pop.pointer_leave();
            }
            None
        }
        WM_MOUSEMOVE => {
            let Ok(mut a) = app.try_borrow_mut() else { return Some(0) };
            if !a.pop_tracking {
                let mut tme = TrackMouseEventArg {
                    cb_size: std::mem::size_of::<TrackMouseEventArg>() as u32,
                    flags: TME_LEAVE,
                    hwnd_track: hwnd,
                    hover_time: 0,
                };
                unsafe { TrackMouseEvent(&mut tme) };
                a.pop_tracking = true;
            }
            let (px, py) = lp_xy(lparam);
            let sc = a.pop_scale.max(0.1);
            a.sync_now();
            a.pop.pointer_move(px as f32 / sc, py as f32 / sc);
            a.flush_pop_acts();
            Some(0)
        }
        WM_LBUTTONDOWN => {
            let Ok(mut a) = app.try_borrow_mut() else { return Some(0) };
            let (px, py) = lp_xy(lparam);
            let sc = a.pop_scale.max(0.1);
            a.sync_now();
            a.pop.mouse_down(px as f32 / sc, py as f32 / sc);
            a.flush_pop_acts();
            Some(0)
        }
        WM_LBUTTONUP => {
            let Ok(mut a) = app.try_borrow_mut() else { return Some(0) };
            let (px, py) = lp_xy(lparam);
            let sc = a.pop_scale.max(0.1);
            a.sync_now();
            a.pop.mouse_up(px as f32 / sc, py as f32 / sc);
            a.flush_pop_acts();
            Some(0)
        }
        WM_SETCURSOR => {
            if (lparam & 0xffff) == 1 {
                let a = app.borrow();
                let hand = matches!(
                    a.pop.hover,
                    Some(evui::Hot::PopupSnooze) | Some(evui::Hot::PopupAck) | Some(evui::Hot::PopupDone)
                );
                let cur = unsafe {
                    LoadCursorW(
                        std::ptr::null_mut(),
                        if hand { IDC_HAND } else { IDC_ARROW },
                    )
                };
                unsafe { SetCursor(cur) };
                NEED_PAINT.store(false, Ordering::Relaxed);
                return Some(1);
            }
            None
        }
        _ => None,
    }
}


/// E2E 测试观测快照：仅在设置环境变量 `ZHISHI_STATE_DUMP` 时写出（正常运行零开销），
/// 导出当前窗口可见性、开关状态、徽标统计以及主面板与记事窗口的可点击热区逻辑坐标，
/// 供自动化 E2E 脚本换算屏幕坐标后用真实鼠标输入点击界面元素。
fn maybe_dump_state(a: &App) {
    static PATH: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let path = PATH.get_or_init(|| std::env::var("ZHISHI_STATE_DUMP").ok());
    let Some(path) = path else { return };
    let st = &a.ui;
    let mut hots: Vec<serde_json::Value> = st
        .hots
        .borrow()
        .iter()
        .map(|(h, r)| serde_json::json!({"name": format!("{:?}", h), "x": r.left, "y": r.top, "w": r.right - r.left, "h": r.bottom - r.top}))
        .collect();
    for (h, r) in &a.ev.hots {
        hots.push(serde_json::json!({"name": format!("ev::{:?}", h), "x": r.left, "y": r.top, "w": r.right - r.left, "h": r.bottom - r.top}));
    }
    let today_badge = st.ev_counts.get(&zhishi_calendar::ui::day_key(st.today)).copied().unwrap_or(0);
    let settings_tab = st.settings.as_ref().map(|s| match s.tab {
        zhishi_calendar::ui_settings::StTab::General => "general",
        zhishi_calendar::ui_settings::StTab::Appearance => "appearance",
        zhishi_calendar::ui_settings::StTab::Features => "features",
        zhishi_calendar::ui_settings::StTab::About => "about",
    });
    let mut style_colors = serde_json::Map::new();
    for (i, id) in zhishi_calendar::theme::ROLE_IDS.iter().enumerate() {
        if let Some(c) = zhishi_calendar::theme::role_color(i) {
            style_colors.insert((*id).to_string(), serde_json::Value::String(c.to_hex8()));
        }
    }
    let (cp_role, cp_focus, cp_open) = match &st.cp {
        Some(cp) => (
            Some(zhishi_calendar::theme::ROLE_IDS[(cp.role as usize).min(zhishi_calendar::theme::ROLE_COUNT - 1)].to_string()),
            cp.focus,
            true,
        ),
        None => (None, 0, false),
    };
    let v = serde_json::json!({
        "hwnd": a.hwnd as usize,
        "ev_hwnd": a.ev_hwnd as usize,
        "scale": a.scale,
        "ev_scale": a.ev_scale,
        "visible": a.visible,
        "panel_w": st.panel_w(),
        "panel_h": a.panel_h,
        "landscape": st.landscape,
        "dark": zhishi_calendar::theme::is_dark(),
        "app_mode": zhishi_calendar::theme::app_mode_str(),
        "custom_base": zhishi_calendar::theme::theme_pref(zhishi_calendar::theme::custom_base()),
        "custom_on": zhishi_calendar::theme::custom_on(),
        "custom_items": zhishi_calendar::theme::custom_item_count(),
        "accent_preset": zhishi_calendar::theme::accent_preset_id(),
        "skin": zhishi_calendar::theme::skin_id(),
        "skin_level": zhishi_calendar::ui::skin_level(),
        "skin_level_pct": zhishi_calendar::ui::skin_level_pct(),
        "skin_file": a.cfg.skin_file,
        "skin_images": a.cfg.skin_images,
        "skin_err": a.ui.skin_err,
        "tray_icon": st.tray_icon,
        "glass": st.glass,
        "style_colors": style_colors,
        "style_text_size": zhishi_calendar::theme::style_text_size(),
        "style_bg_alpha": zhishi_calendar::theme::style_bg_alpha(),
        "style_card_alpha": zhishi_calendar::theme::style_card_alpha(),
        "eff_text_size": zhishi_calendar::theme::eff_text_size(),
        "eff_page_alpha": zhishi_calendar::theme::eff_page_alpha(),
        "eff_card_alpha": zhishi_calendar::theme::eff_card_alpha(),
        "cp_open": cp_open,
        "cp_role": cp_role,
        "cp_focus": cp_focus,
        "auto_start": st.auto_start,
        "events_on": st.events_on,
        "ev_count": st.ev_count,
        "today_badge": today_badge,
        "badge_days": st.ev_counts.len(),
        "ev_counts": st.ev_counts,
        "chime_on": st.chime.on,
        "sound_playing": st.sound_playing,
        "settings_open": st.settings.is_some(),
        "settings_tab": settings_tab,
        "ev_opened": a.ev.opened,
        "hots": hots,
    });
    if let Ok(txt) = serde_json::to_string(&v) {
        let tmp = format!("{}.{}.tmp", path, std::process::id());
        if std::fs::write(&tmp, txt).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

fn handle_message(app: &Rc<RefCell<App>>, hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> Option<isize> {
    NEED_PAINT.store(true, Ordering::Relaxed);
    let reload_msg = RELOAD_MSG.load(Ordering::Relaxed);
    if reload_msg != 0 && msg == reload_msg {
        if let Ok(mut a) = app.try_borrow_mut() {
            a.reload_external(true, true);
        }
        return Some(0);
    }
    let show_msg = SHOW_MSG.load(Ordering::Relaxed);
    if show_msg != 0 && msg == show_msg {
        if let Ok(mut a) = app.try_borrow_mut() {
            a.sync_now();
            a.show_panel();
        }
        return Some(0);
    }
    // 资源管理器（Explorer）重启后任务栏会广播 TaskbarCreated：按当前设置重新注册托盘图标
    let taskbar_created = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
    if taskbar_created != 0 && msg == taskbar_created {
        if let Ok(mut a) = app.try_borrow_mut() {
            a.sync_now();
            if a.ui.tray_icon && !a.hwnd.is_null() {
                add_tray_icon(a.hwnd);
            }
        }
        return Some(0);
    }
    if msg == TOGGLE_MSG {
        if MENU_OPEN.load(Ordering::Relaxed) != 0 {
            return Some(0);
        }
        if let Ok(mut a) = app.try_borrow_mut() {
            // 双击/钩子与 DLL 双通道去重：300ms 内只切换一次
            if a.last_toggle.map_or(false, |t| t.elapsed().as_millis() < 300) {
                return Some(0);
            }
            a.last_toggle = Some(Instant::now());
            a.sync_now();
            let recent = a.last_hide.map_or(false, |t| t.elapsed().as_millis() < 300);
            if a.visible {
                a.hide_panel();
            } else if !recent {
                a.show_panel();
            }
        }
        return Some(0);
    }
    if msg == CLOCK_MENU_MSG {
        show_app_menu(app, hwnd);
        return Some(0);
    }
    if msg == WM_APP_EXIT {
        if let Ok(mut a) = app.try_borrow_mut() {
            a.stop_clock();
            remove_tray_icon(hwnd);
            windows_window::quit();
            unsafe { DestroyWindow(hwnd) };
        }
        return Some(0);
    }
    match msg {
        WM_NCHITTEST => {
            // 圆角外四角透明区点击穿透给下方窗口
            let sx = (lparam & 0xffff) as i16 as i32;
            let sy = ((lparam >> 16) & 0xffff) as i16 as i32;
            let mut rc = WinRect::default();
            if unsafe { GetWindowRect(hwnd, &mut rc) } != 0 {
                let scale = app.try_borrow().map(|a| a.scale).unwrap_or(1.0);
                let w = (rc.right - rc.left) as f32 / scale;
                let h = (rc.bottom - rc.top) as f32 / scale;
                let px = (sx - rc.left) as f32 / scale;
                let py = (sy - rc.top) as f32 / scale;
                if px >= 0.0
                    && py >= 0.0
                    && px <= w
                    && py <= h
                    && zhishi_calendar::ui::outside_rounded_corners(px, py, w, h)
                {
                    return Some(-1); // HTTRANSPARENT
                }
            }
            None
        }
        WM_ACTIVATE => {
            if let Ok(mut a) = app.try_borrow_mut() {
                if (wparam & 0xffff) != 0 {
                    a.was_active = true;
                } else if can_auto_hide_panel(
                    a.visible,
                    a.was_active,
                    a.dragging,
                    MENU_OPEN.load(Ordering::Relaxed) != 0,
                    CTX_MENU_OPEN.load(Ordering::Relaxed) != 0,
                    FILE_DIALOG_OPEN.load(Ordering::Relaxed) != 0,
                ) {
                    a.hide_panel();
                }
            }
            None
        }
        WM_CLOSE => {
            if let Ok(mut a) = app.try_borrow_mut() {
                a.hide_panel();
            }
            Some(0)
        }
        WM_APP_TRAY => {
            let lp = (lparam & 0xffff) as u32;
            if lp == 0x0205 {
                // 右键：弹出菜单（托盘与任务栏时钟共用）
                show_app_menu(app, hwnd);
                return Some(0);
            }
            if lp == NIN_BALLOONUSERCLICK {
                // 点系统通知：打开记事窗口（未启用插件则打开主面板）
                if let Ok(mut a) = app.try_borrow_mut() {
                    if a.ui.events_on && a.events.is_some() {
                        a.open_events(None, None);
                    } else {
                        a.sync_now();
                        a.show_panel();
                    }
                }
                return Some(0);
            }
            let Ok(mut a) = app.try_borrow_mut() else { return Some(0) };
            if lp == 0x0202 {
                // 左键抬起：切换显隐（刚因点击托盘失活隐藏的不再弹出）
                let recent = a.last_hide.map_or(false, |t| t.elapsed().as_millis() < 300);
                if a.visible {
                    a.hide_panel();
                } else if !recent {
                    a.sync_now();
                    a.show_panel();
                }
            }
            Some(0)
        }
        WM_MOUSEMOVE => {
            let mut a = app.borrow_mut();
            if a.dragging {
                let mut pt = Point::default();
                unsafe { GetCursorPos(&mut pt) };
                let dx = pt.x - a.drag_cursor.0;
                let dy = pt.y - a.drag_cursor.1;
                unsafe {
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        a.drag_win.0 + dx,
                        a.drag_win.1 + dy,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                return Some(0);
            }
            if !a.tracking {
                let mut tme = TrackMouseEventArg {
                    cb_size: std::mem::size_of::<TrackMouseEventArg>() as u32,
                    flags: TME_LEAVE,
                    hwnd_track: hwnd,
                    hover_time: 0,
                };
                unsafe { TrackMouseEvent(&mut tme) };
                a.tracking = true;
            }
            let (px, py) = lp_xy(lparam);
            let sc = a.scale;
            a.sync_now();
            a.ui.pointer_move(px as f32 / sc, py as f32 / sc);
            a.flush_acts();
            Some(0)
        }
        WM_MOUSELEAVE => {
            let mut a = app.borrow_mut();
            a.tracking = false;
            if !a.dragging {
                a.ui.pointer_leave();
            }
            None
        }
        WM_LBUTTONDOWN => {
            let mut a = app.borrow_mut();
            let (px, py) = lp_xy(lparam);
            let sc = a.scale;
            let (lx, ly) = (px as f32 / sc, py as f32 / sc);
            a.sync_now();
            if a.ui.hit(lx, ly) == Some(Hot::Titlebar) && !a.dragging {
                let mut pt = Point::default();
                unsafe { GetCursorPos(&mut pt) };
                let mut rc = WinRect::default();
                unsafe { GetWindowRect(hwnd, &mut rc) };
                a.dragging = true;
                a.ui.dragging = true;
                a.drag_cursor = (pt.x, pt.y);
                a.drag_win = (rc.left, rc.top);
                a.ui.down = Some(Hot::Titlebar);
                a.ui.pointer = (lx, ly);
                a.ui.hover = Some(Hot::Titlebar);
                unsafe { SetCapture(hwnd) };
            } else {
                a.ui.mouse_down(lx, ly);
                a.flush_acts();
            }
            Some(0)
        }
        WM_LBUTTONUP => {
            let mut a = app.borrow_mut();
            let (px, py) = lp_xy(lparam);
            let sc = a.scale;
            let (lx, ly) = (px as f32 / sc, py as f32 / sc);
            a.sync_now();
            let was_drag = a.dragging;
            a.dragging = false;
            a.ui.dragging = false;
            if was_drag {
                a.ui.down = None;
                unsafe { ReleaseCapture() };
                a.ui.pointer_move(lx, ly);
            } else {
                a.ui.mouse_up(lx, ly);
            }
            a.flush_acts();
            Some(0)
        }
        WM_RBUTTONUP => {
            let (px, py) = lp_xy(lparam);
            let date = {
                let mut a = app.borrow_mut();
                let sc = a.scale;
                let (lx, ly) = (px as f32 / sc, py as f32 / sc);
                a.sync_now();
                a.ui.pointer_move(lx, ly);
                match a.ui.hit(lx, ly) {
                    Some(Hot::Cell(i)) => a.ui.cells.get(i).map(|c| c.date),
                    _ => None,
                }
            };
            let Some(d) = date else { return None };
            {
                let mut a = app.borrow_mut();
                a.ui.select_date(d);
            }
            show_ctx_menu(app, hwnd, d);
            Some(0)
        }
        WM_MOUSEWHEEL => {
            let mut a = app.borrow_mut();
            a.sync_now();
            let delta = (((wparam >> 16) & 0xffff) as i16) as f32;
            if a.ui.settings_wheel(delta) {
                a.flush_acts();
                wake_ui();
            }
            Some(0)
        }
        WM_SETCURSOR => {
            if (lparam & 0xffff) == 1 {
                let mut a = app.borrow_mut();
                a.sync_now();
                let cur = a.cursor();
                unsafe { SetCursor(cur) };
                NEED_PAINT.store(false, Ordering::Relaxed);
                return Some(1);
            }
            None
        }
        WM_KEYDOWN => {
            let mut a = app.borrow_mut();
            a.sync_now();
            let vk = wparam as u32;
            let handled = a.ui.key_down(vk);
            a.flush_acts();
            if handled {
                Some(0)
            } else if vk == 0x1B {
                // 无浮层可关闭时，Esc 收起面板（驻留托盘）
                a.hide_panel();
                Some(0)
            } else {
                NEED_PAINT.store(false, Ordering::Relaxed);
                None
            }
        }
        WM_CHAR => {
            let mut a = app.borrow_mut();
            a.sync_now();
            if let Some(ch) = char::from_u32(wparam as u32) {
                a.ui.char_input(ch);
                a.flush_acts();
            }
            Some(0)
        }
        WM_TIMER => {
            // 守卫定时器：鼠标按下且位于面板外 → 自动收起（比等待失活更可靠）
            if wparam == 2 {
                if FILE_DIALOG_OPEN.load(Ordering::Relaxed) != 0 {
                    return None;
                }
                if let Ok(mut a) = app.try_borrow_mut() {
                    // 延迟重试删除皮肤图片副本：先清位图缓存释放句柄，再尝试删除，最多重试 ~3 秒
                    if !a.pending_skin_deletes.is_empty() {
                        zhishi_calendar::ui::clear_skin_bitmap_cache();
                        a.pending_skin_deletes.retain_mut(|(path, tries)| {
                            if !path.exists() || std::fs::remove_file(&*path).is_ok() {
                                false
                            } else {
                                *tries += 1;
                                *tries < 50
                            }
                        });
                    }
                    if a.visible && !a.dragging {
                        let hwnd = a.hwnd;
                        let mut pt = Point::default();
                        unsafe { GetCursorPos(&mut pt) };
                        let mut rc = WinRect::default();
                        unsafe { GetWindowRect(hwnd, &mut rc) };
                        let inside = pt.x >= rc.left && pt.x < rc.right && pt.y >= rc.top && pt.y < rc.bottom;
                        if !inside {
                            let lb = unsafe { GetAsyncKeyState(1) } as u16 & 0x8000 != 0;
                            let rb = unsafe { GetAsyncKeyState(2) } as u16 & 0x8000 != 0;
                            let mb = unsafe { GetAsyncKeyState(4) } as u16 & 0x8000 != 0;
                            if lb || rb || mb {
                                a.hide_panel();
                            }
                        }
                    }
                }
                // 守卫定时器只检测点击是否落在面板外，本身不改变画面
                NEED_PAINT.store(false, Ordering::Relaxed);
            }
            None
        }
        WM_APP_TICK | WM_APP_NET => Some(0),
        WM_KEYUP | WM_SYSKEYUP | WM_IME_STARTCOMPOSITION | WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION | WM_IME_SETCONTEXT | WM_IME_NOTIFY | WM_IME_CONTROL | WM_IME_COMPOSITIONFULL | WM_IME_SELECT | WM_IME_CHAR | WM_IME_REQUEST => {
            NEED_PAINT.store(false, Ordering::Relaxed);
            None
        }
        _ => None,
    }
}

/// 同一 UI 线程共享的 DirectComposition 基础设施：一个 DispatcherQueue + 一个 Compositor + 一个 GraphicsDevice，
/// 供主面板、记事窗口、提醒弹窗各自的 CompositionHost 复用。
struct CompositionShared {
    // _queue 声明在最前：保证最后析构（其余合成对象先释放）
    _queue: Option<windows_composition::DispatcherQueueController>,
    compositor: windows_composition::Compositor,
    graphics: windows_composition::CompositionGraphicsDevice,
}

impl CompositionShared {
    fn new(device: &GpuDevice) -> windows_canvas::Result<Self> {
        use windows_composition::{Compositor, DispatcherQueueController};
        zhishi_calendar::ui::ensure_thread_com();
        let queue = DispatcherQueueController::create_on_current_thread().ok();
        let compositor = Compositor::new()?;
        let graphics = device.create_graphics_device(&compositor)?;
        Ok(Self {
            _queue: queue,
            compositor,
            graphics,
        })
    }
}

/// 无边框窗口 DirectComposition 透明圆角呈现宿主：内容直接以预乘 alpha 提交给桌面合成器，
/// 圆角外部像素 alpha=0 真透明，Win10/Win11 圆角形状完全一致，无 DWM 圆角裁切错位。
struct CompositionHost {
    _compositor: windows_composition::Compositor,
    _target: windows_composition::DesktopWindowTarget,
    _sprite: windows_composition::SpriteVisual,
    surface: windows_composition::CompositionDrawingSurface,
    _brush: windows_composition::CompositionSurfaceBrush,
}

impl CompositionHost {
    fn new(shared: &CompositionShared, window: &Window, px_w: u32, px_h: u32) -> windows_canvas::Result<Self> {
        use windows_composition::{BorderMode, SurfaceStretch};
        let compositor = &shared.compositor;
        let target = compositor.create_desktop_window_target(window, false)?;
        let sprite = compositor.create_sprite_visual();
        sprite.set_size(px_w as f32, px_h as f32);
        sprite.set_border_mode(BorderMode::Soft);
        target.set_root(&sprite);
        let surface = shared.graphics.create_drawing_surface(px_w as f32, px_h as f32)?;
        surface.resize(px_w as i32, px_h as i32)?;
        let brush = compositor.create_surface_brush(&surface);
        brush.set_stretch(SurfaceStretch::None);
        sprite.set_brush(&brush);
        Ok(Self {
            _compositor: shared.compositor.clone(),
            _target: target,
            _sprite: sprite,
            surface,
            _brush: brush,
        })
    }

    fn resize(&mut self, px_w: u32, px_h: u32) -> bool {
        if self.surface.resize(px_w as i32, px_h as i32).is_ok() {
            self._sprite.set_size(px_w as f32, px_h as f32);
            true
        } else {
            false
        }
    }

    fn draw_with(&self, scale: f32, f: impl FnOnce(&windows_canvas::DrawingSession<'_>)) -> windows_canvas::Result<()> {
        use windows_canvas::{CanvasCompositionExt, ColorF};
        self.surface.draw(|s| {
            let cur = s.transform();
            let mut m = Matrix3x2::scale(scale, scale);
            m.m31 = cur.m31 * scale;
            m.m32 = cur.m32 * scale;
            s.set_transform(&m);
            s.clear(ColorF::new(0.0, 0.0, 0.0, 0.0));
            f(s);
            Ok(())
        })?;
        Ok(())
    }
}

fn run() -> windows_canvas::Result<()> {
    // `zhishi-calendar.exe --exit`：安装包 / 更新流程用来请正在运行的实例正常退出（还原时钟并卸载钩子）
    if std::env::args().any(|a| a == "--exit") {
        let title = wide16("知时日历");
        let w = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
        if !w.is_null() {
            unsafe { PostMessageW(w, WM_APP_EXIT, 0, 0) };
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        return Ok(());
    }
    // `zhishi-calendar.exe --reload`：请正在运行的实例立即重读磁盘上的 config.json 与 notes.json 后退出
    if std::env::args().any(|a| a == "--reload") {
        broadcast_reload();
        std::thread::sleep(std::time::Duration::from_millis(80));
        return Ok(());
    }
    update::cleanup_stale_files();
    let show_msg = unsafe { RegisterWindowMessageW(wide16("ZhishiCalendarShow").as_ptr()) };
    SHOW_MSG.store(show_msg, Ordering::Relaxed);
    let taskbar_created = unsafe { RegisterWindowMessageW(wide16("TaskbarCreated").as_ptr()) };
    TASKBAR_CREATED_MSG.store(taskbar_created, Ordering::Relaxed);
    let reload_msg = unsafe { RegisterWindowMessageW(wide16(RELOAD_MSG_NAME).as_ptr()) };
    RELOAD_MSG.store(reload_msg, Ordering::Relaxed);
    // 单实例：已有实例则唤醒其显示并退出（ZHISHI_DATA 隔离的测试实例允许多开，不打扰真实实例）
    let mutex_suffix = std::env::var("ZHISHI_MUTEX_SUFFIX").unwrap_or_default();
    if std::env::var_os("ZHISHI_DATA").is_none() {
        let mutex_name = wide16(&format!("Local\\ZhishiCalendar_SingleInstance{mutex_suffix}"));
        unsafe { SetLastError(0) };
        let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr()) };
        if !mutex.is_null() && unsafe { GetLastError() } == 183 {
            unsafe { PostMessageW(0xFFFF as *mut c_void, show_msg, 0, 0) };
            return Ok(());
        }
    }
    let sys_scale = dpi_scale(unsafe { GetDpiForSystem() });
    let t0 = Instant::now();
    let (today, hms) = now_parts();
    // 节假日：先应用本地缓存（如有），缺失或未覆盖下一年时再后台拉取一次
    let need_holiday = holiday::init(today.y);
    let mut ui = Ui::new(today, hms);
    let mut cfg = store::load();
    cfg.chime.normalize();
    normalize_cfg_skin(&mut cfg);
    ui.chime = cfg.chime.clone();
    ui.tray_icon = cfg.tray_icon.unwrap_or(true);
    ui.glass = cfg.glass;
    zhishi_calendar::ui::set_glass_enabled(cfg.glass);
    ui.default_time = cfg.default_time.clone().unwrap_or_else(|| "09:00".into());
    // 布局：自动=屏幕可用高度不足时使用左右布局；竖版 / 左右 按用户偏好
    ui.layout = store::layout_index(&cfg.layout);
    ui.landscape = match ui.layout {
        1 => false,
        2 => true,
        _ => work_area_h_logical(sys_scale) < H as f32 + 24.0,
    };
    let mock_mode = std::env::var("ZHISHI_MOCK").is_ok();
    // 开机启动：默认开启，可在设置中关闭
    if cfg.auto_start.is_none() {
        cfg.auto_start = Some(true);
        store::save(&cfg);
    }
    let auto_start = cfg.auto_start.unwrap_or(true);
    if std::env::var_os("ZHISHI_DATA").is_none() {
        store::set_auto_start(auto_start);
    }
    ui.auto_start = auto_start;
    normalize_cfg_skin(&mut cfg);
    let mode = theme::theme_index(&cfg.theme);
    let base = theme::theme_index(cfg.custom_base.as_deref().unwrap_or("system"));
    theme::apply_appearance(mode, base);
    ui.theme = mode;
    sync_skin_globals(&cfg);
    sync_style_globals(&cfg);
    if mock_mode {
        // 验收/调试：用内置模拟数据展示完整天气 UI
        ui.wx = WxView::Ok(zhishi_calendar::wx::mock());
    } else if cfg.is_city() {
        ui.wx_mode = WxMode::City;
        if let Some(c) = &cfg.city {
            ui.city_name = c.name.clone();
        }
        ui.wx = WxView::Loading {
            city: ui.city_name.clone(),
        };
    } else {
        ui.wx_mode = WxMode::Auto;
    }
    ui.pop.start = Some(0.0);
    ui.al_anim.start = Some(0.0);
    let (tx, rx) = channel::<NetMsg>();
    let app = Rc::new(RefCell::new(App {
        ui,
        t0,
        hwnd: std::ptr::null_mut(),
        scale: sys_scale,
        cur_dpi: 0,
        dragging: false,
        drag_cursor: (0, 0),
        drag_win: (0, 0),
        tracking: false,
        timer_ms: 0,
        panel_w: W as f32,
        panel_h: H as f32,
        cfg,
        cfg_sig: store::file_sig(&store::config_path()),
        notes_sig: store::file_sig(&store::notes_path()),
        city: api::default_city(),
        mock_mode,
        tx,
        rx,
        seq_wx: 0,
        seq_geo: 0,
        seq_search: 0,
        last_fetch: None,
        wx_loading: false,
        visible: false,
        was_active: false,
        last_hide: None,
        last_toggle: None,
        clock_dll: std::ptr::null_mut(),
        clock_install: None,
        clock_uninstall: None,
        clock_detach: None,
        clock_hook: 0,
        last_clock_check: -100.0,
        last_theme_check: None,
        events: None,
        ev_range: None,
        ev: {
            let mut e = EvUi::new();
            e.today = today;
            e.hms = hms;
            e
        },
        ev_hwnd: std::ptr::null_mut(),
        ev_dragging: false,
        ev_drag_cursor: (0, 0),
        ev_drag_win: (0, 0),
        ev_tracking: false,
        ev_positioned: false,
        ev_topmost: false,
        pop: {
            let mut e = EvUi::new();
            e.today = today;
            e.hms = hms;
            e
        },
        pop_hwnd: std::ptr::null_mut(),
        pop_showing: false,
        pop_tracking: false,
        pop_scale: sys_scale,
        ev_scale: sys_scale,
        last_tick_min: None,
        pending_audio_pick: false,
        pending_skin_pick: false,
        pending_skin_deletes: Vec::new(),
        ev_tip_key: None,
        quitting: false,
        update_zip: None,
        update_started: false,
        stale_detach_tries: 0,
    }));
    let app_msg = app.clone();
    let window = Window::new("知时日历")
        .client_size(dpi_pixels(W, sys_scale), dpi_pixels(H, sys_scale))
        .style(WS_POPUP)
        .ex_style(WS_EX_TOPMOST | WS_EX_TOOLWINDOW)
        .visible(false)
        .on_message(move |hwnd, msg, wparam, lparam| handle_message(&app_msg, hwnd, msg, wparam, lparam))
        .create()?;

    // 记事独立窗口：无边框工具窗，初始隐藏；与主窗口共用同一线程消息循环
    let app_ev_msg = app.clone();
    let ev_window = Window::new("知时日历 · 记事")
        .client_size(
            dpi_pixels(evui::WIN_W.round() as i32, sys_scale),
            (evui::WIN_H * sys_scale).round() as i32,
        )
        .style(WS_POPUP)
        .ex_style(WS_EX_TOOLWINDOW)
        .visible(false)
        .quit_on_close(false)
        .on_message(move |hwnd, msg, wparam, lparam| {
            handle_ev_message(&app_ev_msg, hwnd, msg, wparam, lparam)
        })
        .create()?;
    let ev_hwnd = ev_window.hwnd() as usize;
    unsafe {
        // 记事窗口：交由 DirectComposition 逐像素透明圆角呈现，DWM 不再二次圆角，去掉系统 1px 边框
        let pref: u32 = 1;
        DwmSetWindowAttribute(ev_hwnd as *mut c_void, 33, &pref as *const u32 as *const c_void, 4);
        let none: u32 = 0xFFFF_FFFE;
        DwmSetWindowAttribute(ev_hwnd as *mut c_void, 34, &none as *const u32 as *const c_void, 4);
    }

    // 到点提醒独立小窗口：无边框、不抢焦点、置顶；仅在提醒时显示
    let app_pop_msg = app.clone();
    let pop_window = Window::new("知时日历 · 提醒")
        .client_size(
            dpi_pixels(evui::POPUP_W.round() as i32, sys_scale).max(1),
            (186.0 * sys_scale).round().max(1.0) as i32,
        )
        .style(WS_POPUP)
        .ex_style(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE)
        .visible(false)
        .quit_on_close(false)
        .on_message(move |hwnd, msg, wparam, lparam| {
            handle_pop_message(&app_pop_msg, hwnd, msg, wparam, lparam)
        })
        .create()?;
    let pop_hwnd = pop_window.hwnd() as usize;
    unsafe {
        // 提醒弹窗同样走 DirectComposition 透明圆角，DWM 不再二次圆角，去掉系统 1px 边框
        let pref: u32 = 1;
        DwmSetWindowAttribute(pop_hwnd as *mut c_void, 33, &pref as *const u32 as *const c_void, 4);
        let none: u32 = 0xFFFF_FFFE;
        DwmSetWindowAttribute(pop_hwnd as *mut c_void, 34, &none as *const u32 as *const c_void, 4);
    }

    let hwnd = window.hwnd() as usize;
    unsafe {
        // DWMWA_WINDOW_CORNER_PREFERENCE=33, DWMWCP_DONOTROUND=1：圆角完全由 DirectComposition alpha 决定，DWM 不裁角
        let pref: u32 = 1;
        DwmSetWindowAttribute(hwnd as *mut c_void, 33, &pref as *const u32 as *const c_void, 4);
        // DWMWA_BORDER_COLOR=34, DWMWA_COLOR_NONE（去掉 1px 系统描边）
        let none: u32 = 0xFFFF_FFFE;
        DwmSetWindowAttribute(hwnd as *mut c_void, 34, &none as *const u32 as *const c_void, 4);
    }
    let mut cur_dpi = unsafe { GetDpiForWindow(hwnd as *mut c_void) };
    if cur_dpi == 0 {
        cur_dpi = unsafe { GetDpiForSystem() };
    }
    let scale = dpi_scale(cur_dpi);
    // 主面板高度上限：当前显示器可用工作区高度（上下各留 8px 边距），超出部分由设置页内部滚动承载
    zhishi_calendar::ui::set_max_panel_h(work_area_h_logical(scale) - 16.0);
    APP_HWND.store(hwnd as isize, Ordering::Relaxed);
    // 低级鼠标钩子：拦截任务栏时钟区域点击（Win10/Win11 通用，不依赖时钟窗口消息）
    let mhook = unsafe {
        SetWindowsHookExW(
            14, // WH_MOUSE_LL
            (ll_mouse_proc as unsafe extern "system" fn(i32, usize, isize) -> isize) as usize,
            GetModuleHandleW(std::ptr::null()),
            0,
        )
    };
    MOUSE_HOOK.store(mhook, Ordering::Relaxed);
    if app.borrow().ui.tray_icon {
        add_tray_icon(hwnd as *mut c_void);
    }
    {
        let mut a = app.borrow_mut();
        a.hwnd = hwnd as *mut c_void;
        a.ev_hwnd = ev_hwnd as *mut c_void;
        a.pop_hwnd = pop_hwnd as *mut c_void;
        a.cur_dpi = cur_dpi;
        a.scale = scale;
        a.ev_scale = scale;
        // 「记事」插件：仅当用户在设置中启用过才加载 DLL；加载失败自动回退为关闭
        if a.cfg.events_enabled {
            match plugins::Events::load() {
                Some(ev) => {
                    a.ui.ev_mem = plugins::mem_label(ev.dll_bytes);
                    a.events = Some(ev);
                    a.ui.events_on = true;
                    a.ev_sync_info();
                    a.ev_push_settings();
                }
                None => {
                    a.cfg.events_enabled = false;
                    a.save_cfg();
                }
            }
        }
        a.ev_refresh_counts(true);
        if !a.mock_mode {
            if a.cfg.is_city() {
                let c = a.cfg.city.clone().unwrap_or_else(api::default_city);
                a.request_wx(c);
            } else {
                a.request_locate();
            }
        }
        // 启动后后台检查更新（测试可用 ZHISHI_NO_UPDATE=1 关闭；商店版内部直接跳过）
        if std::env::var("ZHISHI_NO_UPDATE").is_err() {
            a.request_update_check();
        }
        if need_holiday && std::env::var("ZHISHI_NO_HOLIDAY").is_err() {
            a.request_holiday_check();
        }
    }
    // 默认走 WARP 软渲染（内存远低于硬件 D3D11）；ZHISHI_GPU=1 时启用硬件设备（调试用）。
    let device = if std::env::var("ZHISHI_GPU").is_ok() {
        GpuDevice::new_or_warp()?
    } else {
        GpuDevice::new_warp()?
    };
    let painter = Painter::new(&device);

    let (init_w, init_h) = {
        let a = app.borrow();
        (a.ui.panel_w(), zhishi_calendar::ui::panel_height(&painter, &a.ui))
    };
    app.borrow_mut().panel_w = init_w;
    app.borrow_mut().panel_h = init_h;
    let want_w = dpi_pixels(init_w.round() as i32, scale);
    let want_h = (init_h * scale).round() as i32;
    let (cw, ch) = window.client_size();
    if (cw, ch) != (want_w, want_h) {
        unsafe {
            SetWindowPos(
                hwnd as *mut c_void,
                std::ptr::null_mut(),
                0,
                0,
                want_w,
                want_h,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
    }
    let comp_shared = CompositionShared::new(&device)?;
    let mut main_host = CompositionHost::new(&comp_shared, &window, want_w as u32, want_h as u32)?;
    let ev_px_w = dpi_pixels(evui::WIN_W.round() as i32, scale) as u32;
    let ev_px_h = (evui::WIN_H * scale).round() as u32;
    let mut ev_host = CompositionHost::new(&comp_shared, &ev_window, ev_px_w, ev_px_h)?;
    let pop_px_w = dpi_pixels(evui::POPUP_W.round() as i32, scale).max(1) as u32;
    let pop_px_h = (186.0 * scale).round().max(1.0) as u32;
    let mut pop_host = CompositionHost::new(&comp_shared, &pop_window, pop_px_w, pop_px_h)?;
    let mut pop_host_size = (pop_px_w, pop_px_h);
    {
        let mut a = app.borrow_mut();
        a.panel_h = init_h;
        // 常驻托盘：默认不显示面板，点击任务栏时钟/托盘图标时才弹出（调试可用 ZHISHI_SHOW=1）
        if std::env::var("ZHISHI_SHOW").is_ok() {
            a.show_panel();
        }
        // 调试/验收：启动即打开记事窗口（ZHISHI_OPEN_EVENTS=1）
        if std::env::var("ZHISHI_OPEN_EVENTS").is_ok() {
            a.open_events(None, None);
        }
    }

    // 计时线程：每秒唤醒重绘一次；启动后 3s 与之后每 60s 裁剪工作集。
    // 若设置了 ZHISHI_NOW（截图调试），不启动时钟线程。
    if std::env::var("ZHISHI_NOW").is_err() {
        std::thread::Builder::new()
            .stack_size(64 * 1024)
            .spawn(move || {
                let mut last = 255u16;
                let mut ticks: u32 = 0;
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    let mut st = SystemTime::default();
                    unsafe { GetLocalTime(&mut st) };
                    if st.second != last {
                        last = st.second;
                        ticks += 1;
                        unsafe { PostMessageW(hwnd as *mut c_void, WM_APP_TICK, 0, 0) };
                        if ticks == 3 || ticks % 60 == 0 {
                            trim_working_set();
                        }
                    }
                }
            })
            .ok();
    }

    let app_draw = app.clone();
    let mut caches_released = false;
    let mut ev_dpi_last: u32 = 0;
    run_with(move || {
        // 本帧是否真正重绘（跳过输入法/TSF 无关消息与线程消息，避免 Present 等垂直同步阻塞消息循环）
        let mut need_paint = NEED_PAINT.swap(false, Ordering::Relaxed);
        // 记事窗口 DPI：跟随所在显示器缩放调整窗口与交换链
        let ev_dpi = unsafe { GetDpiForWindow(ev_hwnd as *mut c_void) };
        if ev_dpi != 0 && ev_dpi != ev_dpi_last {
            let es = dpi_scale(ev_dpi);
            app_draw.borrow_mut().ev_scale = es;
            let ew = dpi_pixels(evui::WIN_W.round() as i32, es);
            let eh = (evui::WIN_H * es).round() as i32;
            unsafe {
                SetWindowPos(
                    ev_hwnd as *mut c_void,
                    std::ptr::null_mut(),
                    0,
                    0,
                    ew,
                    eh,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            if ev_host.resize(ew as u32, eh as u32) {
                ev_dpi_last = ev_dpi;
            }
        }
        // DPI 变化处理
        let dpi = unsafe { GetDpiForWindow(hwnd as *mut c_void) };
        if dpi != 0 && dpi != cur_dpi {
            let new_scale = dpi_scale(dpi);
            zhishi_calendar::ui::set_max_panel_h(work_area_h_logical(new_scale) - 16.0);
            let logical_w = app_draw.borrow().panel_w;
            let logical_h = app_draw.borrow().panel_h;
            let (pw, ph) = (dpi_pixels(logical_w.round() as i32, new_scale), (logical_h * new_scale).round() as i32);
            unsafe {
                SetWindowPos(
                    hwnd as *mut c_void,
                    std::ptr::null_mut(),
                    0,
                    0,
                    pw,
                    ph,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            if main_host.resize(pw as u32, ph as u32) {
                cur_dpi = dpi;
                app_draw.borrow_mut().scale = new_scale;
                need_paint = true;
            }
        }

        let now = app_draw.borrow().now();
        // 布局选择：自动=可用高度不足时左右；竖版/左右=按用户偏好（不再因打开设置页切回竖版）
        {
            let mut a = app_draw.borrow_mut();
            let land = a.landscape_for(a.ui.layout);
            if a.ui.landscape != land {
                a.ui.landscape = land;
                a.ui.pointer_leave();
                a.ui.hover = None;
            }
        }
        // 尺寸自适应：宽度随布局变化、高度随内容增长；以右下角为锚点（仅在主面板可见时计算，隐藏时不测量）
        let need_size = if app_draw.borrow().visible {
            let a = app_draw.borrow();
            let w = a.ui.panel_w();
            let h = zhishi_calendar::ui::panel_height(&painter, &a.ui);
            if (w - a.panel_w).abs() > 0.01 || (h - a.panel_h).abs() > 0.01 {
                Some((w, h))
            } else {
                None
            }
        } else {
            None
        };
        if let Some((need_w, need_h)) = need_size {
            let mut a = app_draw.borrow_mut();
            let px_w = dpi_pixels(need_w.round() as i32, a.scale);
            let px_h = (need_h * a.scale).round() as i32;
            let mut rc = WinRect::default();
            unsafe { GetWindowRect(hwnd as *mut c_void, &mut rc) };
            unsafe {
                SetWindowPos(
                    hwnd as *mut c_void,
                    std::ptr::null_mut(),
                    rc.right - px_w,
                    rc.bottom - px_h,
                    px_w,
                    px_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            if main_host.resize(px_w as u32, px_h as u32) {
                need_paint = true;
            }
            a.panel_w = need_w;
            a.panel_h = need_h;
        }
        // 面板隐藏一段时间后释放渲染缓存并裁剪工作集；重新显示时按需重建
        {
            let hidden = {
                let a = app_draw.borrow();
                !a.visible
                    && !a.ev.opened
                    && a.last_hide.is_some_and(|t| t.elapsed().as_secs_f32() >= 20.0)
            };
            if !hidden {
                caches_released = false;
            } else if !caches_released {
                painter.release_caches();
                trim_working_set();
                caches_released = true;
            }
        }
        {
            let mut a = app_draw.borrow_mut();
            a.drain_net();
            // 刷新时钟与跨天状态
            let (today, hms) = now_parts();
            let date_changed = today != a.ui.today;
            a.ui.hms = hms;
            if date_changed {
                let was_today = a.ui.selected == a.ui.today;
                a.ui.today = today;
                if was_today {
                    a.ui.selected = today;
                    a.ui.view_y = today.y;
                    a.ui.view_m = today.m;
                }
                a.ui.rebuild();
            }
            a.ui.step(now);
            if a.visible && a.ui.animating(now) {
                need_paint = true;
            }
            if date_changed {
                need_paint = true;
            }
            // 试听自然播放结束：复位按钮并关闭 MCI 设备
            if a.ui.sound_playing && now >= a.ui.sound_until {
                a.ui.sound_playing = false;
                mci_close();
                need_paint = true;
            }
            // 记事窗口是否前台激活：非前台时暂停光标闪烁动画（由宿主按帧同步）
            a.ev.active = unsafe { GetForegroundWindow() == ev_hwnd as *mut c_void };
            a.ev.set_today(today);
            a.ev.hms = hms;
            a.ev.now = now;
            a.pop.set_today(today);
            a.pop.hms = hms;
            a.pop.now = now;
            a.flush_acts();
            a.flush_ev_acts();
            a.flush_pop_acts();
            a.ev_refresh_counts(false);
            a.ev_sync_tip();
            a.ev_tick();
            // 手动重载按钮的「已重载」反馈动画期间持续重绘，结束后恢复常态
            if (a.ui.cfg_reload_flash_until > 0.0 && a.ui.now < a.ui.cfg_reload_flash_until + 1.0)
                || (a.ui.notes_reload_flash_until > 0.0 && a.ui.now < a.ui.notes_reload_flash_until + 1.0)
            {
                need_paint = true;
            }
            // 到点弹窗已关闭：窗口若仍开着，退出临时置顶
            if a.ev_topmost && a.ev.popup.is_none() {
                a.ev_topmost = false;
                let h = a.ev_hwnd;
                if !h.is_null() && a.ev.opened {
                    unsafe {
                        SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    }
                }
            }
            if now - a.last_clock_check >= 3.0 {
                a.ensure_clock(now);
            }
            // 跟随系统外观（自动模式，或自定义模式以自动为明暗基准）：每 2 秒检查一次系统深浅色
            if theme::follows_system() && a.last_theme_check.is_none_or(|t| t.elapsed().as_secs() >= 2) {
                a.last_theme_check = Some(Instant::now());
                if theme::refresh_system_dark() {
                    need_paint = true;
                }
            }
            // 每 30 分钟自动刷新一次天气
            if !a.mock_mode
                && !a.wx_loading
                && a.last_fetch.is_none_or(|t| t.elapsed().as_secs() >= 1800)
            {
                let city = a.city.clone();
                a.request_wx(city);
            }
        }

        // 自定义提示音：选择文件需要模态消息循环，放在 App 借用释放后执行
        if app_draw.borrow().pending_audio_pick {
            app_draw.borrow_mut().pending_audio_pick = false;
            let owner = app_draw.borrow().hwnd;
            let picked = {
                let _scope = FileDialogScope::enter();
                pick_audio_dialog(owner)
            };
            if let Some(path) = picked {
                let mut a = app_draw.borrow_mut();
                a.ui.chime.add_file(&path);
                a.cfg.chime = a.ui.chime.clone();
                a.save_cfg();
                a.ev_push_settings();
                let chime_now = a.ui.chime.clone();
                if let Some(st) = &mut a.ui.settings {
                    st.chime = chime_now;
                }
                wake_ui();
            }
        }

        // 自定义皮肤图片：模态文件选择框在 App 借用释放后执行
        if app_draw.borrow().pending_skin_pick {
            app_draw.borrow_mut().pending_skin_pick = false;
            let owner = app_draw.borrow().hwnd;
            let picked = {
                let _scope = FileDialogScope::enter();
                pick_skin_dialog(owner)
            };
            // 模态框关闭后把焦点交回主面板（保持皮肤页可见，便于立即预览或看到错误提示）
            unsafe {
                if IsWindowVisible(owner as *mut c_void) != 0 {
                    SetForegroundWindow(owner as *mut c_void);
                }
            }
            if let Some(path) = picked {
                let mut a = app_draw.borrow_mut();
                match a.apply_skin_image(&path) {
                    Ok(()) => {
                        a.ui.skin_err = None;
                        wake_ui();
                    }
                    Err(err) => {
                        a.ui.skin_err = Some(err);
                        wake_ui();
                    }
                }
            }
        }

        // 主面板隐藏、或被记事/提醒窗口盖住（非前台）时跳过绘制：
        // Present 会等待垂直同步，多余的一帧会显著拖慢记事窗口的输入响应。
        let main_draw = {
            let a = app_draw.borrow();
            a.visible && {
                let fg = unsafe { GetForegroundWindow() };
                !((a.ev.opened && fg == a.ev_hwnd) || fg == a.pop_hwnd)
            }
        };
        if main_draw && need_paint {
            let a = app_draw.borrow();
            main_host.draw_with(a.scale, |s| zhishi_calendar::ui::draw(&painter, s, &a.ui))?;
        }
        // 记事独立窗口：仅当打开且本帧内容确有变化时绘制（关闭后不占用 GPU 绘制）
        if app_draw.borrow().ev.opened && need_paint {
            let mut a = app_draw.borrow_mut();
            let sc = a.ev_scale;
            let ev = &mut a.ev;
            ev_host.draw_with(sc, |s| ev.draw(&painter, s))?;
        }
        // 测试状态快照只在帧末统一导出：保证 settings_open、徽标与 hots 均来自本帧重绘后的同一状态，
        // 避免在 handle_message 入口先导出「新开关状态 + 旧热区列表」的不一致中间帧。
        if need_paint {
            if let Ok(a) = app_draw.try_borrow() {
                maybe_dump_state(&a);
            }
        }

        // 到点提醒独立弹窗：按内容尺寸与 DPI 调整窗口（工作区居中），仅在显示时绘制
        {
            let pop_info = {
                let mut a = app_draw.borrow_mut();
                if a.pop_showing && a.pop.popup.is_some() {
                    let d = unsafe { GetDpiForWindow(pop_hwnd as *mut c_void) };
                    if d != 0 {
                        let ds = dpi_scale(d);
                        if (ds - a.pop_scale).abs() > 0.001 {
                            a.pop_scale = ds;
                        }
                    }
                    let sc = a.pop_scale;
                    a.pop
                        .popup
                        .as_ref()
                        .map(|p| (sc, evui::EvUi::popup_card_size(p)))
                } else {
                    None
                }
            };
            if let Some((sc, (wl, hl))) = pop_info {
                let pw = (wl * sc).round().max(1.0) as i32;
                let ph = (hl * sc).round().max(1.0) as i32;
                if pop_host_size != (pw as u32, ph as u32) {
                    let mut rc = WinRect::default();
                    unsafe {
                        SystemParametersInfoW(0x0030 /*SPI_GETWORKAREA*/, 0, &mut rc as *mut WinRect as *mut c_void, 0);
                    }
                    let (x, y) = popup_origin(&rc, pw, ph);
                    unsafe {
                        SetWindowPos(pop_hwnd as *mut c_void, HWND_TOPMOST, x, y, pw, ph, SWP_NOACTIVATE);
                    }
                    if pop_host.resize(pw as u32, ph as u32) {
                        pop_host_size = (pw as u32, ph as u32);
                    }
                }
                let mut a = app_draw.borrow_mut();
                if a.pop_showing && a.pop.popup.is_some() {
                    let pop = &mut a.pop;
                    pop_host.draw_with(sc, |s| pop.draw_popup_window(&painter, s))?;
                }
            }
        }

        // 动画期间以 ~60fps 重绘；记事窗口仅在下一次光标闪烁/提示消隐时刻刷新；静止时停表
        let delay = {
            let a = app_draw.borrow();
            if a.visible && a.ui.animating(now) {
                15
            } else if a.visible && a.ui.sound_playing {
                // 试听中：在结束时刻精确唤醒，其余时间最多每 0.5s 刷新一次
                let rem = ((a.ui.sound_until - now) * 1000.0).ceil().max(16.0) as u32;
                rem.min(500)
            } else if a.ev.opened {
                a.ev.anim_delay_ms()
            } else {
                0
            }
        };
        app_draw.borrow_mut().set_timer(delay);
        Ok(false)
    })?;
    zhishi_calendar::ui::clear_skin_bitmap_cache();
    Ok(())
}

fn main() {
    // 更新助手模式：`zhishi-calendar.exe --apply-update <zip> <target_dir> <pid>`
    if let Some(code) = update::maybe_run_helper() {
        std::process::exit(code);
    }
    let result = if let Ok(path) = std::env::var("ZHISHI_CAPTURE") {
        capture(&path)
    } else {
        run()
    };
    if let Err(e) = result {
        let _ = std::fs::write(
            std::env::temp_dir().join("zhishi-proto-error.log"),
            format!("{e:?}"),
        );
    }
}


/// 配置里的浓度百分比（新字段优先；旧字段 0..4 折算成 0/25/50/75/100）。
fn effective_skin_pct(cfg: &store::SavedConfig) -> u8 {
    cfg.skin_level_pct
        .unwrap_or_else(|| cfg.skin_level.unwrap_or(2).min(4) * 25)
        .min(100)
}

/// 规范化皮肤相关配置（加载 / 外部重载时调用）：
/// - `skin_images` 去重、仅保留存在的文件、最多 6 张，并把当前 `skin_file` 纳入
/// - custom 皮肤缺图时回退图库第一张或经典皮肤
/// - `skin_level_pct` 与 `skin_level` 双向同步
fn normalize_cfg_skin(cfg: &mut store::SavedConfig) {
    // 外观模式旧值兼容
    if cfg.theme.is_empty() || cfg.theme == "auto" {
        cfg.theme = "system".into();
    }
    // 旧版「主题皮肤」预设名迁移为预设颜色（skin 只保留 default/custom）：
    // 仅当配置里还没有 accent_preset 时才用旧 skin 补上，避免残留旧值覆盖新写入的预设
    if cfg.skin != "custom" && cfg.skin != "default" {
        let old = std::mem::take(&mut cfg.skin);
        if cfg.accent_preset.as_deref().is_none_or(|s| s.is_empty())
            && theme::SKIN_PRESETS.iter().any(|(k, _)| *k == old)
        {
            cfg.accent_preset = Some(old);
        }
        cfg.skin = "default".into();
    }
    if cfg.accent_preset.as_deref().is_none_or(|s| s.is_empty()) {
        cfg.accent_preset = Some("default".into());
    }
    let mut gallery: Vec<String> = Vec::new();
    let push = |g: &mut Vec<String>, p: &str| {
        if !p.is_empty()
            && std::path::Path::new(p).is_file()
            && !g.iter().any(|x| x == p)
            && g.len() < theme::MAX_SKIN_IMAGES
        {
            g.push(p.to_string());
        }
    };
    // 保持图库原有顺序；当前背景图不在图库时才纳入首位（已满则顶掉末位）
    for f in &cfg.skin_images {
        push(&mut gallery, f);
    }
    if let Some(f) = &cfg.skin_file {
        if !f.is_empty() && std::path::Path::new(f).is_file() && !gallery.iter().any(|x| x == f) {
            // 当前背景图不在图库里时纳入首位（已满则顶掉末位）；已存在时不重排，保持图库顺序稳定
            if gallery.len() >= theme::MAX_SKIN_IMAGES {
                gallery.pop();
            }
            gallery.insert(0, f.to_string());
        }
    }
    cfg.skin_images = gallery;
    if cfg.skin == "custom" {
        let valid = cfg
            .skin_file
            .as_deref()
            .is_some_and(|f| std::path::Path::new(f).is_file());
        if !valid {
            if let Some(first) = cfg.skin_images.first().cloned() {
                cfg.skin_file = Some(first);
            } else {
                cfg.skin = "default".into();
                cfg.skin_file = None;
            }
        }
    }
    let pct = effective_skin_pct(cfg);
    cfg.skin_level_pct = Some(pct);
    cfg.skin_level = Some(((pct as f32 / 25.0).round() as u8).min(4));
}

/// 有效皮肤图库（去重、仅保留存在的文件，最多 6 张；保持 `skin_images` 顺序，
/// 当前 `skin_file` 不在图库时纳入首位；图库顺序稳定，不因切换当前背景而重排）。
fn effective_skin_gallery(cfg: &store::SavedConfig) -> Vec<std::path::PathBuf> {
    let mut out: Vec<std::path::PathBuf> = Vec::new();
    let mut push = |p: &str| {
        let pb = std::path::PathBuf::from(p);
        if pb.is_file() && !out.contains(&pb) && out.len() < theme::MAX_SKIN_IMAGES {
            out.push(pb);
        }
    };
    for f in &cfg.skin_images {
        push(f);
    }
    if let Some(f) = &cfg.skin_file {
        let pb = std::path::PathBuf::from(f);
        if pb.is_file() && !out.contains(&pb) {
            if out.len() >= theme::MAX_SKIN_IMAGES {
                out.pop();
            }
            out.insert(0, pb);
        }
    }
    out
}

/// 把配置中的「预设颜色 + 自定义样式」（角色文字颜色 / 文字大小 / 页面与卡片透明度）同步到主题/渲染全局。
fn sync_style_globals(cfg: &store::SavedConfig) {
    theme::set_accent_preset(cfg.accent_preset.as_deref().unwrap_or("default"));
    for (i, id) in theme::ROLE_IDS.iter().enumerate() {
        let c = cfg.style_colors.get(*id).and_then(|s| theme::RoleColor::parse(s));
        theme::set_role_color(i, c);
    }
    theme::set_style_text_size(cfg.style_text_size.unwrap_or(100));
    theme::set_style_bg_alpha(cfg.style_bg_alpha.unwrap_or(100));
    theme::set_style_card_alpha(cfg.style_card_alpha.unwrap_or(100));
}

/// 把配置中的自定义背景图设置同步到主题/渲染全局（开关、当前图片、图库、浓度百分比）。
fn sync_skin_globals(cfg: &store::SavedConfig) {
    // 仅当 skin == "custom" 且图片存在时启用背景图；预设颜色由 accent_preset 独立控制
    let use_bg = cfg.skin == "custom"
        && cfg.skin_file.as_deref().is_some_and(|f| std::path::Path::new(f).is_file());
    theme::set_skin(if use_bg { "custom" } else { "default" });
    theme::set_custom_skin_file(cfg.skin_file.as_ref().map(std::path::PathBuf::from));
    theme::set_skin_gallery(effective_skin_gallery(cfg));
    zhishi_calendar::ui::set_skin_level_pct(effective_skin_pct(cfg));
}

/// 上传皮肤图片时生成的全新独立文件名：`custom_bg_<毫秒时间戳>_<进程内序号>.<ext>`。
/// 每次上传都换新名字，避免覆盖/删除正在被位图缓存占用的旧文件。
fn new_skin_file_name(ext: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("custom_bg_{ms}_{n}.{ext}")
}

/// 判断 skins 目录下的文件是否为「可清理的孤儿皮肤副本」：
/// 命名为旧版 `custom_bg.<ext>`、图库命名的 `custom_bg_<ts>_<n>.<ext>` 或残留 `.part` 临时文件，
/// 且其文件名不在当前图库保留列表中。图库中已选用的图片永远不会被删除。
fn is_orphan_skin_copy(name: &str, keep_names: &[String]) -> bool {
    if keep_names.iter().any(|k| k == name) {
        return false;
    }
    let digits_pair = |stem: &str| -> bool {
        let mut it = stem.split('_');
        let a = it.next().unwrap_or("");
        let b = it.next().unwrap_or("");
        it.next().is_none()
            && !a.is_empty()
            && !b.is_empty()
            && a.chars().all(|c| c.is_ascii_digit())
            && b.chars().all(|c| c.is_ascii_digit())
    };
    if let Some(_stem) = name.strip_suffix(".part") {
        // 临时文件在成功重命名前不会被引用清理，交由下次上传 / 重启兜底，这里不主动删除
        return false;
    }
    if !name.starts_with("custom_bg") {
        return false;
    }
    let Some(ext) = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()) else {
        return false;
    };
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif" | "tif" | "tiff") {
        return false;
    }
    if let Some(rest) = name.strip_prefix("custom_bg_") {
        let Some(stem) = rest.rsplit_once('.').map(|(s, _)| s) else {
            return false;
        };
        digits_pair(stem)
    } else {
        true
    }
}

#[cfg(test)]
mod skin_modal_tests {
    use super::{can_auto_hide_panel, is_orphan_skin_copy, new_skin_file_name};

    #[test]
    fn modal_file_dialog_blocks_auto_hide() {
        assert!(can_auto_hide_panel(true, true, false, false, false, false));
        assert!(!can_auto_hide_panel(true, false, false, false, false, true));
        assert!(!can_auto_hide_panel(true, true, false, false, false, true));
        assert!(!can_auto_hide_panel(false, true, false, false, false, false));
    }

    #[test]
    fn gallery_images_are_never_treated_as_orphans() {
        let keep = vec![
            "custom_bg.png".to_string(),
            "custom_bg_1700000000000_0.png".to_string(),
        ];
        // 图库中正在使用的图片必须保留
        assert!(!is_orphan_skin_copy("custom_bg.png", &keep));
        assert!(!is_orphan_skin_copy("custom_bg_1700000000000_0.png", &keep));
        // 未引用的旧副本 / 其它格式副本可清理
        assert!(is_orphan_skin_copy("custom_bg.jpg", &keep));
        assert!(is_orphan_skin_copy("custom_bg_1700000000001_1.jpg", &keep));
        // 临时文件、异常命名、用户其它文件不动
        assert!(!is_orphan_skin_copy("custom_bg_1700000000000_0.png.part", &keep));
        assert!(!is_orphan_skin_copy("custom_bg_abc_def.png", &keep));
        assert!(!is_orphan_skin_copy("custom_bg_123.png", &keep));
        assert!(!is_orphan_skin_copy("custom_bg.txt", &keep));
        assert!(!is_orphan_skin_copy("other.png", &keep));
    }

    #[test]
    fn new_skin_names_are_unique_across_uploads() {
        // 每次上传生成的名字互不相同（即使同一毫秒内调用，也由序号区分）
        let a = new_skin_file_name("png");
        let b = new_skin_file_name("png");
        assert_ne!(a, b);
        assert!(a.starts_with("custom_bg_") && a.ends_with(".png"));
        assert!(b.starts_with("custom_bg_") && b.ends_with(".png"));
    }

    #[test]
    fn replaced_skin_file_never_blocks_new_upload() {
        // 模拟场景：旧图正在被占用（Windows 上无法删除），换图仍应成功并立即切换指向新文件
        let dir = std::env::temp_dir().join(format!("zhishi_skin_swap_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("custom_bg.png");
        std::fs::write(&old, b"old-image-bytes").unwrap();
        // Windows 文件共享句柄模拟「另一个程序正在使用此文件」
        use std::os::windows::fs::OpenOptionsExt;
        let holder = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0x1) // FILE_SHARE_READ only：阻止删除/重命名
            .open(&old)
            .unwrap();
        assert!(std::fs::remove_file(&old).is_err(), "旧文件占用时删除应失败（验证前提成立）");

        // 新流程图：先写新名 -> rename 不涉及旧文件 -> 清理未引用旧文件失败被忽略
        let keep = new_skin_file_name("png");
        let tmp = dir.join(format!("{keep}.part"));
        std::fs::write(&tmp, b"new-image-bytes").unwrap();
        let dst = dir.join(&keep);
        std::fs::rename(&tmp, &dst).unwrap();
        let keep_names = vec![keep.clone()];
        for ent in std::fs::read_dir(&dir).unwrap().flatten() {
            if let Some(name) = ent.file_name().to_str() {
                if is_orphan_skin_copy(name, &keep_names) {
                    let _ = std::fs::remove_file(ent.path()); // 占用失败也无所谓
                }
            }
        }
        assert!(dst.is_file(), "新图片必须保存成功");
        assert_eq!(std::fs::read(&dst).unwrap(), b"new-image-bytes");
        assert!(old.is_file(), "被占用的旧文件保留原样，不阻断换图");
        drop(holder);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
