"""Draws the boards the core picker opens a game on, past the GBA's and the Game Boy's.

    python tools/boards/make_boards.py [name ...]   (all of them when none is named)

Writes, 360 x 212 like assets/board.png, drawn at x2 and shrunk, Pillow only, from scratch:
- assets/{ps1,dc,psp}_board.png: the console's mainboard, for a disc or a UMD;
- assets/{nes,snes,md,sms,gg,neogeo,nds}_board.png: the cart's own board, its edge fingers at the
  bottom (the DS game card's: near square, centred, its contacts flush along the bottom edge; the
  NES's: 312 x 352, at its cart's own upright shape);
- assets/{ps1,dc,psp,nes,snes,md,sms,gg,neogeo,nds}_interior.png: what the board lies in, shown round it as the
  GBA's back shell is: the console's open housing for a disc or a UMD, the cart's back shell
  (neutral grey, slot blends the cart's colour into it) for a cart.

Places stay as the GBA board has them, because slot draws over them (but for the NES, Super
Nintendo, Mega Drive and Neo Geo boards, small in their shells: see *_ROM and *_SOCKET(S) below,
board::console_rom and board::console_seats in slot-ui):
- the title chip at x 61..132, y 48..138 (board::ROM_*): dark, the game's name is inked on it;
- the core sockets at y 89..135: one emulator between x 203..267, two at 149..213 and 257..321.
"""

import math
import random
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[2]
FONT = ROOT / "crates/slot-ui/assets/label.ttf"
W, H = 360, 212
S = 2

ROM = (61, 48, 132, 138)
SOCKET = (196, 82, 274, 142)
SOCKETS = (142, 82, 328, 142)


# FLOPPY in the mark's letters, square for square (web/src/components/ui/Wordmark.vue).
MARK = (
    "######.##......####..#####..#####..##..##",
    "######.##.....######.######.######.##..##",
    "##.....##.....##..##.##..##.##..##.######",
    "#####..##.....##..##.######.######..####.",
    "##.....##.....##..##.#####..#####....##..",
    "##.....######.######.##.....##.......##..",
    "##.....######..####..##.....##.......##..",
)


def mark(d, x, y, square, fill):
    """The mark from x, standing on y, each of its squares `square` wide."""
    for r, line in enumerate(MARK):
        for c, cell in enumerate(line):
            if cell == "#":
                x0, y0 = (x + c * square) * S, (y + (r - len(MARK)) * square) * S
                d.rectangle((round(x0), round(y0), round(x0 + square * S) - 1, round(y0 + square * S) - 1),
                            fill=fill)


def sc(box):
    return tuple(int(round(v * S)) for v in box)


class Board:
    def __init__(self, seed, base, dark, trace, silk, size=(W, H)):
        self.rng = random.Random(seed)
        self.size = size
        self.im = Image.new("RGBA", (size[0] * S, size[1] * S), (0, 0, 0, 0))
        self.d = ImageDraw.Draw(self.im)
        self.base, self.dark, self.trace, self.silk = base, dark, trace, silk
        self.keep = [ROM, SOCKET]

    def free(self, box, pad=2):
        x0, y0, x1, y1 = box
        for k in self.keep:
            if x0 < k[2] + pad and x1 > k[0] - pad and y0 < k[3] + pad and y1 > k[1] - pad:
                return False
        return True

    # The board itself: its outline, a mottled solder mask, mounting holes.
    def outline(self, shape):
        mask = Image.new("L", self.im.size, 0)
        md = ImageDraw.Draw(mask)
        shape(md)
        fill = Image.new("RGBA", self.im.size, self.base + (255,))
        noise = Image.effect_noise(self.im.size, 40).filter(ImageFilter.GaussianBlur(5))
        blot = Image.new("RGBA", self.im.size, self.dark + (255,))
        fill = Image.composite(blot, fill, noise.point(lambda v: min(255, max(0, v - 112) * 3)))
        grain = Image.effect_noise(self.im.size, 18).point(lambda v: abs(v - 128))
        speck = Image.new("RGBA", self.im.size, (0, 0, 0, 255))
        fill = Image.composite(speck, fill, grain.point(lambda v: min(60, v)))
        self.im.paste(fill, (0, 0), mask)
        edge = mask.filter(ImageFilter.FIND_EDGES).filter(ImageFilter.MaxFilter(3))
        rim = Image.new("RGBA", self.im.size, tuple(max(0, c - 25) for c in self.dark) + (255,))
        self.im.paste(rim, (0, 0), Image.composite(edge, Image.new("L", self.im.size, 0), mask))
        self.mask = mask

    def hole(self, x, y, r=4):
        d = self.d
        d.ellipse(sc((x - r - 2, y - r - 2, x + r + 2, y + r + 2)), fill=(205, 170, 80, 255))
        d.ellipse(sc((x - r, y - r, x + r, y + r)), fill=(0, 0, 0, 0))

    # Copper under the mask: slightly lighter runs, with a via at each end.
    def run(self, pts, width=1.2, via=True):
        p = [(x * S, y * S) for x, y in pts]
        self.d.line(p, fill=self.trace + (255,), width=int(width * S), joint="curve")
        if via:
            for x, y in (pts[0], pts[-1]):
                self.via(x, y)

    def via(self, x, y, r=1.6):
        self.d.ellipse(sc((x - r, y - r, x + r, y + r)), fill=(214, 180, 86, 255))
        self.d.ellipse(sc((x - 0.6, y - 0.6, x + 0.6, y + 0.6)), fill=(60, 50, 30, 255))

    def bus(self, x0, y0, x1, y1, n, gap=3.0, horizontal=True):
        for i in range(n):
            o = i * gap
            if horizontal:
                mid = (x0 + x1) / 2 + o * 0.6
                self.run([(x0, y0 + o), (mid, y0 + o), (mid + (y1 - y0), y1 + o), (x1, y1 + o)], 1.0, False)
            else:
                mid = (y0 + y1) / 2 + o * 0.6
                self.run([(x0 + o, y0), (x0 + o, mid), (x1 + o, mid + (x1 - x0)), (x1 + o, y1)], 1.0, False)

    def text(self, x, y, s, size, fill=None, anchor="la"):
        f = ImageFont.truetype(str(FONT), int(size * S))
        self.d.text((x * S, y * S), s, font=f, fill=(fill or self.silk) + (255,), anchor=anchor)

    def silk_box(self, box, label=None):
        x0, y0, x1, y1 = box
        self.d.rectangle(sc(box), outline=self.silk + (255,), width=S // 2 or 1)
        if label:
            self.text(x0, y0 - 6, label, 5)

    # Parts.
    def qfp(self, box, body=(22, 24, 30), pins=True, dot=True):
        x0, y0, x1, y1 = box
        if pins:
            pin = (196, 196, 190, 255)
            n_h = int((x1 - x0 - 6) / 2.2)
            n_v = int((y1 - y0 - 6) / 2.2)
            for i in range(n_h):
                x = x0 + 3 + i * (x1 - x0 - 6) / max(1, n_h - 1)
                self.d.rectangle(sc((x - 0.5, y0 - 3, x + 0.5, y0)), fill=pin)
                self.d.rectangle(sc((x - 0.5, y1, x + 0.5, y1 + 3)), fill=pin)
            for i in range(n_v):
                y = y0 + 3 + i * (y1 - y0 - 6) / max(1, n_v - 1)
                self.d.rectangle(sc((x0 - 3, y - 0.5, x0, y + 0.5)), fill=pin)
                self.d.rectangle(sc((x1, y - 0.5, x1 + 3, y + 0.5)), fill=pin)
        self.d.rectangle(sc((x0 + 1, y0 + 1, x1 + 1, y1 + 1)), fill=(0, 0, 0, 120))
        self.d.rectangle(sc(box), fill=body + (255,))
        hi = tuple(min(255, c + 22) for c in body) + (255,)
        self.d.line(sc((x0, y0, x1, y0)), fill=hi, width=S)
        self.d.line(sc((x0, y0, x0, y1)), fill=hi, width=S)
        if dot:
            self.d.ellipse(sc((x0 + 3, y1 - 6, x0 + 5.5, y1 - 3.5)), fill=tuple(c + 12 for c in body) + (255,))

    def tsop(self, box, body=(26, 26, 30)):
        x0, y0, x1, y1 = box
        pin = (196, 196, 190, 255)
        n = int((x1 - x0 - 4) / 2.0)
        for i in range(n):
            x = x0 + 2 + i * (x1 - x0 - 4) / max(1, n - 1)
            self.d.rectangle(sc((x - 0.45, y0 - 2.5, x + 0.45, y0)), fill=pin)
            self.d.rectangle(sc((x - 0.45, y1, x + 0.45, y1 + 2.5)), fill=pin)
        self.qfp(box, body, pins=False)

    def bga(self, box, body=(34, 36, 40), die=None):
        x0, y0, x1, y1 = box
        self.d.rectangle(sc((x0 - 1.5, y0 - 1.5, x1 + 1.5, y1 + 1.5)), fill=(40, 70, 60, 255))
        self.qfp(box, body, pins=False)
        if die:
            dx0, dy0 = x0 + (x1 - x0) * 0.22, y0 + (y1 - y0) * 0.22
            dx1, dy1 = x1 - (x1 - x0) * 0.22, y1 - (y1 - y0) * 0.22
            self.d.rectangle(sc((dx0, dy0, dx1, dy1)), fill=die + (255,))
            self.d.line(sc((dx0, dy0, dx1, dy0)), fill=tuple(min(255, c + 40) for c in die) + (255,), width=S)

    def smd(self, x, y, vertical=False, kind=None):
        kind = kind or self.rng.choice(["r", "c", "c"])
        body = (24, 24, 24) if kind == "r" else (172, 140, 96)
        w, h = (2.2, 4.4) if vertical else (4.4, 2.2)
        box = (x, y, x + w, y + h)
        if not self.free(box, 1):
            return
        self.d.rectangle(sc(box), fill=body + (255,))
        cap = (208, 208, 204, 255)
        if vertical:
            self.d.rectangle(sc((x, y, x + w, y + 1)), fill=cap)
            self.d.rectangle(sc((x, y + h - 1, x + w, y + h)), fill=cap)
        else:
            self.d.rectangle(sc((x, y, x + 1, y + h)), fill=cap)
            self.d.rectangle(sc((x + w - 1, y, x + w, y + h)), fill=cap)

    def sprinkle(self, box, n):
        x0, y0, x1, y1 = box
        for _ in range(n):
            self.smd(self.rng.uniform(x0, x1), self.rng.uniform(y0, y1), self.rng.random() < 0.4)

    def can(self, x, y, r, body=(28, 46, 110)):
        self.d.ellipse(sc((x - r + 1, y - r + 1, x + r + 1, y + r + 1)), fill=(0, 0, 0, 110))
        self.d.ellipse(sc((x - r, y - r, x + r, y + r)), fill=body + (255,))
        self.d.ellipse(sc((x - r * 0.72, y - r * 0.72, x + r * 0.72, y + r * 0.72)), fill=(176, 178, 184, 255))
        self.d.line(sc((x - r * 0.5, y, x + r * 0.5, y)), fill=(120, 122, 128, 255), width=S)
        self.d.line(sc((x, y - r * 0.5, x, y + r * 0.5)), fill=(120, 122, 128, 255), width=S)
        self.d.pieslice(sc((x - r, y - r, x + r, y + r)), 110, 160, fill=(200, 200, 205, 255))

    def crystal(self, x, y, w=12, h=5):
        self.d.rounded_rectangle(sc((x, y, x + w, y + h)), radius=h * S / 2, fill=(196, 198, 202, 255),
                                 outline=(120, 122, 126, 255), width=1)
        self.d.line(sc((x + 2, y + 1.2, x + w - 2, y + 1.2)), fill=(236, 236, 240, 255), width=1)

    def header(self, box, pins, body=(18, 18, 20)):
        x0, y0, x1, y1 = box
        self.d.rectangle(sc((x0 + 1, y0 + 1, x1 + 1, y1 + 1)), fill=(0, 0, 0, 120))
        self.d.rectangle(sc(box), fill=body + (255,))
        for i in range(pins):
            x = x0 + 3 + i * (x1 - x0 - 6) / max(1, pins - 1)
            self.d.rectangle(sc((x - 1, (y0 + y1) / 2 - 1, x + 1, (y0 + y1) / 2 + 1)), fill=(220, 190, 90, 255))

    def shield(self, box, label=None):
        x0, y0, x1, y1 = box
        self.d.rectangle(sc((x0 + 1.5, y0 + 1.5, x1 + 1.5, y1 + 1.5)), fill=(0, 0, 0, 120))
        self.d.rectangle(sc(box), fill=(178, 182, 188, 255), outline=(124, 128, 134, 255), width=S)
        self.d.line(sc((x0 + 1, y0 + 1, x1 - 1, y0 + 1)), fill=(226, 228, 232, 255), width=S)
        for yy in range(int(y0 + 5), int(y1 - 3), 5):
            for xx in range(int(x0 + 5), int(x1 - 3), 5):
                self.d.ellipse(sc((xx - 0.7, yy - 0.7, xx + 0.7, yy + 0.7)), fill=(140, 144, 150, 255))
        if label:
            self.text((x0 + x1) / 2, (y0 + y1) / 2, label, 6, (90, 94, 100), "mm")

    def zif(self, box, vertical=False):
        x0, y0, x1, y1 = box
        self.d.rectangle(sc((x0 + 1, y0 + 1, x1 + 1, y1 + 1)), fill=(0, 0, 0, 110))
        self.d.rectangle(sc(box), fill=(226, 214, 186, 255), outline=(170, 156, 126, 255), width=1)
        if vertical:
            self.d.rectangle(sc((x0 + 2, y0 + 2, x0 + 4, y1 - 2)), fill=(60, 52, 40, 255))
        else:
            self.d.rectangle(sc((x0 + 2, y0 + 2, x1 - 2, y0 + 4)), fill=(60, 52, 40, 255))

    def finish(self, path):
        self.im.putalpha(Image.composite(self.im.getchannel("A"), Image.new("L", self.im.size, 0), self.mask))
        out = self.im.resize(self.size, Image.LANCZOS)
        out.save(path)
        print(path)


def dated(b, x, y):
    """The year and the mark, on one line."""
    b.text(x, y, "2026", 11, anchor="ls")
    mark(b.d, x + 32, y, 1.5, b.silk + (255,))


def silk_logo(b):
    # As the GBA board has it, bottom right of the title chip.
    dated(b, 184, 160)


# What the board sits in, drawn under it as gba_interior.png is under the GBA's: a cart's back
# shell, or the console's own housing.

def erode(mask, px):
    for _ in range(int(px * S / 2)):
        mask = mask.filter(ImageFilter.MinFilter(5))
    return mask


def shade(rgb, by):
    return tuple(max(0, min(255, c + by)) for c in rgb) + (255,)


def housing(path, outer, base, board_shape, wall=9, inner=None, bosses=(), ridges=(), extra=None,
            trim=None, out=(W, H), boss_r=7):
    """The housing: its outline, a raised wall all round, the floor inside, the board's shadow on
    it, screw bosses (they show through the board's holes) and grip ridges on the wall."""
    size = (out[0] * S, out[1] * S)
    om = Image.new("L", size, 0)
    outer(ImageDraw.Draw(om))
    if inner:
        im_ = Image.new("L", size, 0)
        inner(ImageDraw.Draw(im_))
    else:
        im_ = erode(om, wall)
    im = Image.new("RGBA", size, (0, 0, 0, 0))
    noise = Image.effect_noise(size, 10).filter(ImageFilter.GaussianBlur(1))
    lit = Image.new("RGBA", size, shade(base, 18))
    lit2 = Image.new("RGBA", size, shade(base, 10))
    im.paste(Image.composite(lit, lit2, noise.point(lambda v: 255 if v > 128 else 0)), (0, 0), om)
    if trim:
        # A rim of its own colour, the body's metal or trim, round a floor of the body's.
        im.paste(Image.new("RGBA", size, trim + (255,)), (0, 0), om)
    floor = Image.new("RGBA", size, shade(base, -8))
    im.paste(floor, (0, 0), im_)

    # The wall's lip catches the light, its inner face falls into shadow.
    lip = om.filter(ImageFilter.FIND_EDGES).filter(ImageFilter.MaxFilter(3))
    im.paste(Image.new("RGBA", size, shade(base, -46)), (0, 0), Image.composite(lip, Image.new("L", size, 0), om))
    inner_edge = im_.filter(ImageFilter.FIND_EDGES).filter(ImageFilter.MaxFilter(5))
    im.paste(Image.new("RGBA", size, shade(base, -28)), (0, 0), Image.composite(inner_edge, Image.new("L", size, 0), im_))
    glow = ImageChops.subtract(erode(om, 1.5), erode(om, 3))
    im.paste(Image.new("RGBA", size, shade(trim or base, 34)), (0, 0), glow)

    d = ImageDraw.Draw(im)
    for x0, y0, x1, y1 in ridges:
        d.line(sc((x0, y0, x1, y1)), fill=shade(base, -36), width=S)
        d.line(sc((x0, y0 + 1, x1, y1 + 1)), fill=shade(base, 30), width=S // 2 or 1)
    k = boss_r / 7
    for x, y in bosses:
        d.ellipse(sc((x - 7 * k, y - 7 * k, x + 8 * k, y + 8 * k)), fill=shade(base, -40))
        d.ellipse(sc((x - 7 * k, y - 7 * k, x + 7 * k, y + 7 * k)), fill=shade(base, 22))
        d.ellipse(sc((x - 4.5 * k, y - 4.5 * k, x + 4.5 * k, y + 4.5 * k)), fill=shade(base, -6))
        d.ellipse(sc((x - 2.2 * k, y - 2.2 * k, x + 2.2 * k, y + 2.2 * k)), fill=shade(base, -80))
    if extra:
        extra(d, base)

    # The board's shadow, down and to the right of where it lies.
    bm = Image.new("L", size, 0)
    board_shape(ImageDraw.Draw(bm))
    bm = ImageChops.offset(bm, int(2 * S), int(3 * S)).filter(ImageFilter.GaussianBlur(3 * S))
    dark = Image.new("RGBA", size, shade(base, -70))
    shadow = Image.composite(bm.point(lambda v: v * 3 // 4), Image.new("L", size, 0), om)
    im.paste(dark, (0, 0), shadow)

    im.putalpha(om)
    im.resize(out, Image.LANCZOS).save(path)
    print(path)


# A cart's back shell is drawn in neutral grey: slot blends the cart's own colour into it as it
# does a GBA's, so a black Mega Drive cart opens on black plastic and a grey NES cart on grey.
NEUTRAL = (128, 128, 128)


def ps1():
    # As the PlayStation opens: the grey bottom tray, the power supply's brown board down the left,
    # the PU-18 mainboard over the rest: bright green, the two grey pad and memory card connectors
    # and the black block of the switches along the front (the top here), the back's AV and
    # parallel ports below it.
    b = Board(1994, (44, 138, 62), (30, 112, 46), (66, 164, 82), (236, 240, 232))

    def shape(md):
        md.rounded_rectangle(sc((56, 14, 352, 192)), radius=3 * S, fill=255)

    b.outline(shape)

    def hatched(x, y):
        # The real board's screw pads: a hatched square round the hole.
        for i in range(-9, 10, 3):
            b.d.line(sc((x - 9, y + i, x + i, y - 9)), fill=(150, 196, 150, 255), width=1)
            b.d.line(sc((x - i, y + 9, x + 9, y - i)), fill=(150, 196, 150, 255), width=1)
        b.hole(x, y, 3.5)

    holes = ((66, 182), (342, 182), (140, 40))

    # Copper first, parts on top.
    b.bus(132, 60, 142, 72, 6)
    b.bus(132, 120, 196, 132, 5)
    b.bus(186, 60, 204, 56, 4)
    b.bus(276, 70, 284, 96, 4, horizontal=False)
    for y in range(100, 140, 6):
        b.run([(276, y), (282, y), (286, y + 4)])
    for x in range(150, 190, 6):
        b.run([(x, 100), (x, 140), (x + 4, 146)], 1.0)
    b.run([(70, 150), (120, 150), (128, 158)])
    b.run([(290, 150), (330, 150), (336, 156)])

    # The front edge: the two grey pad and memory card connectors, the switches' black block.
    for x0 in (66, 162):
        b.d.rectangle(sc((x0 + 1, 15, x0 + 63, 37)), fill=(0, 0, 0, 90))
        b.d.rectangle(sc((x0, 14, x0 + 62, 36)), fill=(176, 178, 182, 255), outline=(120, 122, 128, 255), width=S)
        b.d.rectangle(sc((x0 + 18, 14, x0 + 44, 30)), fill=(150, 152, 158, 255))
        b.d.rectangle(sc((x0 + 28, 18, x0 + 34, 30)), fill=(60, 60, 66, 255))
        for hx in (x0 + 7, x0 + 55):
            b.d.ellipse(sc((hx - 3, 26, hx + 3, 32)), fill=(110, 112, 118, 255))
    b.text(68, 44, "CN502", 4.5)
    b.d.rectangle(sc((251, 15, 349, 39)), fill=(0, 0, 0, 90))
    b.d.rectangle(sc((250, 14, 348, 38)), fill=(22, 22, 24, 255))
    for x0 in (254, 286, 318):
        b.d.rectangle(sc((x0, 18, x0 + 26, 32)), fill=(40, 40, 44, 255), outline=(70, 70, 76, 255), width=1)
        b.d.rectangle(sc((x0 + 10, 30, x0 + 16, 38)), fill=(190, 192, 196, 255))
    b.d.rectangle(sc((236, 18, 246, 30)), fill=(236, 236, 232, 255))
    b.d.rectangle(sc((239, 20, 243, 25)), fill=(120, 120, 120, 255))

    # The title chip: the CPU, the biggest QFP.
    b.qfp(ROM, (22, 24, 28))
    b.text(ROM[0], ROM[1] - 7, "IC103", 4.5)

    # The GPU and the RAMs beside it, the sound and CD chips, four RAMs in a block.
    b.qfp((144, 54, 186, 94), (24, 26, 30))
    b.text(150, 72, "CXD8561Q", 4, (150, 154, 160))
    b.text(144, 98, "IC203", 4.5)
    b.tsop((204, 46, 238, 72))
    b.tsop((244, 46, 276, 72))
    b.text(204, 78, "IC201  IC202", 4.5)
    for x0, y0 in ((286, 50), (318, 50), (286, 92), (318, 92)):
        b.tsop((x0, y0, x0 + 26, y0 + 34))
    b.text(286, 132, "IC106  IC107", 4.5)
    b.qfp((290, 142, 326, 176), (26, 26, 30))
    b.text(296, 158, "CXD2545Q", 3.5, (150, 154, 160))
    b.text(290, 180, "IC701", 4.5)
    b.crystal(70, 158)

    # The silver electrolytic caps by the front, and the rest dotted about.
    for x in (150, 162, 174, 186):
        b.can(x, 46, 5, (196, 198, 204))
    for x, y, r in ((76, 140, 3), (136, 168, 5), (190, 176, 4), (282, 176, 4), (338, 140, 4)):
        b.can(x, y, r, (40, 40, 46))
    b.d.rectangle(sc((62, 172, 70, 190)), fill=(236, 236, 232, 255))
    b.text(72, 190, "CN602", 4.5, anchor="ls")
    b.zif((100, 182, 132, 190))
    b.zif((236, 182, 276, 190))
    b.text(236, 180, "CN702", 4.5, anchor="ls")

    # The silk: the board's number, PU-18, the ruler and the letters down the edge.
    b.text(84, 158, "1-664-537-52", 8, anchor="ls")
    b.text(96, 172, "PU-18", 9, anchor="ls")
    b.text(140, 190, "0 1 2 3 4 5 6 7 8 9", 5, anchor="ls")
    for i, c in enumerate("ABCDEFGH"):
        b.text(348, 182 - i * 9, c, 5, anchor="rs")
    b.d.ellipse(sc((178, 104, 190, 116)), outline=(236, 240, 232, 255), width=S // 2 or 1)
    b.text(184, 110, "A", 6, anchor="mm")

    b.sprinkle((62, 40, 100, 46), 4)
    b.sprinkle((196, 84, 284, 98), 6)
    b.sprinkle((140, 104, 196, 140), 10)
    b.sprinkle((196, 164, 290, 180), 8)
    for x, y in holes:
        hatched(x, y)
    silk_logo(b)
    b.finish(ROOT / "assets/ps1_board.png")

    def outer(md):
        md.rounded_rectangle(sc((1, 1, 359, 211)), radius=14 * S, fill=255)

    def inner(md):
        md.rounded_rectangle(sc((7, 7, 353, 200)), radius=9 * S, fill=255)

    def parts(d, base):
        # The front, above the board: each player's white shutter over its connector.
        for x0 in (66, 162):
            d.rectangle(sc((x0 + 4, 2, x0 + 58, 12)), fill=(226, 226, 222, 255), outline=(150, 150, 146, 255), width=S)
            d.rectangle(sc((x0 + 10, 5, x0 + 52, 9)), fill=(70, 70, 74, 255))

        # The back, below the board: AV out and the three jacks, the parallel port.
        d.rectangle(sc((120, 192, 190, 210)), fill=(150, 152, 156, 255), outline=(96, 98, 104, 255), width=S)
        d.rectangle(sc((126, 197, 156, 205)), fill=(30, 30, 34, 255))
        for i, c in enumerate(((214, 190, 60), (230, 230, 226), (200, 50, 46))):
            x = 166 + i * 8
            d.ellipse(sc((x - 3, 198, x + 3, 204)), fill=c + (255,))
        d.rectangle(sc((220, 192, 300, 210)), fill=(26, 26, 30, 255))
        d.rectangle(sc((226, 197, 294, 205)), fill=(60, 60, 66, 255))
        for x in range(229, 292, 4):
            d.rectangle(sc((x, 199, x + 1.5, 203)), fill=(200, 170, 80, 255))

        # The power supply: a brown board down the left, its big parts seen from above.
        d.rounded_rectangle(sc((9, 12, 52, 194)), radius=2 * S, fill=(150, 98, 46, 255))
        d.rectangle(sc((9, 12, 52, 194)), outline=(110, 70, 30, 255), width=S)
        d.ellipse(sc((14, 18, 46, 50)), fill=(30, 30, 34, 255))
        d.ellipse(sc((19, 23, 41, 45)), fill=(176, 178, 184, 255))
        d.line(sc((23, 34, 37, 34)), fill=(120, 122, 128, 255), width=S)
        d.line(sc((30, 27, 30, 41)), fill=(120, 122, 128, 255), width=S)
        d.ellipse(sc((24, 54, 44, 68)), fill=(220, 150, 110, 255), outline=(150, 90, 60, 255), width=S)
        d.ellipse(sc((29, 57, 39, 65)), fill=(190, 120, 80, 255))
        d.rectangle(sc((13, 72, 48, 104)), fill=(26, 26, 30, 255))
        d.rectangle(sc((17, 76, 44, 100)), fill=(40, 40, 46, 255))
        for y in range(80, 98, 3):
            d.line(sc((18, y, 43, y)), fill=(200, 126, 60, 255), width=S // 2 or 1)
        for x, y, r, c in ((20, 116, 6, (30, 30, 34)), (38, 114, 6, (30, 30, 34)),
                           (22, 132, 4, (36, 60, 140)), (40, 160, 4, (36, 60, 140)),
                           (18, 172, 3, (30, 30, 34))):
            d.ellipse(sc((x - r, y - r, x + r, y + r)), fill=c + (255,))
            d.ellipse(sc((x - r * 0.6, y - r * 0.6, x + r * 0.6, y + r * 0.6)), fill=(170, 172, 178, 255))
        d.rectangle(sc((28, 138, 46, 156)), fill=(236, 236, 232, 255), outline=(160, 160, 156, 255), width=S)
        d.rectangle(sc((33, 143, 41, 151)), fill=(250, 250, 248, 255))
        for x, y in ((14, 150), (16, 182), (30, 178), (44, 180)):
            d.rectangle(sc((x, y, x + 7, y + 2.5)), fill=(214, 196, 150, 255))
            d.line(sc((x + 2, y, x + 2, y + 2.5)), fill=(150, 60, 40, 255), width=1)
        d.ellipse(sc((38, 186, 44, 192)), fill=(40, 200, 90, 255))
        d.rectangle(sc((48, 120, 58, 134)), fill=(236, 232, 220, 255))

    housing(ROOT / "assets/ps1_interior.png", outer, (186, 186, 184), shape, inner=inner,
            bosses=holes, extra=parts)


def dc():
    # As the Dreamcast opens: the white bottom shell, its green mainboard, the four orange ringed
    # controller ports along the front (the top here), the power supply down the left, the modem's
    # and the AV connectors at the back.
    b = Board(1998, (36, 112, 84), (24, 88, 66), (60, 140, 108), (236, 240, 236))

    def shape(md):
        md.rounded_rectangle(sc((56, 26, 352, 192)), radius=4 * S, fill=255)

    b.outline(shape)
    holes = ((66, 182), (342, 182), (342, 38))
    for x, y in holes:
        b.hole(x, y, 3.5)

    b.bus(132, 58, 146, 72, 6)
    b.bus(132, 120, 196, 132, 5)
    b.bus(190, 60, 206, 56, 4)
    b.bus(276, 70, 284, 96, 4, horizontal=False)
    for x in range(150, 190, 6):
        b.run([(x, 100), (x, 140), (x + 4, 146)], 1.0)
    b.run([(70, 150), (120, 150), (128, 158)])

    # The title chip: the CPU. The graphics chip under its heat spreader, the memories, the sound.
    b.qfp(ROM, (22, 24, 28))
    b.bga((146, 48, 190, 92), (34, 36, 40), die=(150, 154, 160))
    b.tsop((206, 46, 238, 72))
    b.tsop((244, 46, 276, 72))
    for x0, y0 in ((286, 50), (318, 50), (286, 92), (318, 92)):
        b.tsop((x0, y0, x0 + 24, y0 + 34))
    b.qfp((290, 142, 326, 176), (26, 26, 30))
    b.crystal(70, 158)
    for x, y, r in ((76, 144, 3), (136, 168, 5), (190, 176, 4), (282, 176, 4)):
        b.can(x, y, r, (40, 40, 46))
    b.zif((100, 182, 132, 190))
    b.zif((236, 182, 276, 190))
    b.text(84, 172, "VA1", 9, anchor="ls")
    b.sprinkle((196, 84, 284, 98), 6)
    b.sprinkle((140, 104, 196, 140), 10)
    b.sprinkle((196, 164, 290, 180), 8)
    silk_logo(b)
    b.finish(ROOT / "assets/dc_board.png")

    def outer(md):
        md.rounded_rectangle(sc((1, 1, 359, 211)), radius=18 * S, fill=255)

    def inner(md):
        md.rounded_rectangle(sc((7, 24, 353, 200)), radius=12 * S, fill=255)

    def parts(d, base):
        for x0 in (66, 138, 210, 282):
            d.rounded_rectangle(sc((x0, 4, x0 + 50, 22)), radius=6 * S, fill=(120, 122, 126, 255))
            d.rounded_rectangle(sc((x0 + 5, 7, x0 + 45, 19)), radius=4 * S, fill=(30, 30, 34, 255))
            for i in range(5):
                x = x0 + 13 + i * 6
                d.rectangle(sc((x - 1, 11, x + 1, 15)), fill=(200, 170, 80, 255))
        d.rectangle(sc((92, 194, 176, 209)), fill=(110, 112, 118, 255), outline=(80, 82, 88, 255), width=S)
        d.rectangle(sc((220, 194, 262, 209)), fill=(26, 26, 30, 255))
        d.rectangle(sc((276, 194, 312, 209)), fill=(26, 26, 30, 255))
        d.rounded_rectangle(sc((11, 30, 52, 194)), radius=2 * S, fill=(196, 170, 104, 255),
                            outline=(140, 116, 60, 255), width=S)
        d.ellipse(sc((15, 36, 47, 68)), fill=(30, 30, 34, 255))
        d.ellipse(sc((20, 41, 42, 63)), fill=(176, 178, 184, 255))
        d.rectangle(sc((15, 78, 48, 112)), fill=(214, 178, 70, 255), outline=(120, 96, 30, 255), width=S)
        d.rectangle(sc((20, 122, 43, 158)), fill=(170, 172, 178, 255))
        for x in range(23, 43, 4):
            d.line(sc((x, 122, x, 158)), fill=(110, 112, 118, 255), width=S)
        for x, y, r in ((20, 172, 5), (36, 174, 6), (24, 186, 4)):
            d.ellipse(sc((x - r, y - r, x + r, y + r)), fill=(36, 60, 140, 255))
            d.ellipse(sc((x - r * 0.6, y - r * 0.6, x + r * 0.6, y + r * 0.6)), fill=(170, 172, 178, 255))

    housing(ROOT / "assets/dc_interior.png", outer, (222, 222, 218), shape, inner=inner,
            bosses=holes, extra=parts)


def psp():
    # As the PSP opens from the back: the silver-rimmed body, flat along the top and bottom, its
    # ends bowed; the teal mainboard over the left and across the top, the UMD drive below it,
    # the black frame of the buttons down the right.
    b = Board(2004, (58, 124, 128), (40, 100, 106), (76, 146, 150), (226, 236, 236))

    def shape(md):
        md.rounded_rectangle(sc((16, 34, 284, 150)), radius=4 * S, fill=255)
        md.rounded_rectangle(sc((16, 34, 306, 74)), radius=4 * S, fill=255)
        md.rounded_rectangle(sc((16, 34, 150, 180)), radius=4 * S, fill=255)

    b.outline(shape)
    holes = ((26, 44), (296, 44), (26, 170))
    for x, y in holes:
        b.hole(x, y, 3.5)

    b.bus(132, 66, 146, 52, 4)
    b.bus(132, 118, 196, 126, 5)
    b.bus(40, 100, 56, 140, 5, horizontal=False)
    b.run([(30, 60), (30, 90), (40, 100)])
    b.run([(150, 140), (180, 140), (186, 146)])
    for x in range(204, 270, 8):
        b.run([(x, 76), (x, 80)], 1.0)

    # The title chip: the system chip, a BGA with no legs.
    b.bga(ROM, (30, 32, 36))
    b.text(ROM[0], ROM[1] - 8, "IC1001", 5)

    # Memory beside it, the shield over the radio, the gold pads and the flex connectors.
    b.bga((144, 86, 184, 120), (36, 38, 42))
    b.text(144, 78, "IC2001", 5)
    b.shield((204, 38, 258, 72), "WLAN")
    b.zif((140, 44, 196, 52))
    b.text(140, 40, "CN4001", 5, anchor="ls")
    b.zif((264, 50, 300, 58))
    for x, y in ((100, 40), (114, 40)):
        b.d.rectangle(sc((x, y, x + 9, y + 7)), fill=(200, 140, 80, 255))
    b.bga((24, 58, 48, 82), (36, 38, 42))
    b.crystal(150, 70, 10, 4)
    b.d.rectangle(sc((146, 130, 194, 141)), fill=(236, 238, 236, 255))
    b.text(148, 133, "1-871-690-41", 4, (80, 84, 86))
    for x0, x1 in ((24, 46), (54, 70)):
        b.d.rectangle(sc((x0, 146, x1, 160)), fill=(20, 20, 22, 255))
        b.d.rectangle(sc((x0 + 2, 156, x1 - 2, 160)), fill=(200, 140, 80, 255))

    b.sprinkle((74, 144, 146, 160), 8)
    b.sprinkle((24, 90, 56, 140), 12)
    b.sprinkle((140, 56, 200, 80), 6)
    b.sprinkle((186, 128, 284, 148), 8)
    dated(b, 40, 177)
    b.finish(ROOT / "assets/psp_board.png")

    def body(md, inset=0):
        i = inset
        md.rounded_rectangle(sc((10 + i, 26 + i, 350 - i, 188 - i)), radius=(22 - i) * S, fill=255)
        md.ellipse(sc((2 + i, 40 + i, 50 - i, 174 - i)), fill=255)
        md.ellipse(sc((310 + i, 40 + i, 358 - i, 174 - i)), fill=255)

    def outer(md):
        body(md)
        md.rectangle(sc((148, 20, 212, 27)), fill=255)

    def inner(md):
        body(md, 6)

    def parts(d, base):
        silver, steel = (196, 198, 202, 255), (150, 152, 158, 255)
        # The silver rim round the body, and the port at the top.
        d.rectangle(sc((148, 20, 212, 27)), fill=silver)
        d.rectangle(sc((170, 22, 190, 27)), fill=(40, 40, 44, 255))
        # The UMD drive: its steel plate, the lens on its sled, the gear that drives it.
        d.rectangle(sc((150, 140, 292, 186)), fill=steel)
        d.rectangle(sc((150, 140, 292, 186)), outline=(110, 112, 118, 255), width=S)
        d.line(sc((160, 172, 286, 172)), fill=(90, 92, 98, 255), width=S)
        d.line(sc((160, 175, 286, 175)), fill=(210, 212, 216, 255), width=S // 2 or 1)
        d.rectangle(sc((214, 150, 246, 170)), fill=(40, 40, 44, 255))
        d.ellipse(sc((222, 152, 238, 168)), fill=(70, 60, 50, 255))
        d.ellipse(sc((226, 156, 234, 164)), fill=(120, 140, 200, 255))
        d.ellipse(sc((166, 150, 190, 174)), fill=(232, 234, 236, 255), outline=(150, 152, 158, 255), width=S)
        for k in range(12):
            a = k * math.pi / 6
            d.line(sc((178, 162, 178 + 12 * math.cos(a), 162 + 12 * math.sin(a))), fill=(190, 192, 196, 255), width=1)
        d.ellipse(sc((174, 158, 182, 166)), fill=(110, 112, 118, 255))
        # The orange flex from the board to the lens.
        d.polygon([sc((214, 140)), sc((240, 140)), sc((240, 152)), sc((214, 152))], fill=(226, 150, 50, 255))
        # The buttons' black frame down the right, its ribs and the drive's latch well.
        d.rectangle(sc((286, 76, 344, 184)), fill=(20, 20, 22, 255))
        d.rectangle(sc((296, 90, 334, 150)), fill=(10, 10, 12, 255), outline=(48, 48, 52, 255), width=S)
        for y in range(96, 148, 10):
            d.line(sc((300, y, 330, y)), fill=(40, 40, 44, 255), width=S)
        d.rectangle(sc((306, 160, 330, 176)), fill=(36, 36, 40, 255))
        # The strap hole, bottom left.
        d.rounded_rectangle(sc((14, 172, 46, 186)), radius=6 * S, fill=silver)
        d.rounded_rectangle(sc((18, 175, 42, 183)), radius=4 * S, fill=(14, 14, 16, 255))

    housing(ROOT / "assets/psp_interior.png", outer, (30, 30, 34), shape, inner=inner,
            bosses=holes, extra=parts, trim=(196, 198, 202))


def fingers(b, y0, y1, n, x0=30, x1=330, gold=(201, 150, 62)):
    """The edge connector: a row of gold fingers along the bottom, each with its trace."""
    pitch = (x1 - x0) / n
    for i in range(n):
        x = x0 + i * pitch + pitch * 0.18
        w = pitch * 0.64
        b.run([(x + w / 2, y0 - 9), (x + w / 2, y0)], 1.0, False)
        b.via(x + w / 2, y0 - 9, 1.3)
        b.d.rectangle(sc((x, y0, x + w, y1)), fill=gold + (255,))
        b.d.rectangle(sc((x, y0, x + w * 0.35, y1)), fill=tuple(min(255, c + 30) for c in gold) + (255,))


def dip(b, box, body=(24, 24, 28), notch=True):
    """A through-hole chip: legs down both long sides, a notch at the top."""
    x0, y0, x1, y1 = box
    legs = int((y1 - y0 - 4) / 5)
    for i in range(legs):
        y = y0 + 4 + i * (y1 - y0 - 8) / max(1, legs - 1)
        for x in (x0 - 3, x1):
            b.d.rectangle(sc((x, y - 1, x + 3, y + 1)), fill=(190, 192, 196, 255))
    b.qfp(box, body, pins=False, dot=False)
    if notch:
        cx = (x0 + x1) / 2
        b.d.pieslice(sc((cx - 3, y0 - 3, cx + 3, y0 + 3)), 0, 180, fill=tuple(c + 14 for c in body) + (255,))


def sop(b, box, body=(24, 24, 28)):
    """A surface-mount chip: short legs down both long sides."""
    x0, y0, x1, y1 = box
    legs = int((y1 - y0 - 4) / 2.6)
    for i in range(legs):
        y = y0 + 3 + i * (y1 - y0 - 6) / max(1, legs - 1)
        b.d.rectangle(sc((x0 - 3, y - 0.6, x0, y + 0.6)), fill=(196, 196, 190, 255))
        b.d.rectangle(sc((x1, y - 0.6, x1 + 3, y + 0.6)), fill=(196, 196, 190, 255))
    b.qfp(box, body, pins=False)


def coin(b, x, y, r=17):
    """A coin cell held by its tab: a save battery."""
    b.d.ellipse(sc((x - r + 1.5, y - r + 1.5, x + r + 1.5, y + r + 1.5)), fill=(0, 0, 0, 110))
    b.d.ellipse(sc((x - r, y - r, x + r, y + r)), fill=(170, 174, 180, 255), outline=(110, 114, 120, 255), width=S)
    b.d.ellipse(sc((x - r * 0.8, y - r * 0.8, x + r * 0.8, y + r * 0.8)), outline=(200, 204, 210, 255), width=S)
    b.d.rectangle(sc((x - 4, y - r - 4, x + 4, y - r + 6)), fill=(186, 190, 196, 255))
    b.text(x, y, "CR2032", 4.5, (104, 108, 114), "mm")


def cart_board(name, seed, colours, shape, edge, parts, holes, outer, ridges=(), logo=(184, 160),
               keep=(ROM, SOCKETS), bosses=None, extra=None, size=(W, H)):
    b = Board(seed, *colours, size=size)
    b.keep = list(keep)
    b.outline(shape)
    for x, y in holes:
        b.hole(x, y, 4)
    parts(b)
    fingers(b, *edge)
    if logo:
        dated(b, *logo)
    b.finish(ROOT / f"assets/{name}_board.png")
    housing(ROOT / f"assets/{name}_interior.png", outer, NEUTRAL, shape,
            bosses=holes if bosses is None else bosses, ridges=ridges, extra=extra, out=size)


def edge_shape(top, side, edge_x, edge_y, r=6, w=W, foot=204):
    """A board with an edge connector tab: the body down to edge_y, the tab below it."""
    def shape(md):
        md.rounded_rectangle(sc((side, top, w - side, edge_y)), radius=r * S, fill=255)
        md.rectangle(sc((edge_x, edge_y - 8, w - edge_x, foot)), fill=255)
    return shape


def side_ridges(x0, x1, y0, y1, step, w=W):
    """Grip ridges on both sides of a shell, mirrored."""
    out = []
    for y in range(y0, y1, step):
        out.append((x0, y, x1, y))
        out.append((w - x1, y, w - x0, y))
    return tuple(out)


# A home cart's board and shell are drawn at the shelf cart's own size (its console's default
# mould, crates/slot-ui/assets/home/*.png, 312 wide), the shell cut to that cart's outline: the
# core picker opens the cart without stretching it (slot-ui bitmaps::board_size).
def home_size(name):
    return Image.open(ROOT / f"crates/slot-ui/assets/home/{name}.png").size


def art_outer(name):
    """A shell outline: the shelf cart's own, from its picture's alpha."""
    art = Image.open(ROOT / f"crates/slot-ui/assets/home/{name}.png").getchannel("A")
    art = art.resize((art.width * S, art.height * S), Image.LANCZOS).point(
        lambda v: 255 if v > 127 else 0)

    def outer(md):
        md.bitmap((0, 0), art, fill=255)
    return outer


def wide_dip(b, box, body=(24, 24, 28)):
    """A through-hole chip lying across the board: legs along its top and bottom, its notch at the
    left end, as a cart's mask ROM lies."""
    x0, y0, x1, y1 = box
    legs = int((x1 - x0 - 4) / 5)
    for i in range(legs):
        x = x0 + 4 + i * (x1 - x0 - 8) / max(1, legs - 1)
        for y in (y0 - 3, y1):
            b.d.rectangle(sc((x - 1, y, x + 1, y + 3)), fill=(190, 192, 196, 255))
    b.qfp(box, body, pins=False, dot=False)
    cy = (y0 + y1) / 2
    b.d.pieslice(sc((x0 - 3, cy - 3, x0 + 3, cy + 3)), 270, 90, fill=tuple(c + 14 for c in body) + (255,))


def moulded(d, base, x, y, size=11):
    """The maker's mark moulded in a shell's floor: raised letters, lit from the top left."""
    f = ImageFont.truetype(str(FONT), int(size * S))
    foot = y + 3.5
    for off, light in ((0.5, -34), (0, 14)):
        d.text(sc((x - 9 + off, foot + off)), "2026", font=f, fill=shade(base, light), anchor="rs")
        mark(d, x - 5 + off, foot + off, 1, shade(base, light))


def slot_groove(d, base, box):
    """A long recess in a shell's floor (a rail the board or the lid slides in)."""
    d.rectangle(sc(box), fill=shade(base, -36))
    x0, y0, x1, y1 = box
    d.line(sc((x0, y1, x1, y1)), fill=shade(base, 20), width=S // 2 or 1)


# A home cart's board is the small board a real one is: it lies low in a shell far taller than
# it, its edge connector out of the shell's mouth. So its title chip and its core sockets are not
# where the GBA board has them; slot reads them from board::console_rom and console_seats.

# NES: the cart stands taller than wide, so its board and shell are drawn at the shelf cart's own
# shape (NES_SIZE, crates/slot-ui/assets/home/nes.png's outline), not on the boards' landscape
# canvas: the board nearly the shell's width and two fifths of its height at its foot, a raised
# step at its right; the shell a screw boss in its middle over the board, a window cut top left,
# an ear each side by the board, clips along the top.
NES_SIZE = home_size("nes")
# Mockup B: the title chip up on the step, the two big sockets across the board under it.
NES_ROM = (160, 196, 232, 232)
NES_SOCKETS = (52, 232, 264, 304)


def nes():
    b = Board(1985, (30, 92, 56), (16, 58, 34), (44, 116, 70), (226, 230, 214), size=NES_SIZE)
    b.keep = [NES_ROM, NES_SOCKETS]

    def shape(md):
        md.rounded_rectangle(sc((26, 230, 286, 308)), radius=4 * S, fill=255)
        md.rounded_rectangle(sc((154, 190, 280, 236)), radius=3 * S, fill=255)
        md.rectangle(sc((34, 300, 278, 332)), fill=255)

    b.outline(shape)
    wide_dip(b, NES_ROM, (26, 26, 30))
    # The step: the lockout chip beside the title chip, the board's number over it.
    wide_dip(b, (238, 206, 274, 220), (30, 30, 34))
    b.text(238, 202, "CIC", 4.5, anchor="ls")
    b.text(274, 228, "ROM-01", 4.5, anchor="rs")
    b.sprinkle((28, 236, 34, 290), 2)
    b.sprinkle((272, 238, 284, 296), 3)
    fingers(b, 304, 331, 30, 38, 274)
    b.finish(ROOT / "assets/nes_board.png")

    outer = art_outer("nes")

    def extra(d, base):
        d.rounded_rectangle(sc((48, 4, 122, 58)), radius=6 * S, fill=shade(base, 20),
                            outline=shade(base, -30), width=S)
        d.rectangle(sc((48, 4, 122, 30)), fill=shade(base, 20))
        for x in (150,):
            d.rectangle(sc((x, 2, x + 8, 12)), fill=shade(base, -40))
            d.line(sc((x + 4, 12, x + 4, 20)), fill=shade(base, -30), width=S)
        slot_groove(d, base, (80, 182, 82, 228))
        for x, y in ((60, 64), (260, 78)):
            d.line(sc((x, y, x + 2, y + 6)), fill=shade(base, -36), width=S)
        moulded(d, base, 156, 118)

    housing(ROOT / "assets/nes_interior.png", outer, NEUTRAL, shape, wall=6, out=NES_SIZE,
            bosses=((156, 156), (16, 264), (296, 264)), extra=extra)


# Super Nintendo, as its shell's back opens, 312 x 215: thin walls, a plain flat floor; two clips
# hanging from the top wall and two slits in it; a rectangular support boxed off in each top
# corner; a guide rib down each side wall ending on a cross rib by the board; a round boss in a
# pocket in each bottom corner; grip teeth on the walls' outsides. The board under three quarters
# of the shell's width and under half its height, low in it.
SNES_SIZE = home_size("snes")
# Mockup B: the board taller, a tall title chip at its left, two big sockets beside it.
SNES_ROM = (40, 110, 90, 176)
SNES_SOCKETS = (94, 108, 272, 176)


def snes():
    def shape(md):
        md.rounded_rectangle(sc((36, 100, 276, 190)), radius=5 * S, fill=255)
        md.rectangle(sc((50, 182, 262, 209)), fill=255)

    b = Board(1990, (28, 88, 54), (15, 55, 33), (42, 112, 68), (226, 230, 214), size=SNES_SIZE)
    b.keep = [SNES_ROM, SNES_SOCKETS]
    b.outline(shape)
    sop(b, SNES_ROM, (24, 24, 28))
    b.text(40, 106, "SHVC-1A3B", 4.5, anchor="ls")
    b.sprinkle((96, 178, 270, 182), 3)
    fingers(b, 187, 208, 27, 54, 258)
    b.finish(ROOT / "assets/snes_board.png")

    def extra(d, base):
        rib, lit, dark = shade(base, 26), shade(base, 40), shade(base, -34)

        def wall(x0, y0, x1, y1):
            # A thin rib standing off the floor: its lit top, its shadow.
            d.rectangle(sc((x0 + 0.8, y0 + 0.8, x1 + 0.8, y1 + 0.8)), fill=dark)
            d.rectangle(sc((x0, y0, x1, y1)), fill=rib)
            d.line(sc((x0, y0, x1, y0)), fill=lit, width=S // 2 or 1)

        def boss(x, y, r):
            d.ellipse(sc((x - r, y - r, x + r, y + r)), fill=shade(base, 14), outline=dark, width=S)
            d.ellipse(sc((x - r / 2, y - r / 2, x + r / 2, y + r / 2)), fill=shade(base, -10))
            d.ellipse(sc((x - 2, y - 2, x + 2, y + 2)), fill=shade(base, -70))

        # The top wall: two clips hanging from it, two slits along it.
        for x in (117, 185):
            wall(x, 4, x + 5, 10)
        for x0, x1 in ((68, 88), (224, 243)):
            d.rectangle(sc((x0, 2, x1, 3.5)), fill=shade(base, -20))
        # The top corners' supports, boxed off by a rib down and a rib across.
        d.rectangle(sc((5, 6, 32, 57)), fill=shade(base, 12))
        wall(32, 4, 34.5, 58)
        wall(4, 56, 34.5, 58.5)
        d.rectangle(sc((278, 6, 307, 38)), fill=shade(base, 12))
        wall(275.5, 4, 278, 40)
        wall(275.5, 38, 308, 40.5)
        wall(270, 18, 275.5, 26)
        # The guide rib down each side, each ending on a cross rib by the board.
        wall(15, 58, 17.5, 146)
        wall(4, 144, 38, 146.5)
        wall(295, 40, 297.5, 148)
        wall(290, 146, 308, 148.5)
        wall(286, 171, 308, 173.5)
        # The bottom corners: each a round boss in its pocket.
        wall(4, 187, 44, 189.5)
        wall(42, 187, 44.5, 213)
        boss(30, 201, 10)
        wall(284, 173, 286.5, 199)
        wall(284, 197, 308, 199.5)
        boss(298, 185, 9)
        # Grip teeth on the outside of each side wall.
        for y in range(26, 56, 4):
            d.rectangle(sc((0.5, y, 2, y + 2)), fill=shade(base, -40))
        for y in range(14, 42, 4):
            d.rectangle(sc((310, y, 311.5, y + 2)), fill=shade(base, -40))

    housing(ROOT / "assets/snes_interior.png", art_outer("snes"), NEUTRAL, shape, wall=4,
            extra=extra, out=SNES_SIZE)


# Mega Drive, 312 x 210: a board four fifths of the shell's width, its lower three fifths, its
# screw holes in its top corners; its one core socket beside the ROM. The shell black, a rail
# each side above the board, tabs in its walls.
MD_SIZE = home_size("md")
MD_ROM = (56, 96, 176, 136)
MD_SOCKET = (184, 90, 272, 154)  # Mockup B: a big socket


def md():
    def shape(md_):
        md_.rounded_rectangle(sc((30, 80, 282, 182)), radius=5 * S, fill=255)
        md_.rectangle(sc((36, 174, 276, 206)), fill=255)

    def parts(b):
        wide_dip(b, MD_ROM, (22, 22, 26))
        b.text(MD_ROM[0], MD_ROM[3] + 9, "IC1", 4.5, anchor="ls")
        for x in range(74, 176, 14):
            b.run([(x, 142), (x + 4, 150), (x + 4, 160)])
        b.can(274, 166, 5)
        b.d.rectangle(sc((36, 112, 40, 126)), fill=(214, 120, 96, 255))
        b.sprinkle((34, 130, 50, 170), 4)
        b.sprinkle((196, 156, 256, 168), 4)

    def extra(d, base):
        for x in (42, 262):
            slot_groove(d, base, (x, 28, x + 8, 74))
        for y in (50, 120, 158):
            d.rectangle(sc((3, y, 9, y + 6)), fill=shade(base, -40))
            d.rectangle(sc((303, y, 309, y + 6)), fill=shade(base, -40))
        moulded(d, base, 156, 50)

    cart_board("md", 1988, ((24, 82, 62), (12, 50, 38), (38, 106, 80), (226, 230, 214)),
               shape, (180, 204, 28, 40, 272), parts, ((38, 88), (276, 88)), art_outer("md"),
               logo=None, keep=(MD_ROM, MD_SOCKET), extra=extra, size=MD_SIZE)


# Master System, 312 x 200: the wide cart's board filling it, the title chip and the one core
# socket where the GBA board has them; a step along the shell's top.
SMS_SIZE = home_size("sms")


def sms():
    def parts(b):
        dip(b, ROM, (24, 24, 28))
        b.text(ROM[0], ROM[1] - 8, "IC1 ROM", 5)
        dip(b, (150, 24, 174, 60), (30, 30, 34))
        b.text(150, 66, "IC2 MAPPER", 5)
        b.bus(132, 56, 150, 40, 4)
        for y in range(28, 76, 8):
            b.run([(190, y), (270, y), (276, y + 6)])
        b.can(280, 110, 6)
        b.sprinkle((30, 60, 52, 150), 8)
        b.sprinkle((272, 124, 284, 158), 4)
        b.text(30, 44, "171-5519", 5)

    step = ((14, 12, 298, 12),)
    cart_board("sms", 1986, ((34, 96, 60), (18, 60, 36), (48, 120, 74), (226, 230, 214)),
               edge_shape(16, 22, 56, 168, 6, 312, 196), (172, 194, 22, 60, 252), parts,
               ((36, 28), (276, 28)), art_outer("sms"),
               step + side_ridges(4, 10, 60, 150, 8, 312), logo=(160, 158),
               keep=(ROM, (196, 82, 274, 146)), size=SMS_SIZE)


# Game Gear, 312 x 316: the board over most of the cart, the title chip and the one core socket
# where the GBA board has them, more chips under them; the shell's sides grooved.
GG_SIZE = home_size("gg")


def gg():
    def parts(b):
        sop(b, ROM, (24, 26, 30))
        b.text(ROM[0], ROM[1] - 8, "IC1 ROM", 5)
        sop(b, (150, 30, 174, 60), (28, 30, 34))
        b.text(150, 66, "IC2", 5)
        b.bus(132, 56, 150, 42, 4)
        for x in range(196, 276, 9):
            b.run([(x, 34), (x, 66), (x - 5, 72)])
        sop(b, (70, 170, 120, 200), (28, 30, 34))
        b.text(70, 210, "IC3", 5)
        b.can(250, 196, 7)
        for y in range(160, 250, 9):
            b.run([(140, y), (220, y), (226, y + 6)])
        b.sprinkle((32, 60, 52, 260), 10)
        b.sprinkle((262, 100, 282, 260), 8)
        b.text(34, 48, "171-5642", 5)

    cart_board("gg", 1991, ((20, 74, 70), (10, 44, 44), (34, 98, 92), (220, 228, 226)),
               edge_shape(22, 24, 60, 280, 10, 312, 312), (282, 308, 20, 66, 246), parts,
               ((40, 36), (272, 36)), art_outer("gg"),
               side_ridges(5, 11, 80, 220, 7, 312), logo=(110, 262),
               keep=(ROM, (196, 82, 274, 146)), size=GG_SIZE)


# Neo Geo, 312 x 226: one big board filling the shell, as the GBA's fills its cart (photo of a
# real one): six tall chips in a row across its top; under them, left to right, two small chips
# stacked, a big mounting hole, a medium tall chip, a small square chip, a second medium tall
# chip, a second big hole, a QFP; traces down to the edge connector along its bottom, notched.
# The small square chip's place holds the core socket (shrunk to it, board::console_seats), the
# second medium chip is the title chip (board::console_rom). The shell the cart's own outline: the
# shoulder up to the label window, ribbed across its foot.
NEO_SIZE = home_size("neogeo")
NEO_ROM = (176, 118, 212, 192)
NEO_SOCKET = (80, 116, 174, 184)  # Mockup B: the big custom chip's place


def neogeo():
    b = Board(1990, (52, 150, 64), (38, 124, 50), (78, 178, 90), (232, 240, 228), size=NEO_SIZE)
    b.keep = [NEO_ROM, NEO_SOCKET]

    def shape(md):
        md.rounded_rectangle(sc((12, 12, 300, 206)), radius=4 * S, fill=255)
        md.rectangle(sc((20, 198, 292, 220)), fill=255)
        md.rectangle(sc((11, 178, 16, 186)), fill=0)

    b.outline(shape)
    holes = ((68, 172), (228, 172))

    # Copper first: runs from the lower chips' legs down toward the connector, a bus between them.
    for x in range(30, 46, 4):
        b.run([(x, 178), (x, 194)], 1.0)
    for x in range(90, 118, 5):
        b.run([(x, 192), (x - 3, 198)], 1.0, False)
    for x in range(180, 210, 5):
        b.run([(x, 192), (x + 3, 198)], 1.0, False)
    for y in range(124, 152, 6):
        b.run([(212, y), (238, y)], 1.0, False)
    for x in (246, 254, 262, 270):
        b.run([(x, 162), (x, 192)], 1.0)
    b.bus(120, 166, 176, 166, 3)
    for x, y in holes:
        b.hole(x, y, 5.5)

    # The six tall chips across the top, a strip of pads either side of them.
    for i in range(6):
        x = 56 + i * 34
        dip(b, (x, 22, x + 24, 104), (40, 34, 42))
    for x0 in (22, 266):
        b.silk_box((x0, 20, x0 + 20, 106))
        for y in range(24, 104, 6):
            b.via(x0 + 6, y, 1.2)

    # Under them: two small chips stacked at the left, the two medium tall chips, the small
    # square chip between them (the socket's place), the QFP at the right.
    b.silk_box((24, 120, 50, 142))
    sop(b, (28, 124, 46, 138), (30, 30, 34))
    b.silk_box((24, 148, 50, 180))
    sop(b, (28, 152, 46, 176), (30, 30, 34))
    dip(b, NEO_ROM, (40, 34, 42))
    b.qfp((242, 124, 272, 158), (40, 40, 44))
    b.sprinkle((52, 110, 80, 116), 3)
    b.sprinkle((126, 176, 170, 186), 3)
    b.sprinkle((276, 128, 290, 176), 3)
    b.text(243, 117, "2026", 9, anchor="rs")
    mark(b.d, 247, 117, 1, b.silk + (255,))

    for x0, x1 in ((26, 116), (122, 146), (152, 286)):
        fingers(b, 203, 219, int((x1 - x0) / 7.5), x0, x1)
    b.finish(ROOT / "assets/neogeo_board.png")

    def extra(d, base):
        # The label window's back, its frame; the ribs across the foot, in four runs.
        d.rounded_rectangle(sc((84, 6, 228, 94)), radius=3 * S, fill=shade(base, 10),
                            outline=shade(base, -34), width=S)
        for y in range(178, 224, 5):
            for x0, x1 in ((6, 42), (46, 156), (160, 266), (270, 306)):
                d.line(sc((x0, y, x1, y)), fill=shade(base, -36), width=S)
                d.line(sc((x0, y + 1, x1, y + 1)), fill=shade(base, 22), width=S // 2 or 1)

    housing(ROOT / "assets/neogeo_interior.png", art_outer("neogeo"), NEUTRAL, shape,
            bosses=holes, extra=extra, out=NEO_SIZE)


# The DS game card: a near-square card, 200 x 212 like the shelf's card, drawn centred on the
# 360 x 212 canvas (transparent either side), so the board keeps the card's own shape. Its outline
# is the shelf card's own, assets/nds_neutral.png's alpha (tools/boards/make_ds_shell.py, run it
# first): the side notch, the lower piece's step and its round corner on the left. The board is
# drawn in that outline, its parts as if seen through the label. Its title chip is the wide ROM
# across the middle (board::DS_ROM), and the two core sockets sit side by side under it
# (board::CARD_SEATS).
DS_X0, DS_X1 = 80, 280
DS_ROM = (100, 36, 260, 84)
DS_SOCKETS = (90, 88, 270, 152)  # Mockup B: two big sockets


def ds_outline(md, inset):
    """The card's outline, the shelf card's mask at x2, inset from its edge by `inset`."""
    card = Image.open(ROOT / "assets/nds_neutral.png").getchannel("A")
    card = card.resize((card.width * S, card.height * S), Image.BILINEAR)
    if inset:
        # Padded first: the card fills its canvas, and the filter does not erode from a border.
        pad = Image.new("L", (card.width + 4 * S, card.height + 4 * S), 0)
        pad.paste(card.point(lambda v: 255 if v >= 128 else 0), (2 * S, 2 * S))
        card = erode(pad, inset).crop((2 * S, 2 * S, 2 * S + card.width, 2 * S + card.height))
    md.bitmap((DS_X0 * S, 0), card, fill=255)


def nds():
    b = Board(2004, (58, 172, 72), (46, 150, 60), (104, 206, 110), (236, 242, 230))
    b.keep = [DS_ROM, DS_SOCKETS]

    def shape(md):
        ds_outline(md, 6)

    b.outline(shape)
    holes = ((100, 20), (260, 20))
    for x, y in holes:
        b.hole(x, y, 4)

    # The save chip: a small SOIC-8 at the top centre, in its silkscreen box.
    b.silk_box((162, 8, 198, 30))
    sop(b, (170, 12, 190, 26), (30, 30, 34))

    # The edge: 17 gold fingers, clear of the lower piece's round corner on the left, each with a
    # thin trace up to the ROM.
    n = 17
    x0, x1 = DS_X0 + 24, DS_X1 - 10
    pitch = (x1 - x0) / n
    for i in range(n):
        xf = x0 + i * pitch + pitch / 2
        px = DS_ROM[0] + 8 + i * (DS_ROM[2] - DS_ROM[0] - 16) / (n - 1)
        b.run([(xf, 176), (xf, 156), (px, 112), (px, 87)], 0.8, False)
    fingers(b, 182, 206, n, x0, x1)

    # The ROM: one wide TSOP across the middle, pins along its top and bottom.
    for i in range(10):
        x = DS_ROM[0] + 10 + i * 15
        if 156 < x - 6 < 204:
            continue
        b.run([(x, 33), (x - 6, 26), (x - 6, 22)], 0.8, False)
        b.via(x - 6, 22, 1.4)
    b.tsop(DS_ROM, (24, 24, 28))

    for x, y in ((92, 96), (272, 60), (272, 150), (110, 160), (240, 160)):
        b.via(x, y, 1.6)
    b.sprinkle((92, 154, 270, 158), 5)
    b.sprinkle((206, 14, 272, 30), 4)
    b.sprinkle((108, 10, 156, 28), 3)
    b.finish(ROOT / "assets/nds_board.png")

    # The card's shell: light grey plastic, thin walls, small notches in them. Cut as the shelf
    # card (bitmaps::ds_cart_mask), so none of it shows round the shut card.
    def outer(md):
        ds_outline(md, 0)

    def notches(d, base):
        for x, y in ((DS_X0 + 1, 60), (DS_X1 - 5, 60), (DS_X1 - 5, 140)):
            d.rectangle(sc((x, y, x + 4, y + 8)), fill=shade(base, -30))

    housing(ROOT / "assets/nds_interior.png", outer, (214, 214, 208), shape, wall=5,
            bosses=holes, extra=notches)

if __name__ == "__main__":
    import sys

    every = [ps1, dc, psp, nes, snes, md, sms, gg, neogeo, nds]
    named = sys.argv[1:]
    for make in every:
        if not named or make.__name__ in named:
            make()
