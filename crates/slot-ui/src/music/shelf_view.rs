//! The shelf of the tapes: the one in front large, those beside it smaller, on a plank.

use super::cassette::{self, Reels};
use super::sheet::{cut, Sheet, At, DIM, INK, SMALL};
use super::Room;

/// A tape on the plank.
#[derive(Clone, Debug, PartialEq)]
pub struct Tape {
    pub name: String,
    /// Its middle, from the screen's; and how far it is on its way back from the front, of 36.
    pub off: i32,
    pub back: i32,
    pub reels: Reels,
}

/// From one tape to the next, and what the ones beside the front lose of its size.
const APART: f32 = 142.0;
const BACK: f32 = 36.0;

impl Tape {
    /// `away`: how many tapes off the front, a part of one while the row moves.
    pub fn at(name: String, away: f32, reels: Reels) -> Tape {
        let back = (away.abs().min(1.0) * BACK).round() as i32;
        Tape { name, off: (away * APART).round() as i32, back, reels }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShelfView {
    /// The back ones first.
    pub tapes: Vec<Tape>,
    pub name: String,
    /// Under the name: whose it is, how much of it there is.
    pub lines: Vec<String>,
}

const PLANK: i32 = 126;

pub fn draw(sheet: &mut Sheet, room: &Room, view: &ShelfView) {
    let (mid, top) = (sheet.w / 2, room.inset);
    let foot = top + PLANK;
    plank(sheet, foot);
    for tape in &view.tapes {
        let (w, h) = (146 - tape.back, 92 - (tape.back * 23 + 18) / 36);
        let x = mid + tape.off - w / 2;
        if x < sheet.w && x + w > 0 {
            cassette::draw(sheet, [x, foot - h, w, h], &tape.name, tape.reels);
        }
    }
    sheet.title(&view.name, sheet.w - 40, top + 142);
    for (i, line) in (0..).zip(&view.lines) {
        let line = cut(SMALL, line, sheet.w - 40);
        sheet.text(SMALL, &line, mid, top + 158 + 11 * i, if i == 0 && view.lines.len() > 1 { INK } else { DIM }, At::Centre);
    }
}

fn plank(sheet: &mut Sheet, y: i32) {
    let w = sheet.w;
    sheet.rect(0, y, w, 1, [0xd0, 0x88, 0x50]);
    sheet.rect(0, y + 1, w, 4, [0x9a, 0x58, 0x34]);
    for x in (9..w).step_by(37) {
        sheet.rect(x, y + 2 + x % 3 % 2, 17, 1, [0x7c, 0x42, 0x28]);
    }
    sheet.rect(0, y + 5, w, 2, [0x5a, 0x2e, 0x1e]);
    sheet.rect(0, y + 7, w, 3, [0x14, 0x1c, 0x2a]);
}
