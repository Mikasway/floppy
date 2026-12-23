//! The faces of a question that fills the screen: its lines, then its two legends for the dark
//! bar and its two for the light one.

use slot_ui::{footer_ink, UndoFace};

pub fn prompt_faces(
    lines: Vec<UndoFace>,
    legends: impl Fn([u8; 3]) -> [UndoFace; 2],
) -> Vec<UndoFace> {
    let bars = [false, true].map(|light| legends(footer_ink(light)));
    lines.into_iter().chain(bars.into_iter().flatten()).collect()
}
