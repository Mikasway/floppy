//! Copies of a save put aside in `Backups/` before something else takes its place.

pub mod daily;
mod pace;
pub mod whole;

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{SystemTime, UNIX_EPOCH};

/// Where a save goes before a blank, cut or unreadable one is replaced on this console.
pub const BACKUPS: &str = "Backups/saves";
/// Where the file of a collection goes before it is deleted.
pub(crate) const COLLECTIONS: &str = "Backups/collections";
/// Where a save or a state goes before the page puts another in its place.
pub const WEB: &str = "Backups/web";
/// Where a save goes before the older one a loaded state brought back is written over it.
pub const LOAD: &str = "Backups/before-load";
/// Where a save or a state goes before a copy is given back over it.
pub const RESTORE: &str = "Backups/restore";

/// Held from the look at what is on the card to the end of the write that takes its place: two
/// writers at once would each copy the same old save, and one would lose the other's.
pub fn exclusive() -> MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

static ONE: Mutex<()> = Mutex::new(());

/// [`exclusive`], for who only has the time [`pace`] gives.
fn exclusive_paced() -> std::io::Result<MutexGuard<'static, ()>> {
    pace::wait_for(|| match ONE.try_lock() {
        Ok(one) => Some(one),
        Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    })
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// `file` from the root of the card, as saves are named.
pub(crate) fn from_root(root: &Path, file: &Path) -> Option<String> {
    let names: Option<Vec<&str>> = file
        .strip_prefix(root)
        .ok()?
        .iter()
        .map(|n| n.to_str())
        .collect();
    Some(names?.join("/"))
}

/// Copies `path` (from the root of the card) to `<under>/<date>/<path>`, and says where that is.
/// Nothing to copy is fine.
pub fn keep(root: &Path, under: &str, path: &str) -> std::io::Result<Option<PathBuf>> {
    let from = root.join(path);
    match std::fs::metadata(&from) {
        Ok(_) => {
            // The old one goes on the word of this copy: it must really be there.
            let card = slot_store::FsWatch::open(root)?;
            let to = place(root, under, path)?;
            slot_store::atomic_copy(&from, &to)?;
            or_undone(card.written(), || std::fs::remove_file(&to))?;
            Ok(Some(to))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// [`keep`], unless `under` has that very copy already: the same two put back and forth must
/// not push the others out.
pub fn keep_once(root: &Path, under: &str, path: &str) -> std::io::Result<()> {
    let from = root.join(path);
    let (there, _) = copies(root, under, path);
    // One that does not read is no copy.
    let same = |copy: &Copy| same_file(&from, &copy.path).unwrap_or(false);
    match already(&there, same) {
        Already::Newest => Ok(()),
        Already::Movable(copy) => make_newest(root, under, path, copy),
        Already::No => keep(root, under, path).map(|_| ()),
    }
}

/// [`keep_once`], the copy then read back: something goes on the word of it. One just made that
/// reads and does not hold the same is no copy, and is taken away. When either does not read, it
/// stays: it may be all that is left.
pub fn keep_and_check(root: &Path, under: &str, path: &str) -> std::io::Result<()> {
    keep_checked_by(root, under, path, same_file)
}

fn keep_checked_by(
    root: &Path,
    under: &str,
    path: &str,
    same_file: impl Fn(&Path, &Path) -> std::io::Result<bool>,
) -> std::io::Result<()> {
    let from = root.join(path);
    let (before, all_before) = copies(root, under, path);
    keep_once(root, under, path)?;
    let (after, _) = copies(root, under, path);
    // One given a new date keeps the number of copies as it was.
    let made = all_before && after.len() > before.len();
    let is_new = |c: &Copy| made && !before.iter().any(|b| b.path == c.path);
    let mut why = None;
    let mut differs = None;
    for copy in &after {
        match same_file(&from, &copy.path) {
            Ok(true) => return Ok(()),
            Ok(false) if is_new(copy) => differs = Some(copy),
            Ok(false) => {}
            Err(e) => why = Some(e),
        }
    }
    if let Some(copy) = differs {
        eprintln!("slot: copies: {}: not the same", copy.path.display());
        std::fs::remove_file(&copy.path)?;
    }
    Err(why.unwrap_or_else(|| std::io::Error::other("no copy holds the same")))
}

enum Already<'a> {
    Newest,
    /// An older one, that can be dated again.
    Movable(&'a Copy),
    /// None, or only the first of a day: that place is what a flood of others leaves, and is
    /// not given up.
    No,
}

fn already(there: &[Copy], same: impl Fn(&Copy) -> bool) -> Already<'_> {
    let newest = there.iter().max_by_key(|c| c.at);
    if newest.is_some_and(&same) {
        return Already::Newest;
    }
    let first = |c: &Copy| !there.iter().any(|o| o.day == c.day && o.at < c.at);
    match there.iter().find(|c| !first(c) && same(c)) {
        Some(copy) => Already::Movable(copy),
        None => Already::No,
    }
}

/// Dates the copy again: the first to go would otherwise be one that was just replaced.
fn make_newest(root: &Path, under: &str, path: &str, copy: &Copy) -> std::io::Result<()> {
    let card = slot_store::FsWatch::open(root)?;
    let to = place(root, under, path)?;
    std::fs::rename(&copy.path, &to)?;
    if let Ok(file) = File::options().write(true).open(&to) {
        // Only for the list the page shows.
        let _ = file.set_modified(SystemTime::now());
    }
    slot_store::sync_dir(&to);
    // Under its old name it is not the newest: the next try dates it, and checks, again.
    or_undone(card.written(), || std::fs::rename(&to, &copy.path))?;
    crate::backup_purge::drop_empty_dirs(&copy.path, &root.join(under));
    Ok(())
}

/// Whether two files hold the same, never all in memory.
pub fn same_file(a: &Path, b: &Path) -> std::io::Result<bool> {
    let (a, b) = (File::open(a)?, File::open(b)?);
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    const CHUNK: u64 = 64 * 1024;
    let (mut x, mut y) = (Vec::new(), Vec::new());
    loop {
        pace::check()?;
        x.clear();
        y.clear();
        (&a).take(CHUNK).read_to_end(&mut x)?;
        (&b).take(CHUNK).read_to_end(&mut y)?;
        if x != y {
            return Ok(false);
        }
        if x.is_empty() {
            return Ok(true);
        }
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
    write_copy(root, BACKUPS, path, bytes).map(|()| true)
}

/// [`store`], in the folder `under`. One there already becomes the newest.
pub fn store_newest(root: &Path, under: &str, path: &str, bytes: &[u8]) -> std::io::Result<bool> {
    let (there, _) = copies(root, under, path);
    let same = |copy: &Copy| {
        std::fs::metadata(&copy.path).is_ok_and(|m| m.len() == bytes.len() as u64)
            && std::fs::read(&copy.path).is_ok_and(|there| there == bytes)
    };
    match already(&there, same) {
        Already::Newest => Ok(false),
        Already::Movable(copy) => make_newest(root, under, path, copy).map(|()| false),
        Already::No => write_copy(root, under, path, bytes).map(|()| true),
    }
}

fn write_copy(root: &Path, under: &str, path: &str, bytes: &[u8]) -> std::io::Result<()> {
    let card = slot_store::FsWatch::open(root)?;
    let to = place(root, under, path)?;
    slot_store::atomic_write(&to, bytes)?;
    or_undone(card.written(), || std::fs::remove_file(&to))
}

/// Takes back what the card reported it did not write. The report comes only once: left there,
/// the next try would read it from memory and call it a good copy.
fn or_undone(
    written: std::io::Result<()>,
    undo: impl FnOnce() -> std::io::Result<()>,
) -> std::io::Result<()> {
    if written.is_err() {
        if let Err(e) = undo() {
            eprintln!("slot: copies: one the card did not write stays there: {e}");
        }
    }
    written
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
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return (Vec::new(), false);
    };
    let (all, whole) = dated(root, under, dir);
    let of_it = |(path, day, start): (PathBuf, String, u64)| {
        let found = path.file_name()?.to_string_lossy().into_owned();
        let at = number(&found, name, &day, start)?;
        let its_own = found != name && root.join(dir).join(&found).exists();
        (!its_own).then_some(Copy { path, day, at })
    };
    (all.into_iter().filter_map(of_it).collect(), whole)
}

/// Every copy of a file of the folder `dir`, each with that file's name, and whether all was read.
pub(crate) fn copies_in(root: &Path, under: &str, dir: &Path) -> (Vec<(String, Copy)>, bool) {
    let (all, whole) = dated(root, under, dir);
    let named = |(path, day, start): (PathBuf, String, u64)| {
        let found = path.file_name()?.to_str()?.to_owned();
        let numbered = found.rsplit_once('.').and_then(|(name, _)| {
            let at = number(&found, name, &day, start)?;
            (!root.join(dir).join(&found).exists()).then(|| (name.to_owned(), at))
        });
        let (name, at) = numbered.unwrap_or((found, start));
        Some((name, Copy { path, day, at }))
    };
    (all.into_iter().filter_map(named).collect(), whole)
}

/// The files `<under>/<date>/<dir>/*`, each with its date and when that day starts, and whether
/// all was read.
fn dated(root: &Path, under: &str, dir: &Path) -> (Vec<(PathBuf, String, u64)>, bool) {
    let (mut out, mut whole) = (Vec::new(), true);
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
            if file.file_type().is_ok_and(|t| t.is_file()) {
                out.push((file.path(), day.clone(), start));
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
    let secs = now();
    let (there, _) = copies(root, under, path);
    let last = there.iter().map(|copy| copy.at).max();
    let mut n = secs.max(last.map_or(0, |last| last + 1));
    if crate::sync::files::day_start(&crate::sync::files::day(n)).is_none() {
        // After the end of time: no such date would be read again.
        n = secs;
    }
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

/// The same save, whatever the clock after the last whole 512 bytes says.
pub(crate) fn same_save(a: &[u8], b: &[u8]) -> bool {
    let whole = a.len() / 512 * 512;
    a == b || (whole > 0 && a.len() == b.len() && a[..whole] == b[..whole])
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

    /// The one just replaced is the last to go, even when its copy was made long ago.
    #[test]
    fn a_copy_wanted_again_is_the_newest() {
        let d = tempfile::tempdir().unwrap();
        let sav = d.path().join("Saves/GBA/Emerald.sav");
        std::fs::create_dir_all(sav.parent().unwrap()).unwrap();
        let mut put = |v: u8| {
            std::fs::write(&sav, [v; 8]).unwrap();
            keep_once(d.path(), WEB, "Saves/GBA/Emerald.sav").unwrap();
            crate::backup_purge::purge(d.path(), WEB, "Saves/GBA/Emerald.sav");
        };
        (0..12).for_each(&mut put);
        put(2);
        put(0);
        (12..20).for_each(&mut put);
        let (all, _) = copies(d.path(), WEB, "Saves/GBA/Emerald.sav");
        let held: Vec<u8> = all
            .iter()
            .map(|c| std::fs::read(&c.path).unwrap()[0])
            .collect();
        assert!(held.contains(&2) && held.contains(&0), "{held:?}");
        assert!(held.len() <= 11, "{held:?}");
    }

    /// The first of the day is what is left of before a flood of others.
    #[test]
    fn a_copy_wanted_again_stays_the_first_of_its_day() {
        let d = tempfile::tempdir().unwrap();
        let name = "Saves/GBA/Emerald.sav";
        std::fs::create_dir_all(d.path().join("Saves/GBA")).unwrap();
        std::fs::write(d.path().join(name), b"now").unwrap();
        for v in [0, 1, 0].into_iter().chain(2..14u8) {
            store_newest(d.path(), LOAD, name, &[v; 8]).unwrap();
            crate::backup_purge::purge(d.path(), LOAD, name);
        }
        let (all, _) = copies(d.path(), LOAD, name);
        let held: Vec<u8> = all
            .iter()
            .map(|c| std::fs::read(&c.path).unwrap()[0])
            .collect();
        assert!(held.contains(&0), "{held:?}");
    }

    /// The card says once that it lost a write: the next try must not take that copy for good.
    #[test]
    fn a_copy_the_card_did_not_write_is_not_left_there() {
        let d = tempfile::tempdir().unwrap();
        let copy = d.path().join("copy");
        std::fs::write(&copy, b"x").unwrap();
        assert!(or_undone(Ok(()), || std::fs::remove_file(&copy)).is_ok());
        assert!(copy.exists());
        let lost = Err(std::io::Error::other("lost"));
        assert!(or_undone(lost, || std::fs::remove_file(&copy)).is_err());
        assert!(!copy.exists());
    }

    /// A dying card gives a file whole once, then no more: that copy is the only one left.
    #[test]
    fn a_copy_goes_only_when_it_is_the_one_that_differs() {
        for differs in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let name = "Saves/GBA/Emerald.sav";
            std::fs::create_dir_all(d.path().join("Saves/GBA")).unwrap();
            std::fs::write(d.path().join(name), b"old").unwrap();
            keep(d.path(), BACKUPS, name).unwrap();
            std::fs::write(d.path().join(name), b"now").unwrap();
            let read = |_: &Path, _: &Path| match differs {
                true => Ok(false),
                false => Err(std::io::Error::other("the original does not read")),
            };
            assert!(keep_checked_by(d.path(), BACKUPS, name, read).is_err());
            let (all, _) = copies(d.path(), BACKUPS, name);
            let read = |c: &Copy| std::fs::read(&c.path).unwrap();
            let mut held: Vec<_> = all.iter().map(read).collect();
            held.sort();
            match differs {
                true => assert_eq!(held, [b"old"]),
                false => assert_eq!(held, [b"now", b"old"]),
            }
        }
    }

    #[test]
    fn a_copy_dated_at_the_end_of_time_hides_none() {
        let d = tempfile::tempdir().unwrap();
        let name = "Saves/GBA/Emerald.sav";
        let last = d.path().join(WEB).join("9999-12-31").join(name);
        std::fs::create_dir_all(last.parent().unwrap()).unwrap();
        std::fs::write(last.with_file_name("Emerald.sav.253402300799"), b"x").unwrap();
        store_newest(d.path(), WEB, name, b"mine").unwrap();
        assert_eq!(copies(d.path(), WEB, name).0.len(), 2);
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
