"""生成应用图标。

用法：

    python tools/make_icon.py

产出 `assets/icon.ico`（多尺寸，供 Windows 可执行文件嵌入）和 `assets/icon.png`（预览用）。
图标用蓝色圆角方形打底，配白色工作台卡片和金色四角星，和界面里的蓝色品牌标识保持一致。
所有形状画在 4 倍尺寸上再降采样，所以边缘自带抗锯齿，不必手工描边。
"""

from __future__ import annotations

import io
import math
import struct
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ASSETS = Path(__file__).resolve().parent.parent / "assets"

BASE = 256  # 最终基准边长
SUPERSAMPLE = 4
CANVAS = BASE * SUPERSAMPLE  # 绘制用画布

# 底色用界面主色系的蓝，左上提亮、右下压暗，保证深色任务栏和浅色标题栏上都有清晰轮廓。
BG_TOP_LEFT = (58, 146, 248)
BG_BOTTOM_RIGHT = (10, 92, 198)
BG_GLOW = (165, 218, 255)
BG_VIGNETTE = (0, 25, 75)

# 白色工作台卡片 + 暖金色四角星，金色负责点出「AI」。
TILE_WHITE = (255, 255, 255)
SPARKLE_TOP = (255, 232, 130)
SPARKLE_BOTTOM = (255, 164, 24)

# 轮廓与布局比例，全部按 256 基准尺寸书写，绘制时统一乘 SUPERSAMPLE。
SQUIRCLE_EXPONENT = 4.4
GRID_ORIGIN = 56
TILE_SIZE = 64
TILE_GAP = 16
TILE_RADIUS = 17
SPARKLE_RADIUS = 38
SPARKLE_WAIST = 0.11  # 四角星侧边的内收程度，越大越饱满

RIM_WIDTH = 6  # 4 倍画布下的内高光宽度，即最终 1.5px
SHADOW_BLUR = 8
SHADOW_OFFSET_Y = 5
SHADOW_ALPHA = 0.28


def lerp_rgb(
    a: tuple[int, int, int], b: tuple[int, int, int], t: float
) -> tuple[int, int, int]:
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def smoothstep(t: float) -> float:
    return t * t * (3 - 2 * t)


def squircle_points(size: int, exponent: float, steps: int = 720) -> list[tuple[float, float]]:
    """超椭圆（squircle）轮廓：比普通圆角矩形更接近系统图标的连续圆角。"""
    radius = size / 2
    center = radius
    points: list[tuple[float, float]] = []
    for index in range(steps):
        angle = 2 * math.pi * index / steps
        cos_a = math.cos(angle)
        sin_a = math.sin(angle)
        x = center + radius * math.copysign(abs(cos_a) ** (2 / exponent), cos_a)
        y = center + radius * math.copysign(abs(sin_a) ** (2 / exponent), sin_a)
        points.append((x, y))
    return points


def squircle_mask(size: int, exponent: float) -> Image.Image:
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).polygon(squircle_points(size, exponent), fill=255)
    return mask


def gradient_background(size: int) -> Image.Image:
    """蓝色渐变底 + 左上柔光 + 右下压暗。先在 256 尺寸上算好再放大，速度快很多。"""
    small = 256
    image = Image.new("RGB", (small, small))
    pixels = image.load()
    for y in range(small):
        for x in range(small):
            t = smoothstep((x + y) / (2 * (small - 1)))
            color = lerp_rgb(BG_TOP_LEFT, BG_BOTTOM_RIGHT, t)

            glow_distance = math.hypot(x / (small - 1) - 0.24, y / (small - 1) - 0.16) / 0.65
            if glow_distance < 1:
                glow = 0.30 * (1 - glow_distance) ** 2
                color = lerp_rgb(color, BG_GLOW, glow)

            vignette_distance = math.hypot(x / (small - 1) - 0.78, y / (small - 1) - 0.86) / 0.75
            if vignette_distance < 1:
                vignette = 0.18 * (1 - vignette_distance) ** 2
                color = lerp_rgb(color, BG_VIGNETTE, vignette)

            pixels[x, y] = color
    return image.resize((size, size), Image.Resampling.BICUBIC).convert("RGBA")


def rim_highlight(mask: Image.Image, size: int) -> Image.Image:
    """沿左上边缘加一圈很细的高光，让图标有轻微立体感而不显脏。"""
    inner = Image.new("L", (size, size), 0)
    inner.paste(
        mask.resize((size - RIM_WIDTH * 2, size - RIM_WIDTH * 2), Image.Resampling.LANCZOS),
        (RIM_WIDTH, RIM_WIDTH),
    )
    rim = ImageChops.subtract(mask, inner)

    fade = Image.new("L", (1, size))
    for y in range(size):
        t = y / max(size - 1, 1)
        fade.putpixel((0, y), int(255 * max(0.0, 0.55 - 0.65 * t)))
    rim = ImageChops.multiply(rim, fade.resize((size, size)))

    layer = Image.new("RGBA", (size, size), (255, 255, 255, 0))
    layer.putalpha(rim)
    return layer


def sparkle_points(cx: float, cy: float, radius: float, waist: float, steps: int = 32) -> list[tuple[float, float]]:
    """四个角朝上下左右的四角星，侧边用二次贝塞尔向内收，得到常见的 AI 星芒形状。"""
    tips = [
        (cx, cy - radius),
        (cx + radius, cy),
        (cx, cy + radius),
        (cx - radius, cy),
    ]
    points: list[tuple[float, float]] = []
    for index in range(4):
        start = tips[index]
        end = tips[(index + 1) % 4]
        # 控制点落在两条尖角连线的中点方向上，保证四边镜像对称。
        mid_x = (start[0] + end[0]) / 2
        mid_y = (start[1] + end[1]) / 2
        control = (
            cx + (mid_x - cx) * waist * 2,
            cy + (mid_y - cy) * waist * 2,
        )
        for step in range(steps):
            t = step / steps
            inv = 1 - t
            x = inv * inv * start[0] + 2 * inv * t * control[0] + t * t * end[0]
            y = inv * inv * start[1] + 2 * inv * t * control[1] + t * t * end[1]
            points.append((x, y))
    return points


def glyph_masks(canvas: int) -> tuple[Image.Image, Image.Image]:
    """返回（白色卡片遮罩，金色星芒遮罩），坐标都按 256 基准换算到画布。"""
    scale = canvas / BASE
    origin = GRID_ORIGIN * scale
    tile = TILE_SIZE * scale
    gap = TILE_GAP * scale
    radius = TILE_RADIUS * scale

    tiles = Image.new("L", (canvas, canvas), 0)
    draw = ImageDraw.Draw(tiles)
    positions = [
        (origin, origin),  # 左上
        (origin, origin + tile + gap),  # 左下
        (origin + tile + gap, origin + tile + gap),  # 右下
    ]
    for x, y in positions:
        draw.rounded_rectangle((x, y, x + tile, y + tile), radius=radius, fill=255)

    # 右上角留给四角星，和另外三张卡片构成 2×2 工作台。
    sparkle_cx = origin + tile + gap + tile / 2
    sparkle_cy = origin + tile / 2
    sparkle = Image.new("L", (canvas, canvas), 0)
    ImageDraw.Draw(sparkle).polygon(
        sparkle_points(
            sparkle_cx,
            sparkle_cy,
            SPARKLE_RADIUS * scale,
            SPARKLE_WAIST,
        ),
        fill=255,
    )
    return tiles, sparkle


def render(canvas: int) -> Image.Image:
    scale = canvas / BASE
    mask = squircle_mask(canvas, SQUIRCLE_EXPONENT)

    background = gradient_background(canvas)
    background = Image.alpha_composite(background, rim_highlight(mask, canvas))
    background.putalpha(mask)

    tiles_mask, sparkle_mask = glyph_masks(canvas)
    glyph_mask = ImageChops.lighter(tiles_mask, sparkle_mask)

    # 卡片和星芒共用一层很轻的投影，小尺寸下不会糊成一团。
    shadow_mask = glyph_mask.filter(ImageFilter.GaussianBlur(SHADOW_BLUR * scale))
    shadow_mask = ImageChops.offset(shadow_mask, 0, round(SHADOW_OFFSET_Y * scale))
    shadow_mask = ImageChops.multiply(shadow_mask, mask)
    shadow = Image.new("RGBA", (canvas, canvas), (0, 22, 68, 0))
    shadow.putalpha(shadow_mask.point(lambda value: int(value * SHADOW_ALPHA)))

    icon = Image.alpha_composite(background, shadow)

    tiles = Image.new("RGBA", (canvas, canvas), (*TILE_WHITE, 0))
    tiles.putalpha(tiles_mask)
    icon = Image.alpha_composite(icon, tiles)

    sparkle_gradient = Image.new("RGB", (1, canvas))
    for y in range(canvas):
        t = y / max(canvas - 1, 1)
        sparkle_gradient.putpixel((0, y), lerp_rgb(SPARKLE_TOP, SPARKLE_BOTTOM, t))
    sparkle = sparkle_gradient.resize((canvas, canvas)).convert("RGBA")
    sparkle.putalpha(sparkle_mask)
    icon = Image.alpha_composite(icon, sparkle)

    return icon.resize((BASE, BASE), Image.Resampling.LANCZOS)


def encode_dib(frame: Image.Image) -> bytes:
    """把一帧写成 32 位带 alpha 的 BMP 位图（ICO 里小尺寸用 DIB，兼容性最好）。"""
    width, height = frame.size
    pixels = frame.load()

    header = struct.pack(
        "<IiiHHIIiiII",
        40,  # BITMAPINFOHEADER 大小
        width,
        height * 2,  # 高度包含 XOR 位图和 AND 遮罩两部分
        1,  # planes
        32,  # bpp
        0,  # BI_RGB
        width * height * 4,
        0,
        0,
        0,
        0,
    )

    # XOR 位图：自下而上、BGRA 顺序。
    xor_rows: list[bytes] = []
    for y in range(height - 1, -1, -1):
        row = bytearray()
        for x in range(width):
            red, green, blue, alpha = pixels[x, y]
            row.extend((blue, green, red, alpha))
        xor_rows.append(bytes(row))

    # AND 遮罩：每像素 1 位，每行按 4 字节对齐；仅作老式透明回退。
    mask_stride = ((width + 31) // 32) * 4
    mask_rows: list[bytes] = []
    for y in range(height - 1, -1, -1):
        row = bytearray(mask_stride)
        for x in range(width):
            if pixels[x, y][3] < 128:
                row[x // 8] |= 1 << (7 - (x % 8))
        mask_rows.append(bytes(row))

    return header + b"".join(xor_rows) + b"".join(mask_rows)


def encode_png(frame: Image.Image) -> bytes:
    buffer = io.BytesIO()
    frame.save(buffer, format="PNG")
    return buffer.getvalue()


def write_ico(base: Image.Image, path: Path, sizes: list[int]) -> None:
    """写多尺寸 ICO：256 用 PNG 压缩，其余用 32 位 DIB，并显式填 planes=1。"""
    frames: list[tuple[int, bytes]] = []
    for size in sorted(sizes):
        frame = base.resize((size, size), Image.Resampling.LANCZOS)
        data = encode_png(frame) if size >= 256 else encode_dib(frame)
        frames.append((size, data))

    offset = 6 + 16 * len(frames)
    with path.open("wb") as file:
        file.write(struct.pack("<HHH", 0, 1, len(frames)))
        for size, data in frames:
            side = size if size < 256 else 0
            file.write(struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(data), offset))
            offset += len(data)
        for _, data in frames:
            file.write(data)


def main() -> None:
    ASSETS.mkdir(parents=True, exist_ok=True)
    base = render(CANVAS)
    base.save(ASSETS / "icon.png")

    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    write_ico(base, ASSETS / "icon.ico", sizes)
    print(f"已写入 {ASSETS / 'icon.ico'}（{len(sizes)} 个尺寸）与 {ASSETS / 'icon.png'}")


if __name__ == "__main__":
    main()
