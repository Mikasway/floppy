//! Finding the copies of a token a sign-out takes away: the one cached in each account's
//! folder, and those a sync set aside in `Backups/sync` before this release kept `auth.json`
//! out of the sync. Every walk is bounded; one that would go past its bound says a token may
//! have stayed rather than skip it.

use std::path::{Path, PathBuf};

/// Where `slot`'s sync sets a replaced save aside, one folder a day.
const BACKUPS: &str = "Backups/sync";

/// The most account folders a sign-out looks through for a cached token.
pub(crate) const MAX_SWEPT_ACCOUNTS: usize = 256;
/// The most folders looked through for one named `Saves` or `RetroAchievements`.
const MAX_NAMED: usize = 4096;
/// The most days of sync backups looked through.
const MAX_BACKUP_DAYS: usize = 4096;
/// The most files looked at in one backed-up account folder.
const MAX_BACKUP_FILES: usize = 4096;

/// The folders in `dir`, files left out before counting. `None` when there are more than
/// `max`, or `dir` cannot be read: a token could be missed. A missing `dir` has none.
pub(crate) fn subdirs(dir: &Path, max: usize) -> Option<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => return (e.kind() == std::io::ErrorKind::NotFound).then(Vec::new),
    };
    let dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .take(max + 1)
        .collect();
    (dirs.len() <= max).then_some(dirs)
}

pub(crate) fn remove(path: &Path) -> bool {
    match std::fs::remove_file(path) {
        Ok(()) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// The folders in `dir` named `name`, case aside: a card's folders may be spelled either way.
fn named(dir: &Path, name: &str) -> Option<Vec<PathBuf>> {
    let dirs = subdirs(dir, MAX_NAMED)?;
    let named = |d: &PathBuf| {
        d.file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
    };
    Some(dirs.into_iter().filter(named).collect())
}

/// Every account folder under `base/Saves/RetroAchievements/`, names matched case aside.
/// `None` when one could be missed.
pub(crate) fn account_folders(base: &Path) -> Option<Vec<PathBuf>> {
    let mut out = Vec::new();
    for saves in named(base, "Saves")? {
        for accounts in named(&saves, "RetroAchievements")? {
            out.extend(subdirs(&accounts, MAX_SWEPT_ACCOUNTS)?);
        }
    }
    Some(out)
}

/// Removes every `auth.json` (and `auth.json.<secs>`, a second copy the same day) under
/// `Backups/sync/<day>/Saves/RetroAchievements/<account>/`. `false` when one stayed.
pub(crate) fn purge_backups(root: &Path) -> bool {
    let Some(days) = subdirs(&root.join(BACKUPS), MAX_BACKUP_DAYS) else {
        return false;
    };
    let mut gone = true;
    for day in days {
        let Some(accounts) = account_folders(&day) else {
            gone = false;
            continue;
        };
        for account in accounts {
            gone &= purge_folder(&account);
        }
    }
    gone
}

pub(crate) fn purge_folder(account: &Path) -> bool {
    let entries = match std::fs::read_dir(account) {
        Ok(entries) => entries,
        // Gone already: nothing left to remove.
        Err(e) => return e.kind() == std::io::ErrorKind::NotFound,
    };
    let mut gone = true;
    let mut seen = 0;
    for entry in entries.flatten() {
        seen += 1;
        if seen > MAX_BACKUP_FILES {
            return false;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.starts_with("auth.json") {
            gone &= remove(&entry.path());
        }
    }
    gone
}
