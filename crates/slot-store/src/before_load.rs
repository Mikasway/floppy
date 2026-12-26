//! The moment before a state was loaded, one of the two [`crate::moment`] keeps.

use crate::moment::Moment;
use crate::ring::{StateEntry, StateRing};

impl StateEntry {
    pub fn is_before_load(&self) -> bool {
        self.moment() == Some(Moment::BeforeLoad)
    }
}

impl StateRing {
    pub fn keep_before_load(&self, state: &[u8], thumb_png: &[u8], stamp: &str) -> std::io::Result<()> {
        self.keep_moment(Moment::BeforeLoad, state, thumb_png, stamp)
    }

    pub fn before_load(&self) -> Option<StateEntry> {
        self.moment(Moment::BeforeLoad)
    }
}
