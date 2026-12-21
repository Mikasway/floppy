//! The faces of the cheat list. A game can have a hundred cheats and more: only the rows on
//! screen get their words drawn, the others stand in with the first row's until scrolled to.

use std::collections::HashMap;

use slot_gfx::{Compositor, TexId};
use slot_ui::{
    net_window, quick_list_label_cuts, quick_list_label_face, quick_value_face, NetFace, NetLine,
    UndoFace,
};

use crate::app::App;

const ON: &str = "On";
const OFF: &str = "Off";

type Shown = (Vec<(String, bool)>, usize, usize);

#[derive(Default)]
pub struct CheatSync {
    texts: HashMap<String, [NetFace; 2]>,
    values: Option<[[NetFace; 2]; 2]>,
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

impl CheatSync {
    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some((rows, selected)) = app.cheat_view() else {
            if self.shown.take().is_some() {
                for (_, pair) in self.texts.drain() {
                    self.spare.extend(pair.map(|f| f.0));
                }
                if let Some(values) = self.values.take() {
                    self.spare.extend(values.into_iter().flatten().map(|f| f.0));
                }
                app.set_cheat_faces(Vec::new());
            }
            return;
        };
        if rows.is_empty() {
            return;
        }
        let (start, len) = net_window(app.canvas(), rows.len(), selected);
        let window = rows[start..start + len].to_vec();
        let key = (window, start, rows.len());
        if self.shown.as_ref() == Some(&key) {
            return;
        }
        let wanted: Vec<&str> = key
            .0
            .iter()
            .map(|(label, _)| label.as_str())
            .collect();
        let stale: Vec<String> = self
            .texts
            .keys()
            .filter(|t| !wanted.contains(&t.as_str()))
            .cloned()
            .collect();
        for t in stale {
            if let Some(pair) = self.texts.remove(&t) {
                self.spare.extend(pair.map(|f| f.0));
            }
        }
        for t in &wanted {
            if !self.texts.contains_key(*t) {
                let pair = [false, true]
                    .map(|lit| reuse(compositor, &mut self.spare, &quick_list_label_face(t, lit)));
                self.texts.insert(t.to_string(), pair);
            }
        }
        let values = self.values.get_or_insert_with(|| {
            [OFF, ON].map(|s| {
                [false, true].map(|lit| reuse(compositor, &mut self.spare, &quick_value_face(s, lit)))
            })
        });
        let line = |(label, on): &(String, bool)| NetLine {
            label: self.texts[label],
            cuts: quick_list_label_cuts(label),
            value: Some(values[*on as usize]),
            lock: false,
            bars: None,
        };
        let stand_in = line(&key.0[0]);
        let lines = (0..rows.len())
            .map(|at| match at.checked_sub(start).and_then(|i| key.0.get(i)) {
                Some(row) => line(row),
                None => stand_in.clone(),
            })
            .collect();
        app.set_cheat_faces(lines);
        self.shown = Some(key);
    }
}
