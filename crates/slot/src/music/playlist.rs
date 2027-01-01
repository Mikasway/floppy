//! The tape in the player: the order its tracks go in, the one it is on, what comes after it.

use std::sync::Arc;

use slot_store::music::{Album, Track};
pub use slot_ui::music::Repeat;

/// Unreadable files in a row before it gives up.
pub const BAD_MAX: u32 = 3;

#[derive(Clone, Debug)]
pub struct Playlist {
    pub album: Arc<Album>,
    /// Every track once, in the order they are played, and the place in it.
    order: Vec<usize>,
    pos: usize,
    /// Files that could not be read since one that could.
    bad: u32,
}

impl Playlist {
    pub fn new(album: Arc<Album>, at: usize) -> Playlist {
        let order = (0..album.tracks.len()).collect();
        Playlist { album, order, pos: at, bad: 0 }
    }

    /// The track it is on, by its place on the tape.
    pub fn at(&self) -> usize {
        self.order[self.pos]
    }

    pub fn track(&self) -> &Track {
        &self.album.tracks[self.at()]
    }

    /// The others in an order drawn from the seed, after this one; or back in the tape's.
    pub fn shuffle(&mut self, seed: Option<u64>) {
        let at = self.at();
        self.order = (0..self.album.tracks.len()).collect();
        self.pos = at;
        let Some(mut dice) = seed else {
            return;
        };
        self.order.swap(0, at);
        self.pos = 0;
        for i in (2..self.order.len()).rev() {
            // Knuth's numbers; the high bits are the good ones.
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            self.order.swap(i, 1 + (dice >> 33) as usize % i);
        }
    }

    /// The player's own step, round the ends.
    pub fn step(&mut self, by: isize) {
        let n = self.order.len() as isize;
        self.pos = (self.pos as isize + by).rem_euclid(n) as usize;
    }

    /// To what follows this one, and whether it plays: after the last the tape stops on its first,
    /// or goes round. One that is `passed` over is not played again and again.
    pub fn go_on(&mut self, repeat: Repeat, passed: bool) -> bool {
        if repeat == Repeat::One && !passed {
            return true;
        }
        self.step(1);
        self.pos != 0 || repeat == Repeat::All
    }

    pub fn read(&mut self) {
        self.bad = 0;
    }

    /// One more that can't be read: whether to go on by itself.
    pub fn unreadable(&mut self) -> bool {
        self.bad += 1;
        self.bad < BAD_MAX.min(self.order.len() as u32)
    }
}
