//! The card alarm's face, drawn again when it or the file it names changes.

use slot_gfx::{Compositor, TexId};
use slot_ui::{alarm_face, CartFace, Toast};

use crate::app::App;
use crate::failing_names::Named;

#[derive(Default)]
pub struct AlarmFace {
    drawn: Option<(Toast, Option<Named>)>,
}

impl AlarmFace {
    pub fn sync(&mut self, app: &App, compositor: &mut Compositor) {
        if let Some((tex, face)) = self.due(app) {
            compositor.update_texture(tex, face.w, face.h, &face.rgba);
        }
    }

    /// The face to draw again, if any: the one on the screen only, as the name may change every
    /// few seconds with a game running.
    pub fn due(&mut self, app: &App) -> Option<(TexId, CartFace)> {
        let toast = app.alarm_toast()?;
        let tex = app.toast_tex(toast)?;
        let failing = app.failing_save();
        let now = Some((toast, failing.clone()));
        if self.drawn == now {
            return None;
        }
        self.drawn = now;
        let said = failing.as_ref().map(|(file, cause)| (file.as_str(), *cause));
        Some((tex, alarm_face(toast, said)))
    }
}
