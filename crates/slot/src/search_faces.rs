//! The faces of the found games. A search can find hundreds: only the rows on screen get their
//! words drawn, the others stand in with the first of those until scrolled to.

use std::collections::HashMap;

use slot_gfx::{Compositor, TexId};
use slot_ui::i18n::{lang, Lang};
use slot_ui::{
    footer_ink, net_window, prompt_legends, result_room, result_row_face, LabelCuts, NetFace,
    NetLine, UndoFace,
};

use crate::app::App;
use crate::search::{Faces, Row};

/// What the words are drawn for: the style, the language and the width.
type Look = (bool, Lang, u32);

#[derive(Default)]
pub struct SearchSync {
    texts: HashMap<Row, [NetFace; 2]>,
    legends: Option<[[(TexId, u32); 2]; 2]>,
    spare: Vec<TexId>,
    shown: Option<(Vec<Row>, usize, usize)>,
    look: Option<Look>,
}

fn reuse(compositor: &mut Compositor, spare: &mut Vec<TexId>, face: &UndoFace) -> NetFace {
    let id = match spare.pop() {
        Some(id) => {
            compositor.update_texture(id, face.w, face.h, &face.rgba);
            id
        }
        None => compositor.create_texture(face.w, face.h, &face.rgba),
    };
    (id, face.w, face.h)
}

impl SearchSync {
    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some((count, selected)) = app.search().place() else {
            if self.look.is_some() {
                self.release();
                app.set_search_faces(Faces::default());
            }
            return;
        };
        let canvas = app.canvas();
        let look = (slot_ui::text::pixel(), lang(), canvas.w as u32);
        if self.look != Some(look) {
            self.release();
            self.look = Some(look);
        }
        let (start, len) = net_window(canvas, count, selected);
        let key = (app.search().rows(start, len), start, count);
        if self.shown.as_ref() == Some(&key) || key.0.is_empty() {
            return;
        }
        let spare = &mut self.spare;
        self.texts.retain(|row, pair| {
            let kept = key.0.contains(row);
            if !kept {
                spare.extend(pair.map(|f| f.0));
            }
            kept
        });
        let room = result_room(canvas);
        for row in &key.0 {
            if !self.texts.contains_key(row) {
                let pair = [false, true].map(|lit| {
                    let face = result_row_face(&row.title, &row.place, room, lit);
                    reuse(compositor, &mut self.spare, &face)
                });
                self.texts.insert(row.clone(), pair);
            }
        }
        let legends = *self.legends.get_or_insert_with(|| {
            [false, true].map(|light| {
                prompt_legends(footer_ink(light), "Back", "Show").map(|face| {
                    let (id, w, _) = reuse(compositor, &mut self.spare, &face);
                    (id, w)
                })
            })
        });
        let line = |row: &Row| NetLine {
            label: self.texts[row],
            cuts: LabelCuts::default(),
            value: None,
            lock: false,
            bars: None,
        };
        let lines = (0..count)
            .map(
                |at| match at.checked_sub(start).and_then(|i| key.0.get(i)) {
                    Some(row) => line(row),
                    None => line(&key.0[0]),
                },
            )
            .collect();
        app.set_search_faces(Faces {
            lines,
            legends: Some(legends),
        });
        self.shown = Some(key);
    }

    fn release(&mut self) {
        self.spare
            .extend(self.texts.drain().flat_map(|(_, pair)| pair.map(|f| f.0)));
        let legends = self.legends.take().into_iter().flatten().flatten();
        self.spare.extend(legends.map(|l| l.0));
        self.shown = None;
        self.look = None;
    }
}
