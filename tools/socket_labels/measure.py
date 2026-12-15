"""Cap height on screen of each socket/chip name, as board.rs `name_layout` fits it today.
usage: measure.py  (prints a table; Open Sans Bold cap = 1462/2048 em)"""
from fontTools.ttLib import TTFont

f = TTFont("crates/slot-ui/assets/label.ttf")
UPM = f["head"].unitsPerEm
CAP = f["OS/2"].sCapHeight / UPM
cmap, hm = f.getBestCmap(), f["hmtx"]


def width(s, px):
    return sum(hm[cmap[ord(c)]][0] for c in s) * px / UPM + round(px * 0.1) * (len(s) - 1)


def fit(name, max_w, hi=17, lo=8):
    px = hi
    while px > lo and width(name, px) > max_w:
        px -= 1
    return px, width(name, px) <= max_w


# console: (zoom of the part on screen, socket max_w, chip max_w, names)
ROWS = {
    "GB": (0.843, 80, 80, ["mGBA", "Gambatte"]),
    "GBA": (1.0, 52, 51, ["mGBA", "gpSP"]),
    "NES": (0.852, 52, 51, ["Nestopia", "FCEUmm"]),
    "SNES": (1.023, 52, 51, ["Snes9x 2005", "Snes9x"]),
    "MD": (1.048, 52, 51, ["Genesis Plus GX"]),
    "NeoGeo": (0.973 * 0.6, 52, 51, ["Geolith"]),
    "PS1": (1.033, 52, 51, ["PCSX"]),
    "NDS": (1.0, 52, 51, ["DSperate", "melonDS"]),
}
if __name__ == "__main__":
    for c, (z, sw, cw, names) in ROWS.items():
        for n in names:
            px, ok = fit(n, cw)
            print(f"{c:7} {n:16} px {px:2}  cap {px * CAP * z:4.1f} px ecran  {'ok' if ok else 'DEBORDE'}")
