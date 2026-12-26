//! The faces of the kept copies, drawn again when the list or the row picked changes.

use slot_gfx::{Compositor, TexId};
use slot_ui::i18n::{lang, Lang};
use slot_ui::{save_list_faces, SaveList};

use crate::app::App;

#[derive(Default)]
pub struct CopiesScreenFace {
    said: Option<(SaveList, Lang, bool)>,
    texes: Vec<TexId>,
}

impl CopiesScreenFace {
    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some(list) = app.copies_screen().and_then(|c| c.shown()) else {
            return;
        };
        let say = (list.clone(), lang(), slot_ui::text::pixel());
        if self.said.as_ref() == Some(&say) {
            return;
        }
        let mut faces = Vec::new();
        for (i, f) in save_list_faces(&say.0).into_iter().enumerate() {
            match self.texes.get(i) {
                Some(tex) => compositor.update_texture(*tex, f.w, f.h, &f.rgba),
                None => self.texes.push(compositor.create_texture(f.w, f.h, &f.rgba)),
            }
            faces.push((self.texes[i], f.w, f.h));
        }
        app.set_copies_faces(faces);
        self.said = Some(say);
    }
}
