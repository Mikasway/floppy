//! What the card refused of the player's lists before the page opened. The page corrects the lists
//! on the card, which are then read again: the changes only memory has are put back over them.

use slot_store::{Recent, SlotState, RECENTS_MAX};

#[derive(Default)]
struct Changes {
    added: Vec<Recent>,
    removed: Vec<Recent>,
}

impl Changes {
    /// `short`: the list in memory could not be read whole, so what it lacks was not taken off.
    fn between(card: &[Recent], memory: &[Recent], short: bool) -> Self {
        let not_in = |list: &[Recent], other: &[Recent]| -> Vec<Recent> {
            list.iter().filter(|r| !other.contains(r)).cloned().collect()
        };
        Changes {
            added: not_in(memory, card),
            removed: if short { Vec::new() } else { not_in(card, memory) },
        }
    }

    fn take_off(&self, list: &mut Vec<Recent>) {
        list.retain(|r| !self.removed.contains(r));
    }
}

pub(crate) struct UnwrittenLists {
    recents: Changes,
    favorites: Changes,
    finished: Changes,
}

impl UnwrittenLists {
    pub fn between(card: &SlotState, memory: &SlotState) -> Self {
        let unread = memory.unread;
        let mut recents = Changes::between(&card.recents, &memory.recents, unread.recents);
        recents.added = played_since(&card.recents, &memory.recents);
        UnwrittenLists {
            recents,
            favorites: Changes::between(&card.favorites, &memory.favorites, unread.favorites),
            finished: Changes::between(&card.finished, &memory.finished, unread.finished),
        }
    }

    /// Over the lists read again. `there` says whether a game is still on the card: one the page
    /// renamed or deleted meanwhile leaves no mark for another game to take.
    pub fn put_back(mut self, state: &mut SlotState, there: impl Fn(&Recent) -> bool) {
        for changes in [&mut self.recents, &mut self.favorites, &mut self.finished] {
            changes.added.retain(&there);
        }
        for (changes, list) in [
            (&self.favorites, &mut state.favorites),
            (&self.finished, &mut state.finished),
        ] {
            changes.take_off(list);
            for game in &changes.added {
                if !list.contains(game) {
                    list.push(game.clone());
                }
            }
        }
        self.recents.take_off(&mut state.recents);
        state.recents.retain(|r| !self.recents.added.contains(r));
        state.recents.splice(0..0, self.recents.added);
        state.recents.truncate(RECENTS_MAX);
    }
}

/// The games at the head of `memory` that were played since `card`: the rest is in its order.
fn played_since(card: &[Recent], memory: &[Recent]) -> Vec<Recent> {
    let in_order = |rest: &[Recent]| {
        let mut card = card.iter();
        rest.iter().all(|r| card.any(|c| c == r))
    };
    let played = (0..memory.len()).find(|&at| in_order(&memory[at..]));
    memory[..played.unwrap_or(memory.len())].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use slot_store::Platform;

    fn games(stems: &str) -> Vec<Recent> {
        let game = |c: char| Recent { platform: Platform::Gba, stem: c.to_string() };
        stems.chars().map(game).collect()
    }

    fn lists(recents: &str, marks: &str) -> SlotState {
        SlotState {
            recents: games(recents),
            favorites: games(marks),
            finished: games(marks),
            ..SlotState::default()
        }
    }

    fn stems(list: &[Recent]) -> String {
        list.iter().map(|r| r.stem.as_str()).collect()
    }

    /// The card's lists at the opening, memory's, the card's at the closing: (recents, marks).
    fn after(card: &SlotState, memory: &SlotState, page: &SlotState) -> (String, String) {
        let mut state = page.clone();
        let there = |r: &Recent| r.stem != "X";
        UnwrittenLists::between(card, memory).put_back(&mut state, there);
        assert_eq!(state.favorites, state.finished);
        (stems(&state.recents), stems(&state.finished))
    }

    #[test]
    fn a_card_that_took_everything_is_left_as_the_page_made_it() {
        let same = lists("ABC", "ABC");
        assert_eq!(after(&same, &same, &lists("ZC", "ZC")), ("ZC".into(), "ZC".into()));
    }

    #[test]
    fn what_was_added_and_taken_off_goes_over_what_the_page_did() {
        // D marked and A unmarked in memory; the page renamed B to Z.
        let got = after(&lists("ABC", "ABC"), &lists("DBC", "BCD"), &lists("AZC", "AZC"));
        assert_eq!(got, ("DZC".into(), "ZCD".into()));
    }

    #[test]
    fn a_game_played_again_goes_back_to_the_head_of_the_recents() {
        let got = after(&lists("ABC", ""), &lists("CAB", ""), &lists("AZC", ""));
        assert_eq!(got.0, "CAZ");
    }

    #[test]
    fn a_game_no_longer_on_the_card_is_not_put_back() {
        let got = after(&lists("A", "A"), &lists("XA", "AX"), &lists("A", "A"));
        assert_eq!(got, ("A".into(), "A".into()));
    }

    #[test]
    fn a_list_memory_never_read_whole_takes_nothing_off() {
        let mut memory = lists("D", "D");
        memory.unread.recents = true;
        memory.unread.favorites = true;
        memory.unread.finished = true;
        let card = lists("AB", "AB");
        assert_eq!(after(&card, &memory, &card), ("DAB".into(), "ABD".into()));
    }

    #[test]
    fn the_recents_stay_within_their_bound() {
        let ten = lists("ABCDEFGHIJ", "");
        assert_eq!(after(&ten, &lists("KABCDEFGHI", ""), &ten).0, "KABCDEFGHI");
        // A bag made the list longer meanwhile.
        assert_eq!(after(&lists("A", ""), &lists("KA", ""), &ten).0, "KABCDEFGHI");
    }
}
