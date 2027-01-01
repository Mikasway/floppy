//! Turning the music off: from the player, where its tape comes out, or from the menu of any
//! shelf. Nothing is left in the player, so the shelf's own music is free to come back.

use slot_input::Millis;

use super::levels::Bars;
use super::{door, Music, View};
use crate::app::App;

impl Music {
    /// A track is in the player, playing or paused.
    pub fn loaded(&self) -> bool {
        self.loaded.is_some()
    }

    /// Off at once, back where the player was opened from.
    pub fn off(&mut self) {
        (self.loaded, self.bad, self.put_in, self.leaving) = (None, None, None, None);
        self.levels = Bars::default();
        if self.view == View::Player {
            self.view = if self.here().is_some() { self.came_from } else { View::Shelf };
        }
    }

    /// The same from the player: silent at once, and its tape is seen coming out.
    pub(super) fn eject(&mut self, now: Millis) {
        let last = self.player(now, 0);
        self.off();
        if let Some(last) = last {
            (self.leaving, self.view) = (Some((last, now)), View::Player);
        }
    }

    /// Ends the pictures of the tape coming out, all seen or not.
    pub(super) fn shut(&mut self) {
        if self.leaving.is_some() {
            self.off();
        }
    }

    pub(super) fn tick_door(&mut self, now: Millis) {
        if self.leaving.as_ref().is_some_and(|(_, since)| now.saturating_sub(*since) >= door::WAY_MS) {
            self.shut();
        }
    }
}

impl App {
    /// From the menu, whose row goes with the track.
    pub(crate) fn turn_off_music(&mut self) {
        self.music.off();
        self.open_quick_menu();
    }
}
