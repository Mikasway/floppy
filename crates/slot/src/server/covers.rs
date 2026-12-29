//! The covers the page put on the card, taken away once no collection names them.
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::collections::COVER_DIR;

/// More than any collection's file holds: one past it is not read, and counts as naming the cover.
const READ_MAX: u64 = 4 * 1024 * 1024;

/// Takes `file` away when the page made it and nothing names it any more, the copies of the
/// deleted collections included. In doubt it stays.
pub(super) fn drop_unnamed(root: &Path, file: Option<String>) {
    let Some(file) = file.filter(|f| made_here(f)) else {
        return;
    };
    let Ok(dir) = super::collections::plain_dir(root, COVER_DIR) else {
        return;
    };
    if !named(root, &file).unwrap_or(true) {
        if let Err(e) = fs::remove_file(dir.join(&file)) {
            eprintln!("slot: cover {file}: {e}");
        }
    }
}

/// `Cover-<time>-<n>.png`, the name of an upload.
fn made_here(file: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    file.strip_prefix("Cover-")
        .and_then(|f| f.strip_suffix(".png"))
        .and_then(|f| f.split_once('-'))
        .is_some_and(|(time, n)| digits(time) && digits(n))
}

fn named(root: &Path, file: &str) -> io::Result<bool> {
    let mut dirs = vec![root.join(slot_store::COLLECTIONS_DIR)];
    // Backups/<why>/<day>/Collections
    for why in entries(&root.join("Backups"))? {
        for day in entries(&why)? {
            dirs.push(day.join(slot_store::COLLECTIONS_DIR));
        }
    }
    let file = file.to_ascii_lowercase();
    for dir in dirs {
        for path in entries(&dir)? {
            let meta = fs::symlink_metadata(&path)?;
            if meta.is_dir() {
                continue;
            }
            if !meta.is_file() || meta.len() > READ_MAX {
                return Ok(true);
            }
            // The zeros out, a name in UTF-16 is found too.
            let text: Vec<u8> = fs::read(&path)?.into_iter().filter(|b| *b != 0).map(|b| b.to_ascii_lowercase()).collect();
            if text.windows(file.len()).any(|w| w == file.as_bytes()) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// What a folder holds: nothing when it is not there, or is no folder.
fn entries(dir: &Path) -> io::Result<Vec<PathBuf>> {
    match fs::metadata(dir) {
        Ok(meta) if meta.is_dir() => fs::read_dir(dir)?.map(|e| Ok(e?.path())).collect(),
        Ok(_) => Ok(Vec::new()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}
