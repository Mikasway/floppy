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
        for (d, c) in [(1, BLACK), (0, ink)] {
            for (x, y) in &dots {
                self.rect(x + d, y + d, 1, 1, c);
            }
        }
    }

    /// A line in the middle at the largest size that holds it, cut at the smallest.
    pub fn title(&mut self, line: &str, room: i32, y: i32) {
        let face = best(line, room);
        self.text(face, &cut(face, line, room), self.w / 2, y, INK, At::Centre);
    }

    /// The arrow beside the chosen row, as tall as its capitals.
    pub fn pointer(&mut self, x: i32, y: i32) {
        for j in 0..8 {
            let c = if j == 7 { GOLD_SHADE } else { GOLD };
            self.rect(x, y + j, 1 + j.min(7 - j), 1, c);
        }
    }
}
