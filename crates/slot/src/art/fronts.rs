//! The front of a disc console's box, for the case its games are shown in: `Boxes/<SYS>/`, away
//! from the discs' own pictures (`Labels/`). One that is there is never written over, whoever put
//! it there.

use std::path::{Path, PathBuf};

use slot_store::{box_front, cover_names, Cart, BOXES_DIR};

use super::{blocked, covers, make};
use crate::update::UpdateFail;

type Fetch<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>;

/// Names tried for one game: its own, then the same game of other regions.
const TRIES: usize = 4;

/// Whether the game's case has no front yet, and one may be looked for.
pub fn wanted(root: &Path, cart: &Cart) -> bool {
    slot_ui::disc_case(cart.platform)
        && !blocked::is_blocked(cart.platform, &cart.stem)
        && box_front(root, cart.platform, &cart.stem).is_none()
}

/// Where a fetched front goes.
pub fn path(root: &Path, cart: &Cart) -> PathBuf {
    let dir = root.join(BOXES_DIR).join(cart.platform.dir_name());
    dir.join(format!("{}.front.png", cart.stem))
}

/// Finds and saves the front of one game, each name asked once. False when none was found, or when
/// the player's came first.
pub fn fetch(root: &Path, cart: &Cart, names: &[String], fetch: Fetch) -> Result<bool, UpdateFail> {
    for name in cover_names(&cart.stem, names).into_iter().take(TRIES) {
        let Some(png) = covers::named(root, cart.platform, name, fetch)? else {
            continue;
        };
        // One that does not read would take the place of the next name's.
        if crate::cart_build::caught(|| slot_ui::front_art(&png)).flatten().is_none() {
            continue;
        }
        return Ok(wanted(root, cart) && make::write_new(&path(root, cart), &png).map_err(|_| UpdateFail::Space)?);
    }
    Ok(false)
}

/// As `fetch`, for a game on its own: with the list of names, when it wants a front.
pub fn complete(root: &Path, cart: &Cart, ask: Fetch) -> bool {
    wanted(root, cart)
        && covers::names(root, cart.platform, ask)
            .and_then(|names| fetch(root, cart, &names, ask))
            .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cart_workers_tests::{cart, png_of};
    use slot_store::Platform;
    use std::cell::RefCell;

    fn game(root: &Path, stem: &str) -> Cart {
        Cart { stem: stem.into(), ..cart(root, Platform::Ps1, 0, None) }
    }

    #[test]
    fn a_game_with_no_box_under_its_name_takes_its_other_regions_and_asks_each_once() {
        let d = tempfile::tempdir().unwrap();
        let game = game(d.path(), "Crash Bash (France)");
        let names = ["Crash Bash (Japan)", "Crash Bash (USA)", "Crash Bash (Europe) (En,Fr,De)"].map(String::from);
        let asked = RefCell::new(Vec::new());
        let ask = |url: &str| {
            asked.borrow_mut().push(url.to_string());
            match url.contains("USA") {
                true => Ok(png_of((60, 60))),
                false => Err(UpdateFail::Download),
            }
        };
        assert_eq!(fetch(d.path(), &game, &names, &ask), Ok(true));
        let asked = asked.into_inner();
        assert_eq!(asked.len(), 3, "the server and its mirror, then the next name: {asked:?}");
        assert!(asked[0].contains("Europe"), "the same language first: {asked:?}");
        assert!(asked.iter().all(|url| url.contains("/Named_Boxarts/")));
        assert_eq!(std::fs::read(path(d.path(), &game)).unwrap(), png_of((60, 60)));
        assert!(!d.path().join("Labels/PS1/Crash Bash (France).png").exists(), "a box is no disc");
    }

    #[test]
    fn a_box_nobody_has_is_given_up_after_a_few_names() {
        let d = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..20).map(|n| format!("Tekken 3 (Europe) (Rev {n})")).collect();
        let asked = RefCell::new(0);
        let ask = |_: &str| {
            *asked.borrow_mut() += 1;
            Err(UpdateFail::Download)
        };
        assert_eq!(fetch(d.path(), &game(d.path(), "Tekken 3 (Europe)"), &names, &ask), Ok(false));
        assert_eq!(asked.into_inner(), 2 * TRIES);
    }

    #[test]
    fn a_front_the_player_chose_is_not_written_over_whatever_its_kind() {
        let d = tempfile::tempdir().unwrap();
        let game = game(d.path(), "Tekken 3 (Europe)");
        assert!(wanted(d.path(), &game));
        let own = path(d.path(), &game).with_extension("jpg");
        std::fs::create_dir_all(own.parent().unwrap()).unwrap();
        std::fs::write(&own, b"theirs").unwrap();
        assert!(!wanted(d.path(), &game));
        let ask = |_: &str| Ok(png_of((60, 60)));
        assert_eq!(fetch(d.path(), &game, &["Tekken 3 (Europe)".into()], &ask), Ok(false));
        assert_eq!(std::fs::read(&own).unwrap(), b"theirs");
        assert!(!path(d.path(), &game).exists());
    }
}
