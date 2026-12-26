//! The question of a game two consoles played each on its own: which of the two saves to play.
//! A row for each, its console on the left and its date on the right.

use crate::footer_ink;
use crate::lettering::{self, Face};
use crate::message_frame::{message_detail_face, message_title_face, LINE_ROOM};
use crate::plate::{blit, UndoFace};
use crate::power_menu::{DETAIL_PX, MENU_H, MENU_INK, MENU_PAD};
use crate::quick_menu::{
    prompt_legends, quick_name_face_at, quick_name_pointer_face, row_ink, PIXEL_VALUE,
    POINTER_BLEED,
};
use crate::text;

/// What the question says beside its own words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveWords {
    /// The game, when it may be another than the one being started.
    pub game: Option<String>,
    /// The console the save in place came from, empty when it gave no name.
    pub from: String,
    /// When each save was made, the one in place first. `None` for a clock that was wrong.
    pub dates: [Option<String>; 2],
}

/// More letters than a row ever holds.
const LETTERS_MAX: usize = 64;

/// The title, the two rows with the one in place lit, then with the one of this console, the line
/// under them, the two legends for the dark bar, the two for the light one, and last the game's
/// line if there is one.
pub fn save_question_faces(words: &SaveWords) -> Vec<UndoFace> {
    let from = match drawable(&words.from) {
        name if name.is_empty() => said("Other console"),
        name => name,
    };
    let names = [from, said("This console")];
    let dates = [0, 1].map(|i| words.dates[i].clone().unwrap_or_else(|| said("Date unknown")));
    let mut faces = vec![message_title_face("Which save to play?")];
    faces.extend(rows(names, dates));
    faces.push(message_detail_face("The other one is kept."));
    for light in [false, true] {
        faces.extend(prompt_legends(footer_ink(light), "Back", "Play"));
    }
    if let Some(game) = &words.game {
        faces.push(line(&cut(&drawable(game), LINE_ROOM), MENU_INK));
    }
    faces
}

fn said(words: &str) -> String {
    crate::i18n::tr(words).into_owned()
}

/// Both rows in one picture, each lit in turn: as two lines of the question they would stand
/// apart. As wide as the wider one, so that the names and the dates line up. A name too long is
/// cut, a date never.
fn rows(names: [String; 2], dates: [String; 2]) -> Vec<UndoFace> {
    let pointer = quick_name_pointer_face();
    // Its ink is MENU_PAD from the sides of a face: pointer, name and date never overlap.
    let left = pointer.w + MENU_PAD;
    let date_w = dates.iter().map(|d| wide(d)).fold(0.0, f32::max);
    let room = LINE_ROOM - (left + 2 * MENU_PAD) as f32 - date_w;
    let names = names.map(|n| cut(&n, room));
    let of = |texts: &[String; 2]| {
        let faces = texts.iter().map(|t| line(t, MENU_INK).w);
        faces.max().unwrap_or(0)
    };
    let w = left + of(&names) + of(&dates);
    let pair = |picked: usize| {
        let mut both = Vec::new();
        for (i, (name, date)) in names.iter().zip(&dates).enumerate() {
            let lit = i == picked;
            // One at a time: the pointer has more above it than a row.
            let mut rgba = vec![0u8; (w * MENU_H * 4) as usize];
            if lit {
                let above = (POINTER_BLEED * pointer.w * 4) as usize;
                let rows = &pointer.rgba[above..];
                blit(&mut rgba, w, rows, pointer.w, MENU_H, MENU_PAD, 0);
            }
            let (name, date) = (line(name, row_ink(lit)), line(date, row_ink(lit)));
            blit(&mut rgba, w, &name.rgba, name.w, name.h, left, 0);
            blit(&mut rgba, w, &date.rgba, date.w, date.h, w - date.w, 0);
            both.extend(rgba);
        }
        UndoFace { rgba: both, w, h: 2 * MENU_H }
    };
    vec![pair(0), pair(1)]
}

/// As small as the line under the rows: a name and a date hold side by side at 640.
fn line(s: &str, ink: [u8; 3]) -> UndoFace {
    quick_name_face_at(s, DETAIL_PX, ink)
}

/// How wide `s` is as a row says it.
fn wide(s: &str) -> f32 {
    let upper = s.to_uppercase();
    match (text::pixel(), text::label_font()) {
        (true, _) => lettering::advance_px(PIXEL_VALUE, &upper) as f32,
        (false, Some(font)) => {
            text::line_width(font, &upper, DETAIL_PX, text::tracking_for(DETAIL_PX))
        },
        (false, None) => 0.0,
    }
}

fn cut(s: &str, room: f32) -> String {
    let mut kept: Vec<char> = s.chars().take(LETTERS_MAX).collect();
    if s.chars().count() == kept.len() && wide(s) <= room {
        return s.to_string();
    }
    loop {
        let said = format!("{}...", kept.iter().collect::<String>().trim_end());
        if wide(&said) <= room || kept.pop().is_none() {
            return said;
        }
    }
}

/// `s` on one line, without what the letters of this style do not draw: a trade mark, an emoji.
pub fn drawable(s: &str) -> String {
    let font = text::label_font();
    let drawn = |c: &char| {
        c.to_uppercase().all(|c| match text::pixel() {
            true => lettering::has_glyph(Face::Title, c),
            false => font.is_some_and(|f| f.lookup_glyph_index(c) != 0),
        })
    };
    let words = s.split_whitespace().map(|w| w.chars().filter(drawn).collect::<String>());
    words.filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}
