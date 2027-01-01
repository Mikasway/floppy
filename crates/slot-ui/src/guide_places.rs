//! The places of a guide the player jumps to: its chapters, and the page marked.

use super::*;
use crate::icon::CHECK_INK;

const NOTCH_W: f32 = 9.0;
const NOTCH_H: f32 = 4.0;
/// The flag beside the marked line, in the margin of the page.
const FLAG: [f32; 2] = [4.0, 6.0];

impl Guide {
    pub fn has_chapters(&self) -> bool {
        !self.chapters.is_empty()
    }

    /// To the chapter after the top of the page, or to the one before it. False when there is
    /// none, or when the page is already as far as it goes.
    pub fn chapter(&mut self, by: isize, canvas: Canvas) -> bool {
        let (line, from) = self.anchor();
        let inside = from > 0 && self.wrap;
        let to = match by > 0 {
            true => self.chapters.iter().find(|c| **c > line),
            false => self.chapters.iter().rev().find(|c| **c < line || (**c == line && inside)),
        };
        to.copied().is_some_and(|to| self.go_to(to, canvas))
    }

    pub fn has_mark(&self) -> bool {
        self.mark.is_some()
    }

    /// Marks the line at the top of the page, or takes the mark away when it is there already.
    pub fn toggle_mark(&mut self) {
        let (line, _) = self.anchor();
        self.mark = (self.mark != Some(line)).then_some(line);
    }

    /// False without a mark.
    pub fn go_to_mark(&mut self, canvas: Canvas) -> bool {
        let Some(mark) = self.mark else {
            return false;
        };
        self.go_to(mark, canvas);
        true
    }

    fn go_to(&mut self, line: u32, canvas: Canvas) -> bool {
        let before = self.line;
        self.line = self.row_of(line);
        self.col = 0;
        self.clamp(canvas);
        self.line != before
    }

    /// The row the line of the file starts at.
    fn row_of(&self, line: u32) -> usize {
        match self.wrap {
            true => self.wrapped.partition_point(|r| r.line < line),
            false => line as usize,
        }
    }

    /// Where the mark is: on the bar, and beside its line when the page shows it.
    pub(super) fn draw_mark(&self, canvas: Canvas, out: &mut Vec<Draw>) {
        let Some(mark) = self.mark else {
            return;
        };
        let (at, rows) = (self.row_of(mark), self.rows(canvas));
        let (_, y, _, h) = page_box(canvas);
        let colour = [CHECK_INK[0], CHECK_INK[1], CHECK_INK[2], 255].map(|c| f32::from(c) / 255.0);
        if self.count() > rows {
            let down = (h as f32 - NOTCH_H) * (at as f32 / self.count() as f32).min(1.0);
            let (x, y) = (canvas.w - BAR_X - (BAR_W + NOTCH_W) / 2.0, (y + down).round());
            out.push(Draw::Rect { x: x.round(), y, w: NOTCH_W, h: NOTCH_H, colour });
        }
        if let Some(row) = at.checked_sub(self.line).filter(|row| *row < rows) {
            let line_h = cell(self.px()).1;
            let y = y + row as f32 * line_h;
            out.push(Draw::Rect { x: FLAG[0], y, w: FLAG[1], h: line_h, colour });
        }
    }
}
