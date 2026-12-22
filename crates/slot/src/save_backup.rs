//! Copies of a save put aside in `Backups/` before something else takes its place.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Where a save goes before a blank, cut or unreadable one is replaced on this console.
pub const BACKUPS: &str = "Backups/saves";

/// Copies `path` (from the root of the card) to `<under>/<date>/<path>`. Nothing to copy is fine.
pub fn keep(root: &Path, under: &str, path: &str) -> std::io::Result<()> {
    let from = root.join(path);
    match std::fs::metadata(&from) {
        Ok(_) => slot_store::atomic_copy(&from, &place(root, under, path)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Moves `path` there without reading it, for a file the card no longer reads. Where it went.
pub fn move_away(root: &Path, path: &str) -> std::io::Result<PathBuf> {
    let to = place(root, BACKUPS, path)?;
    std::fs::rename(root.join(path), &to).map(|()| to)
}

/// Writes there a save that never reached `path`, unless it is there already: false then.
pub fn store(root: &Path, path: &str, bytes: &[u8]) -> std::io::Result<bool> {
    if stored(root, path, bytes) {
        return Ok(false);
    }
    slot_store::atomic_write(&place(root, BACKUPS, path)?, bytes).map(|()| true)
}

fn stored(root: &Path, path: &str, bytes: &[u8]) -> bool {
    let path = Path::new(path);
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return false;
    };
    let name = name.to_string_lossy();
    let same = |copy: std::fs::DirEntry| {
        copy.file_name().to_string_lossy().starts_with(&*name)
            && copy.metadata().is_ok_and(|m| m.len() == bytes.len() as u64)
            && std::fs::read(copy.path()).is_ok_and(|there| there == bytes)
    };
    let days = std::fs::read_dir(root.join(BACKUPS)).into_iter().flatten();
    days.flatten()
        .filter_map(|day| std::fs::read_dir(day.path().join(dir)).ok())
        .any(|copies| copies.flatten().any(same))
}

/// A copy of a file, somewhere in `<under>/<date>/`.
pub(crate) struct Copy {
    pub path: PathBuf,
    pub day: String,
    /// When it was made, by its name: the start of the day for the first of one.
    pub at: u64,
}

/// Every copy of `path` in `under`, and whether all was read. A folder that is no date is
/// somebody's own, and a copy named like a save the card has may be that one's.
pub(crate) fn copies(root: &Path, under: &str, path: &str) -> (Vec<Copy>, bool) {
    let path = Path::new(path);
    let (mut out, mut whole) = (Vec::new(), true);
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return (out, false);
    };
    let mut list = |dir: &Path| -> Vec<std::fs::DirEntry> {
        let read = std::fs::read_dir(dir).and_then(|d| d.collect());
        read.unwrap_or_else(|e| {
            whole &= e.kind() == std::io::ErrorKind::NotFound;
            Vec::new()
        })
    };
    for folder in list(&root.join(under)) {
        let Ok(day) = folder.file_name().into_string() else {
            continue;
        };
        let start = crate::sync::files::day_start(&day);
        let (Some(start), true) = (start, folder.file_type().is_ok_and(|t| t.is_dir())) else {
            continue;
        };
        for file in list(&folder.path().join(dir)) {
            let found = file.file_name().to_string_lossy().into_owned();
            let at = number(&found, name, &day, start);
            let its_own = found != name && root.join(dir).join(&found).exists();
            let is_file = file.file_type().is_ok_and(|t| t.is_file());
            if let (Some(at), true, false) = (at, is_file, its_own) {
                out.push(Copy {
                    path: file.path(),
                    day: day.clone(),
                    at,
                });
            }
        }
    }
    (out, whole)
}

/// When the file `copy` of `day` was made, as a copy of `name`: the second after its name, the
/// `start` of the day without one. `None` for another file's, whatever its name ends with.
fn number(copy: &str, name: &str, day: &str, start: u64) -> Option<u64> {
    let ending = copy.strip_prefix(name)?;
    if ending.is_empty() {
        return Some(start);
    }
    let secs = ending.strip_prefix('.')?.parse().ok()?;
    (crate::sync::files::day(secs) == day).then_some(secs)
}

/// A free name for `path` in `<under>/<date>/`, its folder made. Always after every copy there
/// is: a console whose clock went back would call the newest the oldest.
fn place(root: &Path, under: &str, path: &str) -> std::io::Result<PathBuf> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (there, _) = copies(root, under, path);
    let last = there.iter().map(|copy| copy.at).max();
    let mut n = secs.max(last.map_or(0, |last| last + 1));
    let day = crate::sync::files::day(n);
    let mut to = root.join(under).join(&day).join(path);
    let name = to
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if there.iter().any(|copy| copy.day == day) {
        to.set_file_name(format!("{name}.{n}"));
    }
    while to.exists() {
        to.set_file_name(format!("{name}.{n}"));
        n += 1;
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    Ok(to)
}

/// Whether writing `new` over `old` would lose a save: `new` is blank where `old` was not, or
/// is `old` cut short. A smaller save is not one by itself: cores change their save's size.
pub fn loses(old: &[u8], new: &[u8]) -> bool {
    if blank(old) {
        return false;
    }
    blank(new)
        || (new.len() < old.len()
            && old.starts_with(new)
            && old[new.len()..].iter().any(|b| !matches!(b, 0 | 0xff)))
}

/// Nothing was ever saved: one same 0x00 or 0xff throughout, the clock after the last whole
/// 512 bytes left out.
pub(crate) fn blank(sav: &[u8]) -> bool {
    let whole = sav.len() / 512 * 512;
    let body = if whole == 0 { sav } else { &sav[..whole] };
    body.iter().all(|b| *b == 0) || body.iter().all(|b| *b == 0xff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_of_one_save_made_together_are_all_kept() {
        let d = tempfile::tempdir().unwrap();
        for v in 0..4 {
            store(d.path(), "Saves/GBA/Emerald.sav", &[v; 8]).unwrap();
        }
        let day = std::fs::read_dir(d.path().join(BACKUPS)).unwrap().next();
        let dir = day.unwrap().unwrap().path().join("Saves/GBA");
        assert_eq!(std::fs::read_dir(dir).unwrap().count(), 4);
    }

    #[test]
    fn only_a_blank_or_cut_save_loses_one() {
        let old: Vec<u8> = (0..2048u32).map(|i| (i % 251) as u8).collect();
        let mut clocked = vec![0xff; 1024];
        clocked.extend([1, 2, 3, 4, 5, 6, 7, 8]);
        let mut played = old.clone();
        played[5] = 99;
        assert!(loses(&old, &[0; 2048]));
        assert!(loses(&old, &[0xff; 2048]));
        assert!(loses(&old, &clocked), "the clock hid a blank save");
        assert!(loses(&old, &old[..1024]));
        assert!(!loses(&old, &played));
        assert!(!loses(&old, &played[..1024]), "a smaller save was refused");
        assert!(!loses(&[0; 2048], &[0xff; 2048]), "blank over blank");
        let mut padded = old.clone();
        padded.extend([0xff; 1024]);
        assert!(!loses(&padded, &old), "only padding went");
    }
}
