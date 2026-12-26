//! The saves this console loses in a sync: replaced though they changed here since the last one.
//! Each is noted ([`crate::save_choice`]) once its copies are made and before it is replaced.
//!
//! Both consoles tell it alone, from what the last sync agreed. Nothing more passes between them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use slot_store::{Core, Platform, StateRing};

use super::conf::SyncConf;
use super::files::{keep_aside, Manifest, BACKUPS};
use super::whole::whole;
use crate::backup_purge::purge;
use crate::save_backup::{same_file, whole as folders};
use crate::save_choice::{game_of, resume_path, save_stem, store, Aside, Choice};

struct Held {
    mtime: u64,
    /// Since the last sync.
    changed: bool,
}

/// For one sync, from what this console held when it began.
#[derive(Default)]
pub struct Clashes {
    from: String,
    from_name: String,
    held: BTreeMap<String, Held>,
    /// The first copy made of each file by this sync: what was here before it.
    copied: BTreeMap<String, String>,
    noted: BTreeSet<String>,
    /// The games of several files this sync copied whole.
    whole: BTreeSet<String>,
}

impl Clashes {
    pub fn new(
        conf: &SyncConf,
        peer: &str,
        mine: &Manifest,
        base: &BTreeMap<String, String>,
    ) -> Clashes {
        let known = conf.peers.iter().find(|p| p.id == peer);
        let held = mine
            .iter()
            .filter(|(path, e)| !e.unread() && game_of(path).is_some())
            .map(|(path, e)| {
                let held = Held {
                    mtime: e.mtime,
                    changed: base.get(path) != Some(&e.sha),
                };
                (path.clone(), held)
            })
            .collect();
        Clashes {
            from: peer.to_string(),
            from_name: known.map(|p| p.name.clone()).unwrap_or_default(),
            held,
            ..Clashes::default()
        }
    }

    /// Copies the whole save the file `path` is of before its first file comes, when it is made of
    /// several. Failed, nothing may be replaced. For who holds [`crate::save_backup::exclusive`].
    pub(super) fn before_folder(&mut self, root: &Path, path: &str) -> std::io::Result<()> {
        let Some(game) = folders::game_in(path).filter(|game| !self.whole.contains(game)) else {
            return Ok(());
        };
        folders::begin(root, folders::SYNC, &self.from, &game)?;
        self.whole.insert(game);
        Ok(())
    }

    /// Copies the save at `path`, that is about to be replaced, and notes it if it is lost here.
    /// For who holds [`crate::save_backup::exclusive`]. Failed, nothing may be replaced.
    pub(super) fn before_put(&mut self, root: &Path, path: &str) -> std::io::Result<()> {
        let Some(game) = game_of(path) else {
            return keep_aside(root, path).map(|_| ());
        };
        self.copy(root, path)?;
        // One that was not there when the sync began is not one it agreed.
        let changed = self.held.get(path).is_none_or(|held| held.changed);
        let at = whole(path);
        if !changed || self.noted.contains(at) || !is_read(root, path) {
            return Ok(());
        }
        let resumes = copy_resumes(root, path)?;
        // Whole: what is not replaced may change before the player chooses.
        let mut files: BTreeSet<String> = [path.to_string()].into();
        files.extend(self.held.keys().filter(|p| whole(p) == at).cloned());
        for file in &files {
            if self.copy(root, file)? && file != path {
                purge(root, BACKUPS, file);
            }
        }
        let aside = |path: &String| {
            let copy = self.copied.get(path)?.clone();
            let path = path.clone();
            Some(Aside { path, copy })
        };
        let choice = Choice {
            game,
            from: self.from.clone(),
            from_name: self.from_name.clone(),
            mine_time: files
                .iter()
                .filter_map(|f| self.held.get(f))
                .map(|held| held.mtime)
                .max()
                .unwrap_or(0),
            files: files.iter().filter_map(aside).collect(),
            resumes,
            back: false,
        };
        // Not noted, it is not asked about, and the copies are there all the same.
        if let Err(e) = note(root, at, choice) {
            eprintln!("slot: sync: {path}: replaced, not noted: {e}");
        }
        self.noted.insert(at.to_string());
        Ok(())
    }

    /// Whether it had to be: not one this sync copied, nor one gone since it began.
    fn copy(&mut self, root: &Path, path: &str) -> std::io::Result<bool> {
        if let Some(copy) = self.copied.get(path) {
            if same_file(&root.join(path), &root.join(copy)).unwrap_or(false) {
                return Ok(false);
            }
        }
        let Some(copy) = keep_aside(root, path)? else {
            return Ok(false);
        };
        self.copied
            .entry(path.to_string())
            .or_insert(from_root(root, &copy)?);
        Ok(true)
    }
}

/// Adds `new` to the notes. A save already waiting stays the one that is: it is the last the
/// player left on this console.
fn note(root: &Path, at: &str, new: Choice) -> std::io::Result<()> {
    let mut all = store::load(root);
    match all.iter_mut().find(|c| c.game == new.game) {
        Some(there) => {
            there.from = new.from;
            there.from_name = new.from_name;
            if !there.files.iter().any(|a| whole(&a.path) == at) {
                there.mine_time = there.mine_time.max(new.mine_time);
                there.files.extend(new.files);
            }
        }
        None => all.push(new),
    }
    store::save(root, &all)
}

/// A `.srm` beside a `.sav` is not the save the game reads.
fn is_read(root: &Path, path: &str) -> bool {
    path.strip_suffix(".srm").is_none_or(|stem| {
        !std::fs::metadata(root.join(format!("{stem}.sav"))).is_ok_and(|m| m.len() > 0)
    })
}

/// Copies the resume states of the game of a `.sav` or a `.srm`: only one is kept aside, and the
/// next takes its place.
fn copy_resumes(root: &Path, path: &str) -> std::io::Result<Vec<Aside>> {
    let ["Saves", system, file] = path.split('/').collect::<Vec<_>>()[..] else {
        return Ok(Vec::new());
    };
    let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == system);
    let (Some(platform), Some(stem)) = (platform, save_stem(file)) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for core in Core::ALL {
        if !StateRing::new(root, platform, core, stem).has_resume() {
            continue;
        }
        let path = resume_path(system, core, stem);
        if let Some(copy) = keep_aside(root, &path)? {
            let copy = from_root(root, &copy)?;
            purge(root, BACKUPS, &path);
            out.push(Aside { path, copy });
        }
    }
    Ok(out)
}

fn from_root(root: &Path, file: &Path) -> std::io::Result<String> {
    crate::save_backup::from_root(root, file)
        .ok_or_else(|| std::io::Error::other("a copy out of the card"))
}
