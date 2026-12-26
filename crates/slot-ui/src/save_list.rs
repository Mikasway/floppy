//! The saves of a game the console can put back: the question between two of them
//! ([`crate::save_question_faces`]) with as many rows as there are, a few at a time.

use crate::footer_ink;
use crate::list_parts::SCROLL_THUMB_MIN;
use crate::message_frame::{message_detail_face, message_title_face, LINE_ROOM};
use crate::plate::UndoFace;
use crate::power_menu::{MENU_H, MENU_INK, MENU_PAD};
use crate::quick_menu::{prompt_legends, DIM_INK, SCROLL_W};
use crate::save_question::{cut, drawable, line, rows, said};

/// How many rows show at once.
pub const SAVE_ROWS: usize = 5;
/// The scroll bar and what is left clear before it, past the empty side of the dates.
const SCROLL_ROOM: u32 = 12;

/// One save of the list, in the words of the code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveRow {
    /// What it was kept before, or that it is the one in place.
    pub name: &'static str,
    /// `None` for a clock that was wrong.
    pub date: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveList {
    pub game: String,
    pub rows: Vec<SaveRow>,
    pub picked: usize,
}

impl SaveList {
    /// The first row that shows: the picked one is never the last while others follow.
    pub fn start(&self) -> usize {
        let most = self.rows.len().saturating_sub(SAVE_ROWS);
        (self.picked + 2).saturating_sub(SAVE_ROWS).min(most)
    }
}

/// The title, the game, the rows that show, the line under them, then Back and Put back for the
/// dark bar and for the light one.
pub fn save_list_faces(list: &SaveList) -> Vec<UndoFace> {
    let mut faces = vec![
        message_title_face("Which save to play?"),
        line(&cut(&drawable(&list.game), LINE_ROOM), MENU_INK),
        shown(list),
        message_detail_face("The other one is kept."),
    ];
    for light in [false, true] {
        faces.extend(prompt_legends(footer_ink(light), "Back", "Put back"));
    }
    faces
}

/// The rows that show and the bar of a list that goes on. As wide wherever the list is: the
/// frame around it would change size under the player's thumb.
fn shown(list: &SaveList) -> UndoFace {
    let names: Vec<String> = list.rows.iter().map(|r| said(r.name)).collect();
    let date = |r: &SaveRow| r.date.clone().unwrap_or_else(|| said("Date unknown"));
    let dates: Vec<String> = list.rows.iter().map(date).collect();
    let count = names.len();
    let scrolls = count > SAVE_ROWS;
    let all = rows(&names, &dates, list.picked, if scrolls { SCROLL_ROOM } else { 0 });
    if !scrolls {
        return all;
    }
    let row = (all.w * MENU_H * 4) as usize;
    let start = list.start();
    let mut rgba = all.rgba[start * row..(start + SAVE_ROWS) * row].to_vec();
    let h = SAVE_ROWS as u32 * MENU_H;
    let thumb = (h / count as u32).max(SCROLL_THUMB_MIN as u32);
    let top = (h - thumb) * list.picked as u32 / (count as u32 - 1);
    // Its ink ends where that of the other lines may.
    let right = all.w - MENU_PAD;
    for y in 0..h {
        let (ink, alpha) = match (top..top + thumb).contains(&y) {
            true => (MENU_INK, 0xff),
            false => (DIM_INK, 0x4d),
        };
        for x in right - SCROLL_W as u32..right {
            let at = ((y * all.w + x) * 4) as usize;
            rgba[at..at + 4].copy_from_slice(&[ink[0], ink[1], ink[2], alpha]);
        }
    }
    UndoFace { rgba, w: all.w, h }
}
