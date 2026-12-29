//! A found game's row: its title, and under it, smaller, the console it is for.

use crate::draw::Canvas;
use crate::note_face::NOTE_WIDEST;
use crate::lettering::{self, Size};
use crate::plate::{blit, UndoFace};
use crate::power_menu::MENU_PAD;
use crate::quick_menu::{row_ink, DIM_INK, QUICK_EDGE, QUICK_LABEL_X};
use crate::text;

/// Taller than a menu row's words: the list centres it on the row.
const ROW_H: u32 = 48;
const TITLE_H: u32 = 28;
const PLACE_H: u32 = 20;
const TITLE_PX: f32 = 22.0;
const TITLE_MIN_PX: f32 = 16.0;
const PLACE_PX: f32 = 14.0;
/// Every title of a list, the chosen one's too: most are whole in the list's column.
const LIST_PX: f32 = TITLE_MIN_PX;
/// The console's name on the chosen row, and a title in letters no bigger than its console's.
const PLACE_LIT: [u8; 3] = [0xc2, 0xc0, 0xc8];

/// The width a row's words may take on `canvas`.
pub fn result_room(canvas: Canvas) -> f32 {
    canvas.w - QUICK_LABEL_X - QUICK_EDGE
}

/// Both are names, never translated.
pub fn result_row_face(title: &str, place: &str, room: f32, lit: bool) -> UndoFace {
    let title = line(title, room, TITLE_PX, TITLE_MIN_PX, Size::T2X2);
    set_row(title, line(place, room, PLACE_PX, PLACE_PX, Size::S2X2), lit)
}

/// Where a row's two lines start, from its top.
pub(crate) fn line_tops() -> (u32, u32) {
    match text::pixel() {
        true => (1, 25),
        false => (1, 27),
    }
}

/// The same in a list with marks beside its second line, which has a room of its own: every title
/// in the same letters, a long one cut.
pub(crate) fn list_row_face(title: &str, place: &str, (room, place_room): (f32, f32)) -> UndoFace {
    set_row(list_title(title, room), line(place, place_room, PLACE_PX, PLACE_PX, Size::S2X2), false)
}

fn list_title(title: &str, room: f32) -> text::Layout {
    line(title, room, LIST_PX, LIST_PX, Size::S2X2)
}

fn set_row(title: text::Layout, place: text::Layout, lit: bool) -> UndoFace {
    let place_ink = if lit { PLACE_LIT } else { DIM_INK };
    let (title_y, place_y) = line_tops();
    // Set as small as the console under it: the pixel style has no size between the two.
    let small = title.lettering == Some(Size::S2X2);
    let title_ink = if small && !lit { PLACE_LIT } else { row_ink(lit) };
    let set = width(&title).max(width(&place));
    let w = set.ceil() as u32 + 2 * MENU_PAD;
    let mut rgba = vec![0u8; (w * ROW_H * 4) as usize];
    for (layout, h, y, ink) in [
        (&title, TITLE_H, title_y, title_ink),
        (&place, PLACE_H, place_y, place_ink),
    ] {
        blit(&mut rgba, w, &words(layout, w, h, ink), w, h, 0, y);
    }
    UndoFace { rgba, w, h: ROW_H }
}

fn words(layout: &text::Layout, w: u32, h: u32, ink: [u8; 3]) -> Vec<u8> {
    let mut words = vec![0u8; (w * h * 4) as usize];
    text::draw_left(&mut words, w, h, layout, MENU_PAD as f32, ink);
    words
}

/// The two lines of a list's chosen row apart, for its title to scroll: too long for `room`, it is
/// whole, and wider.
pub(crate) fn chosen_faces(title: &str, place: &str, (room, place_room): (f32, f32), scroll: bool) -> [UndoFace; 2] {
    let title = if scroll {
        list_title(title, NOTE_WIDEST)
    } else {
        list_title(title, room)
    };
    let place = line(place, place_room, PLACE_PX, PLACE_PX, Size::S2X2);
    [(title, TITLE_H, row_ink(true)), (place, PLACE_H, PLACE_LIT)].map(|(layout, h, ink)| {
        let w = width(&layout).ceil() as u32 + 2 * MENU_PAD;
        UndoFace { rgba: words(&layout, w, h, ink), w, h }
    })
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
        line = cut(&line, |cut| set(cut, px) <= room);
    }
    text::Layout {
        lines: vec![line],
        px,
        tracking: text::tracking_for(px),
        lettering: None,
    }
}

/// The most of `line`'s letters that fit with three dots after them. Halves what is left at
/// each try: a file name can be 255 letters long.
fn cut(line: &str, fits: impl Fn(&str) -> bool) -> String {
    let dotted = |end: usize| format!("{}...", line[..end].trim_end());
    let ends: Vec<usize> = line.char_indices().map(|(at, _)| at).collect();
    let fitting = ends.partition_point(|&end| fits(&dotted(end)));
    dotted(ends[..fitting].last().copied().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_long_name_is_cut_where_it_was_letter_by_letter_in_few_tries() {
        let long = "AB \u{c9}D  E".repeat(33);
        let long = &long[..long.char_indices().nth(255).unwrap().0];
        for room in 0..300 {
            let tries = Cell::new(0);
            let fits = |s: &str| {
                tries.set(tries.get() + 1);
                s.chars().count() <= room
            };
            let mut slow = long.to_string();
            while !slow.is_empty() && format!("{}...", slow.trim_end()).chars().count() > room {
                slow.pop();
            }
            if slow.len() < long.len() {
                assert_eq!(cut(long, fits), format!("{}...", slow.trim_end()), "{room}");
                assert!(tries.get() <= 9, "{room}: {} tries", tries.get());
            }
        }
    }
}
