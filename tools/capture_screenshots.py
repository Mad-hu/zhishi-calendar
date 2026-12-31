#!/usr/bin/env python3
"""生成 README / Release 展示用的最新应用界面截图（离屏渲染，不依赖桌面环境）。

依赖：Pillow（仅维护者生成文档截图时需要，CI 不需要）。
前置：已构建 release 主程序（zhishi-calendar）与记事插件（zhishi-events）。

用法：
    python tools/capture_screenshots.py
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "docs" / "screenshots"
NOW = "2026-12-28 09:30:00"


def seed_data(data_dir: Path) -> None:
    """写入一组覆盖四类事项、逾期、周期与徽标的演示数据（仅临时目录）。"""
    data_dir.mkdir(parents=True, exist_ok=True)
    events = [
        # 逾期 2 条
        ("e1", "todo", "续费云服务器", "2026-12-01", "09:00", "both", {"kind": "none"}),
        ("e2", "remind", "体检报告复查", "2026-12-05", "08:30", "popup", {"kind": "none"}),
        # 今天事项
        ("e3", "todo", "交房租", "2026-12-28", "20:00", "both", {"kind": "monthly", "day": 28}),
        ("e4", "todo", "整理季度复盘 PPT", "2026-12-28", "16:00", "popup", {"kind": "none"}),
        ("e5", "remind", "团队周会同步进度", "2026-12-28", "10:30", "both", {"kind": "weekly", "weekdays": [1]}),
        ("e6", "remind", "晚上给父母打电话", "2026-12-28", "19:30", "popup", {"kind": "none"}),
        ("e7", "memo", "年会抽奖号码备忘", "2026-12-28", "", "none", {"kind": "none"}),
        # 本周/本月其它日期（制造丰富日历徽标）
        ("e8", "todo", "健身打卡 5 公里", "2026-12-29", "19:00", "none", {"kind": "weekly", "weekdays": [1, 3, 5]}),
        ("e9", "remind", "还信用卡", "2026-12-30", "10:00", "both", {"kind": "monthly", "day": 30}),
        ("e10", "todo", "准备跨年旅行行李", "2026-12-31", "18:00", "none", {"kind": "none"}),
        ("e11", "anniv", "元旦家庭聚餐", "2027-01-01", "12:00", "both", {"kind": "yearly"}),
        ("e12", "anniv", "妈妈生日", "2027-01-16", "00:00", "both", {"kind": "yearly"}),
        ("e13", "remind", "喝水与站起来活动", "2026-12-28", "14:00", "sound", {"kind": "hourly", "minute": 0, "from": 9, "to": 18}),
        ("e14", "todo", "采购年货清单", "2026-12-26", "", "none", {"kind": "none"}),
        ("e15", "remind", "圣诞派对", "2026-12-25", "19:00", "both", {"kind": "none"}),
    ]
    arr = []
    for eid, kind, title, date, time, remind, repeat in events:
        arr.append({
            "id": eid, "type": kind, "title": title, "cal": "solar", "date": date,
            "time": time, "remind": remind, "repeat": repeat, "note": "", "done": {},
        })
    store = {
        "v": 1,
        "chime": {"on": True, "from": 8, "to": 22, "minute": 0, "sound": "chime"},
        "defaultTime": "09:00",
        "events": arr,
    }
    (data_dir / "notes.json").write_text(json.dumps(store, ensure_ascii=False, indent=2), encoding="utf-8")
    cfg = {
        "mode": "auto", "auto_start": True, "theme": "light", "layout": "portrait",
        "accent_preset": "default",
        "events_enabled": True,
        "chime": {"on": True, "from": 8, "to": 22, "minute": 0, "sound": "chime", "file": "", "files": []},
        "default_time": "09:00",
    }
    (data_dir / "config.json").write_text(json.dumps(cfg, ensure_ascii=False, indent=2), encoding="utf-8")


SHOTS: list[tuple[str, str, dict[str, str]]] = [
    ("main.png", "ok", {"ZHISHI_THEME": "light", "ZHISHI_EVENTS": "1"}),
    ("main-dark.png", "ok", {"ZHISHI_THEME": "dark", "ZHISHI_EVENTS": "1"}),
    ("landscape.png", "ok", {"ZHISHI_THEME": "light", "ZHISHI_LAYOUT": "landscape", "ZHISHI_EVENTS": "1"}),
    ("weather-hover.png", "hover", {"ZHISHI_THEME": "light"}),
    ("weather-detail.png", "wxw", {"ZHISHI_THEME": "light"}),
    ("evtip.png", "evtip", {"ZHISHI_THEME": "light", "ZHISHI_EVENTS": "1"}),
    ("events-list.png", "evwin", {"ZHISHI_THEME": "dark", "ZHISHI_EVENTS": "1"}),
    ("events-edit.png", "evnew", {
        "ZHISHI_THEME": "dark", "ZHISHI_EVENTS": "1",
        "ZHISHI_SHOT_TITLE": "周末去西湖看日落",
        "ZHISHI_SHOT_TIME": "15:00",
        "ZHISHI_SHOT_NOTE": "下午三点前到断桥集合，记得带上相机、充电宝和野餐垫，回来的路上可以顺便去逛一下湖滨步行街。\n如果下雨就改去中国茶叶博物馆看展，门票记得提前预约～",
    }),
    ("reminder-popup.png", "evpopup", {
        "ZHISHI_THEME": "dark", "ZHISHI_EVENTS": "1",
        "ZHISHI_SHOT_TITLE": "交房租", "ZHISHI_SHOT_TIME": "20:00",
    }),
    ("settings-appearance.png", "appearance_tab", {"ZHISHI_THEME": "light"}),
    ("color-picker.png", "cp_open", {"ZHISHI_THEME": "light"}),
    # 液态玻璃 + 自定义背景图展示（示例背景 docs/backgrounds/aurora-demo.jpg，暗色外观 · 浓度 80%）
    ("main-glass.jpg", "ok", {
        "ZHISHI_THEME": "dark", "ZHISHI_EVENTS": "1",
        "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "{BG}",
        "ZHISHI_SKIN_LEVEL_PCT": "80", "ZHISHI_GLASS": "1",
    }),
    ("landscape-glass.jpg", "ok", {
        "ZHISHI_THEME": "dark", "ZHISHI_EVENTS": "1", "ZHISHI_LAYOUT": "landscape",
        "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "{BG}",
        "ZHISHI_SKIN_LEVEL_PCT": "80", "ZHISHI_GLASS": "1",
    }),
    ("appearance-glass.jpg", "appearance_tab", {
        "ZHISHI_THEME": "dark",
        "ZHISHI_SKIN": "custom", "ZHISHI_SKIN_FILE": "{BG}",
        "ZHISHI_SKIN_LEVEL_PCT": "80", "ZHISHI_GLASS": "1",
    }),
    ("settings-features.png", "features", {"ZHISHI_THEME": "dark", "ZHISHI_EVENTS": "1"}),
    ("about.png", "about", {"ZHISHI_THEME": "light", "ZHISHI_UPDATE": "ready"}),
]


def main() -> None:
    exe = ROOT / "zhishi-calendar" / "target" / "release" / "zhishi-calendar.exe"
    dll = ROOT / "zhishi-events" / "target" / "release" / "zhishi_events.dll"
    for p in (exe, dll):
        if not p.is_file():
            sys.exit(f"请先构建 release 产物，缺少：{p}")
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="zs") as tmp:
        work = Path(tmp)
        seed_data(work / "data")
        # 示例自定义背景图（液态玻璃展示截图用；SHOTS 里的 {BG} 占位符替换为这份临时副本的绝对路径）
        demo_bg = work / "data" / "aurora-demo.jpg"
        demo_bg.write_bytes((ROOT / "docs" / "backgrounds" / "aurora-demo.jpg").read_bytes())
        for filename, state, extra in SHOTS:
            bmp = work / (filename + ".bmp")
            env = os.environ.copy()
            # ZHISHI_DATA 用相对路径 "data"，设置页上显示的路径干净不带本机临时目录前缀
            env.update({
                "ZHISHI_DATA": "data",
                "ZHISHI_EVENTS_DLL": str(dll),
                "ZHISHI_SCALE": "2",
                "ZHISHI_NOW": NOW,
                "ZHISHI_STATE": state,
                "ZHISHI_CAPTURE": str(bmp),
                "ZHISHI_NO_UPDATE": "1",
                "ZHISHI_NO_HOLIDAY": "1",
            })
            for k, v in extra.items():
                env[k] = v.replace("{BG}", str(demo_bg))
            subprocess.run([str(exe)], env=env, cwd=str(work), timeout=60, check=True)
            if not bmp.is_file():
                sys.exit(f"截图失败（未生成 BMP）：{filename} state={state}")
            out = OUT_DIR / filename
            img = Image.open(bmp)
            if out.suffix.lower() in (".jpg", ".jpeg"):
                # 玻璃 + 照片背景的截图用高质量 JPEG，避免仓库里多出数 MB 的 PNG
                img.convert("RGB").save(out, quality=92, optimize=True, progressive=True)
            else:
                img.save(out)
            print(f"saved {out.relative_to(ROOT)}  {Image.open(out).size}")


if __name__ == "__main__":
    main()
