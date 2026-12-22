//! Keeps the copies a sync sets aside from filling the card: for each save, the newest
//! [`KEPT`] stay. Called for one save once its new version is on the card, so a copy taken away
//! is never the only one left, and the last copy that is not blank always stays.

use std::path::{Path, PathBuf};

use crate::save_backup::{blank, number};

/// Copies kept of one save.
pub const KEPT: usize = 10;

/// Takes away the oldest copies of `path` (from the root of the card) in `<under>/<date>/`.
/// `new` is the one just made: a console whose clock went back would call it the oldest.
pub fn purge(root: &Path, under: &str, path: &str, new: &Path) {
    let has_save = std::fs::metadata(root.join(path)).is_ok_and(|m| m.is_file() && m.len() > 0);
    if !has_save {
        return;
    }
    let mut copies = copies(&root.join(under), path);
    copies.sort_by_key(|c| (c.path != new, std::cmp::Reverse((c.day.clone(), c.made))));
    if copies.len() <= KEPT {
        return;
    }
    let old = copies.split_off(KEPT);
    let is_blank = |c: &Copy| std::fs::read(&c.path).ok().map(|b| blank(&b));
    let holds = |c: &Copy| is_blank(c) == Some(false);
    // With no save known among the kept ones, the newest that holds one stays too.
    let safe = copies.iter().any(holds);
    let spared = if safe {
        None
    } else {
        old.iter().position(holds)
    };
    for (i, copy) in old.iter().enumerate() {
        let goes = match spared {
            Some(at) => i != at,
            None => safe || is_blank(copy) == Some(true),
        };
        if !goes {
            continue;
        }
        match std::fs::remove_file(&copy.path) {
            Ok(()) => drop_empty_dirs(&copy.path, &root.join(under)),
            Err(e) => eprintln!("slot: {}: old copy not removed: {e}", copy.path.display()),
        }
    }
}

struct Copy {
    path: PathBuf,
    /// Its folder, `YYYY-MM-DD`.
    day: String,
    made: u64,
}

fn copies(under: &Path, path: &str) -> Vec<Copy> {
    let path = Path::new(path);
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for day in std::fs::read_dir(under).into_iter().flatten().flatten() {
        let Ok(day) = day.file_name().into_string() else {
            continue;
        };
        let files = std::fs::read_dir(under.join(&day).join(dir));
        for file in files.into_iter().flatten().flatten() {
            let made = number(&file.file_name().to_string_lossy(), name, &day);
            if let (Some(made), true) = (made, file.file_type().is_ok_and(|t| t.is_file())) {
                out.push(Copy {
                    path: file.path(),
                    day: day.clone(),
                    made,
                });
            }
        }
    }
    out
}

/// The folders left empty above `file`, up to `under` and not `under` itself.
fn drop_empty_dirs(file: &Path, under: &Path) {
    for dir in file.ancestors().skip(1).take_while(|d| *d != under) {
        // Refused while anything is in it.
        if std::fs::remove_dir(dir).is_err() {
            return;
        }
    }
}
