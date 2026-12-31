#!/usr/bin/env python3
"""知时日历端到端（E2E）用户场景测试。

与离屏渲染冒烟不同，本脚本启动**真实的日历窗口进程**（正常主消息循环，非 ZHISHI_CAPTURE 模式），
放在临时便携目录中运行（数据落在它自己的 `data\\` 下，与安装版/本机用户数据完全隔离）：

- 通过 `ZHISHI_STATE_DUMP` 读取程序导出的真实热区逻辑坐标与运行状态；
- 用 `SetCursorPos` + `mouse_event` 发送**真实鼠标移动与点击**（经过 Windows 鼠标钩子与窗口消息循环）；
- 用 `keybd_event` 与 `WM_CHAR` 在记事窗口真实输入中英文标题并保存；
- 用 `Shell_NotifyIconGetRect` 验证系统托盘图标在 Shell 中的真实存在/消失；
- 直接调用**便携包内** `skills/zhishi-calendar/scripts/zhishi_notes.py`（不传 `--data-dir`，验证自动定位）模拟 AI 工具读写；
- 覆盖 Code Review 与日常用户操作习惯的核心链路。

运行前请先构建 release 二进制（或脚本自动构建）：
    python tools/e2e_test.py --report dist/e2e-report.json
"""
from __future__ import annotations

import argparse
import ctypes
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from ctypes import wintypes

ROOT = Path(__file__).resolve().parent.parent
if sys.platform != "win32":
    print("e2e_test.py 仅支持 Windows")
    sys.exit(2)

# ---------------------------------------------------------------------------
# Win32 API 声明（全部显式声明 argtypes/restype，避免 64 位句柄截断）
# ---------------------------------------------------------------------------
user32 = ctypes.windll.user32
kernel32 = ctypes.windll.kernel32
shell32 = ctypes.windll.shell32

# 关键：让 Python 测试进程与日历程序同为 PerMonitorV2 DPI 感知，
# 否则 Windows 会把 GetClientRect / GetWindowRect / ClientToScreen 返回值虚拟化（如 125% 缩放下返回 372 而非 465），
# 导致按热区逻辑坐标换算出的真实鼠标点击位置偏左上、截图被裁窄。
try:
    user32.SetProcessDpiAwarenessContext.argtypes = [ctypes.c_void_p]
    user32.SetProcessDpiAwarenessContext.restype = wintypes.BOOL
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))  # DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
except Exception:
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)
    except Exception:
        user32.SetProcessDPIAware()

user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.FindWindowW.restype = wintypes.HWND
user32.FindWindowExW.argtypes = [wintypes.HWND, wintypes.HWND, wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.FindWindowExW.restype = wintypes.HWND
user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user32.GetWindowThreadProcessId.restype = wintypes.DWORD
user32.IsWindowVisible.argtypes = [wintypes.HWND]
user32.IsWindowVisible.restype = wintypes.BOOL
user32.IsWindow.argtypes = [wintypes.HWND]
user32.IsWindow.restype = wintypes.BOOL
user32.GetClientRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.GetClientRect.restype = wintypes.BOOL
user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.GetWindowRect.restype = wintypes.BOOL
user32.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
user32.ClientToScreen.restype = wintypes.BOOL
user32.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
user32.SetCursorPos.restype = wintypes.BOOL
user32.SetForegroundWindow.argtypes = [wintypes.HWND]
user32.SetForegroundWindow.restype = wintypes.BOOL
user32.BringWindowToTop.argtypes = [wintypes.HWND]
user32.BringWindowToTop.restype = wintypes.BOOL
user32.ShowWindow.argtypes = [wintypes.HWND, ctypes.c_int]
user32.ShowWindow.restype = wintypes.BOOL
user32.mouse_event.argtypes = [wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, ctypes.c_ulong, ctypes.c_void_p]
user32.keybd_event.argtypes = [wintypes.BYTE, wintypes.BYTE, wintypes.DWORD, ctypes.c_void_p]
user32.VkKeyScanW.argtypes = [wintypes.WCHAR]
user32.VkKeyScanW.restype = wintypes.SHORT
user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, ctypes.c_size_t, ctypes.c_ssize_t]
user32.PostMessageW.restype = wintypes.BOOL
user32.RegisterWindowMessageW.argtypes = [wintypes.LPCWSTR]
user32.RegisterWindowMessageW.restype = wintypes.UINT
user32.EnumChildWindows.argtypes = [wintypes.HWND, ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM), wintypes.LPARAM]
user32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.GetClassNameW.restype = ctypes.c_int
user32.PrintWindow.argtypes = [wintypes.HWND, wintypes.HDC, wintypes.UINT]
user32.PrintWindow.restype = wintypes.BOOL
user32.GetWindowDC.argtypes = [wintypes.HWND]
user32.GetWindowDC.restype = wintypes.HANDLE

gdi32 = ctypes.windll.gdi32
gdi32.CreateCompatibleDC.argtypes = [wintypes.HANDLE]
gdi32.CreateCompatibleDC.restype = wintypes.HANDLE
gdi32.CreateCompatibleBitmap.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_int]
gdi32.CreateCompatibleBitmap.restype = wintypes.HANDLE
gdi32.SelectObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
gdi32.SelectObject.restype = wintypes.HANDLE
gdi32.BitBlt.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.HANDLE, ctypes.c_int, ctypes.c_int, wintypes.DWORD]
gdi32.BitBlt.restype = wintypes.BOOL
gdi32.GetDIBits.argtypes = [wintypes.HANDLE, wintypes.HANDLE, wintypes.UINT, wintypes.UINT, ctypes.c_void_p, ctypes.c_void_p, wintypes.UINT]
gdi32.GetDIBits.restype = ctypes.c_int
gdi32.DeleteObject.argtypes = [wintypes.HANDLE]
gdi32.DeleteDC.argtypes = [wintypes.HANDLE]

user32.ReleaseDC.argtypes = [wintypes.HWND, wintypes.HDC]


class NOTIFYICONIDENTIFIER(ctypes.Structure):
    _fields_ = [("cbSize", wintypes.DWORD), ("hWnd", wintypes.HWND), ("uID", wintypes.UINT), ("guidItem", ctypes.c_byte * 16)]


shell32.Shell_NotifyIconGetRect.argtypes = [ctypes.POINTER(NOTIFYICONIDENTIFIER), ctypes.POINTER(wintypes.RECT)]
shell32.Shell_NotifyIconGetRect.restype = ctypes.c_long

MOUSEEVENTF_LEFTDOWN = 0x0002
MOUSEEVENTF_LEFTUP = 0x0004
KEYEVENTF_KEYUP = 0x0002
WM_CHAR = 0x0102
WM_MOUSEWHEEL = 0x020A
SRCCOPY = 0x00CC0020


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def save_window_bmp(hwnd: int, path: Path) -> None:
    """纯标准库 PrintWindow 抓取窗口位图存 BMP（无需 Pillow）。"""
    if not hwnd or not user32.IsWindow(hwnd):
        return
    rc = wintypes.RECT()
    if not user32.GetWindowRect(hwnd, ctypes.byref(rc)):
        return
    w, h = rc.right - rc.left, rc.bottom - rc.top
    if w <= 0 or h <= 0:
        return
    hdc_screen = user32.GetWindowDC(hwnd)
    hdc_mem = gdi32.CreateCompatibleDC(hdc_screen)
    hbmp = gdi32.CreateCompatibleBitmap(hdc_screen, w, h)
    old = gdi32.SelectObject(hdc_mem, hbmp)
    user32.PrintWindow(hwnd, hdc_mem, 2)  # PW_RENDERFULLCONTENT
    # BITMAPINFOHEADER (40 bytes), 32bpp BI_RGB
    bih = struct.pack("<IiiHHIIiiII", 40, w, -h, 1, 32, 0, w * h * 4, 0, 0, 0, 0)
    buf = ctypes.create_string_buffer(w * h * 4)
    got = gdi32.GetDIBits(hdc_mem, hbmp, 0, h, buf, bih, 0)
    gdi32.SelectObject(hdc_mem, old)
    gdi32.DeleteObject(hbmp)
    gdi32.DeleteDC(hdc_mem)
    user32.ReleaseDC(hwnd, hdc_screen)
    if got == h:
        pixel_size = len(buf.raw)
        header = struct.pack("<2sIHHI", b"BM", 14 + 40 + pixel_size, 0, 0, 54)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(header + bih + buf.raw)


# 探测当前会话是否允许系统级输入注入（CI 交互式桌面允许；部分本地沙盒会拦截 SendInput/SetCursorPos）
def _probe_native_input() -> bool:
    try:
        u32 = ctypes.windll.user32
        u32.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
        u32.SetCursorPos.restype = wintypes.BOOL
        # 在屏幕安全位置探测返回值（不读取结果位置，避免 DPI 虚拟化干扰判断）
        ok1 = bool(u32.SetCursorPos(10, 10))
        if not ok1:
            return False
        class MI(ctypes.Structure):
            _fields_ = [("dx", ctypes.c_long), ("dy", ctypes.c_long), ("mouseData", wintypes.DWORD), ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ctypes.c_void_p)]
        class INP(ctypes.Structure):
            _fields_ = [("type", wintypes.DWORD), ("mi", MI)]
        u32.SendInput.argtypes = [wintypes.UINT, ctypes.POINTER(INP), ctypes.c_int]
        u32.SendInput.restype = wintypes.UINT
        ev = INP(0, MI(0, 0, 0, 0x0001, 0, None))  # 相对移动 0,0 无副作用
        return u32.SendInput(1, ctypes.byref(ev), ctypes.sizeof(INP)) == 1
    except Exception:
        return False


def _resolve_input_mode() -> bool:
    override = os.environ.get("ZHISHI_E2E_INPUT", "auto").strip().lower()
    if override in ("sendinput", "native"):
        return True
    if override in ("window_messages", "postmessage"):
        return False
    return _probe_native_input()


NATIVE_INPUT = _resolve_input_mode()


class _MOUSEINPUT(ctypes.Structure):
    _fields_ = [("dx", ctypes.c_long), ("dy", ctypes.c_long), ("mouseData", wintypes.DWORD), ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ctypes.c_void_p)]


class _KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", wintypes.WORD), ("wScan", wintypes.WORD), ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ctypes.c_void_p)]


class _INPUT_UNION(ctypes.Union):
    _fields_ = [("mi", _MOUSEINPUT), ("ki", _KEYBDINPUT)]


class _INPUT(ctypes.Structure):
    _fields_ = [("type", wintypes.DWORD), ("u", _INPUT_UNION)]


user32.SendInput.argtypes = [wintypes.UINT, ctypes.POINTER(_INPUT), ctypes.c_int]
user32.SendInput.restype = wintypes.UINT


def _send_input(item: "_INPUT") -> None:
    arr = (_INPUT * 1)(item)
    sent = user32.SendInput(1, arr, ctypes.sizeof(_INPUT))
    if sent != 1:
        err = kernel32.GetLastError()
        raise RuntimeError(f"SendInput 失败：sent={sent}, GetLastError={err}")


def _send_mouse(flags: int, dx: int = 0, dy: int = 0) -> None:
    it = _INPUT()
    it.type = 0
    it.u.mi = _MOUSEINPUT(dx, dy, 0, flags, 0, None)
    _send_input(it)


def real_click_screen(sx: int, sy: int, times: int = 1) -> None:
    # 使用 SendInput 绝对坐标（虚拟桌面归一化）移动光标，不依赖 SetCursorPos
    vx = user32.GetSystemMetrics(76)  # SM_XVIRTUALSCREEN
    vy = user32.GetSystemMetrics(77)  # SM_YVIRTUALSCREEN
    vw = user32.GetSystemMetrics(78)  # SM_CXVIRTUALSCREEN
    vh = user32.GetSystemMetrics(79)  # SM_CYVIRTUALSCREEN
    nx = int((int(sx) - vx) * 65535 / max(1, vw - 1))
    ny = int((int(sy) - vy) * 65535 / max(1, vh - 1))
    _send_mouse(0x0001 | 0x8000 | 0x4000, nx, ny)  # MOVE | ABSOLUTE | VIRTUALDESK
    time.sleep(0.06)
    for _ in range(times):
        _send_mouse(MOUSEEVENTF_LEFTDOWN)
        time.sleep(0.035)
        _send_mouse(MOUSEEVENTF_LEFTUP)
        if times > 1:
            time.sleep(0.09)


KEYEVENTF_UNICODE = 0x0004


def type_ascii(text: str) -> None:
    """用 SendInput(KEYEVENTF_UNICODE) 直接注入 Unicode 字符，绕过中文输入法组字。

    中文 Windows 默认是微软拼音中文模式，若用 VkKeyScanW+Shift 模拟物理字母键，
    字母会被输入法吃进去当拼音组字（如 'E2EMilk' 变成汉字候选），导致 E2E 结果不确定。
    """
    for ch in text:
        code = ord(ch)
        down = _INPUT()
        down.type = 1
        down.u.ki = _KEYBDINPUT(0, code, KEYEVENTF_UNICODE, 0, None)
        _send_input(down)
        time.sleep(0.012)
        up = _INPUT()
        up.type = 1
        up.u.ki = _KEYBDINPUT(0, code, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP, 0, None)
        _send_input(up)
        time.sleep(0.012)


def tray_icon_exists(hwnd: int) -> bool:
    if not hwnd or not user32.IsWindow(hwnd):
        return False
    niid = NOTIFYICONIDENTIFIER()
    niid.cbSize = ctypes.sizeof(NOTIFYICONIDENTIFIER)
    niid.hWnd = hwnd
    niid.uID = 1
    rc = wintypes.RECT()
    hr = shell32.Shell_NotifyIconGetRect(ctypes.byref(niid), ctypes.byref(rc))
    # HRESULT 成功语义为 SUCCEEDED(hr)（hr >= 0，实测本机 Shell 成功时返回 S_FALSE=1 且填充矩形；失败返回 0x80004005）
    return hr >= 0 and rc.right > rc.left


def find_taskbar_clock_center() -> tuple[int, int] | None:
    tray = user32.FindWindowW("Shell_TrayWnd", None)
    if not tray:
        return None
    found: list[int] = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def cb(hwnd, _lp):
        buf = ctypes.create_unicode_buffer(64)
        user32.GetClassNameW(hwnd, buf, 64)
        if buf.value in ("TrayClockWClass", "ClockButton"):
            found.append(hwnd)
        return True

    user32.EnumChildWindows(tray, cb, 0)
    for h in found:
        if user32.IsWindowVisible(h):
            rc = wintypes.RECT()
            user32.GetWindowRect(h, ctypes.byref(rc))
            if rc.right > rc.left and rc.bottom > rc.top:
                return ((rc.left + rc.right) // 2, (rc.top + rc.bottom) // 2)
    return None


def broadcast_named_msg(name: str) -> None:
    msg = user32.RegisterWindowMessageW(name)
    if msg:
        user32.PostMessageW(0xFFFF, msg, 0, 0)  # HWND_BROADCAST


def list_other_calendar_pids(exclude_pids: set[int]) -> list[int]:
    try:
        # 直接按原始字节正则解析 PID，避免中文 Windows 下 tasklist 的 GBK 编码导致 text=True 解码报错
        t = subprocess.run(["tasklist", "/FI", "IMAGENAME eq zhishi-calendar.exe", "/FO", "CSV", "/NH"], capture_output=True)
        pids: list[int] = []
        for line in t.stdout.splitlines():
            m = re.match(rb'^\s*"[^"\r\n]+","(\d+)"', line)
            if m:
                pid = int(m.group(1))
                if pid not in exclude_pids:
                    pids.append(pid)
        return pids
    except Exception:
        return []


# ---------------------------------------------------------------------------
# 测试实例封装
# ---------------------------------------------------------------------------
class CalendarInstance:
    def __init__(self, work: Path, label: str, mutex_suffix: str, tray: bool = True) -> None:
        self.work = work
        self.portable = work / "portable"
        self.data_dir = self.portable / "data"
        self.state_path = work / "state.json"
        self.label = label
        self.proc: subprocess.Popen | None = None
        self.mutex_suffix = mutex_suffix
        self.initial_tray = tray

    def write_initial_config(self, extra: dict | None = None) -> None:
        self.data_dir.mkdir(parents=True, exist_ok=True)
        cfg = {
            "mode": "city",
            "city": {"name": "北京", "lat": 39.9042, "lon": 116.4074, "geo": True},
            "theme": "light",
            "layout": "portrait",
            "events_enabled": False,
            "tray_icon": self.initial_tray,
            "chime": {"on": False, "from": 8, "to": 22, "minute": 0, "sound": "chime", "file": "", "files": []},
        }
        if extra:
            cfg.update(extra)
        (self.data_dir / "config.json").write_text(json.dumps(cfg, ensure_ascii=False), encoding="utf-8")

    def start(self, extra_env: dict[str, str] | None = None) -> None:
        if self.state_path.exists():
            self.state_path.unlink()
        env = os.environ.copy()
        for k in list(env):
            if k.startswith("ZHISHI_"):
                env.pop(k)
        env["ZHISHI_MUTEX_SUFFIX"] = self.mutex_suffix
        env["ZHISHI_STATE_DUMP"] = str(self.state_path)
        env["ZHISHI_NO_UPDATE"] = "1"
        env["ZHISHI_NO_HOLIDAY"] = "1"
        env["PYTHONIOENCODING"] = "utf-8"
        if extra_env:
            env.update(extra_env)
        exe = self.portable / "zhishi-calendar.exe"
        self.proc = subprocess.Popen([str(exe)], cwd=str(self.portable), env=env)
        self.wait_until(lambda s: bool(s.get("hwnd")), timeout=12, desc="进程启动并写出状态快照")

    def stop(self, timeout: float = 8.0) -> None:
        if self.proc is None:
            return
        exe = self.portable / "zhishi-calendar.exe"
        if self.proc.poll() is None:
            subprocess.run([str(exe), "--exit"], cwd=str(self.portable), timeout=5)
        deadline = time.time() + timeout
        while time.time() < deadline and self.proc.poll() is None:
            time.sleep(0.1)
        if self.proc.poll() is None:
            self.proc.kill()
            self.proc.wait(timeout=5)
        self.proc = None

    def snapshot(self) -> dict:
        for _ in range(4):
            try:
                if self.state_path.exists():
                    return json.loads(self.state_path.read_text(encoding="utf-8"))
            except (json.JSONDecodeError, OSError):
                pass
            time.sleep(0.02)
        return {}

    def hwnd(self) -> int:
        return int(self.snapshot().get("hwnd") or 0)

    def ev_hwnd(self) -> int:
        return int(self.snapshot().get("ev_hwnd") or 0)

    def find_hot(self, name: str, snap: dict | None = None) -> dict | None:
        s = snap or self.snapshot()
        for h in s.get("hots", []):
            if h.get("name") == name:
                return h
        return None

    def _wake_main(self) -> None:
        """通过 ZhishiCalendarShow 广播唤醒主面板（走完整 show_panel 逻辑，而非绕过模型直接 ShowWindow）。"""
        broadcast_named_msg("ZhishiCalendarShow")
        self.wait_until(
            lambda st: st.get("visible") and user32.IsWindowVisible(int(st.get("hwnd") or 0)),
            timeout=5.0, desc="唤醒主面板并可见",
        )

    def click_hot(self, name: str, scope: str = "main", rel: tuple[float, float] | None = None) -> None:
        """真实鼠标点击指定热区；主面板若因记事窗抢焦自动收起则先按用户习惯唤醒主面板，再滚动至可见位置。"""
        if scope == "main":
            s0 = self.snapshot()
            if name == "SettingsBtn" and s0.get("settings_open") and s0.get("visible") and self.find_hot("StTab(Features)", s0):
                return  # 设置页已经处于打开可见状态
            if not s0.get("visible") or not user32.IsWindowVisible(int(s0.get("hwnd") or 0)):
                # 模拟真实用户点任务栏时钟弹出日历面板
                self._wake_main()
            # 热区随帧末重绘生成，先等待目标热区在最新快照中出现再点击
            try:
                s = self.wait_until(lambda st: self.find_hot(name, st) is not None, timeout=4.0, desc=f"热区 {name} 出现")
            except AssertionError:
                s_now = self.snapshot()
                raise AssertionError(f"[{self.label}] 未找到热区 {name}，当前 hots={[x['name'] for x in s_now.get('hots', [])][:40]}")
            # 若需要滚动设置页，先尝试滚到可视位置；固定头部热区（关闭/标签页）不随内容滚动，滚轮无效即停
            last_yc: float | None = None
            for _ in range(24):
                s = self.snapshot()
                h = self.find_hot(name, s)
                if not h:
                    s = self.wait_until(lambda st: self.find_hot(name, st) is not None, timeout=4.0, desc=f"滚动后热区 {name} 仍在")
                    h = self.find_hot(name, s)
                if not s.get("settings_open"):
                    break
                pw = s.get("panel_w") or 372.0
                ph = s.get("panel_h") or 780.0
                yc = h["y"] + h["h"] / 2
                if 112.0 <= yc <= ph - 24.0:
                    break
                if last_yc is not None and abs(yc - last_yc) < 0.05:
                    break  # 滚轮未改变目标位置（固定头部或已滚到极限），不必再滚
                last_yc = yc
                # 目标偏下则向下滚（delta=-120），偏上则向上滚
                delta = -120 if yc > ph - 24.0 else 120
                wp = (delta & 0xFFFF) << 16
                user32.PostMessageW(s["hwnd"], WM_MOUSEWHEEL, wp, 0)
                time.sleep(0.12)
        self._raw_click_hot(name, scope, rel)

    def _raw_click_hot(self, name: str, scope: str, rel: tuple[float, float] | None) -> None:
        s = self.snapshot()
        hwnd = int(s["hwnd"]) if scope == "main" else int(s["ev_hwnd"])
        h = self.find_hot(name, s)
        assert h is not None, f"热区不存在: {name}"
        assert hwnd and user32.IsWindow(hwnd), f"窗口句柄无效: {hwnd}"
        if NATIVE_INPUT:
            # 真实鼠标点击走系统命中测试：主面板若在定位/置顶期间因外部抢焦被「失焦/点面板外自动收起」隐藏，
            # 点击会落到桌面上。按下前重新核验面板可见（被收起则先唤醒再重新定位），最多重试 3 次。
            for attempt in range(3):
                if scope == "main":
                    s = self.snapshot()
                    hwnd = int(s["hwnd"])
                    if not s.get("visible") or not user32.IsWindowVisible(hwnd):
                        self._wake_main()
                        continue
                    h = self.find_hot(name, s)
                    if h is None:
                        s = self.wait_until(lambda st: self.find_hot(name, st) is not None, timeout=4.0, desc=f"热区 {name} 出现")
                        h = self.find_hot(name, s)
                rc = wintypes.RECT()
                user32.GetClientRect(hwnd, ctypes.byref(rc))
                cw = max(1, rc.right - rc.left)
                panel_w = s.get("panel_w") or 372.0
                scale = (cw / panel_w) if scope == "main" else float(s.get("ev_scale") or 1.0)
                fx, fy = rel if rel is not None else (0.5, 0.5)
                px = int((h["x"] + h["w"] * fx) * scale)
                py = int((h["y"] + h["h"] * fy) * scale)
                pt = wintypes.POINT(px, py)
                user32.ClientToScreen(hwnd, ctypes.byref(pt))
                # 确保目标窗口置顶到最前，避免真实鼠标点击被其它窗口遮挡（窗口本身须已由业务 show 流程正常显示）
                user32.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.UINT]
                user32.SetWindowPos(hwnd, ctypes.c_void_p(-1), 0, 0, 0, 0, 0x0001 | 0x0002)  # HWND_TOPMOST, NOMOVE|NOSIZE
                user32.SetForegroundWindow(hwnd)
                user32.BringWindowToTop(hwnd)
                time.sleep(0.02)
                if scope == "main" and not self.snapshot().get("visible"):
                    continue  # 置顶等待期间被外部抢焦收起：重新唤醒后再点
                real_click_screen(pt.x, pt.y, times=1)
                return
            raise AssertionError(f"[{self.label}] 主面板反复被收起，无法点击热区 {name}")
        # 窗口消息级输入：完整走 WndProc -> lp_xy -> ui.mouse_down / mouse_up -> hit-test -> Act
        rc = wintypes.RECT()
        user32.GetClientRect(hwnd, ctypes.byref(rc))
        cw = max(1, rc.right - rc.left)
        panel_w = s.get("panel_w") or 372.0
        scale = (cw / panel_w) if scope == "main" else float(s.get("ev_scale") or 1.0)
        fx, fy = rel if rel is not None else (0.5, 0.5)
        px = int((h["x"] + h["w"] * fx) * scale)
        py = int((h["y"] + h["h"] * fy) * scale)
        lp = (px & 0xFFFF) | ((py & 0xFFFF) << 16)
        user32.PostMessageW(hwnd, 0x0200, 0, lp)  # WM_MOUSEMOVE
        time.sleep(0.02)
        user32.PostMessageW(hwnd, 0x0201, 1, lp)  # WM_LBUTTONDOWN
        time.sleep(0.035)
        user32.PostMessageW(hwnd, 0x0202, 0, lp)  # WM_LBUTTONUP

    def drag_hot(self, name: str, fx0: float, fx1: float, scope: str = "main") -> None:
        """真实鼠标拖拽热区（用于浓度滑块）：从热区宽度比例 fx0 按下，分步移动到 fx1 后松开。"""
        s = self.snapshot()
        hwnd = int(s["hwnd"]) if scope == "main" else int(s["ev_hwnd"])
        h = self.find_hot(name, s)
        assert h is not None, f"热区不存在: {name}"
        assert hwnd and user32.IsWindow(hwnd), f"窗口句柄无效: {hwnd}"
        rc = wintypes.RECT()
        user32.GetClientRect(hwnd, ctypes.byref(rc))
        cw = max(1, rc.right - rc.left)
        panel_w = s.get("panel_w") or 372.0
        scale = (cw / panel_w) if scope == "main" else float(s.get("ev_scale") or 1.0)
        x0 = int((h["x"] + h["w"] * fx0) * scale)
        x1 = int((h["x"] + h["w"] * fx1) * scale)
        y0 = int((h["y"] + h["h"] * 0.5) * scale)
        steps = 8
        if NATIVE_INPUT:
            user32.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.UINT]
            user32.SetWindowPos(hwnd, ctypes.c_void_p(-1), 0, 0, 0, 0, 0x0001 | 0x0002)
            user32.SetForegroundWindow(hwnd)
            user32.BringWindowToTop(hwnd)
            time.sleep(0.06)
            p0 = wintypes.POINT(x0, y0)
            p1 = wintypes.POINT(x1, y0)
            user32.ClientToScreen(hwnd, ctypes.byref(p0))
            user32.ClientToScreen(hwnd, ctypes.byref(p1))
            user32.SetCursorPos(p0.x, p0.y)
            time.sleep(0.05)
            user32.mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, None)
            time.sleep(0.05)
            for i in range(1, steps + 1):
                user32.SetCursorPos(p0.x + (p1.x - p0.x) * i // steps, p0.y)
                time.sleep(0.03)
            time.sleep(0.05)
            user32.mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, None)
        else:
            lp0 = (x0 & 0xFFFF) | ((y0 & 0xFFFF) << 16)
            user32.PostMessageW(hwnd, 0x0200, 0, lp0)
            time.sleep(0.02)
            user32.PostMessageW(hwnd, 0x0201, 1, lp0)
            time.sleep(0.03)
            for i in range(1, steps + 1):
                cx = x0 + (x1 - x0) * i // steps
                lp = (cx & 0xFFFF) | ((y0 & 0xFFFF) << 16)
                user32.PostMessageW(hwnd, 0x0200, 1, lp)
                time.sleep(0.02)
            lp1 = (x1 & 0xFFFF) | ((y0 & 0xFFFF) << 16)
            user32.PostMessageW(hwnd, 0x0202, 0, lp1)
        time.sleep(0.08)

    def wheel_to_hot(self, name: str, scope: str = "main") -> None:
        if scope != "main":
            return
        for _ in range(30):
            s = self.snapshot()
            if not s.get("visible"):
                # 共享桌面下外部窗口抢焦可能触发「失焦自动收起」，唤醒并恢复原设置页后再重试
                want_settings = bool(s.get("settings_open"))
                want_tab = s.get("settings_tab")
                broadcast_named_msg("ZhishiCalendarShow")
                self.wait_until(lambda st: st.get("visible"), timeout=5.0, desc="恢复被外部收起的面板")
                if want_settings and not self.snapshot().get("settings_open"):
                    try:
                        self.click_hot("SettingsBtn")
                    except AssertionError:
                        pass
                    time.sleep(0.2)
                if want_tab == "skin":
                    want_tab = "appearance"
                if want_tab and want_tab in ("general", "appearance", "features", "about") and self.snapshot().get("settings_open"):
                    tab_label = {"general": "General", "appearance": "Appearance", "features": "Features", "about": "About"}[want_tab]
                    if self.snapshot().get("settings_tab") != want_tab:
                        try:
                            self.click_hot(f"StTab({tab_label})")
                        except AssertionError:
                            pass
                time.sleep(0.15)
                continue
            h = self.find_hot(name, s)
            if h is None:
                # 切 Tab / 开关设置后，状态快照里的热区列表可能比状态字段晚一帧更新，重试等待渲染
                time.sleep(0.12)
                continue
            pw = s.get("panel_w") or 372.0
            ph = s.get("panel_h") or 780.0
            yc = h["y"] + h["h"] / 2
            if 112.0 <= yc <= ph - 24.0:
                return
            delta = -120 if yc > ph - 24.0 else 120
            user32.PostMessageW(s["hwnd"], WM_MOUSEWHEEL, (delta & 0xFFFF) << 16, 0)
            time.sleep(0.12)

    def wait_until(self, pred, timeout: float = 6.0, desc: str = "") -> dict:
        deadline = time.time() + timeout
        last = {}
        while time.time() < deadline:
            last = self.snapshot()
            try:
                if pred(last):
                    return last
            except Exception:
                pass
            time.sleep(0.08)
        save_window_bmp(self.hwnd(), self.work / f"fail_{self.label}_main.bmp")
        save_window_bmp(self.ev_hwnd(), self.work / f"fail_{self.label}_ev.bmp")
        brief = {k: v for k, v in last.items() if k != "hots"}
        raise AssertionError(f"[{self.label}] 等待超时: {desc or pred!r}; 最后快照: {brief}")

    def read_config(self) -> dict:
        p = self.data_dir / "config.json"
        return json.loads(p.read_text(encoding="utf-8-sig"))

    def read_notes_events(self) -> list[dict]:
        p = self.data_dir / "notes.json"
        if not p.exists():
            return []
        d = json.loads(p.read_text(encoding="utf-8-sig"))
        return d.get("events", [])


# ---------------------------------------------------------------------------
# E2E 主流程
# ---------------------------------------------------------------------------
def build_binaries_if_needed() -> tuple[Path, Path, Path]:
    exe = ROOT / "zhishi-calendar" / "target" / "release" / "zhishi-calendar.exe"
    clock = ROOT / "zhishi-clock" / "target" / "release" / "zhishi_clock.dll"
    plug = ROOT / "zhishi-events" / "target" / "release" / "zhishi_events.dll"
    if not (exe.exists() and clock.exists() and plug.exists()):
        print("[e2e] 构建 release 二进制 ...")
        for crate in ("zhishi-clock", "zhishi-events", "zhishi-calendar"):
            subprocess.run(["cargo", "build", "--release", "--locked", "--manifest-path", str(ROOT / crate / "Cargo.toml")], check=True)
    assert exe.exists() and clock.exists() and plug.exists(), "release 二进制缺失，构建失败"
    return exe, clock, plug


def _hex_alpha(hex8: str):
    """#RRGGBBAA → 透明度百分比（0..100）；格式非法返回 None。"""
    if not isinstance(hex8, str) or len(hex8) != 9 or not hex8.startswith("#"):
        return None
    try:
        return round(int(hex8[7:9], 16) / 255 * 100)
    except ValueError:
        return None


def run_suite(report_path: Path, keep: bool = False) -> dict:
    started = dt.datetime.now()
    t0 = time.time()
    version = ""
    for line in (ROOT / "zhishi-calendar" / "Cargo.toml").read_text(encoding="utf-8").splitlines():
        if line.startswith("version"):
            version = line.split("=", 1)[1].strip().strip('"')
            break

    cases: list[dict] = []
    current_name = ""
    current_title = ""
    current_t0 = 0.0

    def begin(name: str, title: str) -> None:
        nonlocal current_name, current_title, current_t0
        current_name, current_title, current_t0 = name, title, time.time()
        print(f"\n[E2E] ▶ {name}: {title}", flush=True)

    def ok(detail: str = "") -> None:
        dur = round(time.time() - current_t0, 2)
        cases.append({"name": current_name, "title": current_title, "status": "passed", "duration_sec": dur, "detail": detail})
        print(f"[E2E]   ✓ 通过 ({dur}s) {detail}", flush=True)

    def skip(reason: str) -> None:
        dur = round(time.time() - current_t0, 2)
        cases.append({"name": current_name, "title": current_title, "status": "skipped", "duration_sec": dur, "detail": reason})
        print(f"[E2E]   - 跳过: {reason}", flush=True)

    exe, clock, plug = build_binaries_if_needed()
    tmp_root = Path(tempfile.mkdtemp(prefix="zhishi-e2e-"))
    artifacts = ROOT / "dist" / "e2e-artifacts"
    artifacts.mkdir(parents=True, exist_ok=True)

    script_rel = Path("skills") / "zhishi-calendar" / "scripts" / "zhishi_notes.py"
    repo_script = ROOT / script_rel
    today = dt.date.today().strftime("%Y-%m-%d")

    # 主实例沙盒（便携形态，不设 ZHISHI_DATA，数据自然落在 <便携目录>/data）
    inst = CalendarInstance(tmp_root / "main", "主流程", f"_e2e_{os.getpid()}", tray=True)
    p_port = inst.portable
    p_port.mkdir(parents=True, exist_ok=True)
    (p_port / "plugins").mkdir(exist_ok=True)
    shutil.copy2(exe, p_port / "zhishi-calendar.exe")
    shutil.copy2(clock, p_port / "zhishi_clock.dll")
    shutil.copy2(plug, p_port / "plugins" / "zhishi-events.dll")
    shutil.copytree(ROOT / "skills", p_port / "skills", ignore=shutil.ignore_patterns("__pycache__", "*.pyc"))
    portable_script = p_port / script_rel
    assert portable_script.exists(), "便携包内缺少 zhishi_notes.py"

    def run_py_script(*args: str, check: bool = True) -> subprocess.CompletedProcess:
        args_list = list(args)
        if "--no-notify" in args_list:
            args_list.remove("--no-notify")
            args_list.insert(0, "--no-notify")  # 全局参数须位于子命令之前
        args = tuple(args_list)
        r = subprocess.run(
            [sys.executable, "-B", str(portable_script), *args],
            cwd=str(p_port), capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=30,
        )
        if check and r.returncode != 0:
            raise AssertionError(f"zhishi_notes.py {args} 失败(rc={r.returncode}):\n{r.stdout}\n{r.stderr}")
        return r

    try:
        # 1. 冷启动 + 托盘图标 + 便携数据目录隔离
        begin("cold_start", "便携版冷启动：自动使用 exe 旁 data 目录、系统托盘图标真实显示")
        inst.write_initial_config()
        inst.start()
        hwnd = inst.hwnd()
        pid = inst.proc.pid  # type: ignore[union-attr]
        user32_pid = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(user32_pid))
        assert user32_pid.value == pid, f"快照 hwnd 所属 PID {user32_pid.value} != 子进程 PID {pid}"
        assert inst.data_dir.exists(), "便携 data 目录未自动创建"
        inst.wait_until(lambda s: tray_icon_exists(hwnd), timeout=8, desc="Shell 中托盘图标真实出现")
        ok(f"PID={pid}, data={inst.data_dir}")

        # 2. 唤醒主面板（真实点击任务栏时钟优先；CI 无时钟控件时广播 ZhishiCalendarShow）
        begin("show_panel", "主面板唤醒（任务栏时钟 / ZhishiCalendarShow）与可见性")
        center = find_taskbar_clock_center()
        how = f"ZhishiCalendarShow 广播（input_mode={'sendinput' if NATIVE_INPUT else 'window_messages'}）"
        if center and NATIVE_INPUT:
            real_click_screen(center[0], center[1])
            try:
                inst.wait_until(lambda s: s.get("visible") and user32.IsWindowVisible(s["hwnd"]), timeout=2.0, desc="点击时钟弹窗")
                how = "真实鼠标点击任务栏时钟"
            except AssertionError:
                broadcast_named_msg("ZhishiCalendarShow")
                inst.wait_until(lambda s: s.get("visible") and user32.IsWindowVisible(s["hwnd"]), timeout=5, desc="广播唤醒主面板")
        else:
            broadcast_named_msg("ZhishiCalendarShow")
            inst.wait_until(lambda s: s.get("visible") and user32.IsWindowVisible(s["hwnd"]), timeout=5, desc="广播唤醒主面板")
        inst.wait_until(lambda s: bool(s.get("hots")), timeout=5, desc="主面板完成首帧绘制并产出热区")
        save_window_bmp(hwnd, artifacts / "01_main.png.bmp")
        ok(f"唤醒方式：{how}")

        # 3. 真实鼠标点击右上角设置齿轮
        begin("open_settings_mouse", "真实鼠标点击「设置」齿轮进入常规设置")
        inst.click_hot("SettingsBtn")
        inst.wait_until(lambda s: s.get("settings_open") and s.get("settings_tab") == "general", desc="打开常规设置")
        ok("点击 SettingsBtn 后设置页打开")

        # 4. 托盘开关（真实点击，验证 Shell 图标真实消失/恢复与持久化）
        begin("tray_toggle", "常规设置「显示托盘图标」开关：真实点击关→Shell 图标消失→开→恢复")
        inst.wheel_to_hot("TrayIcon")
        inst.click_hot("TrayIcon")
        inst.wait_until(lambda s: s.get("tray_icon") is False and not tray_icon_exists(hwnd), desc="关闭后托盘图标真实消失")
        assert inst.read_config().get("tray_icon") is False, "config.json 未持久化 tray_icon=false"
        # 隐藏托盘状态下验证用户仍可通过信号找回面板（发广播前先隐藏再唤醒）
        broadcast_named_msg("ZhishiCalendarShow")
        time.sleep(0.2)
        inst.wheel_to_hot("TrayIcon")
        inst.click_hot("TrayIcon")
        inst.wait_until(lambda s: s.get("tray_icon") is True and tray_icon_exists(hwnd), desc="开启后托盘图标真实恢复")
        assert inst.read_config().get("tray_icon") is True, "config.json 未持久化 tray_icon=true"
        ok("tray_icon 双向切换 + Shell_NotifyIconGetRect 真实验证通过")

        # 5. 布局切换热区与 Tab 切换（真实点击切到功能页）
        begin("features_tab", "切换到「功能」Tab：三卡控件热区完整、右边缘对齐、互不重叠")
        for _attempt in range(4):
            try:
                st0 = inst.snapshot()
                if not st0.get("visible"):
                    broadcast_named_msg("ZhishiCalendarShow")
                    inst.wait_until(lambda s: s.get("visible") and user32.IsWindowVisible(int(s["hwnd"])), timeout=5, desc="唤醒主面板")
                if not inst.snapshot().get("settings_open"):
                    inst.click_hot("SettingsBtn")
                    inst.wait_until(lambda s: s.get("settings_open"), timeout=5, desc="重新打开设置页")
                inst.click_hot("StTab(Features)")
                inst.wait_until(lambda s: s.get("settings_tab") == "features", desc="切到功能页")
                for need in ("StEvSw", "StChimeSw", "StReloadCfg", "StReloadNotes"):
                    inst.wheel_to_hot(need)
                s = inst.snapshot()
                rcfg = inst.find_hot("StReloadCfg", s)
                rnotes = inst.find_hot("StReloadNotes", s)
                assert rcfg and rnotes, "两个重载按钮热区缺失"
                assert abs((rcfg["x"] + rcfg["w"]) - (rnotes["x"] + rnotes["w"])) < 1.0, "两个重载按钮右边缘未对齐"
                assert abs(rcfg["y"] - rnotes["y"]) >= rcfg["h"] - 0.5, "两个重载按钮发生重叠"
                assert "StDefTime" not in {h["name"] for h in s.get("hots", [])}, "已移除的全天提醒时刻热区仍存在"
                break
            except AssertionError:
                # 仅当失败伴随主面板被外部焦点切换收起/设置被关闭时重试；真实布局断言失败立即抛出
                st_err = inst.snapshot()
                if _attempt == 3 or (st_err.get("visible") and st_err.get("settings_open") and st_err.get("settings_tab") == "features"):
                    raise
        ok("功能页控件齐全、无 StDefTime、重载按钮对齐不重叠")

        # 6. 开启记事插件（真实点击 StEvSw）
        begin("enable_events", "开启记事插件：真实点击 StEvSw，插件 DLL 加载")
        inst.wheel_to_hot("StEvSw")
        inst.click_hot("StEvSw")
        inst.wait_until(lambda st: st.get("events_on") and inst.read_config().get("events_enabled") is True, desc="记事插件开启")
        assert inst.snapshot().get("today_badge", 0) == 0
        save_window_bmp(hwnd, artifacts / "02_features_light.bmp")
        ok("记事插件已启用并加载 DLL")

        # 7. AI 脚本 add 自动发信号立即重载（不点任何界面按钮）
        begin("ai_add_auto_reload", "AI 脚本写待办（不带 --data-dir 自动定位便携 data）→ 自动发广播信号 → 徽标毫秒级刷新")
        r_add = run_py_script("add", "--type", "todo", "--title", "AI买牛奶", "--date", today)
        assert "已通知运行中的日历立即重新加载" in (r_add.stdout + r_add.stderr), f"脚本输出未包含通知成功提示: {r_add.stdout}"
        inst.wait_until(lambda st: st.get("today_badge") == 1, desc="今日徽标自动刷新为 1")
        ok("外部写入后未触碰界面，徽标自动 0→1")

        # 8. 外部静默改文件（不发信号）：后台 0 轮询，徽标与主题均不自动变
        begin("no_background_polling", "手改 notes.json 与 config.json 不发信号：等待 2 秒确认后台 0 轮询")
        run_py_script("add", "--type", "todo", "--title", "静默第二条", "--date", today, "--no-notify")
        cfg_path = inst.data_dir / "config.json"
        raw_cfg = json.loads(cfg_path.read_text(encoding="utf-8"))
        raw_cfg["theme"] = "dark"
        cfg_path.write_text(json.dumps(raw_cfg, ensure_ascii=False), encoding="utf-8")
        time.sleep(2.0)
        st = inst.snapshot()
        assert st.get("today_badge") == 1, f"未发信号时徽标竟自动变为 {st.get('today_badge')}"
        assert st.get("dark") is False, "未发信号时深色配置竟自动热加载"
        ok("2 秒内徽标和主题均保持不变（无隐性自动加载）")

        # 9. 手动「重载待办数据」：只刷新 notes，不加载 config 改动
        begin("manual_reload_notes_only", "真实鼠标点「重载待办数据」→ 徽标 1→2，主题仍为浅色（未串改配置）")
        inst.wheel_to_hot("StReloadNotes")
        time.sleep(0.1)
        inst.click_hot("StReloadNotes")
        inst.wait_until(lambda st: st.get("today_badge") == 2, desc="重载待办数据后徽标刷新为 2")
        assert inst.snapshot().get("dark") is False, "重载待办数据时不应重读 config.json"
        ok("StReloadNotes 只重读 notes.json，未触碰 config.json")

        # 10. 手动「重载配置」：只刷新 config（主题变深），不加载 notes 改动
        begin("manual_reload_cfg_only", "真实鼠标点「重载配置」→ 深色立即生效，徽标不加载刚外部新增的第三条")
        run_py_script("add", "--type", "todo", "--title", "外部第三条", "--date", today, "--no-notify")
        inst.wheel_to_hot("StReloadCfg")
        inst.click_hot("StReloadCfg")
        inst.wait_until(lambda st: st.get("dark") is True, desc="重载配置后深色主题生效")
        assert inst.snapshot().get("today_badge") == 2, "重载配置时不应刷新 notes.json 徽标"
        # 把主题改回浅色并重载恢复浅色（清理手改）
        raw_cfg["theme"] = "light"
        cfg_path.write_text(json.dumps(raw_cfg, ensure_ascii=False), encoding="utf-8")
        time.sleep(0.3)
        inst.click_hot("StReloadCfg")
        inst.wait_until(lambda st: st.get("dark") is False, desc="恢复浅色配置")
        # 再点「重载待办数据」把徽标刷到真实值 3
        inst.click_hot("StReloadNotes")
        inst.wait_until(lambda st: st.get("today_badge") == 3, desc="同步徽标至 3")
        ok("重载配置与重载待办数据职责完全分离")
        save_window_bmp(hwnd, artifacts / "03_features_reloaded.bmp")

        # 11. 独立 notify 子命令 与 exe --reload 通道
        begin("signal_channels", "`zhishi_notes.py notify` 与 `zhishi-calendar.exe --reload` 均能触发立即重载且不重启主进程")
        run_py_script("add", "--type", "todo", "--title", "第四条notify测试", "--date", today, "--no-notify")
        run_py_script("notify")
        inst.wait_until(lambda st: st.get("today_badge") == 4, desc="notify 子命令触发徽标刷新至 4")
        run_py_script("add", "--type", "todo", "--title", "第五条exe reload测试", "--date", today, "--no-notify")
        subprocess.run([str(p_port / "zhishi-calendar.exe"), "--reload"], cwd=str(p_port), check=True, timeout=10)
        inst.wait_until(lambda st: st.get("today_badge") == 5, desc="exe --reload 触发徽标刷新至 5")
        assert inst.proc and inst.proc.poll() is None and inst.proc.pid == pid, "主日历进程不应被重启或退出"
        # 清理测试用额外待办（保留第一条 AI买牛奶，删除其余 4 条）
        for ev_item in list(inst.read_notes_events()):
            if ev_item.get("title") != "AI买牛奶":
                run_py_script("delete", ev_item["id"])
        inst.wait_until(lambda st: st.get("today_badge") == 1, desc="清理后徽标回到 1")
        ok("notify 与 --reload 通道正常，主进程 PID 未变，多余测试数据已清理")

        # 12. 记事窗口真实鼠标键盘操作：打开 → 新建 → 中英文输入 → 保存 → 徽标+1 → 关闭
        begin("notes_window_typing", "真实鼠标打开记事窗口、点击新建、键盘+WM_CHAR 输入中英文标题、保存落盘并刷新徽标")
        inst.wheel_to_hot("StEvSw")  # 确保当前在功能页顶部附近，切回主面板先关设置或直接点标题栏 EventsBtn（主面板顶部不受滚动影响）
        # 关掉设置页回主面板（点右上角 StClose）
        inst.click_hot("StClose")
        inst.wait_until(lambda st: not st.get("settings_open"), desc="关闭设置页回主面板")
        time.sleep(0.15)
        inst.click_hot("EventsBtn")
        inst.wait_until(lambda st: st.get("ev_opened") and user32.IsWindowVisible(st["ev_hwnd"]), desc="记事窗口弹出可见")
        time.sleep(0.2)
        # 新建按钮可能在记事窗口筛选视图下也可用；若当前不在列表页先点 ev::Back（有 Back 时）
        if not inst.find_hot("ev::Add"):
            for cand in ("ev::Back",):
                if inst.find_hot(cand):
                    inst._raw_click_hot(cand, "ev", None)
                    time.sleep(0.2)
        inst.wait_until(lambda st: bool(inst.find_hot("ev::Add", st)), desc="记事列表出现 + 新建按钮")
        inst._raw_click_hot("ev::Add", "ev", None)
        time.sleep(0.25)
        assert inst.ev_hwnd() and user32.IsWindow(inst.ev_hwnd())
        # 真实鼠标点击标题输入框热区，确保系统键盘焦点落在标题字段（不依赖默认焦点假设）
        inst.wait_until(lambda st: bool(inst.find_hot("ev::Field(Title)", st)), desc="标题输入框热区就绪")
        inst._raw_click_hot("ev::Field(Title)", "ev", None)
        time.sleep(0.15)
        # 注意：window_messages 模式下 WM_CHAR 直接投递到记事窗，切勿 SetForegroundWindow 抢真实系统焦点，
        # 否则会激活用户的中文输入法，把用户真实击键/候选词（WM_IME_COMPOSITION）混进测试草稿导致串字。
        # 先故意多打一个 X 再按退格删掉（验证退格键），再输入英文数字 + 中文
        typed_en = "E2EMilk"
        if NATIVE_INPUT:
            user32.SetForegroundWindow(inst.ev_hwnd())
            time.sleep(0.1)
            type_ascii(typed_en + "X")
            user32.keybd_event(0x08, 0, 0, None)  # VK_BACK
            time.sleep(0.02)
            user32.keybd_event(0x08, 0, KEYEVENTF_KEYUP, None)
        else:
            for ch in typed_en + "X":
                user32.PostMessageW(inst.ev_hwnd(), WM_CHAR, ord(ch), 0)
                time.sleep(0.012)
            user32.PostMessageW(inst.ev_hwnd(), 0x0100, 0x08, 0x000E0001)  # WM_KEYDOWN Backspace
        time.sleep(0.05)
        for ch in "买面包":
            user32.PostMessageW(inst.ev_hwnd(), WM_CHAR, ord(ch), 0)
            time.sleep(0.02)
        expected_title = typed_en + "买面包"
        inst.wait_until(lambda st: bool(inst.find_hot("ev::Save", st)), desc="编辑页保存按钮热区就绪")
        time.sleep(0.2)
        inst._raw_click_hot("ev::Save", "ev", None)
        inst.wait_until(
            lambda st: any(e.get("title") == expected_title for e in inst.read_notes_events()) and st.get("today_badge") == 2,
            timeout=6, desc=f"notes.json 出现 {expected_title} 且徽标刷新为 2",
        )
        save_window_bmp(inst.ev_hwnd(), artifacts / "04_notes_after_save.bmp")
        inst._raw_click_hot("ev::Close", "ev", None)
        inst.wait_until(lambda st: not st.get("ev_opened"), desc="关闭记事窗口")
        ok(f"记事窗口内键盘+中文输入 {expected_title!r} 保存成功并落盘，关闭正常")

        # 13. 报时开关、音色切换、试听中关闭报时立即停止声音（Code Review 修复回归）
        begin("chime_preview_stop_on_disable", "报时试听中直接关闭报时开关 → 立即停声且按钮复位；报时关闭时音色不可点")
        inst.click_hot("SettingsBtn")
        inst.wait_until(lambda st: st.get("settings_open"), desc="重开设置页")
        inst.click_hot("StTab(Features)")
        inst.wait_until(lambda st: st.get("settings_tab") == "features", desc="进入功能页")
        st0 = inst.snapshot()
        chime_was_on = bool(st0.get("chime_on"))
        if not chime_was_on:
            inst.wheel_to_hot("StChimeSw")
            inst.click_hot("StChimeSw")
            inst.wait_until(lambda st: st.get("chime_on") is True, desc="开启报时")
        inst.click_hot("StChimeSound(1)")
        inst.wait_until(lambda st: inst.read_config().get("chime", {}).get("sound") == "bell", desc="切换音色为 bell 并持久化")
        inst.click_hot("StChimeTest")
        inst.wait_until(lambda st: st.get("sound_playing") is True, desc="试听播放状态生效")
        inst.click_hot("StChimeSw")
        inst.wait_until(lambda st: st.get("chime_on") is False and st.get("sound_playing") is False, desc="关闭报时立即停止试听")
        # 报时关闭时音色标签不注册热区（彻底防误触），且原有音色保持不变
        before_sound = inst.read_config()["chime"]["sound"]
        s_off = inst.wait_until(lambda st: st.get("chime_on") is False, desc="确认报时关闭态")
        assert inst.find_hot("StChimeSound(0)", s_off) is None, "报时关闭时不应注册音色标签热区"
        assert inst.find_hot("StChimeTest", s_off) is None, "报时关闭时不应注册试听按钮热区"
        assert inst.find_hot("StChimeFrom", s_off) is None, "报时关闭时不应注册时段下拉热区"
        assert inst.read_config()["chime"]["sound"] == before_sound, "报时关闭时音色不应变化"
        save_window_bmp(hwnd, artifacts / "05_features_chime_off.bmp")
        ok("报时开关、音色持久化、试听中关报时停声、关闭态防误触全部通过")

        # 14. 横版双列功能页：真实点击布局切到左右，验证左右两列排布与右列按钮真实可点
        begin("landscape_features", "切换横版（左右）布局：功能页自动双列，右列按钮在横版下真实点击有效")
        inst.click_hot("StTab(General)")
        inst.wait_until(lambda st: st.get("settings_tab") == "general", desc="切回常规设置")
        inst.wheel_to_hot("Layout(2)")
        inst.click_hot("Layout(2)")
        inst.wait_until(lambda st: st.get("landscape") is True, desc="窗口切换为左右横版")
        inst.click_hot("StTab(Features)")
        inst.wait_until(lambda st: st.get("settings_tab") == "features" and st.get("landscape") is True, desc="横版下打开功能页")
        time.sleep(0.3)
        s = inst.snapshot()
        # 横版设置页固定与主面板等高：切换各标签页窗口高度必须一致，不允许上下跳动
        h_base = s.get("panel_h")
        for tab in ("general", "appearance", "about", "features"):
            label = {"general": "General", "appearance": "Appearance", "about": "About", "features": "Features"}[tab]
            inst.click_hot(f"StTab({label})")
            inst.wait_until(lambda st, t=tab: st.get("settings_tab") == t, desc=f"横版切到 {tab} 标签页")
            time.sleep(0.2)
            st_now = inst.snapshot()
            assert abs((st_now.get("panel_h") or 0) - h_base) < 0.01, (
                f"横版切换标签页时窗口高度跳动：{tab} panel_h={st_now.get('panel_h')} 基线={h_base}"
            )
        inst.click_hot("StTab(Features)")
        inst.wait_until(lambda st: st.get("settings_tab") == "features", desc="横版切回功能页")
        time.sleep(0.2)
        s = inst.snapshot()
        h_ev = inst.find_hot("StEvSw", s)
        h_notes = inst.find_hot("StReloadNotes", s)
        assert h_ev and h_notes, "横版下缺少左右列热区"
        assert h_notes["x"] > h_ev["x"] + h_ev["w"] + 4, f"横版未形成左右双列: ev={h_ev}, notes={h_notes}"
        assert h_notes["y"] < s.get("panel_h", 600), "横版右列重载按钮超出窗口底部"
        # 外部静默改一条待办，用横版右列的重载待办按钮点掉刷新
        run_py_script("add", "--type", "todo", "--title", "横版验证待办", "--date", today, "--no-notify")
        time.sleep(0.2)
        badge_before = inst.snapshot().get("today_badge")
        inst.wheel_to_hot("StReloadNotes")
        inst.click_hot("StReloadNotes")
        inst.wait_until(lambda st: st.get("today_badge") == badge_before + 1, desc="横版右列重载待办按钮点击生效")
        save_window_bmp(hwnd, artifacts / "06_landscape_features.bmp")
        # 横版下外观页同样分两列可用：外观模式跨两列，文字在左 / 背景图在右、材质在左 / 透明度在右
        inst.click_hot("StTab(Appearance)")
        inst.wait_until(lambda st: st.get("settings_tab") == "appearance" and st.get("landscape") is True, desc="横版下打开外观页")
        time.sleep(0.25)
        # 短屏（如 768 高）切横版后窗口必须完整落在可用工作区内，否则顶部控件（标题 / 标签页 / 外观模式）会被顶出屏幕点不到
        wa = wintypes.RECT()
        ctypes.windll.user32.SystemParametersInfoW(0x0030, 0, ctypes.byref(wa), 0)  # SPI_GETWORKAREA
        rc_w = wintypes.RECT()
        user32.GetWindowRect(int(inst.snapshot()["hwnd"]), ctypes.byref(rc_w))
        assert wa.right > wa.left and wa.bottom > wa.top, f"读取可用工作区失败：{wa.left},{wa.top},{wa.right},{wa.bottom}"
        assert rc_w.top >= wa.top and rc_w.bottom <= wa.bottom and rc_w.left >= wa.left and rc_w.right <= wa.right, (
            f"横版外观页窗口超出可用工作区：win=({rc_w.left},{rc_w.top},{rc_w.right},{rc_w.bottom}) "
            f"work=({wa.left},{wa.top},{wa.right},{wa.bottom}) panel_h={inst.snapshot().get('panel_h')}"
        )
        s_la = inst.snapshot()
        for need in (
            [f"Theme({i})" for i in range(4)]
            + [f"StAccent({i})" for i in range(9)]
            + [f"StColorChip({i})" for i in range(6)]
            + [f"StStyleSlider({k})" for k in range(4)]
            + ["Glass", "StSkinUpload"]
        ):
            assert inst.find_hot(need, s_la) is not None, f"横版外观页缺少热区 {need}"
        h_chip = inst.find_hot("StColorChip(0)", s_la)
        h_up = inst.find_hot("StSkinUpload", s_la)
        h_glass = inst.find_hot("Glass", s_la)
        h_bga = inst.find_hot("StStyleSlider(1)", s_la)
        assert h_chip["x"] + h_chip["w"] < h_up["x"], f"横版外观页文字/背景图未左右分栏：chip={h_chip} upload={h_up}"
        assert h_glass["x"] + h_glass["w"] < h_bga["x"], f"横版外观页材质/透明度未左右分栏：glass={h_glass} bgAlpha={h_bga}"
        assert h_bga["y"] > h_up["y"], "横版外观页第二行应位于自定义背景图下方"
        # 横版下真实点击预设色点与外观模式
        inst.click_hot("StAccent(1)")
        inst.wait_until(lambda st: st.get("accent_preset") == "vermilion", desc="横版点击预设颜色生效")
        inst.click_hot("StAccent(0)")
        inst.wait_until(lambda st: st.get("accent_preset") == "default", desc="横版恢复经典预设")
        inst.click_hot("Theme(2)")
        inst.wait_until(lambda st: st.get("app_mode") == "dark", desc="横版点击深色模式生效")
        inst.click_hot("Theme(1)")
        inst.wait_until(lambda st: st.get("app_mode") == "light", desc="横版恢复浅色模式")
        save_window_bmp(hwnd, artifacts / "06b_landscape_appearance.bmp")
        # 切回竖版与浅色
        inst.click_hot("StTab(General)")
        inst.wait_until(lambda st: st.get("settings_tab") == "general", desc="横版切回常规")
        inst.wheel_to_hot("Layout(1)")
        inst.click_hot("Layout(1)")
        inst.wait_until(lambda st: st.get("landscape") is False, desc="恢复竖版")
        ok("横版双列布局坐标与热区命中完全正确")

        # 15. 重启生效路径：手改配置不通知 → --exit 正常退出（托盘消失）→ 重新启动后生效
        begin("restart_applies_config", "手改 config.json 不点重载 → 正常退出 → 重启日历后手改生效（含托盘隐藏持久化）")
        cfg_raw = json.loads(cfg_path.read_text(encoding="utf-8"))
        cfg_raw["theme"] = "dark"
        cfg_raw["tray_icon"] = False
        cfg_path.write_text(json.dumps(cfg_raw, ensure_ascii=False), encoding="utf-8")
        inst.stop()
        assert inst.proc is None or inst.proc.poll() is not None
        assert not tray_icon_exists(hwnd), "退出后旧托盘图标仍存在"
        inst.start()
        st = inst.wait_until(lambda st: st.get("hwnd") and st.get("panel_w"), desc="重启后状态快照就绪")
        assert st.get("dark") is True, "重启后手改的深色配置未生效"
        assert st.get("tray_icon") is False, "重启后手改的隐藏托盘配置未生效"
        inst.wait_until(lambda st: not tray_icon_exists(int(st["hwnd"])), desc="重启后托盘图标确实未显示")
        # 恢复显示托盘图标（通过广播信号重载 config）
        cfg_raw["tray_icon"] = True
        cfg_raw["theme"] = "light"
        cfg_path.write_text(json.dumps(cfg_raw, ensure_ascii=False), encoding="utf-8")
        run_py_script("notify")
        new_hwnd = int(inst.snapshot()["hwnd"])
        inst.wait_until(lambda st: st.get("tray_icon") is True and tray_icon_exists(new_hwnd), desc="信号重载恢复托盘图标显示")
        ok("重启生效与信号重载恢复均验证通过")

        # 16. 真实单实例：再次启动 exe（模拟双击桌面快捷方式）唤醒已有隐藏实例并自行退出
        begin("single_instance_wakeup", "托盘静默状态下再次运行 exe（模拟双击快捷方式）→ 单实例拦截并弹出已有主面板")
        other_pids = list_other_calendar_pids({int(inst.proc.pid)})  # type: ignore[union-attr]
        if other_pids:
            skip(f"检测到非本次测试的日历进程 PID={other_pids}，为避免打扰用户桌面跳过全局 Show 广播验证")
        else:
            inst.stop()
            # 干净启动一个静默隐藏实例（不广播 Show）
            cfg_raw["layout"] = "portrait"
            cfg_path.write_text(json.dumps(cfg_raw, ensure_ascii=False), encoding="utf-8")
            inst.start()
            first_pid = inst.proc.pid  # type: ignore[union-attr]
            first_hwnd = inst.hwnd()
            assert not inst.snapshot().get("visible"), "冷启动应保持托盘静默不弹面板"
            # 模拟用户双击桌面快捷方式：直接再次启动同一个 exe（同样环境变量含 ZHISHI_MUTEX_SUFFIX）
            env = os.environ.copy()
            env["ZHISHI_MUTEX_SUFFIX"] = inst.mutex_suffix
            env["ZHISHI_NO_UPDATE"] = "1"
            env["ZHISHI_NO_HOLIDAY"] = "1"
            second = subprocess.Popen([str(p_port / "zhishi-calendar.exe")], cwd=str(p_port), env=env)
            second.wait(timeout=10)
            assert second.returncode == 0, "第二次启动进程应自行正常退出"
            inst.wait_until(
                lambda st: st.get("visible") and int(st.get("hwnd") or 0) == first_hwnd and user32.IsWindowVisible(first_hwnd),
                timeout=6, desc="已有实例收到唤醒并弹出原主面板",
            )
            assert inst.proc is not None and inst.proc.poll() is None and inst.proc.pid == first_pid, "原实例应继续运行且 PID 不变"
            assert list_other_calendar_pids({first_pid}) == [], "不应残留第二个日历进程"
            ok(f"第二个进程 rc=0 自行退出，原实例 PID={first_pid} 弹出主面板")

        # 17. 外观 · 预设颜色与自定义背景图：9 色点、浓度拖拽滑块、图库（最多 6 张可切换/删除）、旧皮肤字段迁移与恢复默认
        begin("appearance_presets", "外观 Tab：9 个预设颜色色点、背景浓度滑块、自定义图库（最多 6 张切换/删除）与持久化")
        st0 = inst.snapshot()
        if not st0.get("visible"):
            broadcast_named_msg("ZhishiCalendarShow")
            inst.wait_until(lambda s: s.get("visible"), timeout=6, desc="唤醒主面板")
        # 标题栏快捷外观图标：固定在设置齿轮左侧，点击直接进入设置·外观页
        if not st0.get("settings_open"):
            s_title = inst.wait_until(
                lambda s: inst.find_hot("SkinBtn", s) is not None and inst.find_hot("SettingsBtn", s) is not None,
                timeout=5, desc="标题栏显示快捷外观图标热区",
            )
            s_title = s_title if isinstance(s_title, dict) and s_title else inst.snapshot()
            sk_h = inst.find_hot("SkinBtn", s_title)
            gear_h = inst.find_hot("SettingsBtn", s_title)
            assert sk_h is not None and gear_h is not None, "缺少 SkinBtn 或 SettingsBtn 热区"
            assert abs((sk_h["x"] + sk_h["w"]) - gear_h["x"]) <= 4.0, f"SkinBtn 未紧邻设置齿轮左侧：{sk_h} vs {gear_h}"
            inst.click_hot("SkinBtn")
            inst.wait_until(lambda s: s.get("settings_open") and s.get("settings_tab") == "appearance", timeout=5, desc="SkinBtn 点击直达外观页")
        else:
            inst.click_hot("StTab(Appearance)")
        inst.wait_until(lambda s: s.get("settings_tab") == "appearance", desc="切到外观页")
        s_ap = inst.snapshot()
        for need in (
            [f"StAccent({i})" for i in range(9)]
            + [f"StColorChip({i})" for i in range(6)]
            + [f"StStyleSlider({k})" for k in range(4)]
            + ["StSkinUpload"]
        ):
            assert inst.find_hot(need, s_ap) is not None, f"外观页缺少热区 {need}"

        # 预设颜色：朱砂红 / 琥珀点击立即生效并写入 accent_preset（不启用背景图、不切换外观模式）
        inst.wheel_to_hot("StAccent(1)")
        inst.click_hot("StAccent(1)")
        st_pre = inst.wait_until(lambda s: s.get("accent_preset") == "vermilion", desc="切换预设颜色·朱砂红")
        assert st_pre.get("skin") == "default", f"点预设颜色不应启用背景图：{st_pre.get('skin')}"
        assert st_pre.get("app_mode") == "light", f"点预设颜色不应切换外观模式：{st_pre.get('app_mode')}"
        disk_cfg = json.loads(cfg_path.read_text(encoding="utf-8"))
        assert disk_cfg.get("accent_preset") == "vermilion", f"config.json 未持久化 accent_preset：{disk_cfg.get('accent_preset')}"
        inst.click_hot("StAccent(5)")
        inst.wait_until(lambda s: s.get("accent_preset") == "amber", desc="切换预设颜色·琥珀")
        assert json.loads(cfg_path.read_text(encoding="utf-8")).get("accent_preset") == "amber", "config.json 未持久化琥珀预设"

        # 背景图浓度滑块：98% → 约 25%，松手写 config.json；点轨道中点回到 50%
        inst.wheel_to_hot("StStyleSlider(3)")
        inst.drag_hot("StStyleSlider(3)", 0.98, 0.25)
        inst.wait_until(
            lambda s: isinstance(s.get("skin_level_pct"), int) and 20 <= s.get("skin_level_pct") <= 30,
            desc="拖拽滑块改变背景图浓度",
        )
        pct_after = inst.snapshot().get("skin_level_pct")
        disk_cfg = json.loads(cfg_path.read_text(encoding="utf-8"))
        assert disk_cfg.get("skin_level_pct") == pct_after, (
            f"config.json 未持久化 skin_level_pct：{disk_cfg.get('skin_level_pct')} vs {pct_after}"
        )
        assert disk_cfg.get("skin_level") == round(pct_after / 25), f"skin_level 未随百分比同步：{disk_cfg.get('skin_level')}"
        inst.drag_hot("StStyleSlider(3)", 0.5, 0.5)
        inst.wait_until(lambda s: s.get("skin_level_pct") == 50, desc="点击轨道中点恢复 50% 浓度")
        assert json.loads(cfg_path.read_text(encoding="utf-8")).get("skin_level_pct") == 50, "config.json 未保存 50% 浓度"

        # 自定义背景图：写入真实 BMP 到 skins/ 并手改 config.json → 广播信号重载立即生效（无后台轮询也可显式触发）
        skins_dir = inst.data_dir / "skins"
        skins_dir.mkdir(parents=True, exist_ok=True)
        sample_bmp = skins_dir / "e2e_custom_skin.bmp"
        bw, bh = 64, 48
        row_bytes = (bw * 3 + 3) & ~3
        rows = bytearray()
        for yy in range(bh - 1, -1, -1):
            row = bytearray()
            for xx in range(bw):
                row += bytes((int(200 - yy * 2), int(120 + xx), int(80 + xx * 2)))
            row += b"\x00" * (row_bytes - len(row))
            rows += row
        hdr_sz = 54
        bmp_bytes = (
            struct.pack("<2sIHHI", b"BM", hdr_sz + len(rows), 0, 0, hdr_sz)
            + struct.pack("<IiiHHIIiiII", 40, bw, bh, 1, 24, 0, len(rows), 2835, 2835, 0, 0)
            + bytes(rows)
        )
        sample_bmp.write_bytes(bmp_bytes)
        raw_cfg_s = json.loads(cfg_path.read_text(encoding="utf-8"))
        raw_cfg_s["skin"] = "custom"
        raw_cfg_s["skin_file"] = str(sample_bmp)
        raw_cfg_s["skin_images"] = [str(sample_bmp)]
        raw_cfg_s["skin_level"] = 3
        raw_cfg_s.pop("skin_level_pct", None)
        cfg_path.write_text(json.dumps(raw_cfg_s, ensure_ascii=False), encoding="utf-8")
        subprocess.run([str(p_port / "zhishi-calendar.exe"), "--reload"], cwd=str(p_port), check=True, timeout=10)
        inst.wait_until(lambda s: s.get("skin") == "custom", desc="信号重载后启用自定义背景图")
        st_s = inst.wait_until(lambda s: s.get("skin_level_pct") == 75, desc="旧浓度档位 3 自动折算为 75%")
        assert st_s.get("skin_level") == 3, f"旧 skin_level 折算异常：{st_s.get('skin_level')}"

        # 外围图库：当前图片在图库第 1 格；删除当前图 → 回退纯色底并清理磁盘副本
        inst.click_hot("StTab(Features)")
        inst.wait_until(lambda s: s.get("settings_tab") == "features", desc="切到功能页")
        inst.click_hot("StTab(Appearance)")
        inst.wait_until(lambda s: s.get("settings_tab") == "appearance", desc="切回外观页查看图库")
        inst.wheel_to_hot("StSkinPick(0)")
        s_gal = inst.wait_until(lambda s: inst.find_hot("StSkinDelete(0)", s) is not None, desc="图库出现删除按钮")
        assert inst.find_hot("StSkinPick(0)", s_gal) is not None, "图库缺少缩略图热区 StSkinPick(0)"
        assert inst.find_hot("StSkinUpload", s_gal) is not None, "图库未满 6 张时应显示「添加图片」格"
        inst.click_hot("StSkinDelete(0)")
        inst.wait_until(
            lambda s: s.get("skin") == "default" and (s.get("skin_images") or []) == [],
            desc="删除当前自定义图片后回退纯色底",
        )
        assert json.loads(cfg_path.read_text(encoding="utf-8")).get("skin_images") == [], "config.json 未移除已删除图片"
        time.sleep(0.3)
        assert not sample_bmp.exists(), "删除图库图片应清理磁盘副本"

        # 6 张图库上限：预置 6 张图片 → 显示 6 格且不再显示「添加图片」格，点第 6 格切换背景
        multi = []
        for i in range(6):
            mp = skins_dir / f"e2e_gallery_{i}.bmp"
            mp.write_bytes(bmp_bytes)
            multi.append(mp)
        raw_cfg_s = json.loads(cfg_path.read_text(encoding="utf-8"))
        raw_cfg_s["skin"] = "custom"
        raw_cfg_s["skin_file"] = str(multi[0])
        raw_cfg_s["skin_images"] = [str(p) for p in multi]
        raw_cfg_s["skin_level_pct"] = 40
        cfg_path.write_text(json.dumps(raw_cfg_s, ensure_ascii=False), encoding="utf-8")
        subprocess.run([str(p_port / "zhishi-calendar.exe"), "--reload"], cwd=str(p_port), check=True, timeout=10)
        s_full = inst.wait_until(
            lambda s: s.get("skin") == "custom" and len(s.get("skin_images") or []) == 6,
            desc="重载 6 张自定义图库",
        )
        assert s_full.get("skin_level_pct") == 40, f"skin_level_pct 未重载：{s_full.get('skin_level_pct')}"
        inst.click_hot("StTab(Features)")
        inst.wait_until(lambda s: s.get("settings_tab") == "features", desc="切到功能页")
        inst.click_hot("StTab(Appearance)")
        inst.wait_until(lambda s: s.get("settings_tab") == "appearance", desc="切到外观页查看满图库")
        s_full2 = inst.wait_until(
            lambda s: all(inst.find_hot(f"StSkinPick({i})", s) is not None for i in range(6)),
            desc="图库显示 6 张缩略图",
        )
        assert inst.find_hot("StSkinUpload", s_full2) is None, "图库满 6 张时不应再显示「添加图片」格"
        inst.wheel_to_hot("StSkinPick(5)")
        inst.click_hot("StSkinPick(5)")
        inst.wait_until(lambda s: s.get("skin_file") == str(multi[5]), desc="点击第 6 张图库图片切换自定义背景")
        assert json.loads(cfg_path.read_text(encoding="utf-8")).get("skin_file") == str(multi[5]), "config.json 未记录切换后的图库图片"
        # 删除第 2 张（非当前）：其余保留、当前不变、磁盘副本被清理
        inst.click_hot("StSkinDelete(1)")
        inst.wait_until(lambda s: len(s.get("skin_images") or []) == 5, desc="删除非当前图库图片")
        assert inst.snapshot().get("skin_file") == str(multi[5]), "删除非当前图片不应改变当前背景"
        time.sleep(0.3)
        assert not multi[1].exists(), "删除图库图片应清理磁盘副本"

        # 旧版字段迁移：外部把 skin 改成旧预设名 celadon 且 accent_preset 为空（旧配置形态）→ 重载后迁到 accent_preset 且 skin 归一 default
        raw_cfg_s = json.loads(cfg_path.read_text(encoding="utf-8"))
        raw_cfg_s["skin"] = "celadon"
        raw_cfg_s["accent_preset"] = None
        cfg_path.write_text(json.dumps(raw_cfg_s, ensure_ascii=False), encoding="utf-8")
        time.sleep(0.2)
        inst.click_hot("StTab(Features)")
        inst.wait_until(lambda s: s.get("settings_tab") == "features", desc="切到功能页找重载配置按钮")
        inst.wheel_to_hot("StReloadCfg")
        inst.click_hot("StReloadCfg")
        inst.wait_until(
            lambda s: s.get("accent_preset") == "celadon" and s.get("skin") == "default",
            desc="旧皮肤预设名重载后迁移为预设颜色",
        )
        # 已显式设置新预设时，残留的旧 skin 预设名不得覆盖它
        raw_cfg_s = json.loads(cfg_path.read_text(encoding="utf-8"))
        raw_cfg_s["skin"] = "vermilion"
        raw_cfg_s["accent_preset"] = "ink"
        cfg_path.write_text(json.dumps(raw_cfg_s, ensure_ascii=False), encoding="utf-8")
        time.sleep(0.2)
        inst.wheel_to_hot("StReloadCfg")
        inst.click_hot("StReloadCfg")
        inst.wait_until(
            lambda s: s.get("accent_preset") == "ink" and s.get("skin") == "default",
            desc="新 accent_preset 不被旧 skin 预设名覆盖",
        )

        # 恢复默认：经典预设颜色、清空图库、浓度 50%，不污染后续状态
        raw_cfg_s = json.loads(cfg_path.read_text(encoding="utf-8"))
        raw_cfg_s.update(
            {
                "skin": "default",
                "skin_file": None,
                "skin_images": [],
                "skin_level_pct": 50,
                "skin_level": 2,
                "accent_preset": "default",
            }
        )
        cfg_path.write_text(json.dumps(raw_cfg_s, ensure_ascii=False), encoding="utf-8")
        subprocess.run([str(p_port / "zhishi-calendar.exe"), "--reload"], cwd=str(p_port), check=True, timeout=10)
        inst.wait_until(
            lambda s: s.get("skin") == "default"
            and s.get("accent_preset") == "default"
            and s.get("skin_level_pct") == 50
            and (s.get("skin_images") or []) == [],
            desc="恢复默认预设颜色与 50% 默认浓度",
        )
        for mp in multi:
            try:
                mp.unlink()
            except OSError:
                pass
        ok("9 个预设色点、背景浓度滑块拖拽、图库 6 张上限/切换/删除/回退、旧字段迁移、信号与手动重载、持久化全部通过")

        # 18. 液态玻璃特效开关（外观→材质）：真实点击开→关，持久化配置并即时改变卡片绘制
        begin("glass_toggle", "外观「材质·液态玻璃」开关：真实点击开→关，config.json 持久化且画面即时变化")
        inst.click_hot("StTab(Appearance)")
        inst.wait_until(lambda s: s.get("settings_tab") == "appearance", desc="切到外观页")
        inst.wheel_to_hot("Glass")
        s_gl0 = inst.snapshot()
        gl_h = inst.find_hot("Glass", s_gl0)
        assert gl_h is not None, "外观页·材质缺少液态玻璃开关热区 Glass"
        assert s_gl0.get("glass") is False, "初始状态液态玻璃应为关闭"
        # 关闭态设置页截图基线（开启后设置页卡片也应变为玻璃表面）
        time.sleep(0.25)
        set_off_bmp = artifacts / "18_glass_settings_off.bmp"
        save_window_bmp(int(inst.snapshot().get("hwnd") or 0), set_off_bmp)
        assert set_off_bmp.is_file(), "未能抓取液态玻璃关闭态的设置页画面"
        # 先关闭设置页截一张卡片基线图（玻璃关），再打开开启后截图比对（画面应真实变化）
        inst.click_hot("StClose")
        inst.wait_until(lambda s: not s.get("settings_open"), desc="关闭设置页")
        time.sleep(0.3)
        hwnd_gl = int(inst.snapshot().get("hwnd") or 0)
        assert hwnd_gl and user32.IsWindowVisible(hwnd_gl), "关闭设置页后主面板窗口不可见"
        base_bmp = artifacts / "18_glass_off.bmp"
        save_window_bmp(hwnd_gl, base_bmp)
        assert base_bmp.is_file(), "未能抓取液态玻璃关闭态的主面板画面"
        inst.click_hot("SettingsBtn")
        inst.wait_until(lambda s: s.get("settings_open") and s.get("settings_tab") == "general", desc="重新打开常规设置")
        inst.click_hot("StTab(Appearance)")
        inst.wait_until(lambda s: s.get("settings_tab") == "appearance", desc="切回外观页")
        inst.wheel_to_hot("Glass")
        inst.click_hot("Glass")
        inst.wait_until(lambda s: s.get("glass") is True, desc="玻璃开关开启")
        assert json.loads(cfg_path.read_text(encoding="utf-8")).get("glass") is True, "config.json 未持久化 glass=true"
        time.sleep(0.3)
        set_on_bmp = artifacts / "18_glass_settings_on.bmp"
        save_window_bmp(int(inst.snapshot().get("hwnd") or 0), set_on_bmp)
        assert set_on_bmp.is_file(), "未能抓取液态玻璃开启态的设置页画面"
        assert set_off_bmp.read_bytes() != set_on_bmp.read_bytes(), "开启液态玻璃后设置页卡片绘制没有变化"
        inst.click_hot("StClose")
        inst.wait_until(lambda s: not s.get("settings_open"), desc="关闭设置页查看玻璃效果")
        time.sleep(0.4)
        on_bmp = artifacts / "18_glass_on.bmp"
        save_window_bmp(int(inst.snapshot().get("hwnd") or 0), on_bmp)
        assert on_bmp.is_file(), "未能抓取液态玻璃开启态的主面板画面"
        assert base_bmp.read_bytes() != on_bmp.read_bytes(), "开启液态玻璃后主面板画面没有变化"
        # 再次关闭并验证持久化
        inst.click_hot("SettingsBtn")
        inst.wait_until(lambda s: s.get("settings_open") and s.get("settings_tab") == "general", desc="再次打开设置")
        inst.click_hot("StTab(Appearance)")
        inst.wait_until(lambda s: s.get("settings_tab") == "appearance", desc="切到外观页")
        inst.wheel_to_hot("Glass")
        inst.click_hot("Glass")
        inst.wait_until(lambda s: s.get("glass") is False, desc="玻璃开关关闭")
        assert json.loads(cfg_path.read_text(encoding="utf-8")).get("glass") is False, "config.json 未持久化 glass=false"
        ok("玻璃开关双向切换、config.json 持久化、开/关画面真实变化全部通过")

        # 19. 外观自定义：外观模式四态、颜色选择器（拖拽 / HEX / 透明度 / 跟随主题 / 完成）、字号与透明度滑块
        begin("appearance_customize", "外观模式四态、文字色卡颜色选择器（拖拽 / HEX / 透明度 / 跟随主题 / 完成）、字号与透明度滑块并持久化")
        inst.click_hot("StTab(Appearance)")
        inst.wait_until(lambda s: s.get("settings_tab") == "appearance", desc="切到外观页")
        s_st = inst.snapshot()
        for r in range(6):
            assert inst.find_hot(f"StColorChip({r})", s_st) is not None, f"文字区缺少角色色块 StColorChip({r})"
        for k in range(4):
            assert inst.find_hot(f"StStyleSlider({k})", s_st) is not None, f"外观页缺少滑块 StStyleSlider({k})"
        for m in range(4):
            assert inst.find_hot(f"Theme({m})", s_st) is not None, f"外观模式缺少分段按钮 Theme({m})"

        # 外观模式四态：深色 → 自动（跟随系统）→ 浅色 → 自定义（沿用切换前的浅色基准）
        inst.click_hot("Theme(2)")
        inst.wait_until(lambda s: s.get("app_mode") == "dark" and s.get("dark") is True, desc="切到深色标准样式")
        assert json.loads(cfg_path.read_text(encoding="utf-8")).get("theme") == "dark", "config.json 未持久化 theme=dark"
        inst.click_hot("Theme(0)")
        inst.wait_until(lambda s: s.get("app_mode") == "auto", desc="切到自动（跟随系统）")
        assert json.loads(cfg_path.read_text(encoding="utf-8")).get("theme") == "system", "config.json 未持久化 theme=system"
        inst.click_hot("Theme(1)")
        inst.wait_until(lambda s: s.get("app_mode") == "light" and s.get("dark") is False, desc="切到浅色标准样式")
        inst.click_hot("Theme(3)")
        st_cm = inst.wait_until(lambda s: s.get("app_mode") == "custom", desc="切到自定义样式")
        assert st_cm.get("custom_base") == "light", f"进入自定义应沿用切换前的浅色基准：{st_cm.get('custom_base')}"
        disk = json.loads(cfg_path.read_text(encoding="utf-8"))
        assert disk.get("theme") == "custom" and disk.get("custom_base") == "light", (
            f"自定义模式未持久化：theme={disk.get('theme')} custom_base={disk.get('custom_base')}"
        )

        # 颜色选择器：点击「强调文字」色块打开浮层，控件热区齐全
        inst.wheel_to_hot("StColorChip(3)")
        inst.click_hot("StColorChip(3)")
        s_cp = inst.wait_until(lambda s: s.get("cp_open") is True and s.get("cp_role") == "accent", desc="打开强调文字颜色选择器")
        for need in ["CpPanel", "CpSv", "CpHue", "CpAlpha", "CpHex", "CpAlphaInput", "CpReset", "CpDone"]:
            assert inst.find_hot(need, s_cp) is not None, f"颜色选择器缺少控件热区 {need}"
        # 拖拽色相-明度方块 / 色相条 / 透明度条 → 实时写入 style_colors.accent 并持久化
        inst.drag_hot("CpSv", 0.15, 0.85)
        inst.wait_until(lambda s: "accent" in (s.get("style_colors") or {}), desc="拖拽色相-明度方块写入强调文字色")
        inst.drag_hot("CpHue", 0.05, 0.75)
        time.sleep(0.15)
        col_h = (inst.snapshot().get("style_colors") or {}).get("accent", "")
        assert isinstance(col_h, str) and len(col_h) == 9 and col_h.startswith("#"), f"强调文字颜色格式异常：{col_h}"
        inst.drag_hot("CpAlpha", 0.95, 0.5)
        st_a = inst.wait_until(
            lambda s: (_hex_alpha((s.get("style_colors") or {}).get("accent", "")) or 0) in range(40, 61),
            desc="拖拽透明度条写入半透明强调色",
        )
        assert json.loads(cfg_path.read_text(encoding="utf-8")).get("style_colors", {}).get("accent") == st_a.get("style_colors", {}).get("accent"), "config.json 未持久化 accent 自定义色"

        # HEX 输入框：清空后输入 3366ff 回车 → 应用（失焦）
        inst.click_hot("CpHex")
        st_f = inst.wait_until(lambda s: s.get("cp_focus") == 1, desc="聚焦 HEX 输入框")
        hwnd_cp = int(st_f["hwnd"])
        for _ in range(9):
            user32.PostMessageW(hwnd_cp, 0x0100, 0x08, 1)
            time.sleep(0.012)
        for ch in "3366ff":
            user32.PostMessageW(hwnd_cp, WM_CHAR, ord(ch), 1)
            time.sleep(0.018)
        user32.PostMessageW(hwnd_cp, 0x0100, 0x0D, 1)
        st_hx = inst.wait_until(
            lambda s: ((s.get("style_colors") or {}).get("accent", "")).upper().startswith("#3366FF"),
            desc="HEX 输入框回车应用强调色",
        )
        assert st_hx.get("cp_focus") == 0, f"HEX 回车后应失焦：{st_hx.get('cp_focus')}"

        # 「跟随主题」：清除强调文字覆盖并关闭选择器
        inst.click_hot("CpReset")
        st_rs = inst.wait_until(lambda s: s.get("cp_open") is False, desc="点击「跟随主题」清除覆盖并关闭选择器")
        assert "accent" not in (st_rs.get("style_colors") or {}), f"跟随主题后应清除 accent 覆盖：{st_rs.get('style_colors')}"
        assert "accent" not in (json.loads(cfg_path.read_text(encoding="utf-8")).get("style_colors") or {}), "config.json 未移除 accent 自定义色"

        # 再打开「二级标题」色块 → 透明度数值输入 40% → 点「完成」关闭
        inst.wheel_to_hot("StColorChip(1)")
        inst.click_hot("StColorChip(1)")
        inst.wait_until(lambda s: s.get("cp_open") is True and s.get("cp_role") == "h2", desc="打开二级标题颜色选择器")
        inst.click_hot("CpAlphaInput")
        inst.wait_until(lambda s: s.get("cp_focus") == 2, desc="聚焦透明度数值输入框")
        hwnd_cp = int(inst.snapshot()["hwnd"])
        for _ in range(4):
            user32.PostMessageW(hwnd_cp, 0x0100, 0x08, 1)
            time.sleep(0.012)
        for ch in "40":
            user32.PostMessageW(hwnd_cp, WM_CHAR, ord(ch), 1)
            time.sleep(0.018)
        inst.click_hot("CpDone")
        st_h2 = inst.wait_until(
            lambda s: s.get("cp_open") is False and _hex_alpha((s.get("style_colors") or {}).get("h2")) == 40,
            desc="点击完成提交并关闭颜色选择器",
        )
        assert _hex_alpha((st_h2.get("style_colors") or {}).get("h2")) == 40, f"透明度输入 40% 未应用：{st_h2.get('style_colors')}"

        # 文字大小 / 页面背景透明度 / 卡片透明度滑块拖拽 → 保持自定义模式并持久化
        inst.wheel_to_hot("StStyleSlider(0)")
        inst.drag_hot("StStyleSlider(0)", 0.4, 0.8)
        st_size = inst.wait_until(
            lambda s: isinstance(s.get("style_text_size"), int) and 108 <= s.get("style_text_size") <= 112,
            desc="拖拽文字大小滑块",
        )
        assert st_size.get("eff_text_size") == st_size.get("style_text_size"), "自定义模式下生效字号应等于原始字号"
        disk = json.loads(cfg_path.read_text(encoding="utf-8"))
        assert disk.get("style_text_size") == st_size.get("style_text_size"), f"config.json 未持久化 style_text_size：{disk.get('style_text_size')} vs {st_size.get('style_text_size')}"

        inst.wheel_to_hot("StStyleSlider(1)")
        inst.drag_hot("StStyleSlider(1)", 0.9, 0.6)
        st_bg = inst.wait_until(
            lambda s: isinstance(s.get("style_bg_alpha"), int) and 55 <= s.get("style_bg_alpha") <= 65,
            desc="拖拽页面背景透明度滑块",
        )
        assert st_bg.get("eff_page_alpha") == st_bg.get("style_bg_alpha"), "自定义模式下生效页面透明度应等于原始值"
        assert json.loads(cfg_path.read_text(encoding="utf-8")).get("style_bg_alpha") == st_bg.get("style_bg_alpha"), "config.json 未持久化 style_bg_alpha"

        inst.wheel_to_hot("StStyleSlider(2)")
        inst.drag_hot("StStyleSlider(2)", 0.9, 0.4)
        st_ca = inst.wait_until(
            lambda s: isinstance(s.get("style_card_alpha"), int) and 35 <= s.get("style_card_alpha") <= 45,
            desc="拖拽卡片透明度滑块",
        )
        assert st_ca.get("eff_card_alpha") == st_ca.get("style_card_alpha"), "自定义模式下生效卡片透明度应等于原始值"
        assert json.loads(cfg_path.read_text(encoding="utf-8")).get("style_card_alpha") == st_ca.get("style_card_alpha"), "config.json 未持久化 style_card_alpha"

        # 外部修改配置 + 重载：外观模式 / 明暗基准 / 自定义文字色 / 字号 / 透明度同步到运行态
        raw_cfg_st = json.loads(cfg_path.read_text(encoding="utf-8"))
        raw_cfg_st.update(
            {
                "theme": "custom",
                "custom_base": "dark",
                "style_text_size": 95,
                "style_bg_alpha": 80,
                "style_card_alpha": 90,
                "style_colors": {"body": "#112233FF", "accent": "#FF8800CC"},
            }
        )
        cfg_path.write_text(json.dumps(raw_cfg_st, ensure_ascii=False), encoding="utf-8")
        subprocess.run([str(p_port / "zhishi-calendar.exe"), "--reload"], cwd=str(p_port), check=True, timeout=10)
        st_rl = inst.wait_until(
            lambda s: s.get("app_mode") == "custom"
            and s.get("custom_base") == "dark"
            and s.get("dark") is True
            and s.get("style_text_size") == 95
            and s.get("style_bg_alpha") == 80
            and s.get("style_card_alpha") == 90
            and (s.get("style_colors") or {}).get("body") == "#112233FF",
            desc="重载后外观模式 / 自定义色 / 字号 / 透明度同步到运行态",
        )
        assert st_rl.get("eff_text_size") == 95 and st_rl.get("eff_page_alpha") == 80 and st_rl.get("eff_card_alpha") == 90, (
            f"重载后生效值异常：{st_rl.get('eff_text_size')}/{st_rl.get('eff_page_alpha')}/{st_rl.get('eff_card_alpha')}"
        )
        # style_colors 外部整表覆盖：此前的 h2 覆盖项应被清除（便于删键回到跟随主题）
        assert (st_rl.get("style_colors") or {}) == {"body": "#112233FF", "accent": "#FF8800CC"}, (
            f"style_colors 应整表覆盖为外部写入值：{st_rl.get('style_colors')}"
        )

        # 界面恢复默认：清除自定义角色色、三个滑块拖回 100%、切回浅色标准样式
        def _clear_role(role_id: str) -> None:
            idx = {"h1": 0, "h2": 1, "body": 2, "accent": 3, "special": 4, "muted": 5}[role_id]
            inst.wheel_to_hot(f"StColorChip({idx})")
            inst.click_hot(f"StColorChip({idx})")
            inst.wait_until(lambda s: s.get("cp_open") is True and s.get("cp_role") == role_id, desc=f"打开 {role_id} 颜色选择器")
            inst.click_hot("CpReset")
            inst.wait_until(
                lambda s: s.get("cp_open") is False and role_id not in (s.get("style_colors") or {}),
                desc=f"清除 {role_id} 自定义色",
            )

        _clear_role("body")
        _clear_role("accent")
        inst.wheel_to_hot("StStyleSlider(0)")
        inst.drag_hot("StStyleSlider(0)", 0.6, 0.4)
        inst.wait_until(lambda s: s.get("style_text_size") == 100, desc="字号恢复 100%")
        inst.wheel_to_hot("StStyleSlider(1)")
        inst.drag_hot("StStyleSlider(1)", 0.5, 1.0)
        inst.wait_until(lambda s: s.get("style_bg_alpha") == 100, desc="页面背景透明度恢复 100%")
        inst.wheel_to_hot("StStyleSlider(2)")
        inst.drag_hot("StStyleSlider(2)", 0.5, 1.0)
        inst.wait_until(lambda s: s.get("style_card_alpha") == 100, desc="卡片透明度恢复 100%")
        inst.wheel_to_hot("Theme(1)")
        inst.click_hot("Theme(1)")
        st_end = inst.wait_until(lambda s: s.get("app_mode") == "light" and s.get("dark") is False, desc="切回浅色标准样式")
        disk = json.loads(cfg_path.read_text(encoding="utf-8"))
        assert disk.get("theme") == "light", f"config.json 未保存 theme=light：{disk.get('theme')}"
        assert not (disk.get("style_colors") or {}), f"config.json 仍残留自定义色：{disk.get('style_colors')}"
        assert disk.get("style_text_size") == 100 and disk.get("style_bg_alpha") == 100 and disk.get("style_card_alpha") == 100, (
            f"默认值未持久化：{disk.get('style_text_size')}/{disk.get('style_bg_alpha')}/{disk.get('style_card_alpha')}"
        )
        assert st_end.get("custom_items") == 0, f"恢复默认后自定义项计数应为 0：{st_end.get('custom_items')}"
        inst.click_hot("StClose")
        inst.wait_until(lambda s: not s.get("settings_open"), desc="关闭设置页")
        ok("外观模式四态、颜色选择器（拖拽 / HEX / 透明度 / 跟随主题 / 完成）、字号与透明度滑块、重载同步与恢复默认全部通过")

        # 20. AI 脚本 config set 控制外观：预设配色 / 液态玻璃 / 文字色 / 字号 / 透明度 / 背景图
        begin("ai_appearance_config", "AI 脚本 config set 调整外观：预设/玻璃/文字色/字号/透明度/背景图，仅写样式项自动进入自定义并热更新")
        run_py_script("config", "set", "accent_preset=ocean", "theme=dark", "glass=true")
        inst.wait_until(
            lambda s: s.get("accent_preset") == "ocean" and s.get("app_mode") == "dark" and s.get("glass") is True,
            desc="AI 脚本切换预设配色 / 深色 / 液态玻璃",
        )
        run_py_script(
            "config", "set",
            'style_colors={"accent":"#FF8800"}',
            "style_text_size=110",
            "style_bg_alpha=85",
            "style_card_alpha=90",
        )
        st_ai1 = inst.wait_until(
            lambda s: s.get("app_mode") == "custom"
            and s.get("custom_base") == "dark"
            and s.get("dark") is True
            and s.get("eff_text_size") == 110
            and s.get("eff_page_alpha") == 85
            and s.get("eff_card_alpha") == 90
            and (s.get("style_colors") or {}).get("accent", "").upper().startswith("#FF8800"),
            desc="AI 脚本只写样式项：自动进入自定义模式并生效",
        )
        disk = json.loads(cfg_path.read_text(encoding="utf-8"))
        assert disk.get("theme") == "custom" and disk.get("custom_base") == "dark", (
            f"脚本未把自动进入的 custom 模式写回磁盘：theme={disk.get('theme')} custom_base={disk.get('custom_base')}"
        )
        # style_colors 整表覆盖：新值替换旧值（accent 被移除）
        run_py_script("config", "set", 'style_colors={"h2":"#3366FFCC"}')
        inst.wait_until(
            lambda s: (s.get("style_colors") or {}) == {"h2": "#3366FFCC"} and s.get("eff_text_size") == 110,
            desc="AI 脚本整表覆盖 style_colors",
        )
        assert st_ai1.get("custom_items") == 4, f"自定义项计数应包含色卡+三项样式：{st_ai1.get('custom_items')}"
        # 显式切回浅色 → 退出自定义，自定义项保留但不生效
        run_py_script("config", "set", "theme=light")
        inst.wait_until(
            lambda s: s.get("app_mode") == "light"
            and s.get("dark") is False
            and s.get("eff_text_size") == 100
            and s.get("eff_page_alpha") == 100
            and s.get("eff_card_alpha") == 100
            and s.get("style_text_size") == 110
            and (s.get("style_colors") or {}) == {"h2": "#3366FFCC"},
            desc="AI 脚本 theme=light 退出自定义且自定义项保留",
        )
        # 手改 JSON 只改卡片透明度（不改 theme）→ 运行时自动进入自定义（沿用浅色基准）
        raw_ai = json.loads(cfg_path.read_text(encoding="utf-8"))
        raw_ai["theme"] = "light"
        raw_ai["style_card_alpha"] = 70
        cfg_path.write_text(json.dumps(raw_ai, ensure_ascii=False), encoding="utf-8")
        subprocess.run([str(p_port / "zhishi-calendar.exe"), "--reload"], cwd=str(p_port), check=True, timeout=10)
        inst.wait_until(
            lambda s: s.get("app_mode") == "custom"
            and s.get("custom_base") == "light"
            and s.get("dark") is False
            and s.get("eff_card_alpha") == 70
            and s.get("eff_text_size") == 110,
            desc="手改样式项后重载自动进入自定义模式",
        )
        # 再写一次样式项（自定义值为 75）→ 已处于 custom 不回退
        run_py_script("config", "set", "style_bg_alpha=75")
        inst.wait_until(
            lambda s: s.get("app_mode") == "custom" and s.get("eff_page_alpha") == 75 and s.get("eff_card_alpha") == 70,
            desc="自定义模式下追加样式项保持生效",
        )
        # 背景图 + 浓度（任意存在的绝对路径）
        bg_ai = inst.work / "ai-bg.jpg"
        shutil.copy2(ROOT / "docs" / "backgrounds" / "aurora-demo.jpg", bg_ai)
        run_py_script("config", "set", "skin=custom", f"skin_file={bg_ai}", "skin_level_pct=80")
        inst.wait_until(
            lambda s: s.get("skin") == "custom"
            and str(s.get("skin_file") or "").lower() == str(bg_ai).lower()
            and s.get("skin_level_pct") == 80,
            desc="AI 脚本设置自定义背景图与浓度",
        )
        # 恢复默认
        run_py_script(
            "config", "set",
            "theme=light", "accent_preset=default", "glass=false", "skin=default",
            "style_colors={}", "style_text_size=100", "style_bg_alpha=100", "style_card_alpha=100",
            "skin_level_pct=50",
        )
        st_ai_end = inst.wait_until(
            lambda s: s.get("app_mode") == "light"
            and s.get("accent_preset") == "default"
            and s.get("glass") is False
            and s.get("skin") == "default"
            and (s.get("style_colors") or {}) == {}
            and s.get("eff_text_size") == 100
            and s.get("eff_page_alpha") == 100
            and s.get("eff_card_alpha") == 100
            and s.get("custom_items") == 0,
            desc="AI 脚本恢复默认外观",
        )
        assert st_ai_end.get("dark") is False, "恢复浅色后应为浅色"
        ok("AI 脚本控制预设配色 / 液态玻璃 / 文字色 / 字号 / 透明度 / 背景图、自动进入自定义与恢复默认全部通过")

    except Exception as e:
        import traceback
        tb = traceback.format_exc()
        dur = round(time.time() - current_t0, 2)
        detail = f"{type(e).__name__}: {e}\n{tb}"
        cases.append({"name": current_name, "title": current_title, "status": "failed", "duration_sec": dur, "detail": detail})
        print(f"[E2E]   ✗ 失败 ({dur}s):\n{tb}", flush=True)
    finally:
        inst.stop()
        # 收集失败现场截图
        for bmp in tmp_root.rglob("*.bmp"):
            dst = artifacts / bmp.name
            try:
                shutil.copy2(bmp, dst)
            except OSError:
                pass
        if not keep:
            shutil.rmtree(tmp_root, ignore_errors=True)

    passed = sum(1 for c in cases if c["status"] == "passed")
    failed = sum(1 for c in cases if c["status"] == "failed")
    skipped = sum(1 for c in cases if c["status"] == "skipped")
    report = {
        "suite": "zhishi-e2e",
        "version": version,
        "started_at": started.isoformat(timespec="seconds"),
        "finished_at": dt.datetime.now().isoformat(timespec="seconds"),
        "duration_sec": round(time.time() - t0, 2),
        "status": "passed" if failed == 0 and passed > 0 else "failed",
        "input_mode": "sendinput" if NATIVE_INPUT else "window_messages",
        "passed": passed,
        "failed": failed,
        "skipped": skipped,
        "exe_sha256": sha256_file(exe),
        "cases": cases,
    }
    report_path.parent.mkdir(parents=True, exist_ok=True)
    report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"\n[E2E] 汇总：passed={passed}, failed={failed}, skipped={skipped}，报告写入 {report_path}", flush=True)
    return report


def _gh_escape(s: str) -> str:
    return s.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")


def emit_ci_annotations(rep: dict) -> None:
    """GitHub Actions 运行时把失败用例与堆栈写成 ::error 注解（check-run annotations 匿名可查，便于定位 CI 专属失败）。"""
    if not os.environ.get("GITHUB_ACTIONS"):
        return
    for c in rep.get("cases", []):
        if c.get("status") != "failed":
            continue
        detail = (c.get("detail") or "").strip()
        if len(detail) > 4000:
            detail = detail[:1600] + "\n…\n" + detail[-2000:]
        print(f"::error title=E2E failed: {_gh_escape(str(c.get('name', '')))}::{_gh_escape(detail)}")


def main() -> None:
    ap = argparse.ArgumentParser(description="知时日历真实进程与鼠标键盘 E2E 测试")
    ap.add_argument("--report", default=str(ROOT / "dist" / "e2e-report.json"), help="E2E 报告 JSON 输出路径")
    ap.add_argument("--keep", action="store_true", help="失败/结束后保留临时沙盒目录便于排查")
    args = ap.parse_args()
    rep = run_suite(Path(args.report).resolve(), keep=args.keep)
    emit_ci_annotations(rep)
    sys.exit(0 if rep["status"] == "passed" else 1)


if __name__ == "__main__":
    main()
