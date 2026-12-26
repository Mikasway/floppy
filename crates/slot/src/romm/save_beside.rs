//! The saves a core writes by itself, as it unloads: read, and replaced by the server's. A sync
//! carries no file right under `Saves/` and is not to, so its way of writing one is not used.

use std::io;
use std::path::Path;
use std::time::{Duration, Instant, UNIX_EPOCH};

use slot_store::{Core, FsWatch, Platform, StateRing};

use super::save_take::Mine;
use crate::backup_purge::purge;
use crate::persist::read_save_file;
use crate::save_backup::{exclusive, keep_and_check};
use crate::save_shelter::print;
use crate::sync::files::{mtime_of, BACKUPS};

/// More than a core takes to write its save and go.
const GONE_IN: Duration = Duration::from_secs(5);

/// The file `path`, `None` when it is not there or empty.
pub fn mine(root: &Path, path: &str) -> io::Result<Option<Mine>> {
    let file = root.join(path);
    let sav = match read_save_file(&file) {
        Ok(sav) if sav.is_empty() => return Ok(None),
        Ok(sav) => sav,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    Ok(Some(Mine {
        print: print(&sav),
        md5: slot_achievements::md5_hex(&sav),
        sav,
        at: std::fs::metadata(&file).map_or(0, |m| mtime_of(&m)),
        file: path.to_string(),
    }))
}

/// Waits for the core of the game just taken out to be gone: its save is only then on the card.
/// False when it stays, or a game was put in.
pub(super) fn core_gone(loaded: fn() -> bool, halted: &dyn Fn() -> bool) -> bool {
    let end = Instant::now() + GONE_IN;
    while loaded() {
        if halted() || Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    !halted()
}

/// Puts `theirs`, of the date `at`, in the place of `seen`, copied first. False when `halted` or
/// the save changed since: nothing is written then.
#[allow(clippy::too_many_arguments)]
pub fn take(
    root: &Path,
    path: &str,
    (platform, core, stem): (Platform, Core, &str),
    seen: Option<&Mine>,
    theirs: &[u8],
    at: u64,
    halted: &dyn Fn() -> bool,
) -> io::Result<bool> {
    let card = FsWatch::open(root)?;
    let _one = exclusive();
    if halted() {
        return Ok(false);
    }
    let now = mine(root, path)?;
    if now.as_ref().map(|m| m.print) != seen.map(|m| m.print) {
        return Ok(false);
    }
    if now.is_some() {
        keep_and_check(root, BACKUPS, path)?;
    }
    // Its states hold the save of their moment: resuming would put the old one back.
    let ring = StateRing::new(root, platform, core, stem);
    let aside = ring.set_resume_aside()?;
    let to = root.join(path);
    let written = to
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| slot_store::atomic_write(&to, theirs));
    if let Err(e) = written {
        if aside {
            if let Err(e) = ring.bring_resume_back() {
                eprintln!("slot: romm: {path}: its resume state stays aside: {e}");
            }
        }
        return Err(e);
    }
    // A date that does not hold leaves the save with the one it was written at.
    let at = UNIX_EPOCH.checked_add(Duration::from_secs(at));
    if let (Some(at), Ok(file)) = (at, std::fs::File::options().write(true).open(&to)) {
        let _ = file.set_modified(at);
    }
    purge(root, BACKUPS, path);
    card.written()?;
    Ok(true)
}
