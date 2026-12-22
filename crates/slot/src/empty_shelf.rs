//! Why the wall has no game on it, and the words that say what to do about it.

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EmptyShelf {
    /// No game found on the card.
    NoGames,
    /// Games on the card, all of them hidden or on hidden shelves.
    AllHidden,
    /// Shelf Mode shows only the collections, and none has a game to show.
    NoCollections,
}

impl EmptyShelf {
    /// What is missing, then what to do, in English (the faces are drawn in the player's language).
    /// With Kid Mode `locked`, not the keys it keeps shut: Settings and Visibility.
    pub fn words(self, locked: bool) -> &'static [&'static str] {
        let (words, left): (&'static [&'static str], usize) = match self {
            EmptyShelf::NoGames => (
                &["No games found", "Copy some to Games/GBA, GB...", "or open Gamebit (Settings)"],
                2,
            ),
            EmptyShelf::AllHidden => {
                (&["All games are hidden", "Hold SELECT,", "then press SELECT"], 1)
            }
            EmptyShelf::NoCollections => {
                (&["No collections", "Change Shelf Mode", "in Settings"], 1)
            }
        };
        if locked { &words[..left] } else { words }
    }
}
