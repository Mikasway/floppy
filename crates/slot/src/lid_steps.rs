//! Sleep on the app: what is told to [`LidWatch`], and what is asked for again when it had no
//! effect. All of it from the loop that draws, so none of it waits.

use std::time::Duration;

use crate::app::{App, Phase};
use crate::lid_watch::{Saved, Step};

impl App {
    pub(crate) fn lid_closed(&mut self, took: Duration, game: bool, had_wifi: bool) {
        let saved = match (game, self.only_copy()) {
            (false, _) => Saved::NoGame,
            (true, false) => Saved::OnCard(took),
            (true, true) => Saved::Waiting,
        };
        let (now, secs) = (self.now(), self.lid_secs());
        self.lid.close(now, secs, saved, had_wifi);
    }

    pub(crate) fn lid_opened(&mut self) {
        let (now, secs, wifi) = (self.now(), self.lid_secs(), self.wifi_wanted());
        self.lid.open(now, secs, wifi);
    }

    /// The console goes off: worth a line when it slept.
    pub(crate) fn lid_power_off(&mut self) {
        if matches!(self.phase(), Phase::Doze { .. }) {
            let secs = self.lid_secs();
            self.lid.power_off(secs);
        }
    }

    pub(crate) fn lid_held_back(&mut self) {
        if matches!(self.phase(), Phase::Doze { .. }) {
            let secs = self.lid_secs();
            self.lid.held_back(secs);
        }
    }

    pub(crate) fn lid_tick(&mut self) {
        let now = self.now();
        for step in [Step::ScreenOff, Step::ScreenOn] {
            if self.lid.waits_for(step) {
                let seen = self.power.as_ref().and_then(|p| p.backlight_obeys());
                if self.lid.look(now, step, seen) {
                    if let Some(power) = &mut self.power {
                        power.push_backlight();
                    }
                }
            }
        }
        if self.lid.waits_for(Step::Wifi) {
            self.look_at_wifi();
        }
        if self.card_out || self.card_read_only {
            return;
        }
        let lines = self.lid.take_lines();
        if let (false, Some(root)) = (lines.is_empty(), &self.root) {
            self.lid_log.write(root, lines);
        }
    }

    fn look_at_wifi(&mut self) {
        if !self.wifi_wanted() {
            return self.lid.drop_step(Step::Wifi);
        }
        // Until the radio has answered, what is known of it is from before the sleep.
        let back = self.wifi_held && self.wifi_up() && !self.wifi_busy();
        // Only the shelf: on another screen, the player may be at the network by hand.
        if !back && !matches!(self.phase(), Phase::Shelf) {
            return;
        }
        // Let go, it is taken again by the shelf, from the start.
        if self.lid.look(self.now(), Step::Wifi, Some(back)) && !self.wifi_busy() {
            self.release_radio();
        }
    }

    /// What the session sees of the sound. True when the output must be started again.
    pub fn lid_sound(&mut self, quiet: bool, alive: Option<bool>) -> bool {
        let now = self.now();
        self.lid.look(now, Step::SoundOff, Some(quiet));
        self.lid.look(now, Step::SoundOn, alive)
    }

    fn lid_secs(&mut self) -> i64 {
        self.lid.zone = self.zone();
        self.power.as_ref().map_or(0, |p| p.now())
    }
}
