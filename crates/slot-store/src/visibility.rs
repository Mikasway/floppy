use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;

use crate::slot_state::{platform_key, recent_value, Recent};
use crate::{atomic_write, Platform};

const FILE: &str = "Config/visibility.txt";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Visibility {
    games: HashMap<Platform, HashSet<String>>,
    shelves: HashSet<String>,
}

impl Visibility {
    pub fn load(root: &Path) -> Self {
        let mut visibility = Self::default();
        let text = std::fs::read_to_string(root.join(FILE)).unwrap_or_default();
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
        atomic_write(&root.join(FILE), lines.concat().as_bytes())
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
