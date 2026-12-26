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
    /// Whether Recents, Favorites and Finished, just read from the card, may still name the game
    /// there.
    pub fn lists_name(&self, platform: Platform, stem: &str) -> [bool; 3] {
        [
            (&self.recents, self.unread.recents),
            (&self.favorites, self.unread.favorites),
            (&self.finished, self.unread.finished),
        ]
        .map(|(list, unread)| {
            unread || list.iter().any(|r| r.platform == platform && r.stem == stem)
        })
    }

    /// The three lists in memory: a line that waits to be written goes where its game went.
    /// So does what each was known to be on the card, but for one the card still has under the
    /// old name (`stays`): that line would look like one a sync brought.
    pub fn follow_lists(
        &mut self,
        platform: Platform,
        stem: &str,
        to: Option<&str>,
        stays: [bool; 3],
    ) {
        let lists = [
            (&mut self.recents, &self.known.recents),
            (&mut self.favorites, &self.known.favorites),
            (&mut self.finished, &self.known.finished),
        ];
        for ((mine, known), stays) in lists.into_iter().zip(stays) {
            follow_game(mine, platform, stem, to);
            if stays {
                continue;
            }
            if let Some(had) = known.list().as_mut() {
                follow_game(had, platform, stem, to);
            }
        }
    }
}
