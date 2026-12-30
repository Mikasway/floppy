//! A game of a crate drawn again in the pixels of the crate: its picture made small, in few colours,
//! with a dark line around it and around its label.

use crate::art::box_average;
use crate::cart::CartFace;
use crate::crate_games::GameShape;
use crate::few_colours::few_colours;
use crate::pixel_sheet::{mix, Ink, Sheet, PX};
use crate::plate::UndoFace;

const RIM: Ink = [0x12, 0x10, 0x18];
/// Under a clear shell.
const UNDER: Ink = [0x3a, 0x38, 0x46];
/// How many colours the plastic and the label are of.
const PLASTIC: usize = 7;
const LABEL: usize = 28;
/// A label this small keeps its colours apart.
const VIVID: f32 = 1.25;
const CONTRAST: f32 = 1.12;
/// The light along the top of the plastic.
const LIT: f32 = 0.3;

/// `face` in a rect this big on the screen. `inside` shows through a clear shell.
pub fn crate_sprite(shape: &GameShape, face: &CartFace, inside: Option<&CartFace>, size: (i32, i32)) -> UndoFace {
    let (w, h) = (size.0 / PX, size.1 / PX);
    let there = |x: i32, y: i32| {
        let [u, v] = [(x, w), (y, h)].map(|(at, side)| (at as f32 + 0.5) / side as f32);
        (0..w).contains(&x) && (0..h).contains(&y) && shape.covers(u, v)
    };
    let [lx, ly, lw, lh] = {
        let [x, y, lw, lh] = shape.label_shares();
        let to = |share: f32, side: i32| (share * side as f32).round() as i32;
        [to(x, w), to(y, h), to(x + lw, w) - to(x, w), to(y + lh, h) - to(y, h)]
    };
    let in_label = |x: i32, y: i32| (lx..lx + lw).contains(&x) && (ly..ly + lh).contains(&y);
    let mut s = Sheet::new(w, h);
    let (mut plastic, mut label) = (Vec::new(), Vec::new());
    for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| there(x, y)) {
        let edge = !(there(x - 1, y) && there(x + 1, y) && there(x, y - 1) && there(x, y + 1));
        let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| in_label(x + dx, y + dy));
        if edge || (beside && !in_label(x, y)) {
            s.px(x, y, RIM);
        } else if in_label(x, y) {
            label.push(((x, y), vivid(seen(face, inside, (x, y), (w, h)))));
        } else {
            plastic.push(((x, y), seen(face, inside, (x, y), (w, h))));
        }
    }
    for (mut part, most) in [(plastic, PLASTIC), (label, LABEL)] {
        few_colours(&mut part, most);
        for ((x, y), ink) in part {
            let lit = !in_label(x, y) && !there(x, y - 2);
            s.px(x, y, if lit { mix(ink, [255, 255, 255], LIT) } else { ink });
        }
    }
    s.done()
}

/// The colour of the picture at a pixel of a sheet `size` big.
fn seen(face: &CartFace, inside: Option<&CartFace>, at: (i32, i32), size: (i32, i32)) -> Ink {
    let look = |f: &CartFace| {
        let (sx, sy) = (f.w as f32 / size.0 as f32, f.h as f32 / size.1 as f32);
        // To whole pixels: with a share of those around, it is blurred.
        let [x, to_x] = [at.0, at.0 + 1].map(|x| (x as f32 * sx).round());
        let [y, to_y] = [at.1, at.1 + 1].map(|y| (y as f32 * sy).round());
        box_average(&f.rgba, f.w, f.h, x, y, to_x, to_y)
    };
    let over = |[r, g, b, a]: [u8; 4], under: Ink| {
        let t = f32::from(a) / 255.0;
        mix(under, [r, g, b], t)
    };
    over(look(face), inside.map_or(UNDER, |f| over(look(f), UNDER)))
}

fn vivid(ink: Ink) -> Ink {
    let [r, g, b] = ink.map(f32::from);
    let grey = 0.299 * r + 0.587 * g + 0.114 * b;
    [r, g, b].map(|c| ((grey + (c - grey) * VIVID - 128.0) * CONTRAST + 128.0).round().clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crate_games::crate_games;
    use crate::shelf::Shelf;
    use slot_store::{Cart, Platform};

    #[test]
    fn a_game_is_in_pixels_of_two_and_in_few_colours() {
        for platform in [Platform::Snes, Platform::Gba, Platform::Gb, Platform::Ps1, Platform::Psp] {
            let cart = Cart {
                platform,
                stem: "A game".into(),
                rom: Default::default(),
                label: None,
                title: String::new(),
                code: String::new(),
                shell: None,
                tags: Vec::new(),
            };
            let shelf = Shelf::new(vec![cart]);
            let game = crate_games(&shelf, &[0], 208, 0).remove(0);
            let [_, _, w, h] = game.rect;
            let noise = (0..200 * 200u32).flat_map(|i| [(i * 7) as u8, (i / 200) as u8, (i * 31) as u8, 255]);
            let face = CartFace { rgba: noise.collect(), w: 200, h: 200 };
            let made = crate_sprite(&game.shape, &face, None, (w, h));
            assert_eq!((made.w as i32, made.h as i32), (w, h));
            let px = |x: u32, y: u32| &made.rgba[((y * made.w + x) * 4) as usize..][..4];
            let mut inks = std::collections::BTreeSet::new();
            for (x, y) in (0..made.h).flat_map(|y| (0..made.w).map(move |x| (x, y))) {
                assert_eq!(px(x, y), px(x / 2 * 2, y / 2 * 2), "{platform:?}");
                inks.insert(px(x, y).to_vec());
            }
            assert!((8..=2 * PLASTIC + LABEL + 1).contains(&inks.len()), "{platform:?}: {}", inks.len());
        }
    }
}
