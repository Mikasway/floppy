//! Quick states the card would not take: kept in memory with their picture and tried again,
//! until the card they are for takes them. Not in the console's own storage, as saves are
//! ([`crate::save_shelter`]): a few states would fill it. So each is the only copy there is.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use slot_store::{StateEntry, StateRing, RING_MAX};

use crate::card_log::CardWrites;
use crate::failing_names::{self, Named};
use crate::held_saves::HeldSaves;

const WHAT: &str = "save state";
const MOST: usize = 3;
const MOST_BYTES: usize = 32 << 20;

/// A state, as [`StateRing::read`] gives it, and its date.
pub type Evicted = (String, Vec<u8>, Vec<u8>);

pub struct QuickState {
    ring: StateRing,
    stem: String,
    entry: StateEntry,
    state: Vec<u8>,
    thumb: Vec<u8>,
}

/// One that is on the card at last.
pub struct Landed {
    pub entry: StateEntry,
    /// The one it pushed out of a full ring.
    pub evicted: Option<Evicted>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    Yes,
    /// The oldest was let go to make room.
    OverOldest,
    /// It is too big.
    No,
}

#[derive(Default)]
struct Inner {
    /// The oldest first.
    held: Vec<Arc<QuickState>>,
    landed: Vec<Landed>,
}

#[derive(Default)]
pub struct HeldStates(Mutex<Inner>);

impl HeldStates {
    /// Writes a new state, or keeps it here when the card in is another one or refuses it.
    pub fn write(
        &self,
        state: QuickState,
        saves: &HeldSaves,
        card: &CardWrites,
    ) -> Result<Option<Evicted>, Kept> {
        match state.push(saves) {
            Ok(evicted) => {
                self.settle(card);
                Ok(evicted)
            }
            Err(e) => {
                eprintln!("slot: save: {e}");
                let kept = self.hold(state);
                self.settle(card);
                Err(kept)
            }
        }
    }

    fn hold(&self, new: QuickState) -> Kept {
        if new.size() > MOST_BYTES {
            return Kept::No;
        }
        let mut inner = self.lock();
        inner.held.push(Arc::new(new));
        let mut kept = Kept::Yes;
        while inner.held.len() > MOST
            || inner.held.iter().map(|h| h.size()).sum::<usize>() > MOST_BYTES
        {
            let gone = inner.held.remove(0);
            eprintln!("slot: save: no room to keep {} any longer", gone.entry.stamp);
            kept = Kept::OverOldest;
        }
        kept
    }

    /// Tries them all again, the oldest first: a full ring lets the oldest go.
    pub fn retry(&self, saves: &HeldSaves, card: &CardWrites) {
        // Not under the lock: a bad card takes seconds, and every frame asks what is held.
        let all = self.lock().held.clone();
        for held in all {
            match held.push(saves) {
                Ok(evicted) => {
                    let mut inner = self.lock();
                    inner.held.retain(|h| !Arc::ptr_eq(h, &held));
                    inner.landed.push(Landed { entry: held.entry.clone(), evicted });
                }
                Err(e) => eprintln!("slot: save: {} still waits: {e}", held.entry.stamp),
            }
        }
        self.settle(card);
    }

    /// Those that landed since the last call.
    pub fn take_landed(&self) -> Vec<Landed> {
        std::mem::take(&mut self.lock().landed)
    }

    /// Lets go of the one that would be at `path`. Whether it was held.
    pub fn forget(&self, path: &Path, card: &CardWrites) -> bool {
        let mut inner = self.lock();
        let before = inner.held.len();
        inner.held.retain(|h| h.entry.state != path);
        let was = inner.held.len() < before;
        drop(inner);
        if was {
            self.settle(card);
        }
        was
    }

    /// What `ring` has, with those that wait to join it: no more than it will keep. One goes
    /// for one that comes, and none that is protected.
    pub fn with(&self, ring: &StateRing) -> Vec<StateEntry> {
        let mut all = ring.list().unwrap_or_default();
        let mut room = all.iter().filter(|e| !e.protected).count().max(RING_MAX);
        for held in &self.lock().held {
            let its = ring.entry(&held.entry.stamp) == held.entry;
            // Already there when only making room for it went wrong.
            if its && !all.iter().any(|e| e.stamp == held.entry.stamp) {
                all.push(held.entry.clone());
            }
        }
        all.sort_by(|a, b| b.stamp.cmp(&a.stamp));
        all.retain(|e| {
            let stays = e.protected || room > 0;
            room -= usize::from(stays && !e.protected);
            stays
        });
        all
    }

    pub fn state(&self, path: &Path) -> Option<Vec<u8>> {
        self.lock().held.iter().find(|h| h.entry.state == path).map(|h| h.state.clone())
    }

    pub fn thumb(&self, path: &Path) -> Option<Vec<u8>> {
        self.lock().held.iter().find(|h| h.entry.thumb == path).map(|h| h.thumb.clone())
    }

    pub fn is_empty(&self) -> bool {
        self.lock().held.is_empty()
    }

    /// What the alarm names: only what is nowhere but in memory while there is any, as in
    /// [`HeldSaves::all_failing`]. Every state held here is.
    pub fn all_failing(&self, saves: &HeldSaves) -> Vec<Named> {
        let inner = self.lock();
        let states = inner.held.iter().rev();
        let mut named = match inner.held.is_empty() || saves.exposed() {
            true => saves.all_failing(),
            false => Vec::new(),
        };
        for held in states {
            let name = format!("{}.state", failing_names::game(&held.stem));
            if !named.iter().any(|(file, _)| *file == name) {
                named.push((name, "don't turn off"));
            }
        }
        named
    }

    /// The alarm is for what still waits: nothing else will be tried again.
    fn settle(&self, card: &CardWrites) {
        match self.lock().held.last() {
            Some(h) => card.failed_as(WHAT, format!("{WHAT}: {} waits", h.entry.stamp)),
            None => card.ok(WHAT),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl QuickState {
    pub fn new(ring: StateRing, stem: &str, state: Vec<u8>, thumb: Vec<u8>, stamp: &str) -> Self {
        QuickState { entry: ring.entry(stamp), ring, stem: stem.to_owned(), state, thumb }
    }

    fn size(&self) -> usize {
        self.state.len() + self.thumb.len()
    }

    fn push(&self, saves: &HeldSaves) -> std::io::Result<Option<Evicted>> {
        saves.card_in()?;
        let evicted = oldest_of_full(&self.ring);
        self.ring.push(&self.state, &self.thumb, &self.entry.stamp)?;
        Ok(evicted)
    }
}

/// The state the next one pushes out.
fn oldest_of_full(ring: &StateRing) -> Option<Evicted> {
    let oldest = ring.next_out().ok()??;
    let (state, thumb) = ring.read(&oldest.stamp).ok()?;
    Some((oldest.stamp.clone(), state, thumb))
}
