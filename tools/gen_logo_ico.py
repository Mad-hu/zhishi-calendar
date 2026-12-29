#!/usr/bin/env python3
"""从矢量源 zhishi-calendar/assets/logo.svg 生成多尺寸 Windows 图标 icon.ico。

用法：
    python tools/gen_logo_ico.py                 # 生成默认 assets/icon.ico
    python tools/gen_logo_ico.py --preview-dir .tmp/logo   # 同时导出各尺寸 PNG 预览

原理：用本机 Edge / Chrome 无头模式把 SVG 按 1024x1024 矢量渲染为透明 PNG，
再用 Pillow Lanczos 算法缩到各图标尺寸，最后写入标准 ICO（PNG 压缩条目）。
"""

from __future__ import annotations

import argparse
import os
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_SVG = ROOT / "zhishi-calendar" / "assets" / "logo.svg"
DEFAULT_ICO = ROOT / "zhishi-calendar" / "assets" / "icon.ico"
ICO_SIZES = (16, 20, 24, 32, 40, 48, 64, 256)
MASTER_SIZE = 1024


def find_browser() -> str:
    env_browser = os.environ.get("EDGE_PATH") or os.environ.get("CHROME_PATH")
    candidates = [Path(env_browser)] if env_browser else []
    for base in (
        os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)"),
        os.environ.get("ProgramFiles", r"C:\Program Files"),
    ):
        candidates.extend([
            Path(base) / "Microsoft" / "Edge" / "Application" / "msedge.exe",
            Path(base) / "Google" / "Chrome" / "Application" / "chrome.exe",
        ])
    for name in ("msedge", "chrome", "chromium"):
        found = shutil.which(name)
        if found:
            candidates.append(Path(found))
    for c in candidates:
        if c and c.is_file():
            return str(c)
    sys.exit("未找到 Edge / Chrome 浏览器，无法渲染 SVG 母版（可设置环境变量 EDGE_PATH）")


def render_master(browser: str, svg_path: Path, master_png: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="zhishi_logo_") as td:
        html_path = Path(td) / "logo.html"
        svg_abs = "file:///" + svg_path.resolve().as_posix()
        html_path.write_text(
            f'<!doctype html><html><body style="margin:0;padding:0;background:transparent;overflow:hidden">'
            f'<img src="{svg_abs}" style="width:{MASTER_SIZE}px;height:{MASTER_SIZE}px;display:block"></body></html>',
            encoding="utf-8",
        )
        out_png = str(master_png.resolve())
        cmd = [
            browser, "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
            "--force-device-scale-factor=1", f"--screenshot={out_png}",
            "--default-background-color=00000000", f"--window-size={MASTER_SIZE},{MASTER_SIZE}",
            "file:///" + html_path.as_posix(),
        ]
        r = subprocess.run(cmd, capture_output=True, timeout=90)
        if not master_png.is_file():
            sys.exit(f"SVG 渲染失败: {r.stderr.decode('utf-8', 'ignore')}")


def write_ico(png_blobs: list[tuple[int, bytes]], out_path: Path) -> None:
    count = len(png_blobs)
    header = struct.pack("<HHH", 0, 1, count)
    offset = 6 + 16 * count
    entries = []
    body = bytearray()
    for size, blob in png_blobs:
        wh = 0 if size >= 256 else size
        entries.append(struct.pack("<BBBBHHII", wh, wh, 0, 0, 1, 32, len(blob), offset))
        body.extend(blob)
        offset += len(blob)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(header + b"".join(entries) + bytes(body))


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--svg", type=Path, default=DEFAULT_SVG)
    ap.add_argument("--out", type=Path, default=DEFAULT_ICO)
    ap.add_argument("--preview-dir", type=Path, default=None)
    args = ap.parse_args()

    browser = find_browser()
    with tempfile.TemporaryDirectory(prefix="zhishi_logo_png_") as td:
        master_path = Path(td) / "master.png"
        render_master(browser, args.svg, master_path)
        master = Image.open(master_path).convert("RGBA")
        if master.size != (MASTER_SIZE, MASTER_SIZE):
            master = master.crop((0, 0, master.size[0], master.size[0]))
        blobs: list[tuple[int, bytes]] = []
        for sz in ICO_SIZES:
            ic = master.resize((sz, sz), Image.Resampling.LANCZOS)
            tmp = Path(td) / f"{sz}.png"
            ic.save(tmp, format="PNG", optimize=True)
            blobs.append((sz, tmp.read_bytes()))
            if args.preview_dir:
                args.preview_dir.mkdir(parents=True, exist_ok=True)
                ic.save(args.preview_dir / f"icon_{sz}.png")
        write_ico(blobs, args.out)
    print(f"已生成 {args.out}（{args.out.stat().st_size} 字节，含尺寸 {list(ICO_SIZES)}，源 {args.svg.name}）")


if __name__ == "__main__":
    main()
