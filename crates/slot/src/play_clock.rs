//! How long a game was on the screen. Counts only between two frames that both show it, and keeps
//! what the card does not have yet.

use std::time::{Duration, Instant};

use slot_store::{Platform, Recent, Turn};

/// Frames further apart than this were not played: slot was held up.
const GAP_MAX: Duration = Duration::from_secs(5);

struct Owed {
    game: Recent,
    time: Duration,
    at: Option<u64>,
}

#[derive(Default)]
pub struct PlayClock {
    /// The last frame that showed the game.
    last: Option<Instant>,
    /// The last played at the end.
    owed: Vec<Owed>,
}

impl PlayClock {
    /// `date` as `slot_store::play_date` gives it.
    pub fn started(&mut self, game: Recent, date: u64) {
        let old = self.owed.iter().position(|o| o.game == game).map(|i| self.owed.remove(i));
        let time = old.map_or(Duration::ZERO, |o| o.time);
        self.owed.push(Owed { game, time, at: Some(date) });
    }

    /// One frame: the game on the screen, none in a menu, asleep or on the shelf.
    pub fn tick(&mut self, now: Instant, game: Option<(Platform, &str)>) {
        self.tick_time(now, game);
    }

    pub(crate) fn tick_time(&mut self, now: Instant, game: Option<(Platform, &str)>) -> Duration {
        let last = std::mem::replace(&mut self.last, game.map(|_| now));
        let (Some(last), Some((platform, stem))) = (last, game) else {
            return Duration::ZERO;
        };
        let gap = now.saturating_duration_since(last);
        if gap <= GAP_MAX {
            self.add(platform, stem, gap);
            gap
        } else {
            Duration::ZERO
        }
    }

    pub fn add(&mut self, platform: Platform, stem: &str, time: Duration) {
        let is_it = |o: &&mut Owed| o.game.platform == platform && o.game.stem == stem;
        match self.owed.iter_mut().find(is_it) {
            Some(owed) => owed.time += time,
            None => self.owed.push(Owed {
                game: Recent { platform, stem: stem.to_string() },
                time,
                at: None,
            }),
        }
    }

    /// What the card does not have, in whole seconds, the last played at the end.
    pub fn owed(&self) -> Vec<Turn> {
        let whole = self.owed.iter().map(|o| Turn {
            game: o.game.clone(),
            secs: o.time.as_secs(),
            at: o.at,
        });
        whole.filter(|t| t.secs > 0 || t.at.is_some()).collect()
    }

    /// The card took `turns`, as `owed` gave them: only what came since is left.
    pub fn paid(&mut self, turns: &[Turn]) {
        for turn in turns {
            if let Some(owed) = self.owed.iter_mut().find(|o| o.game == turn.game) {
                owed.time = owed.time.saturating_sub(Duration::from_secs(turn.secs));
                owed.at = owed.at.filter(|at| Some(*at) != turn.at);
            }
        }
        self.owed.retain(|o| !o.time.is_zero() || o.at.is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(stem: &str) -> Recent {
        Recent { platform: Platform::Gba, stem: stem.into() }
    }

    fn turn(stem: &str, secs: u64, at: Option<u64>) -> Turn {
        Turn { game: game(stem), secs, at }
    }

    /// A frame a second for `secs`, showing `stem` or nothing.
    fn run(clock: &mut PlayClock, now: &mut Instant, secs: u64, stem: Option<&str>) {
        for _ in 0..secs {
            *now += Duration::from_secs(1);
            clock.tick(*now, stem.map(|s| (Platform::Gba, s)));
        }
    }

    #[test]
    fn only_the_time_on_the_screen_counts() {
        let (mut clock, mut now) = (PlayClock::default(), Instant::now());
        clock.started(game("Zelda"), 7);
        clock.tick(now, Some((Platform::Gba, "Zelda")));
        run(&mut clock, &mut now, 30, Some("Zelda"));
        // A menu, the states or a sleep: neither they nor the way in and out.
        run(&mut clock, &mut now, 100, None);
        clock.tick(now, Some((Platform::Gba, "Zelda")));
        run(&mut clock, &mut now, 12, Some("Zelda"));
        assert_eq!(clock.owed(), [turn("Zelda", 42, Some(7))]);
    }

    #[test]
    fn a_frame_held_up_ten_seconds_is_not_played() {
        let (mut clock, mut now) = (PlayClock::default(), Instant::now());
        clock.tick(now, Some((Platform::Gba, "Zelda")));
        run(&mut clock, &mut now, 3, Some("Zelda"));
        now += Duration::from_secs(10);
        clock.tick(now, Some((Platform::Gba, "Zelda")));
        run(&mut clock, &mut now, 2, Some("Zelda"));
        assert_eq!(clock.owed(), [turn("Zelda", 5, None)]);
    }

    #[test]
    fn a_clock_that_goes_back_takes_nothing_away() {
        let (mut clock, now) = (PlayClock::default(), Instant::now());
        for at in [5, 7, 6, 8] {
            clock.tick(now + Duration::from_secs(at), Some((Platform::Gba, "Zelda")));
        }
        assert_eq!(clock.owed(), [turn("Zelda", 4, None)]);
    }

    #[test]
    fn what_the_card_took_is_neither_lost_nor_counted_twice() {
        let mut clock = PlayClock::default();
        clock.started(game("Zelda"), 7);
        clock.add(Platform::Gba, "Zelda", Duration::from_millis(60_700));
        let refused = clock.owed();
        assert_eq!(refused, [turn("Zelda", 60, Some(7))]);
        // Refused: nothing is paid, and the next write asks for all of it.
        clock.add(Platform::Gba, "Zelda", Duration::from_millis(60_400));
        let taken = clock.owed();
        assert_eq!(taken, [turn("Zelda", 121, Some(7))]);
        // Played on while the card was writing.
        clock.add(Platform::Gba, "Zelda", Duration::from_secs(2));
        clock.paid(&taken);
        assert_eq!(clock.owed(), [turn("Zelda", 2, None)]);
        clock.paid(&clock.owed());
        assert_eq!(clock.owed(), []);
        // The part of a second left over still counts.
        clock.add(Platform::Gba, "Zelda", Duration::from_millis(900));
        assert_eq!(clock.owed(), [turn("Zelda", 1, None)]);
    }

    #[test]
    fn the_game_started_last_is_last() {
        let mut clock = PlayClock::default();
        for (stem, at) in [("Zelda", 1), ("Metroid", 2), ("Zelda", 3)] {
            clock.started(game(stem), at);
        }
        assert_eq!(clock.owed(), [turn("Metroid", 0, Some(2)), turn("Zelda", 0, Some(3))]);
    }
}
