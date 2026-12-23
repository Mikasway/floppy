//! The question asked before Kid Mode turns on: its lines, then its two legends.

use slot_ui::{message_detail_face, message_title_face, prompt_legends, UndoFace};

use crate::prompt_faces::prompt_faces;

pub fn kid_prompt_faces() -> Vec<UndoFace> {
    let lines = vec![
        message_title_face("Turn on Kid Mode?"),
        message_detail_face("Settings and editing lock."),
        message_detail_face("To unlock: START, SELECT, L2 and R2"),
        message_detail_face("held while turning on."),
    ];
    prompt_faces(lines, |ink| prompt_legends(ink, "Cancel", "Turn On"))
}
