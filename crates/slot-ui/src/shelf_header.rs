//! The header of a shelf: a small drawing and the name (a collection's, or the shelf's), in the
//! menus' letters, edged in white so they read on any wallpaper. Drawn once into a texture by the
//! frontend, again when the name or the language changes.

use crate::draw::{Canvas, Draw, TexId};
use crate::engraved::{self, cap};
use crate::icon::heart_face;
use crate::music::sheet::{width, Face, Ink, Sheet, WHITE};
use crate::plate::UndoFace;
use crate::shelf::HEART_INK;
use crate::shelf_emblem::{Emblem, COLOR, PLAIN};
use slot_store::Platform;

/// The top of the wall, left to the name: the games stand halfway between it and the bar.
pub const HEADER_H: u32 = 44;
/// The sheet of a name, and the row its middle is on whatever the drawing: in pixels of two.
const SHEET_H: i32 = 25;
const MIDDLE: i32 = 12;
/// From the drawing to the name.
const GAP: i32 = 4;
/// The header stays this far inside the canvas, both sides together.
const CANVAS_ROOM: f32 = 32.0;
const SHADE: [u8; 4] = [0x18, 0x0e, 0x0c, 0xb2];

/// The header: the drawing and the name (upper case, as given: already in the player's language).
/// The name shrinks, then is cut, to stay `CANVAS_ROOM` inside the canvas.
pub fn shelf_header_face(name: &str, emblem: Option<Emblem>, canvas_w: f32) -> UndoFace {
    engraved::doubled(&header_sheet(name, emblem, room_on(canvas_w)))
}

fn room_on(canvas_w: f32) -> i32 {
    ((canvas_w - CANVAS_ROOM) / 2.0) as i32
}

/// The same `room` pixels of two wide at most, its white edge included.
pub(crate) fn header_sheet(name: &str, emblem: Option<Emblem>, room: i32) -> Sheet {
    let drawing = emblem.map(|e| e.sheet().unwrap_or_else(heart));
    let before = drawing.as_ref().map_or(0, |d| d.w + GAP);
    let (face, line) = engraved::name(name, room - 2 - before);
    let mut sheet = Sheet::new(before + width(face, &line) + 2, SHEET_H);
    if let Some(d) = drawing {
        let y = MIDDLE - (d.h + 1) / 2;
        for (i, p) in d.rgba.chunks_exact(4).enumerate().filter(|(_, p)| p[3] == 255) {
            let i = i as i32;
            sheet.rect(1 + i % d.w, y + i / d.w, 1, 1, [p[0], p[1], p[2]]);
        }
    }
    inked(&mut sheet, face, &line, 1 + before, emblem);
    edged(&sheet)
}

/// The favorites' heart, without its shadow.
fn heart() -> Sheet {
    let heart = heart_face(1, HEART_INK);
    Sheet { w: heart.w as i32, h: heart.h as i32, rgba: heart.rgba }
}

fn inked(sheet: &mut Sheet, face: Face, line: &str, x: i32, emblem: Option<Emblem>) {
    let (y, all) = (MIDDLE - cap(face) / 2, 0..sheet.w);
    sheet.flat(face, line, x, y, emblem.map_or(PLAIN, Emblem::ink), all.clone());
    if emblem != Some(Emblem::Console(Platform::Gbc)) {
        return;
    }
    // "Color": a colour a letter, whichever way the name is cut.
    let last = line.rfind(' ').map_or(0, |i| i + 1);
    let colours: [Ink; 5] = COLOR;
    for ((i, letter), ink) in line[last..].char_indices().zip(colours) {
        let one = letter.to_string();
        let to = width(face, &line[..last + i + letter.len_utf8()]);
        sheet.flat(face, &one, x + to - width(face, &one), y, ink, all.clone());
    }
}

/// White one pixel all round what is drawn, a shade under it.
fn edged(drawn: &Sheet) -> Sheet {
    let at = |x: i32, y: i32| {
        (0..drawn.w).contains(&x) && (0..drawn.h).contains(&y) && drawn.rgba[((y * drawn.w + x) * 4 + 3) as usize] == 255
    };
    let edge = |x: i32, y: i32| (-1..=1).any(|dy| (-1..=1).any(|dx| at(x + dx, y + dy)));
    let mut out = Sheet::new(drawn.w, drawn.h);
    for (x, y) in (0..drawn.h).flat_map(|y| (0..drawn.w).map(move |x| (x, y))) {
        if at(x, y) {
            let i = ((y * drawn.w + x) * 4) as usize;
            out.rgba[i..i + 4].copy_from_slice(&drawn.rgba[i..i + 4]);
        } else if edge(x, y) {
            out.rect(x, y, 1, 1, WHITE);
        } else if edge(x, y - 1) {
            out.veil(x, y, 1, 1, SHADE);
        }
    }
    out
}

/// The name as the header shows it on a canvas `canvas_w` wide: whole, else cut with an ellipsis.
pub fn shelf_header_name(name: &str, emblem: Option<Emblem>, canvas_w: f32) -> String {
    let before = emblem.map_or(0, |e| e.sheet().unwrap_or_else(heart).w + GAP);
    engraved::name(name, room_on(canvas_w) - 2 - before).1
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

/// The least room between the header and the corners.
const CORNER_GAP: f32 = 6.0;

/// The width to set the header for on a canvas `canvas_w` wide: the canvas', or, with something in
/// its corners (`corner`: how far in from the edge it reaches), less what keeps the centred header
/// clear of it on both sides. A long name is then cut, never covered.
pub fn shelf_header_room(canvas_w: f32, corner: Option<f32>) -> f32 {
    corner.map_or(canvas_w, |taken| {
        (canvas_w - 2.0 * (taken + CORNER_GAP) + CANVAS_ROOM).min(canvas_w)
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
