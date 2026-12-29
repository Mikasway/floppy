//! Where the player is with a game: `Config/status.txt`, `word console/name`, the last marked at
//! the end. Finished is in `finished.txt` alone, and wins over a line of this file. A line this
//! slot does not know, from a newer one, stays as it is.

use std::collections::HashSet;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use crate::slot_state::{platform_key, recent_value};
use crate::{atomic_write, list_bytes, list_line, Platform, Recent, LIST_MAX};

const STATUS_FILE: &str = "status.txt";

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum GameStatus {
    ToTry,
    Playing,
    OnHold,
}

impl GameStatus {
    pub const ALL: [GameStatus; 3] = [GameStatus::ToTry, GameStatus::Playing, GameStatus::OnHold];

    fn word(self) -> &'static str {
        match self {
            GameStatus::ToTry => "try",
            GameStatus::Playing => "playing",
            GameStatus::OnHold => "hold",
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct GameStatuses {
    games: Vec<(Recent, GameStatus)>,
}

fn path(root: &Path) -> PathBuf {
    root.join(crate::CONFIG_DIR).join(STATUS_FILE)
}

/// The word of a line and its game, of a console this slot knows.
fn parts(line: &str) -> Option<(&str, Recent)> {
    let (word, name) = line.split_once(' ')?;
    Some((word, recent_value(name)?))
}

fn is(line: &str, platform: Platform, stem: &str) -> bool {
    parts(line).is_some_and(|(_, g)| g.platform == platform && g.stem == stem)
}

impl GameStatuses {
    /// Held from the read to the end of the write: the page, a sync and the console each have
    /// their thread.
    pub fn hold() -> MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Nothing is known when the file does not read.
    pub fn read(root: &Path) -> GameStatuses {
        let lines = lines(root).unwrap_or_else(|e| {
            eprintln!("slot: {STATUS_FILE}: {e}");
            Vec::new()
        });
        // One each: of two lines put by hand, the last.
        let mut seen = HashSet::new();
        let last = lines.iter().rev().filter_map(|l| parts(l)).filter(|(_, g)| seen.insert(g.clone()));
        let known = |(word, game)| {
            let status = GameStatus::ALL.into_iter().find(|s| s.word() == word)?;
            Some((game, status))
        };
        let mut games: Vec<_> = last.filter_map(known).collect();
        games.reverse();
        GameStatuses { games }
    }

    /// The last marked at the end.
    pub fn games(&self) -> &[(Recent, GameStatus)] {
        &self.games
    }

    pub fn of(&self, platform: Platform, stem: &str) -> Option<GameStatus> {
        let found = self.games.iter().find(|(g, _)| g.platform == platform && g.stem == stem);
        found.map(|(_, status)| *status)
    }

    /// Gives a game its one status, or none, in the file, and says what the file has then.
    pub fn give(root: &Path, platform: Platform, stem: &str, status: Option<GameStatus>) -> Result<GameStatuses> {
        change(root, |lines| {
            lines.retain(|l| !is(l, platform, stem));
            lines.extend(status.map(|s| line(s.word(), platform, stem)));
        })?;
        Ok(GameStatuses::read(root))
    }

    /// Those of another card for the games that have none here. One finished here has one, and so has
    /// one whose word this slot does not know.
    pub fn coming(root: &Path, theirs: &GameStatuses, finished: &[Recent]) -> Result<GameStatuses> {
        Ok(theirs.without(&lines(root)?, finished))
    }

    /// Puts [`coming`](Self::coming) at the end of the file, and says how many that was.
    pub fn join(root: &Path, theirs: &GameStatuses, finished: &[Recent]) -> Result<usize> {
        let mut added = 0;
        change(root, |lines| {
            let coming = theirs.without(lines, finished).games;
            added = coming.len();
            lines.extend(coming.iter().map(|(g, s)| line(s.word(), g.platform, &g.stem)));
        })?;
        Ok(added)
    }

    fn without(&self, lines: &[String], finished: &[Recent]) -> GameStatuses {
        let mut here: HashSet<Recent> = lines.iter().filter_map(|l| Some(parts(l)?.1)).collect();
        here.extend(finished.iter().cloned());
        GameStatuses { games: self.games.iter().filter(|(g, _)| !here.contains(g)).cloned().collect() }
    }

    /// The game named `stem` goes by `to`, in its place, or leaves the file. A line already there
    /// under that name was of a game that is gone.
    pub fn follow(root: &Path, platform: Platform, stem: &str, to: Option<&str>) -> Result<()> {
        change(root, |lines| {
            if to == Some(stem) || !lines.iter().any(|l| is(l, platform, stem)) {
                return;
            }
            lines.retain(|l| !to.is_some_and(|new| is(l, platform, new)));
            *lines = std::mem::take(lines)
                .into_iter()
                .filter_map(|l| match parts(&l) {
                    Some((word, g)) if g.platform == platform && g.stem == stem => {
                        to.map(|new| line(word, platform, new))
                    }
                    _ => Some(l),
                })
                .collect();
        })
    }
}

fn line(word: &str, platform: Platform, stem: &str) -> String {
    format!("{word} {}/{stem}", platform_key(platform))
}

/// The file with `edit` made to its lines, left alone when that changes none or it does not read.
fn change(root: &Path, edit: impl FnOnce(&mut Vec<String>)) -> Result<()> {
    let _one = GameStatuses::hold();
    let had = lines(root)?;
    let mut now = had.clone();
    edit(&mut now);
    if now == had {
        return Ok(());
    }
    let text: String = now.iter().map(|l| format!("{l}\n")).collect();
    // It would not be read back: the file that is there still can be.
    if text.len() as u64 > LIST_MAX {
        return Err(Error::new(ErrorKind::InvalidData, "list past its bound"));
    }
    atomic_write(&path(root), text.as_bytes())
}

/// The lines as they are, but the empty ones; none when the card has no file yet.
fn lines(root: &Path) -> Result<Vec<String>> {
    let bytes = list_bytes(&path(root))?.unwrap_or_default();
    // Notepad's byte order mark is not part of the first line.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let lines = bytes.split(|b| *b == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l));
    Ok(lines.filter(|l| !l.is_empty()).map(|l| list_line(l).into_owned()).collect())
}
