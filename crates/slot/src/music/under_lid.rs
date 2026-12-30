//! The music that goes on with the lid closed. Nothing else does: the saves are written and the
//! screen is off, as for any sleep. `lid.sh` puts the console off by itself unless a fresh note
//! says that music is heard, so a slot that stops, or music that stops, ends as it always did.

use std::path::{Path, PathBuf};

use slot_input::Millis;

use super::deck::Heard;
use crate::app::{App, Phase};

/// Longest without a sound, a slow card included, before it counts as over.
const SILENT_MS: Millis = 10_000;
/// Between two notes: `lid.sh` believes one for 20 seconds.
const NOTE_MS: Millis = 5_000;
/// On the charger with Repeat on, no battery ends it.
const WHOLE_MS: Millis = 12 * 3_600_000;

pub struct UnderLid {
    /// `lid.sh` reads it: how long the console was up when music was last heard.
    note: PathBuf,
    /// How long the console has been up: no clock that is set can move it.
    uptime: PathBuf,
    on: bool,
    since: Millis,
    /// How far the track was, and since when it has not moved.
    heard: (u64, u64),
    heard_at: Millis,
    noted_at: Option<Millis>,
}

impl UnderLid {
    pub fn new(run: &Path, uptime: PathBuf) -> UnderLid {
        let note = run.join("slot-music");
        UnderLid { note, uptime, on: false, since: 0, heard: (0, 0), heard_at: 0, noted_at: None }
    }

    /// Music is playing with the lid closed.
    pub fn on(&self) -> bool {
        self.on
    }

    fn begin(&mut self, now: Millis) {
        (self.on, self.since) = (true, now);
        (self.heard, self.heard_at, self.noted_at) = ((0, 0), now, None);
    }

    fn hears(&mut self, heard: &Heard, now: Millis) {
        let (turn, ms) = self.heard;
        if heard.turn == turn && heard.ms > ms {
            self.heard_at = now;
        }
        self.heard = (heard.turn, heard.ms);
    }

    fn over(&self, now: Millis) -> bool {
        now.saturating_sub(self.heard_at) >= SILENT_MS || now.saturating_sub(self.since) >= WHOLE_MS
    }

    /// Only what was heard since the last note is worth another.
    fn note(&mut self, now: Millis) {
        if self.noted_at.is_some_and(|at| self.heard_at <= at || now.saturating_sub(at) < NOTE_MS) {
            return;
        }
        self.noted_at = Some(now);
        if let Err(e) = self.write() {
            eprintln!("slot: {}: {e}", self.note.display());
        }
    }

    /// Whole or not at all.
    fn write(&self) -> std::io::Result<()> {
        let up = std::fs::read_to_string(&self.uptime)?;
        let whole = up.split('.').next().unwrap_or_default();
        let new = self.note.with_extension("new");
        std::fs::write(&new, format!("{whole}\n"))?;
        std::fs::rename(&new, &self.note)
    }

    fn end(&mut self) {
        self.on = false;
        let _ = std::fs::remove_file(&self.note);
    }
}

impl App {
    pub fn set_under_lid(&mut self, under_lid: UnderLid) {
        self.under_lid = under_lid;
    }

    /// Sleep, with the music if it plays at this moment.
    pub(crate) fn close_lid(&mut self) {
        if !self.under_lid.on && (self.sounds() || self.music.passes()) {
            self.under_lid.begin(self.now());
        }
        self.doze();
    }

    /// A track of the player's plays, and not on mute.
    fn sounds(&self) -> bool {
        self.output_volume() > 0 && self.music_may_play() && self.music.order().is_some_and(|order| !order.paused)
    }

    pub(crate) fn hears_under_lid(&mut self, heard: &Heard) {
        let now = self.now();
        self.under_lid.hears(heard, now);
    }

    /// Holds the time before power off for as long as music is heard. Once it is not, that time
    /// starts, from the whole of it.
    pub(crate) fn tick_under_lid(&mut self) {
        if !self.under_lid.on {
            return;
        }
        let now = self.now();
        if !matches!(self.phase(), Phase::Doze { .. }) {
            return self.under_lid.end();
        }
        self.hold_doze();
        if self.sounds() && !self.under_lid.over(now) {
            return self.under_lid.note(now);
        }
        self.under_lid.end();
        if !self.shutting_down() {
            self.sleep_on();
        }
    }
}
