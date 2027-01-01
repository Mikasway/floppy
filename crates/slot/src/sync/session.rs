//! One sync between two consoles of the group, over TCP.
//!
//! ```text
//! caller: FLOPPY1 SYNC <id> <nonce>
//! called: OK <id> <nonce> <proof s>      (or BUSY: a game is running there)
//! caller: <proof c>
//! called: GO
//! caller: LIST                            called: <sha> <mtime> <size> <path>... END
//! caller: GET <path>                      called: DATA <size>\n<bytes>  or NONE
//! caller: PUT <mtime> <size> <path>\n<bytes>   called: OK  or NO
//! caller: DEL <path>                      called: OK  or NO
//! caller: FORGET <list>                   called: OK  or NO (not a list, or an older version)
//! caller: BASE [<list>...]                called: OK   (both note the last sync: the lists as
//!                                         they passed, less those left out, and the saves)
//! caller: CHOICES ...                     the notes, the statuses and the rest ([`super::choices`])
//! caller: BYE                             (the only end of a sync that is done)
//! ```
//!
//! In a LIST, a sha of 64 zeros names a list (favorites, finished) that is there and cannot be
//! read. Said of anything else, it ends the sync.
//!
//! The caller decides everything from both lists and what both held at the last sync: a file
//! changed on one side only goes to the other; changed on both, the newer wins and the older
//! is kept in Backups/sync. A save made of several files, PSP or port, is decided as one: all its
//! files that differ come from the same console. One only the other console has stays, and passes:
//! a sync never deletes a save. The console that lost its save notes it for the player to choose
//! ([`super::clash`]). A list one side cannot read is left out: nothing is written, pushed
//! or taken away, and both forget what was agreed for it, so that the next sync keeps every line
//! of both, however the list was mended. A game taken off it meanwhile may come back. FORGET says
//! so as soon as the list is left out, before any GET or PUT when the lists already tell: the sync
//! may stop before BASE. It names one of the two lists, and can only bring lines back.
//!
//! A save one side cannot read is never replaced. The caller stops before any GET or PUT when the
//! other console has it too, and goes on without it when it has not. The called one answers NO to
//! the PUT, which stops the sync there: what is sorted before has passed, and is not noted as
//! agreed. When it stops, no sync with that console ends until the save can be read.
//!
//! An achievement image one side cannot read is not replaced either, and stops nothing: the caller
//! goes on without it, the called one answers OK to the PUT and writes nothing. The next sync
//! keeps the newer of the two, whatever was agreed.
//!
//! What is said of lists holds between the two consoles of that sync. A third one still has what it
//! agreed, and may take a list mended by taking it away for a deleted one. So may any console when
//! no sync took place while the list could not be read. If the link drops before the caller has
//! read the LIST, or before FORGET arrives, the console not told keeps what was agreed.
//!
//! That takes two up-to-date consoles. With one of an older version:
//! - it calls, the list called for cannot be read: it asks for it, gets NONE and stops. No line is
//!   lost by that sync, but its saves no longer pass until the list is mended, and it keeps what
//!   was agreed. If it is the one calling once the list is mended, the lines missing from the
//!   mended list are lost on both.
//! - it is called and cannot read its own list: it does not say so, and the list still looks
//!   deleted. Lines can be lost on both.
//! - it is called by a console that cannot read its own: nothing is lost by that sync, but it
//!   answers NO to FORGET, ignores the names after BASE and notes its list as agreed. If it is the
//!   one calling once the list is mended, the lines missing from the mended list are lost on both.
//! - it is called and cannot read an achievement image: it answers NO to the PUT, which stops the
//!   sync, each time until the image can be read.

use super::choices;
use super::clash::Clashes;
use super::conf::SyncConf;
use super::files::{self, Kind, Manifest, Texts};
use super::proto::{self, Key, MAGIC};
use super::whole::{self, whole};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(15);
const LINE_MAX: usize = 1024;
/// Lines of a LIST. Not only saves: the achievement images of the whole library are listed too,
/// some fifty a game. Few enough to hold in memory.
pub const LISTED_MAX: usize = 500_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub peer: String,
    /// Files this console took from the other one.
    pub pulled: usize,
    /// Files it gave.
    pub pushed: usize,
    /// Files changed on both sides: the newer won, the older is in Backups/sync.
    pub conflicts: usize,
    /// A list of the shelf changed here, Favorites or what is hidden: it rereads them.
    pub lists: bool,
}

#[derive(Debug)]
pub enum Failure {
    Io(std::io::Error),
    /// The other console is not of the group, or not the one called.
    Stranger,
    /// A game is running there.
    Busy,
    /// A save cannot be read here, and the other console has it too.
    Unread,
    Garbled,
}

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        Failure::Io(e)
    }
}

pub(super) struct Wire {
    r: BufReader<TcpStream>,
    pub(super) w: TcpStream,
}

impl Wire {
    fn new(stream: TcpStream) -> std::io::Result<Wire> {
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let _ = stream.set_nodelay(true);
        Ok(Wire {
            w: stream.try_clone()?,
            r: BufReader::new(stream),
        })
    }

    pub(super) fn line(&mut self) -> Result<String, Failure> {
        let mut buf = Vec::new();
        let n = (&mut self.r)
            .take(LINE_MAX as u64)
            .read_until(b'\n', &mut buf)?;
        if n == 0 || buf.last() != Some(&b'\n') {
            return Err(Failure::Garbled);
        }
        buf.pop();
        String::from_utf8(buf).map_err(|_| Failure::Garbled)
    }

    pub(super) fn say(&mut self, line: &str) -> std::io::Result<()> {
        self.w.write_all(line.as_bytes())?;
        self.w.write_all(b"\n")
    }

    pub(super) fn bytes(&mut self, size: u64) -> Result<Vec<u8>, Failure> {
        if size > files::MAX_FILE {
            return Err(Failure::Garbled);
        }
        let mut out = vec![0u8; size as usize];
        self.r.read_exact(&mut out)?;
        Ok(out)
    }
}

fn group(conf: &SyncConf) -> Result<Key, Failure> {
    conf.group.ok_or(Failure::Stranger)
}

// ------------------------------------------------------------------------------- caller

/// Syncs with the console at the other end of `stream`, that must be `called`.
pub fn call(
    stream: TcpStream,
    root: &Path,
    conf: &SyncConf,
    called: &str,
) -> Result<Outcome, Failure> {
    let mut out = Outcome::default();
    call_into(stream, root, conf, called, &mut out).map(|()| out)
}

/// [`call`], that says in `out` what was done here even when the sync fails.
pub(super) fn call_into(
    stream: TcpStream,
    root: &Path,
    conf: &SyncConf,
    called: &str,
    out: &mut Outcome,
) -> Result<(), Failure> {
    let key = group(conf)?;
    let mut wire = Wire::new(stream)?;
    let mine = proto::random::<16>();
    wire.say(&format!("{MAGIC} SYNC {} {}", conf.id, proto::hex(&mine)))?;
    let answer = wire.line()?;
    if answer == "BUSY" {
        return Err(Failure::Busy);
    }
    let w: Vec<&str> = answer.split(' ').collect();
    let ["OK", peer, theirs, proof] = w.as_slice() else {
        return Err(Failure::Stranger);
    };
    if !proto::id_ok(peer) || *peer != called {
        return Err(Failure::Stranger);
    }
    let theirs: [u8; 16] = proto::unhex(theirs)
        .and_then(|b| b.try_into().ok())
        .ok_or(Failure::Garbled)?;
    let want = proto::proof(&key, "s", &mine, &theirs);
    if !proto::unhex(proof).is_some_and(|p| proto::same(&p, &want)) {
        return Err(Failure::Stranger);
    }
    wire.say(&proto::hex(&proto::proof(&key, "c", &mine, &theirs)))?;
    if wire.line()? != "GO" {
        return Err(Failure::Stranger);
    }
    let peer = peer.to_string();
    out.peer = peer.clone();

    wire.say("LIST")?;
    let mut theirs = Manifest::new();
    let mut listed = 0;
    loop {
        let line = wire.line()?;
        if line == "END" {
            break;
        }
        listed += 1;
        if listed > LISTED_MAX {
            return Err(Failure::Garbled);
        }
        let (path, e) = files::parse_manifest_line(&line).ok_or(Failure::Garbled)?;
        // Well formed but not synced here (a token an older console still lists): left out.
        if !files::allowed(&path) {
            eprintln!("slot: sync: left out a path this console does not sync");
            continue;
        }
        if e.unread() && files::kind(&path) != Kind::Lines {
            return Err(Failure::Garbled);
        }
        theirs.insert(path, e);
    }
    let mine = files::scan(root);
    let base = files::read_base(root, &peer);
    let mut clashes = Clashes::new(conf, &peer, &mine, &base);
    let mut paths: Vec<&String> = mine.keys().chain(theirs.keys()).collect();
    paths.sort();
    paths.dedup();
    let (not_read, paths): (Vec<&String>, Vec<&String>) = paths.into_iter().partition(|path| {
        let not_read = |e: &files::Entry| e.unread() || files::too_long(path, e.size);
        [mine.get(*path), theirs.get(*path)]
            .into_iter()
            .flatten()
            .any(not_read)
    });
    let (lists, saves): (Vec<&String>, Vec<&String>) = not_read
        .into_iter()
        .partition(|path| files::kind(path) == Kind::Lines);
    let mut left_out: Vec<&str> = Vec::new();
    // What both consoles have once a list has passed. The player may change it here right after.
    let mut agreed = Texts::new();
    // All of them here first: the sync may stop at any answer.
    for path in &lists {
        files::forget_lines(root, &peer, path)?;
    }
    // Before any GET or PUT: one refused stops the sync.
    for path in lists {
        left_out.push(path);
        leave_out(&mut wire, root, &peer, path, "a console cannot read it")?;
    }
    // One that cannot be read is not one that is gone: the other console's does not replace it.
    let skipped = |path: &str| saves.iter().any(|at| files::within(at, path));
    if theirs
        .keys()
        .any(|path| !files::cache(path) && skipped(path))
    {
        return Err(Failure::Unread);
    }
    // Less what is in a folder of images that cannot be read.
    let mut paths: Vec<&String> = paths.into_iter().filter(|path| !skipped(path)).collect();
    // An image may have been skipped by one console and noted as agreed by the other: the newer
    // wins, whatever was agreed.
    let agreed_sha = |path: &str| base.get(path).filter(|_| !files::cache(path));
    let saves_only = paths
        .iter()
        .map(|path| path.as_str())
        .filter(|path| files::kind(path) == Kind::Whole);
    let verdicts = whole::decide(saves_only, &mine, &theirs, agreed_sha);
    paths.sort_by_cached_key(|path| {
        let at = whole(path);
        let last = verdicts.get(at).is_some_and(|v| v.last == path.as_str());
        (at, last, path.as_str())
    });
    for path in paths {
        let b = agreed_sha(path);
        let (m, t) = (mine.get(path), theirs.get(path));
        let kind = files::kind(path);
        if let (Some(m), Some(t)) = (m, t) {
            // A list is compared as it is now, below.
            if m.sha == t.sha && kind != Kind::Lines {
                continue;
            }
        }
        match kind {
            Kind::Whole => {
                let Some(verdict) = verdicts.get(whole(path)) else {
                    continue;
                };
                let take = match (m, t) {
                    (Some(_), None) => false,
                    (None, Some(_)) => true,
                    (Some(_), Some(_)) => {
                        out.conflicts += usize::from(verdict.both);
                        verdict.theirs
                    }
                    (None, None) => continue,
                };
                if take {
                    let t = t.ok_or(Failure::Garbled)?;
                    let bytes = get(&mut wire, path)?.ok_or(Failure::Garbled)?;
                    if files::sha(&bytes) != t.sha {
                        return Err(Failure::Garbled);
                    }
                    files::put_synced(root, path, &bytes, t.mtime, &mut clashes)?;
                    out.pulled += 1;
                    out.lists |= !path.starts_with("Saves/");
                } else if let Some(m) = m {
                    let bytes = std::fs::read(root.join(path))?;
                    push(&mut wire, path, &bytes, m.mtime)?;
                    out.pushed += 1;
                }
            }
            Kind::Lines | Kind::Collection => {
                let base_text = b.and_then(|_| files::base_lines(root, &peer, path));
                if kind == Kind::Collection && b.is_some() {
                    // Deleted on one side and left alone on the other: it goes.
                    if m.is_none() && t.map(|e| &e.sha) == b {
                        del(&mut wire, path)?;
                        out.pushed += 1;
                        continue;
                    }
                    if t.is_none() && m.map(|e| &e.sha) == b {
                        files::delete(root, path)?;
                        out.pulled += 1;
                        out.lists = true;
                        continue;
                    }
                }
                if let (Some(here), Some(t)) = (files::list_text(root, path)?, t) {
                    if files::sha(here.as_bytes()) == t.sha {
                        agreed.insert(path.clone(), here);
                        continue;
                    }
                }
                let theirs_text = match t {
                    Some(_) => {
                        let bytes = get(&mut wire, path)?.ok_or(Failure::Garbled)?;
                        // An older console lists one that is not UTF-8.
                        let Ok(text) = String::from_utf8(bytes) else {
                            left_out.push(path);
                            leave_out(&mut wire, root, &peer, path, "not UTF-8 there")?;
                            continue;
                        };
                        Some(text)
                    }
                    None => None,
                };
                let (base, theirs) = (base_text.as_deref(), theirs_text.as_deref());
                let now = now_secs();
                let (merged, changed) = files::merge_into(root, path, base, theirs, now)?;
                if files::too_long(path, merged.len() as u64) {
                    left_out.push(path);
                    leave_out(&mut wire, root, &peer, path, "too long once merged")?;
                    continue;
                }
                if changed {
                    out.pulled += 1;
                    out.lists = true;
                }
                if theirs != Some(merged.as_str()) {
                    push(&mut wire, path, merged.as_bytes(), now)?;
                    out.pushed += 1;
                }
                agreed.insert(path.clone(), merged);
            }
        }
    }
    wire.say(&[&["BASE"][..], &left_out].concat().join(" "))?;
    if wire.line()? != "OK" {
        return Err(Failure::Garbled);
    }
    // It may read again by now: skipped all the same.
    left_out.extend(saves.iter().map(|save| save.as_str()));
    files::write_base(root, &peer, &left_out, &agreed)?;
    choices::call(&mut wire, root, &peer, out)?;
    let _ = wire.say("BYE");
    Ok(())
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Both consoles forget what was agreed for `list`, at once. An older one answers NO.
fn leave_out(
    wire: &mut Wire,
    root: &Path,
    peer: &str,
    list: &str,
    why: &str,
) -> Result<(), Failure> {
    eprintln!("slot: sync: {list}: left out, {why}");
    files::forget_lines(root, peer, list)?;
    wire.say(&format!("FORGET {list}"))?;
    wire.line()?;
    Ok(())
}

fn get(wire: &mut Wire, path: &str) -> Result<Option<Vec<u8>>, Failure> {
    wire.say(&format!("GET {path}"))?;
    let line = wire.line()?;
    if line == "NONE" {
        return Ok(None);
    }
    let size = line
        .strip_prefix("DATA ")
        .and_then(|s| s.parse().ok())
        .ok_or(Failure::Garbled)?;
    if files::too_long(path, size) {
        return Err(Failure::Garbled);
    }
    wire.bytes(size).map(Some)
}

fn push(wire: &mut Wire, path: &str, bytes: &[u8], mtime: u64) -> Result<(), Failure> {
    wire.say(&format!("PUT {mtime} {} {path}", bytes.len()))?;
    wire.w.write_all(bytes)?;
    match wire.line()?.as_str() {
        "OK" => Ok(()),
        _ => Err(Failure::Garbled),
    }
}

fn del(wire: &mut Wire, path: &str) -> Result<(), Failure> {
    wire.say(&format!("DEL {path}"))?;
    match wire.line()?.as_str() {
        "OK" => Ok(()),
        _ => Err(Failure::Garbled),
    }
}

// ------------------------------------------------------------------------------- called

fn bytes_of(root: &Path, path: &str) -> Option<Vec<u8>> {
    match files::kind(path) {
        Kind::Lines => files::list_text(root, path).ok()?.map(String::into_bytes),
        _ => std::fs::read(root.join(path)).ok(),
    }
}

/// Answers a console that called. `busy`: a game runs here, so nothing is touched.
pub fn answer(
    stream: TcpStream,
    root: &Path,
    conf: &SyncConf,
    busy: bool,
) -> Result<Outcome, Failure> {
    let mut out = Outcome::default();
    answer_into(stream, root, conf, busy, &mut out).map(|()| out)
}

/// [`answer`], that says in `out` what was done here even when the sync fails.
pub(super) fn answer_into(
    stream: TcpStream,
    root: &Path,
    conf: &SyncConf,
    busy: bool,
    out: &mut Outcome,
) -> Result<(), Failure> {
    let key = group(conf)?;
    let mut wire = Wire::new(stream)?;
    let first = wire.line()?;
    let w: Vec<&str> = first.split(' ').collect();
    let [magic, "SYNC", peer, theirs] = w.as_slice() else {
        return Err(Failure::Garbled);
    };
    if *magic != MAGIC || !proto::id_ok(peer) {
        return Err(Failure::Garbled);
    }
    if busy {
        let _ = wire.say("BUSY");
        return Err(Failure::Busy);
    }
    let theirs: [u8; 16] = proto::unhex(theirs)
        .and_then(|b| b.try_into().ok())
        .ok_or(Failure::Garbled)?;
    let mine = proto::random::<16>();
    let proof = proto::proof(&key, "s", &theirs, &mine);
    wire.say(&format!(
        "OK {} {} {}",
        conf.id,
        proto::hex(&mine),
        proto::hex(&proof)
    ))?;
    let want = proto::proof(&key, "c", &theirs, &mine);
    if !proto::unhex(&wire.line()?).is_some_and(|p| proto::same(&p, &want)) {
        return Err(Failure::Stranger);
    }
    wire.say("GO")?;
    out.peer = peer.to_string();
    let mut unread: Vec<String> = Vec::new();
    // The lists as the caller last had them from here, or sent them. It says no word of one that
    // is the same there.
    let mut agreed = Texts::new();
    let mut choices = choices::Called::default();
    let mut clashes = Clashes::new(conf, peer, &Manifest::new(), &Default::default());
    loop {
        // The link ending is no BYE: the caller gave up, and does not say so.
        let line = wire.line()?;
        let (verb, rest) = line.split_once(' ').unwrap_or((line.as_str(), ""));
        match verb {
            "LIST" => {
                let (mine, texts) = files::scan_with_lists(root);
                agreed = texts;
                clashes = Clashes::new(conf, peer, &mine, &files::read_base(root, peer));
                // Now, not at BASE: an older caller stops before it.
                unread = mine
                    .iter()
                    .filter(|(_, e)| e.unread())
                    .map(|(path, _)| path.clone())
                    .collect();
                for list in unread.iter().filter(|p| files::kind(p) == Kind::Lines) {
                    files::forget_lines(root, peer, list)?;
                }
                let text = files::manifest_text(&mine);
                wire.w.write_all(text.as_bytes())?;
                wire.say("END")?;
            }
            "GET" if files::allowed(rest) => match bytes_of(root, rest) {
                Some(bytes) if bytes.len() as u64 <= files::MAX_FILE => {
                    wire.say(&format!("DATA {}", bytes.len()))?;
                    wire.w.write_all(&bytes)?;
                    if files::kind(rest) == Kind::Lines {
                        let text = String::from_utf8(bytes).map_err(|_| Failure::Garbled)?;
                        agreed.insert(rest.to_string(), text);
                    }
                }
                _ => wire.say("NONE")?,
            },
            "PUT" => {
                let mut w = rest.splitn(3, ' ');
                let (Some(mtime), Some(size), Some(path)) = (w.next(), w.next(), w.next()) else {
                    return Err(Failure::Garbled);
                };
                let mtime: u64 = mtime.parse().map_err(|_| Failure::Garbled)?;
                let size: u64 = size.parse().map_err(|_| Failure::Garbled)?;
                if files::too_long(path, size) {
                    // What follows is not read: the session cannot go on.
                    wire.say("NO")?;
                    return Err(Failure::Garbled);
                }
                let bytes = wire.bytes(size)?;
                if files::retired(path) {
                    wire.say("OK")?;
                    continue;
                }
                // Not in the LIST it was given, and there all the same.
                if unread.iter().any(|at| files::within(at, path)) {
                    // Nothing is written. An image is no reason to stop the sync.
                    wire.say(if files::cache(path) { "OK" } else { "NO" })?;
                    continue;
                }
                let put = match files::kind(path) {
                    Kind::Lines => String::from_utf8(bytes)
                        .map_err(std::io::Error::other)
                        .and_then(|text| {
                            let given = agreed.get(path).map(String::as_str);
                            files::take_merged(root, path, given, &text, mtime)?;
                            agreed.insert(path.to_string(), text);
                            Ok(())
                        }),
                    _ => files::put_synced(root, path, &bytes, mtime, &mut clashes),
                };
                match put {
                    Ok(()) => {
                        out.pulled += 1;
                        out.lists |= !path.starts_with("Saves/");
                        wire.say("OK")?
                    }
                    Err(_) => wire.say("NO")?,
                }
            }
            "DEL" if files::retired(rest) => wire.say("OK")?,
            "DEL" => match files::delete(root, rest) {
                Ok(()) => {
                    out.pulled += 1;
                    out.lists = true;
                    wire.say("OK")?
                }
                Err(_) => wire.say("NO")?,
            },
            "FORGET" if files::kind(rest) == Kind::Lines => {
                files::forget_lines(root, peer, rest)?;
                agreed.remove(rest);
                wire.say("OK")?;
            }
            "BASE" => {
                let mut left_out: Vec<&str> = rest
                    .split(' ')
                    .filter(|path| files::kind(path) == Kind::Lines)
                    .collect();
                left_out.extend(unread.iter().map(String::as_str));
                files::write_base(root, peer, &left_out, &agreed)?;
                wire.say("OK")?;
            }
            "CHOICES" => choices.list(&mut wire, root, peer)?,
            "CHOICE" => choices.hear(&mut wire, root, peer, rest, out)?,
            "BYE" => return Ok(()),
            _ => wire.say("NO")?,
        }
    }
}
