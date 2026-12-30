//! The player's screen in one texture, drawn again when what it shows changes.

use slot_gfx::{Compositor, TexId};
use slot_input::Millis;
use slot_ui::i18n::{lang, Lang};
use slot_ui::music::Scene;

use crate::app::App;

pub use super::scene::of;

/// Between two pictures that differ only by what moves by itself: the console is slow, and warm.
pub(super) const MOVES_MS: Millis = 125;

#[derive(Default)]
pub struct MusicSync {
    tex: Option<TexId>,
    shown: Option<(Scene, Lang)>,
    shown_at: Millis,
}

impl MusicSync {
    /// A key is answered at once, what moves by itself in its time.
    fn waits(&self, next: &Option<(Scene, Lang)>, now: Millis) -> bool {
        let moves = match (&self.shown, next) {
            (Some((was, before)), Some((is, after))) => before == after && was.goes_on_in(is),
            _ => false,
        };
        moves && now.saturating_sub(self.shown_at) < MOVES_MS
    }

    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some(scene) = of(app) else {
            if self.shown.take().is_some() {
                app.set_music_face(None);
            }
            return;
        };
        let now = Some((scene, lang()));
        if self.shown == now || self.waits(&now, app.now()) {
            return;
        }
        (self.shown, self.shown_at) = (now, app.now());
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
