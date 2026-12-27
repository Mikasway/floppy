//! The faces of the Auto Collections screen and of the player's collections, one list at a time. Only the rows on screen get their words drawn,
//! the others stand in with the first row's until scrolled to; everything is drawn again when
//! the type (pixel mode) or the language changes.

use std::collections::HashMap;

use slot_gfx::{Compositor, TexId};
use slot_ui::i18n::{lang, Lang};
use slot_ui::{
    check_box_face, footer_ink, net_window, prompt_legends, quick_name_cuts, quick_name_face,
    CheckLine, NetFace, UndoFace,
};

use crate::app::App;
use crate::auto_collections::AutoListFaces;
use crate::collection_list::TickRow;

/// The words on the screen: a name or a count, drawn as they are.
type Text = String;
type Shown = (Vec<TickRow>, usize, usize, (bool, Lang));

#[derive(Default)]
pub struct AutoListSync {
    texts: HashMap<Text, [NetFace; 2]>,
    fixed: Vec<TexId>,
    boxes: Option<[[NetFace; 2]; 2]>,
    legends: Option<[[(TexId, u32); 2]; 2]>,
    create: Option<[(TexId, u32); 2]>,
    style: Option<(bool, Lang)>,
    spare: Vec<TexId>,
    shown: Option<Shown>,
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

fn text_face(text: &Text, lit: bool) -> UndoFace {
    quick_name_face(text, lit)
}

impl AutoListSync {
    fn release(&mut self) {
        for (_, pair) in self.texts.drain() {
            self.spare.extend(pair.map(|f| f.0));
        }
        self.spare.append(&mut self.fixed);
        self.boxes = None;
        self.legends = None;
        self.create = None;
        self.style = None;
        self.shown = None;
    }

    fn fixed_faces(&mut self, compositor: &mut Compositor) {
        let mut make = |face: UndoFace, fixed: &mut Vec<TexId>, spare: &mut Vec<TexId>| {
            let f = reuse(compositor, spare, &face);
            fixed.push(f.0);
            f
        };
        let boxes = [false, true].map(|on| {
            [false, true]
                .map(|lit| make(check_box_face(on, lit), &mut self.fixed, &mut self.spare))
        });
        let legends = [false, true].map(|light| {
            prompt_legends(footer_ink(light), "Back", "Tick").map(|face| {
                let (id, w, _) = make(face, &mut self.fixed, &mut self.spare);
                (id, w)
            })
        });
        let create = [false, true].map(|light| {
            let [_, face] = prompt_legends(footer_ink(light), "Back", "Create");
            let (id, w, _) = make(face, &mut self.fixed, &mut self.spare);
            (id, w)
        });
        self.boxes = Some(boxes);
        self.legends = Some(legends);
        self.create = Some(create);
    }

    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some((rows, selected)) = app.tick_list_view() else {
            if self.style.is_some() {
                self.release();
                app.set_tick_list_faces(AutoListFaces::default());
            }
            return;
        };
        let style = (slot_ui::text::pixel(), lang());
        if self.style != Some(style) {
            self.release();
            self.fixed_faces(compositor);
            self.style = Some(style);
        }
        let (start, len) = net_window(app.canvas(), rows.len(), selected);
        let key = (rows[start..start + len].to_vec(), start, rows.len(), style);
        if self.shown.as_ref() == Some(&key) {
            return;
        }
        let wanted: Vec<Text> = key
            .0
            .iter()
            .flat_map(|r| std::iter::once(r.label.clone()).chain(r.count.map(|c| c.to_string())))
            .collect();
        let stale: Vec<Text> = self
            .texts
            .keys()
            .filter(|t| !wanted.contains(t))
            .cloned()
            .collect();
        for t in stale {
            if let Some(pair) = self.texts.remove(&t) {
                self.spare.extend(pair.map(|f| f.0));
            }
        }
        for t in &wanted {
            if !self.texts.contains_key(t) {
                let pair =
                    [false, true].map(|lit| reuse(compositor, &mut self.spare, &text_face(t, lit)));
                self.texts.insert(t.clone(), pair);
            }
        }
        let line = |r: &TickRow| CheckLine {
            label: self.texts[&r.label],
            cuts: quick_name_cuts(&r.label),
            count: r.count.map(|c| self.texts[&c.to_string()]),
            on: r.on,
        };
        let lines: Vec<CheckLine> = match key.0.first() {
            Some(first) => {
                let stand_in = line(first);
                (0..rows.len())
                    .map(|at| match at.checked_sub(start).and_then(|i| key.0.get(i)) {
                        Some(row) => line(row),
                        None => stand_in.clone(),
                    })
                    .collect()
            }
            None => Vec::new(),
        };
        app.set_tick_list_faces(AutoListFaces {
            lines,
            boxes: self.boxes,
            legends: self.legends,
            create: self.create,
        });
        self.shown = Some(key);
    }
}
