//! The player on the app's wall: when its shelf is in sight, and when it may be heard.

use slot_gfx::{Draw, TexId};
use slot_input::{Action, Btn};
use slot_store::SOUND_MAX;

use super::deck::{Heard, Order};
use super::stream::End;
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
        let up = self.music.view() == View::Player && self.music.loaded();
        self.shows_music() && up && self.music.bad().is_none()
    }

    /// The player's own, which alone goes on under a closed lid: the shelf's music never does.
    pub(crate) fn music_may_play(&self) -> bool {
        let lid = self.under_lid.on() && matches!(self.phase(), Phase::Doze { .. }) && self.sound_is_ours();
        (self.sound_is_free() || lid) && !self.kid_one_shelf()
    }

    /// Never beside a game or in its place, nor once slot goes: those have the sound, and the card.
    fn sound_is_free(&self) -> bool {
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
        );
        calm && self.sound_is_ours()
    }

    fn sound_is_ours(&self) -> bool {
        !self.shutting_down() && !self.relaunching() && !self.server_open()
    }

    /// The track that must be in the ring now.
    pub fn music_order(&self) -> Option<Order> {
        let shelf = || self.music.shelf_order().filter(|_| self.sound_is_free());
        self.music.order().filter(|_| self.music_may_play()).or_else(shelf)
    }

    /// The console's volume, and under it that of the shelf's music while it is what plays.
    pub fn music_volume(&self) -> u8 {
        let volume = self.output_volume();
        match self.music.shelf_order() {
            Some(_) => (u16::from(volume) * u16::from(self.shelf_music())).div_ceil(u16::from(SOUND_MAX)) as u8,
            None => volume,
        }
    }

    pub fn music_heard(&mut self, heard: Heard) {
        let now = self.now();
        // Asked of the card itself: only when a file fails, not at each frame.
        let card_in = heard.end != Some(End::Bad) || self.card_is_in();
        self.hears_under_lid(&heard);
        self.music.heard(heard, now, card_in);
    }

    pub(crate) fn tick_music(&mut self, dt: f32) {
        if !self.music_may_play() {
            self.music.rest();
        }
        let (now, seen) = (self.now(), self.shows_music());
        self.music.tick(now, dt, seen);
        if !self.scroll_shelf_titles() {
            self.music.stand_still();
        }
        // After the music has gone past a file that can't be read.
        self.tick_under_lid();
        let on = self.shelf_music() > 0;
        let calm = on && self.sound_is_free();
        // On its own shelf the player is there for that.
        let free = calm && !self.on_music() && self.output_volume() > 0;
        self.music.tick_shelf(now, on, calm, free);
        // Said to who looks at the tapes, not at each start of the shelf's music.
        if seen && std::mem::take(&mut self.music.cut) {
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
        if self.music.on_tapes() {
            slot_ui::draw_bare_bar(canvas, self.slot_faces, out);
            self.draw_shelf_footer(out);
        }
    }
}
