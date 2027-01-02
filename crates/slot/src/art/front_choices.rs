//! The fronts a disc console's game can wear: its own, those it wore before, then the same game's
//! from Floppy's set and libretro, other regions included. The one that leaves is copied to
//! `Backups/labels` first, and a game never has two.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use slot_store::{box_front, cover_names, libretro_name, listing, Cart, Platform, BOXES_DIR, BOX_ENDINGS};
use slot_ui::house_label::{glance, looks_same};

use super::source::{self, Source};
use super::{blocked, covers, floppy_set, fronts, kept, make};
use crate::save_backup::{copies_in, exclusive};
use crate::update::UpdateFail;

/// Dots side by side under the row: more would be a list of its own.
pub const MOST: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Front {
    pub file: PathBuf,
    /// Its region, else its source, else whether it is the worn one.
    pub name: &'static str,
}

fn folder(platform: Platform) -> PathBuf {
    Path::new(BOXES_DIR).join(platform.dir_name())
}

/// The endings of a front, the one shown first before the others.
fn endings() -> impl Iterator<Item = &'static str> {
    BOX_ENDINGS.into_iter().filter(|e| e.starts_with(".front"))
}

/// The ending a picture is filed under: what it holds says it, not where it came from.
fn ending_of(picture: &[u8]) -> &'static str {
    match picture {
        [0xff, 0xd8, ..] => ".front.jpg",
        [b'R', b'I', b'F', b'F', ..] => ".front.webp",
        _ => ".front.png",
    }
}

fn region_name(codes: &str) -> Option<&'static str> {
    Some(match codes.split(',').next()? {
        "eu" => "European",
        "us" => "American",
        "jp" => "Japanese",
        "fr" => "French",
        "de" => "German",
        "sp" => "Spanish",
        "it" => "Italian",
        "uk" => "British",
        _ => return None,
    })
}

fn name_of(root: &Path, picture: &[u8], unknown: &'static str) -> &'static str {
    let Some(origin) = source::of(root, picture) else {
        return unknown;
    };
    let region = origin.region.as_deref().and_then(region_name);
    region.unwrap_or(match origin.source {
        Source::Floppy => "floppy-art",
        Source::Libretro => "libretro",
        Source::Slot => "slot",
        Source::LaunchBox => "LaunchBox",
        Source::Player | Source::Title => unknown,
    })
}

/// A list being made, without the same picture twice.
#[derive(Default)]
struct List {
    /// Each picture is decoded: not on the thread that draws the shelf.
    looked: bool,
    fronts: Vec<Front>,
    held: HashSet<String>,
    looks: Vec<Vec<u8>>,
}

impl List {
    /// `alike` also leaves out a picture that looks like one listed: never one of the player's.
    fn add(&mut self, root: &Path, file: PathBuf, unknown: &'static str, alike: bool) {
        if self.fronts.len() == MOST {
            return;
        }
        let Ok(bytes) = make::read_art(&file) else {
            return;
        };
        if !self.held.insert(source::id(&bytes)) || (self.looked && !self.look(&bytes, alike)) {
            return;
        }
        self.fronts.push(Front { name: name_of(root, &bytes, unknown), file });
    }

    /// Whether the picture reads, and is a new one.
    fn look(&mut self, bytes: &[u8], alike: bool) -> bool {
        let png = make::as_png(bytes).filter(|png| fronts::readable(png));
        let Some(look) = png.and_then(|png| glance(&png)) else {
            return false;
        };
        if alike && self.looks.iter().any(|seen| looks_same(seen, &look)) {
            return false;
        }
        self.looks.push(look);
        true
    }
}

fn listed(root: &Path, cart: &Cart, found: Option<Vec<PathBuf>>) -> Vec<Front> {
    let mut list = List { looked: found.is_some(), ..List::default() };
    if let Some(worn) = box_front(root, cart.platform, &cart.stem) {
        list.add(root, worn, "Current One", false);
    }
    for copy in copies(root, cart.platform, &cart.stem) {
        list.add(root, copy, "Earlier One", false);
    }
    for file in found.unwrap_or_default() {
        list.add(root, file, "Another One", true);
    }
    list.fronts
}

/// What the card alone has to offer, the worn one first when there is one.
pub fn on_card(root: &Path, cart: &Cart) -> Vec<Front> {
    listed(root, cart, None)
}

/// The fronts this game wore before, the newest first.
fn copies(root: &Path, platform: Platform, stem: &str) -> Vec<PathBuf> {
    let names: Vec<String> =
        endings().map(|end| format!("{stem}{end}").to_lowercase()).collect();
    let mut all = copies_in(root, kept::KEPT, &folder(platform)).0;
    all.retain(|(name, _)| names.contains(&name.to_lowercase()));
    all.sort_by_key(|(_, copy)| std::cmp::Reverse(copy.at));
    all.into_iter().map(|(_, copy)| copy.path).collect()
}

/// A game renamed takes the copies of its fronts along.
pub fn follow(root: &Path, platform: Platform, stem: &str, to: &str) {
    kept::rename(copies(root, platform, stem).into_iter(), stem, to);
}

/// [`on_card`], then the front the game's card names and what the servers have under its name, but
/// for libretro when the card gave none, and never the file the card's comes from. One that does not
/// answer does not keep the others from being offered. `pin` downloads what a card names.
pub fn with_servers(
    root: &Path,
    cart: &Cart,
    ask: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
    pin: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Vec<Front> {
    if !slot_ui::disc_case(cart.platform) || blocked::is_blocked(cart.platform, &cart.stem) {
        return on_card(root, cart);
    }
    let card = fronts::carded(root, cart, &mut false, ask, pin).unwrap_or(None);
    let by_name = !matches!(card, Some(None));
    let set = floppy_set::front(root, cart, &mut |url| ask(url)).ok().flatten();
    let names = match by_name {
        true => covers::names(root, cart.platform, ask).unwrap_or_default(),
        false => Vec::new(),
    };
    let (given, file) = card.flatten().unzip();
    let same_file = |name: &str| {
        let name = format!("{}.png", libretro_name(name)).to_lowercase();
        file.as_ref().is_some_and(|file| libretro_name(file).to_lowercase() == name)
    };
    let others = cover_names(&cart.stem, &names).into_iter().take(fronts::TRIES);
    let others = others.filter(|name| !same_file(name));
    let others = others.filter_map(|name| covers::named(root, cart.platform, name, ask).ok()?);
    let dir = root.join(make::STUDIO_CACHE);
    let _ = std::fs::create_dir_all(&dir);
    let save = |(at, png): (usize, Vec<u8>)| {
        let file = dir.join(format!("front-{at}.png"));
        make::write_replacing(&file, &png).is_ok().then_some(file)
    };
    let found = given.into_iter().chain(set).chain(others).enumerate().filter_map(save).collect();
    listed(root, cart, Some(found))
}

/// Puts `file` on the front of the game's box. What was there is copied first, whatever its kind,
/// and only leaves once the new one is written.
pub fn wear(root: &Path, cart: &Cart, file: &Path) -> io::Result<()> {
    let picture = make::read_art(file)?;
    let dir = root.join(folder(cart.platform));
    let _one = exclusive();
    let names = listing(&dir);
    let old: Vec<String> = endings()
        .filter_map(|end| names.get(&format!("{}{end}", cart.stem).to_lowercase()).cloned())
        .collect();
    for name in &old {
        kept::keep(root, &dir.join(name))?;
    }
    let name = format!("{}{}", cart.stem, ending_of(&picture));
    // The same name in another case is the same file on the card.
    let same = old.iter().find(|o| o.to_lowercase() == name.to_lowercase());
    let name = same.cloned().unwrap_or(name);
    std::fs::create_dir_all(&dir)?;
    make::write_replacing(&dir.join(&name), &picture)?;
    for gone in old.iter().filter(|o| **o != name) {
        std::fs::remove_file(dir.join(gone))?;
    }
    // Two pictures of one size written in the same second would be taken for each other.
    let _ = std::fs::remove_file(crate::label_cache::front_path(root, cart));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::front_card::tests::{cards, good};
    use crate::cart_workers_tests::{cart, png_of};
    use serde_json::json;
    use slot_store::Platform;

    fn game(root: &Path) -> Cart {
        Cart { stem: "Alundra (France)".into(), ..cart(root, Platform::Ps1, 0, None) }
    }

    fn put(root: &Path, ending: &str, bytes: &[u8]) -> PathBuf {
        let path = root.join("Boxes/PS1").join(format!("Alundra (France){ending}"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn jpg() -> Vec<u8> {
        include_bytes!("../../tests/fixtures/solid_scan.jpg").to_vec()
    }

    fn held(fronts: &[Front]) -> Vec<Vec<u8>> {
        fronts.iter().map(|f| std::fs::read(&f.file).unwrap()).collect()
    }

    fn files(root: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(root.join("Boxes/PS1"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// The player's own picture, of any kind, is never lost nor left beside the new one.
    #[test]
    fn a_front_that_leaves_is_kept_and_can_come_back() {
        let d = tempfile::tempdir().unwrap();
        let game = game(d.path());
        put(d.path(), ".front.jpg", &jpg());
        put(d.path(), ".front.png", &png_of((50, 50)));
        put(d.path(), ".back.jpg", b"the back");
        let new = d.path().join("new.png");
        std::fs::write(&new, png_of((60, 60))).unwrap();

        wear(d.path(), &game, &new).unwrap();
        assert_eq!(files(d.path()), ["Alundra (France).back.jpg", "Alundra (France).front.png"]);
        let worn = box_front(d.path(), Platform::Ps1, &game.stem).unwrap();
        assert_eq!(std::fs::read(worn).unwrap(), png_of((60, 60)));
        let offered = on_card(d.path(), &game);
        let all = held(&offered);
        assert!(all[1..].contains(&jpg()) && all[1..].contains(&png_of((50, 50))), "{offered:?}");

        let back = offered.iter().find(|f| std::fs::read(&f.file).unwrap() == jpg()).unwrap();
        wear(d.path(), &game, &back.file).unwrap();
        assert_eq!(files(d.path()), ["Alundra (France).back.jpg", "Alundra (France).front.jpg"]);
        assert_eq!(held(&on_card(d.path(), &game))[0], jpg());
        assert!(held(&on_card(d.path(), &game)).contains(&png_of((60, 60))));
    }

    /// Without a copy, nothing is written.
    #[test]
    fn a_front_that_cannot_be_kept_stays() {
        let d = tempfile::tempdir().unwrap();
        let game = game(d.path());
        put(d.path(), ".front.jpg", &jpg());
        std::fs::write(d.path().join("Backups"), b"a file in the way").unwrap();
        let new = d.path().join("new.png");
        std::fs::write(&new, png_of((60, 60))).unwrap();
        assert!(wear(d.path(), &game, &new).is_err());
        assert_eq!(files(d.path()), ["Alundra (France).front.jpg"]);
    }

    #[test]
    fn the_same_picture_is_offered_once_and_said_by_its_region() {
        let _alone = floppy_set::alone_with_the_set();
        let d = tempfile::tempdir().unwrap();
        let game = game(d.path());
        put(d.path(), ".front.png", &png_of((60, 60)));
        let ask = |url: &str| match url.rsplit('/').next().unwrap() {
            "PS1.json" => Ok(br#"{"Alundra (France)":{"box":"files/ab/f.png","region":"fr"}}"#.to_vec()),
            "f.png" => Ok(png_of((60, 60))),
            ".index" => Ok(b"Alundra (USA).png\nAlundra (Japan).png\nOther.png\n".to_vec()),
            "Alundra%20%28USA%29.png" => Ok(png_of((90, 60))),
            _ => Err(UpdateFail::Download),
        };
        let offered = with_servers(d.path(), &game, &ask, &ask);
        assert_eq!(held(&offered)[0], png_of((60, 60)));
        assert_eq!(offered[0].name, "French");
        assert!(offered.len() <= 2, "{offered:?}");
        assert!(offered[1..].iter().all(|f| f.name == "American"), "{offered:?}");
    }

    #[test]
    fn the_cards_front_is_offered_first_and_a_refused_one_asks_libretro_for_nothing() {
        let ours = png_of((60, 60));
        for (card, libretro) in [
            (good("A.png", &ours, (60, 60), (60, 60)), true),
            (json!({"verdict": "refused", "why": "fake"}), false),
        ] {
            let _alone = floppy_set::alone_with_the_set();
            let d = tempfile::tempdir().unwrap();
            let asked = std::cell::Cell::new(false);
            let ask = |url: &str| {
                asked.set(asked.get() || url.contains("libretro"));
                match url.strip_prefix(floppy_set::FLOPPY_ART) {
                    Some("fronts/PS1.json") => Ok(cards(json!({"Alundra (France)": card}))),
                    _ => Err(UpdateFail::Download),
                }
            };
            let offered = with_servers(d.path(), &game(d.path()), &ask, &|_| Ok(ours.clone()));
            assert_eq!(asked.get(), libretro);
            let expected: &[Vec<u8>] = if libretro { std::slice::from_ref(&ours) } else { &[] };
            assert_eq!(held(&offered), expected);
            assert!(offered.iter().all(|f| f.name == "French"));
        }
    }

    /// What the card trims no longer looks like the whole file it comes from.
    #[test]
    fn the_file_the_card_names_is_not_offered_again_whole() {
        let (whole, american) = (png_of((60, 60)), png_of((90, 60)));
        let mut card = good("alundra (france).png", &whole, (60, 60), (30, 60));
        card["crop"] = json!([0, 0, 30, 60]);
        let ask = |url: &str| match url.rsplit('/').next().unwrap() {
            "PS1.json" if url.contains("fronts/") => Ok(cards(json!({"Alundra (France)": card}))),
            ".index" => Ok(b"Alundra (France).png\nAlundra (USA).png\n".to_vec()),
            "Alundra%20%28France%29.png" => Ok(whole.clone()),
            "Alundra%20%28USA%29.png" => Ok(american.clone()),
            _ => Err(UpdateFail::Download),
        };
        let offered = |pin: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>| {
            let _alone = floppy_set::alone_with_the_set();
            let d = tempfile::tempdir().unwrap();
            held(&with_servers(d.path(), &game(d.path()), &ask, pin))
        };
        let given = offered(&|_| Ok(whole.clone()));
        assert!(given.len() == 2 && given[0] != whole && given[1] == american, "{}", given.len());
        assert_eq!(offered(&|_| Err(UpdateFail::Offline)), [whole.clone(), american.clone()]);
    }

    #[test]
    fn without_wifi_only_the_card_answers() {
        let _alone = floppy_set::alone_with_the_set();
        let d = tempfile::tempdir().unwrap();
        let game = game(d.path());
        let offline = |_: &str| Err(UpdateFail::Offline);
        assert_eq!(with_servers(d.path(), &game, &offline, &offline), []);
        put(d.path(), ".front.jpg", &jpg());
        let offered = with_servers(d.path(), &game, &offline, &offline);
        assert_eq!((offered.len(), offered[0].name), (1, "Current One"));
    }
}
