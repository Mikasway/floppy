//! The card alarm's faces, drawn again when the file they name changes.

use slot_gfx::Compositor;
use slot_ui::{alarm_face, Toast};

use crate::app::App;

#[derive(Default)]
pub struct AlarmFace {
    named: Option<(String, &'static str)>,
}

impl AlarmFace {
    pub fn sync(&mut self, app: &App, compositor: &mut Compositor) {
        let failing = app.failing_save();
        if failing == self.named {
            return;
        }
        let said = failing
            .as_ref()
            .map(|(file, cause)| (file.as_str(), *cause));
        for toast in Toast::all().into_iter().filter(|t| t.alarm()) {
            if let Some(tex) = app.toast_tex(toast) {
                let face = alarm_face(toast, said);
                compositor.update_texture(tex, face.w, face.h, &face.rgba);
            }
        }
        self.named = failing;
    }
}
