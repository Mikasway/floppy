//! Where a resumed session began, kept beside the states of its game ([`slot_store::Moment`]):
//! the resume state is written over as the game goes on, and that moment would be lost.
//!
//! What is written is the very state the core was given, held since the launch: the core is not
//! asked for one more, and no later write can change it. A game started afresh keeps nothing, so
//! the start of the session before is still there.

use std::sync::Arc;
use std::thread::JoinHandle;

use slot_store::{Moment, StateRing};

use crate::card_log::CardWrites;

const WHAT: &str = "session start";

#[derive(Default)]
pub struct SessionStart {
    /// The state the game was given, until its first picture.
    given: Option<(StateRing, Vec<u8>)>,
    writing: Option<JoinHandle<()>>,
}

impl SessionStart {
    /// A game goes in, with the state it resumes from, if any.
    pub fn begin(&mut self, given: Option<(StateRing, Vec<u8>)>, card: &CardWrites) {
        self.settle(true);
        // The trouble of the last session: nothing would ever say that it is over.
        card.ok(WHAT);
        self.given = given;
    }

    /// Where to keep it, while it waits for the game's first picture.
    pub fn ring(&self) -> Option<&StateRing> {
        self.given.as_ref().map(|(ring, _)| ring)
    }

    /// The core refused that state, or the game never came: no session began there.
    pub fn drop_it(&mut self) {
        self.given = None;
    }

    /// Writes it on a thread: a big state takes the card a while, and the game has begun.
    pub fn keep(&mut self, thumb: Vec<u8>, stamp: String, card: &Arc<CardWrites>) {
        let Some((ring, state)) = self.given.take() else {
            return;
        };
        self.settle(true);
        let card = card.clone();
        let write = move || {
            let kept = ring.keep_moment(Moment::SessionStart, &state, &thumb, &stamp);
            card.wrote(WHAT, &kept);
            if let Err(e) = kept {
                eprintln!("slot: {WHAT}: {e}");
            }
        };
        match std::thread::Builder::new().name("slot-start".into()).spawn(write) {
            Ok(h) => self.writing = Some(h),
            Err(e) => eprintln!("slot: {WHAT}: no writer thread: {e}"),
        }
    }

    /// Whether a write ended since the last call; with `wait`, the one under way ends first.
    pub fn settle(&mut self, wait: bool) -> bool {
        if !self.writing.as_ref().is_some_and(|h| wait || h.is_finished()) {
            return false;
        }
        if self.writing.take().is_some_and(|h| h.join().is_err()) {
            eprintln!("slot: {WHAT}: its writer went wrong");
        }
        true
    }
}
