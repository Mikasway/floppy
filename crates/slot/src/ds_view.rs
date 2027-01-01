use slot_gfx::{Canvas, Compositor, Draw, TexId, DS_SCREEN_H, DS_SCREEN_W};

use crate::ds_screens::{both, View};
use crate::frames::FrameRef;
use crate::session::Session;

#[derive(Default)]
pub struct DsView {
    still: Option<TexId>,
    /// The small one of the two screens drawn at once.
    small: Option<TexId>,
    rgba: Vec<u8>,
    last: Vec<u8>,
    view: View,
}

pub fn playing(session: &Session) -> bool {
    #[cfg(feature = "nds")]
    {
        let app = session.app();
        matches!(app.phase(), crate::app::Phase::Playing { .. })
            && app.playing_platform() == slot_store::Platform::Nds
            && session.emu().is_some()
    }
    #[cfg(not(feature = "nds"))]
    {
        let _ = session;
        false
    }
}

pub fn seated(session: &Session) -> bool {
    #[cfg(feature = "nds")]
    {
        session
            .app()
            .seated_cart()
            .is_some_and(|c| c.platform == slot_store::Platform::Nds)
    }
    #[cfg(not(feature = "nds"))]
    {
        let _ = session;
        false
    }
}

fn frame(session: &Session) -> Option<FrameRef> {
    let frame = session.frame().filter(|_| playing(session))?;
    (frame.len() >= (DS_SCREEN_W * DS_SCREEN_H * 2 * 4) as usize).then_some(frame)
}

pub fn direct(session: &Session) -> bool {
    let app = session.app();
    playing(session) && !app.game_menu_open() && app.in_game_menu().is_none()
}

impl DsView {
    pub fn swap_game(
        &mut self,
        draws: &mut Vec<Draw>,
        session: &Session,
        compositor: &mut Compositor,
        screen: crate::screen::Screen,
    ) {
        if !seated(session) {
            self.last.clear();
            return;
        }
        let app = session.app();
        let view = match app.one_panel_ds() {
            true => app.ds_view(),
            false => View { both: false, top: screen == crate::screen::Screen::Top },
        };
        let fresh = match frame(session) {
            Some(frame) => {
                self.last.clear();
                self.last.extend_from_slice(&frame);
                true
            }
            None => view != self.view && !self.last.is_empty(),
        };
        if fresh {
            self.view = view;
            self.still = Some(self.take(view.top, self.still, compositor, true));
            if view.both {
                self.small = Some(self.take(!view.top, self.small, compositor, false));
            }
        }
        self.put(draws, app.canvas());
    }

    fn put(&self, draws: &mut Vec<Draw>, canvas: Canvas) {
        let Some(tex) = self.shown() else {
            return;
        };
        let small = self.small.filter(|_| self.view.both);
        while let Some(at) = draws.iter().position(|d| matches!(d, Draw::Game)) {
            match small {
                None => draws[at] = Draw::Shot { tex },
                Some(small) => {
                    let places = both(canvas).into_iter().zip([tex, small]);
                    draws.splice(at..=at, places.map(|(rect, tex)| Draw::Screen { tex, rect }));
                }
            }
        }
    }

    /// The picture drawn last, while the game it came from is in the slot: the next one loads
    /// under the blank panel.
    fn shown(&self) -> Option<TexId> {
        self.still.filter(|_| !self.last.is_empty())
    }

    pub fn showing_top(&self) -> bool {
        self.view.top
    }

    pub fn last_frame(&self) -> Option<&[u8]> {
        (!self.last.is_empty()).then_some(&self.last[..])
    }

    fn take(
        &mut self,
        top: bool,
        into: Option<TexId>,
        compositor: &mut Compositor,
        sharp: bool,
    ) -> TexId {
        let n = (DS_SCREEN_W * DS_SCREEN_H) as usize;
        let from = if top { 0 } else { n * 4 };
        self.rgba.clear();
        self.rgba.reserve(n * 4);
        for px in self.last[from..from + n * 4].chunks_exact(4) {
            self.rgba.extend_from_slice(&[px[2], px[1], px[0], 0xff]);
        }
        match into {
            Some(id) => {
                compositor.update_texture(id, DS_SCREEN_W, DS_SCREEN_H, &self.rgba);
                id
            }
            None if sharp => compositor.create_texture_nearest(DS_SCREEN_W, DS_SCREEN_H, &self.rgba),
            None => compositor.create_texture(DS_SCREEN_W, DS_SCREEN_H, &self.rgba),
        }
    }
}

pub fn set_touch(session: &Session, at: Option<(u8, u8)>) {
    if let Some(emu) = session.emu().filter(|_| playing(session)) {
        emu.set_touch(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_that_left_the_slot_leaves_no_picture_to_the_next_one() {
        let mut view = DsView {
            still: Some(TexId::from_raw(1)),
            last: vec![0xff; 4],
            ..DsView::default()
        };
        let mut paused = vec![Draw::Game];
        view.put(&mut paused, Canvas::FRAMED);
        assert!(
            matches!(paused[0], Draw::Shot { tex } if tex == TexId::from_raw(1)),
            "a paused game lost its picture"
        );
        // What `swap_game` does once no DS game is seated.
        view.last.clear();
        let mut loading = vec![Draw::Game];
        view.put(&mut loading, Canvas::FRAMED);
        assert!(
            matches!(loading[0], Draw::Game),
            "the next game loads under the last one's picture"
        );
    }

    #[test]
    fn both_screens_take_the_place_of_the_game_under_what_is_drawn_over_it() {
        let [large, small] = [TexId::from_raw(1), TexId::from_raw(2)];
        let view = DsView {
            still: Some(large),
            small: Some(small),
            last: vec![0xff; 4],
            view: View { both: true, top: true },
            ..DsView::default()
        };
        let mut draws = vec![Draw::Game, Draw::Capture];
        view.put(&mut draws, Canvas::FRAMED);
        let [a, b] = both(Canvas::FRAMED);
        let screens = [Draw::Screen { tex: large, rect: a }, Draw::Screen { tex: small, rect: b }];
        assert_eq!(draws, [screens[0], screens[1], Draw::Capture]);
    }
}
