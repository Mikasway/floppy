//! Whether the game keeps up with the screen, and which of slot's own helpers to give up when it
//! does not: Preemptive Frames one step at a time, then the recording that Rewind plays back.
//!
//! Times go in, a decision comes out. Nothing here reads a clock or knows the emulator. A cut
//! holds until the game ends: nothing is ever turned back up, so nothing swings back and forth.

use std::time::Duration;

// Every threshold below was picked at a desk and waits for a measure on the console.

/// A frame is late once its work takes more than this share of the time the screen gives it.
/// Waits for a measure on the console.
const LATE_PERCENT: u32 = 100;
/// How many frames are judged together: two seconds. Waits for a measure on the console.
const WINDOW: u32 = 120;
/// Late frames that make a window a bad one. The rewind takes a big state every 16 frames, so 7
/// times a window: more than that here would never blame it. Waits for a measure on the console.
const LATE_IN_WINDOW: u32 = 6;
/// Bad windows in a row before anything is cut. A loading or a save fills one, two when it falls
/// across both. Waits for a measure on the console.
const BAD_WINDOWS: u32 = 3;
/// The least share of the screen's time a helper must take to be blamed for a frame that would
/// have been late without it too. Waits for a measure on the console.
const WORTH_PERCENT: u32 = 10;

/// `EmuHandle::eased`: how many of the two preemptive frames this game no longer gets.
pub const REACTIVE: u8 = 0b011;
/// `EmuHandle::eased`: the rewind recording was stopped for this game.
pub const REWIND: u8 = 0b100;

/// The most preemptive frames a game eased this much gets.
pub fn most_frames(eased: u8) -> usize {
    crate::preempt::MAX_FRAMES.saturating_sub(usize::from(eased & REACTIVE))
}

/// `eased` once its preemptive frames are `frames` at most.
pub fn with_most_frames(eased: u8, frames: usize) -> u8 {
    (eased & !REACTIVE) | crate::preempt::MAX_FRAMES.saturating_sub(frames) as u8
}

/// What one frame took.
#[derive(Copy, Clone, Debug, Default)]
pub struct Work {
    /// All of it, the helpers included, the wait for the sound left out.
    pub all: Duration,
    /// Preemptive Frames: keeping the state, and playing frames again.
    pub reactive: Duration,
    /// Rewind: taking the state and handing it over.
    pub rewind: Duration,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Cut {
    /// One preemptive frame less.
    Reactive,
    /// No more rewind recording.
    Rewind,
}

/// The late frames one helper answers for.
#[derive(Default)]
struct Blame {
    late: u32,
    bad: u32,
}

impl Blame {
    fn frame(&mut self, budget: Duration, all: Duration, own: Duration) {
        let limit = budget * LATE_PERCENT / 100;
        let to_blame = all - own.min(all) <= limit || own >= budget * WORTH_PERCENT / 100;
        self.late += u32::from(all > limit && !own.is_zero() && to_blame);
    }

    /// The window is over: whether it is one bad window too many.
    fn close(&mut self) -> bool {
        self.bad = if self.late >= LATE_IN_WINDOW { self.bad + 1 } else { 0 };
        self.late = 0;
        self.bad >= BAD_WINDOWS
    }
}

#[derive(Default)]
pub struct KeepingUp {
    seen: u32,
    reactive: Blame,
    rewind: Blame,
}

impl KeepingUp {
    /// One frame played at normal speed, alone, with `budget` between two pictures.
    pub fn frame(&mut self, budget: Duration, work: Work) -> Option<Cut> {
        self.reactive.frame(budget, work.all, work.reactive);
        self.rewind.frame(budget, work.all, work.rewind);
        self.seen += 1;
        if self.seen < WINDOW {
            return None;
        }
        self.seen = 0;
        let (reactive, rewind) = (self.reactive.close(), self.rewind.close());
        let cut = match (reactive, rewind) {
            (true, _) => Cut::Reactive,
            (false, true) => Cut::Rewind,
            (false, false) => return None,
        };
        // What is left is judged afresh, without what was just cut.
        self.forget();
        Some(cut)
    }

    /// Paused, fast, rewinding or linked: what came before says nothing about what follows.
    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUDGET: Duration = Duration::from_micros(16_667);

    fn work(all: u64, reactive: u64, rewind: u64) -> Work {
        let us = Duration::from_micros;
        Work { all: us(all), reactive: us(reactive), rewind: us(rewind) }
    }

    /// The cuts made over `frames` frames, and the frame each came at.
    fn play(k: &mut KeepingUp, frames: u32, of: impl Fn(u32) -> Work) -> Vec<(u32, Cut)> {
        (0..frames).filter_map(|f| k.frame(BUDGET, of(f)).map(|c| (f + 1, c))).collect()
    }

    #[test]
    fn a_game_that_keeps_up_loses_nothing() {
        let mut k = KeepingUp::default();
        assert_eq!(play(&mut k, 10_000, |_| work(15_000, 6_000, 3_000)), []);
    }

    #[test]
    fn a_game_that_falls_behind_loses_one_step_at_a_time() {
        let mut k = KeepingUp::default();
        let first = WINDOW * BAD_WINDOWS;
        let cuts = play(&mut k, first * 2, |_| work(20_000, 6_000, 0));
        assert_eq!(cuts, [(first, Cut::Reactive), (first * 2, Cut::Reactive)]);
    }

    #[test]
    fn a_loading_or_a_save_cuts_nothing() {
        // The longest that touches two windows only, again and again with a quiet one between.
        let mut k = KeepingUp::default();
        let cuts = play(&mut k, WINDOW * 30, |f| match f / WINDOW % 3 {
            2 => work(9_000, 3_000, 1_000),
            _ => work(60_000, 6_000, 3_000),
        });
        assert_eq!(cuts, []);
        // One huge frame now and then.
        let cuts = play(&mut k, WINDOW * 30, |f| match f % 60 {
            0 => work(900_000, 6_000, 3_000),
            _ => work(9_000, 3_000, 1_000),
        });
        assert_eq!(cuts, []);
    }

    #[test]
    fn a_pause_starts_the_count_again() {
        let mut k = KeepingUp::default();
        for _ in 0..10 {
            assert_eq!(play(&mut k, WINDOW * BAD_WINDOWS - 1, |_| work(20_000, 6_000, 6_000)), []);
            k.forget();
        }
    }

    #[test]
    fn a_helper_is_blamed_only_for_what_it_costs() {
        // Slow by itself: giving up a tenth of a millisecond would bring nothing.
        let mut k = KeepingUp::default();
        assert_eq!(play(&mut k, 5_000, |_| work(25_000, 100, 100)), []);
        // As little, but it is what makes the frame late.
        let mut k = KeepingUp::default();
        assert_eq!(play(&mut k, 360, |_| work(16_700, 100, 0)).len(), 1);
        // Off, it is never blamed.
        let mut k = KeepingUp::default();
        assert_eq!(play(&mut k, 5_000, |_| work(25_000, 0, 0)), []);
    }

    #[test]
    fn the_rewind_goes_once_the_buttons_have() {
        let mut k = KeepingUp::default();
        let cuts = play(&mut k, 360, |_| work(30_000, 6_000, 9_000));
        assert_eq!(cuts, [(360, Cut::Reactive)]);
        let cuts = play(&mut k, 360, |_| work(24_000, 0, 9_000));
        assert_eq!(cuts, [(360, Cut::Rewind)]);
    }

    #[test]
    fn what_was_cut_is_carried_in_one_byte() {
        assert_eq!([0, REWIND].map(most_frames), [2, 2]);
        for left in 0..=2 {
            let eased = with_most_frames(REWIND, left);
            assert_eq!((most_frames(eased), eased & REWIND), (left, REWIND));
            assert_eq!(eased & REACTIVE == 0, left == 2);
        }
    }

    #[test]
    fn the_rarest_rewind_state_can_still_be_blamed() {
        let mut k = KeepingUp::default();
        let cuts = play(&mut k, 360, |f| match f % 16 {
            15 => work(22_000, 0, 9_000),
            _ => work(13_000, 0, 0),
        });
        assert_eq!(cuts, [(360, Cut::Rewind)]);
    }
}
