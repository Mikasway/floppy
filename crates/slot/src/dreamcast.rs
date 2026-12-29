//! The Dreamcast core's own folder. Nodosumi writes in its system folder as it plays (its flash
//! ROM, its shaders, the memory cards) and stops the whole program when a write fails: a card that
//! is full, read only or pulled out would take slot down with it. So that folder is in memory, and
//! the card is only read, for the player's BIOS.

use std::io;
use std::path::{Path, PathBuf};

/// In memory, so gone when the console is switched off.
#[cfg(target_os = "linux")]
pub const SYSTEM: &str = "/tmp/slot-dreamcast";

const BIOS: &str = "dc/boot.bin";

/// Makes `system` ready for the core: the BIOS of the card's `bios` folder, or none.
pub fn prepare(bios: &Path, system: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(system.join("dc"))?;
    let to = system.join(BIOS);
    match std::fs::copy(bios.join(BIOS), &to) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let _ = std::fs::remove_file(&to);
        }
        Err(e) => return Err(e),
    }
    Ok(system.to_owned())
}

/// The console's region and language for the game named `stem`, from its tags: the BIOS turns down
/// a disc of another region.
pub fn region_options(stem: &str) -> [(&'static str, &'static str); 2] {
    let tags = slot_store::label_tags(stem).join(",").to_lowercase();
    let has = |names: &[&str]| names.iter().any(|n| tags.contains(n));
    let region = match () {
        _ if has(&["usa", "world"]) => "usa",
        _ if has(&["japan"]) => "japan",
        _ if has(&["europe", "france", "germany", "spain", "italy", "uk", "australia"]) => "europe",
        _ => "usa",
    };
    let language = match () {
        _ if region == "japan" => "japanese",
        _ if has(&["france"]) => "french",
        _ if has(&["germany"]) => "german",
        _ if has(&["spain"]) => "spanish",
        _ if has(&["italy"]) => "italian",
        _ => "english",
    };
    [("nodosumi_region", region), ("nodosumi_language", language)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_core_gets_the_cards_bios_and_nothing_is_written_on_the_card() {
        let card = tempfile::tempdir().unwrap();
        let memory = tempfile::tempdir().unwrap();
        let system = memory.path().join("dreamcast");
        prepare(card.path(), &system).unwrap();
        assert!(!system.join(BIOS).exists());
        std::fs::create_dir_all(card.path().join("dc")).unwrap();
        std::fs::write(card.path().join(BIOS), b"bios").unwrap();
        assert_eq!(prepare(card.path(), &system).unwrap(), system);
        assert_eq!(std::fs::read(system.join(BIOS)).unwrap(), b"bios");
        std::fs::remove_file(card.path().join(BIOS)).unwrap();
        prepare(card.path(), &system).unwrap();
        assert!(!system.join(BIOS).exists(), "a BIOS taken off the card stays in memory");
    }

    #[test]
    fn a_game_plays_on_a_console_of_its_region() {
        let of = |stem| region_options(stem).map(|(_, value)| value);
        assert_eq!(of("Test (USA)"), ["usa", "english"]);
        assert_eq!(of("Test (Japan) (Disc 1)"), ["japan", "japanese"]);
        assert_eq!(of("Test (France)"), ["europe", "french"]);
        assert_eq!(of("Test (Europe) (En,Fr,De)"), ["europe", "english"]);
        assert_eq!(of("Test"), ["usa", "english"]);
    }
}
