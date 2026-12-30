//! What the music screens are drawn on: a picture of half the canvas, a pixel of it for each
//! square of the pixel style, in both styles. Names keep their letters: one with a letter the
//! bitmap fonts lack is set whole in the normal font, on the same squares.

use std::ops::Range;

pub use crate::lettering::Face;
use crate::lettering::{self, Size};
use crate::text;

pub type Ink = [u8; 3];

pub const WHITE: Ink = [0xff; 3];
pub const INK: Ink = [0xf6, 0xf4, 0xef];
pub const DIM: Ink = crate::quick_menu::DIM_INK;
pub const GOLD: Ink = crate::icon::CHECK_INK;
pub const GOLD_SHADE: Ink = crate::icon::CHECK_SHADE;
pub const BLACK: Ink = [0; 3];
/// The dark line around the things of the scene, and what they throw on the ground.
pub const OUTLINE: Ink = ink(0x121018);
pub const SHADOW: Ink = ink(0x08040e);
/// A label's paper, a sleeve's.
pub const PAPER: Ink = ink(0xf7edd0);
pub const NIGHT: Ink = [0x1d, 0x28, 0x38];
pub const RECESS: Ink = [0x1a, 0x1a, 0x1d];
pub const EDGE: Ink = [0x4d, 0x4d, 0x57];

/// The titles' letters, the menus', the small words'.
pub const TALL: Face = Face::Tall;
pub const TITLE: Face = Face::Title;
pub const SMALL: Face = Face::Small;

#[derive(Copy, Clone, PartialEq)]
pub enum At {
    Left,
    Centre,
    Right,
}

pub struct Sheet {
    pub w: i32,
    pub h: i32,
    pub rgba: Vec<u8>,
}

fn one(face: Face) -> Size {
    Size { face, scale: 1 }
}

fn pixel(line: &str) -> bool {
    line.chars().all(|c| c == ' ' || lettering::has_glyph(TITLE, c))
}

/// The normal font's size whose capitals are as tall as `face`'s. Under ten it can't be read.
fn soft_px(face: Face) -> f32 {
    (one(face).cap_px() as f32 / 0.714).max(10.0)
}

/// From the first letter to the last, the shadow left out.
pub fn width(face: Face, line: &str) -> i32 {
    let line = line.to_uppercase();
    match text::plain_font().filter(|_| !pixel(&line)) {
        Some(font) => line.chars().map(|c| font.metrics(c, soft_px(face)).advance_width.ceil() as i32).sum(),
        None => lettering::pen_px(one(face), &line) as i32,
    }
}

/// `line`, or as many of its letters as fit `room` with three dots.
pub fn cut(face: Face, line: &str, room: i32) -> String {
    if width(face, line) <= room {
        return line.to_string();
    }
    let ends: Vec<usize> = line.char_indices().map(|(i, _)| i).collect();
    let dotted = |n: usize| format!("{}...", line[..ends[n]].trim_end());
    let n = ends.partition_point(|end| width(face, &format!("{}...", line[..*end].trim_end())) <= room);
    dotted(n.saturating_sub(1))
}

/// The largest of the faces `line` fits `room` in, the smallest if none.
pub fn best(line: &str, room: i32) -> Face {
    [TALL, TITLE].into_iter().find(|f| width(*f, line) <= room).unwrap_or(SMALL)
}

pub const fn ink(rgb: u32) -> Ink {
    [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8]
}

pub fn mix(a: Ink, b: Ink, t: f32) -> Ink {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8)
}

impl Sheet {
    pub fn new(w: i32, h: i32) -> Sheet {
        Sheet { w, h, rgba: vec![0; (w * h * 4) as usize] }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Ink) {
        self.veil(x, y, w, h, [c[0], c[1], c[2], 255]);
    }

    /// A rectangle in the place of what is there, seen through as much as it says.
    pub fn veil(&mut self, x: i32, y: i32, w: i32, h: i32, c: [u8; 4]) {
        let (left, right) = (x.max(0), (x + w).min(self.w));
        for yy in y.max(0)..(y + h).min(self.h) {
            for xx in left..right {
                let i = ((yy * self.w + xx) * 4) as usize;
                self.rgba[i..i + 4].copy_from_slice(&c);
            }
        }
    }

    /// A rectangle without its four corners.
    pub fn round(&mut self, x: i32, y: i32, w: i32, h: i32, c: Ink) {
        self.rect(x + 1, y, w - 2, h, c);
        self.rect(x, y + 1, w, h - 2, c);
    }

    /// The same with its corners cut one square more.
    pub fn round2(&mut self, x: i32, y: i32, w: i32, h: i32, c: Ink) {
        self.rect(x + 2, y, w - 4, h, c);
        self.rect(x + 1, y + 1, w - 2, h - 2, c);
        self.rect(x, y + 2, w, h - 4, c);
    }

    /// One square in `every`, on slanted lines.
    pub fn dither(&mut self, x: i32, y: i32, w: i32, h: i32, c: Ink, every: i32) {
        for (i, j) in (y..y + h).flat_map(|j| (x..x + w).map(move |i| (i, j))) {
            if (i + j) % every == 0 {
                self.rect(i, j, 1, 1, c);
            }
        }
    }

    pub fn disc(&mut self, cx: i32, cy: i32, r: i32, c: Ink) {
        let edge = (r as f32 + 0.3).powi(2);
        for (x, y) in (-r..=r).flat_map(|y| (-r..=r).map(move |x| (x, y))) {
            if (x * x + y * y) as f32 <= edge {
                self.rect(cx + x, cy + y, 1, 1, c);
            }
        }
    }

    /// From one square to the other, `t` squares thick.
    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), c: Ink, t: i32) {
        let n = (to.0 - from.0).abs().max((to.1 - from.1).abs()).max(1);
        let at = |a: i32, b: i32, i: i32| (a as f32 + ((b - a) * i) as f32 / n as f32).round_ties_even() as i32;
        for i in 0..=n {
            self.rect(at(from.0, to.0, i), at(from.1, to.1, i), t, t, c);
        }
    }

    /// The square as it is, `t` of the way to `c`.
    pub fn tint(&mut self, x: i32, y: i32, c: Ink, t: f32) {
        let i = ((y * self.w + x) * 4) as usize;
        let was = [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]];
        self.rect(x, y, 1, 1, mix(was, c, t));
    }

    /// What is drawn on another sheet of this size, within `[left, top, right, bottom]`.
    pub fn paste(&mut self, other: &Sheet, clip: [i32; 4]) {
        for (x, y) in (clip[1].max(0)..clip[3].min(self.h)).flat_map(|y| (clip[0].max(0)..clip[2].min(self.w)).map(move |x| (x, y))) {
            let i = ((y * self.w + x) * 4) as usize;
            if other.rgba[i + 3] == 255 {
                self.rgba[i..i + 4].copy_from_slice(&other.rgba[i..i + 4]);
            }
        }
    }

    /// Two lines around what is drawn within `[left, top, right, bottom]`: gold, then its shade.
    pub fn outline(&mut self, [left, top, right, bottom]: [i32; 4]) {
        for c in [GOLD, GOLD_SHADE] {
            let solid = |x: i32, y: i32| {
                (0..self.w).contains(&x) && (0..self.h).contains(&y) && self.rgba[((y * self.w + x) * 4 + 3) as usize] == 255
            };
            let ring: Vec<_> = (top..bottom)
                .flat_map(|y| (left..right).map(move |x| (x, y)))
                .filter(|&(x, y)| !solid(x, y) && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(i, j)| solid(x + i, y + j)))
                .collect();
            ring.into_iter().for_each(|(x, y)| self.rect(x, y, 1, 1, c));
        }
    }

    /// A light ink on a light ground: `line` without its shadow, in the one ink.
    pub fn flat(&mut self, face: Face, line: &str, x: i32, y: i32, ink: Ink, at: At) {
        let mut letters = Sheet::new(self.w, self.h);
        letters.text(face, line, x, y, NIGHT, at);
        for p in letters.rgba.chunks_exact_mut(4).filter(|p| p[3] == 255) {
            p[..3].copy_from_slice(&ink);
        }
        self.paste(&letters, [0, 0, self.w, self.h]);
    }

    /// A black line, a grey one, the dark inside.
    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32) {
        for (d, c) in [BLACK, EDGE, RECESS].into_iter().enumerate() {
            let d = d as i32;
            self.rect(x + d, y + d, w - 2 * d, h - 2 * d, c);
        }
    }

    /// `line` with its capitals' top at `y`; `x` is its start, its middle or its end.
    pub fn text(&mut self, face: Face, line: &str, x: i32, y: i32, ink: Ink, at: At) {
        let w = width(face, line);
        let x = match at {
            At::Left => x,
            At::Centre => x - (w + 1) / 2,
            At::Right => x - w,
        };
        self.text_in(face, line, x, y, ink, 0..self.w);
    }

    /// The same from its start, and only what of it is in the columns `clip`.
    pub fn text_in(&mut self, face: Face, line: &str, x: i32, y: i32, ink: Ink, clip: Range<i32>) {
        let line = line.to_uppercase();
        let (w, h) = (self.w as u32, self.h as u32);
        if pixel(&line) {
            lettering::draw_at(&mut self.rgba, (w, h), &line, one(face), ink, (x, y), clip);
            return;
        }
        let Some(font) = text::plain_font() else {
            return;
        };
        let foot = y + one(face).cap_px() as i32;
        let mut dots = Vec::new();
        let mut pen = x;
        for c in line.chars() {
            let (m, cov) = font.rasterize(c, soft_px(face));
            let top = foot - m.height as i32 - m.ymin;
            for (i, _) in cov.iter().enumerate().filter(|(_, a)| **a >= 110) {
                dots.push((pen + m.xmin + (i % m.width) as i32, top + (i / m.width) as i32));
            }
            pen += m.advance_width.ceil() as i32;
        }
        dots.retain(|(x, _)| clip.contains(x));
        // A dark ink has no shadow, as in the bitmap fonts.
        for (d, c) in [(1, BLACK), (0, ink)].into_iter().skip(usize::from(!lettering::light(ink))) {
            for (x, y) in &dots {
                self.rect(x + d, y + d, 1, 1, c);
            }
        }
    }
}
