#!/usr/bin/env python3
"""规范化 Android 启动图标几何（本地一次性工具，依赖 Pillow；CI 不运行，资产直接提交）。

问题与依据（2027-01-01 两轮真机反馈）：
1. 「图标四边大量空白」：`tauri icon` 生成的 legacy `ic_launcher.png` 图形只占画布约 71%
   （四周烘进透明边），非 adaptive 路径下启动器再套自己的边框，视觉上缩小一圈。
2. 「启用 adaptive 后四角白色缝隙」：adaptive 可视窗是 108dp 画布中央 72dp，启动器蒙版
   圆角比图形自身圆角（约 22%）更大，圆角缝隙露出 background 层——tauri icon 给的是
   #FFFFFF，深色壁纸下呈四角白痕。
3. `tauri icon` 的 foreground 图形占 108dp 画布约 90dp，超 72dp 可视窗，直接启用会被裁边。
4. 源图含 alpha=1 的杂散蓝像素（(0,0,254,1)），getbbox() 会被它撑大 1px，按 alpha>=10
   阈值取包围盒剔除。

目标几何（对齐"传统图标 100% 显示"）：
- legacy `ic_launcher.png`：图形裁边后全出血铺满画布（48/72/96/144/192 px）。
- `ic_launcher_round.png`：同上 + 圆形蒙版。
- `ic_launcher_foreground.png`：自扩展底——先把手绘图形放大到整块 108dp 画布作底
  （渐变方向一致，蒙版缝隙处颜色与图形边缘无缝衔接），再把设计尺寸图形（中央 72dp
  可视窗）叠上去。任何蒙版形状下都不露底色，Z 字保持设计比例。
- `values/ic_launcher_background.xml`：底色兜底改用图形均色（正常情况下前景自扩展底
  已完全覆盖，永不露底；万一启动器缩放有缝也不呈白色）。

注意：再次运行 `pnpm exec tauri icon <png>` 会覆盖本脚本产物，需重跑本脚本恢复。
源图形取 `src-tauri/icons/icon.png`（上游桌面同款紫罗兰 Z 图标）。
"""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
SRC_ICON = ROOT / "src-tauri" / "icons" / "icon.png"
OUT_DIR = ROOT / "src-tauri" / "icons" / "android"

# dpi -> legacy 画布边长（48dp 基准）；foreground = legacy × 2.25（108dp 画布）
DENSITIES = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}
FOREGROUND_SCALE = 2.25
# adaptive 可视窗占 108dp 画布的比例：108dp 画布中央 72dp 是启动器蒙版可视区
VISIBLE_WINDOW = 2 / 3
# 剔除 alpha<10 的杂散像素后再取包围盒（源图顶部有 alpha=1 的蓝色杂点）
ALPHA_THRESHOLD = 10


def load_glyph() -> Image.Image:
    """裁掉源图标透明边与杂散像素，得到全出血图形。"""
    src = Image.open(SRC_ICON).convert("RGBA")
    solid = src.split()[3].point(lambda a: 255 if a >= ALPHA_THRESHOLD else 0)
    bbox = solid.getbbox()
    if bbox is None:
        raise SystemExit(f"source icon has no opaque pixels: {SRC_ICON}")
    return src.crop(bbox)


def mean_glyph_color(glyph: Image.Image) -> str:
    """图形不像素均色，作为 adaptive background 兜底色（#RRGGBB）。"""
    r_total = g_total = b_total = n = 0
    for r, g, b, a in glyph.getdata():
        if a >= 200:
            r_total += r
            g_total += g
            b_total += b
            n += 1
    if n == 0:
        raise SystemExit("glyph has no solid pixels")
    return "#{:02X}{:02X}{:02X}".format(r_total // n, g_total // n, b_total // n)


def make_round(icon: Image.Image) -> Image.Image:
    """圆形蒙版：4x 超采样画椭圆再缩小，避免锯齿边。"""
    size = icon.size[0]
    ss = size * 4
    mask = Image.new("L", (ss, ss), 0)
    ImageDraw.Draw(mask).ellipse((0, 0, ss - 1, ss - 1), fill=255)
    mask = mask.resize((size, size), Image.LANCZOS)
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    out.paste(icon, (0, 0), mask)
    return out


def main() -> None:
    glyph = load_glyph()
    bg_color = mean_glyph_color(glyph)

    values_dir = OUT_DIR / "values"
    values_dir.mkdir(parents=True, exist_ok=True)
    (values_dir / "ic_launcher_background.xml").write_text(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
        "<resources>\n"
        f"  <!-- 兜底底色 = 图形均色（normalize-android-icons.py 生成）。"
        f"前景已自扩展覆盖全画布，正常不露底；取同色系避免任何缝隙呈白色 -->\n"
        f"  <color name=\"ic_launcher_background\">{bg_color}</color>\n"
        "</resources>\n"
    )
    print(f"background color: {bg_color}")

    for dpi, legacy in DENSITIES.items():
        out = OUT_DIR / f"mipmap-{dpi}"
        out.mkdir(parents=True, exist_ok=True)

        # legacy：图形全出血铺满画布（源图形近正方，纵横比偏差 <1%，直接拉伸到正方形）
        icon = glyph.resize((legacy, legacy), Image.LANCZOS)
        icon.save(out / "ic_launcher.png")
        make_round(icon).save(out / "ic_launcher_round.png")

        # adaptive foreground：放大图形作底（无缝自扩展）+ 设计尺寸图形居中（72dp 可视窗）
        fg = round(legacy * FOREGROUND_SCALE)
        window = round(fg * VISIBLE_WINDOW)
        canvas = Image.new("RGBA", (fg, fg), (0, 0, 0, 0))
        canvas.paste(glyph.resize((fg, fg), Image.LANCZOS), (0, 0))
        offset = (fg - window) // 2
        over = glyph.resize((window, window), Image.LANCZOS)
        canvas.paste(over, (offset, offset), over)
        canvas.save(out / "ic_launcher_foreground.png")
        print(f"mipmap-{dpi}: legacy={legacy}px round={legacy}px foreground={fg}px(window={window}px)")


if __name__ == "__main__":
    main()
