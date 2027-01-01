//! When slot first saw each game of this card: `Config/added.txt`, the last to come first.
//! `date console/name`, or the name alone for a game that was there before the list. The order is
//! the file's, never the clock's. A game the card does not show today keeps its line.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use crate::slot_state::{platform_key, recent_value};
use crate::{atomic_write, list_bytes, list_line, sort_key, Cart, Platform, Recent, LIST_MAX};

const ADDED_FILE: &str = "added.txt";

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Arrival {
    pub game: Recent,
    /// In seconds since 1970, 0 when the clock was wrong; none when it was there before the list.
    pub at: Option<u64>,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Arrivals {
    games: Vec<Arrival>,
    unread: bool,
}

/// Held from the read to the end of the write: the page and the console each have their thread.
fn hold() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

fn path(root: &Path) -> PathBuf {
    root.join(crate::CONFIG_DIR).join(ADDED_FILE)
}

impl Arrivals {
    /// The card's list, with those of `carts` it did not have put first, at `now`: a date of
    /// [`play_date`](crate::play_date).
    pub fn note(root: &Path, carts: &[Cart], now: u64) -> Arrivals {
        let _one = hold();
        let (games, starts) = match read(root) {
            Ok(Some(games)) => (games, false),
            Ok(None) => (Vec::new(), true),
            Err(e) => {
                eprintln!("slot: {ADDED_FILE}: {e}");
                return Arrivals { games: Vec::new(), unread: true };
            }
        };
        let known: HashSet<(Platform, &str)> =
            games.iter().map(|a| (a.game.platform, a.game.stem.as_str())).collect();
        let mut new: Vec<&Cart> =
            carts.iter().filter(|c| !known.contains(&(c.platform, c.stem.as_str()))).collect();
        if new.is_empty() {
            return Arrivals { games, unread: false };
        }
        new.sort_by_cached_key(|c| (sort_key(c.name()), c.platform as u8));
        let at = (!starts).then_some(now);
        let come = |c: &Cart| Arrival { game: Recent { platform: c.platform, stem: c.stem.clone() }, at };
        let games: Vec<Arrival> = new.into_iter().map(come).chain(games).collect();
        // The games a half-read card did not show would all be new the next time.
        if !starts || every_folder_reads(root) {
            if let Err(e) = put(root, &games) {
                eprintln!("slot: {ADDED_FILE}: {e}");
            }
        }
        Arrivals { games, unread: false }
    }

    /// The last to come first.
    pub fn games(&self) -> &[Arrival] {
        &self.games
    }

    pub fn of(&self, platform: Platform, stem: &str) -> Option<&Arrival> {
        self.games.iter().find(|a| a.game.platform == platform && a.game.stem == stem)
    }

    /// The file is there and does not read: nothing is known of when the games came.
    pub fn unread(&self) -> bool {
        self.unread
    }

    /// The game named `stem` goes by `to`, in its place, or leaves the file. A line already there
    /// under that name was of a game that is gone.
    pub fn follow(root: &Path, platform: Platform, stem: &str, to: Option<&str>) -> std::io::Result<()> {
        let _one = hold();
        let mut games = read(root)?.unwrap_or_default();
        let is = |a: &Arrival, name: &str| a.game.platform == platform && a.game.stem == name;
        if to == Some(stem) || !games.iter().any(|a| is(a, stem)) {
            return Ok(());
        }
        match to {
            None => games.retain(|a| !is(a, stem)),
            Some(new) => {
                games.retain(|a| !is(a, new));
                for a in games.iter_mut().filter(|a| is(a, stem)) {
                    a.game.stem = new.to_string();
                }
            }
        }
        put(root, &games)
    }
}

fn every_folder_reads(root: &Path) -> bool {
    Platform::ALL.into_iter().all(|p| {
        match std::fs::read_dir(root.join("Games").join(p.dir_name())) {
            Ok(mut entries) => entries.all(|e| e.is_ok()),
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        }
    })
}

fn put(root: &Path, games: &[Arrival]) -> std::io::Result<()> {
    let line = |a: &Arrival| {
        let date = a.at.map_or(String::new(), |at| format!("{at} "));
        format!("{date}{}/{}\n", platform_key(a.game.platform), a.game.stem)
    };
    let text: String = games.iter().map(line).collect();
    // It would not be read back: the file that is there still can be.
    if text.len() as u64 > LIST_MAX {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "list past its bound"));
    }
    atomic_write(&path(root), text.as_bytes())
}

/// None when the card has no list yet.
fn read(root: &Path) -> std::io::Result<Option<Vec<Arrival>>> {
    let Some(bytes) = list_bytes(&path(root))? else {
        return Ok(None);
    };
    // Notepad's byte order mark is not part of the first line.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let lines = bytes.split(|b| *b == b'\n');
    let lines = lines.map(|line| list_line(line.strip_suffix(b"\r").unwrap_or(line)));
    let mut seen = HashSet::new();
    let games = lines.filter_map(|line| arrival_value(&line));
    Ok(Some(games.filter(|a| seen.insert(a.game.clone())).collect()))
}

fn arrival_value(line: &str) -> Option<Arrival> {
    let dated = line.split_once(' ').and_then(|(at, name)| Some((name, at.parse::<u64>().ok()?)));
    let (name, at) = dated.map_or((line, None), |(name, at)| (name, Some(at)));
    recent_value(name).map(|game| Arrival { game, at })
}
