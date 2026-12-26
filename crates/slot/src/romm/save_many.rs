//! The saves made of several files, Neo Geo and PSP: all of them go to the server or none, and
//! the server's take their place the same way. What comes is first a whole copy on the card
//! ([`whole`]), then given back as one the player chose: the console off in the middle, the next
//! start ends it.

use std::collections::HashMap;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use slot_store::Cart;

use super::save_pack::{self, is_clean, Part, MOST_FILES};
use super::save_take::Mine;
use crate::save_backup::exclusive;
use crate::save_backup::whole::{self, files_of};
use crate::save_choice::store::Named;
use crate::save_choice::{NEO_GEO, PSP};
use crate::save_restore::folders;
use crate::server::space::space;
use crate::sync::files::MAX_FILE;

/// Files with where each goes, from the root of the card.
pub type Files = Vec<(String, Vec<u8>)>;

/// Where the file called `name` in the zip goes for `game`. `None` for one that is not of it.
fn place(game: &str, name: &str) -> Option<String> {
    let neo_geo = game.starts_with(NEO_GEO);
    let path = match neo_geo {
        // The game may have another name on each card.
        true => format!("{game}.{}", name.strip_prefix("save.")?),
        false => format!("{PSP}{name}"),
    };
    let of_it = whole::game_in(&path).is_some_and(|g| g.eq_ignore_ascii_case(game));
    let flat = neo_geo || name.split('/').count() == 2;
    (of_it && flat && is_clean(name)).then_some(path)
}

/// The name in the zip of the file at `path`.
fn name_of(game: &str, path: &str) -> Option<String> {
    let name = match game.starts_with(NEO_GEO) {
        true => format!("save.{}", path.rsplit_once('.')?.1.to_ascii_lowercase()),
        false => path.get(PSP.len()..)?.to_string(),
    };
    place(game, &name).map(|_| name)
}

/// The files of the zip `theirs`. `None` when one of them is not of `game`, or none holds
/// anything.
pub fn open(game: &str, theirs: &[u8]) -> Option<Files> {
    let parts = save_pack::unpack(theirs).filter(|parts| save_pack::says_something(parts))?;
    let one = |part: Part| Some((place(game, &part.name)?, part.bytes));
    parts.into_iter().map(one).collect()
}

/// The save of `game`, packed, `None` when it has no file. One file that cannot be read or sent,
/// and it is an error. For who holds [`exclusive`].
pub fn mine(root: &Path, game: &str) -> Result<Option<Mine>> {
    let mut files = files_of(root, game)?;
    // What a computer leaves in the folders it opens.
    files.retain(|f| !f.path.split('/').any(|part| part.starts_with('.')));
    if files.is_empty() {
        return Ok(None);
    }
    let size: u64 = files.iter().map(|f| f.size).sum();
    if size > whole::MOST || files.len() > MOST_FILES {
        return Err(ErrorKind::FileTooLarge.into());
    }
    let mut parts = Vec::new();
    for file in &files {
        let name = name_of(game, &file.path);
        let name = name.ok_or_else(|| Error::other("a file no save of it has"))?;
        let bytes = std::fs::read(root.join(&file.path))?;
        parts.push(Part { name, bytes });
    }
    let sav = save_pack::pack(&parts)?;
    if sav.len() as u64 > MAX_FILE {
        return Err(ErrorKind::FileTooLarge.into());
    }
    Ok(Some(Mine {
        sav,
        print: save_pack::print_of(&parts),
        md5: save_pack::md5(&parts),
        at: files.iter().map(|f| f.mtime).max().unwrap_or_default(),
        file: game.to_string(),
    }))
}

/// Whether what is in place is a save as the game left it: nothing is halfway through changing
/// it, and the player is not asked about it. For who holds [`exclusive`].
pub fn is_settled(root: &Path, game: &str) -> Result<bool> {
    let asked = Named::read(root)?;
    let mut names = vec![game.to_string()];
    names.extend(files_of(root, game)?.into_iter().map(|f| f.path));
    Ok(!whole::under_way(root, game)? && !names.iter().any(|name| asked.has(name)))
}

/// Puts the files `theirs` in the place of `seen`, copied first. False when `halted`, or the save
/// changed since or is not settled: nothing is written then.
pub fn take(
    root: &Path,
    cart: &Cart,
    game: &str,
    seen: Option<&Mine>,
    theirs: &Files,
    halted: &dyn Fn() -> bool,
) -> Result<bool> {
    let _one = exclusive();
    if halted() || !is_settled(root, game)? {
        return Ok(false);
    }
    if mine(root, game)?.map(|m| m.print) != seen.map(|m| m.print) {
        return Ok(false);
    }
    let copy = whole::store(root, whole::SYNC, game, theirs, space)?;
    folders::give_back(root, cart, &copy.dir, space)?;
    if copy.is_new {
        // In place now: the saves of before have a better use for the room.
        whole::drop_copy(root, &copy.dir);
    }
    Ok(true)
}

/// Copies on the card the server's save that lost to the one here, whole.
pub fn keep_theirs(root: &Path, game: &str, theirs: &Files) -> Result<()> {
    let _one = exclusive();
    whole::store(root, whole::SYNC, game, theirs, space)?;
    whole::purge(root, game);
    Ok(())
}

/// The numbers of the PSP images read, each till its file changes.
#[derive(Default)]
pub struct Numbers(HashMap<PathBuf, (u64, SystemTime, Option<String>)>);

impl Numbers {
    /// `None` when the image does not say.
    pub fn of(&mut self, image: &Path) -> Result<Option<String>> {
        let meta = std::fs::metadata(image)?;
        let (size, changed) = (meta.len(), meta.modified()?);
        let known = self
            .0
            .get(image)
            .filter(|(s, c, _)| (*s, *c) == (size, changed));
        if let Some((.., id)) = known {
            return Ok(id.clone());
        }
        let id = crate::psp_disc::id(image)?.map(|id| id.to_ascii_uppercase());
        self.0
            .insert(image.to_path_buf(), (size, changed, id.clone()));
        Ok(id)
    }
}
