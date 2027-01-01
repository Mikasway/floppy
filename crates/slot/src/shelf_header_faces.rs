//! The header of a collection's shelf, drawn into one texture: again when the shelf's
//! name, the language or the canvas' width changes.

use slot_gfx::{Compositor, TexId};
use slot_ui::i18n::{lang, Lang};
use slot_ui::Emblem;

use crate::app::App;

/// What the texture shows, and what it was drawn with.
#[derive(Clone, Debug, PartialEq)]
pub struct HeaderKey {
    pub name: String,
    pub lang: Lang,
    pub canvas_w: u32,
    /// The drawing before the name.
    pub emblem: Option<Emblem>,
}

#[derive(Default)]
pub struct ShelfHeaderSync {
    tex: Option<TexId>,
    shown: Option<HeaderKey>,
}

impl HeaderKey {
    /// What the header must show now (none off a collection's shelf): set between
    /// the corners of a collection's page, so a long name is cut.
    pub fn of(app: &App) -> Option<HeaderKey> {
        let name = app.shelf_header_view()?;
        let canvas = app.canvas();
        Some(HeaderKey {
            name,
            lang: lang(),
            canvas_w: slot_ui::shelf_header_room(canvas.w, app.collection_page_corners()) as u32,
            emblem: app.header_emblem(),
        })
    }

    pub fn face(&self) -> slot_ui::UndoFace {
        slot_ui::shelf_header_face(&self.name, self.emblem, self.canvas_w as f32)
    }
}

impl ShelfHeaderSync {
    /// Whether the texture must be drawn again for `key`.
    pub fn stale(&self, key: &HeaderKey) -> bool {
        self.shown.as_ref() != Some(key)
    }

    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some(key) = HeaderKey::of(app) else {
            if self.shown.take().is_some() {
                app.set_shelf_header_face(None);
            }
            return;
        };
        if !self.stale(&key) {
            return;
        }
        let face = key.face();
        let id = match self.tex {
            Some(id) => {
                compositor.update_texture(id, face.w, face.h, &face.rgba);
                id
            }
            None => compositor.create_texture(face.w, face.h, &face.rgba),
        };
        self.tex = Some(id);
        app.set_shelf_header_face(Some((id, face.w, face.h)));
        self.shown = Some(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(lang: Lang) -> HeaderKey {
        HeaderKey { name: "Final Fantasy".into(), lang, canvas_w: 720, emblem: None }
    }

    #[test]
    fn the_header_is_drawn_again_when_the_name_the_language_the_drawing_or_the_room_changes() {
        let sync = ShelfHeaderSync { tex: None, shown: Some(key(Lang::En)) };
        assert!(!sync.stale(&key(Lang::En)), "drawn again for nothing");
        assert!(sync.stale(&key(Lang::Fr)), "the language kept the old name");
        let other = HeaderKey { name: "Mario".into(), ..key(Lang::En) };
        assert!(sync.stale(&other), "another shelf kept the old header");
        let favorites = HeaderKey { emblem: Some(Emblem::Favorites), ..key(Lang::En) };
        assert!(sync.stale(&favorites), "the favorites kept the header of a collection of their name");
        assert!(sync.stale(&HeaderKey { canvas_w: 640, ..key(Lang::En) }), "kept the wider room");
        assert!(ShelfHeaderSync::default().stale(&key(Lang::En)));
    }
}
