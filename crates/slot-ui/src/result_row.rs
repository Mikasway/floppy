//! A found game's row: its title, and under it, smaller, the console it is for.

use crate::draw::Canvas;
use crate::lettering::{self, Size};
use crate::plate::{blit, UndoFace};
use crate::power_menu::MENU_PAD;
use crate::quick_menu::{row_ink, FAINT_INK, QUICK_EDGE, QUICK_LABEL_X};
use crate::text;

/// Taller than a menu row's words: the list centres it on the row.
const ROW_H: u32 = 48;
const TITLE_H: u32 = 28;
const PLACE_H: u32 = 20;
const TITLE_PX: f32 = 22.0;
const TITLE_MIN_PX: f32 = 16.0;
const PLACE_PX: f32 = 14.0;
/// The console's name on the chosen row.
const PLACE_LIT: [u8; 3] = [0xc2, 0xc0, 0xc8];

/// The width a row's words may take on `canvas`.
pub fn result_room(canvas: Canvas) -> f32 {
    canvas.w - QUICK_LABEL_X - QUICK_EDGE
}

/// Both are names, never translated.
pub fn result_row_face(title: &str, place: &str, room: f32, lit: bool) -> UndoFace {
    let place_ink = if lit { PLACE_LIT } else { FAINT_INK };
    let (title_y, place_y) = match text::pixel() {
        true => (1, 25),
        false => (1, 27),
    };
    let title = line(title, room, TITLE_PX, TITLE_MIN_PX, Size::T2X2);
    let place = line(place, room, PLACE_PX, PLACE_PX, Size::S2X2);
    let set = width(&title).max(width(&place));
    let w = set.ceil() as u32 + 2 * MENU_PAD;
    let mut rgba = vec![0u8; (w * ROW_H * 4) as usize];
    for (layout, h, y, ink) in [
        (&title, TITLE_H, title_y, row_ink(lit)),
        (&place, PLACE_H, place_y, place_ink),
    ] {
        let mut words = vec![0u8; (w * h * 4) as usize];
        text::draw_left(&mut words, w, h, layout, MENU_PAD as f32, ink);
        blit(&mut rgba, w, &words, w, h, 0, y);
    }
    UndoFace { rgba, w, h: ROW_H }
}

fn width(layout: &text::Layout) -> f32 {
    match (text::label_font(), layout.lines.first()) {
        (Some(font), Some(line)) => lettering::width(font, layout, line),
        _ => 0.0,
    }
}

/// One line in `room`: smaller letters when it is too long, then three dots after a whole one.
fn line(words: &str, room: f32, px: f32, min_px: f32, size: Size) -> text::Layout {
    if text::pixel() {
        let whole = lettering::fit_ellipsized(words, f32::INFINITY, size);
        return match width(&whole) <= room {
            true => whole,
            false => lettering::fit_ellipsized(words, room, Size::S2X2),
        };
    }
    let mut line = words
        .to_uppercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let set = |line: &str, px: f32| {
        text::label_font().map_or(0.0, |f| {
            text::line_width(f, line, px, text::tracking_for(px))
        })
    };
    let mut px = px;
    while px > min_px && set(&line, px) > room {
        px -= 1.0;
    }
    if set(&line, px) > room {
        while !line.is_empty() && set(&format!("{}...", line.trim_end()), px) > room {
            line.pop();
        }
        line.truncate(line.trim_end().len());
        line.push_str("...");
    }
    text::Layout {
        lines: vec![line],
        px,
        tracking: text::tracking_for(px),
        lettering: None,
    }
}
