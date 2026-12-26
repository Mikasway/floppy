//! The kept copies of a save made of several files, PSP, ports and Neo Geo: only those that are
//! whole ([`whole`]), or that a sync noted whole ([`crate::save_choice`]). What `Backups` has file
//! by file could be of two games, and is not listed.

use std::io::{ErrorKind, Result};
use std::path::{Path, PathBuf};

use slot_store::{Cart, Core};

use super::list::Listed;
use super::{keep_resumes, newest_first, ring, Kept, Origin};
use crate::save_backup::whole::{self, copies, files_of, game_for, Entry};
use crate::save_backup::same_file;
use crate::save_choice::settle::put_mine;
use crate::save_choice::{forget_path, store, Aside, Choice};
use crate::server::space::Measure;

/// Why a game has no copy to list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Its image does not say which game it is, so nor whose its saves are.
    NotKnown,
    /// Its save weighs more than is ever copied.
    TooBig,
}

/// A copy, and the files it gives back.
struct Copy {
    kept: Kept,
    files: Vec<Aside>,
}

/// For who holds [`crate::save_backup::exclusive`], as all of this.
pub(super) fn list(root: &Path, cart: &Cart) -> Listed {
    read(root, cart).unwrap_or_else(|e| {
        eprintln!("slot: copies: not read: {e}");
        Listed::default()
    })
}

fn read(root: &Path, cart: &Cart) -> Result<Listed> {
    let Some(game) = game_for(root, cart)? else {
        return Ok(Listed { why: Some(Why::NotKnown), ..Listed::default() });
    };
    let there = files_of(root, &game)?;
    let mut copies: Vec<Copy> = Vec::new();
    for copy in found(root, &game)? {
        // One that does not read is listed: only giving it back says so.
        let twice = copies.iter().any(|c| same_copy(root, c, &copy).unwrap_or(false));
        if !twice && !in_place(root, &there, &copy).unwrap_or(false) {
            copies.push(copy);
        }
    }
    let size: u64 = there.iter().map(|f| f.size).sum();
    Ok(Listed {
        here: there.iter().map(|f| f.mtime).max(),
        why: (copies.is_empty() && size > whole::MOST).then_some(Why::TooBig),
        copies: copies.into_iter().map(|copy| copy.kept).collect(),
    })
}

/// Every copy of `game` that is one save, the newest first.
fn found(root: &Path, game: &str) -> Result<Vec<Copy>> {
    let mut all = Vec::new();
    for copy in copies(root, game)?.into_iter().filter(whole::Whole::is_sound) {
        let origin = match copy.origin.as_str() {
            whole::SYNC => Origin::Sync,
            whole::WEB => Origin::Web,
            whole::RESTORE => Origin::Restore,
            _ => continue,
        };
        let aside = |f: &Entry| Aside { path: f.path.clone(), copy: format!("{}/{}", copy.dir, f.path) };
        all.push(Copy {
            files: copy.files.iter().map(aside).collect(),
            kept: kept(root, game, copy.dir.clone(), origin, copy.at, copy.size()),
        });
    }
    let noted = store::load(root).into_iter().filter(|c| !c.back && c.game.eq_ignore_ascii_case(game));
    for choice in noted {
        let sizes: Result<Vec<u64>> =
            choice.files.iter().map(|a| Ok(std::fs::metadata(root.join(&a.copy))?.len())).collect();
        // One of its copies is gone: it is not whole any more.
        let (Ok(sizes), Some(at)) = (sizes, choice.files.iter().filter_map(made).max()) else {
            continue;
        };
        let size = sizes.iter().sum();
        let id = format!("{}{}", NOTE, choice.game);
        all.push(Copy { kept: kept(root, game, id, Origin::Sync, at, size), files: choice.files });
    }
    let mut order: Vec<Kept> = all.iter().map(|copy| copy.kept.clone()).collect();
    newest_first(&mut order);
    all.sort_by_key(|copy| order.iter().position(|kept| kept.id == copy.kept.id));
    Ok(all)
}

/// What the id of a copy that a note names starts with.
const NOTE: &str = "note:";

fn kept(root: &Path, game: &str, id: String, origin: Origin, time: u64, size: u64) -> Kept {
    let file: PathBuf = root.join(&id);
    Kept { id, file, origin, path: game.to_owned(), state: None, time, size }
}

/// When the copy a sync made was, by its name.
fn made(file: &Aside) -> Option<u64> {
    let day = file.copy.strip_prefix(crate::sync::files::BACKUPS)?.split('/').nth(1)?;
    let second = file.copy.rsplit_once('.').and_then(|(_, end)| end.parse().ok());
    let of_day = second.filter(|at| crate::sync::files::day(*at) == day);
    of_day.or_else(|| crate::sync::files::day_start(day))
}

fn same_copy(root: &Path, a: &Copy, b: &Copy) -> Result<bool> {
    if a.kept.size != b.kept.size || a.files.len() != b.files.len() {
        return Ok(false);
    }
    for (x, y) in a.files.iter().zip(&b.files) {
        if x.path != y.path || !same_file(&root.join(&x.copy), &root.join(&y.copy))? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether giving `copy` back would change nothing.
fn in_place(root: &Path, there: &[Entry], copy: &Copy) -> Result<bool> {
    let parts: Vec<String> = copy.files.iter().map(|a| whole::part_of(&a.path)).collect();
    let count = there.iter().filter(|f| parts.contains(&whole::part_of(&f.path))).count();
    if count != copy.files.len() {
        return Ok(false);
    }
    for file in &copy.files {
        let here = there.iter().any(|f| f.path.eq_ignore_ascii_case(&file.path));
        if !here || !same_file(&root.join(&file.copy), &root.join(&file.path))? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Puts all the files of the copy `id` in place, or none. The console off in the middle, the next
/// start ends it ([`crate::save_choice::settle::finish`]).
pub(super) fn give_back(root: &Path, cart: &Cart, id: &str, measure: Measure) -> Result<()> {
    let game = game_for(root, cart)?.ok_or(ErrorKind::Unsupported)?;
    let copy = found(root, &game)?.into_iter().find(|copy| copy.kept.id == id);
    let copy = copy.ok_or(ErrorKind::NotFound)?;
    let there = files_of(root, &game)?;
    if in_place(root, &there, &copy).unwrap_or(false) {
        return Ok(());
    }
    if there.iter().map(|f| f.size).sum::<u64>() > whole::MOST {
        // No copy of it could be listed after.
        return Err(ErrorKind::FileTooLarge.into());
    }
    keep_resumes(root, cart)?;
    let mut aside = Vec::new();
    let choice = Choice { game, from: NOBODY.into(), files: copy.files, ..Choice::default() };
    let put = set_aside(root, cart, &mut aside).and_then(|()| put_mine(root, &choice, measure));
    if let Err(e) = put {
        for core in aside {
            if let Err(e) = ring(root, cart, core).bring_resume_back() {
                eprintln!("slot: copies: a resume state stays aside: {e}");
            }
        }
        return Err(e);
    }
    for file in &choice.files {
        forget_path(root, &file.path);
    }
    eprintln!("slot: copies: {} given back from {id}", choice.game);
    Ok(())
}

/// The console a save put back came from: none.
const NOBODY: &str = "0000";

/// A state to resume has the save of its moment with it.
fn set_aside(root: &Path, cart: &Cart, done: &mut Vec<Core>) -> Result<()> {
    for core in Core::ALL.into_iter().filter(|core| core.runs(cart.platform)) {
        if ring(root, cart, core).set_resume_aside()? {
            done.push(core);
        }
    }
    Ok(())
}
