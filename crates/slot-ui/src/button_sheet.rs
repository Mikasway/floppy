//! The sheet of the buttons: each row has the buttons to press, their edges in line, and what they
//! do beside them. The letters are the menus' own size: what does not fit goes on another page.

use crate::bitmaps::{ButtonLegend, SLOT_H};
use crate::draw::Canvas;
use crate::footer_ink;
use crate::legend_row::LEGEND_MARGIN;
use crate::plate::{blit, UndoFace};
use crate::power_menu::{MENU_INK, MENU_PAD};
use crate::quick_menu::{button_face, join_faces, quick_text_face, with_hint, LEGEND_INK_MID};
use crate::slot_chrome::MOUTH_H;

pub const SHEET_PITCH: u32 = 42;
/// Below the line of the title, the battery and the clock.
pub const SHEET_TOP: f32 = 44.0;
const LABEL_GAP: u32 = 14;
const CHORD_GAP: u32 = 3;

pub struct SheetRow<'a> {
    /// The button to hold first.
    pub first: Option<&'a str>,
    /// One button, or the two of a pair.
    pub keys: Vec<&'a str>,
    /// How to press it, when a press is not enough.
    pub how: Option<&'a str>,
    pub does: &'a str,
}

/// The rows a page has.
pub fn sheet_rows(canvas: Canvas) -> usize {
    ((canvas.h - SHEET_TOP - MOUTH_H) / SHEET_PITCH as f32) as usize
}

/// One face for each page, all as wide: the columns stay where they are from one to the next.
/// Each ends on MENU_PAD clear columns. Where the longest chord and the longest word don't fit
/// `canvas` together, the words keep their column and those of the long chords stand further.
pub fn button_sheet_faces(rows: &[SheetRow], canvas: Canvas) -> Vec<UndoFace> {
    let rows: Vec<(UndoFace, UndoFace)> =
        rows.iter().map(|r| (buttons(r), quick_text_face(r.does, MENU_INK))).collect();
    let widest = |w: fn(&(UndoFace, UndoFace)) -> u32| rows.iter().map(w).max().unwrap_or(0);
    let room = (canvas.w - 2.0 * LEGEND_MARGIN) as u32;
    let words = LABEL_GAP + widest(|(_, l)| l.w - 2 * MENU_PAD);
    let column = widest(|(a, _)| a.w).min(room.saturating_sub(words));
    let label_x = |art: &UndoFace| art.w.max(column) + LABEL_GAP - MENU_PAD;
    let w = rows.iter().map(|(a, l)| label_x(a) + l.w).max().unwrap_or(0);
    rows.chunks(sheet_rows(canvas).max(1))
        .map(|page| {
            let h = page.len() as u32 * SHEET_PITCH;
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            for (i, (art, label)) in page.iter().enumerate() {
                let top = i as u32 * SHEET_PITCH;
                let label_y = top + (SHEET_PITCH - label.h) / 2;
                blit(&mut rgba, w, &label.rgba, label.w, label.h, label_x(art), label_y);
                // Last: the clear margin of the words is over the end of the buttons.
                blit(&mut rgba, w, &art.rgba, art.w, art.h, art.w.max(column) - art.w, top);
            }
            UndoFace { rgba, w, h }
        })
        .collect()
}

/// The buttons of a row, cut to its height around their middle.
fn buttons(row: &SheetRow) -> UndoFace {
    let ink = Some(footer_ink(false));
    let mut art = match row.keys[..] {
        [a, b] => join_faces(&named(a), &named(b)),
        _ => named(row.keys[0]),
    };
    if let Some(how) = row.how {
        art = with_hint(art, how, ink, true);
    }
    if let Some(first) = row.first {
        art = beside(&with_hint(named(first), "+", ink, true), &art);
    }
    let above = LEGEND_INK_MID as u32 - SHEET_PITCH / 2;
    let row_len = art.w as usize * 4;
    let rgba = art.rgba[above as usize * row_len..(above + SHEET_PITCH) as usize * row_len].to_vec();
    UndoFace { rgba, w: art.w, h: SHEET_PITCH }
}

fn beside(a: &UndoFace, b: &UndoFace) -> UndoFace {
    let w = a.w + CHORD_GAP + b.w;
    let mut rgba = vec![0u8; (w * SLOT_H * 4) as usize];
    blit(&mut rgba, w, &a.rgba, a.w, a.h, 0, 0);
    blit(&mut rgba, w, &b.rgba, b.w, b.h, a.w + CHORD_GAP, 0);
    UndoFace { rgba, w, h: SLOT_H }
}

fn named(name: &str) -> UndoFace {
    button_face(match name {
        "UP" => ButtonLegend::Up,
        "DOWN" => ButtonLegend::Down,
        "LEFT" => ButtonLegend::Left,
        "RIGHT" => ButtonLegend::Right,
        "A" => ButtonLegend::A,
        "B" => ButtonLegend::B,
        "X" => ButtonLegend::X,
        "Y" => ButtonLegend::Y,
        "L1" => ButtonLegend::L1,
        "R1" => ButtonLegend::R1,
        "L2" => ButtonLegend::L2,
        "R2" => ButtonLegend::R2,
        "SELECT" => ButtonLegend::Select,
        "START" => ButtonLegend::Start,
        "MENU" => ButtonLegend::Menu,
        other => unreachable!("no button is named {other}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The clear margin of the words is wider than the gap: it must not wipe the last button.
    #[test]
    fn the_buttons_are_whole_beside_their_words() {
        let row = |first, key, how| SheetRow { first, keys: vec![key], how, does: "Save" };
        let rows = [
            row(Some("SELECT"), "R1", None),
            row(None, "R2", Some("Held")),
            row(None, "MENU", Some("Twice")),
        ];
        let pages = button_sheet_faces(&rows, Canvas::of((640, 480)));
        let arts = rows.each_ref().map(buttons);
        let column = arts.iter().map(|a| a.w).max().unwrap();
        for (i, art) in arts.iter().enumerate() {
            for y in 0..SHEET_PITCH {
                let at = ((i as u32 * SHEET_PITCH + y) * pages[0].w + column - art.w) as usize * 4;
                let len = art.w as usize * 4;
                let from = y as usize * len;
                let same = pages[0].rgba[at..at + len] == art.rgba[from..from + len];
                assert!(same, "row {i}, line {y}: the buttons are cut");
            }
        }
    }
}
