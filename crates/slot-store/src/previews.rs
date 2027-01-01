//! What a game looks like before it is played: `Previews/<SYS>/<stem>.title.jpg` and so on, then
//! the player's own screenshots of it.

use std::path::{Path, PathBuf};

use crate::box_pictures::named;
use crate::platform::Platform;
use crate::shots::ShotDir;

pub const PREVIEWS_DIR: &str = "Previews";
/// The most screenshots shown, the latest: the album has them all.
pub const PREVIEW_SHOTS_MAX: usize = 20;

/// What follows the game's name, as [`crate::BOX_ENDINGS`]: a picture after the other.
#[rustfmt::skip]
pub const PREVIEW_ENDINGS: [&str; 20] = [
    ".title.jpg", ".title.jpeg", ".title.png", ".title.webp",
    ".game.jpg", ".game.jpeg", ".game.png", ".game.webp",
    ".game2.jpg", ".game2.jpeg", ".game2.png", ".game2.webp",
    ".game3.jpg", ".game3.jpeg", ".game3.png", ".game3.webp",
    ".game4.jpg", ".game4.jpeg", ".game4.png", ".game4.webp",
];

/// Those that are there, in that order. A link is not followed.
pub fn previews(root: &Path, platform: Platform, stem: &str) -> Vec<PathBuf> {
    let dir = root.join(PREVIEWS_DIR).join(platform.dir_name());
    let mut found = named(&dir, &PREVIEW_ENDINGS, stem);
    let shots = ShotDir::new(root, platform, stem).list().unwrap_or_default();
    let plain = |path: &PathBuf| std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file());
    found.extend(shots.into_iter().map(|shot| shot.path).filter(plain).take(PREVIEW_SHOTS_MAX));
    found
}
