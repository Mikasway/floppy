//! The front of a disc console's box, for the case its games are shown in: `Boxes/<SYS>/`, away
//! from the discs' own pictures (`Labels/`). One that is there is never written over, whoever put
//! it there.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use slot_store::{box_front, cover_names, Cart, Platform, BOXES_DIR};

use super::front_card::FrontCard;
use super::source::{self, Source};
use super::{blocked, covers, floppy_set, front_fetch, front_list, front_make, make};
use crate::update::UpdateFail;

type Fetch<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>;
/// A picture, and the name of its file at libretro's.
type Named = (Vec<u8>, String);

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

/// What one pass over the games learns.
#[derive(Default)]
pub struct Pass {
    /// libretro's names, by console.
    pub(super) lists: HashMap<Platform, Option<Vec<String>>>,
    /// libretro refused a picture of the cards: no other is asked for.
    left: bool,
}

/// What a game's card says: None without a card, and the front it names, with the name of its file at
/// libretro's, when there is one to be had. Err only when the network went away.
pub(super) fn carded(
    root: &Path,
    cart: &Cart,
    left: &mut bool,
    ask: Fetch,
    pin: Fetch,
) -> Result<Option<Option<Named>>, UpdateFail> {
    let Some(cards) = front_list::cards(root, cart.platform, ask) else {
        return Ok(None);
    };
    let picture = match cards.get(&cart.stem) {
        None => return Ok(None),
        Some(FrontCard::Without) => return Ok(Some(None)),
        Some(FrontCard::Good(picture)) => picture,
    };
    let Some(urls) = cards.urls(cart.platform, picture) else {
        return Ok(None);
    };
    let front = front_fetch::picture(&urls, left, pin)?
        .and_then(|bytes| front_make::front(&bytes, picture));
    if let Some(png) = &front {
        source::note(root, png, Source::Libretro, picture.region.as_deref());
    }
    Ok(Some(front.map(|png| (png, picture.file.clone()))))
}

/// The front its card names, else the set's, else, for a game without a card only, libretro's of the
/// same name. `pin` downloads what a card names, `ask` the rest.
pub fn fetch(
    root: &Path,
    cart: &Cart,
    pass: &mut Pass,
    ask: Fetch,
    pin: Fetch,
) -> Result<bool, UpdateFail> {
    if !wanted(root, cart) {
        return Ok(false);
    }
    let card = carded(root, cart, &mut pass.left, ask, pin)?;
    if let Some(Some((png, _))) = &card {
        return save(root, cart, png);
    }
    if let Some(png) =
        floppy_set::front(root, cart, &mut |url| ask(url))?.filter(|png| readable(png))
    {
        return save(root, cart, &png);
    }
    if card.is_some() {
        return Ok(false);
    }
    let names = pass
        .lists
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

pub fn complete(root: &Path, cart: &Cart, ask: Fetch, pin: Fetch) -> bool {
    fetch(root, cart, &mut Pass::default(), ask, pin).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::front_card::tests::{cards, good};
    use crate::cart_workers_tests::{cart, png_of};
    use serde_json::json;
    use std::cell::RefCell;

    fn game(root: &Path, stem: &str) -> Cart {
        Cart { stem: stem.into(), ..cart(root, Platform::Ps1, 0, None) }
    }

    fn no_card(url: &str) -> Result<Vec<u8>, UpdateFail> {
        panic!("no card names {url}")
    }

    const RAW: &str = "https://raw.githubusercontent.com/libretro-thumbnails/";

    /// One pass over `stems` with these cards, a set that has a front for `Boxed` only and a libretro
    /// that has every name: what landed, and what was asked for, the cards' pictures with a `!`.
    fn pass(
        root: &Path,
        games: serde_json::Value,
        stems: &[&str],
        pinned: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
    ) -> (Vec<Result<bool, UpdateFail>>, Vec<String>) {
        let _alone = floppy_set::alone_with_the_set();
        let asked = RefCell::new(Vec::new());
        let last = |url: &str| url.rsplit('/').next().unwrap().to_string();
        let ask = |url: &str| {
            asked.borrow_mut().push(last(url));
            match url.strip_prefix(floppy_set::FLOPPY_ART) {
                Some("fronts/PS1.json") => Ok(cards(games.clone())),
                Some("PS1.json") => Ok(br#"{"Boxed":{"box":"files/ab/set.png"}}"#.to_vec()),
                Some("files/ab/set.png") => Ok(png_of((70, 70))),
                _ if url.ends_with(".index") => {
                    Ok(stems.iter().map(|s| format!("{s}.png\n")).collect::<String>().into_bytes())
                }
                _ => Ok(png_of((80, 80))),
            }
        };
        let pin = |url: &str| {
            asked.borrow_mut().push(format!("!{}", last(url)));
            pinned(url)
        };
        let mut pass = Pass::default();
        let landed =
            stems.iter().map(|s| fetch(root, &game(root, s), &mut pass, &ask, &pin)).collect();
        (landed, asked.into_inner())
    }

    fn worn(root: &Path, stem: &str) -> Option<Vec<u8>> {
        std::fs::read(path(root, &game(root, stem))).ok()
    }

    #[test]
    fn the_cards_picture_comes_before_the_set_and_the_names() {
        let d = tempfile::tempdir().unwrap();
        let png = png_of((60, 60));
        let games = json!({"Boxed": good("Other Name.png", &png, (60, 60), (60, 60))});
        let (landed, asked) = pass(d.path(), games, &["Boxed"], &|_| Ok(png.clone()));
        assert_eq!(landed, [Ok(true)]);
        assert_eq!(asked, ["PS1.json", "!Other%20Name.png"]);
        assert_eq!(worn(d.path(), "Boxed"), Some(png.clone()));
        let origin = source::of(d.path(), &png).unwrap();
        assert_eq!((origin.source, origin.region.as_deref()), (Source::Libretro, Some("fr")));
    }

    #[test]
    fn a_refused_or_absent_front_asks_libretro_for_nothing() {
        let d = tempfile::tempdir().unwrap();
        let games = json!({"Flyer": {"verdict": "refused", "why": "flyer"}, "None": {"verdict": "absent"},
            "Boxed": {"verdict": "refused", "why": "small"}});
        let (landed, asked) = pass(d.path(), games, &["Flyer", "None", "Boxed"], &no_card);
        assert_eq!(landed, [Ok(false), Ok(false), Ok(true)]);
        assert_eq!(asked, ["PS1.json", "PS1.json", "set.png"], "the cards, the set, its front");
        assert_eq!(worn(d.path(), "Boxed"), Some(png_of((70, 70))));
    }

    #[test]
    fn a_game_without_a_card_or_with_a_wrong_one_is_looked_for_by_name() {
        let d = tempfile::tempdir().unwrap();
        let mut wrong = good("../a.png", b"x", (60, 60), (60, 60));
        for file in ["../a.png", "https://elsewhere.test/a.png"] {
            wrong["file"] = json!(file);
            let games = json!({"Wrong": wrong, "Flyer": {"verdict": "refused"}});
            let (landed, _) = pass(d.path(), games, &["Unknown", "Wrong", "Flyer"], &no_card);
            assert_eq!(landed, [Ok(true), Ok(true), Ok(false)]);
            assert_eq!(worn(d.path(), "Wrong"), Some(png_of((80, 80))));
            std::fs::remove_dir_all(d.path().join("Boxes")).unwrap();
        }
    }

    #[test]
    fn a_picture_that_is_not_the_cards_is_never_written() {
        let d = tempfile::tempdir().unwrap();
        let png = png_of((60, 60));
        let games = json!({"Alundra": good("A.png", &png, (60, 60), (60, 60))});
        // The mirror's is held to the same print.
        for mirror in [false, true] {
            let other = |url: &str| match mirror && url.starts_with(RAW) {
                true => Err(UpdateFail::Download),
                false => Ok(png_of((61, 60))),
            };
            let (landed, asked) = pass(d.path(), games.clone(), &["Alundra"], &other);
            assert_eq!(landed, [Ok(false)]);
            assert_eq!(asked.iter().filter(|a| *a == "!A.png").count(), 1 + usize::from(mirror));
            assert!(!asked.contains(&".index".to_string()), "{asked:?}");
            assert_eq!(worn(d.path(), "Alundra"), None);
        }
        let gone = |url: &str| match url.starts_with(RAW) {
            true => Err(UpdateFail::Download),
            false => Ok(png.clone()),
        };
        assert_eq!(pass(d.path(), games, &["Alundra"], &gone).0, [Ok(true)]);
        assert_eq!(worn(d.path(), "Alundra"), Some(png.clone()));
    }

    #[test]
    fn a_server_that_refuses_is_left_alone_for_the_pass_and_asked_again_the_next() {
        let d = tempfile::tempdir().unwrap();
        let png = png_of((60, 60));
        let card = || good("A.png", &png, (60, 60), (60, 60));
        let games = json!({"One": card(), "Two": card()});
        let (landed, asked) =
            pass(d.path(), games.clone(), &["One", "Two"], &|_| Err(UpdateFail::Bad));
        assert_eq!(landed, [Ok(false), Ok(false)]);
        assert_eq!(asked.iter().filter(|a| a.starts_with('!')).count(), 1, "{asked:?}");
        let (landed, _) = pass(d.path(), games, &["One", "Two"], &|_| Ok(png.clone()));
        assert_eq!(landed, [Ok(true), Ok(true)]);
    }

    #[test]
    fn nothing_is_written_when_the_network_goes() {
        let d = tempfile::tempdir().unwrap();
        let games = json!({"Boxed": good("A.png", b"x", (60, 60), (60, 60))});
        let (landed, _) = pass(d.path(), games, &["Boxed"], &|_| Err(UpdateFail::Offline));
        assert_eq!(landed, [Err(UpdateFail::Offline)]);
        assert!(!d.path().join("Boxes").exists());
    }

    #[test]
    fn a_box_alone_needs_no_libretro_list_and_is_never_a_disc() {
        let _alone = floppy_set::alone_with_the_set();
        let d = tempfile::tempdir().unwrap();
        let game = game(d.path(), "Alundra");
        let asked = RefCell::new(Vec::new());
        let mut ask = |url: &str| {
            let name = url.strip_prefix(floppy_set::FLOPPY_ART).unwrap_or(url);
            let name = name.strip_prefix("files/ab/").unwrap_or(name);
            let name = if name.contains("://") { name.rsplit('/').next().unwrap() } else { name };
            asked.borrow_mut().push(name.to_string());
            match name {
                "PS1.json" => Ok(br#"{"Alundra":{"box":"files/ab/front.webp"}}"#.to_vec()),
                "front.webp" => Ok(png_of((60, 60))),
                _ => Err(UpdateFail::Offline),
            }
        };
        assert!(complete(d.path(), &game, &ask, &no_card));
        assert_eq!(
            std::fs::read(path(d.path(), &game)).unwrap(),
            png_of((60, 60))
        );
        assert_eq!(floppy_set::label(d.path(), &game, &mut ask), Ok(None));
        assert_eq!(asked.into_inner(), ["fronts/PS1.json", "PS1.json", "front.webp"]);
    }

    #[test]
    fn a_broken_box_falls_back_to_libretro() {
        let _alone = floppy_set::alone_with_the_set();
        let d = tempfile::tempdir().unwrap();
        let game = game(d.path(), "Alundra");
        let asked = RefCell::new(Vec::new());
        let ask = |url: &str| {
            let name = url.strip_prefix(floppy_set::FLOPPY_ART).unwrap_or(url);
            let name = name.strip_prefix("files/ab/").unwrap_or(name);
            let name = if name.contains("://") { name.rsplit('/').next().unwrap() } else { name };
            asked.borrow_mut().push(name.to_string());
            match name {
                "PS1.json" => Ok(br#"{"Alundra":{"box":"files/ab/bad.webp"}}"#.to_vec()),
                "bad.webp" => Ok(vec![0]),
                ".index" => Ok(b"Alundra.png\n".to_vec()),
                "Alundra.png" => Ok(png_of((60, 60))),
                _ => Err(UpdateFail::Download),
            }
        };
        assert!(complete(d.path(), &game, &ask, &no_card));
        assert_eq!(
            asked.into_inner(),
            ["fronts/PS1.json", "PS1.json", "bad.webp", ".index", "Alundra.png"]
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
        assert!(!complete(d.path(), &game, &ask, &no_card));
        assert_eq!(std::fs::read(&own).unwrap(), b"theirs");
        assert!(!path(d.path(), &game).exists());
    }
}
