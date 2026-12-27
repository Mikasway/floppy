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
    pub name: String,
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

impl HeaderKey {
    /// What the header must show now (none off an automatic shelf): set beside the trophy
    /// counter when the wall shows it, or between the corners of a collection's page, so a long
    /// name is said short.
    pub fn of(app: &App) -> Option<HeaderKey> {
        let (name, emblem) = app.series_header_view()?;
        let canvas = app.canvas();
        let counter = app
            .shown_trophy_plate()
            .map(|face| canvas.w - slot_ui::trophy_plate_rect(canvas, face)[0])
            .or(app.collection_page_corners());
        Some(HeaderKey {
            name: name.to_string(),
            emblem,
            pixel: slot_ui::text::pixel(),
            lang: lang(),
            canvas_w: slot_ui::series_header_room(canvas.w, counter) as u32,
        })
    }
}

impl SeriesHeaderSync {
    /// Whether the texture must be drawn again for `key`.
    pub fn stale(&self, key: &HeaderKey) -> bool {
        self.shown.as_ref() != Some(key)
    }

    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some(key) = HeaderKey::of(app) else {
            if self.shown.take().is_some() {
                app.set_series_header_face(None);
            }
            return;
        };
        if !self.stale(&key) {
            return;
        }
        let face = slot_ui::series_header_face(&key.name, key.emblem, key.canvas_w as f32);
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
            name: "Final Fantasy".into(),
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
            name: "Mario".into(),
            emblem: Some(Emblem::Mario),
            ..key(false, Lang::En)
        };
        assert!(sync.stale(&other), "another shelf kept the old header");
        assert!(SeriesHeaderSync::default().stale(&key(false, Lang::En)));
    }

    #[test]
    fn the_header_is_drawn_again_when_the_trophy_counter_s_room_changes() {
        let sync = SeriesHeaderSync {
            tex: None,
            shown: Some(key(false, Lang::En)),
        };
        // "7 / 12" then "12 / 112": a wider counter leaves the header less room.
        for counter in [136.0, 146.0] {
            let room = slot_ui::series_header_room(720.0, Some(counter + 10.0));
            let beside = HeaderKey {
                canvas_w: room as u32,
                ..key(false, Lang::En)
            };
            assert!(sync.stale(&beside), "kept the room of no counter beside a {counter} one");
        }
    }
}
