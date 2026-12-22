//! Why the wall has no game on it, and the words that say what to do about it.

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EmptyShelf {
    /// No game on the card.
    NoGames,
    /// Games on the card, all of them hidden or on hidden shelves.
    AllHidden,
    /// The same with Kid Mode locked, where Visibility does not open.
    AllHiddenLocked,
}

impl EmptyShelf {
    /// What is missing, then what to do, in English (the faces are drawn in the player's language).
    pub fn words(self) -> &'static [&'static str] {
        match self {
            EmptyShelf::NoGames => &["No games", "Copy games to Games/", "or open Gamebit (Settings)"],
            EmptyShelf::AllHidden => {
                &["All games are hidden", "Hold SELECT,", "then press SELECT"]
            },
            EmptyShelf::AllHiddenLocked => &["All games are hidden"],
        }
    }
}
