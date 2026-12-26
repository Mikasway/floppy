//! The faces of the found games. A search can find hundreds: only the rows on screen get their
//! words drawn and a line made.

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

/// Where the pictures go: the compositor, or a test's own list.
pub trait Pictures {
    /// Puts `face` in the picture `old`, or in a new one.
    fn put(&mut self, old: Option<TexId>, face: &UndoFace) -> TexId;
}

impl Pictures for Compositor {
    fn put(&mut self, old: Option<TexId>, face: &UndoFace) -> TexId {
        match old {
            Some(id) => {
                self.update_texture(id, face.w, face.h, &face.rgba);
                id
            }
            None => self.create_texture(face.w, face.h, &face.rgba),
        }
    }
}

pub(crate) fn reuse(pictures: &mut impl Pictures, spare: &mut Vec<TexId>, face: &UndoFace) -> NetFace {
    (pictures.put(spare.pop(), face), face.w, face.h)
}

/// The rows drawn before that no longer show, and those that show and are still to draw, once
/// each.
pub(crate) fn turnover<'a, 's>(
    drawn: impl Iterator<Item = &'a Row>,
    shown: &'s [Row],
) -> (Vec<Row>, Vec<&'s Row>) {
    let drawn: Vec<&Row> = drawn.collect();
    let gone = drawn.iter().filter(|r| !shown.contains(r)).map(|r| (*r).clone());
    let mut fresh: Vec<&'s Row> = Vec::new();
    for row in shown {
        if !drawn.contains(&row) && !fresh.contains(&row) {
            fresh.push(row);
        }
    }
    (gone.collect(), fresh)
}

impl SearchSync {
    pub fn sync(&mut self, app: &mut App, pictures: &mut impl Pictures) {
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
        let (gone, fresh) = turnover(self.texts.keys(), &key.0);
        for row in &gone {
            let pair = self.texts.remove(row);
            self.spare.extend(pair.into_iter().flatten().map(|f| f.0));
        }
        let room = result_room(canvas);
        for row in fresh {
            let pair = [false, true].map(|lit| {
                let face = result_row_face(&row.title, &row.place, room, lit);
                reuse(pictures, &mut self.spare, &face)
            });
            self.texts.insert(row.clone(), pair);
        }
        let legends = *self.legends.get_or_insert_with(|| {
            [false, true].map(|light| {
                prompt_legends(footer_ink(light), "Back", "Show").map(|face| {
                    let (id, w, _) = reuse(pictures, &mut self.spare, &face);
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
        app.set_search_faces(Faces {
            lines: key.0.iter().map(line).collect(),
            first: start,
            count,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn row(title: &str) -> Row {
        Row {
            title: title.into(),
            place: "Game Boy".into(),
        }
    }

    #[test]
    fn only_the_rows_that_come_are_drawn_and_two_alike_once() {
        let [a, b, c] = ["a", "b", "c"].map(row);
        let shown = [b.clone(), c.clone(), c.clone()];
        let (gone, fresh) = turnover([&a, &b].into_iter(), &shown);
        assert_eq!(gone, [a]);
        assert_eq!(fresh, [&c]);
        let (gone, fresh) = turnover(shown[..2].iter(), &shown);
        assert!(gone.is_empty() && fresh.is_empty());
    }
}
