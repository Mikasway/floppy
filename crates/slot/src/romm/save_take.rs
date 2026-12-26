//! Puts the server's save in the place of the one on the card. Whatever is in doubt, nothing is
//! written: the one here goes only once its copy was read back, and only if it is still the one
//! the choice was made on, with no game put in since.

use std::io;
use std::path::Path;

use slot_store::Platform;

use crate::backup_purge::purge;
use crate::persist::{read_sav, sav_name};
use crate::save_backup::{copies, exclusive, keep_and_check, store_newest};
use crate::save_choice::store::Named;
use crate::save_shelter::{print, Print};
use crate::sync::files::{mtime_of, put_if, BACKUPS};

/// The save the game would read, a blank one too.
pub struct Mine {
    pub sav: Vec<u8>,
    pub print: Print,
    /// What the server says of the same save.
    pub md5: String,
    /// When it was written, in unix seconds.
    pub at: u64,
    /// From the root of the card: `.sav`, or the `.srm` of RetroArch read when there is none. The
    /// game, for a save of several files.
    pub(super) file: String,
}

pub fn mine(root: &Path, platform: Platform, stem: &str) -> io::Result<Option<Mine>> {
    let Some(sav) = read_sav(root, platform, stem)? else {
        return Ok(None);
    };
    let meta = |file: &str| std::fs::metadata(root.join(file)).ok();
    let mut file = sav_name(platform, stem);
    if meta(&file).is_none_or(|m| m.len() == 0) {
        file = format!("Saves/{}/{stem}.srm", platform.dir_name());
    }
    Ok(Some(Mine {
        print: print(&sav),
        md5: slot_achievements::md5_hex(&sav),
        sav,
        at: meta(&file).map_or(0, |m| mtime_of(&m)),
        file,
    }))
}

/// Puts `theirs`, of the date `at`, in the place of `seen`. False when a game was put in, the
/// save changed since or the player is asked about it: nothing is written then.
pub fn take(
    root: &Path,
    platform: Platform,
    stem: &str,
    seen: Option<&Mine>,
    theirs: &[u8],
    at: u64,
    halted: &dyn Fn() -> bool,
) -> io::Result<bool> {
    let path = sav_name(platform, stem);
    let still = || {
        if halted() {
            return Ok(false);
        }
        if is_asked_about(root, platform, stem)? {
            return Ok(false);
        }
        let now = mine(root, platform, stem)?;
        if now.as_ref().map(|m| m.print) != seen.map(|m| m.print) {
            return Ok(false);
        }
        // It stays there, and no game reads it any more.
        if let Some(hidden) = now.filter(|m| m.file != path) {
            keep_and_check(root, BACKUPS, &hidden.file)?;
        }
        Ok(true)
    };
    let card = slot_store::FsWatch::open(root)?;
    let put = put_if(root, &path, theirs, at, still)?;
    if put {
        card.written()?;
    }
    Ok(put)
}

/// Whether the player is still to say which save of the game to go on with
/// ([`crate::save_choice`]): what is in place is one of the two.
fn is_asked_about(root: &Path, platform: Platform, stem: &str) -> io::Result<bool> {
    let asked = Named::read(root)?;
    let saves = format!("Saves/{}/{stem}", platform.dir_name());
    Ok([".sav", ".srm"]
        .iter()
        .any(|end| asked.has(&format!("{saves}{end}"))))
}

/// Copies on the card the server's save that lost to the one here, and reads it back.
pub fn keep_theirs(root: &Path, platform: Platform, stem: &str, theirs: &[u8]) -> io::Result<()> {
    keep_theirs_of(root, &sav_name(platform, stem), theirs)
}

/// [`keep_theirs`] of the save at `path`.
pub(super) fn keep_theirs_of(root: &Path, path: &str, theirs: &[u8]) -> io::Result<()> {
    let _one = exclusive();
    store_newest(root, BACKUPS, path, theirs)?;
    let (all, _) = copies(root, BACKUPS, path);
    if !all
        .iter()
        .any(|c| std::fs::read(&c.path).is_ok_and(|sav| sav == theirs))
    {
        return Err(io::Error::other("no copy holds the same"));
    }
    purge(root, BACKUPS, path);
    Ok(())
}
