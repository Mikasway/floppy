//! The BaseOS update in the pixel style: a chip and its name, drawn like the Floppy mark beside
//! it (`assets/update_cart.png`), square for square. Only what slot shows of the update.

use crate::cart::{CartFace, CART_H, CART_W};
use crate::icon::CHECK_INK;

/// A square of the Floppy mark, the middle of which is this far down the cart's box.
const K: u32 = 3;
const MIDDLE: u32 = 106;
/// The rows FLOPPY's capitals start at in that mark.
const WORD_TOP: u32 = 95;
const TEAL: [u8; 3] = [65, 113, 118];
const DEEP: [u8; 3] = [43, 82, 90];
const CREAM: [u8; 3] = [247, 237, 208];
const EDGE: [u8; 3] = [29, 40, 56];

/// `#` body, `-` its shade, `o` the paler flat, `*` the lit square, `e` its edge.
const CHIP: [&str; 21] = [
    "....eee..eee..eee....",
    "....eoe..eoe..eoe....",
    "..eeeeeeeeeeeeeeeee..",
    "..e###############e..",
    "eee#-------------#eee",
    "eoe#-ooooooooooo-#eoe",
    "eee#-ooooooooooo-#eee",
    "..e#-ooooooooooo-#e..",
    "..e#-ooooooooooo-#e..",
    "eee#-ooooooooooo-#eee",
    "eoe#-ooooooooooo-#eoe",
    "eee#-ooooooooooo-#eee",
    "..e#-ooooooooooo-#e..",
    "..e#-ooooooooooo-#e..",
    "eee#-ooooooooooo-#eee",
    "eoe#-------------#eoe",
    "eee############**#eee",
    "..e###############e..",
    "..eeeeeeeeeeeeeeeee..",
    "....eoe..eoe..eoe....",
    "....eee..eee..eee....",
];

/// The word in FLOPPY's letters: seven squares tall, one between two letters.
const WORD: [&str; 7] = [
    "#####...####...#####.######....####...#####",
    "######.######.######.######...######.######",
    "##..##.##..##.##.....##.......##..##.##....",
    "#####..######.######.#####....##..##.######",
    "##..##.######.....##.##.......##..##.....##",
    "######.##..##.######.######...######.######",
    "#####..##..##.#####..######....####..#####.",
];

/// The mark's own word, square for square.
pub(crate) const FLOPPY: [&str; 7] = [
    "######.##......####..#####..#####..##..##",
    "######.##.....######.######.######.##..##",
    "##.....##.....##..##.##..##.##..##.######",
    "#####..##.....##..##.######.######..####.",
    "##.....##.....##..##.#####..#####....##..",
    "##.....######.######.##.....##.......##..",
    "##.....######..####..##.....##.......##..",
];

pub fn pixel_baseos_face() -> CartFace {
    let (w, h) = (CART_W, CART_H);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let mut square = |x: u32, y: u32, ink: [u8; 3]| {
        for at in (y..y + K).flat_map(|y| (x..x + K).map(move |x| ((y * w + x) * 4) as usize)) {
            rgba[at..at + 3].copy_from_slice(&ink);
            rgba[at + 3] = 255;
        }
    };
    // The word and a square of edge all round it.
    let (cols, rows) = (WORD[0].len() as u32 + 2, WORD.len() as u32 + 2);
    let lit = |c: i32, r: i32| {
        let row = usize::try_from(r - 1).ok().and_then(|r| WORD.get(r));
        let cell = usize::try_from(c - 1).ok().and_then(|c| row?.as_bytes().get(c));
        cell == Some(&b'#')
    };
    let side = CHIP.len() as u32;
    let x0 = (w - (side + 4 + cols) * K) / 2;
    let y0 = MIDDLE - side * K / 2;
    for (r, line) in CHIP.iter().enumerate() {
        for (c, cell) in line.bytes().enumerate() {
            let ink = match cell {
                b'#' => TEAL,
                b'-' => DEEP,
                b'o' => CREAM,
                b'*' => CHECK_INK,
                b'e' => EDGE,
                _ => continue,
            };
            square(x0 + c as u32 * K, y0 + r as u32 * K, ink);
        }
    }
    let (wx, wy) = (x0 + (side + 4) * K, WORD_TOP - K);
    for r in 0..rows as i32 {
        for c in 0..cols as i32 {
            let near = (-1..=1).any(|dy| (-1..=1).any(|dx| lit(c + dx, r + dy)));
            if near {
                let ink = if lit(c, r) { CREAM } else { EDGE };
                square(wx + c as u32 * K, wy + r as u32 * K, ink);
            }
        }
    }
    CartFace { rgba, w, h }
}
