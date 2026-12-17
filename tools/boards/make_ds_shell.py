"""Builds the DS game card's neutral shell from photos of real cards.

    python tools/boards/make_ds_shell.py PHOTOS_DIR

PHOTOS_DIR holds the cards' front photos, `*.card.png`, all the same size and already aligned
(571 x 600 RGBA, the card cut out on a transparent ground). They are not versioned: the shell was
made from the `art-work/nds-cards` folder next to the repository's checkout, 49 such photos of
European cards seen from the front (label side). Writes assets/nds_neutral.png, the
shelf card's 200 x 212 shell (bitmaps::DS_CART_W/H), as the other moulds' *_neutral.png are:

- the per-pixel MEDIAN of every photo, so no one game's label or wear shows;
- the label sticker masked (it changes from game to game) and filled with flat neutral grey;
- turned to the overlay convention (cart.rs `overlay`): the plastic's own level becomes 128, and
  each pixel is the overlay base that gives back the photo's luma when the game's colour is that
  plastic, so the relief (lip, well wall, seam) follows whatever colour the game sets;
- alpha 255 inside the card, an anti-aliased edge (the cut-out thresholded at full size, then
  shrunk);
- the side notch cut out (NOTCH): the photos' cut-out barely shows it, only its shadow;
- in the photos' own orientation: the side notch, the lower piece's step and its round corner on
  the LEFT, as the shelf card's photo label (`Labels/NDS/<stem>.card.png`) is cut.

Run tools/boards/make_boards.py nds after it: the DS board and back shell are cut from this
asset's outline.
"""

import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets/nds_neutral.png"
W, H = 200, 212
NEUTRAL = 128
# A pixel whose luma differs more than this across the photos is on the label sticker.
STICKER_SPREAD = 12.0
# How far round the sticker (in photo pixels) is filled too, for its blurred edge.
STICKER_PAD = 3
# The outer band (in output pixels) whose highlights are capped at the rim's own level.
RIM = 5
# The side notch in the left edge, in photo pixels: rows y0..y1 (exclusive), cut in to column x1
# (exclusive). Measured on the photos' median: the rows where the plastic just inside the left
# edge is 15+ levels darker than the edge above it (the notch's shadow, rows 494..501, the
# cut-out's own 1 px gap at 497..501 among them), as deep as that shadow stays 15+ darker (to
# column 33; the edge is at 28, the lower piece's at 27). About 3 rows by 2.5 columns at 200 x 212.
NOTCH = (494, 502, 34)


def load(folder):
    files = sorted(Path(folder).glob("*.card.png"))
    if not files:
        sys.exit(f"no *.card.png in {folder}")
    stack = []
    for f in files:
        im = Image.open(f).convert("RGBA")
        if stack and im.size != (stack[0].shape[1], stack[0].shape[0]):
            sys.exit(f"{f.name} is {im.size}, not the others' size")
        stack.append(np.asarray(im, dtype=np.float32))
    return np.stack(stack), len(files)


def dilate(mask, r):
    out = mask.copy()
    for dy in range(-r, r + 1):
        for dx in range(-r, r + 1):
            out |= np.roll(np.roll(mask, dy, 0), dx, 1)
    return out


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    stack, n = load(sys.argv[1])
    luma = stack[..., 0] * 0.299 + stack[..., 1] * 0.587 + stack[..., 2] * 0.114
    alpha = np.median(stack[..., 3], axis=0)
    inside = alpha >= 128
    y0, y1, x1 = NOTCH
    inside[y0:y1, :x1] = False
    med = np.median(luma, axis=0)

    sticker = dilate((luma.std(axis=0) > STICKER_SPREAD) & inside, STICKER_PAD)
    plastic = float(np.median(med[inside & ~sticker]))

    # The overlay base that gives the photo's luma back over a game coloured as the plastic.
    base = np.where(
        med >= plastic,
        NEUTRAL + (med - plastic) * 127.0 / (255.0 - plastic),
        NEUTRAL - (plastic - med) * NEUTRAL / plastic,
    )
    base[sticker] = NEUTRAL
    # Outside the card the colour is the nearest edge's (no white pulled in by the shrink).
    base[~inside] = NEUTRAL

    ys, xs = np.where(inside)
    box = (float(xs.min()), float(ys.min()), float(xs.max() + 1), float(ys.max() + 1))
    cover = Image.fromarray((inside * 255).astype(np.uint8)).resize((W, H), Image.BOX, box=box)
    grey = Image.fromarray(base.astype(np.float32), "F").resize((W, H), Image.LANCZOS, box=box)

    a = np.asarray(cover, dtype=np.float32)
    g = np.asarray(grey, dtype=np.float32)
    a = np.where(a >= 250, 255, a)

    # The rim: within RIM of the edge, no lighter than the upper half's rim. The photos' lower
    # piece carries a pale bevel down its side, a light seam on the shelf card.
    # Padded first: the card fills its canvas, and the filter does not erode from a border.
    solid = Image.new("L", (W + 2 * RIM, H + 2 * RIM), 0)
    solid.paste(Image.fromarray(((a == 255) * 255).astype(np.uint8)), (RIM, RIM))
    for _ in range(RIM):
        solid = solid.filter(ImageFilter.MinFilter(3))
    solid = solid.crop((RIM, RIM, RIM + W, RIM + H))
    band = (a > 0) & (np.asarray(solid) == 0)
    upper = band & (np.arange(H)[:, None] < H // 2) & (a == 255)
    lip = float(np.median(g[upper]))
    g = np.where(band & (g > lip), lip, g)

    rgba = np.zeros((H, W, 4), dtype=np.uint8)
    v = np.clip(np.round(g), 0, 255).astype(np.uint8)
    rgba[..., 0] = rgba[..., 1] = rgba[..., 2] = v
    rgba[..., 3] = np.clip(np.round(a), 0, 255).astype(np.uint8)
    rgba[..., :3][rgba[..., 3] == 0] = NEUTRAL

    Image.fromarray(rgba, "RGBA").save(OUT, optimize=True)
    print(f"{OUT} from {n} photos, plastic luma {plastic:.0f}, lip {lip:.0f}")


if __name__ == "__main__":
    main()
