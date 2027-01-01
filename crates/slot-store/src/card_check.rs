//! Every game of the card checked at once, for a report the player asks for. Read only.
//!
//! What is wrong is told by the file to put back, not by the game: forty Neo Geo games without
//! their BIOS are one line. A file is only called missing when the card answers that it does not
//! exist: a card that stops answering ends the check, and no game is blamed for it.
//!
//! One damaged file is not a dead card. When a file does not open or read, another one is read
//! in its turn ([`witness`]): if it reads, the first file is at fault and the check goes on; if
//! none does, the card is.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fs::{DirEntry, File, Metadata};
use std::io::{self, ErrorKind, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::library_check::{check_on, unreadable, Card, Found, Scope, Seen, Source};
use crate::{Blocker, Core, Platform, Visibility, BIOS_DIR};

/// Past any of these, the rest is left out and the report says so.
struct Limits {
    /// Files looked at in one console's folder.
    entries: usize,
    problems: usize,
    /// Games named by one problem.
    names: usize,
    /// Games named by all of them, past the first of each.
    all_names: usize,
    /// Files remembered from one game to the next, of each kind.
    files: usize,
}

const LIMITS: Limits =
    Limits { entries: 50_000, problems: 10_000, names: 500, all_names: 20_000, files: 50_000 };

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Fault {
    /// Not on the card.
    Missing,
    /// There, and not what its name says.
    Unreadable,
    /// There, without a byte in it.
    Empty,
}

/// One file to put back.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Problem {
    pub fault: Fault,
    /// The file and where it goes, as a launch would say it.
    pub blocker: Blocker,
    pub platform: Platform,
    /// The games that lack it, by the names the shelf shows: the first of them only when
    /// they are very many.
    pub games: Vec<String>,
    /// How many they are, all counted.
    pub count: usize,
    /// They all start without it, and are not whole: a music track, a second disc.
    pub starts: bool,
}

#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct CardReport {
    /// How many games were looked at.
    pub games: usize,
    /// What keeps games from starting first, then what most games lack.
    pub problems: Vec<Problem>,
    /// The card holds more than one report does: some of it was left out.
    pub capped: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CardCheck {
    Done(CardReport),
    /// `stop` was raised.
    Stopped,
    /// The card did not answer, or went away: nothing can be said of its games.
    Unreadable,
}

/// Checks the games the shelf shows. `progress` hears how many are done, and of how many, after
/// each; `stop` is heard at every question asked of the card. It reads the card's folders and the
/// few bytes that tell, away from the thread that draws.
pub fn check_card(
    root: &Path,
    hidden: &Visibility,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> CardCheck {
    let reads = Reads {
        stat: &|path| std::fs::metadata(path),
        list: &|path| Ok(Box::new(std::fs::read_dir(path)?)),
        open: &|path| Ok(Box::new(File::open(path)?)),
        real: &|path| path.canonicalize(),
    };
    check_with(&reads, &LIMITS, root, hidden, stop, progress).unwrap_or_else(|end| match end {
        End::Stopped => CardCheck::Stopped,
        End::Unreadable => CardCheck::Unreadable,
    })
}

type Entries = Box<dyn Iterator<Item = io::Result<DirEntry>>>;

/// How the card is asked: a test puts a failing one in its place.
struct Reads<'a> {
    stat: &'a dyn Fn(&Path) -> io::Result<Metadata>,
    list: &'a dyn Fn(&Path) -> io::Result<Entries>,
    open: &'a dyn Fn(&Path) -> io::Result<Box<dyn Source>>,
    real: &'a dyn Fn(&Path) -> io::Result<PathBuf>,
}

#[derive(Debug)]
enum End {
    Stopped,
    Unreadable,
}

/// Files remembered for the whole check. A sheet can write one name in a thousand ways, and the
/// card's own file system takes them all for the same: so does this.
struct Files {
    max: usize,
    names: RefCell<HashSet<String>>,
    /// Some were not kept.
    cut: Cell<bool>,
}

impl Files {
    fn new(max: usize) -> Files {
        Files { max, names: RefCell::default(), cut: Cell::default() }
    }

    fn has(&self, path: &Path) -> bool {
        self.names.borrow().contains(&path.to_string_lossy().to_lowercase())
    }

    /// Whether it was not known yet.
    fn add(&self, path: &Path) -> bool {
        let name = path.to_string_lossy().to_lowercase();
        let mut names = self.names.borrow_mut();
        if names.len() < self.max {
            return names.insert(name);
        }
        let new = !names.contains(&name);
        self.cut.set(self.cut.get() || new);
        new
    }
}

/// The card under the library's checks. An answer that is none is remembered.
struct Asked<'a> {
    reads: &'a Reads<'a>,
    stop: &'a AtomicBool,
    root: &'a Path,
    /// The card's real place, which no link may leave.
    real: PathBuf,
    silent: Cell<bool>,
    /// What one game's files were found to be: none is asked for twice.
    seen: RefCell<HashMap<PathBuf, Seen>>,
    /// The files whose middle was read, and those that did not read.
    served: Files,
    broken: Files,
    /// A file did not read, and nothing says yet whether the card still does.
    doubt: Cell<bool>,
}

impl Card for Asked<'_> {
    fn look(&self, path: &Path) -> Seen {
        if let Some(seen) = self.seen.borrow().get(path) {
            return *seen;
        }
        let seen = self.look_again(path);
        self.seen.borrow_mut().insert(path.to_path_buf(), seen);
        seen
    }

    fn holds(&self, path: &Path) -> bool {
        match (self.reads.real)(path) {
            Ok(real) => real.starts_with(&self.real),
            Err(e) => {
                self.heard(path, &e);
                false
            }
        }
    }

    fn open(&self, path: &Path) -> io::Result<Box<dyn Source>> {
        if self.over() || self.broken.has(path) {
            return Err(ErrorKind::Other.into());
        }
        if witness::is_sheet(path) {
            self.served.add(path);
        }
        (self.reads.open)(path)
    }

    fn failed(&self, path: &Path, error: &io::Error) {
        if self.damaged(path, error) {
            self.doubt.set(true);
        }
    }
}

impl Asked<'_> {
    /// Whether the file is there, does not read, and was not known for it yet.
    fn damaged(&self, path: &Path, error: &io::Error) -> bool {
        let new = !self.over() && !self.says_absent(path, error) && self.broken.add(path);
        if new {
            eprintln!("slot: check: {}: {error}", path.display());
        }
        new
    }

    /// Nothing more is asked of the card.
    fn over(&self) -> bool {
        self.silent.get() || self.stop.load(Ordering::Relaxed)
    }

    fn look_again(&self, path: &Path) -> Seen {
        if self.over() {
            return Seen::Absent;
        }
        match (self.reads.stat)(path) {
            Ok(meta) if !meta.is_file() => Seen::Absent,
            Ok(meta) if meta.len() == 0 => Seen::Empty,
            Ok(_) => Seen::There,
            Err(e) => {
                self.heard(path, &e);
                Seen::Absent
            }
        }
    }

    /// Whether the card said that there is no such file, rather than nothing at all.
    fn says_absent(&self, path: &Path, error: &io::Error) -> bool {
        #[cfg(unix)]
        if error.raw_os_error() == Some(libc::ELOOP) {
            return true;
        }
        match error.kind() {
            ErrorKind::NotFound
            | ErrorKind::NotADirectory
            | ErrorKind::InvalidInput
            | ErrorKind::InvalidFilename => true,
            // Through a link to a place that is shut: the card is not at fault.
            ErrorKind::PermissionDenied => {
                path.ancestors().take_while(|p| *p != self.root).any(Path::is_symlink)
            }
            _ => false,
        }
    }

    fn heard(&self, path: &Path, error: &io::Error) {
        if !self.says_absent(path, error) {
            eprintln!("slot: check: {}: {error}", path.display());
            self.silent.set(true);
        }
    }

    fn answers(&self) -> Result<(), End> {
        match self.over() {
            true if self.silent.get() => Err(End::Unreadable),
            true => Err(End::Stopped),
            false => Ok(()),
        }
    }

    /// Whether the folder is there, and lists.
    fn folder(&self, dir: &Path) -> Result<Option<Entries>, End> {
        match (self.reads.list)(dir) {
            Ok(entries) => Ok(Some(entries)),
            Err(e) if self.says_absent(dir, &e) => Ok(None),
            Err(e) => {
                eprintln!("slot: check: {}: {e}", dir.display());
                Err(End::Unreadable)
            }
        }
    }
}

struct Game {
    platform: Platform,
    rom: PathBuf,
    stem: String,
}

impl Game {
    fn name(&self) -> &str {
        crate::neo_geo_names::shown_name(self.platform, &self.stem, &self.rom)
    }
}

/// The games of one console as [`crate::scan`] shows them: not the discs an .m3u stands for, nor
/// a .zip beside its own unpacked game, nor a console the player hid. Nothing outside the card is
/// listed. True: cut short.
fn games_of(
    asked: &Asked,
    max: usize,
    root: &Path,
    platform: Platform,
    hidden: &Visibility,
    games: &mut Vec<Game>,
) -> Result<bool, End> {
    if hidden.shelf_hidden(&crate::slot_state::platform_key(platform)) {
        return Ok(false);
    }
    let dir = root.join("Games").join(platform.dir_name());
    let Some(entries) = asked.folder(&dir)? else {
        return Ok(false);
    };
    if !asked.holds(&dir) {
        return asked.answers().map(|()| false);
    }
    let mut here = Vec::new();
    let mut capped = false;
    for (n, entry) in entries.enumerate() {
        asked.answers()?;
        if n == max {
            capped = true;
            break;
        }
        let Ok((entry, kind)) = entry.and_then(|e| e.file_type().map(|kind| (e, kind))) else {
            return Err(End::Unreadable);
        };
        let rom = entry.path();
        if crate::is_hidden(&rom) || !platform.accepts(&rom) {
            continue;
        }
        let plain = kind.is_file() || (kind.is_symlink() && asked.look(&rom) != Seen::Absent && asked.holds(&rom));
        let Some(stem) = rom.file_stem().and_then(|s| s.to_str()).filter(|_| plain) else {
            continue;
        };
        here.push(Game { platform, stem: stem.to_string(), rom });
    }
    asked.answers()?;
    let names = crate::m3u::names_of(here.iter().map(|game| game.rom.as_path()));
    let mut discs = HashSet::new();
    let mut unpacked = HashSet::new();
    let mut witnesses = Witnesses::default();
    for (n, game) in here.iter().enumerate() {
        // What a playlist names has no length: it is kept for one at a time.
        asked.seen.borrow_mut().clear();
        if platform.extensions().contains(&"m3u") {
            match crate::m3u::discs_of(asked, &dir, &game.rom, &names) {
                Ok(listed) => discs.extend(listed),
                Err(e) => asked.failed(&game.rom, &e),
            }
            asked.answers()?;
            // Unless enough of them fail here, the games of the other consoles will tell, below.
            asked.judge(&here, n, &mut witnesses)?;
        }
        if !crate::archive::is_zip(&game.rom) {
            unpacked.insert(game.stem.to_ascii_lowercase());
        }
    }
    here.retain(|game| {
        let name = game.rom.file_name().map(|n| n.to_string_lossy().to_lowercase());
        let listed = name.is_some_and(|name| discs.contains(&name));
        let packed_twin = crate::archive::is_zip(&game.rom)
            && unpacked.contains(&game.stem.to_ascii_lowercase());
        !listed && !packed_twin && !hidden.game_hidden(platform, &game.stem)
    });
    here.sort_by_cached_key(|game| crate::sort_key(game.name()));
    games.append(&mut here);
    Ok(capped)
}

/// The core that asks for the game's BIOS. The two of the NES ask for the same one.
fn core_of(game: &Game) -> Core {
    match game.platform {
        Platform::NeoGeo if crate::archive::is_zip(&game.rom) => Core::Fbneo,
        Platform::NeoGeo => Core::Geolith,
        platform => Core::pair(platform)[0],
    }
}

/// A file by its place on the card, whatever the case it is written in.
fn key_of(blocker: &Blocker) -> String {
    let (file, folder) = match blocker {
        // Asked for in BIOS/ by one core and in BIOS/fbneo/ by the other, which reads both.
        Blocker::Bios { any_of, .. } => (any_of[0], "BIOS/"),
        Blocker::CueFile { file, folder, .. }
        | Blocker::PortFile { file, folder }
        | Blocker::Unreadable { file, folder }
        | Blocker::M3uDisc { disc: file, folder, .. } => (file.as_str(), folder.as_str()),
    };
    format!("{folder}{file}").to_lowercase()
}

struct Problems<'a> {
    limits: &'a Limits,
    /// Each problem's place in the list, and the last game counted in it.
    at: HashMap<String, (usize, usize)>,
    list: Vec<Problem>,
    names: usize,
    capped: bool,
}

impl Problems<'_> {
    /// `n` tells `game` from every other, one of the same name included.
    fn add(&mut self, n: usize, game: &Game, fault: Fault, blocker: Blocker, starts: bool) {
        let key = key_of(&blocker);
        let Some((at, last)) = self.at.get_mut(&key) else {
            if self.list.len() == self.limits.problems {
                self.capped = true;
                return;
            }
            self.at.insert(key, (self.list.len(), n));
            self.list.push(Problem {
                fault,
                blocker,
                platform: game.platform,
                games: vec![game.name().to_string()],
                count: 1,
                starts,
            });
            return;
        };
        let known = &mut self.list[*at];
        known.starts &= starts;
        if *last != n {
            *last = n;
            known.count += 1;
            if known.games.len() < self.limits.names && self.names < self.limits.all_names {
                known.games.push(game.name().to_string());
                self.names += 1;
            } else {
                self.capped = true;
            }
        }
        // The two Neo Geo cores: the one file and the one place that do for both.
        if let (Blocker::Bios { any_of, folder }, Blocker::Bios { any_of: too, folder: there }) =
            (&mut known.blocker, blocker)
        {
            if *folder != there {
                let both = format!("{BIOS_DIR}/");
                let empty = (known.fault == Fault::Empty && *folder == both)
                    || (fault == Fault::Empty && there == both);
                known.fault = if empty { Fault::Empty } else { Fault::Missing };
                *folder = both;
            }
            if too.len() < any_of.len() {
                *any_of = too;
            }
        }
    }

    fn add_all(&mut self, n: usize, game: &Game, found: Found, starts: bool) {
        self.capped |= found.cut;
        for blocker in found.empty {
            self.add(n, game, Fault::Empty, blocker, starts);
        }
        for blocker in found.blockers.into_iter().chain(found.unread) {
            let fault = match blocker {
                Blocker::Unreadable { .. } => Fault::Unreadable,
                _ => Fault::Missing,
            };
            self.add(n, game, fault, blocker, starts);
        }
    }
}

fn check_with(
    reads: &Reads,
    limits: &Limits,
    root: &Path,
    hidden: &Visibility,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<CardCheck, End> {
    let asked = Asked {
        reads,
        stop,
        root,
        real: (reads.real)(root).map_err(|_| End::Unreadable)?,
        silent: Cell::default(),
        seen: RefCell::default(),
        served: Files::new(limits.files),
        broken: Files::new(limits.files),
        doubt: Cell::default(),
    };
    // Floppy makes this folder as it starts: without it, the card is gone. It may open from
    // memory: once games were `listed` in it, one of its entries has to come.
    let there = |listed: bool| {
        let mut entries = asked.folder(&root.join("Games"))?.ok_or(End::Unreadable)?;
        match entries.next() {
            Some(Ok(_)) => Ok(()),
            None if !listed => Ok(()),
            _ => Err(End::Unreadable),
        }
    };
    there(false)?;
    let mut games = Vec::new();
    let mut capped = false;
    for platform in Platform::ALL {
        capped |= games_of(&asked, limits.entries, root, platform, hidden, &mut games)?;
    }
    let mut problems =
        Problems { limits, at: HashMap::new(), list: Vec::new(), names: 0, capped };
    let mut witnesses = Witnesses::default();
    let mut gone = 0;
    for (n, game) in games.iter().enumerate() {
        asked.seen.borrow_mut().clear();
        let core = core_of(game);
        let check = |scope| check_on(&asked, root, &game.rom, game.platform, core, scope);
        let seen = asked.look(&game.rom);
        let (mut first, mut whole) = (Found::default(), Found::default());
        match seen {
            Seen::Empty => first.empty.push(unreadable(root, &game.rom)),
            Seen::There => {
                whole = check(Scope::Whole);
                // What keeps a game from starting is part of what it lacks.
                if !whole.is_clean() {
                    first = check(Scope::Start);
                }
            }
            Seen::Absent => {}
        }
        asked.answers()?;
        if asked.judge(&games, n, &mut witnesses)? != Said::Reads {
            return Err(End::Unreadable);
        }
        // Deleted since it was listed, or the whole card taken away: it lacks nothing.
        let clean = first.is_clean() && whole.is_clean();
        if seen == Seen::Absent || (!clean && asked.look_again(&game.rom) == Seen::Absent) {
            there(true)?;
            gone += 1;
        } else {
            problems.add_all(n, game, first, false);
            problems.add_all(n, game, whole, true);
        }
        progress(n + 1, games.len());
    }
    // A card taken away meanwhile answers that nothing is there.
    asked.answers()?;
    there(!games.is_empty())?;
    let Problems { mut list, mut capped, .. } = problems;
    // One that does not read any more can answer so too. With no file to ask, it is believed.
    if list.iter().any(|p| p.fault == Fault::Missing) {
        asked.doubt.set(true);
        if asked.judge(&games, games.len(), &mut witnesses)? == Said::Fails {
            return Err(End::Unreadable);
        }
    }
    capped |= asked.served.cut.get() || asked.broken.cut.get();
    list.sort_by_cached_key(|p| (p.starts, std::cmp::Reverse(p.count), key_of(&p.blocker)));
    Ok(CardCheck::Done(CardReport { games: games.len() - gone, problems: list, capped }))
}

#[path = "card_witness.rs"]
mod witness;
use witness::{Said, Witnesses};

#[cfg(test)]
#[path = "card_check_tests.rs"]
mod tests;
