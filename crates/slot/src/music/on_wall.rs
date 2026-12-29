//! The player on the app's wall: when its shelf is in sight, and when it may be heard.

use slot_gfx::{Draw, TexId};
use slot_input::{Action, Btn};

use super::deck::{Heard, Order};
use super::{Music, View};
use crate::app::{App, Phase};

impl App {
    pub fn music(&self) -> &Music {
        &self.music
    }

    /// The player's own screen is the one drawn.
    pub fn shows_music(&self) -> bool {
        matches!(self.phase(), Phase::Shelf) && self.on_music()
    }

    /// The player's keys, on its shelf. The wall keeps what is its own: the shelves, the menu, and
    /// the volume, which Up and Down turn in the player.
    pub(crate) fn music_input(&mut self, action: Action) {
        let kept = self.music.keeps_shoulders();
        let volume = self.plays_in_sight();
        match action {
            Action::PreviousShelf if !kept => self.switch_shelf(-1),
            Action::NextShelf if !kept => self.switch_shelf(1),
            Action::QuickMenu => self.open_quick_menu(),
            Action::GbaDown(Btn::Up) if volume => _ = self.adjust(Action::VolumeUp),
            Action::GbaDown(Btn::Down) if volume => _ = self.adjust(Action::VolumeDown),
            _ => {
                let now = self.now();
                self.music.input(action, now);
            }
        }
    }

    /// The player itself is up, which has a gauge for the volume.
    pub(crate) fn plays_in_sight(&self) -> bool {
        self.shows_music() && self.music.view() == View::Player && self.music.bad().is_none()
    }

    /// Never beside a game or in its place, nor once slot goes: those have the sound, and the card.
    fn music_may_play(&self) -> bool {
        let calm = matches!(
            self.phase(),
            Phase::Shelf
                | Phase::QuickMenu { .. }
                | Phase::About
                | Phase::SetClock { .. }
                | Phase::Networks { .. }
                | Phase::NetworkScan { .. }
                | Phase::NetworkPage { .. }
                | Phase::RommPair
        ) || (self.under_lid.on() && matches!(self.phase(), Phase::Doze { .. }));
        calm && !self.shutting_down() && !self.relaunching() && !self.server_open() && !self.kid_one_shelf()
    }

    /// The track that must be in the ring now.
    pub fn music_order(&self) -> Option<Order> {
        self.music.order().filter(|_| self.music_may_play())
    }

    pub fn music_heard(&mut self, heard: Heard) {
        let now = self.now();
        let card_in = self.card_is_in();
        self.hears_under_lid(&heard);
        self.music.heard(heard, now, card_in);
    }

    pub(crate) fn tick_music(&mut self, dt: f32) {
        if !self.music_may_play() {
            self.music.rest();
        }
        let (now, seen) = (self.now(), self.shows_music());
        self.music.tick(now, dt, seen);
        // After the music has gone past a file that can't be read.
        self.tick_under_lid();
        if std::mem::take(&mut self.music.cut) {
            self.say_collection(slot_ui::i18n::tr("Too many tracks, some left out").into_owned());
        }
    }

    pub fn set_music_face(&mut self, face: Option<TexId>) {
        self.music_face = face;
    }

    pub(crate) fn draw_music(&self, out: &mut Vec<Draw>) {
        let Some(tex) = self.music_face else {
            return;
        };
        let canvas = self.canvas();
        out.push(Draw::Tex { tex, x: 0.0, y: 0.0, w: canvas.w, h: canvas.h, alpha: 1.0 });
    }
}
