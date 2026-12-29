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

/// What the core is given for `rom`. It knows a disc by its extension in small letters alone, and
/// takes any other file for a bare program that it writes over its memory; it also reads the lines
/// of a playlist as they are. So `GAME.CDI` is asked for as `GAME.cdi`, the same file on the card,
/// and a playlist is written again in `system` under its own name, which names the memory card.
pub fn playable(rom: &Path, system: &Path) -> io::Result<PathBuf> {
    let small = |path: &Path| {
        let ext = path.extension().unwrap_or_default().to_ascii_lowercase();
        let small = path.with_extension(ext);
        // A card that tells capitals apart has no such file.
        if small.is_file() { small } else { path.to_owned() }
    };
    if !rom.extension().is_some_and(|e| e.eq_ignore_ascii_case("m3u")) {
        return Ok(small(rom));
    }
    let dir = std::path::absolute(rom.parent().unwrap_or(Path::new("")))?;
    let text = std::fs::read(rom)?;
    let mut list = String::new();
    for line in String::from_utf8_lossy(&text).split(['\n', '\r']) {
        let line = line.trim_start_matches('\u{feff}').split('|').next().unwrap_or("").trim();
        if !line.is_empty() && !line.starts_with('#') {
            list.push_str(&small(&dir.join(line.replace('\\', "/"))).to_string_lossy());
            list.push('\n');
        }
    }
    std::fs::create_dir_all(system)?;
    let to = system.join(rom.file_stem().unwrap_or_default()).as_os_str().to_owned();
    let to = PathBuf::from([to, ".m3u".into()].concat());
    std::fs::write(&to, list)?;
    Ok(to)
}

/// The console's region and language for the game named `stem`, from its tags. The core lets any
/// disc start whatever the region: this is what the game finds the console set to.
pub fn region_options(stem: &str) -> [(&'static str, &'static str); 2] {
    let tags = slot_store::label_tags(stem).join(",").to_lowercase();
    let has = |names: &[&str]| tags.split(',').any(|tag| names.contains(&tag.trim()));
    let region = match () {
        _ if has(&["usa", "us", "u", "world", "ntsc-u"]) => "usa",
        _ if has(&["japan", "jp", "j", "ntsc-j"]) => "japan",
        _ if has(&[
            "europe", "eu", "e", "pal", "france", "germany", "spain", "italy", "uk", "australia",
        ]) =>
        {
            "europe"
        }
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
        assert_eq!(of("Test (PAL)"), ["europe", "english"]);
        assert_eq!(of("Test (J)"), ["japan", "japanese"]);
        assert_eq!(of("Test (Ukraine)"), ["usa", "english"], "a word is not read inside another");
        assert_eq!(of("Test"), ["usa", "english"]);
    }

    #[test]
    fn the_core_is_never_given_an_extension_in_capitals() {
        let card = tempfile::tempdir().unwrap();
        let system = card.path().join("memory");
        let disc = card.path().join("Game.v1.cdi");
        std::fs::write(&disc, b"disc").unwrap();
        assert_eq!(playable(&disc, &system).unwrap(), disc);
        assert!(!system.exists(), "a disc is played from the card");
        // Only a card that does not tell capitals apart, as the console's, has this one.
        let loud = card.path().join("Game.v1.CDI");
        if loud.is_file() {
            assert_eq!(playable(&loud, &system).unwrap(), disc);
        }
    }

    #[test]
    fn a_playlist_is_written_again_as_the_core_reads_it() {
        let card = tempfile::tempdir().unwrap();
        let system = card.path().join("memory");
        std::fs::create_dir(card.path().join("discs")).unwrap();
        for n in 1..=2 {
            std::fs::write(card.path().join(format!("discs/{n}.gdi")), b"disc").unwrap();
        }
        let list = card.path().join("Game v1.5 (USA).M3U");
        let text = "\u{feff}#EXTM3U\r\ndiscs\\1.gdi|Disc 1\r\n\r\ndiscs/2.gdi\r\n";
        std::fs::write(&list, text).unwrap();
        let given = playable(&list, &system).unwrap();
        assert_eq!(given, system.join("Game v1.5 (USA).m3u"));
        let written = std::fs::read_to_string(given).unwrap();
        let lines: Vec<&Path> = written.lines().map(Path::new).collect();
        assert_eq!(lines, [card.path().join("discs/1.gdi"), card.path().join("discs/2.gdi")]);
        assert!(lines.iter().all(|line| line.is_absolute()));
        assert_eq!(std::fs::read_to_string(&list).unwrap(), text, "the card's own is left alone");
    }
}
