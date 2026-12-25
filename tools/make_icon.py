#!/usr/bin/env python3
"""Buat ikon YukiSurf programatis: kotak navy membulat, huruf Y ice-blue
dengan aksen snowflake. Menghasilkan assets/yukisurf.png (256) dan
assets/yukisurf.ico multi-ukuran (16..256)."""

import math
import os

from PIL import Image, ImageDraw

NAVY = (11, 18, 32, 255)
NAVY_LIGHT = (20, 33, 61, 255)
ICE = (127, 212, 255, 255)
WHITE = (245, 249, 255, 255)

ROOT = os.path.join(os.path.dirname(__file__), "..")
ASSETS = os.path.join(ROOT, "assets")


def draw_icon(size: int) -> Image.Image:
    # Gambar di 4x lalu perkecil untuk anti-aliasing halus.
    scale = 4
    s = size * scale
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    # Latar navy membulat dengan gradasi vertikal sederhana.
    radius = int(s * 0.22)
    for y in range(s):
        t = y / s
        color = tuple(
            int(NAVY_LIGHT[i] + (NAVY[i] - NAVY_LIGHT[i]) * t) for i in range(3)
        ) + (255,)
        d.line([(0, y), (s, y)], fill=color)
    mask = Image.new("L", (s, s), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, s - 1, s - 1], radius=radius, fill=255)
    img.putalpha(mask)
    d = ImageDraw.Draw(img)
    d.rounded_rectangle(
        [scale, scale, s - 1 - scale, s - 1 - scale],
        radius=radius,
        outline=(127, 212, 255, 110),
        width=2 * scale,
    )

    # Huruf Y tebal dari tiga garis dengan ujung membulat.
    cx = s * 0.5
    top = s * 0.24
    mid = s * 0.52
    bottom = s * 0.78
    left = s * 0.28
    right = s * 0.72
    width = int(s * 0.115)
    for x0, y0, x1, y1 in [
        (left, top, cx, mid),
        (right, top, cx, mid),
        (cx, mid, cx, bottom),
    ]:
        d.line([(x0, y0), (x1, y1)], fill=ICE, width=width)
        for x, y in [(x0, y0), (x1, y1)]:
            r = width / 2
            d.ellipse([x - r, y - r, x + r, y + r], fill=ICE)
    # Sorotan putih tipis di batang Y.
    d.line([(cx, mid), (cx, bottom)], fill=WHITE, width=int(width * 0.32))

    # Snowflake kecil di kanan atas.
    fx, fy, fr = s * 0.76, s * 0.24, s * 0.085
    fw = max(2, int(s * 0.018))
    for i in range(6):
        a = math.tau * i / 6
        dx, dy = math.cos(a), math.sin(a)
        d.line([(fx, fy), (fx + dx * fr, fy + dy * fr)], fill=WHITE, width=fw)
        bx, by = fx + dx * fr * 0.62, fy + dy * fr * 0.62
        for sign in (-1, 1):
            ba = a + sign * 0.7
            d.line(
                [(bx, by), (bx + math.cos(ba) * fr * 0.38, by + math.sin(ba) * fr * 0.38)],
                fill=WHITE,
                width=fw,
            )

    return img.resize((size, size), Image.LANCZOS)


def main() -> None:
    os.makedirs(ASSETS, exist_ok=True)
    base = draw_icon(256)
    base.save(os.path.join(ASSETS, "yukisurf.png"))
    sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    base.save(os.path.join(ASSETS, "yukisurf.ico"), sizes=sizes)
    print("assets/yukisurf.png dan assets/yukisurf.ico dibuat")


if __name__ == "__main__":
    main()
