//! The legends of the album screens (saved states, screenshots, guide and the help pages) and
//! where they stand on the dark plate: the menus' V3 buttons and words, on the plate's middle row.

use crate::bitmaps::ButtonLegend;
use crate::draw::{Canvas, Draw, TexId};
use crate::footer_ink;
use crate::hud::PLATE_H;
use crate::i18n::{lang, Lang};
use crate::plate::UndoFace;
use crate::quick_menu::{button_face, button_pair, join_faces, leave_word, up_down_pair, with_hint, LEGEND_INK_MID};
use crate::shot_viewer::PAN_KEY;

/// A legend of the album screens: `key` as their tables name it, the word on its inner side.
/// "Leave" is Back's short word, where Retour leaves no room for the others.
/// The plate is dark in both themes, and so is the ink's.
pub fn album_legend_face(key: &str, label: &str, right: bool) -> UndoFace {
    let button = match key {
        "A" => button_face(ButtonLegend::A),
        "B" => button_face(ButtonLegend::B),
        "X" => button_face(ButtonLegend::X),
        "Y" => button_face(ButtonLegend::Y),
        "SELECT" => button_face(ButtonLegend::Select),
        "MENU" => button_face(ButtonLegend::Menu),
        "START" => button_face(ButtonLegend::Start),
        // It goes all four ways.
        PAN_KEY => join_faces(
            &button_pair(ButtonLegend::Left, ButtonLegend::Right),
            &up_down_pair(),
        ),
        other => unreachable!("no V3 button is named {other}"),
    };
    let label = if label == "Leave" { leave_word() } else { label };
    with_hint(button, label, Some(footer_ink(false)), !right)
}

/// What X takes back in the saved states. French has room for one word beside the dots, and it is
/// not Annuler: that one leaves without a change everywhere else, and X may remove a save.
pub fn undo_legend_face(label: &str) -> UndoFace {
    let word = match (lang(), label) {
        (Lang::Fr, _) => "Undo",
        (_, "undo save") => "Undo Save",
        (_, "undo load") => "Undo Load",
        (_, "undo reset") => "Undo Reset",
        _ => label,
    };
    album_legend_face("X", word, true)
}

/// Draws one side of the bottom plate.
pub fn draw_album_legends(
    canvas: Canvas,
    legends: &[(TexId, u32)],
    right: bool,
    out: &mut Vec<Draw>,
) {
    let y = canvas.h - PLATE_H / 2.0 - LEGEND_INK_MID;
    let legends: Vec<_> = legends.iter().map(|&face| (face, 1.0)).collect();
    crate::draw_legends(canvas, &legends, right, y, out);
}
