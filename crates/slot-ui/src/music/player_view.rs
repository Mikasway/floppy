//! The player: the boombox, and under it what the buttons do. It has no slot bar, which would
//! have nothing to do with a radio.

use std::borrow::Cow;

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
    legend(sheet, view);
}

/// From a button to its word, and a round button with that.
const GAP: i32 = 3;
const KEY: i32 = 13 + GAP;

fn narrow(w: i32) -> bool {
    w < 360
}

/// Where the six groups of the legend start and how wide each is, on a screen `w` wide: as far
/// from each other as it lets them. `say`: the words in the player's language.
fn groups(w: i32, say: fn(&str) -> Cow<str>) -> [(i32, i32); 6] {
    let (side, room) = if narrow(w) { (3, w) } else { (8, 360) };
    // The widest a group's words get: no button moves with what it does.
    let widest = |words: &[&str]| words.iter().map(|word| width(SMALL, &say(word))).max().unwrap_or(0);
    let mut volume = widest(&[&format!("Vol. {VOLUMES}")]);
    if narrow(w) {
        // The number is under its word.
        volume -= width(SMALL, &format!(" {VOLUMES}"));
    }
    let shoulder = 13 + 2 + 21;
    let wide = [
        shoulder,
        14 + KEY + widest(&["10 s"]),
        KEY + widest(&["Shuffle", "On", "Off"]),
        KEY + widest(&["Repeat", "Off", "All", "1 track"]),
        14 + KEY + volume,
        shoulder,
    ];
    let spare = room - 2 * side - wide.iter().sum::<i32>();
    let left = (w - room) / 2 + side;
    std::array::from_fn(|i| (left + wide[..i].iter().sum::<i32>() + spare * i as i32 / 5, wide[i]))
}

/// What the buttons do.
fn legend(sheet: &mut Sheet, view: &PlayerView) {
    use ButtonLegend::{Down, Left, Right, Up, L1, R1, X, Y};
    let y = sheet.h - 38;
    let at = groups(sheet.w, tr).map(|(x, _)| x);
    for (which, x) in [
        (Left, at[0]),
        (L1, at[0] + 15),
        (Left, at[1]),
        (Right, at[1] + 14),
        (X, at[2]),
        (Y, at[3]),
        (Down, at[4]),
        (Up, at[4] + 14),
        (R1, at[5]),
        (Right, at[5] + 23),
    ] {
        button(sheet, which, x, y - 7);
    }
    sheet.text(SMALL, &tr("10 s"), at[1] + 14 + KEY, y + 3, INK, At::Left);
    let shuffle = if view.shuffle { "On" } else { "Off" };
    let repeat = match view.repeat {
        Repeat::Off => "Off",
        Repeat::All => "All",
        Repeat::One => "1 track",
    };
    let two = |sheet: &mut Sheet, x, name: &str, value: &str, ink| {
        sheet.text(SMALL, name, x, y - 1, INK, At::Left);
        sheet.text(SMALL, value, x, y + 8, ink, At::Left);
    };
    for (x, name, value) in [(at[2], "Shuffle", shuffle), (at[3], "Repeat", repeat)] {
        two(sheet, x + KEY, &tr(name), &tr(value), if value == "Off" { DIM } else { GOLD });
    }
    let volume = tr(&format!("Vol. {}", view.volume)).into_owned();
    let x = at[4] + 14 + KEY;
    match volume.rsplit_once(' ').filter(|_| narrow(sheet.w)) {
        Some((word, number)) => two(sheet, x, word, number, INK),
        None => sheet.text(SMALL, &volume, x, y + 3, INK, At::Left),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_groups_never_touch() {
        for w in [320, 360, 512] {
            // French, which the tests start in, and English.
            for say in [tr as fn(&str) -> Cow<str>, |word| Cow::Borrowed(word)] {
                let at = groups(w, say);
                assert!(at[0].0 >= 3 && at[5].0 + at[5].1 <= w - 3, "{w}: {at:?}");
                assert!(at.windows(2).all(|two| two[1].0 - (two[0].0 + two[0].1) >= 4), "{w}: {at:?}");
            }
        }
    }
}
