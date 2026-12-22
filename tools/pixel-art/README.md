# Pixel art

`make_art.py` draws the original Floppy pixel-art collection from scratch
(Pillow only). It writes to its own directory for comparison with the current
artwork.

    python tools/pixel-art/make_art.py

The current edition uses original ImageGen illustrations prepared on a 240 × 160
pixel grid. The committed files are the inputs to Floppy:

- `assets/wallpapers/*.png` contains 720 × 480 PNGs with 3× nearest-neighbor pixels.
  Floppy embeds these files and copies them to the SD card. The 3.0.0 factory
  images are updated if they still match their original fingerprints.
  To supply a native layout on the card, add a PNG with the same name under
  `Wallpapers/Formats/640x480/`, `Wallpapers/Formats/720x480/`, or
  `Wallpapers/Formats/720x720/`. The PNG directly under `Wallpapers/` is the menu
  entry and fallback.
- `card/System/Bootscreens/*.bmp` contains the 24-bit RGB boot variants.
  The collection variants (`Castlevania`, `Mario`, `The Legend of Zelda`) are
  720 × 480 images committed as they are: `make_art.py` does not draw them.
  A custom screen of the same name on the card takes priority.
- `card/System/bootlogo.bmp` contains the 480 × 320 RGB default logo. Its corners
  and background share one exact color because the update screen also uses it
  as a transparency key.
