//! What a game is about: `Descriptions/<SYS>/<stem>.txt`, a few lines of plain text brought over
//! from another frontend. The player's own words are in the game's notes, never here.

use std::path::{Path, PathBuf};

use crate::notes::shown;
use crate::platform::Platform;
use crate::scan::listing;

pub const ABOUT_DIR: &str = "Descriptions";
/// The most a description weighs, in bytes: one bigger is not opened, nor taken.
pub const ABOUT_MAX: usize = 8 * 1024;

/// The game's description, its name's case aside.
pub fn find_about(root: &Path, platform: Platform, stem: &str) -> Option<PathBuf> {
    let dir = root.join(ABOUT_DIR).join(platform.dir_name());
    let name = listing(&dir).remove(&format!("{stem}.txt").to_lowercase())?;
    Some(dir.join(name))
}

pub fn read_about(path: &Path) -> std::io::Result<String> {
    let bytes = crate::plain_file::read(path, ABOUT_MAX as u64)?;
    Ok(clean_about(&String::from_utf8_lossy(&bytes)))
}

/// The text without what cannot be seen, line by line, nor empty lines around it.
pub fn clean_about(text: &str) -> String {
    let lines: Vec<String> = text.lines().map(shown).collect();
    lines.join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_cannot_be_seen_is_left_out_and_lines_stay() {
        let text = "\u{feff}\r\nA hero.\u{0}\u{1b}[31m\r\n\r\nTwo\tworlds\u{202e}. \n\n";
        assert_eq!(clean_about(text), "A hero.[31m\n\nTwo worlds.");
        assert_eq!(clean_about("\u{200b}\r\n \u{7}"), "");
    }

    #[test]
    fn it_is_found_whatever_the_case_and_never_read_past_its_bound() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("Descriptions/SNES");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(find_about(d.path(), Platform::Snes, "Game"), None);
        std::fs::write(dir.join("GAME.TXT"), [b'a'; ABOUT_MAX]).unwrap();
        let path = find_about(d.path(), Platform::Snes, "Game").unwrap();
        assert_eq!(read_about(&path).unwrap().len(), ABOUT_MAX);
        std::fs::write(&path, [b'a'; ABOUT_MAX + 1]).unwrap();
        assert!(read_about(&path).is_err());
    }
}
