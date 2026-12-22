//! The face of the game that could not start, drawn again when what it says changes.

use slot_gfx::{Compositor, TexId};
use slot_ui::i18n::{lang, Lang};
use slot_ui::{launch_notice_face, LaunchNotice};

use crate::app::App;

#[derive(Default)]
pub struct LaunchNoticeFace {
    said: Option<(LaunchNotice, Lang)>,
    tex: Option<TexId>,
}

impl LaunchNoticeFace {
    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some(notice) = app.launch_notice() else {
            return;
        };
        if self.said.as_ref().is_some_and(|(n, l)| n == notice && *l == lang()) {
            return;
        }
        let face = launch_notice_face(notice);
        if face.w == 0 {
            return;
        }
        self.said = Some((notice.clone(), lang()));
        match self.tex {
            Some(tex) => compositor.update_texture(tex, face.w, face.h, &face.rgba),
            None => {
                let tex = compositor.create_texture(face.w, face.h, &face.rgba);
                self.tex = Some(tex);
                app.set_launch_notice_face(tex);
            }
        }
    }
}
