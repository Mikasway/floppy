//! The header of a shelf: an engraved plate at the top of the wall holding its name (a
//! collection's, or the shelf's in a list). Drawn once into a texture by the frontend, again when
//! the name, the language or the bar's colour changes.

use crate::draw::{Canvas, Draw, TexId};
use crate::engraved::{self, Name, NAME_H};
use crate::icon::heart_face;
use crate::music::sheet::Sheet;
use crate::plate::UndoFace;
use crate::shelf::HEART_INK;

/// The plate hangs from the top of the screen: what shows of it, from the top edge down, its black
/// line included.
pub const HEADER_H: u32 = 2 * (NAME_H as u32 + 1);
/// The room of the heart before the name of the favorites, and its top, in pixels of two.
const HEART_GAP: i32 = 3;
const HEART_TOP: i32 = 5;
/// The plate stays this far inside the canvas, both sides together.
const CANVAS_ROOM: f32 = 32.0;

/// The header: the plate and the name (upper case, as given: already in the player's language), on
/// the light bar's stuff or the dark one's. The name shrinks, then is cut, to keep the plate
/// `CANVAS_ROOM` inside the canvas.
pub fn shelf_header_face(name: &str, canvas_w: f32, light: bool) -> UndoFace {
    let name = shown_name(name, 0, canvas_w);
    let mut sheet = Sheet::new(name.w() + 2, NAME_H + 1);
    name.draw(&mut sheet, name.w() / 2 + 1, 0, light);
    engraved::doubled(&sheet)
}

/// The header of the favorites: their heart, then the name.
pub fn favorites_header_face(name: &str, canvas_w: f32, light: bool) -> UndoFace {
    let heart = heart_face(1, HEART_INK);
    let before = heart.w as i32 + HEART_GAP;
    let name = shown_name(name, before, canvas_w);
    let mut sheet = Sheet::new(name.w() + 2, NAME_H + 1);
    let x = name.draw(&mut sheet, name.w() / 2 + 1, before, light);
    for (i, px) in heart.rgba.chunks_exact(4).enumerate().filter(|(_, px)| px[3] > 0) {
        let (i, ink) = (i as i32, [px[0], px[1], px[2]]);
        sheet.tint(x + i % heart.w as i32, HEART_TOP + i / heart.w as i32, ink, f32::from(px[3]) / 255.0);
    }
    engraved::doubled(&sheet)
}

/// The name as set on a canvas `canvas_w` wide. The one place both the face and
/// [`shelf_header_name`] take the name from.
fn shown_name(name: &str, before: i32, canvas_w: f32) -> Name {
    engraved::name(name, before, ((canvas_w - CANVAS_ROOM) / 2.0) as i32 - 2)
}

/// The name as the header shows it on a canvas `canvas_w` wide: whole, else cut with an ellipsis.
pub fn shelf_header_name(name: &str, canvas_w: f32) -> String {
    shown_name(name, 0, canvas_w).line().to_string()
}

/// `line` as it is when it fits `room`, else as many of its letters as fit with an ellipsis.
pub(crate) fn cut_to(line: &str, room: f32, width: impl Fn(&str) -> f32) -> String {
    if width(line) <= room {
        return line.to_string();
    }
    let chars: Vec<char> = line.chars().collect();
    (0..chars.len())
        .rev()
        .map(|n| format!("{}\u{2026}", chars[..n].iter().collect::<String>().trim_end()))
        .find(|cut| width(cut) <= room)
        .unwrap_or_default()
}

/// The least room between the header and the trophy counter at the top right.
const COUNTER_GAP: f32 = 6.0;

/// The width to set the header for on a canvas `canvas_w` wide: the canvas', or, with the
/// trophy counter shown (`counter`: how far in from the right edge it reaches), less what keeps
/// the centred header clear of it on both sides. A long name is then
/// cut, never covered.
pub fn shelf_header_room(canvas_w: f32, counter: Option<f32>) -> f32 {
    counter.map_or(canvas_w, |taken| {
        (canvas_w - 2.0 * (taken + COUNTER_GAP) + CANVAS_ROOM).min(canvas_w)
    })
}

/// Where the header goes: centred, hanging from the top edge.
pub fn shelf_header_rect(canvas: Canvas, w: u32, h: u32) -> [f32; 4] {
    [canvas.centred(w as f32).round(), 0.0, w as f32, h as f32]
}

/// `alpha` dims it with the row (under the core picker).
pub fn draw_shelf_header(
    canvas: Canvas,
    face: Option<(TexId, u32, u32)>,
    alpha: f32,
    out: &mut Vec<Draw>,
) {
    let Some((tex, w, h)) = face else {
        return;
    };
    let [x, y, w, h] = shelf_header_rect(canvas, w, h);
    out.push(Draw::Tex {
        x,
        y,
        w,
        h,
        tex,
        alpha: alpha.clamp(0.0, 1.0),
    });
}
