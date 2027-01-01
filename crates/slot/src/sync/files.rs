//! What is synced, how each console lists it, and what was agreed at the last sync.
//!
//! - `Saves/**`: game saves. Whole files; a deleted save is never deleted elsewhere. Not a
//!   RetroAchievements token (`Saves/RetroAchievements/<account>/auth.json`): it stays on the
//!   console that signed in, so a sign-out is not undone by a linked console. A save that is
//!   there and cannot be read is not replaced: the sync stops if the other console has it too,
//!   unless it is an achievement image ([`cache`]), that is only skipped.
//! - `Config/favorites.txt`, `Config/finished.txt`: one game per line, merged line by line. One
//!   that is there and cannot be read is listed as such ([`Entry::unread`]) and left out of the
//!   sync: it is not a list the player emptied.
//! - The notes and the statuses of the games, what is hidden and what was played pass after these,
//!   on their own ([`super::choices`]).
//! - `Collections/`: not synced. The player's collections are read on their own card only: their
//!   files stay on each card as they are, and a linked console naming them is not listened to.

use super::clash::Clashes;
use super::conf::BASES;
use super::proto;
use sha2::{Digest, Sha256};
use slot_store::{Core, Platform, SlotState, StateRing};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

/// Saves bigger than this stay put (no handheld save comes near).
pub const MAX_FILE: u64 = 64 << 20;
const LISTS: [&str; 2] = ["Config/favorites.txt", "Config/finished.txt"];
const ORDER: &str = "Collections/order.txt";
/// Where a save goes before another console's copy replaces it.
pub const BACKUPS: &str = "Backups/sync";

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Copied whole; the newer wins when both changed.
    Whole,
    /// Lines merged; the file missing means no lines.
    Lines,
    /// Lines merged; the file missing means it was deleted.
    Collection,
}

pub fn kind(path: &str) -> Kind {
    if LISTS.contains(&path) {
        Kind::Lines
    } else if path.starts_with("Collections/") && path != ORDER {
        Kind::Collection
    } else {
        Kind::Whole
    }
}

/// Whether `size` bytes are more than a list may hold. Asked before they are waited for.
pub fn too_long(path: &str, size: u64) -> bool {
    kind(path) == Kind::Lines && size > slot_store::LIST_MAX
}

/// A path another console may name: inside what is synced, no way out of it.
pub fn allowed(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let clean = parts
        .iter()
        .all(|p| !p.is_empty() && !p.starts_with('.') && !p.contains('\\') && !p.contains('\0'));
    if !clean || path.len() > 400 {
        return false;
    }
    match parts.as_slice() {
        // PPSSPP also keeps hardware-specific controls and settings on its memory stick.
        ["Saves", system, folder, rest @ ..] if system.eq_ignore_ascii_case("PSP") => {
            folder.eq_ignore_ascii_case("SAVEDATA") && !rest.is_empty()
        }
        ["Saves", system, _, file]
            if system.eq_ignore_ascii_case("RetroAchievements")
                && file.eq_ignore_ascii_case("auth.json") =>
        {
            false
        }
        ["Saves", _, _, ..] => true,
        ["Config", _] => LISTS.contains(&path),
        _ => false,
    }
}

/// A manual collection file (`Collections/<name>.txt`, `order.txt` included) that an older
/// console still pushes or deletes. Answered OK so its sync carries on; nothing is touched.
pub fn retired(path: &str) -> bool {
    match path.split('/').collect::<Vec<_>>().as_slice() {
        ["Collections", name] => {
            !name.is_empty()
                && !name.starts_with('.')
                && !name.contains('\\')
                && !name.contains('\0')
                && name.len() <= 400
                && name.to_ascii_lowercase().ends_with(".txt")
        }
        _ => false,
    }
}

/// The achievement images (`Saves/RetroAchievements/<account>/badges`), the folder or what is in
/// it: downloaded, not played for. One that cannot be read stops no sync. All else beside it, the
/// unlocks first, is a save.
pub fn cache(path: &str) -> bool {
    matches!(
        path.split('/').collect::<Vec<_>>().as_slice(),
        ["Saves", system, _, folder, ..]
            if system.eq_ignore_ascii_case("RetroAchievements")
                && folder.eq_ignore_ascii_case("badges")
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub sha: String,
    pub mtime: u64,
    pub size: u64,
}

/// The sha of what is there and cannot be read: no file has it. Only a list is said so to the
/// other console.
const UNREAD: &str = "0000000000000000000000000000000000000000000000000000000000000000";

impl Entry {
    /// Something that is there and cannot be read. What was deleted has no entry at all.
    pub fn unread(&self) -> bool {
        self.sha == UNREAD
    }

    pub(super) fn not_read(path: &str, e: std::io::Error) -> Entry {
        eprintln!("slot: sync: {path}: not read, left out: {e}");
        Entry {
            sha: UNREAD.to_string(),
            mtime: 0,
            size: 0,
        }
    }
}

pub type Manifest = BTreeMap<String, Entry>;

/// Merged lists, path to text.
pub type Texts = BTreeMap<String, String>;

pub fn sha(bytes: &[u8]) -> String {
    proto::hex(&Sha256::digest(bytes))
}

pub fn mtime_of(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

fn entry(path: &Path) -> std::io::Result<Option<Entry>> {
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return Ok(None);
    }
    let bytes = std::fs::read(path)?;
    Ok(Some(Entry {
        sha: sha(&bytes),
        mtime: mtime_of(&meta),
        size: bytes.len() as u64,
    }))
}

/// A merged list's text, `None` when there is no list. One that is there and cannot be read (not
/// a plain file, past its bound, not UTF-8, a card error) is an error.
pub fn list_text(root: &Path, list: &str) -> std::io::Result<Option<String>> {
    let Some(bytes) = slot_store::list_bytes(&root.join(list))? else {
        return Ok(None);
    };
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

/// Notes what is there and cannot be read: it is not gone.
fn not_read(out: &mut Manifest, path: &str, e: std::io::Error) {
    if e.kind() != std::io::ErrorKind::NotFound {
        out.insert(path.to_string(), Entry::not_read(path, e));
    }
}

fn walk(root: &Path, rel: &str, out: &mut Manifest) {
    let all: std::io::Result<Vec<_>> =
        std::fs::read_dir(root.join(rel)).and_then(Iterator::collect);
    let all = match all {
        Ok(all) => all,
        Err(e) => return not_read(out, rel, e),
    };
    for e in all {
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        let path = format!("{rel}/{name}");
        if name.starts_with('.') {
            continue;
        }
        let ft = match e.file_type() {
            Ok(ft) => ft,
            Err(e) => {
                not_read(out, &path, e);
                continue;
            }
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            walk(root, &path, out);
        } else if allowed(&path) {
            match entry(&e.path()) {
                Ok(Some(entry)) => drop(out.insert(path, entry)),
                Ok(None) => {}
                Err(e) => not_read(out, &path, e),
            }
        }
    }
}

/// Everything synced that is on this card, what cannot be read included ([`Entry::unread`]): a
/// list, a save, or a whole folder of them.
pub fn scan(root: &Path) -> Manifest {
    scan_with_lists(root).0
}

/// [`scan`], and the very text of the lists it tells of: they may change right after.
pub fn scan_with_lists(root: &Path) -> (Manifest, Texts) {
    let (mut out, mut texts) = (Manifest::new(), Texts::new());
    walk(root, "Saves", &mut out);
    for list in LISTS {
        let entry = match list_text(root, list) {
            Ok(None) => continue,
            Ok(Some(text)) => {
                let entry = Entry {
                    sha: sha(text.as_bytes()),
                    mtime: std::fs::metadata(root.join(list)).map_or(0, |m| mtime_of(&m)),
                    size: text.len() as u64,
                };
                texts.insert(list.to_string(), text);
                entry
            }
            Err(e) => Entry::not_read(list, e),
        };
        out.insert(list.to_string(), entry);
    }
    (out, texts)
}

/// Whether `path` is `at`, or inside it. Without the case, as on the card.
pub fn within(at: &str, path: &str) -> bool {
    path.as_bytes()
        .split_at_checked(at.len())
        .is_some_and(|(start, rest)| {
            start.eq_ignore_ascii_case(at.as_bytes()) && matches!(rest, [] | [b'/', ..])
        })
}

/// The list said to another console. A save that cannot be read is not in it.
pub fn manifest_text(m: &Manifest) -> String {
    m.iter()
        .filter(|(p, e)| !e.unread() || kind(p) == Kind::Lines)
        .map(|(p, e)| format!("{} {} {} {p}\n", e.sha, e.mtime, e.size))
        .collect()
}

/// A line of another console's list, `None` when garbled. Whether its path is synced here is
/// for the caller to ask ([`allowed`]): an older console may list what this one leaves out.
pub fn parse_manifest_line(line: &str) -> Option<(String, Entry)> {
    let mut w = line.splitn(4, ' ');
    let sha = w.next()?.to_string();
    let mtime = w.next()?.parse().ok()?;
    let size = w.next()?.parse().ok()?;
    let path = w.next()?.to_string();
    (sha.len() == 64 && !path.is_empty()).then_some((path, Entry { sha, mtime, size }))
}

// ------------------------------------------------------------------ the last sync, per peer

pub(super) fn base_dir(root: &Path, peer: &str) -> PathBuf {
    root.join(BASES).join(peer)
}

/// What both consoles held at the end of the last sync with `peer`: path to sha.
pub fn read_base(root: &Path, peer: &str) -> BTreeMap<String, String> {
    std::fs::read_to_string(base_dir(root, peer).join("base.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(sha, path)| (path.to_string(), sha.to_string()))
        .collect()
}

/// The lines a merged file held at the last sync with `peer`.
pub fn base_lines(root: &Path, peer: &str, path: &str) -> Option<String> {
    std::fs::read_to_string(base_dir(root, peer).join("files").join(path)).ok()
}

/// Forgets the lines of `list` agreed with `peer`, for a list left out of a sync. The player may
/// mend it any way, taking it away included: with nothing agreed, the next sync keeps every line
/// of both consoles instead of taking the missing ones for games taken off the list.
pub fn forget_lines(root: &Path, peer: &str, list: &str) -> std::io::Result<()> {
    let agreed = base_dir(root, peer).join("files").join(list);
    match std::fs::remove_file(&agreed) {
        Ok(()) => {
            slot_store::sync_dir(&agreed);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Notes the last sync with `peer`: the saves as they are on the card now, and the lists as
/// `agreed`. A list is not read again for that: the player may have changed it since, and the
/// other console would not have it. Less what was `left_out` (a list, see [`forget_lines`], a save
/// or a folder skipped) and what cannot be read here.
pub fn write_base(
    root: &Path,
    peer: &str,
    left_out: &[&str],
    agreed: &Texts,
) -> std::io::Result<()> {
    let dir = base_dir(root, peer);
    let _ = std::fs::remove_dir_all(dir.join("files"));
    std::fs::create_dir_all(&dir)?;
    let noted = |path: &str| !left_out.iter().any(|at| within(at, path));
    let mut now = Manifest::new();
    walk(root, "Saves", &mut now);
    now.retain(|path, e| !e.unread() && noted(path));
    let mut text: String = now
        .iter()
        .map(|(path, e)| format!("{} {path}\n", e.sha))
        .collect();
    for (path, lines) in agreed {
        if !noted(path) || list_text(root, path).is_err() {
            continue;
        }
        let to = dir.join("files").join(path);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        slot_store::atomic_write(&to, lines.as_bytes())?;
        text.push_str(&format!("{} {path}\n", sha(lines.as_bytes())));
    }
    slot_store::atomic_write(&dir.join("base.txt"), text.as_bytes())?;
    crate::save_backup::whole::end(root, peer);
    Ok(())
}

// ------------------------------------------------------------------------------ merging

/// The lines of a list, in order, each once.
fn lines(text: Option<&str>) -> Vec<&str> {
    let mut seen = HashSet::new();
    text.unwrap_or("")
        .lines()
        .map(|l| l.trim_start_matches('\u{feff}').trim())
        .filter(|l| !l.is_empty() && seen.insert(*l))
        .collect()
}

/// Both consoles' lines since the last sync: what either added stays, what either took
/// away goes. Mine keep their order; theirs that are new follow.
pub fn merge_lines(base: Option<&str>, mine: Option<&str>, theirs: Option<&str>) -> String {
    let (b, m, t) = (lines(base), lines(mine), lines(theirs));
    let [in_b, in_m, in_t] = [&b, &m, &t].map(|l| l.iter().copied().collect::<HashSet<&str>>());
    let gone = |l: &str| in_b.contains(l) && !(in_m.contains(l) && in_t.contains(l));
    let new = t.iter().filter(|l| !in_m.contains(**l));
    m.iter()
        .chain(new)
        .filter(|l| !gone(l))
        .map(|l| format!("{l}\n"))
        .collect()
}

// ------------------------------------------------------------------------------ writing

/// Writes a synced file and gives it the time it had on the other console.
pub fn put(root: &Path, path: &str, bytes: &[u8], mtime: u64) -> std::io::Result<()> {
    let _one = crate::save_backup::exclusive();
    let _lists = (kind(path) == Kind::Lines).then(SlotState::hold_lists);
    put_held(root, path, bytes, mtime, None)
}

/// [`put`] in a sync: a save lost here is noted for the player to choose.
pub(super) fn put_synced(
    root: &Path,
    path: &str,
    bytes: &[u8],
    mtime: u64,
    clashes: &mut Clashes,
) -> std::io::Result<()> {
    let _one = crate::save_backup::exclusive();
    let _lists = (kind(path) == Kind::Lines).then(SlotState::hold_lists);
    clashes.before_folder(root, path)?;
    put_held(root, path, bytes, mtime, Some(clashes))
}

/// [`put`] of a save, for who chose it from what was on the card a while ago: `still` is asked in
/// the hold of the write whether that is still so. False, and nothing written, when it is not.
/// The copy of the save it replaces is read back first.
pub fn put_if(
    root: &Path,
    path: &str,
    bytes: &[u8],
    mtime: u64,
    still: impl FnOnce() -> std::io::Result<bool>,
) -> std::io::Result<bool> {
    let _one = crate::save_backup::exclusive();
    if !still()? {
        return Ok(false);
    }
    let aside = |root: &Path, path: &str| crate::save_backup::keep_and_check(root, BACKUPS, path);
    put_over(root, path, bytes, mtime, aside).map(|()| true)
}

/// Merges the other console's lines of a list into the one on the card, both changed since
/// `base`. The list then, and whether it changed here. One [`too_long`] once merged is not
/// written. The card is read and written in one hold: a mark the player puts meanwhile is before
/// or after, never written over.
pub fn merge_into(
    root: &Path,
    path: &str,
    base: Option<&str>,
    theirs: Option<&str>,
    mtime: u64,
) -> std::io::Result<(String, bool)> {
    change_list(root, path, mtime, |mine| merge_lines(base, mine, theirs))
}

/// Takes a list the other console merged from the one it was `given`. What the player changed
/// here since then is kept, for the next sync to tell.
pub fn take_merged(
    root: &Path,
    path: &str,
    given: Option<&str>,
    merged: &str,
    mtime: u64,
) -> std::io::Result<()> {
    let (text, _) = change_list(root, path, mtime, |mine| match mine == given {
        true => merged.to_string(),
        false => merge_lines(given, mine, Some(merged)),
    })?;
    match too_long(path, text.len() as u64) {
        true => Err(std::io::ErrorKind::InvalidData.into()),
        false => Ok(()),
    }
}

fn change_list(
    root: &Path,
    path: &str,
    mtime: u64,
    change: impl FnOnce(Option<&str>) -> String,
) -> std::io::Result<(String, bool)> {
    let _one = crate::save_backup::exclusive();
    let _lists = SlotState::hold_lists();
    let mine = list_text(root, path)?;
    let text = change(mine.as_deref());
    let changed = mine.as_deref() != Some(text.as_str()) && !too_long(path, text.len() as u64);
    if changed {
        put_held(root, path, text.as_bytes(), mtime, None)?;
    }
    Ok((text, changed))
}

/// [`put`], for who holds what it holds.
fn put_held(
    root: &Path,
    path: &str,
    bytes: &[u8],
    mtime: u64,
    clashes: Option<&mut Clashes>,
) -> std::io::Result<()> {
    put_over(root, path, bytes, mtime, |root, path| match clashes {
        Some(clashes) => clashes.before_put(root, path),
        None => keep_aside(root, path).map(|_| ()),
    })
}

/// [`put_held`], with `aside` to copy the save it replaces.
fn put_over(
    root: &Path,
    path: &str,
    bytes: &[u8],
    mtime: u64,
    aside: impl FnOnce(&Path, &str) -> std::io::Result<()>,
) -> std::io::Result<()> {
    if !allowed(path) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "path refused",
        ));
    }
    if kind(path) == Kind::Lines {
        // Nothing goes over a list that is there and cannot be read, and nothing that could not
        // be read back goes over one that can.
        list_text(root, path)?;
        if too_long(path, bytes.len() as u64) || std::str::from_utf8(bytes).is_err() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "not a list",
            ));
        }
    }
    let to = root.join(path);
    // A card that does not answer is not one without the save.
    let there = match std::fs::metadata(&to) {
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e),
    };
    let replaces = path.starts_with("Saves/") && there;
    if replaces {
        aside(root, path)?;
    }
    let mut retired = Vec::new();
    let written = retire_resumes(root, path, &mut retired).and_then(|()| {
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        slot_store::atomic_write(&to, bytes)
    });
    if let Err(e) = written {
        // The save it goes with is still the one here.
        for ring in retired {
            if let Err(e) = ring.bring_resume_back() {
                eprintln!("slot: sync: {path}: its resume state stays aside: {e}");
            }
        }
        // Noted, and not replaced after all.
        if let Some(game) = crate::save_choice::game_of(path) {
            crate::save_choice::drop_if_same(root, &game);
        }
        return Err(e);
    }
    // A date that does not hold leaves the save with the one it was written at.
    let at = UNIX_EPOCH.checked_add(Duration::from_secs(mtime));
    if let Some(at) = at.filter(|_| mtime > 0) {
        if let Ok(f) = std::fs::File::options().write(true).open(&to) {
            let _ = f.set_modified(at);
        }
    }
    if replaces {
        crate::backup_purge::purge(root, BACKUPS, path);
    }
    Ok(())
}

/// Takes a synced file away (a collection deleted on the other console), copy kept aside.
pub fn delete(root: &Path, path: &str) -> std::io::Result<()> {
    if !allowed(path) || kind(path) != Kind::Collection {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "path refused",
        ));
    }
    keep_aside(root, path)?;
    std::fs::remove_file(root.join(path))
}

/// The resume states of the game whose save another console replaces: some cores keep the save
/// in their states, and resuming would put the old one back over the one that just came.
pub(crate) fn retire_resumes(
    root: &Path,
    path: &str,
    retired: &mut Vec<StateRing>,
) -> std::io::Result<()> {
    let ["Saves", system, file] = path.split('/').collect::<Vec<_>>()[..] else {
        return Ok(());
    };
    let Some(stem) = [".sav", ".srm"].iter().find_map(|e| file.strip_suffix(e)) else {
        return Ok(());
    };
    // A .srm beside a .sav is not the save the game reads.
    let sav = root.join("Saves").join(system).join(format!("{stem}.sav"));
    if file.ends_with(".srm") && std::fs::metadata(sav).is_ok_and(|m| m.len() > 0) {
        return Ok(());
    }
    let Some(platform) = Platform::ALL.into_iter().find(|p| p.dir_name() == system) else {
        return Ok(());
    };
    for core in Core::ALL {
        let ring = StateRing::new(root, platform, core, stem);
        if ring.set_resume_aside()? {
            retired.push(ring);
        }
    }
    Ok(())
}

/// Copies a file to Backups/sync/<date>/ before it is replaced or deleted. Where it went.
pub fn keep_aside(root: &Path, path: &str) -> std::io::Result<Option<PathBuf>> {
    crate::save_backup::keep(root, BACKUPS, path)
}

/// The first second of a [`day`], `None` when that is not one.
pub fn day_start(name: &str) -> Option<u64> {
    let mut parts = name.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y / 400, y % 400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let secs = u64::try_from(era * 146_097 + doe - 719_468).ok()? * 86_400;
    (day(secs) == name).then_some(secs)
}

/// `YYYY-MM-DD` of unix seconds, UTC.
pub fn day(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02}")
}
