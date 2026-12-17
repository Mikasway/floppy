//! A game's card photo: `Labels/<platform>/<stem>.card.png`, a picture of the whole card, shell
//! and all. It stands for the card's face; it is never a label nor a game of its own.

use std::path::{Path, PathBuf};

use crate::scan::Cart;

pub const CARD_PHOTO_SUFFIX: &str = ".card.png";

/// Whether a file name (or path) is a card photo, whatever the case of its name.
pub fn is_card_photo(name: &Path) -> bool {
    name.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().ends_with(CARD_PHOTO_SUFFIX))
}

/// The cart's card photo, when there is one beside its labels. The card's root is the one its
/// ROM was scanned from: `<root>/Games/<platform>/<rom>`.
pub fn card_photo(cart: &Cart) -> Option<PathBuf> {
    let root = cart.rom.parent()?.parent()?.parent()?;
    let path = root
        .join("Labels")
        .join(cart.platform.dir_name())
        .join(format!("{}{CARD_PHOTO_SUFFIX}", cart.stem));
    path.is_file().then_some(path)
}
