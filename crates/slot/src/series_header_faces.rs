//! The header of an automatic collection's shelf, drawn into one texture: again when the shelf's
//! name or emblem, the type (pixel mode), the language, the canvas' width or the room the trophy
//! counter leaves it changes.

use slot_gfx::{Compositor, TexId};
use slot_ui::i18n::{lang, Lang};
use slot_ui::Emblem;

use crate::app::App;

/// What the texture shows, and what it was drawn with.
#[derive(Clone, Debug, PartialEq)]
pub struct HeaderKey {
    pub name: &'static str,
    pub emblem: Option<Emblem>,
    pub pixel: bool,
    pub lang: Lang,
    pub canvas_w: u32,
}

#[derive(Default)]
pub struct SeriesHeaderSync {
    tex: Option<TexId>,
    shown: Option<HeaderKey>,
}

impl SeriesHeaderSync {
    /// Whether the texture must be drawn again for `key`.
    pub fn stale(&self, key: &HeaderKey) -> bool {
        self.shown.as_ref() != Some(key)
    }

    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some((name, emblem)) = app.series_header_view() else {
            if self.shown.take().is_some() {
                app.set_series_header_face(None);
            }
            return;
        };
        // Set beside the trophy counter when it shows: a long name is cut sooner.
        let canvas = app.canvas();
        let counter = app
            .achievements()
            .plate_face()
            .map(|face| canvas.w - slot_ui::trophy_plate_rect(canvas, face)[0]);
        let canvas_w = slot_ui::series_header_room(canvas.w, counter);
        let key = HeaderKey {
            name,
            emblem,
            pixel: slot_ui::text::pixel(),
            lang: lang(),
            canvas_w: canvas_w as u32,
        };
        if !self.stale(&key) {
            return;
        }
        let face = slot_ui::series_header_face(name, emblem, canvas_w);
        let id = match self.tex {
            Some(id) => {
                compositor.update_texture(id, face.w, face.h, &face.rgba);
                id
            }
            None => compositor.create_texture(face.w, face.h, &face.rgba),
        };
        self.tex = Some(id);
        app.set_series_header_face(Some((id, face.w, face.h)));
        self.shown = Some(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(pixel: bool, lang: Lang) -> HeaderKey {
        HeaderKey {
            name: "Final Fantasy",
            emblem: Some(Emblem::FinalFantasy),
            pixel,
            lang,
            canvas_w: 720,
        }
    }

    #[test]
    fn the_header_is_drawn_again_when_the_type_or_the_language_changes() {
        let sync = SeriesHeaderSync {
            tex: None,
            shown: Some(key(false, Lang::En)),
        };
        assert!(!sync.stale(&key(false, Lang::En)), "drawn again for nothing");
        assert!(sync.stale(&key(true, Lang::En)), "pixel mode kept the old letters");
        assert!(sync.stale(&key(false, Lang::Fr)), "the language kept the old name");
        let other = HeaderKey {
            name: "Mario",
            emblem: Some(Emblem::Mario),
            ..key(false, Lang::En)
        };
        assert!(sync.stale(&other), "another shelf kept the old header");
        assert!(SeriesHeaderSync::default().stale(&key(false, Lang::En)));
    }
}
