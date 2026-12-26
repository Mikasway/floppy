//! Does what the player chose: the save in place stays, or the one of this console comes back.
//!
//! Coming back, what is in place is copied to `Backups/restore` first, and the choice is marked
//! as under way until all of it is there. A console turned off in the middle ends it at the next
//! start ([`finish`]): a folder is never left with files of both. Nor with one the save that comes
//! back did not have: it goes, copied too.

use std::io::{Error, ErrorKind, Result};
use std::path::Path;

use slot_store::{atomic_copy, Core, Platform, StateRing};

use super::{resume_path, save_stem, store, Aside, Choice};
use crate::backup_purge::purge;
use crate::save_backup::{copies, exclusive, keep_once, same_file, whole, RESTORE};
use crate::save_place::goes_back_to;
use crate::server::space::{space, Measure, RESERVE};
use crate::sync::files::retire_resumes;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// The save in place, of the other console. This console's stays in `Backups/sync`.
    InPlace,
    /// The save this console had, with its resume states.
    Mine,
}

/// Does what the player chose for `game` and takes its note away. Failed, the card is as it was
/// and the choice still waits.
pub fn settle(root: &Path, game: &str, pick: Pick) -> Result<()> {
    settle_in(root, game, pick, space)
}

fn settle_in(root: &Path, game: &str, pick: Pick, measure: Measure) -> Result<()> {
    let _one = exclusive();
    match pick {
        Pick::InPlace => store::forget(root, game),
        Pick::Mine => {
            let mut all = store::load(root).into_iter();
            let choice = all.find(|c| c.game == game).ok_or(ErrorKind::NotFound)?;
            put_mine(root, &choice, measure)
        }
    }
}

/// Ends what was under way when the console went off. Before any game and any sync.
pub fn finish(root: &Path) {
    let _one = exclusive();
    for choice in store::load(root).into_iter().filter(|c| c.back) {
        match put_mine(root, &choice, space) {
            Ok(()) => eprintln!("slot: save choice: {}: put back, at last", choice.game),
            // No copy to end it with, now or later.
            Err(e) if e.kind() == ErrorKind::NotFound => {
                eprintln!("slot: save choice: {}: a copy is gone: {e}", choice.game);
                super::retire(root, &choice.game);
            }
            Err(e) => eprintln!("slot: save choice: {}: still to end: {e}", choice.game),
        }
    }
}

/// A file about to be written.
struct Step {
    from: String,
    to: String,
}

pub(crate) fn put_mine(root: &Path, choice: &Choice, measure: Measure) -> Result<()> {
    let saves: Vec<Step> = choice.files.iter().map(|a| step(root, a)).collect();
    let mut need = 0;
    for step in &saves {
        need += size(root, &step.from)?.ok_or(ErrorKind::NotFound)?;
        need += size(root, &step.to)?.unwrap_or(0);
    }
    let mut resumes = Vec::new();
    for Aside { path, copy } in &choice.resumes {
        // Without it the game starts from its save.
        if let Some(size) = size(root, copy)? {
            need += size;
            resumes.push(Step {
                from: copy.clone(),
                to: path.clone(),
            });
        }
    }
    let game = choice.files.first().and_then(|a| whole::game_in(&a.path));
    let over = match &game {
        Some(game) => left_over(root, game, &saves)?,
        None => Vec::new(),
    };
    let there = resumes_there(root, &saves);
    for path in there.iter().chain(&over) {
        need += size(root, path)?.unwrap_or(0);
    }
    if measure(root)
        .without(RESERVE)
        .is_some_and(|free| free < need)
    {
        return Err(ErrorKind::StorageFull.into());
    }

    let mut undo = Undo::default();
    if let Some(game) = game.as_ref().filter(|_| !choice.back) {
        undo.whole = match whole::keep(root, whole::RESTORE, game, measure) {
            Err(e) if e.kind() == ErrorKind::FileTooLarge => None,
            kept => kept?,
        };
    }
    let one_by_one = saves.iter().map(|step| &step.to).chain(&over);
    for path in one_by_one.filter(|_| undo.whole.is_none()) {
        if size(root, path)?.is_some() {
            keep_once(root, RESTORE, path)?;
        }
    }
    for path in &there {
        keep_once(root, RESTORE, path)?;
        purge(root, RESTORE, path);
    }
    let before = mark(root, choice)?;
    if let Err(e) = write_all(root, choice, &saves, &resumes, &over, &mut undo) {
        let undone = undo.run(root);
        // Under way before this: what was undone is still not one save.
        if undone && !choice.back {
            if let Err(e) = store::save(root, &before) {
                eprintln!("slot: save choice: {}: still marked: {e}", choice.game);
            }
        }
        return Err(e);
    }
    for path in saves.iter().map(|step| &step.to).chain(&over) {
        purge(root, RESTORE, path);
    }
    if let Some(game) = &game {
        // What it knows nothing of may still be half of a sync that was cut.
        let known = |file: &whole::Entry| saves.iter().any(|s| whole::knows(&s.to, &s.from, file));
        if whole::files_of(root, game).is_ok_and(|all| all.iter().all(known)) {
            whole::put_whole(root, game);
        }
        whole::purge(root, game);
    }
    Ok(())
}

fn write_all(
    root: &Path,
    choice: &Choice,
    saves: &[Step],
    resumes: &[Step],
    over: &[String],
    undo: &mut Undo,
) -> Result<()> {
    let card = slot_store::FsWatch::open(root)?;
    // Some cores keep the save in their states: those of the other save go before it does.
    for step in saves {
        retire_resumes(root, &step.to, &mut undo.retired)?;
    }
    for step in saves.iter().chain(resumes) {
        let to = root.join(&step.to);
        let was_there = size(root, &step.to)?.is_some();
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        undo.written.push((step.to.clone(), was_there));
        atomic_copy(&root.join(&step.from), &to)?;
    }
    for path in over {
        undo.written.push((path.clone(), true));
        std::fs::remove_file(root.join(path))?;
    }
    card.written()?;
    for step in saves.iter().chain(resumes) {
        if !same_file(&root.join(&step.from), &root.join(&step.to))? {
            return Err(Error::other("not what was written"));
        }
    }
    // Last: marked and played on, the next start would put it back over what was played.
    store::forget(root, &choice.game)
}

#[derive(Default)]
struct Undo {
    /// Each with whether there was one, copied to `whole` or to `Backups/restore`.
    written: Vec<(String, bool)>,
    /// The copy of all the files of the game.
    whole: Option<String>,
    retired: Vec<StateRing>,
}

impl Undo {
    /// Whether all is as it was.
    fn run(self, root: &Path) -> bool {
        let mut whole = true;
        for (path, was_there) in self.written.iter().rev() {
            let back = match (was_there, &self.whole) {
                (true, Some(whole)) => atomic_copy(&root.join(whole).join(path), &root.join(path)),
                (true, None) => give_back(root, path),
                (false, _) => match std::fs::remove_file(root.join(path)) {
                    Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
                    _ => Ok(()),
                },
            };
            if let Err(e) = back {
                eprintln!("slot: save choice: {path}: not taken back: {e}");
                whole = false;
            }
        }
        for ring in self.retired {
            if let Err(e) = ring.bring_resume_back() {
                eprintln!("slot: save choice: a resume state stays aside: {e}");
                whole = false;
            }
        }
        whole
    }
}

/// Puts the copy just made of `path` back.
pub(crate) fn give_back(root: &Path, path: &str) -> Result<()> {
    let (all, _) = copies(root, RESTORE, path);
    let copy = all.into_iter().max_by_key(|c| c.at);
    let copy = copy.ok_or(ErrorKind::NotFound)?.path;
    let to = root.join(path);
    match same_file(&copy, &to) {
        Ok(true) => Ok(()),
        _ => atomic_copy(&copy, &to),
    }
}

/// Notes `choice` as under way, in the place of what waited for its game. The notes as they were.
fn mark(root: &Path, choice: &Choice) -> Result<Vec<Choice>> {
    let before = store::load(root);
    let mut all = before.clone();
    all.retain(|c| c.game != choice.game);
    all.push(Choice { back: true, ..choice.clone() });
    store::save(root, &all)?;
    Ok(before)
}

/// The files in place that the save coming back would have if they were of it ([`whole::knows`]).
/// A folder of a PSP game it has nothing of is another save, and stays.
fn left_over(root: &Path, game: &str, saves: &[Step]) -> Result<Vec<String>> {
    let over = whole::files_of(root, game)?.into_iter().filter(|file| {
        saves.iter().any(|s| whole::knows(&s.to, &s.from, file))
            && !saves.iter().any(|s| s.to.eq_ignore_ascii_case(&file.path))
    });
    Ok(over.map(|file| file.path).collect())
}

fn step(root: &Path, file: &Aside) -> Step {
    let to = match game_file(&file.path) {
        Some((platform, stem)) => goes_back_to(root, platform, stem, &file.path),
        None => file.path.clone(),
    };
    Step {
        from: file.copy.clone(),
        to,
    }
}

/// The console and the name of the game of a `.sav` or a `.srm`.
fn game_file(path: &str) -> Option<(Platform, &str)> {
    let ["Saves", system, file] = path.split('/').collect::<Vec<_>>()[..] else {
        return None;
    };
    let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == system)?;
    Some((platform, save_stem(file)?))
}

/// The resume states that go with the saves in place.
fn resumes_there(root: &Path, saves: &[Step]) -> Vec<String> {
    let mut out = Vec::new();
    for (platform, stem) in saves.iter().filter_map(|step| game_file(&step.to)) {
        for core in Core::ALL {
            if StateRing::new(root, platform, core, stem).has_resume() {
                out.push(resume_path(platform.dir_name(), core, stem));
            }
        }
    }
    out
}

/// `None` when there is no such file.
fn size(root: &Path, path: &str) -> Result<Option<u64>> {
    match std::fs::metadata(root.join(path)) {
        Ok(m) if m.is_file() => Ok(Some(m.len())),
        Ok(_) => Err(Error::other("not a file")),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::space::Space;

    #[test]
    fn a_full_card_changes_nothing() {
        const SAV: &str = "Saves/GBA/Emerald.sav";
        let d = tempfile::tempdir().unwrap();
        let copy = format!("{}/2026-12-25/{SAV}", crate::sync::files::BACKUPS);
        for (path, bytes) in [(SAV, b"theirs"), (copy.as_str(), b"mine..")] {
            let path = d.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        let choice = Choice {
            game: SAV.to_string(),
            from: "bbbb0002".to_string(),
            files: vec![Aside {
                path: SAV.to_string(),
                copy,
            }],
            ..Choice::default()
        };
        store::save(d.path(), std::slice::from_ref(&choice)).unwrap();
        fn full(_: &Path) -> Space {
            Space {
                total: 1 << 30,
                free: RESERVE + 11,
                largest: None,
            }
        }
        fn just_enough(_: &Path) -> Space {
            Space {
                total: 1 << 30,
                free: RESERVE + 12,
                largest: None,
            }
        }
        let e = settle_in(d.path(), SAV, Pick::Mine, full).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::StorageFull);
        assert_eq!(std::fs::read(d.path().join(SAV)).unwrap(), b"theirs");
        assert_eq!(store::load(d.path()), [choice]);
        assert!(!d.path().join(RESTORE).exists());
        settle_in(d.path(), SAV, Pick::Mine, just_enough).unwrap();
        assert_eq!(std::fs::read(d.path().join(SAV)).unwrap(), b"mine..");
        assert!(store::load(d.path()).is_empty());
    }
}
