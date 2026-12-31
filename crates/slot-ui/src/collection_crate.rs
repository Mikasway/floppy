//! A wooden crate of the wall of collections, in pixels of two: its back, its front with the paper
//! label, and the gold line around the one picked. Its games stand between the back and the front.

use crate::crate_games::GameShape;
use crate::icon::{CHECK_INK, CHECK_SHADE};
use crate::lettering::{self, Size};
use crate::pixel_sheet::{mix, Ink, Sheet, PX};
use crate::plate::UndoFace;
use crate::shelf::HEART_INK;
use crate::shelf_header::cut_to;

/// The front, less its dark line.
pub(crate) const FRONT_H: i32 = 38;
/// How far over the top of the front the back's picture starts, and the gold line's.
pub(crate) const BACK_UP: i32 = 27;
pub(crate) const HALO_UP: i32 = 52;
/// The gold line's picture goes this far out of the front.
pub(crate) const HALO_OUT: i32 = 3;

/// The woods: Favorites', those the collections take in turn, and the new one's.
const WOODS: [Ink; 6] = [
    [0xa8, 0x32, 0x3a],
    [0x3f, 0x6a, 0x8c],
    [0x4f, 0x7f, 0x5a],
    [0xb0, 0x78, 0x3a],
    [0x6e, 0x4f, 0x8c],
    [0x5a, 0x56, 0x66],
];
const RIM: Ink = [0x12, 0x10, 0x18];
const NIGHT: Ink = [0x1d, 0x28, 0x38];
const RED_INK: Ink = [0x3a, 0x1a, 0x22];
const PAPER: Ink = [0xf7, 0xed, 0xd0];
const NEW_PAPER: Ink = [0xc9, 0xc4, 0xd2];
const NAIL: Ink = [0x8a, 0x6a, 0x4a];
/// The corners: their metal, its light and its shade.
const BRASS: [Ink; 3] = [[0xd9, 0xa4, 0x41], [0xf6, 0xd9, 0x8a], [0x8c, 0x5f, 0x1f]];
const STEEL: [Ink; 3] = [[0x9a, 0x97, 0xa6], [0xd6, 0xd4, 0xde], [0x55, 0x52, 0x5f]];
const HEART: [&str; 7] = [".##.##.", "#######", "#######", "#######", ".#####.", "..###..", "...#..."];
/// From a side of the front to the paper label.
const LABEL_X: i32 = 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WallKind {
    Favorites,
    Collection,
    /// The place that makes a collection.
    New,
}

/// Which wood a crate is of, by its place among the collections.
pub fn wall_tint(kind: WallKind, place: usize) -> usize {
    match kind {
        WallKind::Favorites => 0,
        WallKind::Collection => 1 + place % 4,
        WallKind::New => 5,
    }
}

struct Wood {
    plain: Ink,
    lit: Ink,
    edge: Ink,
    dark: Ink,
    deep: Ink,
}

fn wood(tint: usize) -> Wood {
    let plain = WOODS[tint];
    Wood {
        plain,
        lit: mix(plain, [255, 235, 200], 0.28),
        edge: mix(plain, [255, 240, 210], 0.55),
        dark: mix(plain, [20, 0, 30], 0.38),
        deep: mix(plain, [12, 0, 24], 0.66),
    }
}

/// The back and the inside of a crate `w` wide, over which its games are drawn. The new one has a
/// plus over it.
pub fn crate_back_face(tint: usize, w: u32) -> UndoFace {
    let mut s = back(&wood(tint), w as i32 / PX);
    if tint == wall_tint(WallKind::New, 0) {
        let (cx, y) = (1 + w as i32 / PX / 2, 0);
        s.rect(cx - 2, y, 4, 16, CHECK_INK);
        s.rect(cx - 8, y + 6, 16, 4, CHECK_INK);
        s.rect(cx - 2, y + 15, 4, 1, CHECK_SHADE);
        s.rect(cx - 8, y + 9, 6, 1, CHECK_SHADE);
        s.rect(cx + 2, y + 9, 6, 1, CHECK_SHADE);
    }
    s.done()
}

/// The front's left side is on the column 1, its top on the row `BACK_UP`.
fn back(wood: &Wood, w: i32) -> Sheet {
    let (x, top) = (1, BACK_UP);
    let mut s = Sheet::new(w + 2, BACK_UP + 1);
    s.round(x + 3, top - 13, w - 6, 16, RIM);
    s.rect(x + 4, top - 12, w - 8, 3, wood.dark);
    s.rect(x + 4, top - 12, w - 8, 1, wood.lit);
    s.rect(x + 5, top - 9, w - 10, 10, wood.deep);
    s.dither(x + 5, top - 9, w - 10, 10, RIM);
    // The sides, wider as they come to the front.
    for i in 0..4 {
        let y = top - 10 + 3 * i;
        s.rect(x + 3 - i, y, 3, 4, wood.dark);
        s.rect(x + w - 6 + i, y, 3, 4, wood.dark);
        s.px(x + 2 - i, y, RIM);
        s.px(x + w - 3 + i, y, RIM);
    }
    s
}

/// What the front of a crate says.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WallFront {
    pub kind: WallKind,
    /// As it is shown: already in the player's language.
    pub name: String,
    /// How many games, in words. Empty on the place for a new one.
    pub games: String,
    pub tint: usize,
    pub w: u32,
}

/// The front in three planks between two posts, with its line around: from a pixel of the sheet over
/// it and beside it.
pub fn crate_front_face(f: &WallFront) -> UndoFace {
    let w = f.w as i32 / PX;
    let wood = wood(f.tint);
    let (x, top) = (1, 1);
    let mut s = Sheet::new(w + 2, FRONT_H + 2);
    s.round(0, 0, w + 2, FRONT_H + 2, RIM);
    let mut seed = f.tint as u32 * 7919 + 17;
    let mut dice = |sides: i32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as i32 % sides.max(1)
    };
    for i in 0..3 {
        let (y, h) = (top + 13 * i, 12);
        let plank = mix(wood.plain, wood.dark, 0.18 * i as f32);
        s.rect(x, y, w, h, plank);
        s.rect(x, y, w, 1, if i == 0 { wood.edge } else { wood.lit });
        s.rect(x, y + h - 1, w, 1, wood.dark);
        for _ in 0..7 {
            let (gx, gy, long) = (x + 9 + dice(w - 34), y + 2 + dice(h - 4), 5 + dice(11));
            s.rect(gx, gy, long, 1, mix(plank, wood.dark, 0.55));
        }
        s.dither(x + 7, y + h - 3, w - 14, 2, mix(plank, wood.dark, 0.6));
    }
    let metal = if f.kind == WallKind::Favorites { BRASS } else { STEEL };
    for px in [x, x + w - 9] {
        s.rect(px, top, 9, FRONT_H, mix(wood.plain, wood.lit, 0.25));
        s.rect(px, top, 1, FRONT_H, wood.edge);
        s.rect(px + 8, top, 1, FRONT_H, wood.deep);
        s.rect(px, top + FRONT_H - 1, 9, 1, wood.deep);
        for y in [top, top + FRONT_H - 8] {
            s.rect(px, y, 9, 8, metal[2]);
            s.rect(px, y, 8, 7, metal[0]);
            s.rect(px, y, 8, 1, metal[1]);
            s.rect(px + 3, y + 3, 2, 2, metal[2]);
            s.px(px + 3, y + 3, metal[1]);
        }
    }
    label(&mut s, f, &wood, (x, top, w));
    s.done()
}

/// The paper label: the name, then how many games.
fn label(s: &mut Sheet, f: &WallFront, wood: &Wood, (x, top, w): (i32, i32, i32)) {
    let red = f.kind == WallKind::Favorites;
    let heart = if red { 12 } else { 0 };
    let (lx, lw) = (x + LABEL_X, w - 2 * LABEL_X);
    let (size, lines) = wall_name(&f.name, ((lw - 6 - heart) * PX) as u32);
    let two = lines.len() == 2 && !f.games.is_empty();
    // Two lines and the count need all the paper there is, for the accents of the first.
    let (ly, lh) = if two { (top + 3, 30) } else { (top + 6, 25) };
    let paper = if f.kind == WallKind::New { NEW_PAPER } else { PAPER };
    s.rect(lx - 1, ly, lw + 2, lh + 1, wood.deep);
    s.round(lx, ly, lw, lh, paper);
    s.rect(lx + 1, ly + lh - 1, lw - 2, 1, mix(paper, [120, 80, 40], 0.35));
    s.px(lx + 2, ly + 2, NAIL);
    s.px(lx + lw - 3, ly + 2, NAIL);
    if red {
        for (j, row) in HEART.iter().enumerate() {
            for (i, _) in row.bytes().enumerate().filter(|(_, c)| *c == b'#') {
                let ink = if (i, j) == (1, 1) { [255, 190, 190] } else { HEART_INK };
                s.px(lx + 4 + i as i32, ly + 4 + j as i32, ink);
            }
        }
    }
    let ink = if red { RED_INK } else { NIGHT };
    let cx = lx + lw / 2 + heart / 2;
    let downs: &[i32] = match (f.games.is_empty(), lines.len(), size) {
        (true, 1, _) => &[10],
        (true, ..) => &[5, 14],
        (false, 1, Size::T2X2) => &[4, 15],
        (false, 1, _) => &[5, 15],
        _ => &[4, 13, 22],
    };
    let faint = mix(ink, paper, 0.35);
    let count = f.games.to_uppercase();
    let words = lines.iter().map(|l| (l, size, ink)).chain([(&count, Size::S2X2, faint)]);
    for ((line, size, ink), down) in words.zip(downs) {
        s.line(line, size, ink, cx, ly + down);
    }
}

/// The name on one line, else on two in small letters, the second cut with an ellipsis.
fn wall_name(name: &str, room: u32) -> (Size, Vec<String>) {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
    if let Some(size) = [Size::T2X2, Size::S2X2].into_iter().find(|s| lettering::pen_px(*s, &name) <= room) {
        return (size, vec![name]);
    }
    let size = Size::S2X2;
    let ends = name.char_indices().map(|(i, _)| i).chain([name.len()]);
    let fits = ends.take_while(|end| lettering::pen_px(size, name[..*end].trim_end()) <= room).last().unwrap_or(0);
    // At a space, unless the first word alone is too long.
    let at = match name[fits..].starts_with(' ') {
        true => fits,
        false => name[..fits].rfind(' ').unwrap_or(fits),
    };
    let rest = cut_to(name[at..].trim_start(), room as f32, |line| lettering::pen_px(size, line) as f32);
    (size, vec![name[..at].to_string(), rest])
}

/// The gold line around the crate picked and what stands in it: each thing's outline, a full
/// rect without one, and its rect from the top left corner of the front.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WallHalo {
    pub w: u32,
    pub inside: Vec<(Option<GameShape>, [i32; 4])>,
}

pub fn crate_halo_face(halo: &WallHalo) -> UndoFace {
    let w = halo.w as i32 / PX;
    let (cols, rows) = (w + 2 * HALO_OUT, HALO_UP + FRONT_H + HALO_OUT);
    let crate_back = back(&wood(0), w);
    let inside = |x: i32, y: i32| {
        // From the corner of the front, on the sheet then on the screen.
        let (fx, fy) = (x - HALO_OUT, y - HALO_UP);
        let edge = (fx == -1 || fx == w) && (fy == -1 || fy == FRONT_H);
        let front = (-1..=w).contains(&fx) && (-1..=FRONT_H).contains(&fy) && !edge;
        let at = [fx, fy].map(|v| (v * PX + PX / 2) as f32);
        front
            || crate_back.inked(fx + 1, fy + BACK_UP)
            || halo.inside.iter().any(|(shape, rect)| {
                let [rx, ry, rw, rh] = rect.map(|v| v as f32);
                let (u, v) = ((at[0] - rx) / rw, (at[1] - ry) / rh);
                (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v) && fy < 0 && shape.is_none_or(|s| s.covers(u, v))
            })
    };
    let mut s = Sheet::new(cols, rows);
    let whole: Vec<bool> = (0..cols * rows).map(|i| inside(i % cols, i / cols)).collect();
    let mut grown = whole;
    for ink in [CHECK_INK, CHECK_SHADE] {
        let had = |x: i32, y: i32| (0..cols).contains(&x) && (0..rows).contains(&y) && grown[(y * cols + x) as usize];
        let ring: Vec<(i32, i32)> = (0..cols * rows)
            .map(|i| (i % cols, i / cols))
            .filter(|&(x, y)| !had(x, y) && (had(x - 1, y) || had(x + 1, y) || had(x, y - 1) || had(x, y + 1)))
            .collect();
        for (x, y) in ring {
            s.px(x, y, ink);
            grown[(y * cols + x) as usize] = true;
        }
    }
    s.done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_takes_two_lines_then_is_cut_and_never_overflows() {
        for room in [144, 120, 96] {
            let one = wall_name("Mix", room);
            assert_eq!((one.0, one.1.len()), (Size::T2X2, 1));
            for name in ["Les jeux de mon enfance à finir un jour", &"W".repeat(40), "Élan ÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉ"] {
                let (size, lines) = wall_name(name, room);
                assert_eq!(lines.len(), 2, "{lines:?}");
                assert!(lines[1].ends_with('…'), "{lines:?}");
                assert!(lines.iter().all(|l| !l.is_empty() && lettering::pen_px(size, l) <= room), "{lines:?}");
            }
        }
    }

    #[test]
    fn the_gold_line_goes_round_the_crate_and_what_stands_in_it() {
        let gold = |inside: Vec<_>| {
            let face = crate_halo_face(&WallHalo { w: 208, inside });
            face.rgba.chunks_exact(4).position(|p| p[3] > 0).unwrap() as u32 / face.w
        };
        let empty = gold(vec![]);
        let full = gold(vec![(None, [40, -66, 80, 100])]);
        assert_eq!(empty as i32, (HALO_UP - 13 - 2) * PX, "round the back");
        assert_eq!(full as i32, (HALO_UP - 2) * PX - 66, "round the game");
    }
}
