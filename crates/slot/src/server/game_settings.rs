//! What the player set for one game, kept under its name in five files of the card: hidden or
//! not, its screen, its picture profile, its core, its picture. It follows the game that takes
//! another name, and goes with the one that is purged. A file that does not read is left as it
//! is: written back, it would lose what it holds. The caller holds [`crate::save_backup::exclusive`].

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use slot_store::{atomic_write, ini, plain_file, sync_fs, Core, Platform, SELECTED_CORE_FILE};

use crate::game_screen::FILE as SCREEN_FILE;
use crate::picture_profile::FILE as PROFILE_FILE;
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
        self.count(root, |stem| stem == self.stem)
    }

    /// Whether two files or more share what is kept beside the games, found whatever the capitals.
    pub fn has_twin(&self, root: &Path) -> bool {
        let lower = self.stem.to_lowercase();
        self.count(root, |stem| stem.to_lowercase() == lower) > 1
    }

    fn count(&self, root: &Path, named: impl Fn(&str) -> bool) -> usize {
        let dir = root.join("Games").join(self.platform.dir_name());
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        entries
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.file_stem().and_then(|s| s.to_str()).is_some_and(&named))
            .filter(|p| self.platform.accepts(p))
            .count()
    }

    /// As [`files`](Self::files), with those that are no game for now: in a folder of the
    /// console, or under another extension. A hidden one may come back from there. All there is, when it does not read.
    fn files_and_put_aside(&self, root: &Path) -> usize {
        let mut count = 0;
        let dir = root.join("Games").join(self.platform.dir_name());
        match files_below(&dir, &mut |stem| count += usize::from(stem == self.stem)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => usize::MAX,
            _ => count,
        }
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

/// The names, less their extension, of the files in `dir` and its folders.
pub fn files_below(dir: &Path, each: &mut dyn FnMut(&str)) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            files_below(&entry.path(), each)?;
        } else if let Some(stem) = entry.path().file_stem().and_then(|s| s.to_str()) {
            each(stem);
        }
    }
    Ok(())
}

/// The games the player hid, as the file says it.
pub struct Hidden(String);

impl Hidden {
    pub fn read(root: &Path) -> io::Result<Hidden> {
        Ok(Hidden(read(root, HIDDEN_FILE)?.unwrap_or_default()))
    }

    pub fn has(&self, game: Game) -> bool {
        self.0.lines().any(|line| hides(line, game))
    }
}

fn hides(line: &str, game: Game) -> bool {
    line.strip_prefix("game=").and_then(|l| l.split_once('/')).is_some_and(|(tag, stem)| {
        tag.eq_ignore_ascii_case(game.platform.dir_name()) && stem == game.stem
    })
}

/// Before the files of `from` move: a hidden game is hidden under both names, until [`carry`].
/// An error, and nothing may move: the game would show. Says whether `to` was not hidden before,
/// for [`unhide`].
pub fn hide_first(root: &Path, from: Game, to: Game) -> io::Result<bool> {
    if from == to {
        return Ok(false);
    }
    let _one = slot_store::Visibility::hold();
    let hidden = Hidden::read(root)?;
    if !hidden.has(from) || hidden.has(to) {
        return Ok(false);
    }
    if to.stem.contains(['\n', '\r']) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "a name on two lines"));
    }
    let tag = to.platform.dir_name().to_ascii_lowercase();
    let mut out: String = hidden.0.lines().flat_map(|l| [l, "\n"]).collect();
    out.push_str(&format!("game={tag}/{}\n", to.stem));
    if out.len() as u64 > MAX_FILE {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the list would be too long to read"));
    }
    atomic_write(&root.join(HIDDEN_FILE), out.as_bytes())?;
    Ok(true)
}

/// The files could not move after [`hide_first`].
pub fn unhide(root: &Path, game: Game) {
    edit(root, HIDDEN_FILE, |text| Some(without_hidden(text, game)));
}

fn without_hidden(text: &str, game: Game) -> String {
    text.lines().filter(|l| !hides(l, game)).flat_map(|l| [l, "\n"]).collect()
}

/// `from` is now `to`: its files have moved already, after [`hide_first`]. To another console,
/// only a hidden game means the same there.
pub fn carry(root: &Path, from: Game, to: Game) {
    if from == to {
        return;
    }
    carry_hidden(root, from, to);
    // Another file still goes by the old name, or already went by the new one.
    let (keep_from, keep_to) = (from.files(root) > 0, to.files(root) > 1);
    if from.platform == to.platform {
        Change { from, to: Some(to), keep_from, keep_to, keep_shared: false }.write(root);
    } else {
        // What an old game left there. The lines of the name alone are its own if it kept it.
        let keep_shared = from.stem == to.stem;
        Change { from: to, to: None, keep_from: keep_to, keep_to, keep_shared }.write(root);
    }
}

/// The part of [`carry`] that also goes for a file that is no game for now.
pub fn carry_hidden(root: &Path, from: Game, to: Game) {
    edit(root, HIDDEN_FILE, |text| {
        let mut out = text.to_string();
        let named = |game| text.lines().any(|l| hides(l, game));
        let was = named(from);
        // The line an old game left: the one that comes was not hidden.
        if !was && named(to) && to.files_and_put_aside(root) <= 1 {
            out = without_hidden(&out, to);
        }
        // Power may be lost: the old line goes once the card holds the move.
        if was && from != to && from.files_and_put_aside(root) == 0 && sync_fs(root).is_ok() {
            out = without_hidden(&out, from);
        }
        Some(out)
    });
}

/// `game` is gone, and what was set for it.
pub fn drop_all(root: &Path, game: Game) {
    edit(root, HIDDEN_FILE, |text| {
        let out = without_hidden(text, game);
        let kept = out.lines().ne(text.lines()) && game.files_and_put_aside(root) > 0;
        Some(if kept { text.to_string() } else { out })
    });
    let keep_from = game.files(root) > 0;
    Change { from: game, to: None, keep_from, keep_to: false, keep_shared: false }.write(root);
}

/// What becomes of the screen, the core and the picture.
struct Change<'a> {
    from: Game<'a>,
    to: Option<Game<'a>>,
    keep_from: bool,
    keep_to: bool,
    /// The lines of the name alone, which any console may read, stay.
    keep_shared: bool,
}

impl Change<'_> {
    fn write(&self, root: &Path) {
        edit(root, SCREEN_FILE, |text| self.screen(text));
        edit(root, PROFILE_FILE, |text| self.profile(text));
        edit(root, crate::game_controls::FILE, |text| self.by_console(text));
        edit(root, SELECTED_CORE_FILE, |text| Some(self.core(root, text)));
        edit(root, VIDEO_MODE_FILE, |text| Some(self.picture(root, text)));
    }

    /// `None` for another shape than the console reads, which may grow a lot once indented.
    fn screen(&self, text: &str) -> Option<String> {
        serde_json::from_str::<BTreeMap<String, BTreeMap<String, [String; 2]>>>(text).ok()?;
        self.by_console(text)
    }

    fn profile(&self, text: &str) -> Option<String> {
        serde_json::from_str::<BTreeMap<String, BTreeMap<String, String>>>(text).ok()?;
        self.by_console(text)
    }

    fn by_console(&self, text: &str) -> Option<String> {
        let mut all: BTreeMap<String, BTreeMap<String, serde_json::Value>> = serde_json::from_str(text).ok()?;
        let tag = self.from.platform.dir_name();
        let Some(games) = all.get_mut(tag) else {
            return Some(text.to_string());
        };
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
                games.entry(to.stem.to_string()).or_insert(set);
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
            let Some(game) = game.filter(|_| !keep && !self.keep_shared) else {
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

/// `None` when there is no such file.
fn read(root: &Path, file: &str) -> io::Result<Option<String>> {
    match plain_file::read(&root.join(file), MAX_FILE) {
        Ok(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn edit(root: &Path, file: &str, change: impl FnOnce(&str) -> Option<String>) {
    let _one = (file == HIDDEN_FILE).then(slot_store::Visibility::hold);
    let text = match read(root, file) {
        Ok(Some(text)) => text,
        Ok(None) => return,
        Err(e) => return eprintln!("slot: server: {file} left as it is: {e}"),
    };
    let Some(out) = change(&text) else {
        return eprintln!("slot: server: {file} left as it is: it does not read");
    };
    // Compared by line: an ending alone is no reason to write.
    if out.lines().eq(text.lines()) {
        return;
    }
    if out.len() as u64 > MAX_FILE {
        return eprintln!("slot: server: {file} left as it is: too long to read once changed");
    }
    // The game went, or goes by another name: it is not one to show on the linked consoles.
    if file == HIDDEN_FILE {
        crate::sync::forget_hidden(root);
    }
    if let Err(e) = atomic_write(&root.join(file), out.as_bytes()) {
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
        hide_first(card.path(), ALPHA, to).unwrap();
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

    /// Power lost between the two: the game is hidden whichever name it has.
    #[test]
    fn a_hidden_game_is_hidden_under_both_names_until_it_has_moved() {
        let card = tempfile::tempdir().unwrap();
        let path = card.path().join(HIDDEN_FILE);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "game=gba/Alpha").unwrap();
        assert!(hide_first(card.path(), ALPHA, ZETA).unwrap());
        let both = "game=gba/Alpha\ngame=gba/Zeta\n";
        assert_eq!(std::fs::read_to_string(&path).unwrap(), both);
        assert!(!hide_first(card.path(), ALPHA, ZETA).unwrap(), "it was hidden already");
        let odd = Game { platform: Platform::Gba, stem: "Ze\nta" };
        assert!(hide_first(card.path(), ALPHA, odd).is_err());
    }

    #[test]
    fn a_file_that_does_not_name_the_game_is_not_written_again() {
        for (file, text) in [
            (HIDDEN_FILE, "game=gba/Beta\r\n"),
            (SCREEN_FILE, r#"{"GBA":{"Beta":["dot",""]}}"#),
            (PROFILE_FILE, r#"{"GBA":{"":"evening","Beta":"vivid"}}"#),
            (SELECTED_CORE_FILE, "GBA/Beta = gpsp\r\n"),
            (VIDEO_MODE_FILE, "Beta = stretch\r\n"),
        ] {
            assert_eq!(both(file, text, ZETA), (text.into(), text.into()), "{file}");
        }
    }

    #[test]
    fn a_profile_follows_its_game_and_the_console_keeps_its_own() {
        let text = r#"{"GBA":{"":"evening","Alpha":"vivid"},"GBC":{"Alpha":"off"}}"#;
        let (carried, dropped) = both(PROFILE_FILE, text, ZETA);
        let json = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
        assert_eq!(json(&carried), json(r#"{"GBA":{"":"evening","Zeta":"vivid"},"GBC":{"Alpha":"off"}}"#));
        assert_eq!(json(&dropped), json(r#"{"GBA":{"":"evening"},"GBC":{"Alpha":"off"}}"#));
    }

    #[test]
    fn filters_of_another_shape_are_left_alone() {
        for text in [
            "[]",
            r#"{"GBA":["Alpha"]}"#,
            r#"{"GBA":{"Alpha":"dot"}} x"#,
            r#"{"GBA":{"Alpha":["dot",""]},"x":[[0,0]]}"#,
            r#"{"GBA":{"Alpha":["dot",""],"Beta":["dot"]}}"#,
        ] {
            assert_eq!(both(SCREEN_FILE, text, ZETA).0, text);
        }
    }

    /// Past what is read, it would not read again.
    #[test]
    fn a_text_too_long_to_read_is_not_written() {
        let card = tempfile::tempdir().unwrap();
        let path = card.path().join(SCREEN_FILE);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "old").unwrap();
        let most = MAX_FILE as usize;
        for (size, kept) in [(most + 1, 3), (most, most)] {
            edit(card.path(), SCREEN_FILE, |_| Some("x".repeat(size)));
            assert_eq!(std::fs::metadata(&path).unwrap().len(), kept as u64);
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
