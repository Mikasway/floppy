//! What the top plate of the album screens says: a title, and the date under it when the title is
//! a name.

use crate::hud::PLATE_H;
use crate::lettering;
use crate::plate::{UndoFace, INK, LABEL_MIN_PX, LABEL_PX, TITLE_MIN_PX, TITLE_PX, TITLE_W};
use crate::text;

/// The whole plate's height: two lines need all of it.
pub const ALBUM_TITLE_H: u32 = PLATE_H as u32;

/// The rows left free over and under two lines, and between them when there is room.
const MARGIN: usize = 3;
const GAP: usize = 4;

pub fn album_title_face(title: &str, date: Option<&str>) -> UndoFace {
    let blank = || vec![0; (TITLE_W * ALBUM_TITLE_H * 4) as usize];
    let mut face = UndoFace { rgba: blank(), w: TITLE_W, h: ALBUM_TITLE_H };
    let Some(font) = text::label_font() else {
        return face;
    };
    let line = |words: &str, px: f32, min_px: f32| {
        let mut rgba = blank();
        let layout = lettering::fit(font, words, TITLE_W as f32, 1, px, min_px);
        text::draw_centred(&mut rgba, TITLE_W, ALBUM_TITLE_H, &layout, INK);
        rgba
    };
    let Some(date) = date else {
        face.rgba = line(title, TITLE_PX, TITLE_MIN_PX);
        return face;
    };
    let bare = match text::pixel() {
        true => without_accent(title),
        false => title.to_string(),
    };
    let title = bare.as_str();
    // Each line cut to the rows it inks, then the two of them centred as one block.
    let (title, date) = (line(title, TITLE_PX, TITLE_MIN_PX), line(date, LABEL_PX, LABEL_MIN_PX));
    let (title, date) = (inked(&title), inked(&date));
    let row = (TITLE_W * 4) as usize;
    let (rows, ink) = (ALBUM_TITLE_H as usize, (title.len() + date.len()) / row);
    let gap = (rows - 2 * MARGIN).saturating_sub(ink).min(GAP);
    let top = rows.saturating_sub(ink + gap) / 2 * row;
    let under = top + title.len() + gap * row;
    face.rgba[top..top + title.len()].copy_from_slice(title);
    face.rgba[under..under + date.len()].copy_from_slice(date);
    face
}

/// « DEBUT DE SESSION »: over a date, the pixel letters have no room for the accent at the size
/// of the other titles.
fn without_accent(title: &str) -> String {
    crate::i18n::tr(title).to_uppercase().replace('É', "E")
}

/// The rows of a line from the first inked to the last, its shadow with it.
fn inked(rgba: &[u8]) -> &[u8] {
    let row = (TITLE_W * 4) as usize;
    let lit = |r: &[u8]| r.chunks(4).any(|px| px[3] > 0);
    let first = rgba.chunks(row).position(lit).unwrap_or(0);
    let past = rgba.chunks(row).rposition(lit).map_or(first, |last| last + 1);
    &rgba[first * row..past * row]
}
