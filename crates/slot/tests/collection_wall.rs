//! The wall of collections: one shelf of the row for Favorites and every collection, and what
//! opens from it.

mod common;

use std::path::Path;

use common::{tmp_root_with_carts, write_gb_cart};
use slot::app::App;
use slot_input::{Action, Btn};
use slot_store::{
    read_slot_state, write_slot_state, KidMode, Platform, Recent, ShelfMode, ShelfView, SlotState,
    COLLECTIONS_MAX, KID_SHELF_ALL,
};
use slot_ui::WallKind;
use tempfile::TempDir;

const WALL: &str = "collections";

fn gba(stem: &str) -> Recent {
    Recent { platform: Platform::Gba, stem: stem.into() }
}

fn put(root: &Path, name: &str, text: &str) {
    let dir = root.join("Collections");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.txt")), text).unwrap();
}

fn text(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(format!("Collections/{name}.txt"))).unwrap()
}

fn bare_card() -> TempDir {
    let d = tmp_root_with_carts(&["Alpha", "Bravo", "Charlie", "Delta"]);
    write_gb_cart(&d, "Catrap", "CATRAP");
    d
}

/// Four collections: Courses, Mix, Vide (nothing in it) and Zelda.
fn card() -> TempDir {
    let d = bare_card();
    put(d.path(), "Courses", "gba/Alpha\ngba/Gone\ngba/Bravo\n");
    put(d.path(), "Mix", "gb/Catrap\ngba/Charlie\n");
    put(d.path(), "Vide", "");
    put(d.path(), "Zelda", "gba/Delta\n");
    d
}

fn loved() -> SlotState {
    SlotState { favorites: vec![gba("Alpha"), gba("Charlie")], ..SlotState::default() }
}

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &SlotState { clock_set: true, language_picked: true, ..state }).unwrap();
    App::boot(root)
}

fn press(a: &mut App, btn: Btn) {
    common::through(a, btn);
}

fn settle(a: &mut App) {
    (0..60).for_each(|_| a.update(1.0 / 60.0));
}

fn to_wall(a: &mut App) {
    for _ in 0..20 {
        if a.shelf_key() == WALL {
            return;
        }
        press(a, Btn::R1);
    }
    panic!("no wall in the row");
}

fn picked(a: &App) -> String {
    let wall = a.wall_view().expect("the wall is up");
    wall.tiles.into_iter().find(|t| t.picked).expect("one is picked").name
}

fn pick(a: &mut App, name: &str) {
    for _ in 0..80 {
        if picked(a) == name {
            return;
        }
        press(a, Btn::Right);
        settle(a);
    }
    panic!("no {name} on the wall");
}

/// What R1 goes through, once round.
fn row(a: &mut App) -> Vec<String> {
    let mut seen = Vec::new();
    while !seen.contains(&a.shelf_key()) {
        seen.push(a.shelf_key());
        press(a, Btn::R1);
    }
    seen.sort();
    seen
}

#[test]
fn the_row_has_one_shelf_for_favorites_and_the_collections() {
    let d = card();
    for (mode, want) in [
        (ShelfMode::All, vec!["collections", "gb", "gba"]),
        // The old setting still leaves the consoles out.
        (ShelfMode::Collections, vec!["collections"]),
    ] {
        let mut a = boot_with(d.path(), SlotState { shelf_mode: mode, ..loved() });
        to_wall(&mut a);
        assert_eq!(row(&mut a), want, "{mode:?}");
        assert_eq!(a.shelf_header_view().as_deref(), Some("Collections"));
        assert_eq!(a.empty_shelf(), None);
    }
}

#[test]
fn the_wall_has_favorites_the_collections_and_a_place_for_a_new_one() {
    let d = card();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    let mut seen = Vec::new();
    for _ in 0..6 {
        let wall = a.wall_view().unwrap();
        let t = wall.tiles.into_iter().find(|t| t.picked).unwrap();
        seen.push((t.kind, t.name, t.count));
        press(&mut a, Btn::Right);
        settle(&mut a);
    }
    let of = |kind, name: &str, count| (kind, name.to_string(), count);
    assert_eq!(
        seen,
        [
            of(WallKind::Favorites, "Favorites", 2),
            // Gone is not on the card.
            of(WallKind::Collection, "Courses", 2),
            of(WallKind::Collection, "Mix", 2),
            of(WallKind::Collection, "Vide", 0),
            of(WallKind::Collection, "Zelda", 1),
            of(WallKind::New, "New Collection", 0),
        ]
    );
    assert_eq!(picked(&a), "Favorites", "round to the first");
}

#[test]
fn up_and_down_go_by_rows_and_keep_the_column() {
    let d = card();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    for (btn, want) in [
        (Btn::Down, "Vide"),
        (Btn::Right, "Zelda"),
        (Btn::Down, "Courses"),
        (Btn::Down, "Zelda"),
        (Btn::Right, "New Collection"),
        (Btn::Up, "Mix"),
        (Btn::Up, "New Collection"),
        (Btn::Left, "Zelda"),
        (Btn::Up, "Courses"),
    ] {
        press(&mut a, btn);
        assert_eq!(picked(&a), want, "{btn:?}");
    }
}

#[test]
fn a_opens_and_b_comes_back_to_the_same_tile() {
    let d = card();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    pick(&mut a, "Mix");
    press(&mut a, Btn::A);
    common::crate_opens(&mut a);
    assert_eq!(a.shelf_key(), "collection/Mix");
    assert_eq!(a.shelf_stems(), ["Catrap", "Charlie"]);
    assert!(matches!(a.phase(), slot::app::Phase::Shelf), "the press that opens starts no game");
    press(&mut a, Btn::B);
    assert_eq!((a.shelf_key().as_str(), picked(&a).as_str()), (WALL, "Mix"));
    press(&mut a, Btn::B);
    assert_eq!(a.shelf_key(), WALL, "nothing above the wall");
    pick(&mut a, "Favorites");
    press(&mut a, Btn::A);
    common::crate_opens(&mut a);
    assert_eq!((a.shelf_key().as_str(), a.shelf_header_view().as_deref()), ("favorites", Some("Favorites")));
    press(&mut a, Btn::B);
    assert_eq!((a.shelf_key().as_str(), picked(&a).as_str()), (WALL, "Favorites"));
}

/// The games come up in a few pictures, and a press does not wait for them.
#[test]
fn a_crate_opens_in_a_few_pictures_and_no_press_is_lost() {
    let d = card();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    pick(&mut a, "Mix");
    let games = |a: &App| a.wall_view().and_then(|w| w.tiles.into_iter().find(|t| t.picked)).map(|t| t.games);
    press(&mut a, Btn::A);
    let (mut pictures, mut frames) = (vec![games(&a)], 0);
    while a.shelf_key() == WALL {
        frames += 1;
        assert!(frames < 15, "a quarter of a second at most");
        a.update(1.0 / 60.0);
        if a.shelf_key() == WALL && pictures.last() != Some(&games(&a)) {
            pictures.push(games(&a));
        }
    }
    assert_eq!((pictures.len(), a.shelf_key().as_str()), (2, "collection/Mix"));
    press(&mut a, Btn::B);
    // Two presses in a row: the second one is for the shelf.
    press(&mut a, Btn::A);
    press(&mut a, Btn::Right);
    assert_eq!((a.shelf_key().as_str(), a.selected_stem()), ("collection/Mix", Some("Charlie")));
    // With reduced motion there is nothing to wait for.
    drop(a);
    let state = SlotState { reduced_motion: true, shelf: Some(WALL.into()), collection: Some("collection/Mix".into()), ..loved() };
    let mut a = boot_with(d.path(), state);
    press(&mut a, Btn::A);
    assert_eq!(a.shelf_key(), "collection/Mix");
}

/// B held draws a game at random, and its release does not leave the collection.
#[test]
fn b_held_still_draws_a_game() {
    let d = card();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    pick(&mut a, "Mix");
    press(&mut a, Btn::A);
    let was = a.selected_stem().map(str::to_string);
    a.apply(Action::GbaDown(Btn::B));
    (0..3).for_each(|_| settle(&mut a));
    a.apply(Action::GbaUp(Btn::B));
    assert_eq!(a.shelf_key(), "collection/Mix");
    assert_ne!(a.selected_stem().map(str::to_string), was);
}

#[test]
fn a_collection_keeps_its_view_and_the_others_theirs() {
    let d = card();
    let mut state = loved();
    state.shelf_views.set("collection/Mix", ShelfView::List);
    let mut a = boot_with(d.path(), state);
    to_wall(&mut a);
    assert_eq!(a.shelf_view(), ShelfView::Carts);
    pick(&mut a, "Mix");
    press(&mut a, Btn::A);
    common::crate_opens(&mut a);
    assert!(a.list_shown());
    press(&mut a, Btn::B);
    assert_eq!(a.shelf_key(), WALL, "B leaves a list too");
    a.flush_state();
    assert_eq!(read_slot_state(d.path()).shelf_views.get("collection/Mix"), ShelfView::List);
}

#[test]
fn l1_and_r1_leave_a_collection_as_they_leave_the_wall() {
    let d = card();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    press(&mut a, Btn::R1);
    let next = a.shelf_key();
    press(&mut a, Btn::L1);
    pick(&mut a, "Zelda");
    press(&mut a, Btn::A);
    press(&mut a, Btn::R1);
    assert_eq!(a.shelf_key(), next);
    press(&mut a, Btn::L1);
    assert_eq!((a.shelf_key().as_str(), picked(&a).as_str()), (WALL, "Zelda"));
}

#[test]
fn the_collection_buttons_go_from_tile_to_tile_and_from_collection_to_collection() {
    let d = card();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    a.apply(Action::NextCollection);
    assert_eq!(picked(&a), "Courses");
    a.apply(Action::PreviousCollection);
    assert_eq!(picked(&a), "Favorites");
    press(&mut a, Btn::A);
    let mut seen = Vec::new();
    for _ in 0..4 {
        a.apply(Action::NextCollection);
        seen.push(a.shelf_key());
    }
    // Vide has nothing to stand on: gone past.
    assert_eq!(seen, ["collection/Courses", "collection/Mix", "collection/Zelda", "favorites"]);
    a.apply(Action::PreviousCollection);
    press(&mut a, Btn::B);
    assert_eq!(picked(&a), "Zelda", "back on the one that was in front");
}

#[test]
fn l2_and_r2_step_on_the_wall() {
    let d = card();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    press(&mut a, Btn::R2);
    assert_eq!(picked(&a), "Courses");
    press(&mut a, Btn::L2);
    assert_eq!(picked(&a), "Favorites");
}

#[test]
fn the_console_starts_where_it_was_left() {
    let d = card();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    pick(&mut a, "Mix");
    a.flush_state();
    drop(a);
    let mut a = App::boot(d.path());
    assert_eq!((a.shelf_key().as_str(), picked(&a).as_str()), (WALL, "Mix"));
    press(&mut a, Btn::A);
    common::crate_opens(&mut a);
    a.flush_state();
    drop(a);
    let mut a = App::boot(d.path());
    assert_eq!(a.shelf_key(), "collection/Mix");
    press(&mut a, Btn::B);
    assert_eq!(picked(&a), "Mix");
}

/// The settings of before the wall: the shelf in front was a collection's own.
#[test]
fn settings_from_before_the_wall_are_read() {
    let d = card();
    for shelf in ["favorites", "collection/Zelda"] {
        let cart = if shelf == "favorites" { "Alpha" } else { "Delta" };
        let state = SlotState {
            shelf: Some(shelf.into()),
            shelf_cart: Some(gba(cart)),
            collection: Some("collection/Mix".into()),
            ..loved()
        };
        let mut a = boot_with(d.path(), state);
        assert_eq!(a.shelf_key(), shelf);
        press(&mut a, Btn::B);
        assert_eq!(a.shelf_key(), WALL);
    }
    let before: Vec<_> = ["Courses", "Mix", "Vide", "Zelda"].map(|n| text(d.path(), n)).into();
    assert_eq!(before, ["gba/Alpha\ngba/Gone\ngba/Bravo\n", "gb/Catrap\ngba/Charlie\n", "", "gba/Delta\n"]);
}

#[test]
fn a_hidden_shelf_is_not_on_the_wall_and_stays_hidden() {
    let d = card();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let file = d.path().join("Config/visibility.txt");
    std::fs::write(&file, "shelf=collection/Mix\nshelf=favorites\n").unwrap();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    let names: Vec<String> = a.wall_view().unwrap().tiles.into_iter().map(|t| t.name).collect();
    assert_eq!(names, ["Courses", "Vide", "Zelda", "New Collection"]);
    assert_eq!(std::fs::read_to_string(file).unwrap(), "shelf=collection/Mix\nshelf=favorites\n");
}

#[test]
fn with_nothing_to_show_the_row_goes_past() {
    let d = bare_card();
    let mut a = boot_with(d.path(), SlotState::default());
    assert_eq!(row(&mut a), ["gb", "gba"]);
}

#[test]
fn collections_without_a_favorite_and_favorites_without_a_collection() {
    let d = bare_card();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    let names: Vec<String> = a.wall_view().unwrap().tiles.into_iter().map(|t| t.name).collect();
    assert_eq!(names, ["Favorites", "New Collection"]);
    drop(a);
    put(d.path(), "Mix", "gba/Alpha\n");
    let mut a = boot_with(d.path(), SlotState::default());
    to_wall(&mut a);
    assert_eq!(picked(&a), "Favorites");
    press(&mut a, Btn::A);
    assert_eq!(a.shelf_key(), WALL, "nothing in it to open");
    assert_eq!(a.collection_said().map(|s| s.1), Some("Press Y on a game to add it"));
}

#[test]
fn the_last_favorite_taken_out_goes_back_to_the_wall() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState { favorites: vec![gba("Alpha")], ..SlotState::default() });
    to_wall(&mut a);
    pick(&mut a, "Favorites");
    press(&mut a, Btn::A);
    press(&mut a, Btn::Y);
    assert_eq!(a.shelf_key(), WALL);
}

#[test]
fn start_opens_the_page_of_a_collection_and_closing_it_comes_back_to_the_wall() {
    let d = card();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    pick(&mut a, "Mix");
    press(&mut a, Btn::Start);
    assert_eq!(a.shelf_header_view().as_deref(), Some("Mix"));
    press(&mut a, Btn::B);
    assert_eq!((a.shelf_key().as_str(), picked(&a).as_str()), (WALL, "Mix"));
    assert!(a.tick_list_view().is_none());
    // Deleted from there: the file goes to the backups, the games stay.
    press(&mut a, Btn::Start);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    assert!(a.asks_to_delete_collection());
    press(&mut a, Btn::X);
    assert!(a.tick_list_view().is_none());
    assert_eq!(a.shelf_key(), WALL);
    assert!(!d.path().join("Collections/Mix.txt").exists());
    assert!(d.path().join("Backups/collections").exists());
    // There is no page for the favorites.
    pick(&mut a, "Favorites");
    press(&mut a, Btn::Start);
    assert!(a.tick_list_view().is_none());
}

fn key(a: &mut App, label: &str) {
    for _ in 0..a.keyboard().unwrap().rows().len() {
        let kb = a.keyboard().unwrap();
        let caps = kb.rows()[kb.row()];
        if let Some(col) = caps.iter().position(|cap| kb.label(*cap) == label) {
            while a.keyboard().unwrap().col() != col {
                press(a, Btn::Right);
            }
            return press(a, Btn::A);
        }
        press(a, Btn::Down);
    }
    panic!("no key {label}");
}

#[test]
fn a_new_collection_is_made_from_the_wall_then_filled_there() {
    let d = card();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    pick(&mut a, "New Collection");
    press(&mut a, Btn::A);
    assert!(a.keyboard().is_some());
    key(&mut a, "o");
    key(&mut a, "k");
    press(&mut a, Btn::Start);
    assert!(a.keyboard().is_none());
    assert_eq!((a.shelf_key().as_str(), picked(&a).as_str()), (WALL, "ok"));
    assert_eq!(text(d.path(), "ok"), "");
    // Empty, A gives the games of the card to tick.
    press(&mut a, Btn::A);
    let (rows, at) = a.tick_list_view().expect("the games");
    assert_eq!((rows.len(), at), (5, 0));
    press(&mut a, Btn::A);
    assert_eq!(text(d.path(), "ok"), "gba/Alpha\n");
    press(&mut a, Btn::B);
    assert_eq!((a.shelf_key().as_str(), picked(&a).as_str()), (WALL, "ok"));
    press(&mut a, Btn::A);
    common::crate_opens(&mut a);
    assert_eq!((a.shelf_key().as_str(), a.shelf_stems()), ("collection/ok", vec!["Alpha"]));
    assert!(!d.path().join("Collections/Kid Games.txt").exists(), "the child's list is not touched");
}

#[test]
fn leaving_the_keyboard_makes_nothing() {
    let d = card();
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    pick(&mut a, "New Collection");
    press(&mut a, Btn::A);
    assert!(a.keyboard().is_some());
    press(&mut a, Btn::Y);
    settle(&mut a);
    assert!(a.keyboard().is_none() && a.tick_list_view().is_none());
    assert_eq!(a.shelf_key(), WALL);
    assert_eq!(std::fs::read_dir(d.path().join("Collections")).unwrap().count(), 4);
}

#[test]
fn sixty_four_collections_are_all_there_and_only_the_ones_in_sight_are_loaded() {
    let d = bare_card();
    for i in 0..COLLECTIONS_MAX {
        put(d.path(), &format!("n{i:02}"), "gba/Alpha\ngba/Bravo\ngba/Charlie\ngba/Delta\n");
    }
    let mut a = boot_with(d.path(), loved());
    to_wall(&mut a);
    let mut most = 0;
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..COLLECTIONS_MAX + 2 {
        seen.insert(picked(&a));
        most = most.max(a.wall_view().unwrap().tiles.iter().map(|t| t.games.len()).sum());
        press(&mut a, Btn::Right);
        settle(&mut a);
    }
    assert_eq!(seen.len(), COLLECTIONS_MAX + 2);
    // Three games on each tile of the two rows in sight.
    assert_eq!(most, 18);
    pick(&mut a, "New Collection");
    press(&mut a, Btn::A);
    assert!(a.keyboard().is_none(), "one too many");
    assert_eq!(a.collection_said().map(|s| s.1), Some("64 collections at most"));
}

fn kid(mode: KidMode, shelf: &str) -> SlotState {
    SlotState { kid_mode: mode, kid_shelf: shelf.into(), ..loved() }
}

/// Every button and every action that moves on the shelf, from the child's one shelf.
fn try_to_leave(a: &mut App) -> Vec<String> {
    let mut seen = vec![a.shelf_key()];
    for btn in [
        Btn::B, Btn::L1, Btn::R1, Btn::L2, Btn::R2, Btn::Up, Btn::Down, Btn::Left, Btn::Right, Btn::Start,
        Btn::Select, Btn::X, Btn::Y, Btn::B,
    ] {
        press(a, btn);
        seen.push(a.shelf_key());
        assert!(a.wall_view().is_none(), "{btn:?} shows the wall");
        assert!(a.tick_list_view().is_none() && a.keyboard().is_none(), "{btn:?}");
    }
    for action in [Action::PreviousCollection, Action::NextCollection, Action::PreviousShelf, Action::NextShelf] {
        a.apply(action);
        seen.push(a.shelf_key());
    }
    seen.sort();
    seen.dedup();
    seen
}

#[test]
fn a_child_held_to_a_collection_or_to_the_favorites_never_reaches_the_wall() {
    let d = card();
    for shelf in ["collection/Mix", "favorites"] {
        // Left on the wall by the parent.
        let state = SlotState {
            shelf: Some(WALL.into()),
            collection: Some("collection/Zelda".into()),
            ..kid(KidMode::OneShelf, shelf)
        };
        let mut a = boot_with(d.path(), state);
        assert_eq!(try_to_leave(&mut a), [shelf]);
    }
    // One that is gone, or empty: nothing opens.
    for shelf in ["collection/Vide", "collection/Gone", WALL] {
        let mut a = boot_with(d.path(), kid(KidMode::OneShelf, shelf));
        assert_eq!(try_to_leave(&mut a), [KID_SHELF_ALL]);
        assert_eq!(a.shelf_stems(), Vec::<&str>::new());
    }
}

/// The collections are the parent's: the favorites stay a shelf of the row for the child, alone.
#[test]
fn a_child_on_the_shelves_has_the_favorites_and_no_wall() {
    let d = card();
    let state = SlotState { shelf: Some(WALL.into()), ..kid(KidMode::Shelves, KID_SHELF_ALL) };
    let mut a = boot_with(d.path(), state);
    assert_ne!(a.shelf_key(), WALL);
    assert_eq!(row(&mut a), ["favorites", "gb", "gba"]);
    for _ in 0..4 {
        if a.shelf_key() == "favorites" {
            break;
        }
        press(&mut a, Btn::R1);
    }
    press(&mut a, Btn::B);
    assert_eq!(a.shelf_key(), "favorites", "B goes nowhere");
}

#[test]
fn the_wall_is_never_a_shelf_for_the_child() {
    let d = card();
    let a = boot_with(d.path(), loved());
    assert!(!a.kid_shelf_choices().iter().any(|c| c == WALL));
    assert!(a.kid_shelf_choices().iter().any(|c| c == "collection/Mix"));
}
