//! A picture drawn in pixels of two, as the wall of collections is: a place on the sheet is a square
//! of four on the screen.

use crate::lettering::{self, Size};
use crate::plate::UndoFace;

/// The screen pixels a pixel of the sheet is wide.
pub(crate) const PX: i32 = 2;

pub(crate) type Ink = [u8; 3];

/// `a` with `t` of `b` in it.
pub(crate) fn mix(a: Ink, b: Ink, t: f32) -> Ink {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8)
}

pub(crate) struct Sheet {
    rgba: Vec<u8>,
    w: i32,
    h: i32,
}

impl Sheet {
    pub fn new(w: i32, h: i32) -> Sheet {
        Sheet { rgba: vec![0; (w * PX * h * PX * 4) as usize], w, h }
    }

    fn at(&self, x: i32, y: i32) -> usize {
        ((y * PX * self.w * PX + x * PX) * 4) as usize
    }

    pub fn px(&mut self, x: i32, y: i32, [r, g, b]: Ink) {
        if !(0..self.w).contains(&x) || !(0..self.h).contains(&y) {
            return;
        }
        for row in 0..PX {
            let i = self.at(x, y) + (row * self.w * PX * 4) as usize;
            for px in self.rgba[i..i + 4 * PX as usize].chunks_exact_mut(4) {
                px.copy_from_slice(&[r, g, b, 0xff]);
            }
        }
    }

    pub fn inked(&self, x: i32, y: i32) -> bool {
        (0..self.w).contains(&x) && (0..self.h).contains(&y) && self.rgba[self.at(x, y) + 3] > 0
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, ink: Ink) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.px(xx, yy, ink);
            }
        }
    }

    /// A rect without its corners.
    pub fn round(&mut self, x: i32, y: i32, w: i32, h: i32, ink: Ink) {
        self.rect(x + 1, y, w - 2, h, ink);
        self.rect(x, y + 1, w, h - 2, ink);
    }

    /// One pixel in two, as on a chessboard.
    pub fn dither(&mut self, x: i32, y: i32, w: i32, h: i32, ink: Ink) {
        for yy in y..y + h {
            for xx in (x..x + w).filter(|xx| (xx + yy) % 2 == 0) {
                self.px(xx, yy, ink);
            }
        }
    }

    /// `line` around the column `cx`, its capitals' top at `y`.
    pub fn line(&mut self, line: &str, size: Size, ink: Ink, cx: i32, y: i32) {
        let half = (lettering::pen_px(size, line) as i32 / PX + 1) / 2;
        let whole = (self.w * PX, self.h * PX);
        let at = ((cx - half) * PX, y * PX);
        lettering::draw_at(&mut self.rgba, (whole.0 as u32, whole.1 as u32), line, size, ink, at, 0..whole.0);
    }

    pub fn done(self) -> UndoFace {
        UndoFace { w: (self.w * PX) as u32, h: (self.h * PX) as u32, rgba: self.rgba }
    }
}
