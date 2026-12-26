//! Sort By, Recently Added: the last game to come on the card goes first.

mod common;
#[path = "common/patches.rs"]
mod patches;

use std::path::Path;

use common::{tmp_root_with_carts, write_gb_cart, CLOCK_IS_SET};
use slot::app::App;
use slot_input::Btn;
use slot_store::{write_slot_state, Platform, Recent, ShelfSort, SlotState, Visibility};
use tempfile::TempDir;

const BY_NAME: [&str; 4] = ["Apotris", "Emerald", "Fusion", "Zelda"];

fn card() -> TempDir {
    std::env::set_var("SLOT_LANG", "en");
    let d = tmp_root_with_carts(&BY_NAME);
    write_gb_cart(&d, "Tetris", "TETRIS");
    d
}

fn state() -> SlotState {
    SlotState { clock_set: true, language_picked: true, shelf_sort: ShelfSort::Added, ..SlotState::default() }
}

fn boot(root: &Path) -> App {
    write_slot_state(root, &state()).unwrap();
    common::app_booting_at(root, CLOCK_IS_SET).0
}

fn add(root: &Path, stem: &str) {
    std::fs::copy(root.join("Games/GBA/Zelda.gba"), root.join(format!("Games/GBA/{stem}.gba"))).unwrap();
}

fn text(root: &Path) -> String {
    std::fs::read_to_string(root.join("Config/added.txt")).unwrap_or_default()
}

fn pick(a: &mut App, stem: &str) {
    for _ in 0..20 {
        if a.selected_stem() == Some(stem) {
            return;
        }
        common::through(a, Btn::Right);
    }
    panic!("{stem} is not on this shelf");
}

fn go_to(a: &mut App, shelf: &str) {
    for _ in 0..20 {
        if a.shelf_platform_name() == Some(shelf) {
            return;
        }
        common::through(a, Btn::R1);
    }
    panic!("never reached {shelf}");
}

#[test]
fn a_game_put_on_the_card_by_a_computer_goes_first_and_stays_there() {
    let d = card();
    assert_eq!(boot(d.path()).shelf_stems(), BY_NAME);
    add(d.path(), "Metroid");
    let first = ["Metroid", "Apotris", "Emerald", "Fusion", "Zelda"];
    assert_eq!(boot(d.path()).shelf_stems(), first);
    let mut a = boot(d.path());
    assert_eq!(a.shelf_stems(), first);
    // Down leaves the new games for the first letter.
    pick(&mut a, "Metroid");
    common::through(&mut a, Btn::Down);
    assert_eq!(a.selected_stem(), Some("Apotris"));
}

#[test]
fn a_game_that_comes_while_slot_runs_goes_first_and_the_centre_stays() {
    let d = card();
    let mut a = boot(d.path());
    pick(&mut a, "Fusion");
    add(d.path(), "Metroid");
    a.queue_rescan(slot_store::scan(d.path()).unwrap());
    common::connect(&mut a);
    for _ in 0..200 {
        a.update(1.0 / 60.0);
    }
    assert_eq!(a.shelf_stems(), ["Metroid", "Apotris", "Emerald", "Fusion", "Zelda"]);
    assert_eq!(a.selected_stem(), Some("Fusion"));
    assert!(text(d.path()).lines().next().unwrap().ends_with(" gba/Metroid"), "{}", text(d.path()));
}

#[test]
fn a_hidden_game_shown_again_is_not_new() {
    let d = card();
    let game = Recent { platform: Platform::Gba, stem: "Zelda".into() };
    let hide = |yes| {
        let mut v = Visibility::default();
        v.set_game(&game, yes);
        v.save(d.path()).unwrap();
    };
    hide(true);
    assert_eq!(boot(d.path()).shelf_stems(), BY_NAME[..3]);
    hide(false);
    assert_eq!(boot(d.path()).shelf_stems(), BY_NAME);
}

#[test]
fn a_patch_put_on_the_card_is_a_new_game() {
    let d = card();
    boot(d.path());
    let patched = patches::patch_gba(d.path(), "Fusion");
    let a = boot(d.path());
    assert_eq!(a.shelf_stems()[..2], [patched.as_str(), "Apotris"]);
}

#[test]
fn all_the_shelves_sort_by_puts_in_order_follow_it() {
    let d = card();
    std::fs::write(d.path().join("Config/added.txt"), "9 gb/Tetris\n8 gba/Zelda\ngba/Apotris\ngba/Emerald\ngba/Fusion\n").unwrap();
    let game = |platform, stem: &str| Recent { platform, stem: stem.into() };
    let some = vec![game(Platform::Gba, "Apotris"), game(Platform::Gba, "Zelda"), game(Platform::Gb, "Tetris")];
    let state = SlotState { show_recents: true, favorites: some.clone(), recents: some, ..state() };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = common::app_booting_at(d.path(), CLOCK_IS_SET).0;
    go_to(&mut a, "Game Boy Advance");
    assert_eq!(a.shelf_stems(), ["Zelda", "Apotris", "Emerald", "Fusion"]);
    go_to(&mut a, "Favorites");
    assert_eq!(a.shelf_stems(), ["Tetris", "Zelda", "Apotris"]);
    go_to(&mut a, "Recents");
    assert_eq!(a.shelf_stems(), ["Apotris", "Zelda", "Tetris"]);
    assert_eq!(a.reason_text(), None);
}

#[test]
fn the_line_says_when_it_came() {
    let d = card();
    let lines = format!("{} gba/Zelda\n0 gba/Fusion\ngba/Apotris\ngba/Emerald\ngb/Tetris\n", CLOCK_IS_SET - 60);
    std::fs::write(d.path().join("Config/added.txt"), lines).unwrap();
    // What was played has no part in it.
    std::fs::write(d.path().join("Config/played.txt"), "60 1 gba/Apotris\n").unwrap();
    let mut a = boot(d.path());
    for (stem, says) in [
        ("Zelda", "Added today"),
        ("Fusion", "Added, date unknown"),
        ("Apotris", "Already on the card"),
    ] {
        pick(&mut a, stem);
        assert_eq!(a.reason_text().as_deref(), Some(says), "{stem}");
    }
}

#[test]
fn a_file_that_does_not_read_leaves_the_shelf_by_name_and_says_nothing() {
    let d = card();
    std::fs::create_dir_all(d.path().join("Config/added.txt/kept")).unwrap();
    let a = boot(d.path());
    assert_eq!(a.shelf_stems(), BY_NAME);
    assert_eq!(a.reason_text(), None);
    // The played games are read all the same.
    std::fs::write(d.path().join("Config/played.txt"), "60 1 gba/Zelda\n").unwrap();
    write_slot_state(d.path(), &SlotState { shelf_sort: ShelfSort::PlayTime, ..state() }).unwrap();
    let mut a = common::app_booting_at(d.path(), CLOCK_IS_SET).0;
    pick(&mut a, "Zelda");
    assert_eq!(a.reason_text().as_deref(), Some("1 min played"));
}
