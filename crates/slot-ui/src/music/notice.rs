//! The music screens with no tape to show: none on the card, the card being read, a file that
//! can't be. One frame in the middle, a picture over a few lines.

use super::cassette::{self, Reels, BROWN};
use super::sheet::{cut, width, Face, Ink, Sheet, At, DIM, GOLD, INK, SMALL, TITLE};
use super::Room;
use crate::i18n::tr;

#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    Empty,
    Reading { folder: String, found: usize, reels: Reels },
    /// The tape it was on, and the file.
    Unreadable { name: String, file: String },
}

pub fn draw(sheet: &mut Sheet, room: &Room, notice: &Notice) {
    let say = |s: &str| tr(s).into_owned();
    // Each line: its letters, its ink, and from its top to the next one's.
    let (art, lines): (i32, Vec<(Face, String, Ink, i32)>) = match notice {
        Notice::Empty => (
            58,
            vec![
                (TITLE, say("No music on the card"), INK, 16),
                (SMALL, say("Copy your albums to the folder"), DIM, 13),
                (TITLE, "Music/".into(), GOLD, 8),
            ],
        ),
        Notice::Reading { folder, found, .. } => (
            66,
            vec![
                (TITLE, say("Reading the card"), INK, 16),
                (SMALL, format!("Music/{folder}"), DIM, 11),
                (SMALL, say(&format!("{found} tracks found")), GOLD, 6),
            ],
        ),
        Notice::Unreadable { file, .. } => (
            72,
            vec![
                (TITLE, say("Can't read this file"), INK, 16),
                (SMALL, file.clone(), GOLD, 11),
                (SMALL, say("Unknown format or damaged file"), DIM, 6),
            ],
        ),
    };
    let widest = sheet.w - 8 - 36;
    // The folder's name changes under the eye: the frame does not follow it.
    let least = if matches!(notice, Notice::Reading { .. }) { 210 } else { 0 };
    let ink_w = lines.iter().map(|(face, line, ..)| width(*face, line)).max().unwrap_or(0);
    let w = (ink_w.clamp(least, widest) + 36) & !1;
    let h = art + lines.iter().map(|(.., pitch)| pitch).sum::<i32>() + 20;
    let (mid, y) = (sheet.w / 2, (room.floor + 14 - h) / 2);
    sheet.frame(mid - w / 2, y, w, h);
    let mut top = y + 10 + art;
    for (face, line, ink, pitch) in &lines {
        sheet.text(*face, &cut(*face, line, widest), mid, top, *ink, At::Centre);
        top += pitch;
    }
    let y = y + 10;
    match notice {
        Notice::Empty => cassette::draw_missing(sheet, [mid - 36, y, 72, 46]),
        Notice::Reading { folder, reels, .. } => cassette::draw(sheet, [mid - 42, y, 84, 54], folder, *reels),
        Notice::Unreadable { name, .. } => {
            cassette::draw(sheet, [mid - 42, y, 84, 54], name, Reels { done: 32, turn: [0; 2] });
            tangle(sheet, mid, y + 53);
        }
    }
}

/// The tape hanging out of its foot.
fn tangle(sheet: &mut Sheet, mid: i32, y: i32) {
    for i in 0..64 {
        let wave = 4.0 * (i as f32 / 63.0 * 4.0 * std::f32::consts::PI).sin();
        sheet.rect(mid - 32 + i, y + 6 + wave.round() as i32, 2, 2, BROWN);
    }
    sheet.rect(mid - 32, y, 2, 7, BROWN);
    sheet.rect(mid + 31, y, 2, 7, BROWN);
}
