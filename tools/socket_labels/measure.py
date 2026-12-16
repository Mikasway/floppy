"""On-screen capital height of each core name, today (board.rs name_layout before the mockups)
and with mockups A (socket_label.rs on the same parts) and B (faces 1.5x, bigger seats).
usage: python tools/socket_labels/measure.py   (Open Sans Bold, cap 1462/2048 em)"""
from fontTools.ttLib import TTFont

f = TTFont("crates/slot-ui/assets/label.ttf")
UPM = f["head"].unitsPerEm
CAP = f["OS/2"].sCapHeight / UPM
cmap, hm = f.getBestCmap(), f["hmtx"]


def width(s, px, tracking=0.0, condense=1.0):
    return sum(hm[cmap[ord(c)]][0] for c in s) * px / UPM * condense + tracking * (len(s) - 1)


def fit_now(name, max_w):
    px = 17
    while px > 8 and width(name, px, round(px * 0.1)) > max_w:
        px -= 1
    return px, [name], width(name, px, round(px * 0.1)) <= max_w


def fit_new(name, max_w, max_h, max_px, lo=8):
    """socket_label::fit: condensed 0.82, no tracking, one line or two split at a space."""
    w = lambda s, px: width(s, px, 0, 0.82)
    block = lambda px, n: px * CAP + px * (n - 1) + 0.24 * px
    words = name.split()
    px = max_px
    while px > lo:
        if w(name, px) <= max_w and block(px, 1) <= max_h:
            return px, [name], True
        if block(px, 2) <= max_h:
            splits = [(" ".join(words[:i]), " ".join(words[i:])) for i in range(1, len(words))]
            splits = [s for s in splits if max(w(s[0], px), w(s[1], px)) <= max_w]
            if splits:
                return px, list(min(splits, key=lambda s: max(w(s[0], px), w(s[1], px)))), True
        px -= 1
    return lo, [name], w(name, lo) <= max_w


# console: zoom, names (seated chip first), k today/A, k B
ROWS = {
    "GB": (0.843, ["Gambatte", "mGBA"], 1.0, 1.0),
    "GBA": (1.0, ["mGBA", "gpSP"], 1.0, 1.4),
    "NES": (0.852, ["Nestopia", "FCEUmm"], 1.0, 1.5),
    "SNES": (1.023, ["Snes9x 2005", "Snes9x"], 1.0, 1.32),
    "MD": (1.048, ["Genesis Plus GX"], 1.0, 1.29),
    "NeoGeo": (0.973, ["Geolith"], 0.6, 1.39),
    "PS1": (1.033, ["PCSX"], 1.0, 1.0),
    "NDS": (1.0, ["DSperate", "melonDS"], 1.0, 1.3),
}
EXTRA = ["Genesis Plus GX", "Snes9x 2005", "PCSX ReARMed", "FinalBurn Neo"]

if __name__ == "__main__":
    print("console  name             | today px cap | A px cap lines | B px cap lines")
    for c, (z, names, k, kb) in ROWS.items():
        for i, n in enumerate(names):
            gb = c == "GB"
            if gb:
                p0, _, ok0 = fit_now(n, 80)
                pa, la, oka = fit_new(n, 82, 40, 20)
                pb, lb, okb = pa, la, oka
                s0 = sa = sb = z
            else:
                p0, _, ok0 = fit_now(n, 51)
                pa, la, oka = fit_new(n, 53, 34, 20)
                pb, lb, okb = fit_new(n, 80, 51, 30)
                s0 = sa = z * k
                sb = z * kb / 1.5
            tag = "chip" if i == 0 else "sock"
            print(f"{c:7} {tag} {n:16}| {p0:2} {p0*CAP*s0:4.1f}{'' if ok0 else ' DEBORDE'} "
                  f"| {pa:2} {pa*CAP*sa:4.1f} {len(la)}{'' if oka else ' DEBORDE'} "
                  f"| {pb:2} {pb*CAP*sb:4.1f} {len(lb)}{'' if okb else ' DEBORDE'}")
    print("\nlongest names at zoom 1, A (chip 59 px) vs B (chip 1.4x):")
    for n in EXTRA:
        pa, la, _ = fit_new(n, 53, 34, 20)
        pb, lb, _ = fit_new(n, 80, 51, 30)
        print(f"  {n:16} A px {pa} cap {pa*CAP:4.1f} {la} | B cap {pb*CAP*1.4/1.5:4.1f} {lb}")
