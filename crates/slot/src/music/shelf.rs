//! The music of the shelf: the tracks of the card in no order, under the games and the menus,
//! while the player neither plays nor is paused by hand. Off, it asks for nothing: no folder read,
//! no thread.

use std::path::PathBuf;

use slot_input::Millis;

use super::deck::{Heard, Order};
use super::stream::End;
use super::{seed, Music};

/// Less sound than this from a file is none: it would come round and round at every frame.
const HEARD_MS: u64 = 100;
/// Between two tries when the card does not answer.
const CARD_MS: Millis = 1_000;

#[derive(Default)]
pub(super) struct ShelfMusic {
    /// Every track of the card that could be read so far.
    tracks: Vec<PathBuf>,
    /// `tracks` is what the folder holds now.
    filled: bool,
    /// Those not heard yet in this round.
    left: Vec<PathBuf>,
    /// The one it is on, kept through a game, and how far it is.
    track: Option<PathBuf>,
    ms: u64,
    /// Where it last started from.
    from: u64,
    /// Not before.
    again_at: Millis,
    pub(super) live: bool,
}

impl ShelfMusic {
    /// On a track, the one it was on if it was not over. `false`: there is none.
    fn load(&mut self) -> bool {
        if self.track.is_some() {
            return true;
        }
        if self.left.is_empty() {
            self.left = self.tracks.clone();
        }
        if self.left.is_empty() {
            return false;
        }
        let at = (seed() % self.left.len() as u64) as usize;
        self.track = Some(self.left.swap_remove(at));
        self.ms = 0;
        true
    }

    fn heard(&mut self, heard: Heard, now: Millis, card_in: bool) {
        self.ms = heard.ms;
        let Some(end) = heard.end else {
            return;
        };
        self.live = false;
        // The card's fault, not the file's: it goes on from there once the card is back.
        if end == End::Bad && !card_in {
            self.again_at = now + CARD_MS;
            return;
        }
        let over = self.track.take();
        // A file that gives no sound is not tried again and again. One taken up at its last moment
        // and over at once did give some.
        if heard.ms.saturating_sub(self.from) < HEARD_MS && (end == End::Bad || self.from == 0) {
            self.tracks.retain(|t| Some(t) != over.as_ref());
        }
    }
}

impl Music {
    /// `on`: it is asked for. `calm`: the shelf or its menus are up. `free`: it may be heard.
    pub(crate) fn tick_shelf(&mut self, now: Millis, on: bool, calm: bool, free: bool) {
        if !on || !self.there {
            self.shelf = ShelfMusic::default();
            return;
        }
        if calm {
            self.library.want();
        }
        if !self.library.whole() {
            self.shelf.filled = false;
        } else if !self.shelf.filled {
            let tracks = self.library.albums.iter().flat_map(|a| &a.tracks);
            self.shelf.tracks = tracks.map(|t| t.path.clone()).collect();
            // The one it is on does not come back at once.
            let on = self.shelf.track.as_ref();
            self.shelf.left = self.shelf.tracks.iter().filter(|t| Some(*t) != on).cloned().collect();
            self.shelf.filled = true;
        }
        let player = self.loaded.as_ref().is_some_and(|l| l.playing || l.held);
        if !calm || !free || player {
            self.shelf.live = false;
        } else if !self.shelf.live && now >= self.shelf.again_at && self.shelf.load() {
            self.shelf.live = true;
            self.shelf.from = self.shelf.ms;
            self.turn += 1;
        }
    }

    pub(super) fn shelf_heard(&mut self, heard: Heard, now: Millis, card_in: bool) {
        self.shelf.heard(heard, now, card_in);
    }

    /// The track of the shelf that must be in the ring.
    pub fn shelf_order(&self) -> Option<Order> {
        let path = self.shelf.track.clone().filter(|_| self.shelf.live)?;
        Some(Order { turn: self.turn, path, from_ms: self.shelf.ms, paused: false, soft: true })
    }

    /// The card has no track for it, or none that can be read.
    pub fn shelf_has_none(&self) -> bool {
        !self.there || self.shelf.filled && self.shelf.tracks.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(names: &[&str]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("Music/Album");
        std::fs::create_dir_all(&dir).unwrap();
        names.iter().for_each(|n| std::fs::write(dir.join(n), b"").unwrap());
        d
    }

    /// Asked for on the shelf, its folder read.
    fn on(d: &tempfile::TempDir) -> Music {
        let mut m = Music::new(Some(d.path()));
        while !m.shelf.filled {
            m.tick_shelf(0, true, true, true);
            m.tick(0, 0.0, false);
            std::thread::yield_now();
        }
        m
    }

    fn ends(m: &mut Music, ms: u64, end: End, card_in: bool) {
        let turn = m.turn;
        m.heard(Heard { turn, ms, end: Some(end), ..Heard::default() }, 0, card_in);
        m.tick_shelf(0, true, true, true);
    }

    #[test]
    fn off_it_reads_nothing_and_starts_nothing() {
        let d = card(&["1.wav"]);
        let mut m = Music::new(Some(d.path()));
        for _ in 0..100 {
            m.tick_shelf(0, false, true, true);
            m.tick(0, 0.0, false);
        }
        // `whole` is also false while the folder is being read: together, no thread was made.
        assert!(!m.library.whole() && m.library.scanning().is_none());
        assert_eq!((m.shelf_order(), m.turn), (None, 0));
        // Nor does it keep anything once it is turned off again.
        let mut m = on(&d);
        assert!(m.shelf_order().is_some());
        m.tick_shelf(0, false, true, true);
        assert!(m.shelf_order().is_none() && m.shelf.tracks.is_empty() && m.shelf.track.is_none());
    }

    #[test]
    fn every_track_is_played_once_before_any_comes_back() {
        let d = card(&["1.wav", "2.wav", "3.wav", "4.wav"]);
        let mut m = on(&d);
        for _ in 0..3 {
            let mut round = Vec::new();
            for _ in 0..4 {
                round.push(m.shelf_order().unwrap().path);
                ends(&mut m, 5_000, End::Done, true);
            }
            round.sort();
            round.dedup();
            assert_eq!(round.len(), 4);
        }
    }

    #[test]
    fn a_file_that_gives_nothing_is_tried_once_then_the_card_has_none() {
        let d = card(&["1.mp3", "2.mp3", "3.wav"]);
        let mut m = on(&d);
        assert!(!m.shelf_has_none());
        ends(&mut m, 0, End::Bad, true);
        ends(&mut m, 1, End::Done, true);
        ends(&mut m, 0, End::Bad, true);
        for _ in 0..50 {
            m.tick_shelf(0, true, true, true);
        }
        assert_eq!((m.shelf_order(), m.turn), (None, 3));
        assert!(m.shelf_has_none());
        assert!(m.bad().is_none(), "the player has nothing to say of it");
    }

    #[test]
    fn a_card_taken_out_is_not_the_files_fault() {
        let d = card(&["1.wav"]);
        let mut m = on(&d);
        let path = m.shelf_order().unwrap().path;
        ends(&mut m, 900, End::Bad, false);
        assert_eq!(m.shelf_order(), None, "not again at each frame");
        m.tick_shelf(CARD_MS, true, true, true);
        let again = m.shelf_order().unwrap();
        assert_eq!((again.path, again.from_ms), (path, 900));
        assert!(!m.shelf_has_none());
    }

    #[test]
    fn a_file_that_did_play_stays_when_it_fails_or_ends() {
        let d = card(&["1.wav"]);
        let mut m = on(&d);
        ends(&mut m, 120_000, End::Bad, true);
        assert!(m.shelf_order().is_some() && !m.shelf_has_none());
        // Taken up after a game at its very end.
        let turn = m.turn;
        m.heard(Heard { turn, ms: 5_000, ..Heard::default() }, 0, true);
        m.tick_shelf(0, true, false, false);
        m.tick_shelf(0, true, true, true);
        ends(&mut m, 5_000, End::Done, true);
        assert!(m.shelf_order().is_some() && !m.shelf_has_none());
    }

    #[test]
    fn a_folder_read_again_does_not_bring_back_the_one_it_is_on() {
        let d = card(&["1.wav", "2.wav", "3.wav"]);
        let mut m = on(&d);
        for _ in 0..20 {
            let path = m.shelf_order().unwrap().path;
            m.rescan(d.path());
            m.tick_shelf(0, true, true, true);
            while !m.shelf.filled {
                m.tick(0, 0.0, false);
                m.tick_shelf(0, true, true, true);
                std::thread::yield_now();
            }
            assert_eq!(m.shelf_order().unwrap().path, path, "it goes on");
            ends(&mut m, 5_000, End::Done, true);
            assert_ne!(m.shelf_order().unwrap().path, path);
        }
    }
}
