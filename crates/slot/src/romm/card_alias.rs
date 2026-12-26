//! Whether the card takes a new game's name for another's: a card also answers to names it does
//! not list, and which ones depends on how it is mounted. So the card itself is asked.

use std::io::{self, ErrorKind};
use std::path::Path;

use slot_store::{Core, Platform, SCREENSHOTS_DIR};

/// What Floppy and its cores put after a game's name for a save. In the folder of its console,
/// or in `Saves` itself for the disks Nestopia writes to.
const SAVE_EXTS: [&str; 7] = ["sav", "srm", "nv", "mcr", "brm", "ups", "ips"];
/// The most names read in one folder.
const MAX_LISTED: usize = 4096;

/// Whether a game called `stem`, or what it would keep on the card, is already there under another
/// name. An error when the card does not tell.
pub(super) fn is_anothers(root: &Path, platform: Platform, stem: &str) -> io::Result<bool> {
    let console = platform.dir_name();
    // The same short name with another extension: the two would share all they keep.
    let games = root.join("Games").join(console);
    let zip = platform.takes_zip().then_some("zip");
    let exts = platform.extensions().iter().copied();
    // A short name keeps three letters of its extension.
    let cut = exts
        .clone()
        .filter_map(|ext| ext.get(..3).filter(|cut| *cut != ext));
    for ext in exts.chain(cut).chain(zip) {
        // A card that tells capitals apart answers to a short name in capitals only.
        for ext in [ext, &ext.to_ascii_uppercase()] {
            if is_alias(&games, &format!("{stem}.{ext}"))? {
                return Ok(true);
            }
        }
    }
    let saves = root.join("Saves");
    for dir in [saves.join(console), saves] {
        for ext in SAVE_EXTS {
            if is_alias(&dir, &format!("{stem}.{ext}"))? {
                return Ok(true);
            }
        }
    }
    let states = root.join("States").join(console);
    for core in Core::ALL {
        if is_alias(&states.join(core.as_str()), stem)? {
            return Ok(true);
        }
    }
    is_alias(&root.join(SCREENSHOTS_DIR).join(console), stem)
}

/// Whether the card finds `name` in `dir` without listing it.
fn is_alias(dir: &Path, name: &str) -> io::Result<bool> {
    match std::fs::symlink_metadata(dir.join(name)) {
        Ok(_) => Ok(!listed(dir, name, MAX_LISTED)?),
        // A name too long for the card is not on it.
        Err(e) => match e.kind() {
            ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::InvalidFilename => {
                Ok(false)
            }
            _ => Err(e),
        },
    }
}

/// `name` as every game's name is compared. In small letters: in capitals, a sharp s would be two
/// s, and a dotless i an i. A small sigma has two forms.
pub(super) fn fold(name: &str) -> String {
    let small = name.to_lowercase();
    small
        .chars()
        .map(|c| if c == '\u{3c2}' { '\u{3c3}' } else { c })
        .collect()
}

/// Whether `dir` lists `name`, in any case. An error past `most` names without it.
fn listed(dir: &Path, name: &str, most: usize) -> io::Result<bool> {
    let name = fold(name);
    for (count, entry) in std::fs::read_dir(dir)?.enumerate() {
        if count == most {
            return Err(io::Error::other("too many names in one folder"));
        }
        if fold(&entry?.file_name().to_string_lossy()) == name {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::romm::install::in_the_way;
    use std::fs;
    use std::path::PathBuf;

    const LONG: &str = "Pokemon Emeraude";

    /// Every place a game called `stem` keeps something, as this console and its cores name it.
    fn places(stem: &str) -> Vec<(Platform, PathBuf)> {
        let mut all = vec![
            (Platform::Gba, format!("Saves/GBA/{stem}.sav")),
            (Platform::Gba, format!("Saves/GBA/{stem}.srm")),
            (Platform::NeoGeo, format!("Saves/NEOGEO/{stem}.nv")),
            (Platform::NeoGeo, format!("Saves/NEOGEO/{stem}.mcr")),
            (Platform::NeoGeo, format!("Saves/NEOGEO/{stem}.brm")),
            (Platform::Nes, format!("Saves/{stem}.sav")),
            (Platform::Nes, format!("Saves/{stem}.ups")),
            (Platform::Nes, format!("Saves/{stem}.ips")),
            (Platform::Ps1, format!("Screenshots/PS1/{stem}/a.png")),
            (Platform::Snes, format!("Games/SNES/{stem}.sfc")),
            (Platform::Snes, format!("Games/SNES/{stem}.zip")),
            (Platform::NeoGeo, format!("Games/NEOGEO/{stem}.zip")),
        ];
        for core in Core::ALL {
            let state = format!("States/GBA/{}/{stem}/resume.state", core.as_str());
            all.push((Platform::Gba, state));
        }
        all.into_iter().map(|(p, at)| (p, at.into())).collect()
    }

    fn put(root: &Path, at: &Path) {
        let at = root.join(at);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, b"mine").unwrap();
    }

    /// Tries `others` on a card holding one thing of the game `LONG`, for each it may hold.
    /// Those the card answers to must be told, and no other. Returns how many it answered to.
    fn try_names(parent: &Path, others: &[&str]) -> usize {
        let mut answered = 0;
        for (platform, at) in places(LONG) {
            let card = tempfile::tempdir_in(parent).unwrap();
            put(card.path(), &at);
            for other in others {
                let named = PathBuf::from(at.to_string_lossy().replace(LONG, other));
                let there = card.path().join(&named).exists();
                answered += usize::from(there);
                let told = is_anothers(card.path(), platform, other).unwrap();
                assert_eq!(told, there, "{}", named.display());
            }
        }
        answered
    }

    #[cfg(windows)]
    #[test]
    fn a_short_name_of_another_game_is_told() {
        let answered = try_names(&std::env::temp_dir(), &["POKEMO~1", "pokemo~1"]);
        assert_eq!(answered, 2 * places(LONG).len(), "no short name to try");
    }

    /// A folder made to tell capitals apart, as some mounts of a card do.
    #[cfg(windows)]
    #[test]
    fn a_short_name_found_in_capitals_only_is_told() {
        for (platform, ext, short) in [
            (Platform::Snes, "sfc", "SFC"),
            (Platform::Nes, "unif", "UNI"),
        ] {
            let card = tempfile::tempdir().unwrap();
            let games = card.path().join("Games").join(platform.dir_name());
            fs::create_dir_all(&games).unwrap();
            let set = std::process::Command::new("fsutil")
                .args(["file", "setCaseSensitiveInfo"])
                .arg(&games)
                .arg("enable")
                .output()
                .unwrap();
            assert!(set.status.success(), "{set:?}");
            fs::write(games.join(format!("{LONG}.{ext}")), b"mine").unwrap();
            assert!(games.join(format!("POKEMO~1.{short}")).exists());
            let small = short.to_ascii_lowercase();
            assert!(!games.join(format!("POKEMO~1.{small}")).exists());
            assert!(
                is_anothers(card.path(), platform, "POKEMO~1").unwrap(),
                "{ext}"
            );
            assert!(!is_anothers(card.path(), platform, LONG).unwrap(), "{ext}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_found_without_its_last_dot_or_space_is_told() {
        let card = tempfile::tempdir().unwrap();
        put(card.path(), Path::new("States/GBA/mgba/Zelda/resume.state"));
        put(card.path(), Path::new("Screenshots/PS1/Zelda/a.png"));
        for platform in [Platform::Gba, Platform::Ps1] {
            for name in ["Zelda.", "Zelda ", "Zelda. ."] {
                let told = is_anothers(card.path(), platform, name).unwrap();
                assert!(told, "{platform:?} {name:?}");
            }
        }
    }

    /// On a vfat card, as the console mounts it: `SLOT_VFAT=<folder> <test> --ignored`. With no
    /// number at the end of short names (`nonumtail`) the first one answers, else the second.
    #[cfg(unix)]
    #[test]
    #[ignore = "needs SLOT_VFAT, a folder of a vfat card"]
    fn a_vfat_card_tells_the_names_it_answers_to() {
        let parent = PathBuf::from(std::env::var_os("SLOT_VFAT").expect("SLOT_VFAT is not set"));
        let answered = try_names(&parent, &["POKEMONE", "POKEMO~1"]);
        assert!(answered >= places(LONG).len(), "answered {answered} times");

        // A short name in capitals, extension and all, and cut to three letters.
        for (platform, ext, short, sent) in [
            (Platform::Snes, "smc", "SMC", "SMC"),
            (Platform::Snes, "sfc", "SFC", "smc"),
            (Platform::Nes, "unif", "UNI", "nes"),
        ] {
            let card = tempfile::tempdir_in(&parent).unwrap();
            let games = Path::new("Games").join(platform.dir_name());
            put(card.path(), &games.join(format!("{LONG}.{ext}")));
            let games = card.path().join(games);
            let mut answered = 0;
            for other in ["POKEMONE", "POKEMO~1"] {
                let there = games.join(format!("{other}.{short}")).exists();
                answered += usize::from(there);
                let name = format!("{other}.{sent}");
                let why = in_the_way(card.path(), &games, platform, &name);
                assert_eq!(why.is_some(), there, "{name}");
            }
            assert!(answered >= 1, "no short name for .{ext}");
        }

        let card = tempfile::tempdir_in(&parent).unwrap();
        put(card.path(), Path::new("States/GBA/mgba/Zelda/resume.state"));
        assert!(card.path().join("States/GBA/mgba/Zelda.").exists());
        assert!(is_anothers(card.path(), Platform::Gba, "Zelda.").unwrap());
        assert!(!is_anothers(card.path(), Platform::Gba, "ZELDA").unwrap());
    }

    #[test]
    fn what_a_game_left_under_its_own_name_is_its_own() {
        for name in ["Pokemon Emeraude", "pokemon emeraude", "POKEMON EMERAUDE"] {
            for (platform, at) in places(LONG) {
                let card = tempfile::tempdir().unwrap();
                put(card.path(), &at);
                let told = is_anothers(card.path(), platform, name).unwrap();
                assert!(!told, "{name} {}", at.display());
            }
        }
    }

    /// Not a game, and listed: it does not stand for another one.
    #[test]
    fn the_neo_geo_bios_is_not_an_alias() {
        let card = tempfile::tempdir().unwrap();
        put(card.path(), Path::new("Games/NEOGEO/neogeo.zip"));
        assert!(!is_anothers(card.path(), Platform::NeoGeo, "neogeo").unwrap());
    }

    #[test]
    fn a_card_with_nothing_of_that_name_tells_so() {
        let card = tempfile::tempdir().unwrap();
        assert!(!is_anothers(card.path(), Platform::Gba, "Zelda").unwrap());
        put(card.path(), Path::new("Saves/GBA/Other.sav"));
        // A file in the place of a folder, and a save whose name no card could hold.
        put(card.path(), Path::new("States/GBA"));
        assert!(!is_anothers(card.path(), Platform::Gba, "Zelda").unwrap());
        assert!(!is_anothers(card.path(), Platform::Gba, &"a".repeat(252)).unwrap());
    }

    #[test]
    fn a_folder_with_too_many_names_is_not_read_to_the_end() {
        let card = tempfile::tempdir().unwrap();
        put(card.path(), Path::new("Saves/GBA/Zelda.sav"));
        let dir = card.path().join("Saves/GBA");
        assert!(listed(&dir, "Zelda.sav", 1).unwrap());
        put(card.path(), Path::new("Saves/GBA/Alpha.sav"));
        assert!(listed(&dir, "None.sav", 1).is_err());
        assert!(!listed(&dir, "None.sav", 2).unwrap());
    }
}
