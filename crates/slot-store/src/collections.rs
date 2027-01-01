//! The shelves a player fills by hand: `Collections/<name>.txt`, one game a line (`gba/Name`), in
//! the shelf's order. A line that names no game stays as it is. A file that does not read has no
//! shelf and is never written, and the others do without it.

use std::collections::HashSet;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use crate::slot_state::{list_bytes_within, platform_key, recent_value};
use crate::{atomic_write, list_line, listing, sync_dir, Platform, Recent};

pub const COLLECTIONS_DIR: &str = "Collections";
pub const COLLECTIONS_MAX: usize = 64;
/// The most letters in a name.
pub const COLLECTION_LETTERS: usize = 40;
pub const COLLECTION_LINES_MAX: usize = 5000;
pub const COLLECTION_BYTES_MAX: usize = 1024 * 1024;

/// What the Finished shelf was called when it was one of these files (English, French): the marks
/// have taken its place, so the file is left aside.
pub const OLD_FINISHED: [&str; 2] = ["Finished Games", "Jeux terminés"];
/// The order of the shelves, in the same folder then.
const OLD_ORDER: &str = "order";
/// The mark Notepad puts before the first line.
const BOM: &[u8] = b"\xEF\xBB\xBF";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collection {
    pub name: String,
    pub games: Vec<Recent>,
    pub cover: Option<String>,
}

#[derive(Clone, Copy, Debug, Default)]
pub enum CollectionImport {
    #[default]
    Same,
    New { bytes: u64 },
    Merged { games: usize, bytes: u64 },
    Left,
}

struct Import {
    change: CollectionImport,
    write: Option<(PathBuf, Vec<u8>)>,
}

/// What the incoming file would add, allowing for the new collections already in the plan.
pub fn preview_collection_import(root: &Path, name: &str, incoming: &[u8], pending: usize) -> Result<CollectionImport> {
    Ok(plan_import(root, name, incoming, pending)?.change)
}

/// Rechecks the destination under the same lock as collection edits. `keep` copies a file that
/// will grow, using its actual name on the card.
pub fn import_collection(root: &Path, name: &str, incoming: &[u8], keep: impl FnOnce(&Path) -> Result<()>) -> Result<CollectionImport> {
    let _one = hold();
    let import = plan_import(root, name, incoming, 0)?;
    if let Some((path, bytes)) = import.write {
        if matches!(import.change, CollectionImport::Merged { .. }) {
            keep(&path)?;
        }
        std::fs::create_dir_all(root.join(COLLECTIONS_DIR))?;
        atomic_write(&path, &bytes)?;
    }
    Ok(import.change)
}

fn plan_import(root: &Path, name: &str, incoming: &[u8], pending: usize) -> Result<Import> {
    let no_write = |change| Import { change, write: None };
    let split = |b: &[u8]| b.split_inclusive(|c| *c == b'\n').map(<[u8]>::to_vec).collect::<Vec<_>>();
    if !collection_name_ok(name) || incoming.len() > COLLECTION_BYTES_MAX {
        return Ok(no_write(CollectionImport::Left));
    }
    let new_lines = split(incoming);
    if new_lines.len() > COLLECTION_LINES_MAX {
        return Ok(no_write(CollectionImport::Left));
    }
    let dir = root.join(COLLECTIONS_DIR);
    match std::fs::symlink_metadata(&dir) {
        Ok(meta) if !meta.is_dir() => return Ok(no_write(CollectionImport::Left)),
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let have = files(root);
    let key = name.to_lowercase();
    let Some((_, path)) = have.iter().find(|(there, _)| there.to_lowercase() == key) else {
        let path = dir.join(format!("{name}.txt"));
        // An existing short-name alias or special file may have no entry under this name.
        match std::fs::symlink_metadata(&path) {
            Ok(_) => return Ok(no_write(CollectionImport::Left)),
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        return Ok(if have.len().saturating_add(pending) >= COLLECTIONS_MAX {
            no_write(CollectionImport::Left)
        } else {
            Import { change: CollectionImport::New { bytes: incoming.len() as u64 }, write: Some((path, incoming.to_vec())) }
        });
    };
    let mut bytes = match list_bytes_within(path, COLLECTION_BYTES_MAX as u64) {
        Ok(Some(bytes)) if wide(&bytes) => return Ok(no_write(CollectionImport::Left)),
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Ok(no_write(CollectionImport::Left)),
        Err(e) if matches!(e.kind(), ErrorKind::InvalidInput | ErrorKind::InvalidData) => return Ok(no_write(CollectionImport::Left)),
        Err(e) => return Err(e),
    };
    let old_len = bytes.len();
    let old = split(&bytes);
    let game_key = |game: &Recent| (game.platform, game.stem.to_lowercase());
    let mut seen: HashSet<_> = games(&old).iter().map(game_key).collect();
    let added: Vec<_> = games(&new_lines).into_iter().filter(|game| seen.insert(game_key(game))).collect();
    if added.is_empty() {
        return Ok(no_write(CollectionImport::Same));
    }
    if !bytes.is_empty() && !bytes.ends_with(b"\n") && bytes != BOM {
        bytes.push(b'\n');
    }
    for game in &added {
        bytes.extend(line(game.platform, &game.stem, b"\n"));
    }
    if bounded(old.len() + added.len(), bytes.len()).is_err() {
        return Ok(no_write(CollectionImport::Left));
    }
    Ok(Import {
        change: CollectionImport::Merged { games: added.len(), bytes: (old_len + bytes.len()) as u64 },
        write: Some((path.clone(), bytes)),
    })
}

/// Why a collection was not made.
#[derive(Debug)]
pub enum NotMade {
    /// No file can have this name, or not one of the player's.
    Name,
    Taken,
    /// `COLLECTIONS_MAX` are there already.
    Full,
    Card(Error),
}

/// Held from the read to the end of the write: the page and the console each have their thread.
fn hold() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether a collection can have this name, on the card and on a computer.
pub fn collection_name_ok(name: &str) -> bool {
    // Windows keeps these for itself, whatever follows a dot.
    let device = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    let numbered = |s: &str| s.len() == 1 && s.bytes().all(|b| b.is_ascii_digit());
    let reserved = matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || device.strip_prefix("COM").or(device.strip_prefix("LPT")).is_some_and(numbered);
    let lower = name.to_lowercase();
    let old = OLD_FINISHED.iter().chain([&OLD_ORDER]).any(|n| n.to_lowercase() == lower);
    !name.trim().is_empty()
        && name.chars().count() <= COLLECTION_LETTERS
        && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && !name.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
        && !reserved
        && !old
}

/// The files that are collections, by name: the name and the file.
fn files(root: &Path) -> Vec<(String, PathBuf)> {
    let dir = root.join(COLLECTIONS_DIR);
    let mut all: Vec<(String, String, PathBuf)> = listing(&dir)
        .into_iter()
        .filter(|(lower, _)| lower.ends_with(".txt"))
        .filter_map(|(lower, file)| {
            let name = file.get(..file.len() - 4)?.to_string();
            collection_name_ok(&name).then(|| (lower, name, dir.join(file)))
        })
        .collect();
    all.sort();
    all.into_iter().map(|(_, name, path)| (name, path)).collect()
}

pub fn read_collections(root: &Path) -> Vec<Collection> {
    let mut files = files(root);
    if files.len() > COLLECTIONS_MAX {
        eprintln!("slot: {COLLECTIONS_DIR}: {} files, the first {COLLECTIONS_MAX} are shown", files.len());
        files.truncate(COLLECTIONS_MAX);
    }
    let read = |(name, path): (String, PathBuf)| match lines(&path) {
        Ok(lines) => Some(collection(name, &lines)),
        Err(e) => {
            eprintln!("slot: {}: {e}", path.display());
            None
        }
    };
    files.into_iter().filter_map(read).collect()
}

pub fn read_collection(root: &Path, name: &str) -> Result<Collection> {
    let (name, path) = found(root, name)?;
    Ok(collection(name, &lines(&path)?))
}

/// Makes a collection with its first game.
pub fn make_collection(root: &Path, name: &str, platform: Platform, stem: &str) -> std::result::Result<(), NotMade> {
    make(root, name, &line(platform, stem, b"\n"))
}

/// Makes a collection with no game yet.
pub fn make_empty_collection(root: &Path, name: &str) -> std::result::Result<(), NotMade> {
    make(root, name, b"")
}

fn make(root: &Path, name: &str, text: &[u8]) -> std::result::Result<(), NotMade> {
    if !collection_name_ok(name) {
        return Err(NotMade::Name);
    }
    let _one = hold();
    let dir = root.join(COLLECTIONS_DIR);
    let there = files(root);
    // A file that does not read has its name too.
    if there.iter().any(|(n, _)| n.to_lowercase() == name.to_lowercase()) {
        return Err(NotMade::Taken);
    }
    if there.len() >= COLLECTIONS_MAX {
        return Err(NotMade::Full);
    }
    let path = dir.join(format!("{name}.txt"));
    std::fs::create_dir_all(&dir).map_err(NotMade::Card)?;
    match std::fs::symlink_metadata(&path) {
        Ok(_) => return Err(NotMade::Taken),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(NotMade::Card(e)),
    }
    atomic_write(&path, text).map_err(NotMade::Card)
}

/// Puts a game at the end of a collection, or takes it out, and says what it holds then.
pub fn put_in_collection(root: &Path, name: &str, platform: Platform, stem: &str, inside: bool) -> Result<Collection> {
    let _one = hold();
    let (name, path) = found(root, name)?;
    let lines = change(&path, |lines| match inside {
        true if lines.iter().any(|l| is(l, platform, stem)) => {}
        true => {
            if let Some(last) = lines.last_mut().filter(|l| !l.ends_with(b"\n")) {
                last.push(b'\n');
            }
            lines.push(line(platform, stem, b"\n"));
        }
        false => lines.retain(|l| !is(l, platform, stem)),
    })?;
    Ok(collection(name, &lines))
}

/// Which side of another game one is put on.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Beside {
    Before,
    After,
}

/// Puts a game of a collection right beside another of its games. The other lines keep their
/// order, those of the games not shown too.
pub fn move_in_collection(root: &Path, name: &str, game: &Recent, side: Beside, by: &Recent) -> Result<Collection> {
    let _one = hold();
    let (name, path) = found(root, name)?;
    let lines = change(&path, |lines| {
        let at = |lines: &[Vec<u8>], g: &Recent| lines.iter().position(|l| is(l, g.platform, &g.stem));
        let (Some(from), Some(_)) = (at(lines, game), at(lines, by)) else {
            return;
        };
        if game == by {
            return;
        }
        // The mark Notepad puts first stays first, whatever line that is.
        let marked = lines[0].starts_with(BOM);
        if marked {
            lines[0].drain(..BOM.len());
        }
        if let Some(last) = lines.last_mut().filter(|l| !l.ends_with(b"\n")) {
            last.push(b'\n');
        }
        let moved = lines[from].clone();
        // Listed twice, the first line counts: the others would take its new place.
        lines.retain(|l| !is(l, game.platform, &game.stem));
        let to = at(lines, by).map_or(lines.len(), |i| i + usize::from(side == Beside::After));
        lines.insert(to, moved);
        if marked {
            lines[0].splice(..0, BOM.iter().copied());
        }
    })?;
    Ok(collection(name, &lines))
}

/// A cover is a single PNG file name in Wallpapers. Other lines keep their order and bytes.
pub fn set_collection_cover(root: &Path, name: &str, cover: Option<&str>) -> Result<Collection> {
    if cover.is_some_and(|s| !cover_name_ok(s)) {
        return Err(Error::new(ErrorKind::InvalidInput, "invalid collection cover"));
    }
    let _one = hold();
    let (name, path) = found(root, name)?;
    let lines = change(&path, |lines| {
        let marked = lines.first().is_some_and(|line| line.starts_with(BOM));
        if marked {
            lines[0].drain(..BOM.len());
        }
        lines.retain(|line| !line.starts_with(b"cover="));
        if let Some(cover) = cover {
            if let Some(last) = lines.last_mut().filter(|l| !l.ends_with(b"\n")) {
                last.push(b'\n');
            }
            lines.push(format!("cover={cover}\n").into_bytes());
        }
        if marked {
            if let Some(first) = lines.first_mut() {
                first.splice(..0, BOM.iter().copied());
            } else {
                lines.push(BOM.to_vec());
            }
        }
    })?;
    Ok(collection(name, &lines))
}

/// Gives a collection another name, its file as it is.
pub fn rename_collection(root: &Path, name: &str, to: &str) -> std::result::Result<(), NotMade> {
    if !collection_name_ok(to) {
        return Err(NotMade::Name);
    }
    let _one = hold();
    let (name, path) = found(root, name).map_err(NotMade::Card)?;
    if name == to {
        return Ok(());
    }
    let same = |n: &str| n.to_lowercase() == to.to_lowercase();
    if files(root).iter().any(|(n, _)| *n != name && same(n)) {
        return Err(NotMade::Taken);
    }
    let new = path.with_file_name(format!("{to}.txt"));
    // The card does not tell capitals apart: there, the file found may be this very one.
    let moved = if same(&name) {
        rename_capitals(&path, &new, |from, to| std::fs::rename(from, to))
    } else {
        match std::fs::symlink_metadata(&new) {
            Ok(_) => return Err(NotMade::Taken),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(NotMade::Card(e)),
        }
        std::fs::rename(&path, &new)
    };
    moved.map_err(NotMade::Card)?;
    sync_dir(&new);
    Ok(())
}

/// Through another name: a card may take the two for one file, and leave it as it was. That name
/// is a collection's too, so that one cut short there is still on the shelf.
fn rename_capitals(path: &Path, new: &Path, rename: impl Fn(&Path, &Path) -> Result<()>) -> Result<()> {
    let stem = path.file_stem().and_then(|s| s.to_str()).ok_or(ErrorKind::InvalidData)?;
    let short: String = stem.chars().take(COLLECTION_LETTERS - 5).collect();
    let free = |p: &PathBuf| matches!(std::fs::symlink_metadata(p), Err(e) if e.kind() == ErrorKind::NotFound);
    let between = (1..100)
        .map(|n| path.with_file_name(format!("{} ({n}).txt", short.trim_end())))
        .find(free)
        .ok_or(ErrorKind::AlreadyExists)?;
    rename(path, &between)?;
    rename(&between, new).inspect_err(|_| {
        let _ = rename(&between, path);
    })
}

/// Takes a collection's file away once `keep` has a copy of it, given its path from the card's root.
pub fn delete_collection(root: &Path, name: &str, keep: impl FnOnce(&str) -> Result<()>) -> Result<()> {
    let _one = hold();
    let (_, path) = found(root, name)?;
    let file = path.file_name().and_then(|n| n.to_str()).ok_or(ErrorKind::InvalidData)?;
    keep(&format!("{COLLECTIONS_DIR}/{file}"))?;
    std::fs::remove_file(&path)?;
    sync_dir(&path);
    Ok(())
}

fn found(root: &Path, name: &str) -> Result<(String, PathBuf)> {
    let found = files(root).into_iter().find(|(n, _)| n == name);
    let (name, path) = found.ok_or_else(|| Error::new(ErrorKind::NotFound, "no such collection"))?;
    if !std::fs::symlink_metadata(&path)?.is_file() {
        return Err(Error::new(ErrorKind::InvalidInput, "not a plain collection file"));
    }
    Ok((name, path))
}

/// The game named `stem` goes by `to`, in its place in every collection, or leaves them. A line
/// already there under that name was of a game that is gone.
pub fn follow_collections(root: &Path, platform: Platform, stem: &str, to: Option<&str>) {
    if to == Some(stem) {
        return;
    }
    let _one = hold();
    for (_, path) in files(root) {
        let done = change(&path, |lines| {
            if !lines.iter().any(|l| is(l, platform, stem)) {
                return;
            }
            lines.retain(|l| !to.is_some_and(|new| is(l, platform, new)));
            match to {
                Some(new) => lines.iter_mut().filter(|l| is(l, platform, stem)).for_each(|l| {
                    let end = l.len() - l.strip_suffix(b"\r\n").or(l.strip_suffix(b"\n")).unwrap_or(l).len();
                    *l = line(platform, new, &l[l.len() - end..]);
                }),
                None => lines.retain(|l| !is(l, platform, stem)),
            }
        });
        if let Err(e) = done {
            eprintln!("slot: {}: {e}", path.display());
        }
    }
}

fn line(platform: Platform, stem: &str, end: &[u8]) -> Vec<u8> {
    [format!("{}/{stem}", platform_key(platform)).as_bytes(), end].concat()
}

fn game(line: &[u8]) -> Option<Recent> {
    let line = line.strip_prefix(BOM).unwrap_or(line);
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    recent_value(&list_line(line.strip_suffix(b"\r").unwrap_or(line)))
}

fn is(line: &[u8], platform: Platform, stem: &str) -> bool {
    game(line).is_some_and(|g| g.platform == platform && g.stem == stem)
}

fn games(lines: &[Vec<u8>]) -> Vec<Recent> {
    let mut seen = HashSet::new();
    lines.iter().filter_map(|l| game(l)).filter(|g| seen.insert(g.clone())).collect()
}

fn cover_name_ok(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty() && ext.eq_ignore_ascii_case("png")
    }) && !name.starts_with('.') && name.trim() == name
        && !name.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
}

fn collection(name: String, lines: &[Vec<u8>]) -> Collection {
    let cover = lines.iter().rev().find_map(|line| {
        let line = line.strip_prefix(BOM).unwrap_or(line);
        let file = list_line(line.strip_prefix(b"cover=")?);
        let file = file.trim_end_matches(['\r', '\n']);
        cover_name_ok(file).then(|| file.to_owned())
    });
    Collection { name, games: games(lines), cover }
}

/// The file with `edit` made to its lines, left alone when that changes none or it does not read.
fn change(path: &Path, edit: impl FnOnce(&mut Vec<Vec<u8>>)) -> Result<Vec<Vec<u8>>> {
    let had = lines(path)?;
    let mut now = had.clone();
    edit(&mut now);
    if now != had {
        let bytes = now.concat();
        // It would not be read back: the file that is there still can be.
        bounded(now.len(), bytes.len())?;
        atomic_write(path, &bytes)?;
    }
    Ok(now)
}

/// The lines as they are, their ends with them.
fn lines(path: &Path) -> Result<Vec<Vec<u8>>> {
    let bytes = list_bytes_within(path, COLLECTION_BYTES_MAX as u64)?.unwrap_or_default();
    if wide(&bytes) {
        return Err(Error::new(ErrorKind::InvalidData, "collection in UTF-16"));
    }
    let lines: Vec<Vec<u8>> = bytes.split_inclusive(|b| *b == b'\n').map(<[u8]>::to_vec).collect();
    bounded(lines.len(), bytes.len())?;
    Ok(lines)
}

/// UTF-16, Notepad's "Unicode": no line of it reads, and one put there would spoil it. Zeros
/// further on are what a cut write left behind lines that do read.
fn wide(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\xFF\xFE") || bytes.starts_with(b"\xFE\xFF") || bytes.iter().take(2).any(|b| *b == 0)
}

fn bounded(lines: usize, bytes: usize) -> Result<()> {
    match lines <= COLLECTION_LINES_MAX && bytes <= COLLECTION_BYTES_MAX {
        true => Ok(()),
        false => Err(Error::new(ErrorKind::InvalidData, "collection past its bound")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card where two names that differ by their capitals are one file: such a rename does nothing.
    fn on_vfat(from: &Path, to: &Path) -> Result<()> {
        let low = |p: &Path| p.to_string_lossy().to_lowercase();
        if low(from) == low(to) { Ok(()) } else { std::fs::rename(from, to) }
    }

    fn card() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join(COLLECTIONS_DIR);
        std::fs::create_dir(&dir).unwrap();
        let old = dir.join("soir.txt");
        std::fs::write(&old, "gba/Alpha\n").unwrap();
        (d, old, dir.join("SOIR.txt"))
    }

    fn names(root: &Path) -> Vec<String> {
        read_collections(root).into_iter().map(|c| c.name).collect()
    }

    #[test]
    fn capitals_alone_change_on_a_card_that_does_not_tell_them_apart() {
        let (d, old, new) = card();
        on_vfat(&old, &new).unwrap();
        assert_eq!(names(d.path()), ["soir"], "the rename alone does nothing there");
        rename_capitals(&old, &new, on_vfat).unwrap();
        assert_eq!(names(d.path()), ["SOIR"]);
    }

    #[test]
    fn a_rename_cut_short_leaves_the_collection_on_the_shelf() {
        let (d, old, new) = card();
        std::fs::write(old.with_file_name("soir (1).txt"), "gba/Bravo\n").unwrap();
        // The first step alone is done, as when the power goes.
        let steps = std::cell::Cell::new(0);
        let cut = |from: &Path, to: &Path| {
            steps.set(steps.get() + 1);
            if steps.get() == 1 { on_vfat(from, to) } else { Err(Error::other("cut")) }
        };
        assert!(rename_capitals(&old, &new, cut).is_err());
        assert_eq!(names(d.path()), ["soir (1)", "soir (2)"]);
        // A refusal alone puts the old name back.
        let (d, old, new) = card();
        let refuses = |from: &Path, to: &Path| if to == new { Err(Error::other("no")) } else { on_vfat(from, to) };
        assert!(rename_capitals(&old, &new, refuses).is_err());
        assert_eq!(names(d.path()), ["soir"]);
    }
}
