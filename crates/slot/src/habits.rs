//! What the shelves know of what was played: the card's file and the time it does not have yet.
//! The writes of a game go on their own thread, for the picture never to wait for the card.

use std::path::Path;
use std::thread::JoinHandle;
use std::time::Duration;

use slot_store::{AnnualReview, AnnualTime, PlayLog, Platform, Recent, Turn};

use crate::play_clock::PlayClock;

type Written = (Vec<Turn>, std::io::Result<PlayLog>, Vec<AnnualTime>, std::io::Result<()>);

#[derive(Default)]
pub struct Habits {
    pub clock: PlayClock,
    pub(crate) review: crate::review_clock::ReviewClock,
    /// As the card had it when it was last read or written.
    card: PlayLog,
    writing: Option<JoinHandle<Written>>,
    /// Something was to be written while the card was still busy with the last.
    again: bool,
}

impl Habits {
    pub fn read(&mut self, root: &Path, recents: &[Recent]) {
        self.card = PlayLog::read(root, recents);
        self.review.read(root);
    }

    /// With what the card does not have yet.
    pub fn log(&self) -> PlayLog {
        let mut log = self.card.clone();
        self.clock.owed().iter().for_each(|turn| log.add(turn));
        log
    }

    /// [`Habits::log`] for one game: asked at every frame of the shelf.
    pub fn of(&self, platform: Platform, stem: &str) -> PlayLog {
        let mut log = self.card.of(platform, stem);
        let owed = self.clock.owed();
        owed.iter().filter(|t| t.game.platform == platform && t.game.stem == stem).for_each(|t| log.add(t));
        log
    }

    /// Puts what is owed on the card, without waiting for it.
    pub fn write(&mut self, root: &Path, recents: &[Recent]) {
        self.land(false);
        let turns = self.clock.owed();
        let annual = self.review.owed();
        if turns.is_empty() && annual.is_empty() {
            return;
        }
        if self.writing.is_some() {
            self.again = true;
            return;
        }
        let (root, recents) = (root.to_path_buf(), recents.to_vec());
        let write = move || {
            let written = PlayLog::write(&root, &recents, &turns);
            let reviewed = if annual.is_empty() { Ok(()) } else { AnnualReview::write_time(&root, &annual) };
            (turns, written, annual, reviewed)
        };
        match std::thread::Builder::new().name("slot-played".into()).spawn(write) {
            Ok(writing) => self.writing = Some(writing),
            Err(e) => eprintln!("slot: played.txt: no writer thread: {e}"),
        }
    }

    /// Takes in a write that ended, and starts the one that waited for it.
    pub fn poll(&mut self, root: &Path, recents: &[Recent]) {
        self.land(false);
        if self.writing.is_none() && std::mem::take(&mut self.again) {
            self.write(root, recents);
        }
    }

    /// Everything on the card before going on: slot sleeps, stops, or opens the card to the page.
    pub fn settle(&mut self, root: &Path, recents: &[Recent]) {
        self.land(true);
        self.again = false;
        let turns = self.clock.owed();
        if !turns.is_empty() {
            let written = PlayLog::write(root, recents, &turns);
            self.take(turns, written);
        }
        let annual = self.review.owed();
        if !annual.is_empty() {
            self.take_review(&annual, AnnualReview::write_time(root, &annual));
        }
    }

    pub(crate) fn toggle_review(&mut self, root: &Path) -> std::io::Result<()> {
        self.land(true);
        self.review.change(root)
    }

    pub fn came_back(&mut self, game: &Recent, time: Duration) {
        self.clock.add(game.platform, &game.stem, time);
    }

    fn land(&mut self, wait: bool) {
        let Some(writing) = self.writing.take_if(|w| wait || w.is_finished()) else {
            return;
        };
        match writing.join() {
            Ok((turns, written, annual, reviewed)) => {
                self.take(turns, written);
                self.take_review(&annual, reviewed);
            }
            Err(_) => eprintln!("slot: played.txt: the write went wrong"),
        }
    }

    fn take_review(&mut self, times: &[AnnualTime], result: std::io::Result<()>) {
        match result {
            Ok(()) => self.review.paid(times),
            Err(error) => eprintln!("slot: year review: {error}"),
        }
    }

    /// Refused, it stays owed and is asked for again a minute later.
    fn take(&mut self, turns: Vec<Turn>, written: std::io::Result<PlayLog>) {
        match written {
            Ok(card) => {
                self.clock.paid(&turns);
                self.card = card;
            }
            Err(e) => eprintln!("slot: played.txt: {e}"),
        }
    }
}
