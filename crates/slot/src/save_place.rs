//! Where a copy of a save goes back.

use std::fs;
use std::path::Path;

use slot_store::Platform;

/// The file the copy of the save `path` takes the place of. A `.sav` and a `.srm` are one save to
/// the game, which reads the first and looks at the other only without it: the one it reads is
/// replaced.
pub(crate) fn goes_back_to(root: &Path, platform: Platform, stem: &str, path: &str) -> String {
    let ends = |ext: &str| path.to_lowercase().ends_with(ext);
    if ends(".sav") || ends(".srm") {
        let both = [".sav", ".srm"].map(|ext| format!("Saves/{}/{stem}{ext}", platform.dir_name()));
        let read = |p: &String| fs::metadata(root.join(p)).is_ok_and(|m| m.len() > 0);
        if let Some(path) = both.into_iter().find(read) {
            return path;
        }
    }
    path.to_owned()
}
