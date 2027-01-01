//! What a moving bag holds: the player's saves, lists and settings, nothing else. One rule, asked
//! when a bag is made and again of every file of one that comes in.

use std::collections::HashSet;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use slot_store::{collection_name_ok, list_line, COLLECTIONS_DIR, COLLECTIONS_MAX};

use super::check::safe;
use super::Fault;
use crate::server::reserved::SECRETS;
use crate::sync::files::{allowed, MAX_FILE};

/// What [`allowed`] takes, in bytes.
const MAX_PATH: usize = 400;

pub const STATE: &str = "Config/slot.state";
pub const VISIBILITY: &str = "Config/visibility.txt";
/// Merged with the card's, never put in their place.
pub const LISTS: [&str; 3] = [
    "Config/favorites.txt",
    "Config/finished.txt",
    "Config/recents.txt",
];
/// What was played, joined too: by the time and the date of each game.
pub const PLAYED: &str = "Config/played.txt";
/// The statuses of the games, for those that have none on the card. One that does not read, or too
/// big, is left out of a bag that comes in, and stops nothing.
pub const STATUS: &str = "Config/status.txt";
/// The automatic collections an older slot ticked: no longer read, passed over in a bag from then.
pub const OLD_SERIES: &str = "Config/series.txt";
/// Every file a bag holds beside the saves.
pub const CONFIG_FILES: [&str; 19] = [
    LISTS[0],
    LISTS[1],
    LISTS[2],
    PLAYED,
    STATUS,
    STATE,
    VISIBILITY,
    "Config/controls.txt",
    "Config/shortcuts.txt",
    "Config/carousel.txt",
    "Config/selected_core.txt",
    "Config/video_mode.txt",
    "Config/cart_shell.txt",
    slot_store::CART_FORM_FILE,
    "Config/game_screen.json",
    crate::picture_profile::FILE,
    crate::game_controls::FILE,
    "Config/guides.txt",
    // The shells the player chose: the only file of Labels/.
    "Labels/cart_shell.txt",
];
/// Files being written when the power went.
const LEFTOVERS: [&str; 3] = [".tmp", ".new", ".part"];

pub const MAX_SAVE: u64 = MAX_FILE;
pub const MAX_CONFIG: u64 = 1 << 20;
/// Of a list: joining two compares each game of one with those of the other.
pub const MAX_LINES: usize = 5000;

#[derive(Debug)]
pub struct BagFile {
    /// Its path from the root of the card, and its name in the bag.
    pub name: String,
    pub size: u64,
}

pub fn accepts(path: &str) -> bool {
    let is = |name: &str, list: &[&str]| list.iter().any(|n| name.eq_ignore_ascii_case(n));
    if !safe(path) || path.split('/').any(|name| is(name, &SECRETS)) {
        return false;
    }
    let left = |end: &&str| path.to_ascii_lowercase().ends_with(*end);
    match path.strip_prefix("Saves/") {
        Some(rest) => !achievements(rest) && allowed(path) && !LEFTOVERS.iter().any(left),
        None => CONFIG_FILES.contains(&path) || collection_name(path).is_some(),
    }
}

pub fn collection_name(path: &str) -> Option<&str> {
    let file = path.strip_prefix("Collections/")?;
    let (name, ext) = file.rsplit_once('.')?;
    (ext.eq_ignore_ascii_case("txt") && collection_name_ok(name)).then_some(name)
}

pub fn collection_bytes(root: &Path, path: &str) -> io::Result<Vec<u8>> {
    let file = root.join(path);
    if collection_name(path).is_none() || !fs::symlink_metadata(root.join(COLLECTIONS_DIR))?.is_dir()
        || !fs::symlink_metadata(&file)?.is_file()
    {
        return Err(io::Error::new(ErrorKind::InvalidInput, "not a plain collection file"));
    }
    slot_store::plain_file::read(&file, MAX_CONFIG)
}

/// The folder of RetroAchievements, whose service holds its files in memory and writes them back.
/// A card also answers to its short name, `RETROA~1`, and no console's folder has such a one.
fn achievements(saves: &str) -> bool {
    let folder = saves.split('/').next().unwrap_or_default();
    folder.eq_ignore_ascii_case("RetroAchievements") || short_name(saves)
}

fn short_name(saves: &str) -> bool {
    saves
        .split('/')
        .next()
        .is_some_and(|folder| folder.contains('~'))
}

/// Whether a file of `Config` is the text it should be. A list may be in ANSI, as a PC saves it:
/// what reads the lists of a card takes both.
pub fn text(path: &str, bytes: &[u8]) -> bool {
    if collection_name(path).is_some() {
        return ansi(bytes);
    }
    let list = LISTS.contains(&path) || path == PLAYED || path == STATUS;
    std::str::from_utf8(bytes).is_ok() || (list && ansi(bytes))
}

/// Whether what is not UTF-8 is a list in ANSI, and not one in UTF-16 or a damaged one: no game
/// would be read in those.
fn ansi(bytes: &[u8]) -> bool {
    let wide = bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff");
    let written = |c: char| !c.is_control() || matches!(c, '\t' | '\r');
    let mut lines = bytes.split(|b| *b == b'\n');
    !wide && lines.all(|line| list_line(line).chars().all(written))
}

/// Whether a list has more games than two can be joined of while the player waits.
pub fn too_long(path: &str, bytes: &[u8]) -> bool {
    let ended = bytes.iter().filter(|b| **b == b'\n').count();
    let last = bytes.last().is_some_and(|b| *b != b'\n');
    (LISTS.contains(&path) || collection_name(path).is_some()) && ended + usize::from(last) > MAX_LINES
}

/// What this card would put in a bag, and how many of its files no bag can hold: too big, or a
/// name another card could not store. A folder that does not read is an error: the player would
/// leave the card believing the saves in it came along.
pub fn entries(root: &Path) -> Result<(Vec<BagFile>, usize), Fault> {
    let mut found = Found::default();
    found.walk(root, "Saves")?;
    found.collections(root)?;
    for name in CONFIG_FILES {
        let path = root.join(name);
        let unread = |e: io::Error| Fault::unread(name, &e);
        match fs::symlink_metadata(&path) {
            Ok(m) if !m.is_file() => {}
            Ok(m) if m.len() > MAX_CONFIG => found.skipped += 1,
            Ok(m) => match fs::read(&path).map_err(unread)? {
                bytes if text(name, &bytes) && !too_long(name, &bytes) => {
                    found.add(name.into(), m.len())
                }
                _ => found.skipped += 1,
            },
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(unread(e)),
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

    fn collections(&mut self, root: &Path) -> Result<(), Fault> {
        let dir = root.join(COLLECTIONS_DIR);
        let unread = |e: io::Error| Fault::unread(COLLECTIONS_DIR, &e);
        match fs::symlink_metadata(&dir) {
            Ok(meta) if !meta.is_dir() => return Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(unread(e)),
            _ => {}
        }
        let mut files = fs::read_dir(&dir).map_err(unread)?
            .collect::<Result<Vec<_>, _>>().map_err(unread)?;
        files.sort_by_cached_key(|e| (e.file_name().to_string_lossy().to_lowercase(), e.file_name()));
        let mut count = 0;
        for file in files {
            let Ok(name) = file.file_name().into_string() else { continue; };
            let path = format!("{COLLECTIONS_DIR}/{name}");
            if collection_name(&path).is_none() || !file.file_type().map_err(unread)?.is_file() {
                continue;
            }
            if !accepts(&path) || count >= COLLECTIONS_MAX || file.metadata().map_err(unread)?.len() > MAX_CONFIG {
                self.skipped += 1;
                continue;
            }
            let bytes = match collection_bytes(root, &path) {
                Ok(bytes) => bytes,
                Err(e) if matches!(e.kind(), ErrorKind::InvalidData | ErrorKind::InvalidInput | ErrorKind::NotFound) => {
                    self.skipped += 1;
                    continue;
                }
                Err(e) => return Err(Fault::unread(&path, &e)),
            };
            if text(&path, &bytes) && !too_long(&path, &bytes) && bytes.len() as u64 <= MAX_CONFIG {
                let before = self.files.len();
                self.add(path, bytes.len() as u64);
                count += self.files.len() - before;
            } else {
                self.skipped += 1;
            }
        }
        Ok(())
    }

    fn walk(&mut self, root: &Path, dir: &str) -> Result<(), Fault> {
        let unread = |e: io::Error| Fault::unread(dir, &e);
        let listed = match fs::read_dir(root.join(dir)) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            listed => listed.map_err(unread)?,
        };
        for entry in listed {
            let entry = entry.map_err(unread)?;
            let kind = entry.file_type().map_err(unread)?;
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
            } else if !kind.is_file() {
                // A pipe would be read without end.
            } else if accepts(&path) {
                match entry.metadata().map_err(unread)?.len() {
                    size if size > MAX_SAVE => self.skipped += 1,
                    size => self.add(path, size),
                }
            } else if !safe(&path) || path.len() > MAX_PATH || short_name(&path["Saves/".len()..]) {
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
            "Saves/RetroAchievements/abc/unlocks.json",
            "Saves/retroachievements/abc/unlocks.json",
            "Saves/RETROA~1/abc/unlocks.json",
            "Saves/RETROA~1/abc/AUTH~1.JSO",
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
    fn a_list_saved_in_ansi_comes_along() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Config/finished.txt", b"gba/Pok\xe9mon\n");
        let (files, skipped) = entries(d.path()).unwrap();
        assert_eq!((files.len(), skipped), (1, 0));
    }

    #[test]
    fn a_list_saved_in_utf_16_is_left_and_counted() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), LISTS[0], b"\xff\xfeg\0b\0a\0/\0A\0\n\0");
        let (files, skipped) = entries(d.path()).unwrap();
        assert_eq!((files.len(), skipped), (0, 1));
    }

    #[test]
    fn a_list_is_text_in_utf_8_or_in_ansi() {
        for list in [
            &b""[..],
            "gba/Pok\u{e9}mon\n".as_bytes(),
            b"gba/Pok\xe9mon\r\n\tgba/L\x92\x8cuf\r\n",
            b"\xef\xbb\xbfgba/Pok\xe9mon\r\n",
            // A line of each: the second byte of the first is none of ANSI's.
            b"gba/\xc3\x81\ngba/Pok\xe9mon\n",
        ] {
            assert!(text(LISTS[0], list), "{list:?}");
        }
        for list in [
            &b"\xff\xfeg\0b\0a\0"[..],
            b"\xfe\xff\0g\0b\0a",
            b"\xff\xfegba",
            b"gba/Pok\xe9mon\n\0\0",
            b"gba/Pok\xe9mon\n\x07",
            b"gba/\xe9\x81\n",
        ] {
            assert!(!text(LISTS[0], list), "{list:?}");
        }
        assert!(!text("Config/controls.txt", b"caf\xe9"));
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

    #[test]
    fn too_long_a_path_or_a_list_is_left_and_counted() {
        let d = tempfile::tempdir().unwrap();
        // As the card may have it, longer than a bag takes, in names short enough to be made.
        let deep = format!(
            "Saves/PORTS/doom/{}x.cfg",
            format!("{}/", "d".repeat(95)).repeat(4)
        );
        let at = d.path().join(&deep);
        // Windows only makes such a path when asked for it by its full name.
        let at = match cfg!(windows) {
            true => format!(r"\\?\{}", at.display()).replace('/', r"\").into(),
            false => at,
        };
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, b"x").unwrap();
        put(d.path(), LISTS[0], "a\n".repeat(MAX_LINES + 1).as_bytes());
        put(d.path(), LISTS[1], "a\n".repeat(MAX_LINES).as_bytes());
        let root = d.path().canonicalize().unwrap();
        let (files, skipped) = entries(&root).unwrap();
        let names: Vec<_> = files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!((names, skipped), (vec![LISTS[1]], 2));
    }

    #[test]
    fn a_folder_that_could_be_a_short_name_is_left_and_counted() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Saves/Mine~/x.sav", b"x");
        put(d.path(), "Saves/RetroAchievements/abc/unlocks.json", b"x");
        let (files, skipped) = entries(d.path()).unwrap();
        assert_eq!((files.len(), skipped), (0, 1));
    }

    #[test]
    fn a_last_line_that_does_not_end_counts() {
        let list = "a\n".repeat(MAX_LINES);
        assert!(!too_long(LISTS[0], list.as_bytes()));
        assert!(!too_long(LISTS[0], list.trim_end().as_bytes()));
        assert!(too_long(LISTS[0], format!("{list}a").as_bytes()));
    }

    /// Opening one waits for whoever writes in it: nobody.
    #[cfg(unix)]
    #[test]
    fn a_pipe_is_no_save() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Saves/GBA/Alpha.sav", b"x");
        let pipe = d.path().join("Saves/GBA/x.sav");
        let made = std::process::Command::new("mkfifo").arg(pipe).status();
        assert!(made.unwrap().success());
        assert_eq!(names(d.path()), ["Saves/GBA/Alpha.sav"]);
    }
}
