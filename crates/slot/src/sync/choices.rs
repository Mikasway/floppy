//! The notes and the statuses of the games in a sync, what is hidden and what was played, once the
//! saves and the lists have passed.
//!
//! ```text
//! caller: CHOICES                         called: <sha> <mtime> <size> <path>... END
//!                                         (an older console: NO, and none of this is said)
//! caller: CHOICE GET <path>               called: DATA <size>\n<bytes>  or NONE
//! caller: CHOICE PUT <size> <mtime> <path>\n<bytes>    called: OK  or NO
//! caller: CHOICE DROP <path>              called: OK   (both forget what was agreed for it)
//! caller: CHOICE MORE                     called: as CHOICES, for what is hidden and was played
//!                                         (one that only knows of the first two: NO)
//! caller: CHOICE AGREED <sha> <path>      called: OK  or NO (it noted no such text: neither uses
//!                                         what it noted. Asked of what is hidden, before GET)
//! caller: CHOICE BASE                     called: OK   (both note what they agreed)
//! ```
//!
//! They have words of their own, and a base of their own (`Config/sync/<peer>/choices`): an older
//! console refuses a path it does not sync, which would stop the sync of its saves. An older one
//! that calls never asks for them.
//!
//! `Notes/<system>/<game>.txt` and `Config/status.txt` are merged as [`choice_merge`] says. One
//! that cannot be read, taken or held once merged is left as it is on both consoles, and stops
//! nothing. A text a sync does not keep whole is first copied to `Backups/sync`.
//!
//! So are `Config/visibility.txt` and `Config/played.txt`, once the console called has said it
//! knows of them: one that does not would end the sync on their names. In Kid Mode a console keeps
//! what it hides to itself, as when a bag is unpacked. Nothing is agreed of what was played: a time
//! only grows.
//!
//! What was agreed for one is forgotten before it changes, and noted again once both have it: a
//! link that drops in between leaves nothing agreed, and the next sync takes no line away.

use super::choice_merge;
use super::conf::BASES;
use super::files::{self, sha, Entry, Manifest, BACKUPS};
use super::session::{Failure, Outcome, Wire, LISTED_MAX};
use slot_store::{
    known_slot_state, read_slot_state, GameStatuses, KidMode, PlayLog, Visibility, LIST_MAX, NOTES_DIR,
    NOTES_MAX, VISIBILITY_FILE,
};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Error, ErrorKind, Result as Io, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const STATUS: &str = "Config/status.txt";
const PLAYED: &str = "Config/played.txt";
/// Lines of what is hidden, or was played: more than any library.
const LINES_MAX: usize = 100_000;
/// Files a sync brings the card up to, no further: another console may name any number.
const FILES_MAX: usize = 10_000;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Kind {
    Status,
    Notes,
    Hidden,
    Played,
}

impl Kind {
    /// Passed after `CHOICE MORE` only.
    fn is_more(self) -> bool {
        matches!(self, Kind::Hidden | Kind::Played)
    }
}

/// What `path` is, `None` for all that is not passed here. Asked of every path another console
/// names, before anything is done with it.
fn kind(path: &str) -> Option<Kind> {
    let clean =
        |p: &str| !p.is_empty() && !p.starts_with('.') && !p.contains(|c: char| c == '\\' || c.is_control());
    match path.split('/').collect::<Vec<_>>()[..] {
        _ if path == STATUS => Some(Kind::Status),
        _ if path == VISIBILITY_FILE => Some(Kind::Hidden),
        _ if path == PLAYED => Some(Kind::Played),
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
        Kind::Status | Kind::Hidden | Kind::Played => LIST_MAX,
        Kind::Notes => NOTES_MAX as u64,
    }
}

fn bounded(kind: Kind, text: String) -> Io<String> {
    let long = text.len() as u64 > max(kind) || kind.is_more() && text.lines().nth(LINES_MAX).is_some();
    match long {
        true => Err(Error::new(ErrorKind::InvalidData, "past its bound")),
        false => Ok(text),
    }
}

/// The text there, `None` when there is no file. An error when it cannot be read back whole.
fn text(root: &Path, path: &str) -> Io<Option<String>> {
    let kind = named(path)?;
    if kind == Kind::Hidden && kid_mode_on(root) {
        return Err(Error::new(ErrorKind::PermissionDenied, "Kid Mode is on"));
    }
    files::list_text(root, path)?.map(|text| bounded(kind, text)).transpose()
}

/// Settings that do not read may have had it on.
fn kid_mode_on(root: &Path) -> bool {
    match known_slot_state(root) {
        Some(state) => state.kid_mode != KidMode::Off,
        None => root.join("Config/slot.state").exists(),
    }
}

/// The notes and the statuses on the card, those that cannot be read included ([`Entry::unread`]).
fn scan(root: &Path) -> Manifest {
    let mut paths = vec![STATUS.to_string()];
    for system in inside(root, NOTES_DIR, true) {
        paths.extend(inside(root, &system, false));
    }
    entries(root, paths)
}

/// [`scan`], for what `CHOICE MORE` passes.
fn scan_more(root: &Path) -> Manifest {
    entries(root, vec![VISIBILITY_FILE.to_string(), PLAYED.to_string()])
}

fn entries(root: &Path, paths: Vec<String>) -> Manifest {
    let mut out = Manifest::new();
    for path in paths {
        if kind(&path).is_none() {
            continue;
        }
        let entry = match text(root, &path) {
            Ok(None) => continue,
            Ok(Some(text)) => Entry {
                sha: sha(text.as_bytes()),
                mtime: std::fs::metadata(root.join(&path)).map_or(0, |m| files::mtime_of(&m)),
                size: text.len() as u64,
            },
            Err(e) => Entry::not_read(&path, e),
        };
        out.insert(path, entry);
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
    let was = base(root, peer).join(path);
    match std::fs::remove_file(&was) {
        Ok(()) => {
            slot_store::sync_dir(&was);
            Ok(())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Forgets what is hidden as agreed with every console: a line that went without the player showing
/// its game again takes none away elsewhere.
pub fn forget_hidden(root: &Path) {
    let peers = std::fs::read_dir(root.join(BASES)).into_iter().flatten().flatten();
    for peer in peers.filter_map(|e| e.file_name().into_string().ok()) {
        if let Err(e) = forget(root, &peer, VISIBILITY_FILE) {
            eprintln!("slot: sync: {VISIBILITY_FILE}: what was agreed is not forgotten: {e}");
        }
    }
}

/// Notes that both have the text of sha `both`. One the player changed meanwhile is not what both
/// have, and one the card does not take is not noted either: the next sync keeps every line.
fn agree(root: &Path, peer: &str, path: &str, both: &str) -> Io<()> {
    if kind(path) == Some(Kind::Played) {
        return Ok(());
    }
    let base = base(root, peer);
    if matches!(text(&base, path), Ok(Some(was)) if sha(was.as_bytes()) == both) {
        return Ok(());
    }
    let noted = match text(root, path) {
        Ok(Some(text)) if sha(text.as_bytes()) == both => put(&base, path, &text),
        _ => return forget(root, peer, path),
    };
    noted.or_else(|e| {
        eprintln!("slot: sync: {path}: what was agreed is not noted: {e}");
        forget(root, peer, path)
    })
}

/// [`agree`] for all of them, in place of what was noted before.
fn note(root: &Path, peer: &str, agreed: &Agreed) -> Io<()> {
    for (path, both) in agreed {
        agree(root, peer, path, both)?;
    }
    let base = base(root, peer);
    let (had, more) = (scan(&base), scan_more(&base));
    for path in had.keys().chain(more.keys()).filter(|path| !agreed.contains_key(*path)) {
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
/// meanwhile is before or after, never written over. The file is then of `mtime`, when the player
/// last wrote it on either console. The text then, and whether it changed.
fn change(
    root: &Path,
    path: &str,
    mtime: u64,
    merge: impl FnOnce(Kind, Option<&str>) -> String,
) -> Io<(String, bool)> {
    let kind = named(path)?;
    // With no file yet, the last games played are what is known.
    let recents = match kind {
        Kind::Played => read_slot_state(root).recents,
        _ => Vec::new(),
    };
    let _one = crate::save_backup::exclusive();
    let _file = match kind {
        Kind::Status => GameStatuses::hold(),
        Kind::Notes => slot_store::hold_notes(),
        Kind::Hidden => Visibility::hold(),
        Kind::Played => PlayLog::hold(),
    };
    let had = text(root, path)?;
    let known = match kind {
        Kind::Played if had.is_none() => Some(PlayLog::read(root, &recents).text()),
        _ => had.clone(),
    };
    let now = bounded(kind, merge(kind, known.as_deref()))?;
    if had.as_ref() == Some(&now) {
        return Ok((now, false));
    }
    let loses = had.is_some_and(|had| !choice_merge::holds(&now, &had));
    if loses {
        files::keep_aside(root, path)?;
    }
    // What the player wrote since the lists were read is later than they say.
    let mtime = std::fs::metadata(root.join(path)).map_or(0, |m| files::mtime_of(&m)).max(mtime);
    put(root, path, &now)?;
    // Never later than now: a date of another console would win for ever.
    let at = UNIX_EPOCH.checked_add(Duration::from_secs(mtime));
    if let Some(at) = at.filter(|at| mtime > 0 && *at < SystemTime::now()) {
        if let Ok(file) = std::fs::File::options().write(true).open(root.join(path)) {
            let _ = file.set_modified(at);
        }
    }
    if loses {
        crate::backup_purge::purge(root, BACKUPS, path);
    }
    Ok((now, true))
}

fn merged(kind: Kind, base: Option<&str>, mine: Option<&str>, theirs: Option<&str>, newer: bool) -> String {
    match kind {
        Kind::Status => choice_merge::statuses(base, mine, theirs, newer),
        Kind::Notes => choice_merge::notes(base, mine, theirs),
        Kind::Hidden => choice_merge::hidden(base, mine, theirs),
        Kind::Played => choice_merge::played(mine, theirs),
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
    let mut agreed = Agreed::new();
    if !pass(wire, root, peer, "CHOICES", scan(root), &mut agreed, out)? {
        return Ok(());
    }
    pass(wire, root, peer, "CHOICE MORE", scan_more(root), &mut agreed, out)?;
    wire.say("CHOICE BASE")?;
    if wire.line()? != "OK" {
        return Err(Failure::Garbled);
    }
    note(root, peer, &agreed)?;
    Ok(())
}

/// Passes `mine` and what the console called lists when asked `ask`. False, and nothing passed,
/// when it does not know of it.
fn pass(
    wire: &mut Wire,
    root: &Path,
    peer: &str,
    ask: &str,
    mine: Manifest,
    agreed: &mut Agreed,
    out: &mut Outcome,
) -> Result<bool, Failure> {
    let more = ask != "CHOICES";
    wire.say(ask)?;
    let (mut comes, mut too_many) = (0, Vec::new());
    let mut theirs = Manifest::new();
    let mut listed = 0;
    loop {
        let line = wire.line()?;
        match line.as_str() {
            "NO" if listed == 0 => return Ok(false),
            "END" => break,
            _ => {}
        }
        listed += 1;
        if listed > LISTED_MAX {
            return Err(Failure::Garbled);
        }
        let (path, e) = files::parse_manifest_line(&line).ok_or(Failure::Garbled)?;
        // One a newer console passes and this one does not know, or not asked for.
        if kind(&path).is_none_or(|k| k.is_more() != more) {
            continue;
        }
        if !mine.contains_key(&path) && !theirs.contains_key(&path) {
            comes += 1;
            if mine.len() + comes > FILES_MAX {
                too_many.push(path);
                continue;
            }
        }
        theirs.insert(path, e);
    }
    let paths: BTreeSet<&String> = mine.keys().chain(theirs.keys()).collect();
    let not_read = |path: &str| {
        let long = |e: &Entry| kind(path).is_none_or(|k| e.size > max(k));
        let sides = [mine.get(path), theirs.get(path)];
        sides.into_iter().flatten().any(|e| e.unread() || long(e))
    };
    let (left, paths): (Vec<&String>, Vec<&String>) = paths.into_iter().partition(|p| not_read(p));
    // Before any other word: the sync may stop at any answer.
    for path in &too_many {
        drop_it(wire, root, peer, path, "too many files here")?;
    }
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
        let mut was = text(&base(root, peer), path).ok().flatten();
        // Asked before the text, that makes the other console forget it.
        if let (Some(Kind::Hidden), Some(noted)) = (kind(path), &was) {
            wire.say(&format!("CHOICE AGREED {} {path}", sha(noted.as_bytes())))?;
            if wire.line()? != "OK" {
                was = None;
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
        let last = t.map_or(0, |e| e.mtime).max(m.map_or(0, |e| e.mtime));
        let newer = t.map(|e| e.mtime) > m.map(|e| e.mtime);
        // From here on, until both have it.
        forget(root, peer, path)?;
        let done = change(root, path, last, |kind, mine| merged(kind, was.as_deref(), mine, there, newer));
        let (now, changed) = match done {
            Ok(done) => done,
            Err(e) => {
                drop_it(wire, root, peer, path, &e.to_string())?;
                continue;
            }
        };
        if changed {
            out.pulled += 1;
            out.lists |= !path.starts_with(NOTES_DIR);
        }
        let brings = match kind(path) {
            Some(Kind::Played) => choice_merge::played_more(&now, there),
            _ => there != Some(now.as_str()),
        };
        if brings {
            wire.say(&format!("CHOICE PUT {} {last} {path}", now.len()))?;
            wire.w.write_all(now.as_bytes())?;
            if wire.line()? != "OK" {
                drop_it(wire, root, peer, path, "not taken there")?;
                continue;
            }
            out.pushed += 1;
        }
        let both = sha(now.as_bytes());
        agree(root, peer, path, &both)?;
        agreed.insert(path.clone(), both);
    }
    Ok(true)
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
    let text = String::from_utf8(wire.bytes(size)?).ok();
    Ok(text.and_then(|text| bounded(kind(path)?, text).ok()))
}

// ------------------------------------------------------------------------------- called

/// The console called, for the time of a sync: what the caller last had from here, or sent.
#[derive(Default)]
pub(super) struct Called {
    agreed: Agreed,
    /// Files on the card, counted at the first one sent.
    files: Option<usize>,
}

impl Called {
    /// Answers `CHOICES`.
    pub(super) fn list(&mut self, wire: &mut Wire, root: &Path, peer: &str) -> Result<(), Failure> {
        self.agreed.clear();
        self.tell(wire, root, peer, scan(root))
    }

    fn tell(&mut self, wire: &mut Wire, root: &Path, peer: &str, mine: Manifest) -> Result<(), Failure> {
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
            "MORE" => self.tell(wire, root, peer, scan_more(root))?,
            "AGREED" => {
                let (both, path) = rest.split_once(' ').unwrap_or((rest, ""));
                let same = matches!(text(&base(root, peer), path), Ok(Some(was)) if sha(was.as_bytes()) == both);
                wire.say(if same { "OK" } else { "NO" })?;
            }
            "GET" => match text(root, rest) {
                Ok(Some(text)) => {
                    // It is about to change on one console.
                    forget(root, peer, rest)?;
                    wire.say(&format!("DATA {}", text.len()))?;
                    wire.w.write_all(text.as_bytes())?;
                    self.agreed.insert(rest.to_string(), sha(text.as_bytes()));
                }
                _ => wire.say("NONE")?,
            },
            "PUT" => {
                let mut w = rest.splitn(3, ' ');
                let (Some(size), Some(mtime), Some(path)) = (w.next(), w.next(), w.next()) else {
                    return Err(Failure::Garbled);
                };
                let size: u64 = size.parse().map_err(|_| Failure::Garbled)?;
                let mtime: u64 = mtime.parse().map_err(|_| Failure::Garbled)?;
                if kind(path).is_none_or(|k| size > max(k)) {
                    // What follows is not read: the session cannot go on.
                    wire.say("NO")?;
                    return Err(Failure::Garbled);
                }
                let bytes = wire.bytes(size)?;
                let given = self.agreed.remove(path);
                forget(root, peer, path)?;
                let files = self.files.get_or_insert_with(|| scan(root).len());
                if !root.join(path).exists() {
                    if *files >= FILES_MAX {
                        wire.say("NO")?;
                        return Ok(());
                    }
                    *files += 1;
                }
                let taken = String::from_utf8(bytes)
                    .map_err(Error::other)
                    .and_then(|text| bounded(named(path)?, text))
                    .and_then(|text| take(root, path, given.as_deref(), &text, mtime).map(|c| (text, c)));
                match taken {
                    Ok((text, changed)) => {
                        let both = sha(text.as_bytes());
                        agree(root, peer, path, &both)?;
                        self.agreed.insert(path.to_string(), both);
                        if changed {
                            out.pulled += 1;
                            out.lists |= !path.starts_with(NOTES_DIR);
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
fn take(root: &Path, path: &str, given: Option<&str>, theirs: &str, mtime: u64) -> Io<bool> {
    let as_given = |mine: &str| given == Some(sha(mine.as_bytes()).as_str());
    let done = change(root, path, mtime, |kind, mine| match mine {
        // No console lowers a time, whatever it says.
        Some(mine) if kind == Kind::Played || !as_given(mine) => merged(kind, None, Some(mine), Some(theirs), false),
        _ => theirs.to_string(),
    });
    done.map(|(_, changed)| changed)
}
