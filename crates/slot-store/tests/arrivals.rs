//! `Config/added.txt`: when slot first saw each game of the card.

mod common;

use std::path::Path;

use common::tmp_root;
use slot_store::{Arrivals, Cart, Platform, Recent};

const DAY: u64 = 1_766_700_000;

fn cart(platform: Platform, stem: &str) -> Cart {
    Cart {
        platform,
        stem: stem.into(),
        rom: format!("Games/{stem}").into(),
        label: None,
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

fn gba(stems: &[&str]) -> Vec<Cart> {
    stems.iter().map(|s| cart(Platform::Gba, s)).collect()
}

fn put(root: &Path, text: impl AsRef<[u8]>) {
    std::fs::write(root.join("Config/added.txt"), text).unwrap();
}

fn text(root: &Path) -> String {
    std::fs::read_to_string(root.join("Config/added.txt")).unwrap_or_default()
}

/// Each game with its date, none for one that was there before.
fn known(list: &Arrivals) -> Vec<(&str, Option<u64>)> {
    list.games().iter().map(|a| (a.game.stem.as_str(), a.at)).collect()
}

#[test]
fn the_first_time_every_game_was_already_there() {
    let d = tmp_root();
    let list = Arrivals::note(d.path(), &gba(&["Zelda", "1943", "metroid"]), DAY);
    assert_eq!(known(&list), [("1943", None), ("metroid", None), ("Zelda", None)]);
    assert_eq!(text(d.path()), "gba/1943\ngba/metroid\ngba/Zelda\n");
}

#[test]
fn a_new_game_goes_first_whatever_the_clock_says() {
    let d = tmp_root();
    Arrivals::note(d.path(), &gba(&["Zelda"]), DAY);
    let name = "12 Pokémon - Édition Émeraude (France)";
    Arrivals::note(d.path(), &gba(&["Zelda", name]), DAY);
    // Two at once, by name, by a clock gone back to 1970.
    let list = Arrivals::note(d.path(), &gba(&["Zelda", "Wario", "Apotris", name]), 0);
    let want = [("Apotris", Some(0)), ("Wario", Some(0)), (name, Some(DAY)), ("Zelda", None)];
    assert_eq!(known(&list), want);
    assert_eq!(text(d.path()), format!("0 gba/Apotris\n0 gba/Wario\n{DAY} gba/{name}\ngba/Zelda\n"));
    let again = Arrivals::note(d.path(), &gba(&["Zelda", "Wario", "Apotris", name]), DAY + 9);
    assert_eq!(again, list);
}

#[test]
fn a_game_the_card_does_not_show_today_is_not_forgotten() {
    let d = tmp_root();
    put(d.path(), "7 gba/Wario\ngba/Zelda\ngb/Tetris\n");
    Arrivals::note(d.path(), &[], DAY);
    let list = Arrivals::note(d.path(), &gba(&["Emerald"]), DAY);
    let all = [("Emerald", Some(DAY)), ("Wario", Some(7)), ("Zelda", None), ("Tetris", None)];
    assert_eq!(known(&list), all);
    let mut back = gba(&["Emerald", "Wario", "Zelda"]);
    back.push(cart(Platform::Gb, "Tetris"));
    assert_eq!(known(&Arrivals::note(d.path(), &back, DAY + 9)), all);
}

/// The games it missed would all be new the next time.
#[test]
fn a_card_read_by_half_does_not_start_the_list() {
    let d = tmp_root();
    std::fs::remove_dir(d.path().join("Games/GB")).unwrap();
    std::fs::write(d.path().join("Games/GB"), "not a folder").unwrap();
    let list = Arrivals::note(d.path(), &gba(&["Zelda"]), DAY);
    assert_eq!(known(&list), [("Zelda", None)]);
    assert_eq!(text(d.path()), "");
    std::fs::remove_file(d.path().join("Games/GB")).unwrap();
    let whole = [cart(Platform::Gba, "Zelda"), cart(Platform::Gb, "Tetris")];
    assert_eq!(known(&Arrivals::note(d.path(), &whole, DAY)), [("Tetris", None), ("Zelda", None)]);
    assert_eq!(text(d.path()), "gb/Tetris\ngba/Zelda\n");
    // Once started, a folder that does not read keeps no new game out.
    std::fs::remove_dir_all(d.path().join("Games/GB")).ok();
    std::fs::write(d.path().join("Games/GB"), "not a folder").unwrap();
    Arrivals::note(d.path(), &gba(&["Zelda", "Emerald"]), DAY);
    assert_eq!(text(d.path()), format!("{DAY} gba/Emerald\ngb/Tetris\ngba/Zelda\n"));
}

#[test]
fn a_card_without_games_does_not_start_the_list() {
    let d = tmp_root();
    Arrivals::note(d.path(), &[], DAY);
    assert!(!d.path().join("Config/added.txt").exists());
}

#[test]
fn with_nothing_new_the_file_is_not_written() {
    let d = tmp_root();
    let by_hand = "\u{feff}7 gba/Wario\r\n\r\nnothing\n5 xyz/Other\n-4 gba/Less\n6 gba/Wario\ngba/12 34 Alone";
    put(d.path(), by_hand);
    let list = Arrivals::note(d.path(), &gba(&["Wario", "12 34 Alone"]), DAY);
    assert_eq!(known(&list), [("Wario", Some(7)), ("12 34 Alone", None)]);
    assert_eq!(text(d.path()), by_hand);
}

#[test]
fn a_file_that_does_not_read_is_never_written_over() {
    let d = tmp_root();
    let long = "7 gba/Zelda\n".repeat(slot_store::LIST_MAX as usize / 12 + 1);
    put(d.path(), &long);
    let list = Arrivals::note(d.path(), &gba(&["Wario"]), DAY);
    assert!(list.unread() && list.games().is_empty());
    assert!(Arrivals::follow(d.path(), Platform::Gba, "Zelda", None).is_err());
    assert!(text(d.path()) == long, "written over");
}

#[test]
fn a_game_of_another_console_is_not_its_namesake() {
    let d = tmp_root();
    put(d.path(), "gba/Aladdin\n");
    let both = [cart(Platform::Gba, "Aladdin"), cart(Platform::Snes, "Aladdin")];
    let list = Arrivals::note(d.path(), &both, DAY);
    assert_eq!(text(d.path()), format!("{DAY} snes/Aladdin\ngba/Aladdin\n"));
    let of = |platform| list.of(platform, "Aladdin").cloned().unwrap();
    assert_eq!(of(Platform::Snes).at, Some(DAY));
    assert_eq!(of(Platform::Gba).at, None);
    assert_eq!(of(Platform::Gba).game, Recent { platform: Platform::Gba, stem: "Aladdin".into() });
    assert!(list.of(Platform::Gb, "Aladdin").is_none());
}

#[test]
fn a_game_renamed_keeps_its_place_and_one_removed_leaves() {
    let d = tmp_root();
    put(d.path(), "9 gba/Wario\n7 gba/Zelda\ngba/Fusion\ngb/Zelda\n");
    let follow = |stem, to| Arrivals::follow(d.path(), Platform::Gba, stem, to).unwrap();
    follow("Zelda", Some("Link"));
    assert_eq!(text(d.path()), "9 gba/Wario\n7 gba/Link\ngba/Fusion\ngb/Zelda\n");
    // Wario left the card by a computer: its line is not the renamed game's.
    follow("Fusion", Some("Wario"));
    assert_eq!(text(d.path()), "7 gba/Link\ngba/Wario\ngb/Zelda\n");
    follow("Wario", Some("Wario"));
    follow("Unknown", Some("Link"));
    assert_eq!(text(d.path()), "7 gba/Link\ngba/Wario\ngb/Zelda\n");
    follow("Link", None);
    assert_eq!(text(d.path()), "gba/Wario\ngb/Zelda\n");
}

#[test]
fn a_rename_does_not_start_the_list() {
    let d = tmp_root();
    Arrivals::follow(d.path(), Platform::Gba, "Zelda", Some("Link")).unwrap();
    assert!(!d.path().join("Config/added.txt").exists());
}
