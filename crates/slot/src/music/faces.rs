//! The player's screen in one texture, drawn again when what it shows changes.

use slot_gfx::{Compositor, TexId};
use slot_ui::i18n::{lang, Lang};
use slot_ui::music::Scene;

use crate::app::App;

pub use super::scene::of;

#[derive(Default)]
pub struct MusicSync {
    tex: Option<TexId>,
    shown: Option<(Scene, Lang)>,
}

impl MusicSync {
    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some(scene) = of(app) else {
            if self.shown.take().is_some() {
                app.set_music_face(None);
            }
            return;
        };
        let now = Some((scene, lang()));
        if self.shown == now {
            return;
        }
        self.shown = now;
        let Some((scene, _)) = &self.shown else {
            return;
        };
        let face = scene.picture();
        let id = match self.tex {
            Some(id) => {
                compositor.update_texture(id, face.w, face.h, &face.rgba);
                id
            }
            None => compositor.create_texture_nearest(face.w, face.h, &face.rgba),
        };
        self.tex = Some(id);
        app.set_music_face(Some(id));
    }
}
