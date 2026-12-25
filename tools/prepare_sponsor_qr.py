#!/usr/bin/env python3
"""把收款码海报 / 截图处理成仓库 README 展示用的规范二维码图片。

用法：
    python tools/prepare_sponsor_qr.py <源图片> <输出 PNG> [--box x0,y0,x1,y1]

示例：
    python tools/prepare_sponsor_qr.py 微信收款码.jpg docs/sponsor_wechat.png
    python tools/prepare_sponsor_qr.py 支付宝收款码.jpg docs/sponsor_alipay.png

要求 Pillow（`pip install pillow`）。脚本会：
1. 读取任意尺寸/格式的图片（微信赞赏码 / 收钱码 / 支付宝收款码海报等），转成 RGB；
2. 自动定位画面里的二维码区域（取画面中最大的近正方形深色像素块）；
   海报背景花哨时可手动用 --box 指定裁剪框；
3. 裁出二维码，居中放进 360x360 画布，补 8% 白边静区；
4. 输出规范 PNG，供 README 直接引用。

应用本体不内嵌二维码；「关于」页只提供跳转到仓库的链接。
"""
import os
import sys
from PIL import Image

DIM = 360
QUIET = 0.08
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def load_rgb(path: str) -> Image.Image:
    img = Image.open(path)
    if img.mode in ("RGBA", "LA", "P"):
        rgba = img.convert("RGBA")
        bg = Image.new("RGBA", rgba.size, (255, 255, 255, 255))
        bg.alpha_composite(rgba)
        return bg.convert("RGB")
    return img.convert("RGB")


def find_qr_box(rgb: Image.Image) -> tuple[int, int, int, int] | None:
    """找画面里最大的近正方形深色像素块，返回 (x0, y0, x1, y1)。"""
    w, h = rgb.size
    px = rgb.load()

    def dark(x: int, y: int) -> bool:
        r, g, b = px[x, y]
        return r < 70 and g < 70 and b < 70

    col_dark = [[False] * h for _ in range(w)]
    row_count = [0] * h
    for y in range(h):
        for x in range(w):
            if dark(x, y):
                col_dark[x][y] = True
                row_count[y] += 1

    # 按行投影切出连续深色行带
    min_count = max(8, w // 100)
    bands = []
    start = None
    for y in range(h + 1):
        on = y < h and row_count[y] > min_count
        if on and start is None:
            start = y
        elif not on and start is not None:
            if y - start >= 120:
                bands.append((start, y - 1))
            start = None

    best = None
    for y0, y1 in bands:
        bh = y1 - y0 + 1
        strong = []
        for x in range(w):
            c = sum(1 for y in range(y0, y1 + 1) if col_dark[x][y])
            if c > bh * 0.25:
                strong.append(x)
        if not strong:
            continue
        x0, x1 = min(strong), max(strong)
        bw = x1 - x0 + 1
        ratio = bw / bh
        if 0.9 <= ratio <= 1.1:
            area = bw * bh
            if best is None or area > best[0]:
                best = (area, x0, y0, x1 + 1, y1 + 1)
    if best is None:
        return None
    return best[1], best[2], best[3], best[4]


def main() -> int:
    args = sys.argv[1:]
    box = None
    if "--box" in args:
        i = args.index("--box")
        try:
            box = tuple(int(v) for v in args[i + 1].split(","))
            if len(box) != 4:
                raise ValueError
        except Exception:
            print("--box 需要形如 x0,y0,x1,y1 的整数坐标")
            return 2
        del args[i : i + 2]
    if len(args) != 2:
        print(__doc__)
        return 2
    src, dst = args
    rgb = load_rgb(src)
    if box is None:
        box = find_qr_box(rgb)
        if box is None:
            print("未自动识别到二维码区域，请用 --box x0,y0,x1,y1 手动指定")
            return 1
    x0, y0, x1, y1 = box
    crop = rgb.crop((x0, y0, x1, y1))
    cw, ch = crop.size
    # 非正方形时取短边居中裁成正方形
    side = min(cw, ch)
    if cw != ch:
        crop = crop.crop(((cw - side) // 2, (ch - side) // 2, (cw - side) // 2 + side, (ch - side) // 2 + side))
    # 补白边静区后统一缩放到 DIM x DIM
    final = Image.new("RGB", (DIM, DIM), (255, 255, 255))
    inner = int(round(DIM * (1.0 - 2.0 * QUIET)))
    qr = crop.resize((inner, inner), Image.Resampling.LANCZOS)
    final.paste(qr, ((DIM - inner) // 2, (DIM - inner) // 2))
    os.makedirs(os.path.dirname(os.path.abspath(dst)), exist_ok=True)
    final.save(dst, "PNG", optimize=True)
    print(f"qr box: {x0},{y0},{x1},{y1}  ->  {dst} {final.size} {os.path.getsize(dst)} bytes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
