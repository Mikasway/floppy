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

/// Whether what a game called `stem` would keep on the card is already there under another name.
/// An error when the card does not tell.
pub(super) fn is_anothers(root: &Path, platform: Platform, stem: &str) -> io::Result<bool> {
    let console = platform.dir_name();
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

/// Whether `dir` lists `name`, in any case. An error past `most` names without it.
fn listed(dir: &Path, name: &str, most: usize) -> io::Result<bool> {
    // In capitals: a small sigma has two forms, and one capital.
    let name = name.to_uppercase();
    for (count, entry) in std::fs::read_dir(dir)?.enumerate() {
        if count == most {
            return Err(io::Error::other("too many names in one folder"));
        }
        if entry?.file_name().to_string_lossy().to_uppercase() == name {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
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
        // The same letter twice in small, once in capitals.
        let card = tempfile::tempdir().unwrap();
        put(card.path(), Path::new("States/GBA/mgba/δεσ/resume.state"));
        assert!(!is_anothers(card.path(), Platform::Gba, "δεΣ").unwrap());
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
