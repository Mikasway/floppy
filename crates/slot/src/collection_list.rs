//! The short list that puts a game in the player's collections, open over the shelf (Y held). The
//! last row makes a new one.

use slot_input::{Action, Btn};
use slot_store::Platform;

pub const NEW: &str = "New Collection";
pub const HINT: &str = "START creates the collection";
/// How far L1 and R1 jump in a long list.
const PAGE: usize = 6;

/// A row of a list to tick, as [`crate::auto_collection_faces`] draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TickRow {
    pub label: String,
    pub count: Option<usize>,
    /// None when there is nothing to tick.
    pub on: Option<bool>,
}

pub struct CollectionList {
    pub platform: Platform,
    pub stem: String,
    at: usize,
}

/// What a press asks of the app.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    Nothing,
    /// The collection of this place.
    Turn(usize),
    Make,
    Close,
}

impl CollectionList {
    pub fn open(platform: Platform, stem: String) -> CollectionList {
        CollectionList { platform, stem, at: 0 }
    }

    /// The row picked, the one that makes a collection coming after the `made` ones.
    pub fn at(&self, made: usize) -> usize {
        self.at.min(made)
    }

    pub fn pick(&mut self, at: usize) {
        self.at = at;
    }

    pub fn input(&mut self, action: Action, made: usize) -> Asked {
        let (at, count) = (self.at(made), made + 1);
        self.at = match action {
            Action::GbaDown(Btn::Up) => (at + count - 1) % count,
            Action::GbaDown(Btn::Down) => (at + 1) % count,
            Action::GbaDown(Btn::L1) => at.saturating_sub(PAGE),
            Action::GbaDown(Btn::R1) => (at + PAGE).min(made),
            Action::GbaDown(Btn::A) if at < made => return Asked::Turn(at),
            Action::GbaDown(Btn::A) => return Asked::Make,
            Action::GbaDown(Btn::B) | Action::QuickMenu => return Asked::Close,
            _ => return Asked::Nothing,
        };
        Asked::Nothing
    }
}
