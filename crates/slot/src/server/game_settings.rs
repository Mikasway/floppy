//! What the player set for one game, kept under its name in four files of the card: hidden or
//! not, its screen, its core, its picture. It follows the game that takes another name, and goes
//! with the one that is purged. A file that does not read is left as it is: written back, it
//! would lose what it holds. The caller holds [`crate::save_backup::exclusive`].

use std::io;
use std::path::Path;

use serde_json::{Map, Value};
use slot_store::{atomic_write, ini, plain_file, Core, Platform, SELECTED_CORE_FILE};

use crate::game_screen::FILE as SCREEN_FILE;
use crate::video_mode::VIDEO_MODE_FILE;

const HIDDEN_FILE: &str = slot_store::VISIBILITY_FILE;
const MAX_FILE: u64 = 4 * 1024 * 1024;

/// A game as the settings name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Game<'a> {
    pub platform: Platform,
    pub stem: &'a str,
}

impl Game<'_> {
    /// How many files of the card are this game: two may differ by their extension alone.
    pub fn files(&self, root: &Path) -> usize {
        let dir = root.join("Games").join(self.platform.dir_name());
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        entries
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.file_stem().is_some_and(|s| s == self.stem) && self.platform.accepts(p))
            .count()
    }

    /// Whether another console has a game of this name.
    fn elsewhere(&self, root: &Path) -> bool {
        let others = Platform::ALL.into_iter().filter(|p| *p != self.platform);
        others.into_iter().any(|platform| Game { platform, ..*self }.files(root) > 0)
    }

    fn keyed(&self) -> String {
        format!("{}/{}", self.platform.dir_name(), self.stem)
    }
}

/// `from` is now `to`: its files have moved already. To another console, only a hidden game
/// means the same there.
pub fn carry(root: &Path, from: Game, to: Game) {
    if from == to {
        return;
    }
    let change = Change {
        from,
        to: Some(to),
        // Another file still goes by the old name, or already went by the new one.
        keep_from: from.files(root) > 0,
        keep_to: to.files(root) > 1,
    };
    edit(root, HIDDEN_FILE, |text| Some(change.hidden(text)));
    if from.platform == to.platform {
        change.rest(root);
    }
}

/// `game` is gone, and what was set for it.
pub fn drop_all(root: &Path, game: Game) {
    let change = Change {
        from: game,
        to: None,
        keep_from: game.files(root) > 0,
        keep_to: false,
    };
    edit(root, HIDDEN_FILE, |text| Some(change.hidden(text)));
    change.rest(root);
}

struct Change<'a> {
    from: Game<'a>,
    to: Option<Game<'a>>,
    keep_from: bool,
    keep_to: bool,
}

impl Change<'_> {
    fn rest(&self, root: &Path) {
        edit(root, SCREEN_FILE, |text| self.screen(text));
        edit(root, SELECTED_CORE_FILE, |text| Some(self.core(root, text)));
        edit(root, VIDEO_MODE_FILE, |text| Some(self.picture(root, text)));
    }

    fn hidden(&self, text: &str) -> String {
        let names = |line: &str, game: Game| {
            line.strip_prefix("game=")
                .and_then(|l| l.split_once('/'))
                .is_some_and(|(tag, stem)| {
                    tag.eq_ignore_ascii_case(game.platform.dir_name()) && stem == game.stem
                })
        };
        let was = text.lines().any(|l| names(l, self.from));
        let mut out: String = text
            .lines()
            .filter(|l| self.keep_from || !names(l, self.from))
            .filter(|l| self.keep_to || !self.to.is_some_and(|to| names(l, to)))
            .flat_map(|l| [l, "\n"])
            .collect();
        if let Some(to) = self.to.filter(|to| was && !to.stem.contains(['\n', '\r'])) {
            if !out.lines().any(|l| names(l, to)) {
                let tag = to.platform.dir_name().to_ascii_lowercase();
                out.push_str(&format!("game={tag}/{}\n", to.stem));
            }
        }
        out
    }

    fn screen(&self, text: &str) -> Option<String> {
        let mut all: Map<String, Value> = serde_json::from_str(text).ok()?;
        let tag = self.from.platform.dir_name();
        let Some(games) = all.get_mut(tag) else {
            return Some(text.to_string());
        };
        let games = games.as_object_mut()?;
        let before = games.clone();
        let set = games.get(self.from.stem).cloned();
        if !self.keep_from {
            games.remove(self.from.stem);
        }
        if let Some(to) = self.to {
            if !self.keep_to {
                games.remove(to.stem);
            }
            if let Some(set) = set {
                games.entry(to.stem).or_insert(set);
            }
        }
        if *games == before {
            return Some(text.to_string());
        }
        if games.is_empty() {
            all.remove(tag);
        }
        serde_json::to_string_pretty(&all).ok()
    }

    /// `<console>/<name>`, or the name alone in an older line, which any console may read.
    fn core(&self, root: &Path, text: &str) -> String {
        let lines = ini::parse(text);
        let own = lines.get(&self.from.keyed());
        let old = lines.get(self.from.stem).filter(|value| {
            Core::parse(value).is_some_and(|core| core.runs(self.from.platform))
        });
        let mut out = self.without_shared(root, text);
        if !self.keep_from {
            out = without(&out, &self.from.keyed());
        }
        if let Some(to) = self.to {
            if !self.keep_to {
                out = without(&out, &to.keyed());
            }
            out = with(&out, &to.keyed(), own.or(old));
        }
        out
    }

    fn picture(&self, root: &Path, text: &str) -> String {
        let lines = ini::parse(text);
        let out = self.without_shared(root, text);
        match self.to {
            Some(to) => with(&out, to.stem, lines.get(self.from.stem)),
            None => out,
        }
    }

    /// `text` less the lines of the name alone, but for those another game still reads.
    fn without_shared(&self, root: &Path, text: &str) -> String {
        let mut out = text.to_string();
        let ends = [(Some(self.from), self.keep_from), (self.to, self.keep_to)];
        for (game, keep) in ends {
            let Some(game) = game.filter(|_| !keep) else {
                continue;
            };
            if ini::parse(&out).contains_key(game.stem) && !game.elsewhere(root) {
                out = without(&out, game.stem);
            }
        }
        out
    }
}

fn without(text: &str, key: &str) -> String {
    ini::set(text, key, None).unwrap_or_else(|_| text.to_string())
}

/// The value under `key`, unless there is one already: another game's.
fn with(text: &str, key: &str, value: Option<&String>) -> String {
    let Some(value) = value.filter(|_| !ini::parse(text).contains_key(key)) else {
        return text.to_string();
    };
    // A name the file cannot hold could not be set on the console either.
    ini::set(text, key, Some(value)).unwrap_or_else(|_| text.to_string())
}

fn edit(root: &Path, file: &str, change: impl FnOnce(&str) -> Option<String>) {
    let path = root.join(file);
    let read = plain_file::read(&path, MAX_FILE).and_then(|bytes| {
        String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    });
    let text = match read {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return,
        Err(e) => return eprintln!("slot: server: {file} left as it is: {e}"),
    };
    let Some(out) = change(&text) else {
        return eprintln!("slot: server: {file} left as it is: it does not read");
    };
    // Compared by line: an ending alone is no reason to write.
    if out.lines().eq(text.lines()) {
        return;
    }
    if let Err(e) = atomic_write(&path, out.as_bytes()) {
        eprintln!("slot: server: could not write {file}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALPHA: Game = Game { platform: Platform::Gba, stem: "Alpha" };
    const ZETA: Game = Game { platform: Platform::Gba, stem: "Zeta" };

    /// What `carry` from Alpha to `to`, then `drop_all` of `to`, make of one file.
    fn both(file: &str, text: &str, to: Game) -> (String, String) {
        let card = tempfile::tempdir().unwrap();
        let path = card.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        carry(card.path(), ALPHA, to);
        let carried = std::fs::read_to_string(&path).unwrap();
        drop_all(card.path(), to);
        (carried, std::fs::read_to_string(&path).unwrap())
    }

    #[test]
    fn the_other_lines_stay_as_they_are() {
        let text = "shelf=GBA\r\n# mine\r\ngame=GBA/Alpha\r\ngame=gbc/Alpha\r\n";
        let (carried, dropped) = both(HIDDEN_FILE, text, ZETA);
        assert_eq!(carried, "shelf=GBA\n# mine\ngame=gbc/Alpha\ngame=gba/Zeta\n");
        assert_eq!(dropped, "shelf=GBA\n# mine\ngame=gbc/Alpha\n");
        let text = "# mine\nGBC/Alpha = mgba\nGBA/Alpha = gpsp\n";
        let (carried, dropped) = both(SELECTED_CORE_FILE, text, ZETA);
        assert_eq!(carried, "# mine\nGBC/Alpha = mgba\nGBA/Zeta = gpsp\n");
        assert_eq!(dropped, "# mine\nGBC/Alpha = mgba\n");
    }

    #[test]
    fn a_file_that_does_not_name_the_game_is_not_written_again() {
        for (file, text) in [
            (HIDDEN_FILE, "game=gba/Beta\r\n"),
            (SCREEN_FILE, r#"{"GBA":{"Beta":["dot",""]}}"#),
            (SELECTED_CORE_FILE, "GBA/Beta = gpsp\r\n"),
            (VIDEO_MODE_FILE, "Beta = stretch\r\n"),
        ] {
            assert_eq!(both(file, text, ZETA), (text.into(), text.into()), "{file}");
        }
    }

    #[test]
    fn filters_of_another_shape_are_left_alone() {
        for text in ["[]", r#"{"GBA":["Alpha"]}"#, r#"{"GBA":{"Alpha":"dot"}} x"#] {
            assert_eq!(both(SCREEN_FILE, text, ZETA).0, text);
        }
    }

    /// The other games keep theirs when the new name does not fit in the file.
    #[test]
    fn a_name_the_file_cannot_hold_loses_its_line_alone() {
        let odd = Game { platform: Platform::Gba, stem: "A = B" };
        let (carried, _) = both(VIDEO_MODE_FILE, "Alpha = stretch\nBeta = stretch\n", odd);
        assert_eq!(carried, "Beta = stretch\n");
        let (carried, dropped) = both(HIDDEN_FILE, "game=gba/Alpha\n", odd);
        assert_eq!((carried.as_str(), dropped.as_str()), ("game=gba/A = B\n", ""));
    }
}
