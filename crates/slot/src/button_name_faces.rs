//! The names of a game's own buttons, as its console calls them, on the page of its controls.

use slot_gfx::TexId;
use slot_store::Platform;
use slot_ui::i18n::{lang, Lang};
use slot_ui::{quick_list_label_cuts, quick_list_label_face, QuickRow};

use crate::app::App;
use crate::search_faces::Pictures;

#[derive(Default)]
pub struct ButtonNames {
    shown: Option<(Platform, Lang)>,
    /// The rows of the page that name a button, each with its two pictures.
    rows: Vec<(QuickRow, [TexId; 2])>,
}

impl ButtonNames {
    pub fn sync(&mut self, app: &mut App, pictures: &mut impl Pictures) {
        if !app.in_game_menu().is_some_and(QuickRow::local_controls) {
            return;
        }
        let platform = app.playing_platform();
        // The labels are all drawn again when the letters change.
        let kept = self.rows.iter().all(|(row, own)| app.label_face(*row) == Some(own[0]));
        if kept && self.shown == Some((platform, lang())) {
            return;
        }
        self.shown = Some((platform, lang()));
        let mut old = std::mem::take(&mut self.rows).into_iter();
        for row in QuickRow::LocalScope.page() {
            let Some(button) = row.local_game_button() else {
                continue;
            };
            let name = match button.name_on(platform) {
                same if same == button.label() => row.label(),
                own => own,
            };
            let old = old.next().map(|(_, own)| own);
            let mut at = 0;
            let faces = [false, true].map(|lit| {
                let face = quick_list_label_face(name, lit);
                let tex = pictures.put(old.map(|own| own[at]), &face);
                at += 1;
                (tex, face.w, face.h)
            });
            app.set_label_face(*row, faces, quick_list_label_cuts(name));
            self.rows.push((*row, faces.map(|f| f.0)));
        }
    }
}
