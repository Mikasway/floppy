# Floppy Tall

Floppy's hand-drawn bitmap face for 20 px menu labels. Its capitals are 10 cells tall. The font includes uppercase letters, digits, punctuation and French accents. For lowercase input, convert to uppercase first. When a character is missing, use `?`.

- **PNG + JSON** provide a white-on-transparent atlas at one pixel per cell. For each character, copy the rectangle at `x`, `y`, `width`, `height` to the pen position plus `offsetX`, `offsetY`. Move the pen by `advance`, which includes the one-cell gap. The line origin is at the top. Capitals start at row 4, the baseline is at row 14 and the next line starts at row 18.
- **BDF** provides the same glyphs as a Unicode bitmap font.

Use whole-number scales and nearest-neighbour sampling. At 2×, capital letters are 20 px tall. For Floppy's selected-label appearance, use these ten colours from the top of a capital to the bottom.

`ffffff fbfaf7 f6f4ef f6f4ef e9e7e4 dcdade cfcdd3 cfcdd3 c2c0c8 b5b3bd`

Give accents the top colour and descenders the bottom colour. Draw the black shadow one cell right and down before drawing the letters.

Regenerate the assets from the repository root with `cargo run -p slot-ui --example export_font`.
