//! The tape in the player: the track it is on, and what comes after it.

use std::sync::Arc;

use slot_store::music::{Album, Track};

/// Unreadable files in a row before it gives up.
pub const BAD_MAX: u32 = 3;

#[derive(Clone, Debug)]
pub struct Playlist {
    pub album: Arc<Album>,
    pub at: usize,
    /// Files that could not be read since one that could.
    bad: u32,
}

impl Playlist {
    pub fn new(album: Arc<Album>, at: usize) -> Playlist {
        Playlist { album, at, bad: 0 }
    }

    pub fn track(&self) -> &Track {
        &self.album.tracks[self.at]
    }

    /// The player's own step, round the ends.
    pub fn step(&mut self, by: isize) {
        let n = self.album.tracks.len() as isize;
        self.at = (self.at as isize + by).rem_euclid(n) as usize;
    }

    /// To the track after this one. After the last, back on the first and `false`: it stops.
    pub fn go_on(&mut self) -> bool {
        self.step(1);
        self.at != 0
    }

    pub fn read(&mut self) {
        self.bad = 0;
    }

    /// One more that can't be read: whether to go on by itself.
    pub fn unreadable(&mut self) -> bool {
        self.bad += 1;
        self.bad < BAD_MAX
    }
}
