//! The front of a disc console's box, for the case its games are shown in: `Boxes/<SYS>/`, away
//! from the discs' own pictures (`Labels/`). One that is there is never written over, whoever put
//! it there.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use slot_store::{box_front, cover_names, Cart, Platform, BOXES_DIR};

use super::{blocked, covers, floppy_set, make};
use crate::update::UpdateFail;

type Fetch<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>;

/// Names tried for one game: its own, then the same game of other regions.
pub(super) const TRIES: usize = 4;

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

fn save(root: &Path, cart: &Cart, png: &[u8]) -> Result<bool, UpdateFail> {
    Ok(wanted(root, cart)
        && make::write_new(&path(root, cart), png).map_err(|_| UpdateFail::Space)?)
}

pub(super) fn readable(png: &[u8]) -> bool {
    crate::cart_build::caught(|| slot_ui::front_art(png))
        .flatten()
        .is_some()
}

/// Ask for libretro's list only if the set has no usable front.
pub fn fetch(
    root: &Path,
    cart: &Cart,
    lists: &mut HashMap<Platform, Option<Vec<String>>>,
    ask: Fetch,
) -> Result<bool, UpdateFail> {
    if !wanted(root, cart) {
        return Ok(false);
    }
    if let Some(png) =
        floppy_set::front(root, cart, &mut |url| ask(url))?.filter(|png| readable(png))
    {
        return save(root, cart, &png);
    }
    let names = lists
        .entry(cart.platform)
        .or_insert_with(|| covers::names(root, cart.platform, ask).ok());
    libretro(root, cart, names.as_deref().unwrap_or_default(), ask)
}

fn libretro(root: &Path, cart: &Cart, names: &[String], fetch: Fetch) -> Result<bool, UpdateFail> {
    for name in cover_names(&cart.stem, names).into_iter().take(TRIES) {
        if let Some(png) =
            covers::named(root, cart.platform, name, fetch)?.filter(|png| readable(png))
        {
            return save(root, cart, &png);
        }
    }
    Ok(false)
}

pub fn complete(root: &Path, cart: &Cart, ask: Fetch) -> bool {
    fetch(root, cart, &mut HashMap::new(), ask).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cart_workers_tests::{cart, png_of};
    use std::cell::RefCell;

    fn game(root: &Path, stem: &str) -> Cart {
        Cart { stem: stem.into(), ..cart(root, Platform::Ps1, 0, None) }
    }

    #[test]
    fn a_box_alone_needs_no_libretro_list_and_is_never_a_disc() {
        let _alone = floppy_set::alone_with_the_set();
        let d = tempfile::tempdir().unwrap();
        let game = game(d.path(), "Alundra");
        let asked = RefCell::new(Vec::new());
        let mut ask = |url: &str| {
            let name = url.rsplit('/').next().unwrap();
            asked.borrow_mut().push(name.to_string());
            match name {
                "PS1.json" => Ok(br#"{"Alundra":{"box":"files/ab/front.webp"}}"#.to_vec()),
                "front.webp" => Ok(png_of((60, 60))),
                _ => Err(UpdateFail::Offline),
            }
        };
        assert!(complete(d.path(), &game, &ask));
        assert_eq!(
            std::fs::read(path(d.path(), &game)).unwrap(),
            png_of((60, 60))
        );
        assert_eq!(floppy_set::label(d.path(), &game, &mut ask), Ok(None));
        assert_eq!(asked.into_inner(), ["PS1.json", "front.webp"]);
    }

    #[test]
    fn a_broken_box_falls_back_to_libretro() {
        let _alone = floppy_set::alone_with_the_set();
        let d = tempfile::tempdir().unwrap();
        let game = game(d.path(), "Alundra");
        let asked = RefCell::new(Vec::new());
        let ask = |url: &str| {
            let name = url.rsplit('/').next().unwrap();
            asked.borrow_mut().push(name.to_string());
            match name {
                "PS1.json" => Ok(br#"{"Alundra":{"box":"files/ab/bad.webp"}}"#.to_vec()),
                "bad.webp" => Ok(vec![0]),
                ".index" => Ok(b"Alundra.png\n".to_vec()),
                "Alundra.png" => Ok(png_of((60, 60))),
                _ => Err(UpdateFail::Download),
            }
        };
        assert!(complete(d.path(), &game, &ask));
        assert_eq!(
            asked.into_inner(),
            ["PS1.json", "bad.webp", ".index", "Alundra.png"]
        );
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
        assert_eq!(libretro(d.path(), &game, &names, &ask), Ok(true));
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
        assert_eq!(
            libretro(d.path(), &game(d.path(), "Tekken 3 (Europe)"), &names, &ask),
            Ok(false)
        );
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
        let ask = |_: &str| panic!("the player already has a front");
        assert!(!complete(d.path(), &game, &ask));
        assert_eq!(std::fs::read(&own).unwrap(), b"theirs");
        assert!(!path(d.path(), &game).exists());
    }
}
