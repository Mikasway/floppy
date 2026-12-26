//! Gives a copy of a game's save or state in `Backups` back to the game: the one path of the page
//! and of the console's own list. What it takes the place of is copied, and that copy read back,
//! first: this too can be undone. No copy is ever deleted from here but by [`purge`]'s rule.

pub mod folders;
pub mod list;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use slot_store::{atomic_copy, is_stamp, Cart, Core, FsWatch, StateRing};

use crate::backup_purge::purge;
use crate::link_save::BACKUPS as LINK;
use crate::save_backup::daily::PLAY;
use crate::save_backup::{
    copies_in, keep_and_check, same_file, BACKUPS, LOAD, RESTORE, WEB,
};
use crate::save_choice::forget_path;
use crate::save_choice::settle::give_back;
use crate::save_place::goes_back_to;
use crate::server::{keep_first, not_copied, on_card, COPY_MAX};
use crate::sync::files::{day, retire_resumes, BACKUPS as SYNC};

/// What a copy was made for: the folder it is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Web,
    Load,
    Link,
    Restore,
    Console,
    Sync,
    Play,
}

const ORIGINS: [(&str, Origin); 7] = [
    (WEB, Origin::Web),
    (LOAD, Origin::Load),
    (LINK, Origin::Link),
    (RESTORE, Origin::Restore),
    (BACKUPS, Origin::Console),
    (SYNC, Origin::Sync),
    (PLAY, Origin::Play),
];
const RESUME: &str = "resume";

#[derive(Clone, Debug)]
pub struct Kept {
    /// Its path in `Backups`. Only ever compared with what is asked for.
    pub id: String,
    pub(crate) file: PathBuf,
    pub origin: Origin,
    /// Where it goes back, from the root of the card.
    pub(crate) path: String,
    /// For a state, its core and its date or `resume`.
    pub(crate) state: Option<(Core, String)>,
    /// When it was made.
    pub time: u64,
    pub(crate) size: u64,
}

/// Every copy of the game's saves and states, and whether all of `Backups` was read.
pub(crate) fn found(root: &Path, cart: &Cart) -> (Vec<Kept>, bool) {
    let tag = cart.platform.dir_name();
    let mut out = Vec::new();
    let mut whole = true;
    for (under, origin) in ORIGINS {
        let mut add = |dir: String, state: Option<Core>| {
            let (all, read) = copies_in(root, under, Path::new(&dir));
            whole &= read;
            for (name, copy) in all {
                let state = match state {
                    None if is_save_of(&name, &cart.stem) => None,
                    Some(core) => match stamp_of(&name) {
                        Some(stamp) => Some((core, stamp)),
                        None => continue,
                    },
                    None => continue,
                };
                let Some((id, file)) = inside(root, &copy.path) else {
                    continue;
                };
                let Ok(meta) = fs::metadata(&file) else {
                    whole = false;
                    continue;
                };
                // The first of a day has no time in its name; its file does.
                let made = meta.modified().ok();
                let made = made.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
                let made = made.map(|d| d.as_secs()).filter(|s| day(*s) == copy.day);
                out.push(Kept {
                    id,
                    file,
                    origin,
                    path: format!("{dir}/{name}"),
                    state,
                    time: made.unwrap_or(copy.at),
                    size: meta.len(),
                });
            }
        };
        add(format!("Saves/{tag}"), None);
        for core in Core::ALL.into_iter().filter(|c| c.runs(cart.platform)) {
            let dir = format!("States/{tag}/{}/{}", core.as_str(), cart.stem);
            add(dir, Some(core));
        }
    }
    (out, whole)
}

/// The newest first.
pub(crate) fn newest_first(all: &mut [Kept]) {
    all.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.id.cmp(&a.id)));
}

fn is_save_of(name: &str, stem: &str) -> bool {
    let its = Path::new(name).file_stem();
    !name.starts_with('.')
        && its.is_some_and(|s| s.to_string_lossy().to_lowercase() == stem.to_lowercase())
}

fn stamp_of(name: &str) -> Option<String> {
    let stamp = name.strip_suffix(".state")?;
    (stamp == RESUME || is_stamp(stamp)).then(|| stamp.to_owned())
}

/// Its path in `Backups` and its file, none when a link leads it out of the card.
fn inside(root: &Path, file: &Path) -> Option<(String, PathBuf)> {
    let path = file.strip_prefix(root).ok()?;
    let names: Option<Vec<&str>> = path.iter().map(|n| n.to_str()).collect();
    let names = names?;
    let file = on_card(root, &names).ok()?;
    Some((names[1..].join("/"), file))
}

/// The file `copy` takes the place of, from the root of the card.
pub(crate) fn goes_to(root: &Path, cart: &Cart, copy: &Kept) -> String {
    match copy.state {
        Some(_) => copy.path.clone(),
        None => goes_back_to(root, cart.platform, &cart.stem, &copy.path),
    }
}

/// The room `copy` needs at `path`: the file, and the copies of all it replaces. An error when
/// one is too big to be copied.
pub(crate) fn room(root: &Path, cart: &Cart, copy: &Kept, path: &str) -> io::Result<u64> {
    // A save sets the game's resume states aside, a state takes the place of one file.
    let resumes = Core::ALL.into_iter().filter(|_| copy.state.is_none());
    let resumes = resumes.map(|core| resume_path(cart, core));
    let sizes: Vec<u64> = std::iter::once(path.to_owned())
        .chain(resumes)
        .filter_map(|p| fs::metadata(root.join(p)).ok())
        .map(|m| m.len())
        .chain([copy.size])
        .collect();
    if sizes.iter().any(|size| *size > COPY_MAX) {
        return Err(not_copied(io::ErrorKind::FileTooLarge.into()));
    }
    Ok(sizes.iter().sum())
}

/// Puts `copy` at `path`, whose file is `dest`. The cores whose resume state was set aside with
/// the save it went with. Failed, the card is as it was. For who holds
/// [`crate::save_backup::exclusive`].
pub(crate) fn put_back(
    root: &Path,
    cart: &Cart,
    copy: &Kept,
    path: &str,
    dest: &Path,
) -> io::Result<Vec<Core>> {
    put_back_by(root, cart, copy, path, dest, atomic_copy)
}

fn put_back_by(
    root: &Path,
    cart: &Cart,
    copy: &Kept,
    path: &str,
    dest: &Path,
    write: impl Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<Vec<Core>> {
    let there = match fs::symlink_metadata(dest) {
        Ok(_) => true,
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(not_copied(e)),
    };
    let kept = there && keep_first(root, RESTORE, &copy.file, path, keep_and_check)?;
    let mut cores = Vec::new();
    let mut retired: Vec<StateRing> = Vec::new();
    if copy.state.is_none() {
        cores = keep_resumes(root, cart).map_err(not_copied)?;
    }
    let set_aside = match copy.state {
        // Some cores keep the save in their states: one from before would undo this.
        None => retire_resumes(root, path, &mut retired),
        Some(_) => Ok(()),
    };
    let mut touched = false;
    let written = set_aside.and_then(|()| {
        if let Some(dir) = dest.parent() {
            fs::create_dir_all(dir)?;
        }
        let card = FsWatch::open(root)?;
        write(&copy.file, dest)?;
        touched = true;
        card.written()?;
        match same_file(&copy.file, dest)? {
            true => Ok(()),
            false => Err(io::Error::other("not what was written")),
        }
    });
    if let Err(e) = written {
        if touched {
            let undone = match (there, kept) {
                (_, true) => give_back(root, path),
                // It was empty, and has no copy.
                (true, false) => fs::File::create(dest).map(|_| ()),
                (false, false) => fs::remove_file(dest),
            };
            if let Err(e) = undone {
                eprintln!("slot: copies: {path}: not taken back: {e}");
            }
        }
        for ring in retired {
            if let Err(e) = ring.bring_resume_back() {
                eprintln!("slot: copies: {path}: its resume state stays aside: {e}");
            }
        }
        return Err(e);
    }
    if kept {
        purge(root, RESTORE, path);
    }
    if copy.state.is_none() {
        forget_path(root, path);
    }
    cores.retain(|core| !ring(root, cart, *core).has_resume());
    Ok(cores)
}

/// Copies the game's resume states. The cores that have one.
pub(crate) fn keep_resumes(root: &Path, cart: &Cart) -> io::Result<Vec<Core>> {
    let has = |c: &Core| c.runs(cart.platform) && ring(root, cart, *c).has_resume();
    let cores: Vec<Core> = Core::ALL.into_iter().filter(has).collect();
    for core in &cores {
        let path = resume_path(cart, *core);
        keep_and_check(root, RESTORE, &path)?;
        purge(root, RESTORE, &path);
    }
    Ok(cores)
}

fn resume_path(cart: &Cart, core: Core) -> String {
    let tag = cart.platform.dir_name();
    format!(
        "States/{tag}/{}/{}/{RESUME}.state",
        core.as_str(),
        cart.stem
    )
}

pub(crate) fn ring(root: &Path, cart: &Cart, core: Core) -> StateRing {
    StateRing::new(root, cart.platform, core, &cart.stem)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAV: &str = "Saves/GBA/Alpha.sav";
    const RESUMED: &str = "States/GBA/mgba/Alpha/resume.state";

    fn put(root: &Path, path: &str, bytes: &[u8]) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn card() -> (tempfile::TempDir, Cart, Kept) {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Games/GBA/Alpha.gba", b"rom");
        put(d.path(), &format!("{WEB}/2026-01-02/{SAV}"), b"before");
        let cart = slot_store::scan(d.path()).unwrap().remove(0);
        let copy = found(d.path(), &cart).0.remove(0);
        (d, cart, copy)
    }

    /// The write goes through and the card holds something else: only reading it back tells.
    #[test]
    fn a_save_that_does_not_read_back_the_same_is_taken_back() {
        let garbled = |_: &Path, to: &Path| fs::write(to, b"garble");
        for (old, resume) in [(Some(&b"played"[..]), true), (Some(b""), false), (None, false)] {
            let (d, cart, copy) = card();
            let sav = d.path().join(SAV);
            if let Some(old) = old {
                put(d.path(), SAV, old);
            }
            if resume {
                put(d.path(), RESUMED, b"moment");
            }
            put_back_by(d.path(), &cart, &copy, SAV, &sav, garbled).unwrap_err();
            assert_eq!(fs::read(&sav).ok().as_deref(), old);
            assert_eq!(d.path().join(RESUMED).exists(), resume);
            assert_eq!(fs::read(&copy.file).unwrap(), b"before");
        }
    }

    /// The card says it wrote what it did not.
    #[test]
    fn a_write_that_did_nothing_is_no_success() {
        let (d, cart, copy) = card();
        put(d.path(), SAV, b"played");
        let sav = d.path().join(SAV);
        put_back_by(d.path(), &cart, &copy, SAV, &sav, |_, _| Ok(())).unwrap_err();
        assert_eq!(fs::read(sav).unwrap(), b"played");
    }
}
