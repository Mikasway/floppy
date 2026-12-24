//! What a moving bag holds: the player's saves, lists and settings, nothing else. One rule, asked
//! when a bag is made and again of every file of one that comes in.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

use super::check::safe;
use crate::sync::files::{allowed, MAX_FILE};

pub const STATE: &str = "Config/slot.state";
/// Merged with the card's, never put in their place.
pub const LISTS: [&str; 3] = [
    "Config/favorites.txt",
    "Config/finished.txt",
    "Config/recents.txt",
];
/// Every file a bag holds beside the saves.
pub const CONFIG_FILES: [&str; 15] = [
    LISTS[0],
    LISTS[1],
    LISTS[2],
    STATE,
    "Config/visibility.txt",
    "Config/series.txt",
    "Config/controls.txt",
    "Config/shortcuts.txt",
    "Config/carousel.txt",
    "Config/selected_core.txt",
    "Config/video_mode.txt",
    "Config/cart_shell.txt",
    "Config/game_screen.json",
    "Config/guides.txt",
    // The shells the player chose: the only file of Labels/.
    "Labels/cart_shell.txt",
];
/// Never in a bag, in whatever folder: accounts, networks, and what tells one card from another.
const NEVER: [&str; 6] = [
    "wifi.conf",
    "sync.conf",
    "romm.conf",
    "retroachievements.toml",
    "card-id.txt",
    "auth.json",
];
/// Files being written when the power went.
const LEFTOVERS: [&str; 3] = [".tmp", ".new", ".part"];

pub const MAX_SAVE: u64 = MAX_FILE;
pub const MAX_CONFIG: u64 = 1 << 20;

#[derive(Debug)]
pub struct BagFile {
    /// Its path from the root of the card, and its name in the bag.
    pub name: String,
    pub size: u64,
}

pub fn accepts(path: &str) -> bool {
    let is = |name: &str, list: &[&str]| list.iter().any(|n| name.eq_ignore_ascii_case(n));
    if !safe(path) || path.split('/').any(|name| is(name, &NEVER)) {
        return false;
    }
    let left = |end: &&str| path.to_ascii_lowercase().ends_with(*end);
    match path.starts_with("Saves/") {
        true => allowed(path) && !LEFTOVERS.iter().any(|end| left(end)),
        false => CONFIG_FILES.contains(&path),
    }
}

/// What this card would put in a bag, and how many of its files no bag can hold: too big, or a
/// name another card could not store. A folder that does not read is an error: the player would
/// leave the card believing the saves in it came along.
pub fn entries(root: &Path) -> io::Result<(Vec<BagFile>, usize)> {
    let mut found = Found::default();
    found.walk(root, "Saves")?;
    for name in CONFIG_FILES {
        let path = root.join(name);
        match fs::symlink_metadata(&path) {
            Ok(m) if !m.is_file() => {}
            Ok(m) if m.len() > MAX_CONFIG => found.skipped += 1,
            Ok(m) => match String::from_utf8(fs::read(&path)?) {
                Ok(_) => found.add(name.into(), m.len()),
                Err(_) => found.skipped += 1,
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    found.files.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((found.files, found.skipped))
}

#[derive(Default)]
struct Found {
    files: Vec<BagFile>,
    /// Lowercased: two names that differ by case are one file to most cards.
    names: HashSet<String>,
    skipped: usize,
}

impl Found {
    fn add(&mut self, name: String, size: u64) {
        match self.names.insert(name.to_lowercase()) {
            true => self.files.push(BagFile { name, size }),
            false => self.skipped += 1,
        }
    }

    fn walk(&mut self, root: &Path, dir: &str) -> io::Result<()> {
        let listed = match fs::read_dir(root.join(dir)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            listed => listed?,
        };
        for entry in listed {
            let entry = entry?;
            let kind = entry.file_type()?;
            let Ok(name) = entry.file_name().into_string() else {
                self.skipped += 1;
                continue;
            };
            if name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            let path = format!("{dir}/{name}");
            if kind.is_dir() {
                self.walk(root, &path)?;
            } else if accepts(&path) {
                match entry.metadata()?.len() {
                    size if size > MAX_SAVE => self.skipped += 1,
                    size => self.add(path, size),
                }
            } else if !safe(&path) {
                self.skipped += 1;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, path: &str, body: &[u8]) {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    fn names(root: &Path) -> Vec<String> {
        let (files, _) = entries(root).unwrap();
        files.into_iter().map(|f| f.name).collect()
    }

    #[test]
    fn saves_lists_and_settings_go_in() {
        let d = tempfile::tempdir().unwrap();
        let mut all: Vec<String> = CONFIG_FILES.map(String::from).to_vec();
        all.extend(
            [
                "Saves/GBA/Alpha.sav",
                "Saves/PORTS/doom/settings.cfg",
                "Saves/PSP/SAVEDATA/ULUS1/DATA.BIN",
                "Saves/RetroAchievements/abc/unlocks.json",
                "Saves/SNES/Beta.srm",
            ]
            .map(String::from),
        );
        for name in &all {
            put(d.path(), name, b"x");
        }
        all.sort();
        assert_eq!(names(d.path()), all);
    }

    #[test]
    fn secrets_leftovers_and_the_rest_of_the_card_stay_out() {
        let d = tempfile::tempdir().unwrap();
        let out = [
            "Config/wifi.conf",
            "Config/sync.conf",
            "Config/romm.conf",
            "Config/retroachievements.toml",
            "Config/card-id.txt",
            "Config/other.txt",
            "Labels/GBA/Alpha.png",
            "Labels/other.txt",
            "Saves/RetroAchievements/abc/auth.json",
            "Saves/RetroAchievements/auth.json",
            "Saves/RetroAchievements/abc/old/AUTH.json",
            "Saves/PORTS/doom/wifi.conf",
            "Saves/PSP/SYSTEM/ppsspp.ini",
            "Saves/PSP/PPSSPP_STATE/x.ppst",
            "Saves/GBA/.Alpha.sav.12.0.tmp",
            "Saves/GBA/Alpha.sav.tmp",
            "Saves/PORTS/doom/settings.cfg.new",
            "Saves/GBA/Alpha.sav.part",
            "Saves/loose.sav",
            "States/GBA/mgba/Alpha/resume.state",
            "Backups/web/2026-01-02/Saves/GBA/Alpha.sav",
            "Games/GBA/Alpha.gba",
            "System/slot",
            "Cache/x",
        ];
        for name in out {
            put(d.path(), name, b"x");
            assert!(!accepts(name), "{name}");
        }
        put(d.path(), "Saves/GBA/Alpha.sav", b"x");
        assert_eq!(names(d.path()), ["Saves/GBA/Alpha.sav"]);
    }

    #[test]
    fn what_no_bag_can_hold_is_left_and_counted() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Saves/GBA/Alpha.sav", b"x");
        put(d.path(), "Config/controls.txt", b"\xff\xfe");
        put(
            d.path(),
            "Config/guides.txt",
            &vec![b'a'; MAX_CONFIG as usize + 1],
        );
        let big = std::fs::File::create(d.path().join("Saves/GBA/Big.sav")).unwrap();
        big.set_len(MAX_SAVE + 1).unwrap();
        let (files, skipped) = entries(d.path()).unwrap();
        assert_eq!((files.len(), skipped), (1, 3));
    }

    #[test]
    fn a_card_with_no_saves_has_an_empty_bag() {
        let d = tempfile::tempdir().unwrap();
        assert!(names(d.path()).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn links_stay_out() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Config/wifi.conf", b"secret");
        put(d.path(), "Saves/GBA/Alpha.sav", b"x");
        let link = |to: &str, at: &str| {
            std::os::unix::fs::symlink(d.path().join(to), d.path().join(at)).unwrap();
        };
        link("Config/wifi.conf", "Saves/GBA/Beta.sav");
        link("Config", "Saves/SNES");
        link("Config/wifi.conf", "Config/controls.txt");
        assert_eq!(names(d.path()), ["Saves/GBA/Alpha.sav"]);
    }
}
