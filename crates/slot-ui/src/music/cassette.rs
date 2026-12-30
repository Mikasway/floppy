//! A cassette in squares of the pixel style. Its colour, its stripes and their pattern come from
//! its name: the same album is always the same tape.

use super::sheet::{self, ink, mix, Ink, Sheet, At, NIGHT, PAPER, SMALL, TITLE, WHITE};

const HOLLOW: Ink = [0x05, 0x05, 0x08];
const OUTLINE: Ink = [0x12, 0x11, 0x16];
const WINDOW: Ink = [0x0e, 0x0e, 0x0d];
/// The tape itself, wound or hanging out.
pub const BROWN: Ink = [0x7a, 0x5a, 0x44];

/// The shell, then its label's three colours.
const COATS: [(Ink, [Ink; 3]); 6] = [
    (ink(0x417176), [ink(0xe0683c), ink(0xf0b040), ink(0x417176)]),
    (ink(0xa83c38), [ink(0x2b525a), ink(0xf7edd0), ink(0xd89600)]),
    (ink(0xd8a030), [ink(0x5a3868), ink(0xc05878), ink(0xf0b040)]),
    (ink(0x58585c), [ink(0xe83a3f), ink(0xf7edd0), ink(0x1d2838)]),
    (ink(0x5c6cae), [ink(0xf7edd0), ink(0x6cb0a0), ink(0x2b525a)]),
    (ink(0x5a3868), [ink(0xf0b040), ink(0xe0683c), ink(0xa83c58)]),
];

/// The reels: how much of the tape has gone over, in 64ths, and how far each has turned, in
/// quarters of the way from one spoke to the next.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Reels {
    pub done: u8,
    pub turn: [u8; 2],
}

impl Reels {
    /// `ms` into a track of `length`: the fuller reel is the slower.
    pub fn at(ms: u64, length: Option<u64>) -> Reels {
        let done = length.filter(|l| *l > 0).map_or(0.0, |l| (ms as f32 / l as f32).min(1.0));
        let s = ms as f64 / 1000.0;
        // Six quarters a second on the full one, eleven on the empty one.
        let turn = |full: f64| ((s * full) as u64 % 4) as u8;
        let half = done >= 0.5;
        let (a, b) = if half { (11.0, 6.0) } else { (6.0, 11.0) };
        Reels { done: (done * 64.0) as u8, turn: [turn(a), turn(b)] }
    }
}

/// FNV-1a: the same name, the same coat, on every console.
fn mark(name: &str) -> usize {
    name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193)) as usize
}

/// The three colours of its label.
pub fn stripes(name: &str) -> [Ink; 3] {
    COATS[mark(name) % COATS.len()].1
}

fn part(n: i32, share: f32) -> i32 {
    (n as f32 * share).round() as i32
}

pub fn draw(sheet: &mut Sheet, [x, y, w, h]: [i32; 4], name: &str, reels: Reels) {
    let mark = mark(name);
    let (shell, stripes) = COATS[mark % COATS.len()];
    let pattern = mark / COATS.len() % 3;
    let w = w & !1;
    let (light, dark) = (mix(shell, WHITE, 0.35), mix(shell, [0; 3], 0.38));
    let big = w >= 120;
    // Wide enough for its name in letters.
    let named = w >= 88;

    sheet.round(x - 1, y - 1, w + 2, h + 2, OUTLINE);
    sheet.round(x, y, w, h, shell);
    sheet.rect(x + 1, y, w - 2, 1, light);
    sheet.rect(x, y + 1, 1, h - 3, light);
    sheet.rect(x + w - 1, y + 1, 1, h - 2, dark);
    sheet.rect(x + 1, y + h - 2, w - 2, 2, dark);
    let screw = if big { 4 } else { 3 };
    for (i, j) in [(3, 3), (w - 3 - screw, 3), (3, h - 4 - screw), (w - 3 - screw, h - 4 - screw)] {
        sheet.rect(x + i, y + j, screw, screw, dark);
        sheet.rect(x + i + 1, y + j + 1, screw - 2, screw - 2, light);
    }

    // The label: its name's line, then the pattern.
    let side = if big { 10 } else if named { 7 } else { 6 };
    let (lx, ly) = (x + side, y + if big { 7 } else { 4 });
    let (lw, lh) = (w - 2 * side, part(h, 0.68));
    let head = if big { 15 } else if named { 11 } else { 10 };
    sheet.round(lx - 1, ly - 1, lw + 2, lh + 2, dark);
    sheet.round(lx, ly, lw, lh, PAPER);
    let (by, bh) = (ly + head, lh - head - if big { 5 } else { 2 });
    match pattern {
        0 => {
            for (i, c) in (0..).zip(stripes) {
                sheet.rect(lx, by + bh * i / 3, lw, bh * (i + 1) / 3 - bh * i / 3, c);
            }
        }
        1 => {
            sheet.rect(lx, by, lw, bh, stripes[0]);
            for (i, j) in (0..lw).flat_map(|i| (0..bh).map(move |j| (i, j))) {
                match (i + j) % 16 {
                    0..=3 => sheet.rect(lx + i, by + j, 1, 1, stripes[1]),
                    4..=6 => sheet.rect(lx + i, by + j, 1, 1, stripes[2]),
                    _ => {}
                }
            }
        }
        _ => {
            sheet.rect(lx, by, lw, bh, stripes[0]);
            for i in 0..lw {
                let wave = ((i % 20) - 10).abs() / 2;
                sheet.rect(lx + i, by + part(bh, 0.3) + wave, 1, part(bh, 0.28), stripes[1]);
                let low = part(bh, 0.62) + wave;
                sheet.rect(lx + i, by + low, 1, bh - low, stripes[2]);
            }
        }
    }
    if named {
        let fits = big && sheet::width(TITLE, name) <= lw - 10;
        let (face, top) = match (fits, big) {
            (true, _) => (TITLE, 5),
            (false, true) => (SMALL, 6),
            (false, false) => (SMALL, 3),
        };
        sheet.text(face, &sheet::cut(face, name, lw - 6), x + w / 2, ly + top, NIGHT, At::Centre);
    } else {
        sheet.rect(lx + 4, ly + 3, lw - 8, 1, shell);
        sheet.rect(lx + 4, ly + 6, lw - 20, 1, shell);
    }

    // The window and its two reels.
    let (ww, wh) = (part(w, 0.54) & !1, part(h, 0.3));
    let (wx, wy) = (x + (w - ww) / 2, by + (bh - wh + 1) / 2);
    sheet.round(wx - 2, wy - 2, ww + 4, wh + 4, OUTLINE);
    sheet.round(wx - 1, wy - 1, ww + 2, wh + 2, dark);
    sheet.rect(wx, wy, ww, wh, WINDOW);
    let hub = part(wh, 0.31).max(4);
    let (apart, full) = (part(ww, 0.29), part(ww, 0.27));
    let wound = |share: f32| {
        let bare = ((hub + 1) * (hub + 1)) as f32;
        (bare + ((full * full) as f32 - bare) * share).sqrt().round() as i32
    };
    let done = f32::from(reels.done) / 64.0;
    let clip = [wx, wy, wx + ww, wy + wh];
    let cy = wy + wh / 2;
    reel(sheet, (x + w / 2 - apart, cy), hub, wound(1.0 - done), reels.turn[0], clip);
    reel(sheet, (x + w / 2 + apart - 1, cy), hub, wound(done), reels.turn[1], clip);
    sheet.rect(wx + 1, wy, ww - 2, 1, ink(0x3c4a4c));

    // The foot, where the player takes hold of it.
    let (tw, th) = (part(w, 0.6) & !1, part(h, 0.15));
    let (tx, ty) = (x + (w - tw) / 2, y + h - th);
    for j in 0..th {
        let slope = 2 - (j * 3 / th).min(2);
        let c = if j > 0 { mix(shell, [0; 3], 0.18) } else { light };
        sheet.rect(tx + slope, ty + j, tw - 2 * slope, 1, c);
        sheet.rect(tx + slope, ty + j, 1, 1, dark);
        sheet.rect(tx + tw - 1 - slope, ty + j, 1, 1, dark);
    }
    let hole = if big { 4 } else { 2 };
    let hy = ty + (th - hole) / 2 + 1;
    for from_edge in [0.14, 0.34] {
        let off = part(tw, 0.5 - from_edge);
        sheet.rect(x + w / 2 - off, hy, hole, hole, HOLLOW);
        sheet.rect(x + w / 2 + off - hole, hy, hole, hole, HOLLOW);
    }
}

fn reel(sheet: &mut Sheet, (cx, cy): (i32, i32), hub: i32, wound: i32, turn: u8, clip: [i32; 4]) {
    let r = hub as f32;
    for (x, y) in (-wound..=wound).flat_map(|y| (-wound..=wound).map(move |x| (x, y))) {
        let (px, py) = (cx + x, cy + y);
        let d = ((x * x + y * y) as f32).sqrt();
        if px < clip[0] || px >= clip[2] || py < clip[1] || py >= clip[3] || d > wound as f32 + 0.3 {
            continue;
        }
        let c = if d > r + 0.3 {
            if d > wound as f32 - 0.8 {
                BROWN
            } else if d.round() as i32 % 4 != 0 {
                ink(0x3c2a22)
            } else {
                ink(0x48342a)
            }
        } else if d > r - 2.0 {
            PAPER
        } else {
            let spoke = ((y as f32).atan2(x as f32).to_degrees() + f32::from(turn) * 15.0).rem_euclid(60.0);
            if d > r * 0.4 && !(13.0..=47.0).contains(&spoke) { PAPER } else { HOLLOW }
        };
        sheet.rect(px, py, 1, 1, c);
    }
}

/// The place of a tape that is not there.
pub fn draw_missing(sheet: &mut Sheet, [x, y, w, h]: [i32; 4]) {
    let c = sheet::DIM;
    for i in (0..w).filter(|i| i % 6 < 3) {
        sheet.rect(x + i, y, 1, 1, c);
        sheet.rect(x + i, y + h - 1, 1, 1, c);
    }
    for j in (0..h).filter(|j| j % 6 < 3) {
        sheet.rect(x, y + j, 1, 1, c);
        sheet.rect(x + w - 1, y + j, 1, 1, c);
    }
    for side in [-1.0, 1.0] {
        for step in 0..12 {
            let a = (step as f32 * 30.0).to_radians();
            let px = (x + w / 2) as f32 + side * w as f32 * 0.18 + 5.0 * a.cos();
            let py = (y + h / 2) as f32 + 5.0 * a.sin();
            sheet.rect(px.round() as i32, py.round() as i32, 1, 1, c);
        }
    }
}
