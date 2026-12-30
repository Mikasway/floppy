//! The tracks of a tape, on the paper of its sleeve: four at a time, the tape itself beside them.

use super::cassette::{self, Reels};
use super::sheet::{cut, ink, width, Ink, Sheet, At, INK, NIGHT, OUTLINE, PAPER, SHADOW, SMALL, TITLE};
use super::Room;
use crate::i18n::tr;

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
    /// Whose it is when it is somebody's, how many tracks, and how long once it is known.
    pub artist: String,
    pub count: String,
    pub total: Option<String>,
    /// The ones on the screen, and which of them is chosen.
    pub rows: Vec<Row>,
    pub chosen: usize,
    /// For how long, in milliseconds: a long title goes by.
    pub chosen_ms: u64,
    /// The chosen one's place in the whole tape, and its number of tracks.
    pub of: (usize, usize),
}

const TOP: i32 = 34;
const PITCH: i32 = 28;
const TALL: i32 = 158;
const NUMBER: Ink = ink(0xe0683c);

/// Where the tape, the lines under it and the paper stand on a screen `w` wide.
struct Place {
    tape: [i32; 3],
    paper: i32,
    wide: i32,
}

impl Place {
    fn on(w: i32) -> Place {
        match w < 360 {
            true => Place { tape: [8, 100, 61], paper: 118, wide: 192 },
            false => Place { tape: [(w - 360) / 2 + 12, 112, 69], paper: (w - 360) / 2 + 136, wide: 212 },
        }
    }
}

impl ListView {
    /// The columns of the titles: where they start and how wide they are.
    fn column(&self, w: i32) -> (i32, i32) {
        let place = Place::on(w);
        let left = if self.of.1 > 99 { 33 } else { 27 };
        let longest = self.rows.iter().map(|r| width(SMALL, &r.length)).max().unwrap_or(0).max(20);
        (place.paper + left, place.wide - 9 - longest - 16 - left)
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
    let Place { tape: [tx, tw, th], paper, wide } = Place::on(sheet.w);
    let top = room.inset;
    sleeve(sheet, paper, top + 30, wide, view);
    let w = sheet.w;
    let (left, long) = view.column(w);
    for (i, row) in view.rows.iter().enumerate() {
        let y = top + 30 + TOP + PITCH * i as i32;
        let chosen = i == view.chosen;
        if chosen {
            let marker = ink(0xffd968);
            sheet.rect(paper + 7, y + 1, wide - 14, 21, marker);
            sheet.rect(paper + 5, y + 3, wide - 10, 17, marker);
            sheet.rect(paper + 9, y + 19, wide - 20, 2, ink(0xf2c03c));
        }
        let number = if chosen { ink(0xa83c18) } else { NUMBER };
        match row.bars {
            Some(bars) => {
                for (b, h) in (0..).zip(bars) {
                    sheet.rect(paper + 10 + b * 4, y + 15 - i32::from(h), 3, i32::from(h), number);
                }
            }
            None => sheet.flat(SMALL, &format!("{:02}", row.number), paper + 10, y + 8, number, At::Left),
        }
        if chosen {
            let from = left - view.scrolled(w);
            sheet.text_in(TITLE, &row.title, from, y + 7, NIGHT, left..left + long);
        } else {
            sheet.text(TITLE, &cut(TITLE, &row.title, long), left, y + 7, NIGHT, At::Left);
        }
        let length = if chosen { NIGHT } else { ink(0x6a5f58) };
        sheet.text(SMALL, &row.length, paper + wide - 9, y + 8, length, At::Right);
        sheet.rect(paper + 6, y + 25, wide - 12, 1, ink(0x9db4c4));
    }
    let (at, n) = view.of;
    let shown = view.rows.len();
    if n > shown {
        let h = PITCH * shown as i32 - 4;
        let thumb = (h * shown as i32 / n as i32).max(8);
        let down = (h - thumb) * at as i32 / (n as i32 - 1);
        let x = paper + wide - 5;
        sheet.rect(x, top + 30 + TOP, 2, h, ink(0xdccfac));
        sheet.rect(x, top + 30 + TOP + down, 2, thumb, NUMBER);
    }

    sheet.rect(tx + 4, top + 44 + th + 1, tw, 4, SHADOW);
    cassette::draw(sheet, [tx, top + 44, tw, th], &view.name, view.reels);
    let artist = Some((&view.artist, INK)).filter(|(a, _)| !a.is_empty());
    for (i, (line, ink)) in (0..).zip(artist.into_iter().chain([(&view.count, [0xc2, 0xc0, 0xc8])])) {
        sheet.text(SMALL, &cut(SMALL, line, tw), tx + tw / 2, top + 54 + th + 10 * i, ink, At::Centre);
    }
}

/// The paper, its head in the colours of the tape's label.
fn sleeve(sheet: &mut Sheet, x: i32, y: i32, w: i32, view: &ListView) {
    let [head, second, third] = cassette::stripes(&view.name);
    sheet.rect(x + 4, y + 4, w + 4, TALL + 4, SHADOW);
    sheet.rect(x - 1, y - 1, w + 2, TALL + 2, OUTLINE);
    sheet.rect(x, y, w, TALL, PAPER);
    sheet.rect(x, y + TALL - 3, w, 3, ink(0xcdbf9a));
    sheet.rect(x + w - 2, y, 2, TALL, ink(0xdccfac));
    sheet.rect(x, y, w, 20, head);
    sheet.rect(x, y + 20, w, 5, second);
    sheet.rect(x, y + 25, w, 3, third);
    // The paper's own colour, but on a head nearly as light.
    let [r, g, b] = head.map(u32::from);
    let ink = if r * 3 + g * 6 + b > 1500 { NIGHT } else { PAPER };
    sheet.flat(TITLE, &tr("Side A"), x + 9, y + 6, ink, At::Left);
    if let Some(total) = &view.total {
        sheet.flat(SMALL, total, x + w - 9, y + 7, ink, At::Right);
    }
}
