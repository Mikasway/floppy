//! The pictures of a game's box, `Boxes/<SYS>/<stem>.front.jpg` and so on: its front, its back and
//! its spine, those that are there.

use std::path::{Path, PathBuf};

use crate::platform::Platform;
use crate::scan::listing;

pub const BOXES_DIR: &str = "Boxes";

const KINDS: usize = 4;
/// What follows the game's name: a side after the other, in the order they are shown, and for
/// each the kind of picture taken first.
#[rustfmt::skip]
pub const BOX_ENDINGS: [&str; 3 * KINDS] = [
    ".front.jpg", ".front.jpeg", ".front.png", ".front.webp",
    ".back.jpg", ".back.jpeg", ".back.png", ".back.webp",
    ".spine.jpg", ".spine.jpeg", ".spine.png", ".spine.webp",
];

/// The front of a game's box alone, without listing the folder: a link is not followed.
pub fn box_front(root: &Path, platform: Platform, stem: &str) -> Option<PathBuf> {
    let dir = root.join(BOXES_DIR).join(platform.dir_name());
    BOX_ENDINGS[..KINDS]
        .iter()
        .map(|ending| dir.join(format!("{stem}{ending}")))
        .find(|path| std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()))
}

/// One picture a side at most, the case of its name aside. A link is not followed.
pub fn box_pictures(root: &Path, platform: Platform, stem: &str) -> Vec<PathBuf> {
    named(&root.join(BOXES_DIR).join(platform.dir_name()), &BOX_ENDINGS, stem)
}

/// The pictures of `dir` that are the game's: for each of what `endings` tells apart, the first
/// kind that is there.
pub(crate) fn named(dir: &Path, endings: &[&str], stem: &str) -> Vec<PathBuf> {
    let names = listing(dir);
    let picture = |ending: &&str| {
        let path = dir.join(names.get(&format!("{stem}{ending}").to_lowercase())?);
        std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()).then_some(path)
    };
    endings.chunks(KINDS).filter_map(|side| side.iter().find_map(picture)).collect()
}
