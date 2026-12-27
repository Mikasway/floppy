//! The tracks of a tape: six at a time, the tape itself beside them.

use super::cassette::{self, Reels};
use super::sheet::{cut, width, Sheet, At, DIM, GOLD, INK, SMALL, TITLE};
use super::Room;

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub number: usize,
    pub title: String,
    pub length: String,
    /// The bars of the one in the player, out of eight; flat when it is paused.
    pub bars: Option<[u8; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListView {
    pub name: String,
    pub reels: Reels,
    /// Whose it is when it is somebody's, how much of it there is.
    pub artist: String,
    pub lines: Vec<String>,
    /// The ones on the screen, and which of them is chosen.
    pub rows: Vec<Row>,
    pub chosen: usize,
    /// For how long, in milliseconds: a long title goes by.
    pub chosen_ms: u64,
    /// The chosen one's place in the whole tape, and its number of tracks.
    pub of: (usize, usize),
}

/// The titles' column and the end of the lengths'.
const LEFT: i32 = 106;
const TOP: i32 = 36;
const PITCH: i32 = 24;

impl ListView {
    /// The columns of the titles: where they start and how wide they are.
    fn column(&self, w: i32) -> (i32, i32) {
        let digits = if self.of.1 > 99 { "000" } else { "00" };
        let left = LEFT + width(TITLE, digits) + 6;
        let longest = self.rows.iter().map(|r| width(TITLE, &r.length)).max().unwrap_or(0);
        (left, w - 16 - longest.max(width(TITLE, "00:00")) - 8 - left)
    }

    /// The part of the chosen title that has gone by, on a screen `w` wide.
    pub fn scrolled(&self, w: i32) -> i32 {
        self.rows.get(self.chosen).map_or(0, |r| gone_by(&r.title, self.column(w).1, self.chosen_ms))
    }
}

/// The part of a title too long for `room` that has gone by after `ms`: there and back, with a
/// rest at each end.
pub fn gone_by(title: &str, room: i32, ms: u64) -> i32 {
    const PAUSE_MS: u64 = 850;
    const STEP_MS: u64 = 50;
    let over = (width(TITLE, title) - room).max(0) as u64;
    let half = PAUSE_MS + over * STEP_MS;
    let at = ms % (2 * half);
    let gone = (at % half).saturating_sub(PAUSE_MS) / STEP_MS;
    (if at < half { gone } else { over - gone }) as i32
}

pub fn draw(sheet: &mut Sheet, room: &Room, view: &ListView) {
    let (w, top) = (sheet.w, room.inset);
    cassette::draw(sheet, [11, top + 34, 76, 48], &view.name, view.reels);
    let artist = Some(&view.artist).filter(|a| !a.is_empty()).map(|a| (a, INK));
    let lines = artist.into_iter().chain(view.lines.iter().map(|l| (l, DIM)));
    for (i, (line, ink)) in (0..).zip(lines) {
        sheet.text(SMALL, &cut(SMALL, line, 78), 10, top + 92 + 11 * i, ink, At::Left);
    }
    let (left, wide) = view.column(w);
    for (i, row) in view.rows.iter().enumerate() {
        let y = top + TOP + PITCH * i as i32;
        let chosen = i == view.chosen;
        let ink = match (chosen, row.bars) {
            (true, _) => GOLD,
            (false, Some(_)) => INK,
            (false, None) => DIM,
        };
        if chosen {
            sheet.pointer(LEFT - 9, y);
        }
        match row.bars {
            Some(bars) => {
                for (b, h) in (0..).zip(bars) {
                    sheet.rect(LEFT + 1 + b * 4, y + 8 - i32::from(h), 3, i32::from(h), GOLD);
                }
            }
            None => sheet.text(TITLE, &format!("{:02}", row.number), LEFT, y, ink, At::Left),
        }
        sheet.text(TITLE, &row.length, w - 16, y, ink, At::Right);
        if chosen {
            let from = left - view.scrolled(w);
            sheet.text_in(TITLE, &row.title, from, y, ink, left..left + wide);
        } else {
            sheet.text(TITLE, &cut(TITLE, &row.title, wide), left, y, ink, At::Left);
        }
    }
    let (at, n) = view.of;
    let shown = view.rows.len();
    if n > shown {
        let h = PITCH * shown as i32 - 16;
        let thumb = (h * shown as i32 / n as i32).max(8);
        let down = (h - thumb) * at as i32 / (n as i32 - 1);
        sheet.rect(w - 8, top + TOP, 2, h, [0x2c, 0x2c, 0x30]);
        sheet.rect(w - 8, top + TOP + down, 2, thumb, INK);
    }
}
