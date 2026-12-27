//! The player: the tape turning, what is heard, how far it is and what the buttons do. While it
//! plays the slot bar goes down off the screen, and its room is given back to the three floors.

use super::cassette::{self, Reels};
use super::list_view::gone_by;
use super::sheet::{cut, width, Ink, Sheet, At, DIM, EDGE, GOLD, GOLD_SHADE, INK, SMALL, TALL, TITLE};
use super::{button, Room, BAR};
use crate::bitmaps::ButtonLegend;
use crate::i18n::tr;
use crate::shelf::HEART_INK;

/// What follows the last track of a tape, or the one that ends.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Repeat {
    Off,
    All,
    One,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerView {
    /// The track's place on its tape, from one, and how many there are.
    pub of: (usize, usize),
    pub title: String,
    /// For how long it has been up, in milliseconds: a long one goes by.
    pub title_ms: u64,
    pub artist: String,
    pub name: String,
    pub reels: Reels,
    pub playing: bool,
    /// The bars out of eight, from the lows to the highs.
    pub levels: Vec<u8>,
    /// Steps of the gauge that are lit, of [`VOLUMES`].
    pub volume: u8,
    pub at: String,
    pub length: String,
    /// How much of the track has gone by, in thousandths.
    pub done: u16,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// How far down the slot bar is, of [`BAR`].
    pub out: i32,
}

pub const VOLUMES: u8 = 15;

/// The screen's middle where all of it stands: wider would only part things.
const WIDEST: i32 = 360;
const TEAL: Ink = [0x5f, 0xa3, 0x9a];
const UNLIT: Ink = [0x26, 0x26, 0x2b];
const TO_COME: Ink = [0x2c, 0x2c, 0x30];

/// Where the tape, its title and the frame of the bars stand on a screen `w` wide.
struct Place {
    left: i32,
    right: i32,
    tape: [i32; 3],
    /// The column beside the tape: its start and its width.
    x: i32,
    w: i32,
}

impl Place {
    fn on(w: i32) -> Place {
        let wide = w.min(WIDEST);
        let left = (w - wide) / 2;
        let tape = if wide == WIDEST { [170, 106, 30] } else { [150, 94, 35] };
        let x = left + 11 + tape[0] + 12;
        Place { left, right: left + wide, tape, x, w: left + wide - 11 - x }
    }
}

impl PlayerView {
    /// The part of the title that has gone by, on a screen `w` wide.
    pub fn scrolled(&self, w: i32) -> i32 {
        let room = Place::on(w).w;
        match width(TALL, &self.title) <= room {
            true => 0,
            false => gone_by(&self.title, room, self.title_ms),
        }
    }
}

pub fn draw(sheet: &mut Sheet, room: &Room, view: &PlayerView) {
    let place = Place::on(sheet.w);
    let down = |all: i32| room.inset + (2 * all * view.out + BAR) / (2 * BAR);
    let (top, middle, foot) = (down(8), down(16), down(21));
    let (left, right) = (place.left, place.right);
    let [tw, th, ty] = place.tape;
    cassette::draw(sheet, [left + 11, top + ty, tw, th], &view.name, view.reels);
    beside(sheet, &place, top, view);

    // How far it is.
    button(sheet, ButtonLegend::Left, left + 11, middle + 144 - 8);
    button(sheet, ButtonLegend::Right, right - 24, middle + 144 - 8);
    sheet.text(TITLE, &view.at, left + 29, middle + 147, INK, At::Left);
    sheet.text(TITLE, &view.length, right - 29, middle + 147, DIM, At::Right);
    let times = ["00:00", &view.at, &view.length].map(|t| width(TITLE, t));
    let from = 29 + times.into_iter().max().unwrap_or(0) + 8;
    let cells = (right - left - 2 * from - 5) / 5;
    let (w, lit) = (cells * 5 + 5, cells * i32::from(view.done));
    let x = left + (right - left - w) / 2;
    sheet.frame(x, middle + 144, w, 13);
    for i in 0..cells {
        let c = match lit - i * 1000 {
            1000.. => GOLD,
            1.. => GOLD_SHADE,
            _ => TO_COME,
        };
        sheet.rect(x + 3 + i * 5, middle + 147, 4, 7, c);
    }

    // The other buttons.
    let y = foot + 178;
    button(sheet, ButtonLegend::L1, left + 11, y - 8);
    skip(sheet, left + 37, y + 3, false);
    button(sheet, ButtonLegend::R1, right - 32, y - 8);
    skip(sheet, right - 48, y + 3, true);
    let say = |word: &str| tr(word).into_owned();
    let of = |all: &[&str]| all.iter().map(|word| width(SMALL, &tr(word))).max().unwrap_or(0);
    let (one, two) = (of(&["Shuffle", "On", "Off"]), of(&["Repeat", "1 track", "All", "Off"]));
    let gap = (right - left - 2 * 48 - 34 - one - two) / 3;
    let shuffle = if view.shuffle { "On" } else { "Off" };
    let repeat = match view.repeat {
        Repeat::Off => "Off",
        Repeat::All => "All",
        Repeat::One => "1 track",
    };
    let first = left + 48 + gap;
    for (key, x, name, value) in [
        (ButtonLegend::X, first, "Shuffle", shuffle),
        (ButtonLegend::Y, first + 17 + one + gap, "Repeat", repeat),
    ] {
        button(sheet, key, x, y - 8);
        sheet.text(SMALL, &say(name), x + 17, y - 1, INK, At::Left);
        let ink = if value == "Off" { DIM } else { GOLD };
        sheet.text(SMALL, &say(value), x + 17, y + 9, ink, At::Left);
    }
}

/// Beside the tape: whose it is, what is heard, how loud.
fn beside(sheet: &mut Sheet, place: &Place, top: i32, view: &PlayerView) {
    let (x, w) = (place.x, place.w);
    if width(TALL, &view.title) <= w {
        sheet.text(TALL, &view.title, x, top + 34, INK, At::Left);
    } else {
        sheet.text_in(TITLE, &view.title, x - view.scrolled(sheet.w), top + 34, INK, x..x + w + 1);
    }
    let artist = Some((&view.artist, INK)).filter(|(a, _)| !a.is_empty());
    for (i, (line, ink)) in (0..).zip(artist.into_iter().chain([(&view.name, DIM)])) {
        sheet.text(SMALL, &cut(SMALL, line, w), x, top + 51 + 11 * i, ink, At::Left);
    }
    sheet.frame(x, top + 75, w, 40);
    if view.playing {
        let n = (w - 7) / 8;
        let first = x + (w - (n * 8 - 1)) / 2;
        let bands = view.levels.len();
        for i in 0..n as usize {
            // Fewer bars than bands: some stand for two, by the louder.
            let from = i * bands / n as usize;
            let to = ((i + 1) * bands / n as usize).max(from + 1).min(bands);
            let up = view.levels[from.min(to)..to].iter().max().copied().unwrap_or(0);
            for row in 0..8 {
                let c = match row {
                    row if row >= up => UNLIT,
                    7 => HEART_INK,
                    5 | 6 => GOLD,
                    _ => TEAL,
                };
                sheet.rect(first + i as i32 * 8, top + 107 - i32::from(row) * 4, 7, 3, c);
            }
        }
    } else {
        sheet.text(TALL, &tr("Pause"), x + w / 2, top + 90, GOLD, At::Centre);
    }
    button(sheet, ButtonLegend::Down, x, top + 121 - 8);
    button(sheet, ButtonLegend::Up, x + 15, top + 121 - 8);
    let gauge = x + w - i32::from(VOLUMES) * 4 + 1;
    for i in 0..i32::from(VOLUMES) {
        let h = 2 + i * 3 / 5;
        let c = if i < i32::from(view.volume) { GOLD } else { EDGE };
        sheet.rect(gauge + i * 4, top + 132 - h, 3, h, c);
    }
    let word = tr("Volume");
    if gauge - (x + 33) > width(SMALL, &word) + 4 {
        sheet.text(SMALL, &word, x + 32, top + 125, DIM, At::Left);
    }
}

/// To the track before or after: two arrows and the wall they stop at.
fn skip(sheet: &mut Sheet, x: i32, y: i32, after: bool) {
    for (o, i) in [0, 5].into_iter().flat_map(|o| (0..4).map(move |i| (o, i))) {
        let at = if after { x + o + i } else { x + 2 + o + 3 - i };
        sheet.rect(at, y + i, 1, 8 - 2 * i, INK);
    }
    sheet.rect(if after { x + 10 } else { x }, y, 1, 8, INK);
}
