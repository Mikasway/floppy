//! The header of a collection's shelf, drawn into one texture: again when the shelf's
//! name, the language, the bar's colour, the canvas' width or the room the trophy
//! counter leaves it changes.

use slot_gfx::{Compositor, TexId};
use slot_ui::i18n::{lang, Lang};

use crate::app::App;

/// What the texture shows, and what it was drawn with.
#[derive(Clone, Debug, PartialEq)]
pub struct HeaderKey {
    pub name: String,
    pub lang: Lang,
    pub canvas_w: u32,
    /// The favorites have their heart before the name.
    pub heart: bool,
    /// The light bar: the plate is made of its stuff.
    pub light: bool,
}

#[derive(Default)]
pub struct ShelfHeaderSync {
    tex: Option<TexId>,
    shown: Option<HeaderKey>,
}

impl HeaderKey {
    /// What the header must show now (none off a collection's shelf): set beside the trophy
    /// counter when the wall shows it, or between the corners of a collection's page, so a long
    /// name is cut.
    pub fn of(app: &App) -> Option<HeaderKey> {
        let name = app.shelf_header_view()?;
        let canvas = app.canvas();
        let counter = app
            .shown_trophy_plate()
            .map(|face| canvas.w - slot_ui::trophy_plate_rect(canvas, face)[0])
            .or(app.collection_page_corners());
        Some(HeaderKey {
            name,
            lang: lang(),
            canvas_w: slot_ui::shelf_header_room(canvas.w, counter) as u32,
            heart: app.header_has_heart(),
            light: app.light(),
        })
    }

    pub fn face(&self) -> slot_ui::UndoFace {
        let draw = if self.heart { slot_ui::favorites_header_face } else { slot_ui::shelf_header_face };
        draw(&self.name, self.canvas_w as f32, self.light)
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
        HeaderKey {
            name: "Final Fantasy".into(),
            lang,
            canvas_w: 720,
            heart: false,
            light: false,
        }
    }

    #[test]
    fn the_header_is_drawn_again_when_the_name_the_language_or_the_bar_changes() {
        let sync = ShelfHeaderSync {
            tex: None,
            shown: Some(key(Lang::En)),
        };
        assert!(!sync.stale(&key(Lang::En)), "drawn again for nothing");
        assert!(sync.stale(&key(Lang::Fr)), "the language kept the old name");
        let other = HeaderKey {
            name: "Mario".into(),
            ..key(Lang::En)
        };
        assert!(sync.stale(&other), "another shelf kept the old header");
        let light = HeaderKey { light: true, ..key(Lang::En) };
        assert!(sync.stale(&light), "the light bar kept the dark plate");
        assert_ne!(light.face().rgba, key(Lang::En).face().rgba, "the same plate over both bars");
        assert!(ShelfHeaderSync::default().stale(&key(Lang::En)));
    }

    #[test]
    fn the_header_is_drawn_again_when_the_trophy_counter_s_room_changes() {
        let sync = ShelfHeaderSync {
            tex: None,
            shown: Some(key(Lang::En)),
        };
        // "7 / 12" then "12 / 112": a wider counter leaves the header less room.
        for counter in [136.0, 146.0] {
            let room = slot_ui::shelf_header_room(720.0, Some(counter + 10.0));
            let beside = HeaderKey {
                canvas_w: room as u32,
                ..key(Lang::En)
            };
            assert!(sync.stale(&beside), "kept the room of no counter beside a {counter} one");
        }
    }
}
