#!/usr/bin/env python3
"""离屏截图冒烟测试：不启动任务栏时钟、不联网，仅验证各界面状态能正常渲染出 BMP。

用法：
    python tools/smoke.py [--exe path\\to\\zhishi-calendar.exe]

CI 中在构建 release 后运行；本地用于快速回归（不碰真实配置：使用临时 ZHISHI_DATA）。
"""

from __future__ import annotations

import argparse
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
]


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
                }
            )
            if upd:
                env["ZHISHI_UPDATE"] = upd
            else:
                env.pop("ZHISHI_UPDATE", None)
            env.update(extra)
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
