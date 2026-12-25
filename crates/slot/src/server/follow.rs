//! A file moved among the files of the card may be a game: what is kept under its name goes with
//! it. A hidden one is never shown by a move, whatever its extension or its folder on the way:
//! its new name is hidden before it moves, or it does not move. The caller holds
//! [`crate::save_backup::exclusive`].

use std::io;
use std::path::Path;

use slot_store::Platform;

use super::game_settings::{self, files_below, Game, Hidden};
use super::overwrite::as_stored;
use super::paths::Refused;
use super::refs;

/// A file in the folder of a console, or below. The setting that hides knows no more of it.
struct Place {
    platform: Platform,
    stem: String,
    /// On the shelf: in the folder itself, under an extension the console plays.
    game: bool,
}

impl Place {
    fn game(&self) -> Game<'_> {
        Game { platform: self.platform, stem: &self.stem }
    }
}

/// What to do once the file has moved, or if it could not.
#[derive(Default)]
pub struct Follow {
    ends: Option<(Place, Place)>,
    hidden_first: bool,
}

/// Before `src` moves to `dst`, both as `resolve` gives them. Refused, and nothing may move.
pub fn before(root: &Path, src: &Path, dst: &Path) -> Result<Follow, Refused> {
    let base = root.canonicalize().map_err(|_| Refused::new(500, "card unavailable"))?;
    let (from, to) = (names(&base, src), names(&base, dst));
    let Some(platform) = console(&from) else {
        return Ok(Follow::default());
    };
    // The card opens a long name by its short alias too, `SECRET~1.GBA`: which game is it?
    let from = as_stored(&base, &from)
        .map_err(|_| Refused::new(409, "the card lists that file under another name"))?;
    if src.is_dir() {
        if console(&to) != Some(platform) {
            let hidden = Hidden::read(root).map_err(not_kept)?;
            let mut shows = false;
            files_below(src, &mut |stem| shows |= hidden.has(Game { platform, stem }))
                .map_err(not_kept)?;
            if shows {
                return Err(would_show());
            }
        }
        return Ok(Follow::default());
    }
    let (was_save, is_save) = (save(&from), save(&to));
    let Some(from) = place(platform, &from) else {
        return Ok(Follow::default());
    };
    // A save is no game: nothing follows it to the saves, or from one name to another.
    if was_save && is_save && (to[0].eq_ignore_ascii_case("Saves") || console(&to).is_some()) {
        return Ok(Follow::default());
    }
    // A hidden game does not pass for one: it would leave, and come back under another name.
    if is_save && !was_save && Hidden::read(root).map_err(not_kept)?.has(from.game()) {
        return Err(Refused::new(
            409,
            "a file named like a hidden game cannot become a save, nothing was moved",
        ));
    }
    let Some(to) = console(&to).and_then(|platform| place(platform, &to)) else {
        let hidden = Hidden::read(root).map_err(not_kept)?;
        return if hidden.has(from.game()) { Err(would_show()) } else { Ok(Follow::default()) };
    };
    let hidden_first = game_settings::hide_first(root, from.game(), to.game()).map_err(not_kept)?;
    Ok(Follow { ends: Some((from, to)), hidden_first })
}

impl Follow {
    pub fn moved(self, root: &Path) {
        let Some((from, to)) = &self.ends else {
            return;
        };
        let (old, new) = (from.game(), to.game());
        if !(from.game && to.game) {
            game_settings::carry_hidden(root, old, new);
        // Another file by that name is still the game the lists show.
        } else if from.platform == to.platform && old != new && old.files(root) == 0 {
            refs::carry(root, from.platform, &from.stem, &to.stem, None);
            super::games::forget_gift(root, from.platform, &from.stem, Some(&to.stem));
        } else {
            game_settings::carry(root, old, new);
        }
    }

    pub fn not_moved(self, root: &Path) {
        if let (Some((_, to)), true) = (&self.ends, self.hidden_first) {
            game_settings::unhide(root, to.game());
        }
    }
}

/// The answer when what hides a game could not be read, or written for its new name.
pub fn not_kept(e: io::Error) -> Refused {
    eprintln!("slot: server: hidden games: {e}");
    Refused::new(500, "the hidden games could not be kept, nothing was moved")
}

fn would_show() -> Refused {
    Refused::new(409, "a hidden game would show there, nothing was moved")
}

fn names(base: &Path, path: &Path) -> Vec<String> {
    let below = path.strip_prefix(base).unwrap_or(Path::new(""));
    below.iter().map(|name| name.to_string_lossy().into_owned()).collect()
}

/// The console whose folder this is, or is in.
fn console(names: &[String]) -> Option<Platform> {
    let [games, tag, ..] = names else {
        return None;
    };
    let known = || Platform::ALL.into_iter().find(|p| p.dir_name().eq_ignore_ascii_case(tag));
    games.eq_ignore_ascii_case("Games").then(known)?
}

fn save(names: &[String]) -> bool {
    let ext = names.last().and_then(|leaf| Path::new(leaf).extension());
    ext.is_some_and(|ext| ["sav", "srm"].iter().any(|save| ext.eq_ignore_ascii_case(save)))
}

fn place(platform: Platform, names: &[String]) -> Option<Place> {
    let leaf = Path::new(names.get(2..)?.last()?);
    Some(Place {
        platform,
        stem: leaf.file_stem()?.to_str()?.to_string(),
        game: names.len() == 3 && platform.accepts(leaf),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card opens `SECRET~1.GBA`, and lists `Secret Game.gba` alone. Here it only lists.
    #[test]
    fn a_name_the_card_does_not_list_is_refused() {
        let card = tempfile::tempdir().unwrap();
        let games = card.path().join("Games/GBA");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::write(games.join("Secret Game.gba"), b"rom").unwrap();
        let games = games.canonicalize().unwrap();
        let ask = |leaf: &str| {
            let asked = before(card.path(), &games.join(leaf), &games.join("Zeta.gba"));
            asked.map(|_| ()).map_err(|r| r.status)
        };
        assert_eq!(ask("SECRET~1.GBA"), Err(409));
        assert_eq!(ask("Secret Game.gba"), Ok(()));
    }
}
