//! A save or a state that is only in memory goes with slot. What stops slot is put off once and
//! says so; the same thing asked again within [`AGAIN_MS`] goes on: the player has the last word.

use slot_ui::Millis;

pub const AGAIN_MS: Millis = 10_000;

/// What stops slot. Another game is another thing asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    PowerOff,
    Restart,
    Repair,
    Update,
    /// A game played outside slot, by its file.
    Game(std::path::PathBuf),
}

#[derive(Default)]
pub struct LastCopy {
    put_off: Option<(Stop, Millis)>,
    /// What the player asked for twice.
    accepted: Option<Stop>,
}

impl LastCopy {
    /// Whether `stop`, asked by the player, may go on. `exposed`: a save or a state is only in
    /// memory.
    pub fn ask(&mut self, stop: Stop, exposed: bool, now: Millis) -> bool {
        self.accepted = None;
        let before = self.put_off.take();
        if !exposed {
            return true;
        }
        let again = |(what, at): (Stop, Millis)| what == stop && now.saturating_sub(at) < AGAIN_MS;
        if before.is_some_and(again) {
            self.accepted = Some(stop);
            return true;
        }
        self.put_off = Some((stop, now));
        false
    }

    /// Whether the player asked twice for `stop`, and it goes.
    pub fn accepted(&self, stop: &Stop) -> bool {
        self.accepted.as_ref() == Some(stop)
    }

    /// Whether `stop`, let through some time ago, may still go on: a save may have been refused
    /// since. Not asked again of who asked twice.
    pub fn still(&mut self, stop: Stop, exposed: bool, now: Millis) -> bool {
        if !exposed || self.accepted(&stop) {
            return true;
        }
        self.put_off = Some((stop, now));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_waits_when_every_save_is_safe() {
        let mut l = LastCopy::default();
        assert!(l.ask(Stop::PowerOff, false, 0) && l.still(Stop::PowerOff, false, 0));
        // Nor does it count as a first time.
        assert!(!l.ask(Stop::PowerOff, true, 1));
    }

    #[test]
    fn the_second_time_goes_on_and_a_late_one_is_a_first_time() {
        let mut l = LastCopy::default();
        assert!(!l.ask(Stop::PowerOff, true, 100));
        assert!(l.ask(Stop::PowerOff, true, 100 + AGAIN_MS - 1));
        assert!(!l.ask(Stop::PowerOff, true, 100 + AGAIN_MS), "one yes for two stops");
        assert!(!l.ask(Stop::PowerOff, true, 100 + 2 * AGAIN_MS), "asked too late");
        assert!(l.ask(Stop::PowerOff, true, 101 + 2 * AGAIN_MS));
    }

    #[test]
    fn a_yes_is_for_what_was_asked() {
        let mut l = LastCopy::default();
        let game = |name: &str| Stop::Game(name.into());
        assert!(!l.ask(Stop::PowerOff, true, 0));
        assert!(!l.ask(Stop::Restart, true, 1));
        assert!(!l.ask(game("a"), true, 2));
        assert!(!l.ask(game("b"), true, 3));
        assert!(l.ask(game("b"), true, 4));
        assert!(l.still(game("b"), true, 60_000) && !l.still(game("a"), true, 60_000));
    }

    #[test]
    fn a_save_refused_on_the_way_puts_it_off() {
        let mut l = LastCopy::default();
        assert!(l.ask(Stop::Update, false, 0));
        assert!(!l.still(Stop::Update, true, 5_000));
        assert!(l.ask(Stop::Update, true, 6_000), "said once already");
        // The yes is gone with the next thing asked.
        assert!(!l.ask(Stop::Repair, true, 7_000));
        assert!(!l.still(Stop::Update, true, 7_000));
    }
}
