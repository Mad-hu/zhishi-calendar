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

    def click_hot(self, name: str, scope: str = "main", rel: tuple[float, float] | None = None) -> None:
        """真实鼠标点击指定热区；主面板若因记事窗抢焦自动收起则先按用户习惯唤醒主面板，再滚动至可见位置。"""
        if scope == "main":
            s0 = self.snapshot()
            if name == "SettingsBtn" and s0.get("settings_open") and s0.get("visible") and self.find_hot("StTab(Features)", s0):
                return  # 设置页已经处于打开可见状态
            if not s0.get("visible") or not user32.IsWindowVisible(int(s0.get("hwnd") or 0)):
                # 模拟真实用户点任务栏时钟弹出日历面板（走完整 show_panel 逻辑，而非绕过模型直接 ShowWindow）
                broadcast_named_msg("ZhishiCalendarShow")
                self.wait_until(
                    lambda st: st.get("visible") and user32.IsWindowVisible(int(st.get("hwnd") or 0)),
                    timeout=5.0, desc="唤醒主面板并可见",
                )
            # 热区随帧末重绘生成，先等待目标热区在最新快照中出现再点击
            try:
                s = self.wait_until(lambda st: self.find_hot(name, st) is not None, timeout=4.0, desc=f"热区 {name} 出现")
            except AssertionError:
                s_now = self.snapshot()
                raise AssertionError(f"[{self.label}] 未找到热区 {name}，当前 hots={[x['name'] for x in s_now.get('hots', [])][:40]}")
            # 若需要滚动设置页，先尝试滚到可视位置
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
        rc = wintypes.RECT()
        user32.GetClientRect(hwnd, ctypes.byref(rc))
        cw = max(1, rc.right - rc.left)
        panel_w = s.get("panel_w") or 372.0
        scale = (cw / panel_w) if scope == "main" else float(s.get("ev_scale") or 1.0)
        fx, fy = rel if rel is not None else (0.5, 0.5)
        px = int((h["x"] + h["w"] * fx) * scale)
        py = int((h["y"] + h["h"] * fy) * scale)
        if NATIVE_INPUT:
            pt = wintypes.POINT(px, py)
            user32.ClientToScreen(hwnd, ctypes.byref(pt))
            # 确保目标窗口置顶到最前，避免真实鼠标点击被其它窗口遮挡（窗口本身须已由业务 show 流程正常显示）
            user32.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.UINT]
            user32.SetWindowPos(hwnd, ctypes.c_void_p(-1), 0, 0, 0, 0, 0x0001 | 0x0002)  # HWND_TOPMOST, NOMOVE|NOSIZE
            user32.SetForegroundWindow(hwnd)
            user32.BringWindowToTop(hwnd)
            time.sleep(0.06)
            real_click_screen(pt.x, pt.y, times=1)
        else:
            # 窗口消息级输入：完整走 WndProc -> lp_xy -> ui.mouse_down / mouse_up -> hit-test -> Act
            lp = (px & 0xFFFF) | ((py & 0xFFFF) << 16)
            user32.PostMessageW(hwnd, 0x0200, 0, lp)  # WM_MOUSEMOVE
            time.sleep(0.02)
            user32.PostMessageW(hwnd, 0x0201, 1, lp)  # WM_LBUTTONDOWN
            time.sleep(0.035)
            user32.PostMessageW(hwnd, 0x0202, 0, lp)  # WM_LBUTTONUP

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
                if want_tab and want_tab in ("general", "features", "skin", "about") and self.snapshot().get("settings_open"):
                    tab_label = {"general": "General", "features": "Features", "skin": "Skin", "about": "About"}[want_tab]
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

        # 17. 皮肤系统：设置→皮肤 Tab、预设色卡持久化、图片浓度档位、自定义图片广播与手动重载、恢复默认
        begin("skin_switch_custom", "皮肤 Tab：预设色卡点击持久化、浓度调节、自定义图片广播重载与恢复默认")
        st0 = inst.snapshot()
        if not st0.get("visible"):
            broadcast_named_msg("ZhishiCalendarShow")
            inst.wait_until(lambda s: s.get("visible"), timeout=6, desc="唤醒主面板")
        # 标题栏快捷皮肤图标：固定在设置齿轮左侧，点击直接进入设置·皮肤页
        if not st0.get("settings_open"):
            s_title = inst.wait_until(
                lambda s: inst.find_hot("SkinBtn", s) is not None and inst.find_hot("SettingsBtn", s) is not None,
                timeout=5, desc="标题栏显示快捷皮肤图标热区",
            )
            s_title = s_title if isinstance(s_title, dict) and s_title else inst.snapshot()
            sk_h = inst.find_hot("SkinBtn", s_title)
            gear_h = inst.find_hot("SettingsBtn", s_title)
            assert sk_h is not None and gear_h is not None, "缺少 SkinBtn 或 SettingsBtn 热区"
            assert abs((sk_h["x"] + sk_h["w"]) - gear_h["x"]) <= 4.0, f"SkinBtn 未紧邻设置齿轮左侧：{sk_h} vs {gear_h}"
            inst.click_hot("SkinBtn")
            inst.wait_until(lambda s: s.get("settings_open") and s.get("settings_tab") == "skin", timeout=5, desc="SkinBtn 点击直达皮肤页")
        inst.click_hot("StTab(Skin)")
        inst.wait_until(lambda s: s.get("settings_tab") == "skin", desc="切到皮肤页")
        s_sk = inst.snapshot()
        for need in [f"StSkin({i})" for i in range(6)] + ["StSkinUpload"] + [f"StSkinLevel({i})" for i in range(5)]:
            assert inst.find_hot(need, s_sk) is not None, f"皮肤页缺少热区 {need}"

        # 预设皮肤：点击朱砂红立即生效并写入 config.json
        inst.click_hot("StSkin(1)")
        inst.wait_until(lambda s: s.get("skin") == "vermilion", desc="切换到朱砂红皮肤")
        disk_cfg = json.loads(cfg_path.read_text(encoding="utf-8"))
        assert disk_cfg.get("skin") == "vermilion", f"config.json 未持久化皮肤：{disk_cfg.get('skin')}"

        # 图片浓度档位
        inst.click_hot("StSkinLevel(4)")
        inst.wait_until(lambda s: s.get("skin_level") == 4, desc="图片浓度切到 4")
        assert json.loads(cfg_path.read_text(encoding="utf-8")).get("skin_level") == 4

        # 自定义图片：写入真实 BMP 到 skins/ 并手改 config.json → 广播信号重载立即生效（无后台轮询也可显式触发）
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
        sample_bmp.write_bytes(
            struct.pack("<2sIHHI", b"BM", hdr_sz + len(rows), 0, 0, hdr_sz)
            + struct.pack("<IiiHHIIiiII", 40, bw, bh, 1, 24, 0, len(rows), 2835, 2835, 0, 0)
            + bytes(rows)
        )
        raw_cfg_s = json.loads(cfg_path.read_text(encoding="utf-8"))
        raw_cfg_s["skin"] = "custom"
        raw_cfg_s["skin_file"] = str(sample_bmp)
        raw_cfg_s["skin_level"] = 3
        cfg_path.write_text(json.dumps(raw_cfg_s, ensure_ascii=False), encoding="utf-8")
        subprocess.run([str(p_port / "zhishi-calendar.exe"), "--reload"], cwd=str(p_port), check=True, timeout=10)
        inst.wait_until(lambda s: s.get("skin") == "custom", desc="信号重载后启用自定义图片皮肤")
        assert inst.snapshot().get("skin_level") == 3

        # 外部再改成青瓷皮肤（不发信号），用界面「重载配置」按钮加载 → 预设皮肤重载也正常
        raw_cfg_s["skin"] = "celadon"
        cfg_path.write_text(json.dumps(raw_cfg_s, ensure_ascii=False), encoding="utf-8")
        time.sleep(0.2)
        inst.click_hot("StTab(Features)")
        inst.wait_until(lambda s: s.get("settings_tab") == "features", desc="切到功能页找重载配置按钮")
        inst.wheel_to_hot("StReloadCfg")
        inst.click_hot("StReloadCfg")
        inst.wait_until(lambda s: s.get("skin") == "celadon", desc="手动重载配置切换到青瓷皮肤")

        # 恢复默认经典皮肤与默认浓度档位，不污染后续状态
        inst.click_hot("StTab(Skin)")
        inst.wait_until(lambda s: s.get("settings_tab") == "skin", desc="回到皮肤页")
        inst.click_hot("StSkin(0)")
        inst.wait_until(lambda s: s.get("skin") == "default", desc="恢复经典皮肤")
        inst.click_hot("StSkinLevel(2)")
        inst.wait_until(lambda s: s.get("skin_level") == 2, desc="恢复默认浓度档位")
        ok("皮肤色卡、浓度档位、自定义图片信号重载与配置重载、持久化全部验证通过")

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


def main() -> None:
    ap = argparse.ArgumentParser(description="知时日历真实进程与鼠标键盘 E2E 测试")
    ap.add_argument("--report", default=str(ROOT / "dist" / "e2e-report.json"), help="E2E 报告 JSON 输出路径")
    ap.add_argument("--keep", action="store_true", help="失败/结束后保留临时沙盒目录便于排查")
    args = ap.parse_args()
    rep = run_suite(Path(args.report).resolve(), keep=args.keep)
    sys.exit(0 if rep["status"] == "passed" else 1)


if __name__ == "__main__":
    main()
