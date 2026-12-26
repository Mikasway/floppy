//! What the page sends over a save or a state never costs it: the old one is copied to
//! `Backups/web` first, and nothing is replaced when that copy cannot be made.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path};

use super::paths::Refused;
use crate::backup_purge::purge;
use crate::save_backup::{exclusive, keep_once, same_file, whole, WEB};
use crate::save_choice::forget_path;

/// The biggest file copied: no save nor state comes near, and a copy cannot be stopped half way
/// when the console is turned off.
pub(crate) const MAX: u64 = 256 << 20;

/// The copy could not be made: the write it was for did not happen.
#[derive(Debug)]
struct NotCopied(io::Error);

impl fmt::Display for NotCopied {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "no copy of the old file: {}", self.0)
    }
}

impl std::error::Error for NotCopied {}

pub(crate) fn not_copied(e: io::Error) -> io::Error {
    io::Error::new(e.kind(), NotCopied(e))
}

/// What to tell the page when `e` is a copy that could not be made.
pub(super) fn refusal(e: &io::Error) -> Option<Refused> {
    e.get_ref()?.downcast_ref::<NotCopied>()?;
    Some(match e.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Refused::new(
            507,
            "not enough space on the card to keep a copy of the file it replaces",
        ),
        io::ErrorKind::FileTooLarge => Refused::new(
            413,
            "the file on the card is too big to be copied first, nothing was replaced",
        ),
        io::ErrorKind::ReadOnlyFilesystem => Refused::new(500, "the card is read-only"),
        _ => Refused::new(
            500,
            "the file on the card could not be copied first, nothing was replaced",
        ),
    })
}

/// Runs `write`, which puts the file `new` at `dest`, once what it replaces is copied.
pub(super) fn with_copy(
    root: &Path,
    new: &Path,
    dest: &Path,
    write: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let base = root.canonicalize().map_err(not_copied)?;
    // `dest` comes from `resolve`, links followed: outside the card there is nothing to keep.
    let names: Vec<String> = dest
        .strip_prefix(&base)
        .or_else(|_| dest.strip_prefix(root))
        .map_err(|e| not_copied(io::Error::other(e)))?
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if !["Saves", "States"].iter().any(|dir| is(&names, 0, dir)) {
        return write();
    }
    let _one = exclusive();
    let names = match fs::metadata(dest) {
        Ok(_) => as_stored(&base, &names).map_err(not_copied)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            keep_folder(root, &names.join("/"))?;
            write()?;
            forget_path(root, &names.join("/"));
            return Ok(());
        }
        Err(e) => return Err(not_copied(e)),
    };
    // By its own names: a card gives long ones a short alias too, `RESUME~1.STA` for a state.
    if !is_progress(&names) {
        return write();
    }
    let path = names.join("/");
    keep_folder(root, &path)?;
    let kept = keep_first(root, WEB, new, &path, keep_once)?;
    write()?;
    if kept {
        purge(root, WEB, &path);
    }
    forget_path(root, &path);
    Ok(())
}

/// Copies the whole save the file `path` is about to change, when it is made of several. The caller
/// holds [`exclusive`].
pub(super) fn keep_folder(root: &Path, path: &str) -> io::Result<()> {
    match whole::game_in(path) {
        Some(game) => whole::begin(root, whole::WEB, whole::WEB, &game).map_err(not_copied),
        None => Ok(()),
    }
}

/// Copies `path` to `under` with `keep` before `new` takes its place. False when that costs nothing: the
/// same content, or an empty file. The caller holds [`exclusive`].
pub(crate) fn keep_first(
    root: &Path,
    under: &str,
    new: &Path,
    path: &str,
    keep: impl Fn(&Path, &str, &str) -> io::Result<()>,
) -> io::Result<bool> {
    let old = root.join(path);
    let meta = fs::metadata(&old).map_err(not_copied)?;
    if meta.len() > MAX {
        return Err(not_copied(io::ErrorKind::FileTooLarge.into()));
    }
    let empty = meta.is_file() && meta.len() == 0;
    if empty || same_file(&old, new).unwrap_or(false) {
        return Ok(false);
    }
    keep(root, under, path).map_err(not_copied)?;
    Ok(true)
}

/// A save or a state. The folder of RetroAchievements holds an account's token instead, and a
/// sign-out must leave no copy of it.
fn is_progress(names: &[String]) -> bool {
    let state = |n: &String| n.to_ascii_lowercase().ends_with(".state");
    match names.len() {
        0 | 1 => false,
        _ if is(names, 0, "Saves") => !is(names, 1, "RetroAchievements"),
        _ => is(names, 0, "States") && names.last().is_some_and(state),
    }
}

fn is(names: &[String], at: usize, name: &str) -> bool {
    names.get(at).is_some_and(|n| n.eq_ignore_ascii_case(name))
}

/// The path from the root of the card, each name as the card has it: the page may write it in
/// another case, and copies are looked for by name.
pub(super) fn as_stored(base: &Path, names: &[String]) -> io::Result<Vec<String>> {
    let mut at = base.to_path_buf();
    let mut out = Vec::new();
    for name in names {
        let mut found = None;
        for entry in fs::read_dir(&at)? {
            let there = entry?.file_name().to_string_lossy().into_owned();
            if there == *name {
                found = Some(there);
                break;
            }
            if there.to_lowercase() == name.to_lowercase() {
                found = Some(there);
            }
        }
        let name = found.ok_or_else(|| io::Error::other("the card lists no such name"))?;
        at.push(&name);
        out.push(name);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("Saves/GBA")).unwrap();
        let (new, dest) = (d.path().join("sent"), d.path().join("Saves/GBA/Alpha.sav"));
        fs::write(&new, b"new").unwrap();
        fs::write(&dest, b"old").unwrap();
        (d, new, dest)
    }

    fn copy(root: &Path) -> Vec<u8> {
        let day = fs::read_dir(root.join(WEB)).unwrap().next().unwrap();
        fs::read(day.unwrap().path().join("Saves/GBA/Alpha.sav")).unwrap()
    }

    /// Power lost at the write: the old save is there, and its copy too.
    #[test]
    fn a_cut_after_the_copy_leaves_the_old_save_and_the_copy() {
        let (d, new, dest) = card();
        let cut = with_copy(d.path(), &new, &dest, || {
            assert_eq!(copy(d.path()), b"old", "written before the copy was there");
            Err(io::Error::other("cut"))
        });
        assert!(cut.is_err() && refusal(&cut.unwrap_err()).is_none());
        assert_eq!(fs::read(&dest).unwrap(), b"old");
        assert_eq!(copy(d.path()), b"old");
    }

    /// Power lost during the copy: the save was not touched yet.
    #[test]
    fn without_the_copy_nothing_is_written() {
        let (d, new, dest) = card();
        fs::write(d.path().join("Backups"), b"").unwrap();
        let refused = with_copy(d.path(), &new, &dest, || panic!("written"));
        assert_eq!(refusal(&refused.unwrap_err()).unwrap().status, 500);
        assert_eq!(fs::read(&dest).unwrap(), b"old");
    }

    #[test]
    fn a_full_card_says_so() {
        let e = not_copied(io::ErrorKind::StorageFull.into());
        assert_eq!(refusal(&e).unwrap().status, 507);
        assert!(refusal(&io::ErrorKind::StorageFull.into()).is_none());
    }

    #[test]
    fn only_saves_and_states_are_copied() {
        let is = |path: &str| is_progress(&path.split('/').map(str::to_owned).collect::<Vec<_>>());
        assert!(is("Saves/GBA/Alpha.sav") && is("saves/gba/alpha.SRM"));
        assert!(is("Saves/PSP/SAVEDATA/X/DATA.BIN") && is("States/GBA/mgba/A/resume.state"));
        assert!(!is("States/GBA/mgba/A/x.png") && !is("Games/GBA/Alpha.gba"));
        assert!(!is("saves/retroachievements/me/auth.json") && !is("Saves"));
    }

    #[test]
    fn a_name_is_the_one_the_card_has() {
        let (d, _, _) = card();
        let names = ["saves", "gba", "ALPHA.sav"].map(str::to_owned);
        let stored = as_stored(d.path(), &names).unwrap();
        assert_eq!(stored.join("/"), "Saves/GBA/Alpha.sav");
        // An alias the card answers to but does not list.
        let alias = ["Saves", "GBA", "ALPHA~1.SAV"].map(str::to_owned);
        assert!(as_stored(d.path(), &alias).is_err());
    }

    #[test]
    fn a_picture_beside_the_states_is_just_replaced() {
        let (d, new, _) = card();
        let dir = d.path().join("States/GBA/mgba/Alpha");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("x.png"), b"old").unwrap();
        with_copy(d.path(), &new, &dir.join("x.png"), || Ok(())).unwrap();
        assert!(!d.path().join(WEB).exists());
    }

    /// As `RESUME~1.STA` on vfat: the file is there, under a name that ends like no state and
    /// that the card does not list. Windows has one too, with a dot at the end.
    #[cfg(windows)]
    #[test]
    fn a_state_called_by_an_alias_is_not_replaced() {
        let (d, new, _) = card();
        let dir = d.path().join("States/GBA/mgba/Alpha");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("resume.state"), b"old").unwrap();
        let alias = dir.join("resume.state.");
        assert!(fs::metadata(&alias).is_ok(), "no alias to try");
        let refused = with_copy(d.path(), &new, &alias, || panic!("written"));
        assert_eq!(refusal(&refused.unwrap_err()).unwrap().status, 500);
    }

    #[test]
    fn a_file_too_big_to_copy_is_not_replaced() {
        let (d, new, dest) = card();
        fs::File::create(&dest).unwrap().set_len(MAX + 1).unwrap();
        let refused = with_copy(d.path(), &new, &dest, || panic!("written"));
        assert_eq!(refusal(&refused.unwrap_err()).unwrap().status, 413);
    }
}
