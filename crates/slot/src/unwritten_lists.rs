//! What the card refused of the player's lists before the page opened. The page corrects the lists
//! on the card, which are then read again: the changes only memory has are put back over them.

use slot_store::{Recent, SlotState, RECENTS_MAX};

use crate::server::Move;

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

/// One list as the page opened: what the card had, what memory had.
struct Both {
    card: Vec<Recent>,
    memory: Vec<Recent>,
    short: bool,
}

impl Both {
    fn new(card: &[Recent], memory: &[Recent], short: bool) -> Self {
        Both { card: card.to_vec(), memory: memory.to_vec(), short }
    }

    /// What the page did to the card's, done to both: a change is then told by the names the
    /// games have now, and never falls on another game that took a name.
    fn moved(mut self, moves: &[Move]) -> Self {
        for one in moves {
            one.apply(&mut self.card);
            one.apply(&mut self.memory);
        }
        self
    }

    fn changes(&self) -> Changes {
        Changes::between(&self.card, &self.memory, self.short)
    }
}

pub(crate) struct UnwrittenLists {
    recents: Both,
    favorites: Both,
    finished: Both,
}

impl UnwrittenLists {
    pub fn new(card: &SlotState, memory: &SlotState) -> Self {
        let unread = memory.unread;
        UnwrittenLists {
            recents: Both::new(&card.recents, &memory.recents, unread.recents),
            favorites: Both::new(&card.favorites, &memory.favorites, unread.favorites),
            finished: Both::new(&card.finished, &memory.finished, unread.finished),
        }
    }

    /// Over the lists read again, `moves` being what the page did meanwhile.
    pub fn put_back(self, state: &mut SlotState, moves: &[Move]) {
        for (list, both) in [
            (&mut state.favorites, self.favorites),
            (&mut state.finished, self.finished),
        ] {
            let changes = both.moved(moves).changes();
            changes.take_off(list);
            for game in changes.added {
                if !list.contains(&game) {
                    list.push(game);
                }
            }
        }
        let recents = self.recents.moved(moves);
        let played = played_since(&recents.card, &recents.memory);
        recents.changes().take_off(&mut state.recents);
        state.recents.retain(|r| !played.contains(r));
        state.recents.splice(0..0, played);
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

    /// The card's lists at the opening, memory's, the card's at the closing, and what the page
    /// did: "BZ" is B renamed Z, "B" is B purged. (recents, marks).
    fn after_moves(
        card: &SlotState,
        memory: &SlotState,
        page: &SlotState,
        moves: &[&str],
    ) -> (String, String) {
        let mut state = page.clone();
        let one = |m: &&str| Move {
            platform: Platform::Gba,
            from: m[..1].into(),
            to: (m.len() > 1).then(|| m[1..].into()),
        };
        let moves: Vec<Move> = moves.iter().map(one).collect();
        UnwrittenLists::new(card, memory).put_back(&mut state, &moves);
        assert_eq!(state.favorites, state.finished);
        (stems(&state.recents), stems(&state.finished))
    }

    fn after(card: &SlotState, memory: &SlotState, page: &SlotState) -> (String, String) {
        after_moves(card, memory, page, &[])
    }

    #[test]
    fn a_card_that_took_everything_is_left_as_the_page_made_it() {
        let same = lists("ABC", "ABC");
        assert_eq!(after(&same, &same, &lists("ZC", "ZC")), ("ZC".into(), "ZC".into()));
    }

    #[test]
    fn what_was_added_and_taken_off_goes_over_what_the_page_did() {
        // D marked and A unmarked in memory; the page renamed B to Z.
        let (card, memory) = (lists("ABC", "ABC"), lists("DBC", "BCD"));
        let got = after_moves(&card, &memory, &lists("AZC", "AZC"), &["BZ"]);
        assert_eq!(got, ("DZC".into(), "ZCD".into()));
    }

    #[test]
    fn a_game_played_again_goes_back_to_the_head_of_the_recents() {
        let (card, memory) = (lists("ABC", ""), lists("CAB", ""));
        let got = after_moves(&card, &memory, &lists("AZC", ""), &["BZ"]);
        assert_eq!(got.0, "CAZ");
    }

    #[test]
    fn a_change_follows_a_renamed_game_and_goes_with_a_purged_one() {
        let (none, a) = (lists("", ""), lists("A", "A"));
        let both = |s: &str| (s.to_string(), s.to_string());
        // Added, then taken off.
        assert_eq!(after_moves(&none, &a, &none, &["AZ"]), both("Z"));
        assert_eq!(after_moves(&none, &a, &none, &["AY", "YZ"]), both("Z"));
        assert_eq!(after_moves(&none, &a, &none, &["A"]), both(""));
        assert_eq!(after_moves(&none, &a, &none, &[]), both("A"));
        assert_eq!(after_moves(&a, &none, &lists("Z", "Z"), &["AZ"]), both(""));
    }

    #[test]
    fn a_change_is_not_for_the_next_game_of_that_name() {
        let both = |s: &str| (s.to_string(), s.to_string());
        let (ab, b, a) = (lists("AB", "AB"), lists("B", "B"), lists("A", "A"));
        // A taken off, purged or only deleted, then B renamed A: that one keeps its mark.
        assert_eq!(after_moves(&ab, &b, &a, &["A", "BA"]), both("A"));
        assert_eq!(after_moves(&ab, &b, &a, &["BA"]), both("A"));
        // A marked and purged, then B, which has no mark, renamed A.
        let none = lists("", "");
        assert_eq!(after_moves(&none, &a, &none, &["A", "BA"]), both(""));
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
