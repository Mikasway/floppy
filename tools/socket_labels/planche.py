"""Comparison sheets: today / A / B per console, the 640x480 frame at 1x over the board at 2x.
usage: planche.py <shots dir>   (reads <dir>/{current,A,B}/<console>.png, writes <dir>/planche_<console>.png)"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

D = Path(sys.argv[1])
FONT = str(Path(__file__).resolve().parents[2] / "crates/slot-ui/assets/label.ttf")
CAPS = {  # on-screen capital height of the seated chip's name: today / A / B (measure.py)
    "gb": ("Gambatte 8.4 px", "11.4 px", "11.4 px (= A)"),
    "gba": ("mGBA 10.0 px", "14.3 px", "20.0 px"),
    "nes": ("Nestopia 5.5 px", "8.5 px", "12.8 px"),
    "snes": ("Snes9x 2005 5.8 px (deborde)", "12.4 px, 2 lignes", "16.7 px, 2 lignes"),
    "md": ("Genesis Plus GX 6.0 px (deborde)", "12.0 px, 2 lignes", "16.1 px, 2 lignes"),
    "neogeo": ("Geolith 5.0 px", "7.1 px", "16.7 px"),
    "ps1": ("PCSX 12.5 px", "14.7 px", "14.7 px (= A)"),
    "nds": ("DSperate 6.4 px", "10.0 px", "13.0 px"),
}
TITLES = ("ACTUEL", "OPTION A - meme puce, police agrandie", "OPTION B - puce agrandie, carte adaptee")
f_big, f_small = ImageFont.truetype(FONT, 22), ImageFont.truetype(FONT, 17)

for c, caps in CAPS.items():
    frames = [Image.open(D / v / f"{c}.png").convert("RGB") for v in ("current", "A", "B")]
    # The board's box: where the frames differ from the plain ground, over all three.
    box = None
    for im in frames:
        g = im.convert("L").point(lambda v: 255 if v > 40 else 0).getbbox()
        box = g if box is None else (min(box[0], g[0]), min(box[1], g[1]), max(box[2], g[2]), max(box[3], g[3]))
    zooms = [im.crop(box).resize(((box[2] - box[0]) * 2, (box[3] - box[1]) * 2), Image.NEAREST) for im in frames]
    zw, zh = zooms[0].size
    col = max(640, zw)
    sheet = Image.new("RGB", (col * 3 + 40, 70 + 480 + 20 + zh + 20), (12, 13, 16))
    d = ImageDraw.Draw(sheet)
    for i, (im, z) in enumerate(zip(frames, zooms)):
        x = 10 + i * (col + 10)
        d.text((x, 8), TITLES[i], font=f_big, fill=(235, 235, 235))
        d.text((x, 38), "capitale puce posee : " + caps[i], font=f_small, fill=(160, 200, 160))
        sheet.paste(im, (x, 70))
        sheet.paste(z, (x, 70 + 480 + 20))
    sheet.save(D / f"planche_{c}.png")
    print(D / f"planche_{c}.png")
