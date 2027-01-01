use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use crate::slot_state::{platform_key, recent_value, Recent};
use crate::{atomic_write, Platform};

pub const VISIBILITY_FILE: &str = "Config/visibility.txt";
const MAX_FILE: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Visibility {
    games: HashMap<Platform, HashSet<String>>,
    shelves: HashSet<String>,
}

impl Visibility {
    /// Held from the read to the end of the write: the page, a sync and the console each have
    /// their thread.
    pub fn hold() -> MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn load(root: &Path) -> Self {
        Self::parse(&std::fs::read_to_string(root.join(VISIBILITY_FILE)).unwrap_or_default())
    }

    /// As [`load`](Self::load), but `None` when the file is there and does not read: what was
    /// hidden is not shown for that.
    pub fn reload(root: &Path) -> Option<Self> {
        match crate::plain_file::read(&root.join(VISIBILITY_FILE), MAX_FILE) {
            Ok(bytes) => String::from_utf8(bytes).ok().map(|text| Self::parse(&text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(Self::default()),
            Err(_) => None,
        }
    }

    fn parse(text: &str) -> Self {
        let mut visibility = Self::default();
        for line in text.lines() {
            if let Some(game) = line.strip_prefix("game=").and_then(recent_value) {
                visibility.set_game(&game, true);
            } else if let Some(shelf) = line.strip_prefix("shelf=").filter(|s| !s.is_empty()) {
                visibility.set_shelf(shelf, true);
            }
        }
        visibility
    }

    pub fn save(&self, root: &Path) -> io::Result<()> {
        let mut lines = Vec::new();
        for (&platform, games) in &self.games {
            for name in games {
                lines.push(format!("game={}/{name}\n", platform_key(platform)));
            }
        }
        lines.extend(self.shelves.iter().map(|name| format!("shelf={name}\n")));
        lines.sort_unstable();
        atomic_write(&root.join(VISIBILITY_FILE), lines.concat().as_bytes())
    }

    /// Writes what the player changed since `was`, and gives what the file holds then: what a sync
    /// brought meanwhile stays.
    pub fn save_changes(&self, was: &Self, root: &Path) -> io::Result<Self> {
        let _one = Self::hold();
        // One that does not read is written over, from what was known.
        let mut now = Self::reload(root).unwrap_or_else(|| was.clone());
        for (from, hidden) in [(was, false), (self, true)] {
            let other = if hidden { was } else { self };
            for (&platform, stems) in &from.games {
                for stem in stems.iter().filter(|stem| !other.game_hidden(platform, stem)) {
                    now.set_game(&Recent { platform, stem: stem.clone() }, hidden);
                }
            }
            for key in from.shelves.difference(&other.shelves) {
                now.set_shelf(key, hidden);
            }
        }
        now.save(root)?;
        Ok(now)
    }

    pub fn game_hidden(&self, platform: Platform, stem: &str) -> bool {
        self.games.get(&platform).is_some_and(|games| games.contains(stem))
    }

    pub fn shelf_hidden(&self, key: &str) -> bool {
        self.shelves.contains(key)
    }

    pub fn has_hidden_games(&self) -> bool {
        !self.games.is_empty()
    }

    pub fn has_hidden_shelves(&self) -> bool {
        !self.shelves.is_empty()
    }

    pub fn set_game(&mut self, game: &Recent, hidden: bool) {
        if game.stem.contains(['\n', '\r']) {
            return;
        }
        if hidden {
            self.games.entry(game.platform).or_default().insert(game.stem.clone());
        } else if let Some(games) = self.games.get_mut(&game.platform) {
            games.remove(&game.stem);
            if games.is_empty() {
                self.games.remove(&game.platform);
            }
        }
    }

    pub fn set_shelf(&mut self, key: &str, hidden: bool) {
        if key.contains(['\n', '\r']) {
            return;
        }
        if hidden {
            self.shelves.insert(key.to_owned());
        } else {
            self.shelves.remove(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_leaves_what_came_meanwhile() {
        let d = tempfile::tempdir().unwrap();
        let game = |stem: &str| Recent { platform: Platform::Gba, stem: stem.into() };
        let was = Visibility::parse("game=gba/Alpha\nshelf=gb\n");
        // A sync showed the shelf again and hid Beta.
        std::fs::create_dir_all(d.path().join("Config")).unwrap();
        std::fs::write(d.path().join(VISIBILITY_FILE), "game=gba/Alpha\ngame=gba/Beta\n").unwrap();
        let mut now = was.clone();
        now.set_game(&game("Alpha"), false);
        now.set_game(&game("Gamma"), true);
        let held = now.save_changes(&was, d.path()).unwrap();
        assert_eq!(held, Visibility::parse("game=gba/Beta\ngame=gba/Gamma\n"));
        assert_eq!(Visibility::load(d.path()), held);
    }
}
