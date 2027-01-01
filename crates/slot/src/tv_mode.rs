//! The picture and the sound follow the HDMI cable, a game going on or not.
//!
//! A TV that shows nothing must never leave the console black. So each time one is plugged in it
//! is on trial, noted in `/run` before the picture moves: the player says on the TV that it is
//! seen (`tv_question`), or it comes back by itself. Should slot hang or stop during the trial,
//! the next start finds the note and leaves that TV alone until its cable is pulled.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use slot_gfx::tv::{to_panel, to_tv, Disp, Output};

use crate::audio::tv as sound;

const NOTE: &str = "slot-tv";
const TRIAL: &str = "trial";
const STAYS: &str = "stays";
const REFUSED: &str = "refused";

/// The cable is looked at this often, and has to say the same twice: a plug going in bounces.
const LOOK: Duration = Duration::from_millis(500);

/// The sound is written some 11 ms at a time: its thread has let go of the TV by then.
const SOUND_LEAVES: Duration = Duration::from_millis(150);

/// A trial lasts no longer, slot hung or not: the question's time and a slow start before it.
const TRIAL_MAX: Duration = Duration::from_secs(60);

pub struct TvMode<O: Output = Disp> {
    out: O,
    panel: (u32, u32),
    note: PathBuf,
    /// Leaves slot, which its launcher starts again.
    give_up: fn(),
    trial: Option<Arc<AtomicBool>>,
    on: bool,
    plugged: bool,
    changed: bool,
    look_at: Option<Instant>,
}

impl TvMode {
    /// `None` on a console whose picture cannot go to a TV. To be called before the sound opens.
    pub fn open() -> Option<TvMode> {
        let out = Disp::default();
        if !out.switchable() {
            return None;
        }
        // The RG28XX's panel stands on its side: slot turns the picture for it, not for a TV.
        let panel = out.panel().filter(|(w, h)| w >= h)?;
        Some(TvMode::start(out, panel, crate::app::run_dir().join(NOTE), leave_slot))
    }
}

/// At once: what hangs may be what a clean exit waits for.
fn leave_slot() {
    eprintln!("slot: tv: nobody answered and slot hangs, starting again on the console");
    #[cfg(unix)]
    unsafe {
        libc::_exit(0)
    }
}

impl<O: Output> TvMode<O> {
    fn start(out: O, panel: (u32, u32), note: PathBuf, give_up: fn()) -> Self {
        let (on, plugged) = (out.on_tv(), out.plugged());
        let mut tv = TvMode {
            out,
            panel,
            note,
            give_up,
            trial: None,
            on,
            plugged,
            changed: false,
            look_at: None,
        };
        let noted = std::fs::read_to_string(&tv.note).ok();
        match noted.as_deref() {
            _ if !plugged => tv.unplugged(),
            None => tv.try_it(),
            Some(STAYS) => {
                if !tv.on && !tv.go() {
                    tv.write(REFUSED);
                }
            }
            Some(_) => tv.refuse(),
        }
        sound::set(tv.on);
        tv
    }

    pub fn on(&self) -> bool {
        self.on
    }

    /// The TV has the picture, and nobody said it shows.
    pub fn asking(&self) -> bool {
        self.trial.is_some()
    }

    /// Follows the cable. True when the picture moved, or tried to. `may_go` holds back the way to
    /// the TV only: without one, the panel is the only screen left.
    pub fn poll(&mut self, now: Instant, may_go: bool) -> bool {
        if self.look_at.is_some_and(|at| now < at) {
            return false;
        }
        self.look_at = Some(now + LOOK);
        let plugged = self.out.plugged();
        let changed = plugged != self.plugged;
        let settled = std::mem::replace(&mut self.changed, changed) && changed;
        if !settled || (plugged && !may_go) {
            return false;
        }
        self.plugged = plugged;
        self.changed = false;
        eprintln!("slot: tv: cable {}", if plugged { "in" } else { "out" });
        let was = self.on;
        match plugged {
            true => self.try_it(),
            false => self.unplugged(),
        }
        plugged || was
    }

    pub fn answer(&mut self, stays: bool) {
        eprintln!("slot: tv: {}", if stays { "the picture stays there" } else { "back to the console" });
        match stays {
            true => {
                self.end_trial();
                self.write(STAYS);
            }
            false => self.refuse(),
        }
    }

    /// slot leaves, and what comes next, a PSP game or a port, knows nothing of the TV. Back in
    /// slot, the TV that was kept gets the picture again with no question.
    pub fn leave(&mut self) {
        if self.on {
            self.back();
        }
    }

    fn try_it(&mut self) {
        // Without its note a hang would start again on the same black TV.
        if !self.write(TRIAL) {
            return;
        }
        let over = Arc::new(AtomicBool::new(false));
        let (seen, give_up) = (over.clone(), self.give_up);
        let guard = std::thread::Builder::new().name("slot-tv".into()).spawn(move || {
            let began = Instant::now();
            while began.elapsed() < TRIAL_MAX {
                std::thread::sleep(LOOK);
                if seen.load(Ordering::Relaxed) {
                    return;
                }
            }
            give_up();
        });
        if let Err(e) = guard {
            eprintln!("slot: tv: no guard, the picture stays here: {e}");
            self.write(REFUSED);
            return;
        }
        self.trial = Some(over);
        if !self.go() {
            self.end_trial();
            self.write(REFUSED);
        }
    }

    fn refuse(&mut self) {
        self.write(REFUSED);
        self.leave();
        self.end_trial();
    }

    fn unplugged(&mut self) {
        self.leave();
        self.end_trial();
        if let Err(e) = std::fs::remove_file(&self.note) {
            if e.kind() != std::io::ErrorKind::NotFound {
                eprintln!("slot: tv: {}: {e}", self.note.display());
            }
        }
    }

    fn end_trial(&mut self) {
        if let Some(trial) = self.trial.take() {
            trial.store(true, Ordering::Relaxed);
        }
    }

    fn go(&mut self) -> bool {
        self.on = to_tv(&mut self.out, self.panel);
        sound::set(self.on);
        self.on
    }

    fn back(&mut self) {
        // The sound first: a write to the TV's card would wait for ever once the picture is gone.
        self.on = false;
        sound::set(false);
        self.out.wait(SOUND_LEAVES);
        to_panel(&mut self.out, self.panel);
    }

    fn write(&self, what: &str) -> bool {
        let wrote = std::fs::write(&self.note, what);
        if let Err(e) = &wrote {
            eprintln!("slot: tv: {}: {e}", self.note.display());
        }
        wrote.is_ok()
    }
}

#[cfg(test)]
#[path = "tv_mode_tests.rs"]
mod tests;
