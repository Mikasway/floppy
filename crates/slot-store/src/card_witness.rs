//! Who speaks for the card once a file of it did not read: another file, read in its turn.
//!
//! The system remembers what it read before, so a file is read in its middle, where the check
//! does not look, and once. Games never opened come first; then the others, and for a sheet or
//! a PC game, which are read whole, the files they name.

use super::*;

use crate::library_check::{ext, image_beside};

/// How many other files are tried before the card is said not to read.
pub(super) const WITNESSES: usize = 3;

/// How far one list of games has been asked: never back, or each damaged file of a large folder
/// would have the whole of it read again.
#[derive(Default)]
pub(super) struct Witnesses {
    /// The next game that may not have been opened yet.
    fresh: usize,
    /// The next one to go back to, from the first.
    again: usize,
    /// The files that one names, not asked yet.
    named: Vec<PathBuf>,
}

/// What the other files say of the card. [`WITNESSES`] that fail are an [`End`].
#[derive(PartialEq, Eq)]
pub(super) enum Said {
    Reads,
    /// None was left to ask.
    Nothing,
    /// The few there were to ask did not read.
    Fails,
}

/// Read from one end to the other by the checks: nothing in it is left to ask.
pub(super) fn is_sheet(path: &Path) -> bool {
    matches!(ext(path).as_str(), "cue" | "gdi" | "m3u" | "port")
}

impl Asked<'_> {
    /// After a file that did not read, whether the card still reads: another of `games` tells,
    /// looked for from `at` on, then among all of them.
    pub(super) fn judge(&self, games: &[Game], at: usize, left: &mut Witnesses) -> Result<Said, End> {
        if !self.doubt.get() {
            return Ok(Said::Reads);
        }
        left.fresh = left.fresh.max(at);
        let failed = Cell::new(0);
        while failed.get() < WITNESSES {
            self.answers()?;
            let Some(path) = self.witness(games, left, &failed) else {
                break;
            };
            match self.one_byte(&path) {
                // An empty file reads without the card.
                Ok(0) => {}
                Ok(_) => {
                    self.doubt.set(false);
                    return Ok(Said::Reads);
                }
                Err(e) => failed.set(failed.get() + usize::from(self.damaged(&path, &e))),
            }
        }
        self.answers()?;
        match failed.get() {
            0 => Ok(Said::Nothing),
            n if n < WITNESSES => Ok(Said::Fails),
            _ => Err(End::Unreadable),
        }
    }

    /// The next file to ask. A sheet that does not read on the way counts in `failed`.
    fn witness(&self, games: &[Game], left: &mut Witnesses, failed: &Cell<usize>) -> Option<PathBuf> {
        while let Some(game) = games.get(left.fresh) {
            left.fresh += 1;
            // The shelf reads every .m3u: the system may still remember one the card has lost.
            if !crate::m3u::is_m3u(&game.rom) && self.serves(&game.rom) {
                return Some(game.rom.clone());
            }
        }
        while failed.get() < WITNESSES {
            if let Some(path) = left.named.pop() {
                if self.holds(&path) && self.serves(&path) {
                    return Some(path);
                }
                continue;
            }
            let game = games.get(left.again)?;
            left.again += 1;
            if is_sheet(&game.rom) {
                left.named = self.named_by(game, failed);
            } else if self.serves(&game.rom) {
                return Some(game.rom.clone());
            }
        }
        None
    }

    /// Whether the file may still speak for the card. It will not another time.
    fn serves(&self, path: &Path) -> bool {
        !self.broken.has(path) && self.served.add(path)
    }

    /// The files a sheet or a PC game leads to, those that are there.
    fn named_by(&self, game: &Game, failed: &Cell<usize>) -> Vec<PathBuf> {
        let sheets = Sheets { asked: self, failed, named: RefCell::default() };
        check_on(&sheets, self.root, &game.rom, game.platform, core_of(game), Scope::Whole);
        // Kept for one game at a time.
        self.seen.borrow_mut().clear();
        sheets.named.into_inner()
    }

    /// Reads a byte in the middle of a file: the system may remember its beginning.
    fn one_byte(&self, path: &Path) -> io::Result<usize> {
        let mut file = (self.reads.open)(path)?;
        let len = file.seek(SeekFrom::End(0))?;
        file.seek(SeekFrom::Start(len / 2))?;
        file.read(&mut [0])
    }
}

/// The card under a check that is only there to say which files a game is made of: nothing but
/// its sheets is opened.
struct Sheets<'a, 'b> {
    asked: &'a Asked<'b>,
    failed: &'a Cell<usize>,
    named: RefCell<Vec<PathBuf>>,
}

impl Card for Sheets<'_, '_> {
    fn look(&self, path: &Path) -> Seen {
        let seen = self.asked.look(path);
        if seen == Seen::There {
            self.named.borrow_mut().push(path.to_path_buf());
        }
        seen
    }

    fn holds(&self, path: &Path) -> bool {
        self.asked.holds(path)
    }

    fn open(&self, path: &Path) -> io::Result<Box<dyn Source>> {
        if !is_sheet(path) || self.failed.get() >= WITNESSES {
            return Err(ErrorKind::Other.into());
        }
        // Even when the .cue itself is the damaged file.
        if ext(path) == "cue" {
            image_beside(self, path);
        }
        self.asked.open(path)
    }

    fn failed(&self, path: &Path, error: &io::Error) {
        if is_sheet(path) && self.asked.damaged(path, error) {
            self.failed.set(self.failed.get() + 1);
        }
    }
}
