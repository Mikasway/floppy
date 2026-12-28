//! The words of a shelf shown as a list. A shelf can have hundreds of games: only the rows on
//! screen are drawn, and the chosen one's two lines.

use std::collections::HashMap;

use slot_gfx::TexId;
use slot_ui::i18n::{lang, Lang};
use slot_ui::{chosen_row_faces, list_mark_faces, shelf_list_window, shelf_row_face, ChosenRow, NetFace, ShelfListFaces};

use crate::app::App;
use crate::search::Row;
use crate::search_faces::{reuse, turnover, Pictures};

#[derive(Default)]
pub struct ShelfListSync {
    texts: HashMap<Row, NetFace>,
    chosen: Option<(usize, Row, ChosenRow)>,
    marks: Option<[NetFace; 2]>,
    spare: Vec<TexId>,
    shown: Option<(Vec<Row>, usize, usize, usize)>,
    /// The style, the language, the width and whether long titles scroll.
    look: Option<(bool, Lang, u32, bool)>,
}

impl ShelfListSync {
    pub fn sync(&mut self, app: &mut App, pictures: &mut impl Pictures) {
        let Some((count, selected)) = app.list_place() else {
            if self.look.is_some() {
                self.release();
                app.set_shelf_list_faces(ShelfListFaces::default());
            }
            return;
        };
        let canvas = app.canvas();
        let scroll = app.scroll_shelf_titles();
        let look = (slot_ui::text::pixel(), lang(), canvas.w as u32, scroll);
        if self.look != Some(look) {
            self.release();
            self.look = Some(look);
        }
        let (first, len) = shelf_list_window(count, selected);
        let key = (app.list_rows(first, len), first, count, selected);
        if self.shown.as_ref() == Some(&key) {
            return;
        }
        let (gone, fresh) = turnover(self.texts.keys(), &key.0);
        for row in &gone {
            self.spare.extend(self.texts.remove(row).map(|f| f.0));
        }
        for row in fresh {
            let face = shelf_row_face(&row.title, &row.place, canvas);
            self.texts.insert(row.clone(), reuse(pictures, &mut self.spare, &face));
        }
        let row = &key.0[selected - first];
        if self.chosen.as_ref().is_none_or(|(at, was, _)| (*at, was) != (selected, row)) {
            self.drop_chosen();
            let faces = chosen_row_faces(&row.title, &row.place, canvas, scroll);
            let lines = faces.map(|face| reuse(pictures, &mut self.spare, &face));
            self.chosen = Some((selected, row.clone(), ChosenRow { lines, since: app.now() }));
        }
        let marks = *self
            .marks
            .get_or_insert_with(|| list_mark_faces().map(|face| (pictures.put(None, &face), face.w, face.h)));
        app.set_shelf_list_faces(ShelfListFaces {
            rows: key.0.iter().map(|row| self.texts[row]).collect(),
            first,
            count,
            selected,
            chosen: self.chosen.as_ref().map(|c| c.2),
            marks: Some(marks),
        });
        self.shown = Some(key);
    }

    fn drop_chosen(&mut self) {
        self.spare.extend(self.chosen.take().into_iter().flat_map(|c| c.2.lines.map(|f| f.0)));
    }

    fn release(&mut self) {
        self.spare.extend(self.texts.drain().map(|(_, face)| face.0));
        self.drop_chosen();
        self.shown = None;
        self.look = None;
    }
}
