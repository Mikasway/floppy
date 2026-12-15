"""Paint a draw list dumped by crates/slot-ui/tests/socket_labels_shots.rs without GL.

usage: raster.py <dump dir> <out.png>
Bilinear sampling of premultiplied texels, SRC_ALPHA / ONE_MINUS_SRC_ALPHA blending, as
slot-gfx's sprite pass. Writes <out.png> at the canvas size and <out>_x2.png (nearest)."""
import math
import sys
from pathlib import Path

from PIL import Image

src = Path(sys.argv[1])
out = sys.argv[2]
lines = (src / "draws.txt").read_text().splitlines()
meta = lines[0].split()
W, H = int(float(meta[-2])), int(float(meta[-1]))
fb = Image.new("RGBA", (W, H), (0, 0, 0, 255))
cache = {}


def tex(i):
    if i not in cache:
        cache[i] = Image.open(src / f"tex_{i}.png").convert("RGBA").convert("RGBa")
    return cache[i]


def put(x, y, w, h, t, alpha=1.0, turn=0.0):
    tw, th = t.size
    cx, cy = x + w / 2, y + h / 2
    c, s = math.cos(turn), math.sin(turn)
    a, b = tw / w * c, tw / w * s
    d, e = -th / h * s, th / h * c
    data = (a, b, tw / 2 - a * cx - b * cy, d, e, th / 2 - d * cx - e * cy)
    layer = t.transform((W, H), Image.AFFINE, data, resample=Image.BILINEAR).convert("RGBA")
    if alpha < 1.0:
        layer.putalpha(layer.getchannel("A").point(lambda v: round(v * alpha)))
    fb.alpha_composite(layer)


for line in lines:
    if line.startswith("#"):
        continue
    k, *f = line.split()
    if k == "rect":
        x, y, w, h, r, g, b, a = map(float, f)
        layer = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        layer.paste((round(r * 255), round(g * 255), round(b * 255), round(a * 255)),
                    (round(x), round(y), round(x + w), round(y + h)))
        fb.alpha_composite(layer)
    elif k == "tex":
        put(*map(float, f[:4]), tex(int(f[4])), float(f[5]))
    elif k == "turned":
        put(*map(float, f[:4]), tex(int(f[4])), float(f[5]), float(f[6]))

fb = fb.convert("RGB")
fb.save(out)
fb.resize((W * 2, H * 2), Image.NEAREST).save(out.replace(".png", "_x2.png"))
print(out)
