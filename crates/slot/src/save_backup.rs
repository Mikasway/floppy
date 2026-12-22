//! Copies of a save put aside in `Backups/` before something else takes its place.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Where a save goes before a blank, cut or unreadable one is replaced on this console.
pub const BACKUPS: &str = "Backups/saves";

/// Copies `path` (from the root of the card) to `<under>/<date>/<path>`. Where it went, `None`
/// with nothing to copy.
pub fn keep(root: &Path, under: &str, path: &str) -> std::io::Result<Option<PathBuf>> {
    let from = root.join(path);
    match std::fs::metadata(&from) {
        Ok(_) => {
            let to = place(root, under, path)?;
            slot_store::atomic_copy(&from, &to).map(|()| Some(to))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Moves `path` there without reading it, for a file the card no longer reads. Where it went.
pub fn move_away(root: &Path, path: &str) -> std::io::Result<PathBuf> {
    let to = place(root, BACKUPS, path)?;
    std::fs::rename(root.join(path), &to).map(|()| to)
}

/// Writes there a save that never reached `path`, unless it is there already.
pub fn store(root: &Path, path: &str, bytes: &[u8]) -> std::io::Result<()> {
    if stored(root, path, bytes) {
        return Ok(());
    }
    slot_store::atomic_write(&place(root, BACKUPS, path)?, bytes)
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

/// A free name for `path` in `<under>/<date>/`, its folder made. Never one before the copies
/// already there, whose first may have been taken away.
fn place(root: &Path, under: &str, path: &str) -> std::io::Result<PathBuf> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let day = crate::sync::files::day(secs);
    let mut to = root.join(under).join(&day).join(path);
    let name = to
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let there = to.parent().and_then(|dir| std::fs::read_dir(dir).ok());
    let last = there
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|copy| number(&copy.file_name().to_string_lossy(), &name, &day))
        .max();
    let mut n = secs.max(last.map_or(0, |last| last + 1));
    if last.is_some() {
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

/// Which copy of `name` the file `copy` of `day` is: 0 for the first, then the second it was
/// made. `None` for another file's, whatever its name ends with.
pub(crate) fn number(copy: &str, name: &str, day: &str) -> Option<u64> {
    let ending = copy.strip_prefix(name)?;
    if ending.is_empty() {
        return Some(0);
    }
    let secs = ending.strip_prefix('.')?.parse().ok()?;
    (crate::sync::files::day(secs) == day).then_some(secs)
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
