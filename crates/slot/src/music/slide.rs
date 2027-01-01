//! The row of tapes on its way to the chosen one, with the games' own motion: the ends meet.

use slot_ui::music::AWAY;
use slot_ui::spring;

/// How long a tape is in front before its files are read for whose it is.
const REST_S: f32 = 0.25;

#[derive(Default)]
pub(super) struct Slide {
    /// The chosen tape, counted on past the ends, and where the row is.
    to: i32,
    at: f32,
    vel: f32,
    rested: f32,
}

impl Slide {
    /// One tape on or back among `n`: the one it leads to.
    pub fn step(&mut self, by: i32, n: usize) -> usize {
        if n > 1 {
            self.to += by;
            self.rested = 0.0;
        }
        self.to.rem_euclid(n.max(1) as i32) as usize
    }

    /// On that tape, already there.
    pub fn put(&mut self, album: usize) {
        *self = Slide { to: album as i32, at: album as f32, ..Slide::default() };
    }

    /// There at once, for who wants nothing to move.
    pub fn arrive(&mut self) {
        (self.at, self.vel) = (self.to as f32, 0.0);
    }

    pub fn update(&mut self, dt: f32) {
        let (off, vel) = spring(self.at - self.to as f32, self.vel, dt);
        (self.at, self.vel) = (self.to as f32 + off, vel);
        self.rested += dt;
    }

    pub fn rested(&self) -> bool {
        self.rested >= REST_S
    }

    /// The tape nearest the middle, counted on past the ends, and how far from it, in [`AWAY`]ths.
    pub fn nearest(&self) -> (i32, i32) {
        let near = self.at.round();
        (near as i32, ((near - self.at) * AWAY as f32).round() as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_round_past_the_ends_the_short_way() {
        let mut slide = Slide::default();
        slide.put(0);
        assert_eq!(slide.step(-1, 20), 19);
        slide.update(0.02);
        let (near, away) = slide.nearest();
        assert!(near == 0 && away > 0, "to the right, by one: {near} {away}");
        slide.update(1.0);
        assert_eq!((slide.nearest(), slide.step(1, 20)), ((-1, 0), 0));
        slide.arrive();
        assert_eq!(slide.nearest(), (0, 0));
    }

    #[test]
    fn one_tape_alone_stays_where_it_is() {
        let mut slide = Slide::default();
        assert_eq!((slide.step(1, 1), slide.step(-1, 0), slide.nearest()), (0, 0, (0, 0)));
    }
}
