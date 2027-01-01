#!/usr/bin/env python3
"""规范化 Android 启动图标几何（本地一次性工具，依赖 Pillow；CI 不运行，资产直接提交）。

问题与依据（2027-01-01 真机反馈「图标四边大量空白」）：
1. `tauri icon` 生成的 legacy `ic_launcher.png` 图标本体只占画布约 71%（四周烘进透明边），
   非 adaptive 路径下启动器再套自己的边框，视觉上缩小一圈。
2. `tauri icon` 生成的 adaptive `ic_launcher_foreground.png` 图形占 108dp 画布约 90dp，
   超出启动器 72dp 可视窗（108dp 画布中央），启用 adaptive 后边缘会被裁掉。

目标几何（对齐"传统图标 100% 显示"）：
- legacy `ic_launcher.png`：图形裁边后全出血铺满画布（48/72/96/144/192 px）。
- `ic_launcher_round.png`：同上 + 圆形蒙版（部分启动器 round 路径使用）。
- `ic_launcher_foreground.png`：108dp 画布（legacy × 2.25 = 108/162/216/324/432 px），
  图形精确缩放到中央 2/3（= 72dp 可视窗），窗口内 100% 显示，超窗部分由蒙版裁切。

注意：再次运行 `pnpm exec tauri icon <png>` 会覆盖本脚本产物，需重跑本脚本恢复。
源图形取 `src-tauri/icons/icon.png` 的不透明包围盒（上游桌面同款紫罗兰 Z 图标）。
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


def load_glyph() -> Image.Image:
    """裁掉源图标四周透明边，得到全出血图形。"""
    src = Image.open(SRC_ICON).convert("RGBA")
    bbox = src.split()[3].getbbox()
    if bbox is None:
        raise SystemExit(f"source icon has no opaque pixels: {SRC_ICON}")
    return src.crop(bbox)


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

    for dpi, legacy in DENSITIES.items():
        out = OUT_DIR / f"mipmap-{dpi}"
        out.mkdir(parents=True, exist_ok=True)

        # legacy：图形全出血铺满画布（源图形近正方，纵横比偏差 <1%，直接拉伸到正方形）
        icon = glyph.resize((legacy, legacy), Image.LANCZOS)
        icon.save(out / "ic_launcher.png")
        make_round(icon).save(out / "ic_launcher_round.png")

        # adaptive foreground：108dp 透明画布，图形缩放到中央 72dp 可视窗
        fg = round(legacy * FOREGROUND_SCALE)
        window = round(fg * VISIBLE_WINDOW)
        canvas = Image.new("RGBA", (fg, fg), (0, 0, 0, 0))
        g = glyph.resize((window, window), Image.LANCZOS)
        offset = (fg - window) // 2
        canvas.paste(g, (offset, offset), g)
        canvas.save(out / "ic_launcher_foreground.png")
        print(f"mipmap-{dpi}: legacy={legacy}px round={legacy}px foreground={fg}px(window={window}px)")


if __name__ == "__main__":
    main()
