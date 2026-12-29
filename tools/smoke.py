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
    ("skin_tab", None, "皮肤设置页（默认经典）", {}),
    ("skin_tab", None, "皮肤设置页（朱砂红选中）", {"ZHISHI_SKIN": "vermilion"}),
    ("skin_tab", None, "皮肤设置页（左右布局青瓷）", {"ZHISHI_SKIN": "celadon", "ZHISHI_LAYOUT": "landscape"}),
    ("ok", None, "主面板（墨蓝皮肤·深色）", {"ZHISHI_SKIN": "ink", "ZHISHI_THEME": "dark"}),
    ("ok", None, "主面板（暮紫皮肤·浅色）", {"ZHISHI_SKIN": "lavender", "ZHISHI_THEME": "light"}),
    ("skin_tab", None, "皮肤设置页（自定义图片皮肤）", {"ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto_sample"}),
    ("ok", None, "主面板（自定义图片皮肤·深色）", {"ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "auto_sample", "ZHISHI_THEME": "dark"}),
]


def write_skin_sample_bmp(path: Path, w: int = 240, h: int = 180) -> None:
    """生成一张有效的 24-bit BMP 测试图片，供自定义图片皮肤冒烟测试解码。"""
    row_bytes = (w * 3 + 3) & ~3
    pixel_data = bytearray()
    for y in range(h - 1, -1, -1):
        row = bytearray()
        for x in range(w):
            b = int(120 + 100 * (y / h))
            g = int(140 + 80 * (x / w))
            r = int(220 - 100 * (y / h))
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
        (data_dir / "notes.json").write_text(json.dumps(EVENTS_SAMPLE, ensure_ascii=False), encoding="utf-8")
        events_dll = ROOT / "zhishi-events" / "target" / "release" / "zhishi_events.dll"
        failures = []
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
            if env.get("ZHISHI_SKIN_FILE") == "auto_sample":
                env["ZHISHI_SKIN_FILE"] = str(sample_bmp)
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
        if failures:
            print("\n失败项：", file=sys.stderr)
            for f in failures:
                print("  -", f, file=sys.stderr)
            sys.exit(1)
        print(f"\n全部 {len(CASES)} 个界面状态渲染正常")


if __name__ == "__main__":
    main()
