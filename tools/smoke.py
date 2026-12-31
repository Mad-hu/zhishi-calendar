#!/usr/bin/env python3
"""离屏截图冒烟测试：不启动任务栏时钟、不联网，仅验证各界面状态能正常渲染出 BMP。

用法：
    python tools/smoke.py [--exe path\\to\\zhishi-calendar.exe]

CI 中在构建 release 后运行；本地用于快速回归（不碰真实配置：使用临时 ZHISHI_DATA）。
"""

from __future__ import annotations

import argparse
import json
import os
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# CI（Windows 英语环境）下控制台默认 cp1252，统一改用 UTF-8 输出中文
for _s in (sys.stdout, sys.stderr):
    if hasattr(_s, "reconfigure"):
        _s.reconfigure(encoding="utf-8", errors="replace")

# (state, update 状态, 描述, 额外环境变量)
CASES = [
    ("ok", None, "主面板 + 天气", {}),
    ("hover", None, "天气悬停卡", {}),
    ("wxw", None, "天气详情弹窗", {}),
    ("settings", None, "常规设置", {}),
    ("about", None, "关于页（已是最新版本）", {}),
    ("about", "ready", "关于页（立即更新按钮）", {}),
    ("about", "downloading", "关于页（下载中）", {}),
    ("about", "failed", "关于页（检查失败）", {}),
    ("ok", None, "主面板（深色）", {"ZHISHI_THEME": "dark"}),
    ("settings", None, "常规设置（深色）", {"ZHISHI_THEME": "dark"}),
    ("about", "ready", "关于页（深色，立即更新）", {"ZHISHI_THEME": "dark"}),
    ("pick_m", None, "月份选择器（深色）", {"ZHISHI_THEME": "dark"}),
    ("hover", None, "天气悬停卡（深色）", {"ZHISHI_THEME": "dark"}),
    ("ok", None, "左右布局", {"ZHISHI_LAYOUT": "landscape"}),
    ("ok", None, "左右布局（深色）", {"ZHISHI_LAYOUT": "landscape", "ZHISHI_THEME": "dark"}),
    ("wxw", None, "天气详情弹窗（深色，左右布局）", {"ZHISHI_LAYOUT": "landscape", "ZHISHI_THEME": "dark"}),
    ("settings", None, "常规设置（左右布局，两列）", {"ZHISHI_LAYOUT": "landscape"}),
    ("settings", None, "常规设置（左右布局，深色）", {"ZHISHI_LAYOUT": "landscape", "ZHISHI_THEME": "dark"}),
    ("settings_city", None, "常规设置-指定城市（左右布局）", {"ZHISHI_LAYOUT": "landscape"}),
    ("settings_sug6", None, "常规设置-城市搜索建议两列（左右布局）", {"ZHISHI_LAYOUT": "landscape"}),
    ("settings_help", None, "常规设置-问号说明气泡", {}),
    ("settings_help", None, "常规设置-问号说明气泡（左右布局）", {"ZHISHI_LAYOUT": "landscape"}),
    ("about", None, "关于页（左右布局）", {"ZHISHI_LAYOUT": "landscape"}),
    ("about", "ready", "关于页（左右布局，立即更新）", {"ZHISHI_LAYOUT": "landscape", "ZHISHI_UPDATE": "ready"}),
    ("features", None, "功能设置（记事插件未启用）", {}),
    ("features", None, "功能设置（记事插件已启用）", {"ZHISHI_EVENTS": "1"}),
    ("ok", None, "主面板 + 记事徽标", {"ZHISHI_EVENTS": "1"}),
    ("ok", None, "左右布局 + 记事徽标", {"ZHISHI_LAYOUT": "landscape", "ZHISHI_EVENTS": "1"}),
    ("features", None, "功能设置（深色，已启用）", {"ZHISHI_THEME": "dark", "ZHISHI_EVENTS": "1"}),
    ("features_hour", None, "功能设置-整点时段选择", {"ZHISHI_EVENTS": "1"}),
    ("features_pick", None, "功能设置-报时结束时段选择", {"ZHISHI_EVENTS": "1"}),
    ("features_pick", None, "功能设置-报时结束时段选择（深色）", {"ZHISHI_EVENTS": "1", "ZHISHI_THEME": "dark"}),
    ("features", None, "功能设置（左右布局双列，已启用）", {"ZHISHI_EVENTS": "1", "ZHISHI_LAYOUT": "landscape"}),
    ("features_custom", None, "功能设置（左右布局双列，深色自定义音频）", {"ZHISHI_EVENTS": "1", "ZHISHI_LAYOUT": "landscape", "ZHISHI_THEME": "dark"}),
    ("features_chime_off", None, "功能设置-报时关闭子项置灰", {"ZHISHI_EVENTS": "1"}),
    ("features_custom", None, "功能设置-自定义音频音色", {"ZHISHI_EVENTS": "1"}),
    ("features_custom", None, "功能设置-自定义音频音色（深色）", {"ZHISHI_EVENTS": "1", "ZHISHI_THEME": "dark"}),
    ("features_del", None, "功能设置-删除音频确认", {"ZHISHI_EVENTS": "1"}),
    ("features_del", None, "功能设置-删除音频确认（深色）", {"ZHISHI_EVENTS": "1", "ZHISHI_THEME": "dark"}),
    ("features_play", None, "功能设置-试听播放中显示停止", {"ZHISHI_EVENTS": "1"}),
    ("features_play", None, "功能设置-试听播放中显示停止（深色）", {"ZHISHI_EVENTS": "1", "ZHISHI_THEME": "dark"}),
    ("evwin", None, "记事窗口（列表）", {"ZHISHI_EVENTS": "1"}),
    ("evnew", None, "记事窗口（新建表单）", {"ZHISHI_EVENTS": "1"}),
    ("evpopup", None, "记事窗口（待办提醒弹窗）", {"ZHISHI_EVENTS": "1"}),
    ("evchime", None, "记事窗口（整点报时弹窗）", {"ZHISHI_EVENTS": "1"}),
    ("evconfirm", None, "记事窗口（完成确认）", {"ZHISHI_EVENTS": "1"}),
    ("evtip", None, "日历日期悬停气泡（当天事项）", {"ZHISHI_EVENTS": "1"}),
    ("evwin", None, "记事窗口（列表，深色）", {"ZHISHI_EVENTS": "1", "ZHISHI_THEME": "dark"}),
    ("evcal", None, "记事窗口（日期日历弹层）", {"ZHISHI_EVENTS": "1"}),
    ("evcal", None, "记事窗口（日期日历弹层，深色）", {"ZHISHI_EVENTS": "1", "ZHISHI_THEME": "dark"}),
    ("evtime", None, "记事窗口（时间选择面板）", {"ZHISHI_EVENTS": "1"}),
    ("evlunar", None, "记事窗口（农历日期下拉）", {"ZHISHI_EVENTS": "1"}),
    ("evnew", None, "记事窗口（新建表单，深色）", {"ZHISHI_EVENTS": "1", "ZHISHI_THEME": "dark"}),
    ("evpopup", None, "记事窗口（提醒弹窗，深色）", {"ZHISHI_EVENTS": "1", "ZHISHI_THEME": "dark"}),
    ("appearance_tab", None, "外观页（默认经典·浅色）", {}),
    ("appearance_tab", None, "外观页（预设颜色·朱砂红）", {"ZHISHI_PRESET": "vermilion"}),
    ("appearance_tab", None, "外观页（左右布局·青瓷·深色）", {"ZHISHI_PRESET": "celadon", "ZHISHI_LAYOUT": "landscape", "ZHISHI_THEME": "dark"}),
    ("appearance_tab", None, "外观页（预设琥珀·左右布局）", {"ZHISHI_PRESET": "amber", "ZHISHI_LAYOUT": "landscape"}),
    ("ok", None, "主面板（预设墨蓝·深色）", {"ZHISHI_PRESET": "ink", "ZHISHI_THEME": "dark"}),
    ("ok", None, "主面板（预设暮紫·浅色）", {"ZHISHI_PRESET": "lavender", "ZHISHI_THEME": "light"}),
    ("ok", None, "主面板（预设琥珀·浅色）", {"ZHISHI_PRESET": "amber", "ZHISHI_THEME": "light"}),
    ("ok", None, "主面板（预设樱粉·深色）", {"ZHISHI_PRESET": "sakura", "ZHISHI_THEME": "dark"}),
    ("ok", None, "主面板（预设碧涛·浅色）", {"ZHISHI_PRESET": "ocean", "ZHISHI_THEME": "light"}),
    ("ok", None, "主面板（预设檀木·深色）", {"ZHISHI_PRESET": "sandalwood", "ZHISHI_THEME": "dark"}),
    # 自定义背景图（图库 / 浓度滑块 / 液态玻璃）
    ("appearance_tab", None, "外观页（自定义背景图）", {"ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto_sample"}),
    ("ok", None, "主面板（自定义背景图·深色）", {"ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto_sample", "ZHISHI_THEME": "dark"}),
    ("ok", None, "主面板·液态玻璃（自定义图片·浅色）", {"ZHISHI_GLASS": "1", "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto_sample", "ZHISHI_THEME": "light"}),
    ("ok", None, "主面板·液态玻璃（自定义图片·深色）", {"ZHISHI_GLASS": "1", "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto_sample", "ZHISHI_THEME": "dark"}),
    ("ok", None, "主面板·液态玻璃（经典·浅色）", {"ZHISHI_GLASS": "1", "ZHISHI_SKIN": "default", "ZHISHI_THEME": "light"}),
    ("settings", None, "常规设置·液态玻璃（横版两列）", {"ZHISHI_GLASS": "1", "ZHISHI_LAYOUT": "landscape"}),
    ("appearance_tab", None, "外观页（自定义图库 3 张）", {"ZHISHI_SKIN_IMAGES": "auto3", "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto0"}),
    ("appearance_tab", None, "外观页（自定义图库 6 张已满）", {"ZHISHI_SKIN_IMAGES": "auto6", "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto0"}),
    ("appearance_tab", None, "外观页（自定义图库 6 张·深色）", {"ZHISHI_SKIN_IMAGES": "auto6", "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto0", "ZHISHI_THEME": "dark"}),
    ("appearance_tab", None, "外观页（浓度滑块 0%）", {"ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto0", "ZHISHI_SKIN_LEVEL_PCT": "0"}),
    ("appearance_tab", None, "外观页（浓度滑块 100%）", {"ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto0", "ZHISHI_SKIN_LEVEL_PCT": "100"}),
    ("ok", None, "主面板（自定义图片 25% 浓度）", {"ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto2", "ZHISHI_SKIN_LEVEL_PCT": "25"}),
    ("ok", None, "主面板·液态玻璃（高细节图 0% 浓度·全磨砂）", {"ZHISHI_GLASS": "1", "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto_detail", "ZHISHI_SKIN_LEVEL_PCT": "0"}),
    ("ok", None, "主面板·液态玻璃（高细节图 100% 浓度·清晰玻璃）", {"ZHISHI_GLASS": "1", "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto_detail", "ZHISHI_SKIN_LEVEL_PCT": "100"}),
    ("appearance_tab", None, "外观页·液态玻璃（高细节图 80% 浓度）", {"ZHISHI_GLASS": "1", "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto_detail", "ZHISHI_SKIN_LEVEL_PCT": "80"}),
    # 全局液态玻璃：设置页各 tab、记事窗口、提醒弹窗、天气悬停卡与详情弹窗
    ("appearance_tab", None, "外观页·液态玻璃（自定义图片·浅色）", {"ZHISHI_GLASS": "1", "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto0"}),
    ("appearance_tab", None, "外观页·液态玻璃（左右布局·深色）", {"ZHISHI_GLASS": "1", "ZHISHI_LAYOUT": "landscape", "ZHISHI_THEME": "dark"}),
    ("settings", None, "常规设置·液态玻璃（浅色）", {"ZHISHI_GLASS": "1"}),
    ("settings", None, "常规设置·液态玻璃（自定义图片）", {"ZHISHI_GLASS": "1", "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto0"}),
    ("features", None, "功能设置·液态玻璃（深色）", {"ZHISHI_GLASS": "1", "ZHISHI_EVENTS": "1", "ZHISHI_THEME": "dark"}),
    ("about", None, "关于页·液态玻璃", {"ZHISHI_GLASS": "1"}),
    ("hover", None, "天气悬停卡·液态玻璃（自定义图片）", {"ZHISHI_GLASS": "1", "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto0"}),
    ("wxw", None, "天气详情弹窗·液态玻璃（自定义图片）", {"ZHISHI_GLASS": "1", "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto0"}),
    ("wxw", None, "天气详情弹窗·液态玻璃（深色·预设墨蓝）", {"ZHISHI_GLASS": "1", "ZHISHI_THEME": "dark", "ZHISHI_PRESET": "ink"}),
    ("evwin", None, "记事窗口·液态玻璃（列表）", {"ZHISHI_GLASS": "1", "ZHISHI_EVENTS": "1"}),
    ("evnew", None, "记事窗口·液态玻璃（新建表单·深色）", {"ZHISHI_GLASS": "1", "ZHISHI_EVENTS": "1", "ZHISHI_THEME": "dark"}),
    ("evpopup", None, "记事窗口·液态玻璃（提醒弹窗）", {"ZHISHI_GLASS": "1", "ZHISHI_EVENTS": "1"}),
    ("evconfirm", None, "记事窗口·液态玻璃（完成确认）", {"ZHISHI_GLASS": "1", "ZHISHI_EVENTS": "1"}),
    ("appearance_tab", None, "外观页·液态玻璃（左右布局）", {"ZHISHI_GLASS": "1", "ZHISHI_LAYOUT": "landscape"}),
    ("settings_city", None, "常规设置-指定城市·液态玻璃（左右布局）", {"ZHISHI_GLASS": "1", "ZHISHI_LAYOUT": "landscape"}),
    # 外观模式四态 / 自定义文字颜色 / 字号 / 透明度 / 颜色选择器
    ("appearance_tab", None, "外观页（自定义模式·浅色基准·已保存自定义项）", {"ZHISHI_STYLE_COLORS": "accent=#ff6a00,body=#556677", "ZHISHI_STYLE_TEXT_SIZE": "110", "ZHISHI_STYLE_BG_ALPHA": "70", "ZHISHI_STYLE_CARD_ALPHA": "50", "ZHISHI_THEME": "light"}),
    ("appearance_tab", None, "外观页（自定义模式·深色基准·自定义 h1）", {"ZHISHI_THEME": "custom", "ZHISHI_CUSTOM_BASE": "dark", "ZHISHI_ROLE_H1": "#33aaff", "ZHISHI_STYLE_TEXT_SIZE": "105"}),
    ("appearance_tab", None, "外观页（浅色标准模式）", {"ZHISHI_THEME": "light"}),
    ("appearance_tab", None, "外观页（预设朱砂红+自定义强调文字）", {"ZHISHI_PRESET": "vermilion", "ZHISHI_STYLE_COLORS": "accent=#00aa88", "ZHISHI_THEME": "light"}),
    ("cp_open", None, "外观页·颜色选择器（强调文字）", {"ZHISHI_THEME": "light"}),
    ("cp_open", None, "外观页·颜色选择器（h1·深色自定义）", {"ZHISHI_THEME": "dark", "ZHISHI_ROLE_H1": "#33aaff", "ZHISHI_CP_ROLE": "h1"}),
    ("cp_open", None, "外观页·颜色选择器（正文·左右布局）", {"ZHISHI_LAYOUT": "landscape", "ZHISHI_CP_ROLE": "body", "ZHISHI_PRESET": "ocean"}),
    ("ok", None, "主面板（自定义样式·字号 110%·强调色橙红·浅色）", {"ZHISHI_STYLE_TEXT_SIZE": "110", "ZHISHI_STYLE_COLORS": "accent=#ff6a00", "ZHISHI_THEME": "light"}),
    ("ok", None, "主面板（自定义样式·深色基准·h1 亮蓝）", {"ZHISHI_THEME": "custom", "ZHISHI_CUSTOM_BASE": "dark", "ZHISHI_ROLE_H1": "#33aaff"}),
    ("ok", None, "主面板（页面背景 55% / 卡片 60%·浅色）", {"ZHISHI_THEME": "light", "ZHISHI_STYLE_BG_ALPHA": "55", "ZHISHI_STYLE_CARD_ALPHA": "60"}),
    ("ok", None, "主面板·液态玻璃（背景 55% / 卡片 60%·自定义图片）", {"ZHISHI_GLASS": "1", "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto0", "ZHISHI_STYLE_BG_ALPHA": "55", "ZHISHI_STYLE_CARD_ALPHA": "60", "ZHISHI_THEME": "dark"}),
]


def write_skin_detail_bmp(path: Path, w: int = 240, h: int = 180) -> None:
    """生成高细节棋盘/竖条测试图（24-bit BMP），用于验证液态玻璃下浓度滑块对清晰度（模糊强度）的影响。"""
    row_bytes = (w * 3 + 3) & ~3
    pixel_data = bytearray()
    for y in range(h - 1, -1, -1):
        row = bytearray()
        for x in range(w):
            stripe = (x // 6) % 2
            block = ((x // 24) + (y // 24)) % 2
            if stripe and block:
                r, g, b = 250, 250, 250
            elif stripe:
                r, g, b = 20, 30, 40
            elif block:
                r, g, b = 230, 90, 60
            else:
                r, g, b = 40, 110, 190
            row += bytes((b, g, r))
        row += b"\x00" * (row_bytes - len(row))
        pixel_data += row
    header_size = 54
    hdr = struct.pack("<2sIHHI", b"BM", header_size + len(pixel_data), 0, 0, header_size)
    info = struct.pack("<IiiHHIIiiII", 40, w, h, 1, 24, 0, len(pixel_data), 2835, 2835, 0, 0)
    path.write_bytes(hdr + info + pixel_data)


def bmp_sharpness(path: Path) -> float:
    """计算 BMP 中卡片之间纯底图带（日历与黄历之间，避开文字）的平均相邻像素亮度差（越大越清晰，越小越模糊）。"""
    data = path.read_bytes()
    off = struct.unpack_from("<I", data, 10)[0]
    w, h = struct.unpack_from("<ii", data, 18)
    bpp = struct.unpack_from("<H", data, 28)[0]
    h = abs(h)
    if w <= 0 or h <= 0 or bpp not in (24, 32):
        return 0.0
    step = bpp // 8
    row_bytes = (w * bpp + 31) // 32 * 4
    x0, x1 = int(w * 0.10), int(w * 0.90)
    y0, y1 = int(h * 0.72), int(h * 0.76)
    total = 0.0
    count = 0
    for y in range(y0, y1, 2):
        base = off + y * row_bytes
        prev = None
        for x in range(x0, x1, 2):
            i = base + x * step
            l = 0.114 * data[i] + 0.587 * data[i + 1] + 0.299 * data[i + 2]
            if prev is not None:
                total += abs(l - prev)
                count += 1
            prev = l
    return total / count if count else 0.0


def write_skin_sample_bmp(path: Path, w: int = 240, h: int = 180, shift: int = 0) -> None:
    """生成一张有效的 24-bit BMP 测试图片，供自定义图片皮肤冒烟测试解码。`shift` 为色相偏移（多图库不同色）。"""
    row_bytes = (w * 3 + 3) & ~3
    pixel_data = bytearray()
    for y in range(h - 1, -1, -1):
        row = bytearray()
        for x in range(w):
            b = int(120 + 100 * (y / h))
            g = int(140 + 80 * (x / w))
            r = int(220 - 100 * (y / h))
            if shift:
                r = (r + shift) % 256
                g = (g + shift * 2) % 256
                b = (b + shift * 3) % 256
            row += bytes((b, g, r))
        row += b"\x00" * (row_bytes - len(row))
        pixel_data += row
    header_size = 54
    file_size = header_size + len(pixel_data)
    hdr = struct.pack("<2sIHHI", b"BM", file_size, 0, 0, header_size)
    info = struct.pack("<IiiHHIIiiII", 40, w, h, 1, 24, 0, len(pixel_data), 2835, 2835, 0, 0)
    path.write_bytes(hdr + info + pixel_data)

# 记事样例数据（与 HTML 原型 / 插件 notes.json 同结构，围绕 ZHISHI_NOW=2026-12-25）
EVENTS_SAMPLE = {
    "v": 1,
    "chime": {"on": True, "from": 7, "to": 23, "minute": 0, "sound": "chime"},
    "defaultTime": "09:00",
    "events": [
        {"id": "e1", "type": "todo", "title": "交房租", "cal": "solar", "date": "2026-12-25", "time": "09:00", "remind": "both", "repeat": {"kind": "monthly", "day": 25}, "note": "每月自动转给房东", "done": {}},
        {"id": "e2", "type": "todo", "title": "给绿植浇水", "cal": "solar", "date": "2026-12-23", "time": "", "remind": "popup", "repeat": {"kind": "everyN", "n": 2}, "note": ""},
        {"id": "e3", "type": "remind", "title": "项目周会", "cal": "solar", "date": "2026-12-21", "time": "14:30", "remind": "both", "repeat": {"kind": "weekly", "weekdays": [1]}, "note": ""},
        {"id": "e4", "type": "todo", "title": "提交报销单", "cal": "solar", "date": "2026-12-23", "time": "", "remind": "popup", "repeat": {"kind": "none"}, "note": ""},
        {"id": "e5", "type": "todo", "title": "寄快递", "cal": "solar", "date": "2026-12-25", "time": "", "remind": "none", "repeat": {"kind": "none"}, "note": "", "done": {"2026-12-25": 1766620000000}},
        {"id": "e6", "type": "anniv", "title": "结婚纪念日", "cal": "solar", "date": "2020-12-30", "time": "", "remind": "none", "repeat": {"kind": "yearly"}, "note": ""},
        {"id": "e7", "type": "anniv", "title": "奶奶生日", "cal": "lunar", "date": "2027-01-09", "lm": 12, "ld": 2, "time": "", "remind": "none", "repeat": {"kind": "yearly"}, "note": "提前订蛋糕"},
        {"id": "e8", "type": "memo", "title": "书单", "cal": "solar", "date": "2026-12-25", "time": "", "remind": "none", "repeat": {"kind": "none"}, "note": "《置身事内》"},
    ],
}


def bmp_size(path: Path) -> tuple[int, int]:
    data = path.read_bytes()[:26]
    if len(data) < 26 or data[:2] != b"BM":
        raise ValueError("不是有效的 BMP 文件")
    w, h = struct.unpack_from("<ii", data, 18)
    return w, abs(h)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", default=str(ROOT / "zhishi-calendar" / "target" / "release" / "zhishi-calendar.exe"))
    ap.add_argument("--scale", default="2")
    args = ap.parse_args()
    exe = Path(args.exe)
    if not exe.is_file():
        sys.exit(f"找不到可执行文件：{exe}（请先构建 release）")

    with tempfile.TemporaryDirectory(prefix="zhishi-smoke-") as tmp:
        tmp_dir = Path(tmp)
        data_dir = tmp_dir / "data"
        data_dir.mkdir(parents=True, exist_ok=True)
        sample_bmp = tmp_dir / "skin_sample.bmp"
        write_skin_sample_bmp(sample_bmp)
        detail_bmp = tmp_dir / "skin_detail.bmp"
        write_skin_detail_bmp(detail_bmp)
        sample_multi = []
        for i in range(6):
            p = tmp_dir / f"skin_sample_{i}.bmp"
            write_skin_sample_bmp(p, shift=i * 37)
            sample_multi.append(p)
        (data_dir / "notes.json").write_text(json.dumps(EVENTS_SAMPLE, ensure_ascii=False), encoding="utf-8")
        events_dll = ROOT / "zhishi-events" / "target" / "release" / "zhishi_events.dll"
        failures = []
        clarity_shots = {}
        for i, (state, upd, desc, extra) in enumerate(CASES):
            out = tmp_dir / f"{i:02d}_{state}_{upd or 'default'}.bmp"
            env = os.environ.copy()
            env.update(
                {
                    "ZHISHI_DATA": str(data_dir),
                    "ZHISHI_SCALE": args.scale,
                    "ZHISHI_NOW": "2026-12-25 09:30:00",
                    "ZHISHI_STATE": state,
                    "ZHISHI_CAPTURE": str(out),
                    "ZHISHI_NO_UPDATE": "1",
                    "ZHISHI_EVENTS_DLL": str(events_dll),
                }
            )
            if upd:
                env["ZHISHI_UPDATE"] = upd
            else:
                env.pop("ZHISHI_UPDATE", None)
            env.update(extra)
            skin_imgs = env.get("ZHISHI_SKIN_IMAGES")
            if skin_imgs in ("auto3", "auto6"):
                env["ZHISHI_SKIN_IMAGES"] = ";".join(str(p) for p in sample_multi[: 3 if skin_imgs == "auto3" else 6])
            skin_file = env.get("ZHISHI_SKIN_FILE")
            if skin_file == "auto_sample":
                env["ZHISHI_SKIN_FILE"] = str(sample_bmp)
            elif skin_file == "auto_detail":
                env["ZHISHI_SKIN_FILE"] = str(detail_bmp)
            elif isinstance(skin_file, str) and skin_file.startswith("auto") and skin_file[4:].isdigit():
                env["ZHISHI_SKIN_FILE"] = str(sample_multi[int(skin_file[4:]) % 6])
            r = subprocess.run([str(exe)], env=env, cwd=str(exe.parent), timeout=90)
            if r.returncode != 0 or not out.is_file():
                failures.append(f"{desc}: 退出码 {r.returncode}，未生成截图")
                continue
            size = out.stat().st_size
            try:
                w, h = bmp_size(out)
            except ValueError as e:
                failures.append(f"{desc}: {e}")
                continue
            if size < 20_000 or w < 600 or h < 600:
                failures.append(f"{desc}: 截图异常 {w}x{h}，{size} 字节")
                continue
            print(f"OK  {desc}: {w}x{h}, {size} 字节")
            if env.get("ZHISHI_GLASS") == "1" and skin_file == "auto_detail" and state == "ok":
                pct = env.get("ZHISHI_SKIN_LEVEL_PCT", "")
                if pct in ("0", "100"):
                    clarity_shots[pct] = out
        if "0" in clarity_shots and "100" in clarity_shots:
            sharp0 = bmp_sharpness(clarity_shots["0"])
            sharp100 = bmp_sharpness(clarity_shots["100"])
            print(f"液态玻璃浓度联动模糊强度：0% 清晰度 {sharp0:.2f} → 100% 清晰度 {sharp100:.2f}")
            if not sharp100 > sharp0 * 1.25:
                failures.append(
                    f"液态玻璃下浓度滑块未有效改变清晰度：0%={sharp0:.2f}，100%={sharp100:.2f}（应显著变清晰）"
                )
        if failures:
            print("\n失败项：", file=sys.stderr)
            for f in failures:
                print("  -", f, file=sys.stderr)
            sys.exit(1)
        print(f"\n全部 {len(CASES)} 个界面状态渲染正常")


if __name__ == "__main__":
    main()
