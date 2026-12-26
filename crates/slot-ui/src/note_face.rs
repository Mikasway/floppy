//! A note's row, as the player typed it: a password in capitals, or translated, would be wrong.

use crate::plate::UndoFace;
use crate::quick_menu::{quick_layout_face, row_ink};
use crate::text;

const NOTE_PX: f32 = 24.0;
/// The most a note's face is drawn over: a line from a computer has no end.
pub const NOTE_WIDEST: f32 = 2880.0;

/// The note on one line in `room`, ended by three dots after a whole letter when it is longer.
pub fn note_face(note: &str, lit: bool, room: f32) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let px = text::whole_px(NOTE_PX);
    let layout = text::Layout {
        lines: vec![fitted(font, note, px, room.min(NOTE_WIDEST))],
        px,
        tracking: 0.0,
        lettering: None,
    };
    quick_layout_face(font, &layout, row_ink(lit))
}

fn fitted(font: &fontdue::Font, note: &str, px: f32, room: f32) -> String {
    const DOTS: &str = "...";
    let left = room - text::line_width(font, DOTS, px, 0.0);
    let (mut pen, mut keep) = (0.0, 0);
    for (at, ch) in note.char_indices() {
        if pen <= left {
            keep = at;
        }
        pen += font.metrics(ch, px).advance_width;
        if pen > room {
            return format!("{}{DOTS}", note[..keep].trim_end());
        }
    }
    note.to_string()
}
