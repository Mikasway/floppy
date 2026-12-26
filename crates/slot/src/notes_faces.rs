//! The faces of the list of notes: only the rows on screen are drawn, a file can hold thousands.

use slot_gfx::TexId;
use slot_ui::{
    net_window, note_face, quick_list_label_cuts, quick_list_label_face, LabelCuts, NetLine,
    UndoFace, NOTE_WIDEST, QUICK_EDGE, QUICK_LABEL_X,
};

use crate::app::App;
use crate::notes::{Rows, ADD};
use crate::search_faces::Pictures;

#[derive(Default)]
pub struct NotesSync {
    shown: Option<(usize, Vec<String>)>,
    /// The textures of the rows, kept for the next ones.
    pool: Vec<TexId>,
}

impl NotesSync {
    pub fn sync(&mut self, app: &mut App, pictures: &mut impl Pictures) {
        let canvas = app.canvas();
        let Some((notes, selected)) = app.note_view() else {
            self.shown = None;
            return;
        };
        let (first, len) = net_window(canvas, notes.len() + 1, selected);
        // The row that adds one is not a note: no note is empty.
        let words = |at: usize| {
            at.checked_sub(1)
                .map_or(String::new(), |at| notes[at].clone())
        };
        let now = (first, (first..first + len).map(words).collect::<Vec<_>>());
        if self.shown.as_ref() == Some(&now) {
            return;
        }
        let room = canvas.w - QUICK_EDGE - QUICK_LABEL_X;
        let mut spare = std::mem::take(&mut self.pool).into_iter();
        let mut up = |face: UndoFace| {
            let id = pictures.put(spare.next(), &face);
            self.pool.push(id);
            (id, face.w, face.h)
        };
        let lines = now.1.iter().map(|note| {
            let (faces, cuts) = match note.is_empty() {
                true => (
                    [false, true].map(|lit| quick_list_label_face(ADD, lit)),
                    quick_list_label_cuts(ADD),
                ),
                // The one picked scrolls to its end; the others stop at the edge.
                false => (
                    [(false, room), (true, NOTE_WIDEST)]
                        .map(|(lit, room)| note_face(note, lit, room)),
                    LabelCuts::typed(),
                ),
            };
            NetLine {
                label: faces.map(&mut up),
                cuts,
                value: None,
                lock: false,
                bars: None,
            }
        });
        let lines = lines.collect();
        self.pool.extend(spare);
        app.set_note_rows(Rows { first, lines });
        self.shown = Some(now);
    }
}
