"""Presses the Floppy word into the oval of the printer's shell, in both layers.

Usage: python logo.py <folder of the source layers> <output folder>
Only the box BOX changes. The plastic under the old logo is rebuilt from its own surroundings:
the light runs across from the rim of the box, the grain comes from the shell beside it.
"""
import sys

import numpy as np
from PIL import Image, ImageDraw

SRC, OUT = sys.argv[1], sys.argv[2]
BOX = (160, 432, 278, 466)
GRAIN = (282, 432)
OVAL = (167.0, 437.0, 271.0, 461.0)
CELL = 2
K = 8
WORD = [
    "######.##......####..#####..#####..##..##",
    "######.##.....######.######.######.##..##",
    "##.....##.....##..##.##..##.##..##.######",
    "#####..##.....##..##.######.######..####.",
    "##.....##.....##..##.#####..#####....##..",
    "##.....######.######.##.....##.......##..",
    "##.....######..####..##.....##.......##..",
]

x0, y0, x1, y1 = BOX
w, h = x1 - x0, y1 - y0
art = np.asarray(Image.open(f"{SRC}/printer.png").convert("RGBA")).astype(np.float32) / 255
rgb = art[..., :3]


def blur(a, r):
    at = np.arange(-3 * r, 3 * r + 1)
    k = np.exp(-(at**2) / (2 * r * r))
    k /= k.sum()
    for axis in (0, 1):
        a = np.apply_along_axis(lambda v: np.convolve(np.pad(v, 3 * r, "edge"), k, "valid"), axis, a)
    return a


# The light of the shell: the rim of the box, smoothed, carried across it (Laplace).
soft = blur(rgb, 4)
light = soft[y0:y1, x0:x1].copy()
ring = 3
rows = np.linspace(0, 1, h)[:, None, None]
light[ring:-ring, ring:-ring] = (light[:1] * (1 - rows) + light[-1:] * rows)[ring:-ring, ring:-ring]
for _ in range(4000):
    mid = (light[:-2, 1:-1] + light[2:, 1:-1] + light[1:-1, :-2] + light[1:-1, 2:]) / 4
    light[ring:-ring, ring:-ring] = mid[ring - 1 : h - ring - 1, ring - 1 : w - ring - 1]
gx, gy = GRAIN
grain = (rgb - soft)[gy : gy + h, gx : gx + 70]
grain = np.concatenate([grain, grain[:, ::-1]], axis=1)[:, :w]
shell = light + grain


def mask(draw):
    m = Image.new("L", (w * K, h * K), 0)
    draw(ImageDraw.Draw(m))
    return m


def down(m):
    return np.asarray(m.resize((w, h), Image.BOX)).astype(np.float32) / 255


def oval(inset):
    a, b, c, d = OVAL
    box = [(a - x0 + inset) * K, (b - y0 + inset) * K, (c - x0 - inset) * K, (d - y0 - inset) * K]
    return lambda d_: d_.rounded_rectangle(box, (box[3] - box[1]) / 2, fill=255)


def word(d):
    left = round((OVAL[0] + OVAL[2]) / 2 - x0 - len(WORD[0]) * CELL / 2)
    top = round((OVAL[1] + OVAL[3]) / 2 - y0 - len(WORD) * CELL / 2)
    for r, row in enumerate(WORD):
        for c, on in enumerate(row):
            if on == "#":
                x, y = (left + c * CELL) * K, (top + r * CELL) * K
                d.rectangle((x, y, x + CELL * K - 1, y + CELL * K - 1), fill=255)


def pressed(shape, floor, dark, lit):
    """What a shape sunk in the shell does to its light, lit from the top left."""
    m = down(shape)
    away = np.roll(m, (1, 1), (0, 1))
    shade = np.clip(m - away, 0, 1)
    lip = np.clip(away - m, 0, 1)
    return -floor * m - dark * shade + lit * lip


groove = Image.fromarray(np.asarray(mask(oval(0))) - np.asarray(mask(oval(1.5))))
relief = pressed(groove, 0.12, 0.16, 0.12) + pressed(mask(word), 0.26, 0.16, 0.14)
patch = np.clip(shell * (1 + relief[..., None]), 0, 1)
patch = (patch * 255 + 0.5).astype(np.uint8)

for name in ("printer", "printer_front"):
    layer = Image.open(f"{SRC}/{name}.png")
    px = np.asarray(layer).copy()
    assert (px[y0:y1, x0:x1, 3] == 255).all()
    px[y0:y1, x0:x1, :3] = patch
    Image.fromarray(px).save(f"{OUT}/{name}.png", dpi=layer.info.get("dpi"), optimize=True)
