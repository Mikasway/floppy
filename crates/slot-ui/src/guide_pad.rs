//! The keys under the finger around a guide read on the second screen, while the game plays on
//! the first: every one says what it does, and none is a button of the console.

use slot_gfx::{Canvas, Draw};

use crate::hud::PLATE_H;
use crate::message_frame::draw_message_frame;
use crate::plate::{word_ink, UndoFace};
use crate::slot_chrome::edge;
use crate::{Booklet, Guide, NetFace};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum PadKey {
    Close,
    /// The pictures, from the text, or the text, from the pictures.
    Other,
    Smaller,
    Larger,
    Mark,
    Marked,
    ChapterBack,
    PageBack,
    PageOn,
    ChapterOn,
}

/// The words of the keys, each with its face in [`PadFaces`].
pub const PAD_WORDS: [&str; 7] =
    ["Close", "Pictures", "Guide", "Mark Page", "Marked Page", "Chapter", "Page"];

pub type PadFaces = [NetFace; PAD_WORDS.len()];

pub fn pad_face(word: &str) -> UndoFace {
    word_ink(&crate::i18n::tr(word), INK)
}

/// What is read, and what the keys can do with it.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub struct PadState {
    pub pictures: bool,
    /// The game has both a text and pictures.
    pub both: bool,
    pub chapters: bool,
    pub marked: bool,
}

const INK: [u8; 3] = [232, 232, 232];
/// One square of the signs: an arrow is four wide and seven tall.
const DOT: f32 = 2.0;
const ARROW: [f32; 2] = [4.0 * DOT, 7.0 * DOT];
const SIGN: f32 = 7.0 * DOT;
const SIGN_GAP: f32 = 6.0;
const SIDE: f32 = 4.0;
const BETWEEN: f32 = 6.0;
/// Kept between the keys that turn the pictures, for the number of the one shown.
const COUNT_W: f32 = 120.0;
/// A key that does nothing now.
const OFF: f32 = 0.35;

/// The place of each key. They share the two bands the page leaves free, and touch all of it.
pub fn pad_keys(canvas: Canvas, state: PadState, faces: &PadFaces) -> Vec<(PadKey, [f32; 4])> {
    use PadKey::*;
    let mut over = vec![Close];
    if state.both {
        over.push(Other);
    }
    over.extend([Smaller, Larger]);
    let foot = canvas.h - PLATE_H;
    if state.pictures {
        let mut keys = band(canvas, 0.0, &over, state, faces);
        let w = ((canvas.w - COUNT_W) / 2.0 - SIDE).floor();
        let key = |x| [x, foot + 1.0, w, PLATE_H - 2.0];
        keys.extend([(PageBack, key(SIDE)), (PageOn, key(canvas.w - SIDE - w))]);
        return keys;
    }
    over.extend([Mark, Marked]);
    let mut keys = band(canvas, 0.0, &over, state, faces);
    keys.extend(band(canvas, foot, &[ChapterBack, PageBack, PageOn, ChapterOn], state, faces));
    keys
}

/// What is left once each key holds its word is shared between them.
fn band(canvas: Canvas, y: f32, keys: &[PadKey], state: PadState, faces: &PadFaces) -> Vec<(PadKey, [f32; 4])> {
    let n = keys.len() as f32;
    let room = canvas.w - 2.0 * SIDE - BETWEEN * (n - 1.0);
    let held: f32 = keys.iter().map(|k| held_w(*k, state, faces)).sum();
    let more = ((room - held) / n).floor();
    let mut x = SIDE;
    let placed = keys.iter().map(|&key| {
        let w = held_w(key, state, faces) + more;
        let rect = [x, y + 1.0, w, PLATE_H - 2.0];
        x += w + BETWEEN;
        (key, rect)
    });
    placed.collect()
}

fn word_of(key: PadKey, state: PadState) -> Option<usize> {
    Some(match key {
        PadKey::Close => 0,
        PadKey::Other => 1 + usize::from(state.pictures),
        PadKey::Mark => 3,
        PadKey::Marked => 4,
        PadKey::ChapterBack | PadKey::ChapterOn => 5,
        PadKey::PageBack | PadKey::PageOn => 6,
        PadKey::Smaller | PadKey::Larger => return None,
    })
}

/// How many arrows, and whether they point on.
fn arrows(key: PadKey) -> Option<(usize, bool)> {
    match key {
        PadKey::ChapterBack => Some((2, false)),
        PadKey::PageBack => Some((1, false)),
        PadKey::PageOn => Some((1, true)),
        PadKey::ChapterOn => Some((2, true)),
        _ => None,
    }
}

fn held_w(key: PadKey, state: PadState, faces: &PadFaces) -> f32 {
    match word_of(key, state) {
        Some(at) => faces[at].1 as f32 + arrows(key).map_or(0.0, |(n, _)| SIGN_GAP + n as f32 * ARROW[0]),
        None => SIGN,
    }
}

/// The key under a finger at `x`, `y`: a little beside it counts.
pub fn pad_hit(keys: &[(PadKey, [f32; 4])], (x, y): (f32, f32)) -> Option<PadKey> {
    let beside = BETWEEN / 2.0;
    let on = |[l, t, w, h]: [f32; 4]| {
        x >= l - beside && x < l + w + beside && y >= t - beside && y < t + h + beside
    };
    keys.iter().find(|(_, rect)| on(*rect)).map(|(key, _)| *key)
}

/// Whether the key does something now.
pub fn pad_lit(key: PadKey, state: PadState) -> bool {
    match key {
        PadKey::ChapterBack | PadKey::ChapterOn => state.chapters,
        PadKey::Marked => state.marked,
        _ => true,
    }
}

pub fn draw_pad(
    canvas: Canvas,
    state: PadState,
    faces: &PadFaces,
    pressed: Option<PadKey>,
    out: &mut Vec<Draw>,
) {
    for (key, [x, y, w, h]) in pad_keys(canvas, state, faces) {
        let alpha = if pad_lit(key, state) { 1.0 } else { OFF };
        let fill = (pressed == Some(key)).then(edge);
        draw_message_frame((x, y, w, h), fill, alpha, out);
        let middle = y + h / 2.0;
        let mut left = (x + (w - held_w(key, state, faces)) / 2.0).round();
        let colour = [INK[0], INK[1], INK[2]].map(|c| f32::from(c) / 255.0);
        let colour = [colour[0], colour[1], colour[2], alpha];
        let signs = arrows(key);
        if let Some((n, false)) = signs {
            for _ in 0..n {
                arrow(left, middle, false, colour, out);
                left += ARROW[0];
            }
            left += SIGN_GAP;
        }
        match word_of(key, state) {
            Some(at) => {
                let (tex, fw, fh) = faces[at];
                let (w, h) = (fw as f32, fh as f32);
                out.push(Draw::Tex { x: left, y: (middle - h / 2.0).round(), w, h, tex, alpha });
                left += w + SIGN_GAP;
            }
            None => {
                let (y, across) = ((middle - DOT).round(), (left + SIGN / 2.0 - DOT).round());
                out.push(Draw::Rect { x: left, y, w: SIGN, h: 2.0 * DOT, colour });
                if key == PadKey::Larger {
                    let arm = SIGN / 2.0 - DOT;
                    for y in [y - arm, y + 2.0 * DOT] {
                        out.push(Draw::Rect { x: across, y, w: 2.0 * DOT, h: arm, colour });
                    }
                }
            }
        }
        if let Some((n, true)) = signs {
            for _ in 0..n {
                arrow(left, middle, true, colour, out);
                left += ARROW[0];
            }
        }
    }
}

/// In squares, its point `on` the right or on the left.
fn arrow(x: f32, middle: f32, on: bool, colour: [f32; 4], out: &mut Vec<Draw>) {
    let top = (middle - ARROW[1] / 2.0).round();
    for (row, wide) in [1, 2, 3, 4, 3, 2, 1].into_iter().enumerate() {
        let w = wide as f32 * DOT;
        let x = if on { x } else { x + ARROW[0] - w };
        out.push(Draw::Rect { x, y: top + row as f32 * DOT, w, h: DOT, colour });
    }
}

pub fn draw_text_below(canvas: Canvas, guide: &Guide, out: &mut Vec<Draw>) {
    guide.draw_page(canvas, out);
}

/// The number of the picture is between the keys that turn them.
pub fn draw_pictures_below(canvas: Canvas, pictures: &Booklet, out: &mut Vec<Draw>) {
    pictures.draw_page(canvas, out);
    pictures.draw_count(canvas, |h| canvas.h - (PLATE_H + h) / 2.0, out);
}
