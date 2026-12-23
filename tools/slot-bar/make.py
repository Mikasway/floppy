"""Draw the smooth slot bar: assets/slot_back.png, slot_front_{dark,light}.png and the ds_slot_* ones.

Same mouth, colours and pins as `pixel_slot` in crates/slot-ui/src/bitmaps.rs, with smooth edges
and a light plastic grain. Run from anywhere: python tools/slot-bar/make.py (needs Pillow, numpy).
"""

from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ASSETS = Path(__file__).resolve().parents[2] / "assets"
W, H, S = 720, 52, 8  # S: supersampling of the mouth's outline
SHOULDER, FLOOR = 26, 40  # where the full-width mouth ends, and the scoop under it
EDGE = (18, 17, 22)
CHECK_INK, CHECK_SHADE = (255, 210, 63), (216, 150, 0)
# Mouth: first column, column past the last. Twice PIXEL_MOUTH and PIXEL_DS_MOUTH.
MOUTHS = {"slot": (236, 484), "ds_slot": (286, 434)}
THEMES = {  # bar, highlight, trim, grain, top-to-bottom light
    "dark": ((36, 36, 41), (113, 118, 121), (77, 77, 87), 1.7, 5),
    "light": ((168, 170, 170), (201, 204, 204), (188, 190, 190), 2.6, 8),
}


def mouth(left, right):
    m = Image.new("L", (W * S, H * S))
    d = ImageDraw.Draw(m)
    d.rounded_rectangle((left * S, -20 * S, right * S - 1, SHOULDER * S), 4 * S, fill=255)
    near = left + 34
    curve = [
        (near + 34 * i / 60, SHOULDER + (FLOOR - SHOULDER) * (1 - (1 - i / 60) ** 2.2))
        for i in range(61)
    ]
    half = [(near, SHOULDER - 6), (near, SHOULDER)] + curve
    whole = half + [(left + right - x, y) for x, y in reversed(half)]
    d.polygon([(x * S, y * S) for x, y in whole], fill=255)
    m = m.resize((W, H), Image.BOX)
    # Both halves the same to the pixel, whatever the rasteriser rounds.
    a = np.asarray(m, float)
    return Image.fromarray(np.round((a + a[:, ::-1]) / 2).astype("uint8"))


def grain(strength):
    r = np.random.default_rng(7).normal(size=(H, W)) * 40 + 128
    g = Image.fromarray(r.clip(0, 255).astype("uint8")).filter(ImageFilter.GaussianBlur(0.7))
    g = np.asarray(g, float) - 128
    return (g / g.std() * strength)[..., None]


def blur(mask, radius):
    return np.asarray(mask.filter(ImageFilter.GaussianBlur(radius)), float) / 255


def front(mask, theme):
    bar, highlight, trim, strength, light = THEMES[theme]
    m, hi = np.asarray(mask, float) / 255, np.array(highlight, float)
    y = np.arange(H)[:, None, None]
    f = np.ones((H, W, 3)) * bar + grain(strength) + (0.5 - y / H) * light
    f[0], f[1:3], f[3], f[4] = EDGE, hi, (hi + trim) / 2, trim
    # A dark line round the mouth, which a seated cart does not cover, and the lit lip under it.
    ring = np.clip(blur(mask, 1.0) * 14, 0, 1)
    lip = np.clip(np.roll(ring, 2, 0) - ring, 0, 1)[..., None] * 0.85
    lip[:4] = 0
    f = f * (1 - lip) + hi * lip
    f = f * (1 - ring[..., None]) + np.array(EDGE) * ring[..., None]
    return np.dstack([f, 255 * (1 - m)])


def back(mask, left, right):
    y = np.arange(H)[:, None, None]
    wall = np.array((78, 89, 85)) * (0.55 + 0.45 * np.clip((y - 1) / 5, 0, 1))
    b = np.where(y < 8, wall, np.where(y < SHOULDER - 1, (30.0, 29, 27), (14.0, 14, 13)))
    b = np.broadcast_to(b, (H, W, 3)).copy()
    b[:2] = EDGE
    b *= 1 - np.clip((1 - blur(mask, 2.2)) * 2, 0, 1)[..., None] * 0.7
    # Pins last and unblended: they are the Finished check's exact gold.
    for x in range(left + 30, right - 30, 2):
        if (x - (left + right) // 2 + 1) % 3 == 0:  # the pixel slot's columns
            b[14:18, x : x + 2] = CHECK_INK
            b[18:20, x : x + 2] = CHECK_SHADE
    # Nothing outside the mouth: a fading bar must not show a second layer.
    return np.dstack([b, np.where(np.asarray(mask) > 0, 255.0, 0)])


def save(name, rgba):
    Image.fromarray(np.round(rgba).clip(0, 255).astype("uint8")).save(ASSETS / name, optimize=True)


for slot, (left, right) in MOUTHS.items():
    mask = mouth(left, right)
    save(f"{slot}_back.png", back(mask, left, right))
    for theme in THEMES:
        save(f"{slot}_front_{theme}.png", front(mask, theme))
