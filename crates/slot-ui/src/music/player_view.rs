//! The player: the boombox, and under it what the buttons do. It has no slot bar, which would
//! have nothing to do with a radio.

use super::boombox;
use super::cassette::Reels;
use super::list_view::gone_by;
use super::sheet::{width, Sheet, At, DIM, GOLD, INK, SMALL};
use super::{button, Room};
use crate::bitmaps::ButtonLegend;
use crate::i18n::tr;

/// What follows the last track of a tape, or the one that ends.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Repeat {
    Off,
    All,
    One,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerView {
    pub title: String,
    /// For how long it has been up, in milliseconds: a long one goes by.
    pub title_ms: u64,
    pub name: String,
    pub reels: Reels,
    pub playing: bool,
    /// The bars out of eight, from the lows to the highs.
    pub levels: Vec<u8>,
    /// Out of [`VOLUMES`].
    pub volume: u8,
    pub at: String,
    pub length: String,
    /// How much of the track has gone by, in thousandths.
    pub done: u16,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// The door is open and the tape on its way in or out, so many squares over its place.
    pub open: Option<i32>,
}

pub const VOLUMES: u8 = 20;
/// Where the tape is in each of the pictures of its way in.
pub const WAY_IN: [i32; 3] = [62, 28, 0];

impl PlayerView {
    /// The part of the title that has gone by, on a screen `w` wide.
    pub fn scrolled(&self, w: i32) -> i32 {
        gone_by(&self.title, boombox::title_room(w), self.title_ms)
    }
}

pub fn draw(sheet: &mut Sheet, room: &Room, view: &PlayerView) {
    boombox::draw(sheet, room.inset, view);
    // A narrow screen has no room for the word beside L1.
    let narrow = sheet.w < 360;
    let left = if narrow { 0 } else { (sheet.w - 360) / 2 };
    let at = if narrow { [8, 31, 87, 157, 228, 293] } else { [10, 64, 121, 190, 263, 331] }.map(|x| left + x);
    let y = sheet.h - 38;
    let key = |sheet: &mut Sheet, which, x| button(sheet, which, x, y - 7) + 4;
    let end = key(sheet, ButtonLegend::L1, at[0]);
    if !narrow {
        sheet.text(SMALL, &tr("Prev."), end, y + 3, INK, At::Left);
    }
    key(sheet, ButtonLegend::Left, at[1]);
    let end = key(sheet, ButtonLegend::Right, at[1] + 14);
    sheet.text(SMALL, &tr("10 s"), end, y + 3, INK, At::Left);
    let shuffle = if view.shuffle { "On" } else { "Off" };
    let repeat = match view.repeat {
        Repeat::Off => "Off",
        Repeat::All => "All",
        Repeat::One => "1 track",
    };
    for (which, x, name, value) in
        [(ButtonLegend::X, at[2], "Shuffle", shuffle), (ButtonLegend::Y, at[3], "Repeat", repeat)]
    {
        let end = key(sheet, which, x);
        sheet.text(SMALL, &tr(name), end, y - 1, INK, At::Left);
        sheet.text(SMALL, &tr(value), end, y + 8, if value == "Off" { DIM } else { GOLD }, At::Left);
    }
    key(sheet, ButtonLegend::Down, at[4]);
    let end = key(sheet, ButtonLegend::Up, at[4] + 14);
    sheet.text(SMALL, &tr(&format!("Vol. {}", view.volume)), end, y + 3, INK, At::Left);
    key(sheet, ButtonLegend::R1, at[5]);
}

/// The last line: back, off, the menu, and what A does.
pub fn draw_foot(sheet: &mut Sheet, back: bool, menu: bool, ok: Option<&str>) {
    let y = sheet.h - 18;
    let left = ((sheet.w - 360) / 2).max(0);
    let word = |sheet: &mut Sheet, which, x, word: &str| {
        let end = button(sheet, which, x, y - 7) + 4;
        sheet.text(SMALL, word, end, y + 3, INK, At::Left);
        end + width(SMALL, word)
    };
    let mut x = left + 10;
    if back {
        x = word(sheet, ButtonLegend::B, x, &tr("Back")) + 12;
    }
    word(sheet, ButtonLegend::Start, x, &tr("Turn Off"));
    let mut right = sheet.w - left - 10;
    let menu = menu.then(|| tr("Menu"));
    for (which, word) in [(ButtonLegend::A, ok), (ButtonLegend::Menu, menu.as_deref())] {
        let Some(word) = word else {
            continue;
        };
        button(sheet, which, right - 13, y - 7);
        sheet.text(SMALL, word, right - 17, y + 3, INK, At::Right);
        right -= 17 + width(SMALL, word) + 10;
    }
}
