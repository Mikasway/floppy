//! The shelf of the tapes: a case of them, three to a row and two rows in sight. The chosen one is
//! lifted out of its place, with a gold line around it.

use super::cassette::{self, Reels};
use super::sheet::{ink, mix, Ink, Sheet, OUTLINE, PAPER, SHADOW};
use super::Room;

/// Tapes to a row, rows in sight, and squares from a row to the next.
pub const COLUMNS: usize = 3;
pub const IN_SIGHT: usize = 2;
pub const PITCH: i32 = 68;

#[derive(Clone, Debug, PartialEq)]
pub struct Tape {
    pub name: String,
    pub reels: Reels,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShelfView {
    /// From the first of the first row in sight, and which of them is chosen.
    pub tapes: Vec<Tape>,
    pub chosen: Option<usize>,
    /// How much of the first row has gone by on the way to another, of [`PITCH`].
    pub gone: i32,
    /// The first row's place among all of them.
    pub row: usize,
    pub rows: usize,
}

const LEATHER: Ink = ink(0x7a4a2c);
const STITCH: Ink = ink(0xe0b070);
const LINING: Ink = ink(0x4a2440);
const TALL: i32 = 158;

pub fn draw(sheet: &mut Sheet, room: &Room, view: &ShelfView) {
    let narrow = sheet.w < 360;
    let (w, tape, apart) = if narrow { (314, 90, 98) } else { (344, 100, 108) };
    let (x, y) = ((sheet.w - w) / 2, room.inset + 28);
    case(sheet, x, y, w);
    // What stands in it does not go over its edges.
    let mut inside = Sheet::new(sheet.w, sheet.h);
    let place = |i: usize| {
        let (column, row) = ((i % COLUMNS) as i32, (i / COLUMNS) as i32);
        (x + 14 + column * apart, y + 14 + row * PITCH - view.gone)
    };
    for i in 0..COLUMNS * (IN_SIGHT + 1) {
        let (x, y) = place(i);
        inside.round(x - 2, y - 2, tape + 4, 65, ink(0x1c0a1a));
        inside.rect(x - 1, y + 62, tape + 2, 1, ink(0x6a3a5c));
    }
    let shown = |i: &usize| Some(*i) != view.chosen;
    for i in (0..view.tapes.len()).filter(shown) {
        let (x, y) = place(i);
        cassette::draw(&mut inside, [x, y, tape, 61], &view.tapes[i].name, view.tapes[i].reels);
    }
    if let Some((i, chosen)) = view.chosen.and_then(|i| Some((i, view.tapes.get(i)?))) {
        let (x, y) = place(i);
        inside.dither(x, y + 57, tape + 4, 5, ink(0x0a020c), 2);
        let mut lifted = Sheet::new(sheet.w, sheet.h);
        let y = y - 5;
        cassette::draw(&mut lifted, [x, y, tape, 61], &chosen.name, chosen.reels);
        lifted.outline([x - 3, y - 3, x + tape + 3, y + 64]);
        inside.paste(&lifted, [0, 0, sheet.w, sheet.h]);
    }
    sheet.paste(&inside, [x + 8, y + 7, x + w - 8, y + TALL - 10]);
    if view.rows > IN_SIGHT {
        let h = TALL - 22;
        let thumb = (h * IN_SIGHT as i32 / view.rows as i32).max(8);
        let gone = view.row as i32 * PITCH + view.gone;
        let down = (h - thumb) * gone / ((view.rows - IN_SIGHT) as i32 * PITCH);
        sheet.rect(x + w - 11, y + 10 + down.min(h - thumb), 2, thumb, PAPER);
    }
}

fn case(sheet: &mut Sheet, x: i32, y: i32, w: i32) {
    let h = TALL;
    let (light, bright) = (mix(LEATHER, [255, 230, 190], 0.3), mix(LEATHER, [255, 235, 200], 0.55));
    for j in 0..5 {
        sheet.rect(x - 3 + j * 2, y + h + j, w + 6 - 4 * j, 1, SHADOW);
    }
    sheet.round2(x - 1, y - 1, w + 2, h + 2, OUTLINE);
    sheet.round2(x, y, w, h, LEATHER);
    sheet.rect(x + 2, y, w - 4, 1, bright);
    sheet.rect(x, y + 2, 1, h - 4, light);
    sheet.rect(x + 2, y + h - 3, w - 4, 3, mix(LEATHER, [20, 0, 20], 0.4));
    for i in (x + 8..x + w - 8).step_by(6) {
        sheet.rect(i, y + 3, 3, 1, STITCH);
        sheet.rect(i, y + h - 6, 3, 1, STITCH);
    }
    sheet.rect(x + 7, y + 7, w - 14, h - 16, OUTLINE);
    sheet.rect(x + 8, y + 8, w - 16, h - 18, LINING);
    sheet.dither(x + 8, y + 8, w - 16, h - 18, ink(0x532a48), 2);
    sheet.rect(x + 8, y + 8, w - 16, 3, ink(0x2c1228));
    let brass = ink(0x8c5f1f);
    for (x, y) in [(x, y), (x + w - 12, y), (x, y + h - 12), (x + w - 12, y + h - 12)] {
        sheet.round(x, y, 12, 12, brass);
        sheet.round(x, y, 11, 11, ink(0xd9a441));
        sheet.rect(x + 1, y, 9, 1, ink(0xf6d98a));
        sheet.rect(x + 4, y + 4, 3, 3, brass);
    }
}
