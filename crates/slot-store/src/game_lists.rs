//! A game renamed or purged, followed in the lists that name it.
use std::collections::HashSet;

use crate::{Platform, Recent, SlotState};

/// The game named `stem` goes by `to` in the list, or leaves it.
pub fn follow_game(list: &mut Vec<Recent>, platform: Platform, stem: &str, to: Option<&str>) {
    let is_it = |r: &Recent| r.platform == platform && r.stem == stem;
    let Some(new) = to else {
        return list.retain(|r| !is_it(r));
    };
    for r in list.iter_mut().filter(|r| is_it(r)) {
        r.stem = new.to_string();
    }
    let mut seen = HashSet::new();
    list.retain(|r| seen.insert(r.clone()));
}

impl SlotState {
    /// Favorites and Finished in memory, with what each was known to be on the card: a mark that
    /// waits to be written goes where its game went.
    pub fn follow_marks(&mut self, platform: Platform, stem: &str, to: Option<&str>) {
        for (mine, known) in [
            (&mut self.favorites, &self.known.favorites),
            (&mut self.finished, &self.known.finished),
        ] {
            follow_game(mine, platform, stem, to);
            if let Some(had) = known.list().as_mut() {
                follow_game(had, platform, stem, to);
            }
        }
    }
}
