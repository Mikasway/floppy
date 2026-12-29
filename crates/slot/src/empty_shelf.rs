//! Why the wall has no game on it, and the words that say what to do about it.

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EmptyShelf {
    /// No game found on the card.
    NoGames,
    /// Games on the card, all of them hidden or on hidden shelves.
    AllHidden,
    /// Shelf Mode shows only the collections, and none has a game to show.
    NoCollections,
    /// The child's one shelf is not there any more, or has no game left.
    KidShelfGone,
    /// The parent has picked no game for the child, or none is left on the card.
    NoKidGames,
}

impl EmptyShelf {
    /// What is missing, then what to do, in English (the faces are drawn in the player's language).
    /// With Kid Mode `locked`, not the keys it keeps shut: Settings and Visibility.
    pub fn words(self, locked: bool) -> &'static [&'static str] {
        let (words, left): (&'static [&'static str], usize) = match self {
            EmptyShelf::NoGames => (
                &["No games found", "Copy some to Games/GBA, GB...", "or open Gamebit (Tools)"],
                2,
            ),
            EmptyShelf::AllHidden => {
                (&["All games are hidden", "Hold SELECT", "to show them again"], 1)
            }
            EmptyShelf::NoCollections => {
                (&["No collections", "Change Shelf Mode", "in Settings"], 1)
            }
            // Said whole to the child: only a parent can do something about it.
            EmptyShelf::KidShelfGone => {
                (&["This shelf is gone", "A parent unlocks Kid Mode", "and picks another shelf"], 3)
            }
            EmptyShelf::NoKidGames => {
                (&["No games chosen yet", "A parent unlocks Kid Mode", "and picks them in Settings"], 3)
            }
        };
        if locked { &words[..left] } else { words }
    }
}
