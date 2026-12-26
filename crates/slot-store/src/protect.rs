//! The states the player protects: a save never pushes one out, and they are not counted among
//! the ten.
//!
//! An empty `<stamp>.keep` beside the state says so, and the state keeps its name: a version of
//! slot that knows nothing of it still reads every one.

use crate::atomic::atomic_write;
use crate::ring::{StateEntry, StateRing, RING_MAX, STATE_EXT};

/// How many a game may have: they never leave by themselves, and the card is not endless.
pub const PROTECTED_MAX: usize = 10;

pub(crate) const KEEP_EXT: &str = "keep";

impl StateRing {
    /// False when the game has all it may have: nothing is written then.
    pub fn protect(&self, stamp: &str) -> std::io::Result<bool> {
        // A mark with no state would wait for the next one of that date.
        std::fs::metadata(self.stamped(stamp, STATE_EXT)?)?;
        let others = self.list()?.into_iter().filter(|e| e.protected && e.stamp != stamp);
        if others.count() >= PROTECTED_MAX {
            return Ok(false);
        }
        atomic_write(&self.path(stamp, KEEP_EXT), b"")?;
        Ok(true)
    }

    pub fn unprotect(&self, stamp: &str) -> std::io::Result<()> {
        match std::fs::remove_file(self.stamped(stamp, KEEP_EXT)?) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Whether the next save pushes one out.
    pub fn is_full(&self) -> std::io::Result<bool> {
        Ok(self.loose()?.len() >= RING_MAX)
    }

    /// The one the next save pushes out.
    pub fn next_out(&self) -> std::io::Result<Option<StateEntry>> {
        let mut loose = self.loose()?;
        Ok(loose.pop().filter(|_| loose.len() + 1 >= RING_MAX))
    }

    /// Those not protected, the newest first.
    pub(crate) fn loose(&self) -> std::io::Result<Vec<StateEntry>> {
        let mut all = self.list()?;
        all.retain(|e| !e.protected);
        Ok(all)
    }
}
