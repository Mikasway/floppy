//! The games two consoles played each on its own: which of the two saves to go on with is the
//! player's to say. A sync puts the newer in place and notes here, on the console whose save it
//! replaced, where the other went. Nothing is asked by this module; [`settle`] does as the
//! player says.

pub mod settle;
pub mod sfo;
pub mod store;

use std::io::ErrorKind;
use std::path::Path;

use slot_store::{Cart, Core, Platform};

use crate::save_backup::{exclusive, same_file};

/// One game to ask about.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    /// What is asked about in one go, see [`game_of`].
    pub game: String,
    /// The console the save in place came from, and its name when it was replaced.
    pub from: String,
    pub from_name: String,
    /// When the save of this console was last written.
    pub mine_time: u64,
    /// The save of this console, whole.
    pub files: Vec<Aside>,
    /// Its resume states, one per core that had one.
    pub resumes: Vec<Aside>,
    /// It is being put back: to be ended, not asked again.
    pub back: bool,
}

/// A file as it was here, both from the root of the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aside {
    pub path: String,
    pub copy: String,
}

pub(crate) const PSP: &str = "Saves/PSP/SAVEDATA/";
pub(crate) const PORTS: &str = "Saves/PORTS/";
pub(crate) const NEO_GEO: &str = "Saves/NEOGEO/";

/// The game a synced file is a save of, by what is asked about in one go: the save file itself,
/// the folder of a port, or the disc id a PSP save folder starts with, for a game may have
/// several. `None` for what is nobody's save to choose: achievements, lists, a file no game reads.
pub fn game_of(path: &str) -> Option<String> {
    match path.split('/').collect::<Vec<_>>()[..] {
        ["Saves", psp, data, folder, _, ..]
            if psp.eq_ignore_ascii_case("PSP") && data.eq_ignore_ascii_case("SAVEDATA") =>
        {
            let id: String = folder.chars().take(9).collect();
            Some(format!("{PSP}{id}"))
        }
        ["Saves", ports, id, _, ..] if ports.eq_ignore_ascii_case("PORTS") => {
            Some(format!("{PORTS}{id}"))
        }
        ["Saves", system, file] => {
            let known = Platform::ALL.iter().any(|p| p.dir_name() == system);
            (known && save_stem(file).is_some()).then(|| path.to_string())
        }
        _ => None,
    }
}

/// The name of the game of a `.sav` or a `.srm`.
pub(crate) fn save_stem(file: &str) -> Option<&str> {
    [".sav", ".srm"]
        .iter()
        .find_map(|end| file.strip_suffix(end))
        .filter(|stem| !stem.is_empty())
}

/// Where the resume state of a game is, from the root of the card.
pub(crate) fn resume_path(system: &str, core: Core, stem: &str) -> String {
    format!("States/{system}/{}/{stem}/resume.state", core.as_str())
}

/// Whether the question of `game` is for `cart`. A PSP save does not say which game it is of: it
/// is asked at the first one played.
fn is_for(root: &Path, game: &str, cart: &Cart) -> bool {
    match cart.platform {
        // One that was being put back, all its files at once.
        Platform::NeoGeo if game == format!("{NEO_GEO}{}", cart.stem) => true,
        Platform::Psp => game.starts_with(PSP),
        Platform::Port => slot_store::port_id(&root.join(&cart.rom)).is_some_and(|id| {
            game.strip_prefix(PORTS)
                .is_some_and(|g| g.eq_ignore_ascii_case(id))
        }),
        platform => {
            let file = game.strip_prefix(&format!("Saves/{}/", platform.dir_name()));
            file.and_then(save_stem) == Some(cart.stem.as_str())
        }
    }
}

/// What to ask before `cart` is played, if anything is.
pub fn pending(root: &Path, cart: &Cart) -> Option<Choice> {
    let _one = exclusive();
    let of_it = store::load(root)
        .into_iter()
        .filter(|choice| is_for(root, &choice.game, cart));
    for choice in of_it {
        match worth_asking(root, &choice) {
            Ok(true) => return Some(choice),
            Ok(false) => retire(root, &choice.game),
            // A card that does not answer: at the next launch.
            Err(e) => eprintln!("slot: save choice: {}: not asked: {e}", choice.game),
        }
    }
    None
}

/// Takes the note of `game` away if both saves are the same after all. For who holds
/// [`exclusive`].
pub(crate) fn drop_if_same(root: &Path, game: &str) {
    let note = store::load(root).into_iter().find(|c| c.game == game);
    if note.is_some_and(|choice| matches!(worth_asking(root, &choice), Ok(false))) {
        retire(root, game);
    }
}

/// The player put a save at `path` in another way, the page or a bag: that is the answer, and a
/// newer one. For who holds [`exclusive`].
pub fn forget_path(root: &Path, path: &str) {
    let game = game_of(path);
    let stem = |file: &str| save_stem(&file.to_ascii_lowercase()).map(str::to_string);
    for choice in store::load(root) {
        let same_file = stem(path).is_some() && stem(path) == stem(&choice.game);
        let same_game = game
            .as_ref()
            .is_some_and(|g| g.eq_ignore_ascii_case(&choice.game));
        if same_file || same_game {
            retire(root, &choice.game);
        }
    }
}

fn retire(root: &Path, game: &str) {
    if let Err(e) = store::forget(root, game) {
        eprintln!("slot: save choice: {game}: its note stays: {e}");
    }
}

/// Whether there are two saves to choose from: the copies are all there, and one at least is not
/// what is in place.
fn worth_asking(root: &Path, choice: &Choice) -> std::io::Result<bool> {
    if choice.back {
        return Ok(true);
    }
    for file in &choice.files {
        match std::fs::metadata(root.join(&file.copy)) {
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {
                eprintln!("slot: save choice: {}: gone, nothing to ask", file.copy);
                return Ok(false);
            }
            Err(e) => return Err(e),
        }
    }
    for file in &choice.files {
        match same_file(&root.join(&file.path), &root.join(&file.copy)) {
            Ok(true) => {}
            Ok(false) => return Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(true),
            Err(e) => return Err(e),
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_is_what_is_asked_about_in_one_go() {
        for (path, game) in [
            ("Saves/GBA/Emerald.sav", "Saves/GBA/Emerald.sav"),
            ("Saves/GB/Tetris.srm", "Saves/GB/Tetris.srm"),
            ("Saves/PORTS/blobby/a/config.xml", "Saves/PORTS/blobby"),
            (
                "Saves/PSP/SAVEDATA/ULES00001DATA/A.BIN",
                "Saves/PSP/SAVEDATA/ULES00001",
            ),
            (
                "Saves/psp/savedata/ULES00001OPT/A.BIN",
                "Saves/PSP/SAVEDATA/ULES00001",
            ),
        ] {
            assert_eq!(game_of(path).as_deref(), Some(game), "{path}");
        }
        for path in [
            "Saves/RetroAchievements/0123abcd/unlocks.json",
            "Saves/RetroAchievements/0123abcd/badges/1.png",
            "Saves/GBA/Emerald.txt",
            "Saves/GBA/.sav",
            "Saves/GBA/mGBA/Emerald.sav",
            "Saves/ELSEWHERE/Emerald.sav",
            "Config/favorites.txt",
        ] {
            assert_eq!(game_of(path), None, "{path}");
        }
    }
}
