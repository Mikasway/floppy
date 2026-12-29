//! A memory card that a core keeps in a file of its own, not in its save RAM: the Dreamcast's.
//! Nodosumi has one per controller port, `<folder>/<game>/vmu<port>.bin`, opened at each access.
//! The first is handed over as the game's save RAM; the other ports are links to it, so a game
//! that saves on any of them saves on the one that is kept.

use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

/// A VMU: 256 blocks of 512 bytes.
const CARD_BYTES: usize = 128 * 1024;
/// Where its list of files is: blocks 241 to 253, 32 bytes a file, the first 0 when there is none.
const FILES: std::ops::Range<usize> = 241 * 512..254 * 512;

pub(crate) struct CardFile {
    folder: PathBuf,
    card: Option<PathBuf>,
    /// The game started on a save: its card is the player's even with no file left on it.
    given: bool,
}

impl CardFile {
    pub(crate) fn new(folder: PathBuf) -> CardFile {
        CardFile { folder, card: None, given: false }
    }

    /// Empties the folder of the last game's card and makes the place of the one for `rom`.
    pub(crate) fn start(&mut self, rom: &Path) -> Result<()> {
        (self.card, self.given) = (None, false);
        match std::fs::remove_dir_all(&self.folder) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let game = self.folder.join(game_of(rom).ok_or(ErrorKind::InvalidInput)?);
        std::fs::create_dir_all(&game)?;
        #[cfg(unix)]
        for port in 1..4 {
            std::os::unix::fs::symlink("vmu0.bin", game.join(format!("vmu{port}.bin")))?;
        }
        self.card = Some(game.join("vmu0.bin"));
        Ok(())
    }

    /// The card, once there is something of the player's on it.
    pub(crate) fn read(&self) -> Option<Vec<u8>> {
        let bytes = std::fs::read(self.card.as_ref()?).ok()?;
        let whole = bytes.len() == CARD_BYTES;
        let used = whole && bytes[FILES].chunks(32).any(|file| file[0] != 0);
        (whole && (self.given || used)).then_some(bytes)
    }

    pub(crate) fn write(&mut self, bytes: &[u8]) -> Result<()> {
        if bytes.len() != CARD_BYTES {
            return Err(Error::new(ErrorKind::InvalidData, "not a Dreamcast memory card"));
        }
        std::fs::write(self.card.as_ref().ok_or(ErrorKind::NotFound)?, bytes)?;
        self.given = true;
        Ok(())
    }
}

/// The name the core gives a game's folder (its `vmu_set_game`): the file's, or its folder's when
/// the file has a name any disc could have.
fn game_of(rom: &Path) -> Option<String> {
    let name = rom.file_name()?.to_str()?;
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    if ["disc", "game", "track", "image"].iter().any(|any| stem.eq_ignore_ascii_case(any)) {
        return Some(rom.parent()?.file_name()?.to_str()?.to_owned());
    }
    Some(stem.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(files: u8) -> Vec<u8> {
        let mut bytes = vec![0u8; CARD_BYTES];
        bytes[255 * 512] = 0x55;
        bytes[FILES.start + 32] = files;
        bytes
    }

    #[test]
    fn a_game_starts_on_its_save_and_never_on_the_last_games() {
        let d = tempfile::tempdir().unwrap();
        let mut c = CardFile::new(d.path().join("vmu"));
        assert!(c.write(&card(0x33)).is_err(), "no game yet");
        c.start(Path::new("Games/DC/A.b (USA).chd")).unwrap();
        let file = d.path().join("vmu/A.b (USA)/vmu0.bin");
        assert_eq!(c.read(), None);
        c.write(&card(0x33)).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), card(0x33));
        // The game changes it.
        std::fs::write(&file, card(0xcc)).unwrap();
        assert_eq!(c.read(), Some(card(0xcc)));
        c.start(Path::new("Games/DC/A.b (USA).chd")).unwrap();
        assert_eq!(c.read(), None, "a card left in memory came back");
        c.start(Path::new("Games/DC/Crazy/Disc.gdi")).unwrap();
        assert!(d.path().join("vmu/Crazy").is_dir());
        assert!(!file.exists());
    }

    /// The core formats a card as soon as a game looks for one: that is no save, and must not
    /// take the place of one on another console.
    #[test]
    fn an_empty_card_is_a_save_only_for_a_game_that_had_one() {
        let d = tempfile::tempdir().unwrap();
        let mut c = CardFile::new(d.path().join("vmu"));
        c.start(Path::new("A.chd")).unwrap();
        let file = d.path().join("vmu/A/vmu0.bin");
        std::fs::write(&file, card(0)).unwrap();
        assert_eq!(c.read(), None);
        c.write(&card(0x33)).unwrap();
        std::fs::write(&file, card(0)).unwrap();
        assert_eq!(c.read(), Some(card(0)), "the player deleted their last file");
        std::fs::write(&file, b"cut").unwrap();
        assert_eq!(c.read(), None);
        assert!(c.write(b"cut").is_err(), "a save of another size is refused, not cut");
    }

    #[cfg(unix)]
    #[test]
    fn what_is_saved_on_another_port_is_on_the_card_kept() {
        let d = tempfile::tempdir().unwrap();
        let mut c = CardFile::new(d.path().join("vmu"));
        c.start(Path::new("A.chd")).unwrap();
        std::fs::write(d.path().join("vmu/A/vmu2.bin"), card(0x33)).unwrap();
        assert_eq!(c.read(), Some(card(0x33)));
    }
}
