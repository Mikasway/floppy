//! The shelves of the player's collections (`Collections/`), and the order of the whole wall.
//!
//! slot once made shelves of its own, one a series and one a status. A card may still name one of
//! them where the child's shelf is kept: see [`retired`].

use std::collections::HashSet;

use slot_gfx::TexId;
use slot_store::{Cart, Collection, Platform, Recent, OLD_FINISHED};
use slot_ui::{CheckLine, NetFace};

/// The parts of the wall, the shelves of one part side by side.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum WallPart {
    Recents,
    Favorites,
    /// Those the player fills, by name.
    Collections,
    Consoles,
    /// The music player.
    Music,
}

/// The wall, first shelf to last: the one place its order is set. Recents and Favorites stay
/// the first two (the shelf code finds them by place).
pub const WALL_ORDER: [WallPart; 5] = [
    WallPart::Recents,
    WallPart::Favorites,
    WallPart::Collections,
    WallPart::Consoles,
    WallPart::Music,
];

pub fn wall_rank(part: WallPart) -> usize {
    WALL_ORDER
        .iter()
        .position(|p| *p == part)
        .unwrap_or(WALL_ORDER.len())
}

const COLLECTION_KEY: &str = "collection/";

/// The key of the shelf of a collection: by name, never by place.
pub fn collection_key(name: &str) -> String {
    format!("{COLLECTION_KEY}{name}")
}

/// Whether `key` names a shelf slot made on its own once: a series, a status, or the Finished
/// collection from before them.
pub fn retired(key: &str) -> bool {
    let name = key.strip_prefix(COLLECTION_KEY).unwrap_or(key);
    key.starts_with("series/")
        || key.starts_with("auto/")
        || OLD_FINISHED.iter().any(|n| n.to_lowercase() == name.to_lowercase())
}

/// The faces of the list of collections, drawn by the frontend: the rows (those off screen stand
/// in with the first's), the check boxes, and for the dark and the light footer Back / Tick, and
/// the Create of the row that makes a collection.
#[derive(Default)]
pub struct TickListFaces {
    pub lines: Vec<CheckLine>,
    pub boxes: Option<[[NetFace; 2]; 2]>,
    pub legends: Option<[[(TexId, u32); 2]; 2]>,
    pub create: Option<[(TexId, u32); 2]>,
}

/// The collections as the wall has them.
#[derive(Default)]
pub struct CollectionShelves {
    present: HashSet<(Platform, String)>,
    shelves: Vec<Collection>,
}

impl CollectionShelves {
    /// The games the card has.
    pub fn rescan<'a>(&mut self, carts: impl IntoIterator<Item = &'a Cart>) {
        self.present = carts.into_iter().map(|c| (c.platform, c.stem.clone())).collect();
    }

    pub fn build(&mut self, collections: &[Collection]) -> &[Collection] {
        self.shelves = collections.to_vec();
        &self.shelves
    }

    /// How many of these games the card has.
    pub fn on_card(&self, games: &[Recent]) -> usize {
        games.iter().filter(|g| self.present.contains(&(g.platform, g.stem.clone()))).count()
    }

    /// A collection goes by another name: its shelf stays the same one.
    pub fn rename(&mut self, name: &str, to: &str) {
        for shelf in self.shelves.iter_mut().filter(|s| s.name == name) {
            shelf.name = to.into();
        }
    }

    pub fn shelves(&self) -> &[Collection] {
        &self.shelves
    }

    pub fn shelf(&self, i: usize) -> Option<&Collection> {
        self.shelves.get(i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_shelves_slot_made_are_retired() {
        for key in ["series/Mario", "auto/finished", "auto/to-try", "collection/Finished Games", "Jeux terminés"] {
            assert!(retired(key), "{key}");
        }
        for key in ["all", "gba", "favorites", "recents", "collection/Mario", "collection/Zelda", "music"] {
            assert!(!retired(key), "{key}");
        }
    }
}
