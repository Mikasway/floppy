//! The engraved plate: the slot bar's own stuff, grey or black with it, and letters standing out
//! of it: an unlock is said on one. The setting of a shelf's name and the gold cup too. Drawn on a
//! sheet of half the screen's pixels.

use crate::bitmaps::slot_bar_colour;
use crate::icon::{CHECK_INK, CHECK_SHADE};
use crate::lettering;
use crate::music::sheet::{width, Face, Ink, Sheet, BLACK, OUTLINE, SHADOW, SMALL, TALL, TITLE};
use crate::plate::UndoFace;
use crate::shelf_header::cut_to;

struct Stuff {
    face: Ink,
    trim: Ink,
    light: Ink,
    shade: Ink,
    /// The letters, from their top down, and what stands out under them.
    ink: [Ink; 3],
    relief: Ink,
}

const fn grey(v: u8) -> Ink {
    [v, v, v]
}

fn stuff(light: bool) -> Stuff {
    let face = slot_bar_colour(light);
    match light {
        true => Stuff {
            face,
            trim: [0xbc, 0xbe, 0xbe],
            light: [0xc9, 0xcc, 0xcc],
            shade: [0x86, 0x88, 0x8a],
            ink: [[0x3c, 0x3c, 0x42], [0x27, 0x27, 0x2b], [0x1b, 0x1b, 0x1e]],
            relief: [0xd8, 0xda, 0xda],
        },
        false => Stuff {
            face,
            trim: [0x4d, 0x4d, 0x57],
            light: [0x71, 0x76, 0x79],
            shade: [0x18, 0x18, 0x1c],
            ink: [grey(0xff), [0xd8, 0xda, 0xda], [0xa8, 0xaa, 0xaa]],
            relief: [0x08, 0x08, 0x0a],
        },
    }
}

/// A plate on its own, over its shadow four pixels down.
pub(crate) fn standing(sheet: &mut Sheet, (x, y, w, h): (i32, i32, i32, i32), light: bool) {
    let s = stuff(light);
    sheet.rect(x + 4, y + h, w - 4, 4, SHADOW);
    sheet.round2(x - 1, y - 1, w + 2, h + 2, BLACK);
    sheet.round(x, y, w, h, s.face);
    sheet.rect(x + 1, y, w - 2, 1, s.light);
    sheet.rect(x + 1, y + 1, w - 2, 1, s.trim);
    sides(sheet, (x, y, w, h), &s);
}

fn sides(sheet: &mut Sheet, (x, y, w, h): (i32, i32, i32, i32), s: &Stuff) {
    sheet.rect(x, y + 1, 1, h - 3, s.light);
    sheet.rect(x + w - 1, y + 1, 1, h - 3, s.shade);
    sheet.rect(x + 1, y + h - 2, w - 2, 1, s.trim);
    sheet.rect(x + 1, y + h - 1, w - 2, 1, s.shade);
}

/// The slot's own dark hollow in a plate, its rim two pixels round it.
pub(crate) fn well(sheet: &mut Sheet, (x, y, w, h): (i32, i32, i32, i32), light: bool) {
    let (ring, floor, foot, top) = match light {
        true => ([0xd8, 0xda, 0xda], [0x27, 0x27, 0x2b], [0x53, 0x53, 0x5b], [0x14, 0x14, 0x16]),
        false => ([0x71, 0x76, 0x79], [0x10, 0x10, 0x12], [0x3c, 0x3c, 0x42], [0x06, 0x06, 0x07]),
    };
    sheet.round2(x - 2, y - 2, w + 4, h + 4, ring);
    sheet.round2(x - 1, y - 1, w + 2, h + 2, BLACK);
    sheet.round(x, y, w, h, floor);
    sheet.rect(x + 1, y, w - 2, 2, top);
    sheet.rect(x + 1, y + h - 1, w - 2, 1, foot);
}

/// `line` from `x`, its capitals' top at `y`.
pub(crate) fn letters(sheet: &mut Sheet, face: Face, line: &str, at: (i32, i32), light: bool) {
    let s = stuff(light);
    inked(sheet, face, line, at, (s.ink, s.relief));
}

fn inked(sheet: &mut Sheet, face: Face, line: &str, (x, y): (i32, i32), (inks, under): ([Ink; 3], Ink)) {
    // Rows kept over the capitals and under them: an accent, a tail.
    const OVER: i32 = 6;
    let cap = cap(face);
    let mut set = Sheet::new(width(face, line) + 2, cap + 2 * OVER);
    set.flat(face, line, 1, OVER, OUTLINE, 0..set.w);
    for relief in [true, false] {
        for (i, _) in set.rgba.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 0) {
            let (col, row) = (i as i32 % set.w - 1, i as i32 / set.w - OVER);
            let ink = match relief {
                true => under,
                false => inks[(row.clamp(0, cap - 1) * 3 / cap) as usize],
            };
            sheet.rect(x + col, y + row + i32::from(relief), 1, 1, ink);
        }
    }
}

pub(crate) fn cap(face: Face) -> i32 {
    lettering::Size { face, scale: 1 }.cap_px() as i32
}

/// A name as it is set: the largest letters that hold, the smallest and its end cut if none do.
pub(crate) fn name(line: &str, room: i32) -> (Face, String) {
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
    match [TALL, TITLE, SMALL].into_iter().find(|face| width(*face, &line) <= room) {
        Some(face) => (face, line),
        None => (SMALL, cut_to(&line, room as f32, |line| width(SMALL, line) as f32)),
    }
}

const CUP: [&str; 8] =
    ["#.#####.#", "#.#####.#", "#.#####.#", ".#######.", "..#####..", "...###...", "....#....", "..#####.."];
pub(crate) const CUP_W: i32 = 9;
pub(crate) const CUP_H: i32 = CUP.len() as i32;

/// The cup, always in gold, each of its pixels `k` wide. `lined` in black, on a plate.
pub(crate) fn cup(sheet: &mut Sheet, (x, y): (i32, i32), k: i32, lined: bool) {
    let cells = || {
        let row = |(j, row): (usize, &'static str)| {
            row.bytes().enumerate().filter(|(_, c)| *c == b'#').map(move |(i, _)| (i as i32, j as i32))
        };
        CUP.into_iter().enumerate().flat_map(row)
    };
    for (i, j) in cells().filter(|_| lined) {
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            sheet.rect(x + (i + dx) * k, y + (j + dy) * k, k, k, BLACK);
        }
    }
    for (i, j) in cells() {
        sheet.rect(x + i * k, y + j * k, k, k, if i < 6 { CHECK_INK } else { CHECK_SHADE });
    }
}

/// The sheet on the screen's own pixels.
pub(crate) fn doubled(sheet: &Sheet) -> UndoFace {
    let row = |row: &[u8]| -> Vec<u8> { row.chunks_exact(4).flat_map(|p| [p, p].concat()).collect() };
    let rgba = sheet.rgba.chunks_exact(sheet.w as usize * 4).map(row).flat_map(|r| [r.clone(), r].concat()).collect();
    UndoFace { rgba, w: 2 * sheet.w as u32, h: 2 * sheet.h as u32 }
}
