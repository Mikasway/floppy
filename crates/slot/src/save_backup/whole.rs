//! Copies of a save made of several files, all of them or none: a PSP game's folders, a port's
//! folder, the files of a Neo Geo game. Copied one by one as they are replaced, they could be put
//! back together from two games.
//!
//! A copy is `Backups/whole/<day>/<second>-<origin>/<path>`. Until every file is there and reads
//! back the same, its name starts with a dot and nothing sees it ([`sweep`] takes it away).
//!
//! What replaces the files does it one at a time, and may stop in the middle. The copy made
//! before the first one holds [`OPEN`] till the last: meanwhile what is in place is no save of
//! anybody, and is not copied as one.

use std::fs;
use std::io::{Error, ErrorKind, Result};
use std::path::Path;
use std::time::{Duration, SystemTime};

use slot_store::{sync_dir, Cart, FsWatch, Platform};

use super::daily::of_today;
use super::{now, pace, same_file};
use crate::save_choice::{game_of, store, Choice, NEO_GEO, PORTS, PSP};
use crate::server::space::{space, Measure, RESERVE};
use crate::sync::files::{allowed, day, day_start, mtime_of, MAX_FILE};
use crate::sync::whole::whole as folder_of;

pub const WHOLE: &str = "Backups/whole";
pub const SYNC: &str = "sync";
pub const WEB: &str = "web";
pub const RESTORE: &str = "restore";
/// The copy of the day ([`super::daily`]).
pub const PLAY: &str = "play";
/// Who a bag being unpacked is, for [`begin`]. Its copies are of the page.
pub const BAG: &str = "bag";
/// What a sync that stopped in the middle left, copied before a save is put back over it.
const CUT: &str = "cut";
/// How many copies of a game stay, and what they may weigh together. The newest always stays.
pub const KEPT: usize = 5;
pub const MOST: u64 = 64 << 20;

const NEO_GEO_ENDS: [&str; 5] = ["nv", "srm", "mcr", "brm", "sav"];
/// Who is at it, then the game.
const OPEN: &str = "open.txt";
/// The page sends a folder file by file and never says it is done: after this long, it is.
const PAGE_DONE: Duration = Duration::from_secs(120);

/// The game a file is a save of, when its save is several files.
pub fn game_in(path: &str) -> Option<String> {
    if let Some((stem, end)) = path.strip_prefix(NEO_GEO).and_then(|f| f.rsplit_once('.')) {
        let known = NEO_GEO_ENDS.iter().any(|e| end.eq_ignore_ascii_case(e));
        return (known && !stem.is_empty() && !stem.contains('/')).then(|| format!("{NEO_GEO}{stem}"));
    }
    game_of(path).filter(|game| game.starts_with(PSP) || game.starts_with(PORTS))
}

/// The part of a game's save that holds together: a folder of a PSP game, all of a port's or of a
/// Neo Geo game's.
fn part_of(path: &str) -> String {
    match path.starts_with(NEO_GEO) {
        true => game_in(path).unwrap_or_else(|| path.to_owned()),
        false => folder_of(path).to_owned(),
    }
    .to_lowercase()
}

/// Whether the save that has the file `to`, copied at `copy`, says what becomes of `there`: with
/// no such file in it, `there` goes when that save comes back. A copy of this module knows all of
/// its part. One a sync noted never had what no sync carries, nor the files beside a Neo Geo one.
pub(crate) fn knows(to: &str, copy: &str, there: &Entry) -> bool {
    match goes_to(copy) {
        Some(_) => part_of(to) == part_of(&there.path),
        None => {
            allowed(&there.path)
                && there.size <= MAX_FILE
                && folder_of(to).eq_ignore_ascii_case(folder_of(&there.path))
        }
    }
}

/// The game of `cart`, named as [`game_in`] does. `None` when its disc does not say which it is.
pub fn game_for(root: &Path, cart: &Cart) -> Result<Option<String>> {
    let rom = root.join(&cart.rom);
    Ok(match cart.platform {
        Platform::Psp => crate::psp_disc::id(&rom)?.map(|id| format!("{PSP}{id}")),
        Platform::Port => slot_store::port_id(&rom).map(|id| format!("{PORTS}{id}")),
        Platform::NeoGeo => Some(format!("{NEO_GEO}{}", cart.stem)),
        _ => None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// From the root of the card.
    pub path: String,
    pub size: u64,
    pub mtime: u64,
}

/// The files of `game` under `root`, the card or a copy: all of them, or an error.
pub fn files_of(root: &Path, game: &str) -> Result<Vec<Entry>> {
    let (dir, name) = game.rsplit_once('/').ok_or(ErrorKind::InvalidInput)?;
    let mut out = Vec::new();
    for (found, is_dir) in names_in(&root.join(dir))? {
        let of_it = match (dir.starts_with("Saves/NEOGEO"), is_dir) {
            (true, false) => game_in(&format!("{dir}/{found}")).is_some_and(|g| g.eq_ignore_ascii_case(game)),
            (false, true) => match game.starts_with(PSP) {
                true => found.get(..name.len()).is_some_and(|id| id.eq_ignore_ascii_case(name)),
                false => found.eq_ignore_ascii_case(name),
            },
            _ => false,
        };
        if of_it {
            walk(root, format!("{dir}/{found}"), is_dir, &mut out)?;
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

fn walk(root: &Path, path: String, is_dir: bool, out: &mut Vec<Entry>) -> Result<()> {
    let at = root.join(&path);
    if !is_dir {
        let meta = fs::metadata(at)?;
        out.push(Entry { path, size: meta.len(), mtime: mtime_of(&meta) });
        return Ok(());
    }
    for (name, is_dir) in names_in(&at)? {
        pace::check()?;
        walk(root, format!("{path}/{name}"), is_dir, out)?;
    }
    Ok(())
}

/// The files and folders of `dir`, links left out. One that is not there has none.
fn names_in(dir: &Path) -> Result<Vec<(String, bool)>> {
    let all = match fs::read_dir(dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        all => all?,
    };
    let mut out = Vec::new();
    for entry in all {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() || kind.is_file() {
            let name = entry.file_name().into_string();
            out.push((name.map_err(|_| Error::other("a name that is not UTF-8"))?, kind.is_dir()));
        }
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct Whole {
    /// From the root of the card.
    pub dir: String,
    pub origin: String,
    /// When it was made.
    pub at: u64,
    pub files: Vec<Entry>,
}

impl Whole {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// Whether the player may be shown it: it is a save as the game left it.
    pub fn is_sound(&self) -> bool {
        self.origin != CUT && self.files.iter().any(|f| f.size > 0)
    }

    /// Whether the card holds the very same `files`, neither one more nor one less.
    pub fn holds(&self, root: &Path, files: &[Entry]) -> Result<bool> {
        same_files(&root.join(&self.dir), &self.files, root, files)
    }
}

fn same_files(a: &Path, ones: &[Entry], b: &Path, others: &[Entry]) -> Result<bool> {
    let alike = |(x, y): (&Entry, &Entry)| x.path == y.path && x.size == y.size;
    if ones.len() != others.len() || !ones.iter().zip(others).all(alike) {
        return Ok(false);
    }
    for file in ones {
        if !same_file(&a.join(&file.path), &b.join(&file.path))? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Every copy folder there is: where it is, its second and its origin.
fn dirs(root: &Path) -> Result<Vec<(String, u64, String)>> {
    let mut out = Vec::new();
    for (date, is_dir) in names_in(&root.join(WHOLE))? {
        if !is_dir || day_start(&date).is_none() {
            continue;
        }
        for (name, is_dir) in names_in(&root.join(WHOLE).join(&date))? {
            let said = name.split_once('-').and_then(|(at, origin)| Some((at.parse().ok()?, origin)));
            if let (true, Some((at, origin))) = (is_dir, said) {
                out.push((format!("{WHOLE}/{date}/{name}"), at, origin.to_owned()));
            }
        }
    }
    Ok(out)
}

/// Every copy of `game`, the newest first. One made when there was nothing is not one.
pub fn copies(root: &Path, game: &str) -> Result<Vec<Whole>> {
    let mut out = Vec::new();
    for (dir, at, origin) in dirs(root)? {
        let files = files_of(&root.join(&dir), game)?;
        if !files.is_empty() {
            out.push(Whole { dir, origin, at, files });
        }
    }
    out.sort_by_key(|copy| std::cmp::Reverse(copy.at));
    Ok(out)
}

/// Copies the whole save of `game`, and says where. `None` when there is nothing to copy. One too
/// big is [`ErrorKind::FileTooLarge`]. For who holds [`super::exclusive`].
pub fn keep(root: &Path, origin: &str, game: &str, measure: Measure) -> Result<Option<String>> {
    let cut = opened(root)?.iter().any(|open| open.is(game) && open.who != WEB);
    keep_by(root, if cut { CUT } else { origin }, game, measure, pace::copy)
}

/// [`keep`] before the first game of the day, and whether a copy was made. Not when what is in
/// place is no save of anybody: the one from before is kept already.
pub(super) fn keep_of_day(root: &Path, game: &str, measure: Measure) -> Result<bool> {
    let mut there = dirs(root)?;
    there.sort_by_key(|(_, at, _)| std::cmp::Reverse(*at));
    for (dir, at, _) in there.iter().filter(|(.., origin)| origin == PLAY) {
        // The newest that has this game says it.
        if let Some(file) = files_of(&root.join(dir), game)?.first() {
            match of_today(*at, file.mtime) {
                true => return Ok(false),
                false => break,
            }
        }
    }
    let half_back = |c: &Choice| c.back && c.game.eq_ignore_ascii_case(game);
    if opened(root)?.iter().any(|open| open.is(game) && open.who != WEB)
        || store::load(root).iter().any(half_back)
    {
        return Ok(false);
    }
    if files_of(root, game)?.iter().all(|file| file.size == 0) {
        return Ok(false);
    }
    let kept = keep(root, PLAY, game, measure)?;
    let made = kept.is_some_and(|dir| !there.iter().any(|(old, ..)| *old == dir));
    if made {
        purge(root, game);
    }
    Ok(made)
}

fn keep_by(
    root: &Path,
    origin: &str,
    game: &str,
    measure: Measure,
    copy: impl Fn(&Path, &Path) -> Result<()>,
) -> Result<Option<String>> {
    let files = files_of(root, game)?;
    if files.is_empty() {
        return Ok(None);
    }
    let size: u64 = files.iter().map(|f| f.size).sum();
    if size > MOST {
        return Err(ErrorKind::FileTooLarge.into());
    }
    let there = copies(root, game)?;
    let last = there.first().map(|copy| copy.at);
    for copy in &there {
        // What a sync left half way is no save, unless one was the very same.
        if (origin == CUT || copy.is_sound()) && copy.holds(root, &files).unwrap_or(false) {
            // The same two put back and forth must not push the others out.
            return match Some(copy.at) == last {
                true => Ok(Some(copy.dir.clone())),
                false => rename(root, &copy.dir, &place(root, origin, last)?).map(Some),
            };
        }
    }
    if measure(root).without(RESERVE).is_some_and(|free| free < size) {
        return Err(ErrorKind::StorageFull.into());
    }
    let to = place(root, origin, last)?;
    let hidden = hidden(&to);
    let made = fill(root, &root.join(&hidden), &files, copy).and_then(|()| {
        match files_of(root, game)? == files {
            true => rename(root, &hidden, &to),
            false => Err(Error::other("it changed meanwhile")),
        }
    });
    if made.is_err() {
        discard(root, &hidden);
    }
    made.map(Some)
}

/// A copy [`store`] made, or found.
pub struct Stored {
    /// From the root of the card.
    pub dir: String,
    pub is_new: bool,
}

/// Keeps `files`, a whole save of `game` that came from elsewhere, as a copy of it. The one there
/// is that already holds the same is enough. For who holds [`super::exclusive`].
pub fn store(
    root: &Path,
    origin: &str,
    game: &str,
    files: &[(String, Vec<u8>)],
    measure: Measure,
) -> Result<Stored> {
    let there = copies(root, game)?;
    let same = |copy: &&Whole| {
        let has = |(path, bytes): &(String, Vec<u8>)| {
            copy.files.iter().any(|f| f.path == *path && f.size == bytes.len() as u64)
                && fs::read(root.join(&copy.dir).join(path)).is_ok_and(|b| b == *bytes)
        };
        copy.is_sound() && copy.files.len() == files.len() && files.iter().all(has)
    };
    if let Some(copy) = there.iter().find(same) {
        return Ok(Stored { dir: copy.dir.clone(), is_new: false });
    }
    let size: u64 = files.iter().map(|(_, bytes)| bytes.len() as u64).sum();
    if measure(root).without(RESERVE).is_some_and(|free| free < size) {
        return Err(ErrorKind::StorageFull.into());
    }
    let to = place(root, origin, there.first().map(|copy| copy.at))?;
    let hidden = hidden(&to);
    let made = lay(root, &root.join(&hidden), files).and_then(|()| rename(root, &hidden, &to));
    if made.is_err() {
        discard(root, &hidden);
    }
    made.map(|dir| Stored { dir, is_new: true })
}

/// Writes `files` in the folder `to`, then reads them back.
fn lay(root: &Path, to: &Path, files: &[(String, Vec<u8>)]) -> Result<()> {
    let card = FsWatch::open(root)?;
    for (path, bytes) in files {
        let to = to.join(path);
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(to, bytes)?;
    }
    card.written()?;
    for (path, bytes) in files {
        if fs::read(to.join(path))? != *bytes {
            return Err(Error::other("a copy does not hold the same"));
        }
    }
    Ok(())
}

/// Takes away a copy that is of no use any more.
pub(crate) fn drop_copy(root: &Path, dir: &str) {
    discard(root, dir);
}

/// Copies `files` into the folder `to`, then reads them back.
fn fill(root: &Path, to: &Path, files: &[Entry], copy: impl Fn(&Path, &Path) -> Result<()>) -> Result<()> {
    let card = FsWatch::open(root)?;
    for file in files {
        let to = to.join(&file.path);
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir)?;
        }
        copy(&root.join(&file.path), &to)?;
    }
    // All at once: a port may have hundreds of small files.
    card.written()?;
    for file in files {
        if !same_file(&root.join(&file.path), &to.join(&file.path))? {
            return Err(Error::other("a copy does not hold the same"));
        }
    }
    Ok(())
}

/// A free name, dated after the `last` copy: a console whose clock went back would call the
/// newest the oldest.
fn place(root: &Path, origin: &str, last: Option<u64>) -> Result<String> {
    let now = now();
    let mut at = now.max(last.map_or(0, |last| last.saturating_add(1)));
    if day_start(&day(at)).is_none() {
        // After the end of time: no such date would be read again.
        at = now;
    }
    loop {
        let to = format!("{WHOLE}/{}/{at}-{origin}", day(at));
        if !root.join(&to).exists() && !root.join(hidden(&to)).exists() {
            fs::create_dir_all(root.join(WHOLE).join(day(at)))?;
            return Ok(to);
        }
        at += 1;
    }
}

fn hidden(dir: &str) -> String {
    let (day, name) = dir.rsplit_once('/').unwrap_or((WHOLE, dir));
    format!("{day}/.{name}")
}

fn rename(root: &Path, from: &str, to: &str) -> Result<String> {
    let card = FsWatch::open(root)?;
    fs::rename(root.join(from), root.join(to))?;
    sync_dir(&root.join(to));
    if let Err(e) = card.written() {
        let _ = fs::rename(root.join(to), root.join(from));
        return Err(e);
    }
    drop_empty(root, from);
    Ok(to.to_owned())
}

/// Takes a copy away. Out of sight first: one half gone would be taken for a whole one.
fn discard(root: &Path, dir: &str) {
    let hidden = match dir.rsplit_once('/') {
        Some((_, name)) if name.starts_with('.') => dir.to_owned(),
        _ => hidden(dir),
    };
    let gone = match hidden == dir {
        true => Ok(()),
        false => fs::rename(root.join(dir), root.join(&hidden)),
    };
    match gone.and_then(|()| fs::remove_dir_all(root.join(&hidden))) {
        Err(e) if e.kind() != ErrorKind::NotFound => eprintln!("slot: copies: {dir}: not removed: {e}"),
        _ => drop_empty(root, dir),
    }
}

fn drop_empty(root: &Path, dir: &str) {
    crate::backup_purge::drop_empty_dirs(&root.join(dir), root);
}

/// Keeps the copies of `game` from filling the card. Those a change under way goes on the word
/// of stay.
pub fn purge(root: &Path, game: &str) {
    let all = match copies(root, game) {
        Ok(all) => all,
        Err(e) => return eprintln!("slot: copies: {game}: none removed: {e}"),
    };
    let named = match store::Named::read(root) {
        Ok(named) => named,
        Err(e) => return eprintln!("slot: copies: {game}: none removed, one may be needed: {e}"),
    };
    let (mut count, mut size) = (0, 0);
    for copy in &all {
        count += 1;
        size += copy.size();
        let goes = count > 1 && (count > KEPT || size > MOST);
        let first = copy.files.first().map(|f| format!("{}/{}", copy.dir, f.path));
        let needed = first.is_some_and(|f| named.has(&f)) || root.join(&copy.dir).join(OPEN).exists();
        if goes && !needed {
            eprintln!("slot: {}: old copy removed", copy.dir);
            discard(root, &copy.dir);
            size -= copy.size();
        }
    }
}

/// Takes away what a console that went off left half copied or half removed.
pub fn sweep(root: &Path) {
    let days = names_in(&root.join(WHOLE)).unwrap_or_default();
    for (day, _) in days.into_iter().filter(|(day, is_dir)| *is_dir && day_start(day).is_some()) {
        let at = format!("{WHOLE}/{day}");
        for (name, is_dir) in names_in(&root.join(&at)).unwrap_or_default() {
            if is_dir && name.starts_with('.') {
                discard(root, &format!("{at}/{name}"));
            }
        }
    }
    // No page is open yet.
    close_all(root, |open| open.who == WEB);
}

// ------------------------------------------------------------------ a change under way

struct Open {
    dir: String,
    who: String,
    game: String,
    /// When its last file came.
    seen: Option<SystemTime>,
}

impl Open {
    fn is(&self, game: &str) -> bool {
        self.game.eq_ignore_ascii_case(game)
    }
}

/// Whether something is halfway through changing `game`: what is in place is no save of anybody.
pub fn under_way(root: &Path, game: &str) -> Result<bool> {
    let lately = |at: SystemTime| at.elapsed().map_or(true, |past| past < PAGE_DONE);
    let on = |open: &Open| open.who != WEB || open.seen.is_none_or(lately);
    Ok(opened(root)?.iter().any(|open| open.is(game) && on(open)))
}

fn opened(root: &Path) -> Result<Vec<Open>> {
    let mut out = Vec::new();
    for (dir, ..) in dirs(root)? {
        let at = root.join(&dir).join(OPEN);
        let text = match fs::read_to_string(&at) {
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            text => text?,
        };
        let (who, game) = text.split_once('\n').unwrap_or((&text, ""));
        let seen = fs::metadata(&at).and_then(|m| m.modified()).ok();
        out.push(Open { dir, who: who.to_owned(), game: game.trim_end().to_owned(), seen });
    }
    Ok(out)
}

/// To call before the first file of `game` changes, new or replaced, and before the next ones:
/// copies the whole save as it was, once. Not one too big: the files replaced have their own
/// copies all the same. Failed otherwise, nothing may change. `who` is [`WEB`], [`BAG`], that ends
/// it with [`unpacked`], or the console a sync is with, that does with [`end`]. For who holds [`super::exclusive`].
pub fn begin(root: &Path, origin: &str, who: &str, game: &str) -> Result<()> {
    begin_in(root, origin, who, game, space)
}

fn begin_in(root: &Path, origin: &str, who: &str, game: &str, measure: Measure) -> Result<()> {
    let marker = format!("{who}\n{game}\n");
    for open in opened(root)?.iter().filter(|open| open.is(game)) {
        let lately = |at: SystemTime| at.elapsed().map_or(true, |past| past < PAGE_DONE);
        if open.who != WEB || (who == WEB && open.seen.is_some_and(lately)) {
            if open.who == WEB {
                fs::write(root.join(&open.dir).join(OPEN), marker)?;
            }
            return Ok(());
        }
        close(root, open)?;
    }
    let dir = match keep(root, origin, game, measure) {
        Err(e) if e.kind() == ErrorKind::FileTooLarge => {
            eprintln!("slot: copies: {game}: too big to be copied whole");
            return Ok(());
        }
        Err(e) => return Err(e),
        Ok(Some(dir)) => dir,
        Ok(None) => {
            // Nothing was there: what comes first is not to be copied as a save.
            let to = place(root, origin, None)?;
            fs::create_dir(root.join(&to))?;
            to
        }
    };
    slot_store::atomic_write(&root.join(&dir).join(OPEN), marker.as_bytes())?;
    purge(root, game);
    Ok(())
}

/// The sync with `who` went to its end: what is in place is whole.
pub fn end(root: &Path, who: &str) {
    close_all(root, |open| open.who == who);
}

/// All of `game` came out of a bag, or none of it.
pub(crate) fn unpacked(root: &Path, game: &str) {
    close_all(root, |open| open.who == BAG && open.is(game));
}

/// A game is about to be played: what is in place is its save from now on, however it came.
pub fn played(root: &Path, cart: &Cart) {
    let of_console = |open: &Open| match cart.platform {
        Platform::Psp => open.game.starts_with(PSP),
        Platform::Port => open.game.starts_with(PORTS),
        Platform::NeoGeo => open.game.starts_with(NEO_GEO),
        _ => false,
    };
    if !matches!(cart.platform, Platform::Psp | Platform::Port | Platform::NeoGeo) {
        return;
    }
    let _one = super::exclusive();
    // The disc is only read when it matters.
    if !opened(root).is_ok_and(|all| all.iter().any(of_console)) {
        return;
    }
    let game = game_for(root, cart).ok().flatten();
    // One that does not say which it is may be any.
    close_all(root, |open| of_console(open) && game.as_ref().is_none_or(|game| open.is(game)));
}

pub(crate) fn put_whole(root: &Path, game: &str) {
    close_all(root, |open| open.is(game));
}

fn close_all(root: &Path, which: impl Fn(&Open) -> bool) {
    let closed = opened(root).and_then(|all| {
        let mut all = all.iter().filter(|open| which(open));
        all.try_for_each(|open| close(root, open))
    });
    if let Err(e) = closed {
        eprintln!("slot: copies: one stays marked as under way: {e}");
    }
}

fn close(root: &Path, open: &Open) -> Result<()> {
    let dir = root.join(&open.dir);
    fs::remove_file(dir.join(OPEN))?;
    if files_of(&dir, &open.game)?.is_empty() {
        discard(root, &open.dir);
    }
    sync_dir(&dir);
    Ok(())
}

/// Where the file of a copy goes back, `None` when `path` is in no copy.
pub(crate) fn goes_to(path: &str) -> Option<&str> {
    let mut rest = path.strip_prefix(WHOLE)?.strip_prefix('/')?.splitn(3, '/');
    let (date, copy, path) = (rest.next()?, rest.next()?, rest.next()?);
    let second = copy.split_once('-')?.0;
    let clean = path.split('/').all(|p| !matches!(p, "" | "." | "..") && !p.contains(['\\', '\0']));
    (day_start(date).is_some() && second.parse::<u64>().is_ok() && clean).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::space::Space;

    const GAME: &str = "Saves/PORTS/blobby";

    fn card() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for file in ["a", "b/c"] {
            let path = d.path().join(GAME).join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"12345").unwrap();
        }
        d
    }

    fn roomy(_: &Path) -> Space {
        Space { total: 1 << 40, free: 1 << 39, largest: None }
    }

    /// Each way a copy can go wrong: there is none, nor anything left of it.
    #[test]
    fn a_copy_that_is_not_all_there_is_none() {
        type Copies = fn(&Path, &Path) -> Result<()>;
        let ways: [(&str, Copies); 4] = [
            ("cut", |from, to| match from.ends_with("c") {
                true => Err(ErrorKind::StorageFull.into()),
                false => pace::copy(from, to),
            }),
            ("garbled", |_, to| fs::write(to, b"54321")),
            ("the save changes behind it", |from, to| {
                pace::copy(from, to)?;
                fs::write(from, b"later")
            }),
            ("a file comes", |from, to| {
                fs::write(from.with_file_name("new"), b"")?;
                pace::copy(from, to)
            }),
        ];
        for (why, copy) in ways {
            let d = card();
            keep_by(d.path(), SYNC, GAME, roomy, copy).unwrap_err();
            assert!(!d.path().join(WHOLE).exists(), "{why}");
        }
    }

    /// The power may go at any moment of it: under its own name, half would be listed.
    #[test]
    fn a_copy_being_made_is_not_seen() {
        let d = card();
        let copy = |from: &Path, to: &Path| {
            pace::copy(from, to)?;
            assert!(copies(d.path(), GAME)?.is_empty());
            Ok(())
        };
        keep_by(d.path(), SYNC, GAME, roomy, copy).unwrap();
        assert_eq!(copies(d.path(), GAME).unwrap().len(), 1);
    }

    /// Somebody waits for it: past the time, there is no copy, nor anything left of it.
    #[test]
    fn a_copy_out_of_time_is_none() {
        let end = SystemTime::now() + Duration::from_millis(60);
        let slow = |from: &Path, to: &Path| {
            pace::copy(from, to)?;
            while SystemTime::now() < end {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(())
        };
        let d = card();
        let until = std::time::Instant::now() + Duration::from_millis(50);
        let made = pace::within(until, || keep_by(d.path(), PLAY, GAME, roomy, slow));
        assert_eq!(made.unwrap_err().kind(), ErrorKind::TimedOut);
        assert!(!d.path().join(WHOLE).exists());
        // The time was for that one only.
        keep(d.path(), PLAY, GAME, roomy).unwrap();
        assert_eq!(copies(d.path(), GAME).unwrap().len(), 1);
    }

    /// It is the save from before the change, and what says there is one under way.
    #[test]
    fn a_copy_under_way_is_never_too_old() {
        let d = card();
        begin_in(d.path(), SYNC, "bbbb0002", GAME, roomy).unwrap();
        for n in 0..=KEPT {
            fs::write(d.path().join(GAME).join("a"), [n as u8]).unwrap();
            keep(d.path(), RESTORE, GAME, roomy).unwrap();
        }
        purge(d.path(), GAME);
        assert!(opened(d.path()).unwrap().iter().any(|open| open.is(GAME)));
        assert_eq!(copies(d.path(), GAME).unwrap().len(), KEPT + 1);
    }

    #[test]
    fn a_full_card_makes_none_and_lets_nothing_change() {
        let d = card();
        fn full(_: &Path) -> Space {
            Space { total: 1 << 30, free: RESERVE + 9, largest: None }
        }
        fn enough(_: &Path) -> Space {
            Space { total: 1 << 30, free: RESERVE + 10, largest: None }
        }
        let e = begin_in(d.path(), SYNC, "bbbb0002", GAME, full).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::StorageFull);
        assert!(!d.path().join(WHOLE).exists());
        begin_in(d.path(), SYNC, "bbbb0002", GAME, enough).unwrap();
        assert_eq!(copies(d.path(), GAME).unwrap().len(), 1);
    }

    #[test]
    fn a_save_that_comes_is_kept_whole_once_or_not_at_all() {
        let d = tempfile::tempdir().unwrap();
        let files = [(format!("{GAME}/a"), vec![1; 10])];
        let store = |measure| store(d.path(), SYNC, GAME, &files, measure);
        let e = store(|_| Space { total: 1 << 30, free: RESERVE + 9, largest: None }).err().unwrap();
        assert_eq!(e.kind(), ErrorKind::StorageFull);
        assert!(!d.path().join(WHOLE).exists());
        let first = store(|_| Space { total: 1 << 30, free: RESERVE + 10, largest: None }).unwrap();
        let again = store(|_| Space { total: 1 << 30, free: 0, largest: None }).unwrap();
        assert!(first.is_new && !again.is_new && first.dir == again.dir);
        // One that holds something else is not enough.
        fs::write(d.path().join(&first.dir).join(GAME).join("a"), [2; 10]).unwrap();
        assert!(store(roomy).unwrap().is_new);
        assert_eq!(copies(d.path(), GAME).unwrap().len(), 2);
    }

    /// The page sends a folder file by file: one copy, till it has been quiet for a while.
    #[test]
    fn the_page_has_one_copy_for_a_whole_folder() {
        let d = card();
        let send = |byte: &[u8]| {
            begin(d.path(), WEB, WEB, GAME).unwrap();
            fs::write(d.path().join(GAME).join("a"), byte).unwrap();
        };
        for n in 0..4 {
            send(&[n]);
        }
        let first = copies(d.path(), GAME).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].size(), 10);
        let marker = d.path().join(&first[0].dir).join(OPEN);
        let long_ago = SystemTime::now() - PAGE_DONE;
        fs::File::options().write(true).open(marker).unwrap().set_modified(long_ago).unwrap();
        send(b"next");
        assert_eq!(copies(d.path(), GAME).unwrap().len(), 2);
    }

    /// The page closes with the console: what it sent is the save from then on.
    #[test]
    fn a_start_ends_what_the_page_was_at_and_no_sync() {
        for (who, left) in [(WEB, false), ("bbbb0002", true)] {
            let d = card();
            begin(d.path(), WEB, who, GAME).unwrap();
            sweep(d.path());
            let copy = copies(d.path(), GAME).unwrap().remove(0);
            assert_eq!(d.path().join(copy.dir).join(OPEN).exists(), left, "{who}");
        }
    }

    /// A clock that went back does not make the newest the oldest.
    #[test]
    fn a_copy_is_dated_after_the_last() {
        let d = card();
        let old = format!("{WHOLE}/2030-01-01/1893456100-sync/{GAME}");
        fs::create_dir_all(d.path().join(&old)).unwrap();
        fs::write(d.path().join(&old).join("a"), b"old").unwrap();
        keep(d.path(), RESTORE, GAME, roomy).unwrap();
        let all: Vec<u64> = copies(d.path(), GAME).unwrap().iter().map(|c| c.at).collect();
        assert_eq!(all, [1_893_456_101, 1_893_456_100]);
    }

    #[test]
    fn only_the_files_of_saves_in_several_are_of_a_game() {
        for (path, game) in [
            ("Saves/PSP/SAVEDATA/ULES00001DATA/A.BIN", Some("Saves/PSP/SAVEDATA/ULES00001")),
            ("Saves/PORTS/blobby/b/c", Some(GAME)),
            ("Saves/NEOGEO/mslug.nv", Some("Saves/NEOGEO/mslug")),
            ("Saves/NEOGEO/mslug.txt", None),
            ("Saves/GBA/Emerald.sav", None),
            ("Saves/PSP/SYSTEM/ppsspp.ini", None),
            ("Config/favorites.txt", None),
        ] {
            assert_eq!(game_in(path).as_deref(), game, "{path}");
        }
        for (copy, path) in [
            ("Backups/whole/2026-12-24/1798070400-sync/Saves/PORTS/blobby/.a", Some("Saves/PORTS/blobby/.a")),
            ("Backups/whole/2026-12-24/1798070400-sync/Saves/../Config/x", None),
            ("Backups/whole/2026-12-24/.1798070400-sync/Saves/PORTS/blobby/a", None),
            ("Backups/whole/elsewhere/1798070400-sync/Saves/PORTS/blobby/a", None),
            ("Backups/sync/2026-12-24/Saves/PORTS/blobby/a", None),
        ] {
            assert_eq!(goes_to(copy), path, "{copy}");
        }
    }
}
