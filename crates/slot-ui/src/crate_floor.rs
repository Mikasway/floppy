//! The floor of planks the crates of collections stand on, over the player's wallpaper.

use crate::pixel_sheet::{mix, Ink, Sheet, PX};
use crate::plate::UndoFace;

/// Where the floor starts, down the screen.
pub(crate) const FLOOR_Y: u32 = 166;

const WOOD: Ink = [0x3a, 0x2a, 0x3c];
const LIT: Ink = [255, 220, 220];
const NIGHT: Ink = [0, 0, 10];

/// The floor of a screen this big: as wide as it, from `FLOOR_Y` to its foot.
pub fn crate_floor_face(w: u32, h: u32) -> UndoFace {
    let (w, h) = (w as i32 / PX, (h.saturating_sub(FLOOR_Y)) as i32 / PX);
    let mut s = Sheet::new(w, h);
    let (light, dark) = (mix(WOOD, LIT, 0.16), mix(WOOD, NIGHT, 0.45));
    s.rect(0, 0, w, 3, dark);
    s.rect(0, 0, w, 1, mix(WOOD, LIT, 0.35));
    // Each row of planks is nearer than the one before, and taller.
    let (mut y, mut n, mut tall) = (3, 0, 6.0f32);
    while y < h {
        let end = h.min((y as f32 + tall).round() as i32);
        let wood = mix(WOOD, NIGHT, 0.10 * (n % 2) as f32 + 0.004 * (y - 3) as f32);
        let grain = mix(wood, dark, 0.4);
        s.rect(0, y, w, end - y, wood);
        s.rect(0, y, w, 1, mix(wood, light, 0.5));
        s.rect(0, end - 1, w, 1, dark);
        for i in -1..w / 97 + 2 {
            let x = (i * 97 + n * 41).rem_euclid(w + 40);
            let middle = y + (end - y) / 2;
            s.rect(x, y, 1, end - y, dark);
            s.rect(x + 14, middle, 22, 1, grain);
            s.rect(x + 50, middle + 1, 13, 1, grain);
            s.px(x + 3, y + 2, dark);
            s.px(x - 3, y + 2, dark);
        }
        (y, n, tall) = (end, n + 1, tall * 1.22);
    }
    s.done()
}
