//! The Dreamcast core's own folder. Nodosumi writes in its system folder as it plays (its flash
//! ROM, its shaders, the memory cards) and stops the whole program when a write fails: a card that
//! is full, read only or pulled out would take slot down with it. So that folder is in memory, and
//! the card is only read, for the player's BIOS.

use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use slot_store::GameLanguage;

/// In memory, so gone when the console is switched off.
#[cfg(target_os = "linux")]
pub const SYSTEM: &str = "/tmp/slot-dreamcast";

const BIOS: &str = "dc/boot.bin";
/// The BIOS is 2 MB. All of this is copied to memory: a file of another kind must not fill it.
const BIOS_MAX: u64 = 4 << 20;
/// As much of a playlist as the check before a launch reads.
const LIST_MAX: u64 = 256 * 1024;
const DISCS_MAX: usize = 32;
const DISCS: [&str; 4] = ["gdi", "chd", "cdi", "cue"];

/// Makes `system` ready for the core: the BIOS of the card's `bios` folder, or none.
pub fn prepare(bios: &Path, system: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(system.join("dc"))?;
    let to = system.join(BIOS);
    let from = bios.join(BIOS);
    if std::fs::metadata(&from).is_ok_and(|m| m.len() > BIOS_MAX) {
        let _ = std::fs::remove_file(&to);
        return Err(io::Error::new(io::ErrorKind::InvalidData, "boot.bin is no Dreamcast BIOS"));
    }
    match std::fs::copy(from, &to) {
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
    let mut text = Vec::new();
    std::fs::File::open(rom)?.take(LIST_MAX).read_to_end(&mut text)?;
    let (mut list, mut discs) = (String::new(), 0);
    for line in String::from_utf8_lossy(&text).split(['\n', '\r']) {
        let line = line.trim_start_matches('\u{feff}').split('|').next().unwrap_or("").trim();
        let line = PathBuf::from(line.replace('\\', "/"));
        // A disc in the game's own folder: the check before a launch looks at no other.
        let ext = line.extension().unwrap_or_default().to_ascii_lowercase();
        let within = line.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
        if within && discs < DISCS_MAX && DISCS.iter().any(|disc| ext == *disc) {
            list.push_str(&small(&dir.join(line)).to_string_lossy());
            list.push('\n');
            discs += 1;
        }
    }
    std::fs::create_dir_all(system)?;
    let to = system.join(rom.with_extension("m3u").file_name().unwrap_or_default());
    std::fs::write(&to, list)?;
    Ok(to)
}

/// The console's region and language for the game named `stem`. The language is its tags', then
/// `picked`, the player's, for a disc that is of no one country. The region is always American: the
/// core lets any disc start on it, while on a European one Toy Commander (Europe) froze it in its
/// opening film (Nodosumi 1.4.0, NTSC and PAL alike).
pub fn region_options(stem: &str, picked: GameLanguage) -> [(&'static str, &'static str); 2] {
    let tags = slot_store::label_tags(stem).join(",").to_lowercase();
    let has = |names: &[&str]| tags.split(',').any(|tag| names.contains(&tag.trim()));
    let language = match () {
        _ if has(&["japan", "jp", "j", "ntsc-j"]) && !has(&["usa", "us", "u", "world", "ntsc-u"]) => {
            "japanese"
        }
        _ if has(&["france"]) => "french",
        _ if has(&["germany"]) => "german",
        _ if has(&["spain"]) => "spanish",
        _ if has(&["italy"]) => "italian",
        // An English disc, unless its tags list the language: "(USA) (En,Fr,Es)".
        _ if has(&["usa", "us", "u", "ntsc-u", "uk", "australia"]) && !has(&[picked.key()]) => "english",
        _ => match picked {
            GameLanguage::French => "french",
            GameLanguage::German => "german",
            GameLanguage::Spanish => "spanish",
            GameLanguage::Italian => "italian",
            GameLanguage::English | GameLanguage::Floppy => "english",
        },
    };
    [("nodosumi_region", "usa"), ("nodosumi_language", language)]
}

/// Writes `options` where the core looks as it opens. It makes its console right then, before it
/// asks for any option: those only count from a reset on.
pub fn configure(system: &Path, options: &[(&str, &str)]) -> io::Result<()> {
    std::fs::create_dir_all(system.join("dc"))?;
    let lines: String = options
        .iter()
        .map(|(key, value)| format!("{}: {value}\n", key.trim_start_matches("nodosumi_")))
        .collect();
    let config = system.join("dc/config");
    let temp = config.with_extension("tmp");
    std::fs::write(&temp, lines)
        .and_then(|()| std::fs::rename(&temp, &config))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&config);
            let _ = std::fs::remove_file(&temp);
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_write_removes_the_previous_games_config() {
        let dir = tempfile::tempdir().unwrap();
        configure(dir.path(), &[("language", "english")]).unwrap();
        std::fs::create_dir(dir.path().join("dc/config.tmp")).unwrap();
        assert!(configure(dir.path(), &[]).is_err());
        assert!(!dir.path().join("dc/config").exists());
    }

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
        let huge = std::fs::File::create(card.path().join(BIOS)).unwrap();
        huge.set_len(BIOS_MAX + 1).unwrap();
        assert!(prepare(card.path(), &system).is_err());
        assert!(!system.join(BIOS).exists(), "a file that is no BIOS fills the memory");
    }

    #[test]
    fn the_core_finds_its_language_before_it_starts() {
        let dir = tempfile::tempdir().unwrap();
        configure(dir.path(), &region_options("Test (Europe) (En,Fr)", GameLanguage::French)).unwrap();
        let config = || std::fs::read_to_string(dir.path().join("dc/config")).unwrap();
        assert_eq!(config(), "region: usa\nlanguage: french\n");
        configure(dir.path(), &region_options("Test (Japan)", GameLanguage::French)).unwrap();
        assert_eq!(config(), "region: usa\nlanguage: japanese\n", "nothing left of the last game");
    }

    #[test]
    fn a_game_finds_the_language_of_its_country_then_the_players() {
        let of = |stem, picked| {
            let [(_, region), (_, language)] = region_options(stem, picked);
            assert_eq!(region, "usa", "{stem}");
            language
        };
        let english = |stem| of(stem, GameLanguage::English);
        assert_eq!(english("Test (USA)"), "english");
        assert_eq!(english("Test (Japan) (Disc 1)"), "japanese");
        assert_eq!(english("Test (J)"), "japanese");
        assert_eq!(english("Test (Japan, USA)"), "english");
        assert_eq!(english("Test (France)"), "french");
        assert_eq!(english("Test (Europe) (En,Fr,De)"), "english");
        assert_eq!(english("Test (Ukraine)"), "english", "a word is not read inside another");
        let french = |stem| of(stem, GameLanguage::French);
        assert_eq!(french("Test"), "french");
        assert_eq!(french("Test (Europe) (En,Fr,De)"), "french");
        assert_eq!(french("Test (Germany)"), "german", "a disc of one country");
        assert_eq!(french("Test (Japan)"), "japanese");
        assert_eq!(french("Test (UK)"), "english");
        assert_eq!(french("Test (USA)"), "english");
        assert_eq!(french("Test (USA) (En,Fr,Es)"), "french");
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
        let text = "\u{feff}#EXTM3U\r\ndiscs\\1.gdi|Disc 1\r\n\r\n/dev/zero\r\n../3.gdi\r\nnotes.txt\r\ndiscs/2.gdi\r\n";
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
