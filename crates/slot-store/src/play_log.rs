//! What was played on this card: `Config/played.txt`, one game a line, the last played first.
//! `seconds date console/name`, the numbers first because a name may hold spaces. A name alone is a
//! game played for no known time. The card is right: every write reads the file again first. A moving
//! bag, or a sync, joins in what was played on another card.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use crate::slot_state::{platform_key, recent_value};
use crate::{atomic_write, list_bytes, list_line, Platform, Recent, LIST_MAX};

const PLAYED_FILE: &str = "played.txt";

/// 2024 to 2100: a clock outside of it was never set.
const DATES: std::ops::Range<i64> = 1_704_067_200..4_102_444_800;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Played {
    pub game: Recent,
    pub secs: u64,
    /// When it was last started, in seconds since 1970; 0 when the clock was wrong or not known.
    pub at: u64,
}

/// A hundred years: more than anyone played.
const SECS_MAX: u64 = 100 * 366 * 86_400;

/// What is to be added to the file: the game goes first, `secs` longer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Turn {
    pub game: Recent,
    pub secs: u64,
    /// The date of a start; none when only time is added.
    pub at: Option<u64>,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct PlayLog {
    games: Vec<Played>,
    unread: bool,
}

/// The date to keep for `now`, 0 when it cannot be right.
pub fn play_date(now: i64) -> u64 {
    match DATES.contains(&now) {
        true => now as u64,
        false => 0,
    }
}

fn path(root: &Path) -> PathBuf {
    root.join(crate::CONFIG_DIR).join(PLAYED_FILE)
}

impl PlayLog {
    /// Held from the read to the end of the write: the page, a sync and the console each have
    /// their thread.
    pub fn hold() -> MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What a file of these bytes tells.
    pub fn parse(bytes: &[u8]) -> PlayLog {
        // Notepad's byte order mark is not part of the first line.
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let lines = bytes.split(|b| *b == b'\n');
        let lines = lines.map(|line| list_line(line.strip_suffix(b"\r").unwrap_or(line)));
        let games = one_each(lines.filter_map(|line| played_value(&line)).collect());
        PlayLog { games, unread: false }
    }

    /// What another console may say: neither a time nobody played, nor a date no clock gives, nor
    /// one to come. One of those would win for ever.
    pub fn believable(mut self) -> PlayLog {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let now = now.map_or(0, |d| play_date(d.as_secs() as i64));
        // A day more, for two clocks apart. A console that does not know the date believes them.
        let last = if now == 0 { u64::MAX } else { now + 86_400 };
        self.games.retain(|p| p.secs <= SECS_MAX && !p.game.stem.contains(char::is_control));
        for p in &mut self.games {
            p.at = i64::try_from(p.at).map_or(0, play_date);
            if p.at > last {
                p.at = 0;
            }
        }
        self
    }

    /// The file it makes.
    pub fn text(&self) -> String {
        let line = |p: &Played| {
            format!("{} {} {}/{}\n", p.secs, p.at, platform_key(p.game.platform), p.game.stem)
        };
        self.games.iter().map(line).collect()
    }

    /// The card's, or what `recents` tells of a card that has none yet.
    pub fn read(root: &Path, recents: &[Recent]) -> PlayLog {
        read(root, recents).unwrap_or_else(|e| {
            eprintln!("slot: {PLAYED_FILE}: {e}");
            PlayLog { games: Vec::new(), unread: true }
        })
    }

    /// The last played first.
    pub fn games(&self) -> &[Played] {
        &self.games
    }

    /// What it knows of one game alone.
    pub fn of(&self, platform: Platform, stem: &str) -> PlayLog {
        let is_it = |p: &&Played| p.game.platform == platform && p.game.stem == stem;
        PlayLog { games: self.games.iter().find(is_it).cloned().into_iter().collect(), unread: self.unread }
    }

    /// The file is there and does not read: nothing is known of what was played.
    pub fn unread(&self) -> bool {
        self.unread
    }

    pub fn add(&mut self, turn: &Turn) {
        let old = self.games.iter().position(|p| p.game == turn.game).map(|i| self.games.remove(i));
        let (secs, at) = old.map_or((0, 0), |p| (p.secs, p.at));
        let game = Played {
            game: turn.game.clone(),
            secs: secs.saturating_add(turn.secs),
            at: turn.at.unwrap_or(at),
        };
        self.games.insert(0, game);
    }

    /// Adds `turns` to the file, and gives what it holds then. One that does not read is left as
    /// it is.
    pub fn write(root: &Path, recents: &[Recent], turns: &[Turn]) -> std::io::Result<PlayLog> {
        let _one = Self::hold();
        let mut log = read(root, recents)?;
        for turn in turns {
            log.add(turn);
        }
        if !turns.is_empty() {
            log.put(root)?;
        }
        Ok(log)
    }

    /// With the games of another card: of one on both, the longest time and the last date, never
    /// the two times together. None when they bring nothing, as the second time.
    pub fn joined(&self, theirs: &PlayLog) -> Option<PlayLog> {
        let mine: HashMap<&Recent, &Played> = self.games.iter().map(|p| (&p.game, p)).collect();
        let more = |p: &Played| mine.get(&p.game).is_none_or(|m| p.secs > m.secs || p.at > m.at);
        if !theirs.games.iter().any(more) {
            return None;
        }
        // Of a game on both, the place of its last date is the one `one_each` keeps.
        let mut all: Vec<(u64, &Played)> = since(&self.games).chain(since(&theirs.games)).collect();
        all.sort_by_key(|(at, _)| Reverse(*at));
        let games = one_each(all.into_iter().map(|(_, p)| p.clone()).collect());
        Some(PlayLog { games, unread: false })
    }

    /// Puts [`joined`](Self::joined) in the file, and says whether that changed it.
    pub fn join(root: &Path, recents: &[Recent], theirs: &PlayLog) -> std::io::Result<bool> {
        let _one = Self::hold();
        let joined = read(root, recents)?.joined(theirs);
        joined.map_or(Ok(false), |log| log.put(root).map(|()| true))
    }

    /// The game named `stem` goes by `to`, or leaves the file. Onto a name already there, one line
    /// stays, with the longest time.
    pub fn follow(root: &Path, platform: Platform, stem: &str, to: Option<&str>) -> std::io::Result<()> {
        let _one = Self::hold();
        let mut log = read(root, &[])?;
        let is_it = |p: &Played| p.game.platform == platform && p.game.stem == stem;
        if !log.games.iter().any(is_it) {
            return Ok(());
        }
        match to {
            None => log.games.retain(|p| !is_it(p)),
            Some(new) => {
                for p in log.games.iter_mut().filter(|p| is_it(p)) {
                    p.game.stem = new.to_string();
                }
                log.games = one_each(log.games);
            }
        }
        log.put(root)
    }

    fn put(&self, root: &Path) -> std::io::Result<()> {
        let text = self.text();
        // It would not be read back: the file that is there still can be.
        if text.len() as u64 > LIST_MAX {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "list past its bound"));
        }
        atomic_write(&path(root), text.as_bytes())
    }
}

fn read(root: &Path, recents: &[Recent]) -> std::io::Result<PlayLog> {
    let games = match list_bytes(&path(root))? {
        Some(bytes) => return Ok(PlayLog::parse(&bytes)),
        None => {
            let known = |r: &Recent| Played { game: r.clone(), secs: 0, at: 0 };
            recents.iter().map(known).collect()
        }
    };
    Ok(PlayLog { games, unread: false })
}

fn played_value(line: &str) -> Option<Played> {
    let mut words = line.splitn(3, ' ');
    let mut number = || words.next()?.parse::<u64>().ok();
    let (name, secs, at) = match (number(), number()) {
        (Some(secs), Some(at)) => (words.next()?, secs, at),
        _ => (line, 0, 0),
    };
    recent_value(name).map(|game| Played { game, secs, at })
}

/// Each game with the last date from it to the end: one played by a wrong clock still was after
/// those under it.
fn since(games: &[Played]) -> impl Iterator<Item = (u64, &Played)> {
    let mut last = 0;
    let mut dates: Vec<u64> = games.iter().rev().map(|p| { last = p.at.max(last); last }).collect();
    dates.reverse();
    dates.into_iter().zip(games)
}

/// A game named twice keeps its first place, its longest time and its last date.
fn one_each(games: Vec<Played>) -> Vec<Played> {
    let mut at: HashMap<Recent, usize> = HashMap::new();
    let mut out: Vec<Played> = Vec::with_capacity(games.len());
    for p in games {
        match at.get(&p.game) {
            Some(&i) => {
                out[i].secs = out[i].secs.max(p.secs);
                out[i].at = out[i].at.max(p.at);
            }
            None => {
                at.insert(p.game.clone(), out.len());
                out.push(p);
            }
        }
    }
    out
}
