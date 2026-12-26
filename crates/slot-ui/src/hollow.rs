//! The word of a row that cannot be used right now: the outline of the grey one, empty inside,
//! in the same box and the same place.

use crate::power_menu::{MENU_H, MENU_PAD};
use crate::quick_menu::{label_layout, DIM_INK};
use crate::{lettering, text, QuickRow, UndoFace};

/// How thick the normal style's outline is, inside the letter.
const LINE: f32 = 1.5;

pub fn quick_hollow_face(row: QuickRow) -> UndoFace {
    let Some(font) = text::label_font() else {
        return crate::quick_label_face(row, false);
    };
    let layout = label_layout(font, row);
    let set = layout.lines.iter().map(|l| lettering::width(font, &layout, l)).fold(0.0, f32::max);
    let (w, h) = (set.ceil() as u32 + 2 * MENU_PAD, MENU_H);
    let ink = text::coverage(w, h, &layout);
    let outline = match text::pixel() {
        true => one_dot(&ink, w, h),
        false => smooth(&ink, w, h),
    };
    let rgba = outline.iter().flat_map(|&a| [DIM_INK[0], DIM_INK[1], DIM_INK[2], a]).collect();
    UndoFace { rgba, w, h }
}

fn at(ink: &[u8], w: u32, h: u32, x: i32, y: i32) -> u8 {
    match x >= 0 && y >= 0 && x < w as i32 && y < h as i32 {
        true => ink[(y as u32 * w + x as u32) as usize],
        false => 0,
    }
}

/// The dots of the letters that touch the outside, corners included: one dot thick, hard edges.
fn one_dot(ink: &[u8], w: u32, h: u32) -> Vec<u8> {
    inside(ink, w, h, |x, y| {
        (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
            .map(|(dx, dy)| at(ink, w, h, x + dx, y + dy))
            .min()
            .unwrap_or(0)
    })
}

/// The letters less themselves shrunk by [`LINE`]: a neighbour counts for what of it the line's
/// disc covers, which keeps the inner edge as smooth as the outer one. The dot next to the edge
/// is one away from the outside, not half: hence the whole dot past [`LINE`].
fn smooth(ink: &[u8], w: u32, h: u32) -> Vec<u8> {
    let r = LINE.ceil() as i32;
    let disc: Vec<(i32, i32, f32)> = (-r..=r)
        .flat_map(|dy| (-r..=r).map(move |dx| (dx, dy)))
        .map(|(dx, dy)| (dx, dy, (LINE + 1.0 - ((dx * dx + dy * dy) as f32).sqrt()).min(1.0)))
        .filter(|d| d.2 > 0.0)
        .collect();
    inside(ink, w, h, |x, y| {
        let left = disc.iter().map(|&(dx, dy, part)| {
            255.0 - part * f32::from(255 - at(ink, w, h, x + dx, y + dy))
        });
        left.fold(255.0, f32::min) as u8
    })
}

/// The ink less what `core` leaves of it inside.
fn inside(ink: &[u8], w: u32, h: u32, core: impl Fn(i32, i32) -> u8) -> Vec<u8> {
    let dots = (0..h as i32).flat_map(|y| (0..w as i32).map(move |x| (x, y)));
    ink.iter().zip(dots).map(|(&a, (x, y))| if a == 0 { 0 } else { a.saturating_sub(core(x, y)) }).collect()
}
