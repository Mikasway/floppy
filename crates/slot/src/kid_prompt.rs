//! The question asked before Kid Mode turns on: its lines, then its two legends.

use slot_ui::{menu_detail_face, menu_face, prompt_legends, UndoFace};

use crate::prompt_faces::prompt_faces;

pub fn kid_prompt_faces() -> Vec<UndoFace> {
    let lines = vec![
        menu_face("Turn on Kid Mode?"),
        menu_detail_face("Settings and editing lock."),
        menu_detail_face("To unlock: START, SELECT, L2 and R2"),
        menu_detail_face("held while turning on."),
    ];
    prompt_faces(lines, |ink| prompt_legends(ink, "Cancel", "Turn On"))
}
