//! The engraved plate: the slot bar's own stuff, grey or black with it, and letters standing out
//! of it. The shelf's name and its trophy counter hang from the top edge on one, an unlock is said
//! on one. Drawn on a sheet of half the screen's pixels.

use crate::bitmaps::slot_bar_colour;
use crate::icon::{CHECK_INK, CHECK_SHADE};
use crate::lettering;
use crate::music::sheet::{pixel, width, Face, Ink, Sheet, BLACK, OUTLINE, SHADOW, SMALL, TALL, TITLE};
use crate::plate::UndoFace;
use crate::shelf_header::cut_to;

/// The plate a name is on, its black line left out.
pub(crate) const NAME_H: i32 = 21;
/// The capitals' middle row on it, and on the counter's lower plate.
const NAME_MID: i32 = 10;
/// The room left around a name: as much as there is.
const PADS: [i32; 3] = [24, 16, 8];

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

/// A plate hung from the top edge, `x` its left side: a black line goes round it, one more pixel.
pub(crate) fn hung(sheet: &mut Sheet, x: i32, w: i32, h: i32, light: bool) {
    let s = stuff(light);
    sheet.round2(x - 1, -4, w + 2, h + 5, BLACK);
    sheet.round(x, -3, w, h + 3, s.face);
    sheet.rect(x, 0, w, 1, s.trim);
    sides(sheet, (x, 0, w, h), &s);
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

/// `line` from `x`, its capitals' top at `y`, each of its pixels `k` wide.
pub(crate) fn letters(sheet: &mut Sheet, (face, k): (Face, i32), line: &str, (x, y): (i32, i32), light: bool) {
    // Rows kept over the capitals and under them: an accent, a tail.
    const OVER: i32 = 6;
    let (s, cap) = (stuff(light), cap(face));
    let mut set = Sheet::new(width(face, line) + 2, cap + 2 * OVER);
    set.flat(face, line, 1, OVER, OUTLINE, 0..set.w);
    for relief in [true, false] {
        for (i, _) in set.rgba.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 0) {
            let (col, row) = (i as i32 % set.w - 1, i as i32 / set.w - OVER);
            let ink = match relief {
                true => s.relief,
                false => s.ink[(row.clamp(0, cap - 1) * 3 / cap) as usize],
            };
            sheet.rect(x + col * k, y + row * k + i32::from(relief), k, k, ink);
        }
    }
}

fn cap(face: Face) -> i32 {
    lettering::Size { face, scale: 1 }.cap_px() as i32
}

/// A name as it is set: the largest letters that hold, the smallest and its end cut if none do.
pub(crate) struct Name {
    size: (Face, i32),
    line: String,
    /// The plate's width, its black line left out.
    w: i32,
}

/// `before`: what stands before the name on its plate.
pub(crate) fn name(line: &str, before: i32, room: i32) -> Name {
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
    let wide = |(face, k): (Face, i32), line: &str| before + width(face, line) * k;
    // Twice as large, the letters are as tall as the plate: a Q has room for its tail, no accent has.
    let low = pixel(&line)
        && line.chars().flat_map(|c| lettering::glyph_pixels(TITLE, c)).all(|(_, y)| (0..=cap(TITLE)).contains(&y));
    let sizes = [(TITLE, 2), (TALL, 1), (TITLE, 1), (SMALL, 1)].into_iter().skip(usize::from(!low));
    for size in sizes {
        if let Some(pad) = PADS.into_iter().find(|pad| wide(size, &line) + pad <= room) {
            let w = (wide(size, &line) + pad + 1) & !1;
            return Name { size, line, w };
        }
    }
    let size = (SMALL, 1);
    let line = cut_to(&line, (room - PADS[2]) as f32, |line| wide(size, line) as f32);
    let w = (wide(size, &line) + PADS[2]) & !1;
    Name { size, line, w }
}

impl Name {
    pub(crate) fn line(&self) -> &str {
        &self.line
    }

    pub(crate) fn w(&self) -> i32 {
        self.w
    }

    /// Its plate around the column `cx`. Where what stands `before` it goes comes back.
    pub(crate) fn draw(&self, sheet: &mut Sheet, cx: i32, before: i32, light: bool) -> i32 {
        let x = cx - self.w / 2;
        hung(sheet, x, self.w, NAME_H, light);
        let (face, k) = self.size;
        let start = x + (self.w - before - width(face, &self.line) * k) / 2;
        // A tail twice as large would run into the plate's edge: the name is one pixel higher.
        let tail = k > 1 && self.line.chars().flat_map(|c| lettering::glyph_pixels(face, c)).any(|(_, y)| y >= cap(face));
        let y = NAME_MID - cap(face) * k / 2 - i32::from(tail);
        letters(sheet, self.size, &self.line, (start + before, y), light);
        start
    }
}

const CUP: [&str; 8] =
    ["#.#####.#", "#.#####.#", "#.#####.#", ".#######.", "..#####..", "...###...", "....#....", "..#####.."];
pub(crate) const CUP_W: i32 = 9;
pub(crate) const CUP_H: i32 = CUP.len() as i32;

/// The cup, the one thing in gold, each of its pixels `k` wide. `lined` in black, on a plate.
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
