//! The shelf of the tapes: the chosen one large in the middle, its neighbours smaller on each side,
//! and under it its name, whose it is and how many tracks it has.

use super::cassette::{self, Reels};
use super::sheet::{cut, pixel, Sheet, At, INK, SHADOW, SMALL, TITLE};
use super::Room;
use crate::lettering::{fit_halves, Size};

/// How many tapes on each side of the middle a scene has: the third comes in on a wide screen.
pub const BESIDE: i32 = 3;
/// Steps of a tape on its way to the next place.
pub const AWAY: i32 = 128;

#[derive(Clone, Debug, PartialEq)]
pub struct Tape {
    pub name: String,
    pub reels: Reels,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShelfView {
    /// Each with its place from the middle, on the left below zero.
    pub tapes: Vec<(i32, Tape)>,
    /// How far they all are from their places, in [`AWAY`]ths of the way to the next one.
    pub away: i32,
    /// The chosen one's name, whose it is when it is somebody's, and how many tracks.
    pub name: String,
    pub artist: String,
    pub count: String,
}

/// Width, height and top of the tape in the middle, then of those beside it.
const MIDDLE: [f32; 3] = [136.0, 84.0, 86.0];
const ASIDE: [f32; 3] = [86.0, 53.0, 96.0];
/// From the middle to the next tape, and from that one to the one after.
const NEXT: f32 = 119.0;
const AFTER: f32 = 105.0;

pub fn draw(sheet: &mut Sheet, room: &Room, view: &ShelfView) {
    let mut tapes: Vec<(f32, &Tape)> =
        view.tapes.iter().map(|(place, tape)| (*place as f32 + view.away as f32 / AWAY as f32, tape)).collect();
    // The nearest to the middle over the others.
    tapes.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    for (from, tape) in tapes {
        let aside = from.abs().min(1.0);
        let [w, h, y] = std::array::from_fn(|i| (MIDDLE[i] + (ASIDE[i] - MIDDLE[i]) * aside).round() as i32);
        let far = NEXT * aside + AFTER * (from.abs() - 1.0).max(0.0);
        let (w, y) = (w & !1, y + room.inset);
        let x = sheet.w / 2 + (far * from.signum()).round() as i32 - w / 2;
        if x + w < 0 || x > sheet.w {
            continue;
        }
        let less = i32::from(aside > 0.5);
        sheet.rect(x + 2 + less, y + h + 1, w - 2 * less, 4, SHADOW);
        cassette::draw(sheet, [x, y, w, h], &tape.name, tape.reels);
    }

    let (mid, wide, y) = (sheet.w / 2, sheet.w - 28, room.inset + 190);
    let lines = name_lines(&view.name, wide);
    // Two lines stand closer to the tape, and the small one under them a little lower.
    let (top, foot) = if lines.len() > 1 { (y - 8, y + 15) } else { (y, y + 13) };
    for (i, line) in (0..).zip(&lines) {
        sheet.text(TITLE, line, mid, top + 10 * i, INK, At::Centre);
    }
    let whose = match view.artist.is_empty() {
        true => view.count.clone(),
        // The count stays whole.
        false => {
            let count = format!(" - {}", view.count);
            cut(SMALL, &view.artist, wide - super::sheet::width(SMALL, &count)) + &count
        }
    };
    sheet.text(SMALL, &whose, mid, foot, [0xc2, 0xc0, 0xc8], At::Centre);
}

/// As a game's title: on one line, or on two of about the same width.
fn name_lines(name: &str, wide: i32) -> Vec<String> {
    match pixel(&name.to_uppercase()) {
        true => fit_halves(&name.to_uppercase(), wide as f32 * 2.0, &[Size::T2X2], &[Size::T2X2]).lines,
        false => vec![cut(TITLE, name, wide)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_goes_on_two_lines_like_a_games() {
        assert_eq!(name_lines("Night Drive", 292), ["NIGHT DRIVE"]);
        let long = "The Extremely Long Name of a Compilation Album Nobody Could Ever Remember";
        assert_eq!(name_lines(long, 292), ["THE EXTREMELY LONG NAME OF A COMPILATION", "ALBUM NOBODY COULD EVER REMEMBER"]);
    }
}
