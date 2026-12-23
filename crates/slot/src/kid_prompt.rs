//! The question asked before Kid Mode turns on: its lines, then its two legends.

use slot_ui::{footer_ink, menu_detail_face, menu_face, prompt_legends, UndoFace};

pub fn kid_prompt_faces() -> Vec<UndoFace> {
    let [cancel, on] = prompt_legends(footer_ink(false), "Cancel", "Turn On");
    vec![
        menu_face("Turn on Kid Mode?"),
        menu_detail_face("Settings and editing lock."),
        menu_detail_face("To unlock: START, SELECT, L2 and R2"),
        menu_detail_face("held while turning on."),
        cancel,
        on,
    ]
}
