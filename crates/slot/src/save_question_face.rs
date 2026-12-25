//! The faces of the question between two saves, drawn again when what it says changes.

use slot_gfx::{Compositor, TexId};
use slot_ui::i18n::{lang, Lang};
use slot_ui::{save_question_faces, SaveWords};

use crate::app::App;

#[derive(Default)]
pub struct SaveQuestionFace {
    said: Option<(SaveWords, Lang, bool)>,
    texes: Vec<TexId>,
}

impl SaveQuestionFace {
    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some(question) = app.save_question() else {
            return;
        };
        let say = (question.words().clone(), lang(), slot_ui::text::pixel());
        if self.said.as_ref() == Some(&say) {
            return;
        }
        let mut faces = Vec::new();
        for (i, f) in save_question_faces(&say.0).into_iter().enumerate() {
            match self.texes.get(i) {
                Some(tex) => compositor.update_texture(*tex, f.w, f.h, &f.rgba),
                None => self.texes.push(compositor.create_texture(f.w, f.h, &f.rgba)),
            }
            faces.push((self.texes[i], f.w, f.h));
        }
        app.set_save_question_faces(faces);
        self.said = Some(say);
    }
}
