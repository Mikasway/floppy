//! The words on the wall when the shelf has no game: what is missing, then what to do. Drawn
//! once into a texture by the frontend, again when the words change.

use crate::draw::{Canvas, Draw, TexId};
use crate::icon::haloed_with;
use crate::plate::{blit, title_letters, UndoFace};
use crate::power_menu::MENU_INK;
use crate::quick_menu::quick_text_face;
use crate::slot_chrome::MOUTH_H;

/// Under the first line, then between the others. Even: the pixel letters are two pixels a block.
const TITLE_GAP: u32 = 18;
const LINE_GAP: u32 = 8;

/// Line `i` of the message, in the player's language.
pub fn empty_shelf_line(i: usize, line: &str) -> UndoFace {
    let line = crate::i18n::tr(line);
    match i {
        0 => quick_text_face(&line, MENU_INK),
        _ => title_letters(&line, 0, false),
    }
}

/// The first of `lines` in the menus' letters, the others under it in the titles'.
pub fn empty_shelf_face(lines: &[&str]) -> UndoFace {
    let faces: Vec<UndoFace> = lines
        .iter()
        .enumerate()
        .map(|(i, line)| empty_shelf_line(i, line))
        .collect();
    let w = faces.iter().map(|f| f.w).max().unwrap_or(0);
    let gap = |i: usize| match i {
        _ if i + 1 == faces.len() => 0,
        0 => TITLE_GAP,
        _ => LINE_GAP,
    };
    let h = faces.iter().enumerate().map(|(i, f)| f.h + gap(i)).sum::<u32>();
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let mut top = 0;
    for (i, f) in faces.iter().enumerate() {
        blit(&mut rgba, w, &f.rgba, f.w, f.h, (w - f.w) / 2, top);
        top += f.h + gap(i);
    }
    // The wallpaper may be a light one: a dark edge around the letters, as the toasts have.
    let alpha: Vec<u8> = rgba.chunks_exact(4).map(|px| px[3]).collect();
    let ink = |x: isize, y: isize| {
        let at = (y as usize * w as usize + x as usize) * 4;
        [rgba[at], rgba[at + 1], rgba[at + 2]]
    };
    let edged = haloed_with(&alpha, w, h, ink);
    UndoFace { rgba: edged.rgba, w: edged.w, h: edged.h }
}

/// In the middle of the wall, above the slot bar.
pub fn draw_empty_shelf(canvas: Canvas, (tex, w, h): (TexId, u32, u32), out: &mut Vec<Draw>) {
    let (w, h) = (w as f32, h as f32);
    if crate::text::pixel() {
        crate::message_frame::draw_middle_frame(canvas, w, h, out);
    }
    out.push(Draw::Tex {
        x: canvas.centred(w).round(),
        y: ((canvas.h - MOUTH_H - h) / 2.0).round(),
        w,
        h,
        tex,
        alpha: 1.0,
    });
}
