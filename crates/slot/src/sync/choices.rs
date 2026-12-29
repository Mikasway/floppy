//! The notes and the statuses of the games in a sync, once the saves and the lists have passed.
//!
//! ```text
//! caller: CHOICES                         called: <sha> <mtime> <size> <path>... END
//!                                         (an older console: NO, and none of this is said)
//! caller: CHOICE GET <path>               called: DATA <size>\n<bytes>  or NONE
//! caller: CHOICE PUT <size> <path>\n<bytes>    called: OK  or NO
//! caller: CHOICE DROP <path>              called: OK   (both forget what was agreed for it)
//! caller: CHOICE BASE                     called: OK   (both note what they agreed)
//! ```
//!
//! They have words of their own, and a base of their own (`Config/sync/<peer>/choices`): an older
//! console refuses a path it does not sync, which would stop the sync of its saves. An older one
//! that calls never asks for them.
//!
//! `Notes/<system>/<game>.txt` and `Config/status.txt` are merged as [`choice_merge`] says. One
//! that cannot be read, taken or held once merged is left as it is on both consoles, and stops
//! nothing. Lines a sync takes away are first copied to `Backups/sync`.

use super::choice_merge;
use super::files::{self, sha, Entry, Manifest, BACKUPS};
use super::session::{Failure, Outcome, Wire, LISTED_MAX};
use slot_store::{GameStatuses, LIST_MAX, NOTES_DIR, NOTES_MAX};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Error, ErrorKind, Result as Io, Write};
use std::path::{Path, PathBuf};

const STATUS: &str = "Config/status.txt";

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Kind {
    Status,
    Notes,
}

/// What `path` is, `None` for all that is not passed here. Asked of every path another console
/// names, before anything is done with it.
fn kind(path: &str) -> Option<Kind> {
    let clean =
        |p: &str| !p.is_empty() && !p.starts_with('.') && !p.contains(|c: char| c == '\\' || c.is_control());
    match path.split('/').collect::<Vec<_>>()[..] {
        _ if path == STATUS => Some(Kind::Status),
        [NOTES_DIR, system, file] if path.len() <= 400 && clean(system) && clean(file) => file
            .to_ascii_lowercase()
            .ends_with(".txt")
            .then_some(Kind::Notes),
        _ => None,
    }
}

fn named(path: &str) -> Io<Kind> {
    kind(path).ok_or_else(|| Error::new(ErrorKind::InvalidInput, "path refused"))
}

fn max(kind: Kind) -> u64 {
    match kind {
        Kind::Status => LIST_MAX,
        Kind::Notes => NOTES_MAX as u64,
    }
}

fn bounded(kind: Kind, text: String) -> Io<String> {
    match text.len() as u64 > max(kind) {
        true => Err(Error::new(ErrorKind::InvalidData, "past its bound")),
        false => Ok(text),
    }
}

/// The text there, `None` when there is no file. An error when it cannot be read back whole.
fn text(root: &Path, path: &str) -> Io<Option<String>> {
    let kind = named(path)?;
    files::list_text(root, path)?.map(|text| bounded(kind, text)).transpose()
}

/// All of them on the card, those that cannot be read included ([`Entry::unread`]).
fn scan(root: &Path) -> Manifest {
    let mut out = Manifest::new();
    let mut add = |path: String| {
        if kind(&path).is_none() {
            return;
        }
        let entry = match text(root, &path) {
            Ok(None) => return,
            Ok(Some(text)) => Entry {
                sha: sha(text.as_bytes()),
                mtime: std::fs::metadata(root.join(&path)).map_or(0, |m| files::mtime_of(&m)),
                size: text.len() as u64,
            },
            Err(e) => Entry::not_read(&path, e),
        };
        out.insert(path, entry);
    };
    add(STATUS.to_string());
    for system in inside(root, NOTES_DIR, true) {
        inside(root, &system, false).into_iter().for_each(&mut add);
    }
    out
}

/// What is in the folder `dir`, links left out; only its folders when `dirs`.
fn inside(root: &Path, dir: &str, dirs: bool) -> Vec<String> {
    let all = std::fs::read_dir(root.join(dir)).and_then(Iterator::collect::<Io<Vec<_>>>);
    let all = all.unwrap_or_else(|e| {
        if e.kind() != ErrorKind::NotFound {
            eprintln!("slot: sync: {dir}: not read, left out: {e}");
        }
        Vec::new()
    });
    let wanted = |e: &std::fs::DirEntry| {
        e.file_type().is_ok_and(|t| !t.is_symlink() && (t.is_dir() || !dirs))
    };
    all.iter()
        .filter(|e| wanted(e))
        .filter_map(|e| Some(format!("{dir}/{}", e.file_name().to_str()?)))
        .collect()
}

// ------------------------------------------------------------------ what was agreed, per peer

/// The path to the sha both consoles have.
type Agreed = BTreeMap<String, String>;

fn base(root: &Path, peer: &str) -> PathBuf {
    files::base_dir(root, peer).join("choices")
}

fn forget(root: &Path, peer: &str, path: &str) -> Io<()> {
    named(path)?;
    match std::fs::remove_file(base(root, peer).join(path)) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Notes what both have, in place of what was noted before. One the player changed meanwhile is
/// not what both have: nothing is noted, and the next sync keeps every line.
fn note(root: &Path, peer: &str, agreed: &Agreed) -> Io<()> {
    let base = base(root, peer);
    let had = scan(&base);
    let mut stays = BTreeSet::new();
    for (path, both) in agreed {
        if had.get(path).is_some_and(|e| e.sha == *both) {
            stays.insert(path);
            continue;
        }
        let Some(text) = text(root, path).ok().flatten() else {
            continue;
        };
        if sha(text.as_bytes()) == *both {
            put(&base, path, &text)?;
            stays.insert(path);
        }
    }
    for path in had.keys().filter(|path| !stays.contains(path)) {
        forget(root, peer, path)?;
    }
    Ok(())
}

// ------------------------------------------------------------------------------ writing

fn put(root: &Path, path: &str, text: &str) -> Io<()> {
    named(path)?;
    let to = root.join(path);
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    slot_store::atomic_write(&to, text.as_bytes())
}

/// Reads the file and writes what `merge` makes of it in one hold: what the player writes
/// meanwhile is before or after, never written over. The text then, and whether it changed.
fn change(
    root: &Path,
    path: &str,
    merge: impl FnOnce(Kind, Option<&str>) -> String,
) -> Io<(String, bool)> {
    let kind = named(path)?;
    let _one = crate::save_backup::exclusive();
    let _file = match kind {
        Kind::Status => GameStatuses::hold(),
        Kind::Notes => slot_store::hold_notes(),
    };
    let had = text(root, path)?;
    let now = bounded(kind, merge(kind, had.as_deref()))?;
    if had.as_ref() == Some(&now) {
        return Ok((now, false));
    }
    let stays: BTreeSet<&str> = now.lines().map(str::trim).collect();
    let goes = |l: &str| !l.trim().is_empty() && !stays.contains(l.trim());
    let loses = had.is_some_and(|had| had.trim_start_matches('\u{feff}').lines().any(goes));
    if loses {
        files::keep_aside(root, path)?;
    }
    put(root, path, &now)?;
    if loses {
        crate::backup_purge::purge(root, BACKUPS, path);
    }
    Ok((now, true))
}

fn merged(kind: Kind, base: Option<&str>, mine: Option<&str>, theirs: Option<&str>, newer: bool) -> String {
    match kind {
        Kind::Status => choice_merge::statuses(base, mine, theirs, newer),
        Kind::Notes => choice_merge::notes(base, mine, theirs),
    }
}

// ------------------------------------------------------------------------------- caller

/// Passes them with the console called, when it knows of them.
pub(super) fn call(
    wire: &mut Wire,
    root: &Path,
    peer: &str,
    out: &mut Outcome,
) -> Result<(), Failure> {
    wire.say("CHOICES")?;
    let mut theirs = Manifest::new();
    let mut listed = 0;
    loop {
        let line = wire.line()?;
        match line.as_str() {
            "NO" if listed == 0 => return Ok(()),
            "END" => break,
            _ => {}
        }
        listed += 1;
        if listed > LISTED_MAX {
            return Err(Failure::Garbled);
        }
        let (path, e) = files::parse_manifest_line(&line).ok_or(Failure::Garbled)?;
        // One a newer console passes and this one does not know.
        if kind(&path).is_some() {
            theirs.insert(path, e);
        }
    }
    let mine = scan(root);
    let mut agreed = Agreed::new();
    let paths: BTreeSet<&String> = mine.keys().chain(theirs.keys()).collect();
    let not_read = |path: &str| {
        let long = |e: &Entry| kind(path).is_none_or(|k| e.size > max(k));
        let sides = [mine.get(path), theirs.get(path)];
        sides.into_iter().flatten().any(|e| e.unread() || long(e))
    };
    let (left, paths): (Vec<&String>, Vec<&String>) = paths.into_iter().partition(|p| not_read(p));
    // Before any other word: the sync may stop at any answer.
    for path in left {
        drop_it(wire, root, peer, path, "a console cannot read it")?;
    }
    for path in paths {
        let (m, t) = (mine.get(path), theirs.get(path));
        if let (Some(m), Some(t)) = (m, t) {
            if m.sha == t.sha {
                agreed.insert(path.clone(), m.sha.clone());
                continue;
            }
        }
        let there = match t {
            Some(_) => match get(wire, path)? {
                Some(text) => Some(text),
                None => {
                    drop_it(wire, root, peer, path, "not read there")?;
                    continue;
                }
            },
            None => None,
        };
        let there = there.as_deref();
        let was = text(&base(root, peer), path).ok().flatten();
        let newer = t.map(|e| e.mtime) > m.map(|e| e.mtime);
        let done = change(root, path, |kind, mine| merged(kind, was.as_deref(), mine, there, newer));
        let (now, changed) = match done {
            Ok(done) => done,
            Err(e) => {
                drop_it(wire, root, peer, path, &e.to_string())?;
                continue;
            }
        };
        if changed {
            out.pulled += 1;
            out.lists |= path == STATUS;
        }
        if there != Some(now.as_str()) {
            wire.say(&format!("CHOICE PUT {} {path}", now.len()))?;
            wire.w.write_all(now.as_bytes())?;
            if wire.line()? != "OK" {
                drop_it(wire, root, peer, path, "not taken there")?;
                continue;
            }
            out.pushed += 1;
        }
        agreed.insert(path.clone(), sha(now.as_bytes()));
    }
    wire.say("CHOICE BASE")?;
    if wire.line()? != "OK" {
        return Err(Failure::Garbled);
    }
    note(root, peer, &agreed)?;
    Ok(())
}

/// Both consoles keep theirs, and forget what was agreed: the next sync keeps every line.
fn drop_it(wire: &mut Wire, root: &Path, peer: &str, path: &str, why: &str) -> Result<(), Failure> {
    eprintln!("slot: sync: {path}: left out, {why}");
    forget(root, peer, path)?;
    wire.say(&format!("CHOICE DROP {path}"))?;
    wire.line().map(|_| ())
}

fn get(wire: &mut Wire, path: &str) -> Result<Option<String>, Failure> {
    wire.say(&format!("CHOICE GET {path}"))?;
    let line = wire.line()?;
    if line == "NONE" {
        return Ok(None);
    }
    let size: u64 = line
        .strip_prefix("DATA ")
        .and_then(|s| s.parse().ok())
        .ok_or(Failure::Garbled)?;
    if kind(path).is_none_or(|k| size > max(k)) {
        return Err(Failure::Garbled);
    }
    Ok(String::from_utf8(wire.bytes(size)?).ok())
}

// ------------------------------------------------------------------------------- called

/// The console called, for the time of a sync: what the caller last had from here, or sent.
#[derive(Default)]
pub(super) struct Called {
    agreed: Agreed,
}

impl Called {
    /// Answers `CHOICES`.
    pub(super) fn list(&mut self, wire: &mut Wire, root: &Path, peer: &str) -> Result<(), Failure> {
        let mine = scan(root);
        self.agreed.clear();
        let mut said = String::new();
        for (path, e) in &mine {
            said.push_str(&format!("{} {} {} {path}\n", e.sha, e.mtime, e.size));
            match e.unread() {
                true => forget(root, peer, path)?,
                false => drop(self.agreed.insert(path.clone(), e.sha.clone())),
            }
        }
        wire.w.write_all(said.as_bytes())?;
        Ok(wire.say("END")?)
    }

    /// Answers `CHOICE <rest>`.
    pub(super) fn hear(
        &mut self,
        wire: &mut Wire,
        root: &Path,
        peer: &str,
        rest: &str,
        out: &mut Outcome,
    ) -> Result<(), Failure> {
        let (verb, rest) = rest.split_once(' ').unwrap_or((rest, ""));
        match verb {
            "GET" => match text(root, rest) {
                Ok(Some(text)) => {
                    wire.say(&format!("DATA {}", text.len()))?;
                    wire.w.write_all(text.as_bytes())?;
                    self.agreed.insert(rest.to_string(), sha(text.as_bytes()));
                }
                _ => wire.say("NONE")?,
            },
            "PUT" => {
                let (size, path) = rest.split_once(' ').ok_or(Failure::Garbled)?;
                let size: u64 = size.parse().map_err(|_| Failure::Garbled)?;
                if kind(path).is_none_or(|k| size > max(k)) {
                    // What follows is not read: the session cannot go on.
                    wire.say("NO")?;
                    return Err(Failure::Garbled);
                }
                let bytes = wire.bytes(size)?;
                let given = self.agreed.remove(path);
                let taken = String::from_utf8(bytes)
                    .map_err(Error::other)
                    .and_then(|text| take(root, path, given.as_deref(), &text).map(|c| (text, c)));
                match taken {
                    Ok((text, changed)) => {
                        self.agreed.insert(path.to_string(), sha(text.as_bytes()));
                        if changed {
                            out.pulled += 1;
                            out.lists |= path == STATUS;
                        }
                        wire.say("OK")?;
                    }
                    Err(e) => {
                        eprintln!("slot: sync: {path}: not taken: {e}");
                        wire.say("NO")?;
                    }
                }
            }
            "DROP" if kind(rest).is_some() => {
                self.agreed.remove(rest);
                forget(root, peer, rest)?;
                wire.say("OK")?;
            }
            "BASE" => {
                note(root, peer, &self.agreed)?;
                wire.say("OK")?;
            }
            _ => wire.say("NO")?,
        }
        Ok(())
    }
}

/// Takes what the caller merged from the text it was `given`. What the player changed here since
/// then stays, for the next sync to tell.
fn take(root: &Path, path: &str, given: Option<&str>, theirs: &str) -> Io<bool> {
    let done = change(root, path, |kind, mine| match mine {
        Some(mine) if given != Some(sha(mine.as_bytes()).as_str()) => {
            merged(kind, None, Some(mine), Some(theirs), false)
        }
        _ => theirs.to_string(),
    });
    done.map(|(_, changed)| changed)
}
