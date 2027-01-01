//! The words on the keys of the guide read on the second screen, drawn once for each opening: the
//! language may have changed since the last one.

use slot_gfx::TexId;
use slot_ui::{pad_face, PAD_WORDS};

use crate::app::App;
use crate::search_faces::Pictures;

#[derive(Default)]
pub struct PadSync([Option<TexId>; PAD_WORDS.len()]);

impl PadSync {
    pub fn sync(&mut self, app: &mut App, pictures: &mut impl Pictures) {
        if !app.wants_pad_faces() {
            return;
        }
        app.set_pad_faces(std::array::from_fn(|at| {
            let face = pad_face(PAD_WORDS[at]);
            let id = pictures.put(self.0[at], &face);
            self.0[at] = Some(id);
            (id, face.w, face.h)
        }));
    }
}
