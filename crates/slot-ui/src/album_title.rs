//! What the top plate of the album screens says: a title, and the date under it when the title is
//! a name.

use crate::hud::PLATE_H;
use crate::lettering;
use crate::plate::{UndoFace, INK, LABEL_MIN_PX, LABEL_PX, TITLE_MIN_PX, TITLE_PX, TITLE_W};
use crate::text;

/// The whole plate's height: two lines need all of it.
pub const ALBUM_TITLE_H: u32 = PLATE_H as u32;

/// How far each of two lines stands from the plate's middle row. The pixel letters fill it to
/// the row: an accent, the title and its shadow, a free row, the date and its shadow.
const TITLE_UP: u32 = 7;
const PIXEL_TITLE_UP: u32 = 5;
const DATE_DOWN: u32 = 11;

pub fn album_title_face(title: &str, date: Option<&str>) -> UndoFace {
    let mut face = UndoFace {
        rgba: vec![0; (TITLE_W * ALBUM_TITLE_H * 4) as usize],
        w: TITLE_W,
        h: ALBUM_TITLE_H,
    };
    let Some(font) = text::label_font() else {
        return face;
    };
    let layout = lettering::fit(font, title, TITLE_W as f32, 1, TITLE_PX, TITLE_MIN_PX);
    text::draw_centred(&mut face.rgba, face.w, face.h, &layout, INK);
    let Some(date) = date else {
        return face;
    };
    let row = (TITLE_W * 4) as usize;
    let up = if text::pixel() { PIXEL_TITLE_UP } else { TITLE_UP };
    face.rgba.drain(..up as usize * row);
    face.rgba.resize(ALBUM_TITLE_H as usize * row, 0);
    // Drawn in a box of its own, as far under the middle row as the plate has room.
    let top = (2 * DATE_DOWN) as usize;
    let layout = lettering::fit(font, date, TITLE_W as f32, 1, LABEL_PX, LABEL_MIN_PX);
    let h = ALBUM_TITLE_H - top as u32;
    text::draw_centred(&mut face.rgba[top * row..], face.w, h, &layout, INK);
    face
}
