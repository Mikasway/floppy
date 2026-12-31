//! The tracks of a tape, on the boombox's green screen in large: five at a time.

use super::boombox::RED;
use super::lcd::{self, LIT, UNLIT};
use super::sheet::{cut, ink, mix, width, Ink, Sheet, At, OUTLINE, SHADOW, SMALL, TITLE, WHITE};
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
    /// How many tracks, and how long once it is known.
    pub count: String,
    pub total: Option<String>,
    /// The ones on the screen, and which of them is chosen.
    pub rows: Vec<Row>,
    pub chosen: usize,
    /// For how long, in milliseconds: a long title goes by.
    pub chosen_ms: u64,
    /// The first of `rows` in the whole tape, and its number of tracks.
    pub of: (usize, usize),
}

/// Tracks on the screen.
pub const ROWS: usize = 5;
const PITCH: i32 = 24;
const TALL: i32 = 170;
/// The green screen in its shell.
const SCREEN: (i32, i32) = (14, 13);
const SCREEN_TALL: i32 = 128;
/// The letters of the chosen row, whose ground is the other rows' ink.
const CHOSEN: Ink = ink(0xb8dc74);

/// Left side and width of the green screen, on a screen `w` wide.
fn screen(w: i32) -> (i32, i32) {
    let wide = (w - 28).min(332) - 2 * SCREEN.0;
    ((w - wide) / 2, wide)
}

impl ListView {
    /// The columns of the titles: where they start and how wide they are.
    fn column(&self, w: i32) -> (i32, i32) {
        let (x, wide) = screen(w);
        let left = x + if self.of.1 > 99 { 36 } else { 30 };
        (left, x + wide - 12 - self.longest() - 28 - 6 - left)
    }

    /// The widest of the lengths in sight.
    fn longest(&self) -> i32 {
        self.rows.iter().map(|r| width(TITLE, &r.length)).max().unwrap_or(0).max(28)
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
    let w = sheet.w;
    let (x, wide) = screen(w);
    let top = room.inset + 32;
    shell(sheet, x - SCREEN.0, top, wide + 2 * SCREEN.0, view);
    let y = top + SCREEN.1;
    lcd::draw(sheet, x, y, wide, SCREEN_TALL);
    let (left, long) = view.column(w);
    let end = x + wide - 12;
    for (i, row) in view.rows.iter().enumerate() {
        let y = y + 5 + PITCH * i as i32;
        let chosen = i == view.chosen;
        if chosen {
            sheet.rect(x + 4, y, wide - 8, 21, LIT);
        }
        let c = if chosen { CHOSEN } else { LIT };
        sheet.flat(TITLE, &row.number.to_string(), x + 12, y + 7, c, 0..w);
        match chosen {
            true => sheet.flat(TITLE, &row.title, left - view.scrolled(w), y + 7, c, left..left + long),
            false => sheet.flat(TITLE, &cut(TITLE, &row.title, long), left, y + 7, c, 0..w),
        }
        sheet.flat(TITLE, &row.length, end - width(TITLE, &row.length), y + 7, c, 0..w);
        for (b, up) in (0..).zip(row.bars.into_iter().flatten()) {
            for dash in 1..=(i32::from(up) * 6 + 4) / 8 {
                sheet.rect(end - view.longest() - 28 + b * 4, y + 16 - dash * 2, 3, 1, c);
            }
        }
    }
    let (first, n) = view.of;
    let shown = view.rows.len();
    if n > shown {
        let h = SCREEN_TALL - 10;
        let thumb = (h * shown as i32 / n as i32).max(8);
        let down = (h - thumb) * first as i32 / (n - shown) as i32;
        sheet.rect(x + wide - 3, y + 5, 2, h, UNLIT);
        sheet.rect(x + wide - 3, y + 5 + down, 2, thumb, LIT);
    }
}

/// The boombox's own plastic around the screen, and what the whole tape has under it.
fn shell(sheet: &mut Sheet, x: i32, y: i32, w: i32, view: &ListView) {
    let light = mix(RED, [255, 220, 190], 0.45);
    let (shade, dark) = (mix(RED, [20, 0, 30], 0.35), mix(RED, [12, 0, 24], 0.62));
    for j in 0..5 {
        sheet.rect(x - 2 + j * 2, y + TALL + j, w + 4 - 4 * j, 1, SHADOW);
    }
    sheet.round2(x - 2, y - 2, w + 4, TALL + 4, OUTLINE);
    sheet.round2(x - 1, y - 1, w + 2, TALL + 2, dark);
    sheet.round2(x, y, w, TALL, RED);
    sheet.rect(x + 2, y, w - 4, 2, light);
    sheet.rect(x, y + 2, 2, TALL - 6, light);
    sheet.rect(x + 2, y + TALL - 3, w - 4, 3, shade);
    sheet.dither(x + 3, y + TALL - 9, w - 6, 6, shade, 2);
    for i in 0..12 {
        sheet.rect(x + 16 + i * 6, y + 150, 3, 10, dark);
        sheet.rect(x + w - 86 + i * 6, y + 150, 3, 10, dark);
    }
    let whole = match &view.total {
        Some(total) => format!("{}  -  {total}", view.count),
        None => view.count.clone(),
    };
    sheet.text(SMALL, &whole, x + w / 2, y + 152, mix(RED, WHITE, 0.8), At::Centre);
}
