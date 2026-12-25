//! Every game of the card checked at once, for a report the player asks for. Read only.
//!
//! What is wrong is told by the file to put back, not by the game: forty Neo Geo games without
//! their BIOS are one line. A file is only called missing when the card answers that it does not
//! exist: a card that stops answering ends the check, and no game is blamed for it.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fs::{Metadata, ReadDir};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::library_check::{check_on, Card, Found, Scope, Seen};
use crate::{Blocker, Core, Platform, Visibility, BIOS_DIR};

/// Past either, the rest is left out and the report says so.
const MAX_ENTRIES: usize = 50_000;
const MAX_PROBLEMS: usize = 10_000;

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
    /// The games that lack it, by their names without extension.
    pub games: Vec<String>,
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
/// each; `stop` is looked at between two games. It reads the card's folders and the few bytes
/// that tell, away from the thread that draws.
pub fn check_card(
    root: &Path,
    hidden: &Visibility,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> CardCheck {
    let reads = Reads {
        stat: &|path| std::fs::metadata(path),
        list: &|path| std::fs::read_dir(path),
    };
    check_with(&reads, root, hidden, stop, progress).unwrap_or_else(|end| match end {
        End::Stopped => CardCheck::Stopped,
        End::Unreadable => CardCheck::Unreadable,
    })
}

/// How the card is asked: a test puts a failing one in its place.
struct Reads<'a> {
    stat: &'a dyn Fn(&Path) -> io::Result<Metadata>,
    list: &'a dyn Fn(&Path) -> io::Result<ReadDir>,
}

enum End {
    Stopped,
    Unreadable,
}

/// Whether the card said that there is no such file, rather than nothing at all.
fn says_absent(path: &Path, error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::NotFound
            | ErrorKind::NotADirectory
            | ErrorKind::InvalidInput
            | ErrorKind::InvalidFilename
    )
    // A link to itself, or to a place that cannot be read: the card is not at fault.
    || path.is_symlink()
}

/// The card under the library's checks. An answer that is none is remembered.
struct Asked<'a> {
    reads: &'a Reads<'a>,
    /// The card's real place, which no link may leave.
    real: PathBuf,
    silent: Cell<bool>,
}

impl Card for Asked<'_> {
    fn look(&self, path: &Path) -> Seen {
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

    fn holds(&self, path: &Path) -> bool {
        match path.canonicalize() {
            Ok(real) => real.starts_with(&self.real),
            Err(e) => {
                self.heard(path, &e);
                false
            }
        }
    }
}

impl Asked<'_> {
    fn heard(&self, path: &Path, error: &io::Error) {
        if !says_absent(path, error) {
            eprintln!("slot: check: {}: {error}", path.display());
            self.silent.set(true);
        }
    }

    fn answers(&self) -> Result<(), End> {
        match self.silent.get() {
            true => Err(End::Unreadable),
            false => Ok(()),
        }
    }

    /// Whether the folder is there, and lists.
    fn folder(&self, dir: &Path) -> Result<Option<ReadDir>, End> {
        match (self.reads.list)(dir) {
            Ok(entries) => Ok(Some(entries)),
            Err(e) if says_absent(dir, &e) => Ok(None),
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

/// The games of one console as [`crate::scan`] shows them: not the discs an .m3u stands for, nor
/// a .zip beside its own unpacked game. Nothing outside the card is listed. True: cut short.
fn games_of(
    asked: &Asked,
    root: &Path,
    platform: Platform,
    hidden: &Visibility,
    stop: &AtomicBool,
    games: &mut Vec<Game>,
) -> Result<bool, End> {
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
        if stop.load(Ordering::Relaxed) {
            return Err(End::Stopped);
        }
        if n == MAX_ENTRIES {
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
    let mut discs = HashSet::new();
    let mut unpacked = HashSet::new();
    for game in &here {
        if platform.extensions().contains(&"m3u") {
            if stop.load(Ordering::Relaxed) {
                return Err(End::Stopped);
            }
            discs.extend(crate::m3u::discs_of(&dir, &game.rom));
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
    here.sort_by_cached_key(|game| crate::sort_key(&game.stem));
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

#[derive(Default)]
struct Problems {
    at: HashMap<String, usize>,
    list: Vec<Problem>,
    capped: bool,
}

impl Problems {
    fn add(&mut self, game: &Game, fault: Fault, blocker: Blocker, starts: bool) {
        let key = key_of(&blocker);
        let Some(&at) = self.at.get(&key) else {
            if self.list.len() == MAX_PROBLEMS {
                self.capped = true;
                return;
            }
            self.at.insert(key, self.list.len());
            self.list.push(Problem {
                fault,
                blocker,
                platform: game.platform,
                games: vec![game.stem.clone()],
                starts,
            });
            return;
        };
        let known = &mut self.list[at];
        known.starts &= starts;
        if known.games.last() != Some(&game.stem) {
            known.games.push(game.stem.clone());
        }
        // The two Neo Geo cores: the one file and the one place that do for both.
        if let (Blocker::Bios { any_of, folder }, Blocker::Bios { any_of: too, folder: there }) =
            (&mut known.blocker, blocker)
        {
            if *folder != there {
                *folder = format!("{BIOS_DIR}/");
                if too.len() < any_of.len() {
                    *any_of = too;
                }
            }
        }
    }

    fn add_all(&mut self, root: &Path, game: &Game, found: Found, starts: bool) {
        for path in &found.empty {
            self.add(game, Fault::Empty, crate::library_check::unreadable(root, path), starts);
        }
        for blocker in found.blockers {
            let fault = match blocker {
                Blocker::Unreadable { .. } => Fault::Unreadable,
                _ => Fault::Missing,
            };
            self.add(game, fault, blocker, starts);
        }
    }
}

fn check_with(
    reads: &Reads,
    root: &Path,
    hidden: &Visibility,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<CardCheck, End> {
    let real = root.canonicalize().map_err(|_| End::Unreadable)?;
    let asked = Asked { reads, real, silent: Cell::new(false) };
    // Floppy makes this folder as it starts: without it, the card is gone.
    let all_games = root.join("Games");
    asked.folder(&all_games)?.ok_or(End::Unreadable)?;
    let mut games = Vec::new();
    let mut capped = false;
    for platform in Platform::ALL {
        capped |= games_of(&asked, root, platform, hidden, stop, &mut games)?;
    }
    let mut problems = Problems::default();
    let mut gone = 0;
    for (n, game) in games.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Err(End::Stopped);
        }
        let core = core_of(game);
        let check = |scope| check_on(&asked, root, &game.rom, game.platform, core, scope);
        let seen = asked.look(&game.rom);
        let (first, whole) = match seen {
            Seen::Empty => {
                let empty = vec![game.rom.clone()];
                (Found { empty, ..Found::default() }, Found::default())
            }
            Seen::There => (check(Scope::Start), check(Scope::Whole)),
            Seen::Absent => Default::default(),
        };
        asked.answers()?;
        let clean = [&first, &whole].iter().all(|f| f.blockers.is_empty() && f.empty.is_empty());
        // Deleted since it was listed, or the whole card taken away: it lacks nothing.
        if seen == Seen::Absent || (!clean && asked.look(&game.rom) == Seen::Absent) {
            asked.answers()?;
            asked.folder(&all_games)?.ok_or(End::Unreadable)?;
            gone += 1;
        } else {
            problems.add_all(root, game, first, false);
            problems.add_all(root, game, whole, true);
        }
        progress(n + 1, games.len());
    }
    let Problems { mut list, capped: too_many, .. } = problems;
    list.sort_by_cached_key(|p| (p.starts, std::cmp::Reverse(p.games.len()), key_of(&p.blocker)));
    Ok(CardCheck::Done(CardReport {
        games: games.len() - gone,
        problems: list,
        capped: capped || too_many,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: &[u8] = b"FILE \"Solo.bin\" BINARY\nFILE \"Solo 2.bin\" BINARY\n";

    /// A card where asking after anything named `broken` fails without an answer.
    fn check_broken(root: &Path, broken: &str) -> Option<CardCheck> {
        let fails = |path: &Path| match path.ends_with(broken) {
            true => Err(io::Error::from_raw_os_error(5)),
            false => Ok(()),
        };
        let stat = |path: &Path| fails(path).and_then(|()| std::fs::metadata(path));
        let list = |path: &Path| fails(path).and_then(|()| std::fs::read_dir(path));
        let reads = Reads { stat: &stat, list: &list };
        let stop = AtomicBool::new(false);
        match check_with(&reads, root, &Visibility::default(), &stop, &mut |_, _| {}) {
            Ok(done) => Some(done),
            Err(End::Stopped) => panic!("nobody stopped it"),
            Err(End::Unreadable) => None,
        }
    }

    #[test]
    fn a_card_that_does_not_answer_is_never_a_missing_file() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        for dir in ["Games/PS1", "Games/NEOGEO", "Games/NES", "BIOS/fbneo"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        for (file, bytes) in [
            ("Games/PS1/Solo.cue", SHEET),
            ("Games/PS1/Saga.m3u", b"Solo.cue\nDisc 2.chd\n"),
            ("Games/NEOGEO/mslug.neo", b"neo"),
            ("Games/NES/Zelda.fds", b"disk"),
        ] {
            std::fs::write(root.join(file), bytes).unwrap();
        }
        assert!(matches!(check_broken(root, "nothing"), Some(CardCheck::Done(r)) if r.problems.len() == 5));
        // The folders, the games, and every place where a file is looked for.
        for broken in [
            "Games", "PS1", "NEOGEO", "Saga.m3u", "mslug.neo", "Solo.cue", "Solo.bin",
            "Solo 2.bin", "Solo.img", "Disc 2.chd", "BIOS/neogeo.zip", "aes.zip", "disksys.rom",
        ] {
            assert_eq!(check_broken(root, broken), None, "{broken}");
        }
    }
}
