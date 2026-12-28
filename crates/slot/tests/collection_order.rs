//! The order of a collection set on its shelf, and its name and its end from the list.

mod common;

use std::path::Path;

use common::tmp_root_with_carts;
use slot::app::{App, Phase};
use slot::editing::Edit;
use slot_input::{Action, Btn, FAVORITE_HOLD_MS, SELECT_HOLD_MS};
use slot_store::{
    read_slot_state, write_slot_state, KidMode, Platform, Recent, ShelfMode, SlotState, Visibility,
    COLLECTIONS_MAX, KID_SHELF_ALL,
};
use slot_ui::Toast;
use tempfile::TempDir;

const MIX: &str = "gba/Alpha\ngba/Bravo\ngba/Charlie\ngba/Delta\n";

fn put(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn text(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(format!("Collections/{name}.txt"))).unwrap_or_default()
}

fn game(stem: &str) -> Recent {
    Recent { platform: Platform::Gba, stem: stem.into() }
}

fn card() -> TempDir {
    let d = tmp_root_with_carts(&["Alpha", "Bravo", "Charlie", "Delta"]);
    put(d.path(), "Collections/Mix.txt", MIX);
    d
}

/// Only the collections on the row, so that R1 goes through each of them.
fn collections() -> SlotState {
    SlotState { shelf_mode: ShelfMode::Collections, favorites: vec![game("Alpha")], ..SlotState::default() }
}

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    App::boot(root)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn go_to(a: &mut App, key: &str) {
    for _ in 0..12 {
        if a.shelf_key() == key {
            return;
        }
        common::through(a, Btn::R1);
    }
    panic!("no {key} shelf");
}

fn select(a: &mut App, stem: &str) {
    for _ in 0..12 {
        if a.selected_stem() == Some(stem) {
            return;
        }
        press(a, Btn::Right);
    }
    panic!("no {stem} on {}", a.shelf_key());
}

fn take(a: &mut App, stem: &str) {
    select(a, stem);
    common::hold(a, Btn::Select, SELECT_HOLD_MS);
    assert!(matches!(a.edit(), Some(Edit::Moving { game, .. }) if game.stem == stem), "{:?}", a.edit());
}

/// The card with its collection in front, and `stem` in hand.
fn taken(stem: &str) -> (TempDir, App) {
    let d = card();
    let mut a = boot_with(d.path(), collections());
    go_to(&mut a, "collection/Mix");
    take(&mut a, stem);
    (d, a)
}

fn labels(a: &App) -> Vec<String> {
    let (rows, _) = a.tick_list_view().expect("the list is open");
    rows.into_iter().map(|r| r.label).collect()
}

fn write(a: &mut App, text: &str) {
    for ch in text.chars() {
        let rows = a.keyboard().unwrap().rows().len();
        let found = (0..rows).any(|_| {
            let kb = a.keyboard().unwrap();
            let col = kb.rows()[kb.row()].iter().position(|cap| kb.label(*cap) == ch.to_string());
            let Some(col) = col else {
                press(a, Btn::Down);
                return false;
            };
            while a.keyboard().unwrap().col() != col {
                press(a, Btn::Right);
            }
            press(a, Btn::A);
            true
        });
        assert!(found, "no key {ch}");
    }
}

/// START on the collection of this row.
fn options(a: &mut App, row: usize) {
    common::hold(a, Btn::Y, FAVORITE_HOLD_MS);
    (0..row).for_each(|_| press(a, Btn::Down));
    press(a, Btn::Start);
    assert_eq!(labels(a), ["Rename", "Delete", "Collection Cover"]);
}

fn rename(a: &mut App, row: usize, more: &str) {
    options(a, row);
    press(a, Btn::A);
    write(a, more);
    press(a, Btn::Start);
}

fn copies(root: &Path) -> Vec<String> {
    let days = std::fs::read_dir(root.join("Backups/collections")).into_iter().flatten().flatten();
    let files = days.flat_map(|day| std::fs::read_dir(day.path().join("Collections")).into_iter().flatten().flatten());
    files.map(|f| std::fs::read_to_string(f.path()).unwrap()).collect()
}

// The game in hand.

#[test]
fn a_game_taken_moves_is_put_down_and_stays_there() {
    let (d, mut a) = taken("Alpha");
    press(&mut a, Btn::Right);
    press(&mut a, Btn::Right);
    assert_eq!((a.shelf_stems(), a.selected_stem()), (vec!["Bravo", "Charlie", "Alpha", "Delta"], Some("Alpha")));
    assert_eq!(text(d.path(), "Mix"), MIX, "written before A");
    press(&mut a, Btn::A);
    assert!(a.edit().is_none() && matches!(a.phase(), Phase::Shelf));
    assert_eq!(text(d.path(), "Mix"), "gba/Bravo\ngba/Charlie\ngba/Alpha\ngba/Delta\n");
    assert_eq!(a.selected_stem(), Some("Alpha"));
    take(&mut a, "Delta");
    press(&mut a, Btn::Left);
    press(&mut a, Btn::A);
    let order = ["Bravo", "Charlie", "Delta", "Alpha"];
    assert_eq!((a.shelf_stems(), a.selected_stem()), (order.to_vec(), Some("Delta")));
    drop(a);
    let mut a = boot_with(d.path(), collections());
    go_to(&mut a, "collection/Mix");
    assert_eq!(a.shelf_stems(), order, "the same at the next start");
}

#[test]
fn b_puts_everything_back_and_writes_nothing() {
    let (d, mut a) = taken("Charlie");
    press(&mut a, Btn::Left);
    press(&mut a, Btn::Left);
    assert_eq!(a.shelf_stems(), ["Charlie", "Alpha", "Bravo", "Delta"]);
    press(&mut a, Btn::B);
    assert!(a.edit().is_none());
    assert_eq!((a.shelf_stems(), a.selected_stem()), (vec!["Alpha", "Bravo", "Charlie", "Delta"], Some("Charlie")));
    assert_eq!(text(d.path(), "Mix"), MIX);
}

#[test]
fn the_ends_of_the_shelf_stop_it() {
    let (d, mut a) = taken("Alpha");
    press(&mut a, Btn::Left);
    assert_eq!(a.shelf_stems(), ["Alpha", "Bravo", "Charlie", "Delta"]);
    (0..9).for_each(|_| press(&mut a, Btn::Right));
    assert_eq!(a.shelf_stems(), ["Bravo", "Charlie", "Delta", "Alpha"]);
    press(&mut a, Btn::A);
    assert_eq!(text(d.path(), "Mix"), "gba/Bravo\ngba/Charlie\ngba/Delta\ngba/Alpha\n");
}

#[test]
fn a_direction_held_goes_on_and_stops_when_it_is_let_go() {
    let (_d, mut a) = taken("Alpha");
    a.apply(Action::GbaDown(Btn::Right));
    (0..60).for_each(|_| a.update(1.0 / 60.0));
    assert_eq!(a.shelf_stems(), ["Bravo", "Charlie", "Delta", "Alpha"]);
    a.apply(Action::GbaUp(Btn::Right));
    a.apply(Action::GbaDown(Btn::Left));
    a.apply(Action::GbaUp(Btn::Left));
    (0..60).for_each(|_| a.update(1.0 / 60.0));
    assert_eq!(a.shelf_stems(), ["Bravo", "Charlie", "Alpha", "Delta"]);
}

#[test]
fn the_other_buttons_do_nothing_meanwhile() {
    let (d, mut a) = taken("Bravo");
    for btn in [Btn::Up, Btn::Down, Btn::X, Btn::Y, Btn::L1, Btn::R1, Btn::L2, Btn::R2, Btn::Start, Btn::Select, Btn::Menu] {
        common::through(&mut a, btn);
        assert!(matches!(a.edit(), Some(Edit::Moving { .. })), "{btn:?}");
        assert_eq!((a.shelf_key().as_str(), a.selected_stem()), ("collection/Mix", Some("Bravo")), "{btn:?}");
    }
    assert!(!a.is_favorite(Platform::Gba, "Bravo"));
    assert_eq!(text(d.path(), "Mix"), MIX);
}

/// The line of a hidden game keeps its place among the others.
#[test]
fn a_hidden_game_and_a_strange_line_stay_where_they_are() {
    let d = card();
    put(d.path(), "Collections/Mix.txt", "gba/Alpha\n# mine\ngba/Bravo\ngba/Charlie\ngba/Delta\n");
    put(d.path(), "Config/visibility.txt", "game=gba/Bravo\n");
    let mut a = boot_with(d.path(), collections());
    go_to(&mut a, "collection/Mix");
    take(&mut a, "Delta");
    press(&mut a, Btn::Left);
    press(&mut a, Btn::A);
    assert_eq!(text(d.path(), "Mix"), "gba/Alpha\n# mine\ngba/Bravo\ngba/Delta\ngba/Charlie\n");
    assert_eq!(a.shelf_stems(), ["Alpha", "Delta", "Charlie"]);
}

/// A folder where the file is: it neither reads nor is written.
#[test]
fn a_card_that_refuses_puts_the_game_back_and_says_so() {
    let (d, mut a) = taken("Alpha");
    let path = d.path().join("Collections/Mix.txt");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    press(&mut a, Btn::Right);
    press(&mut a, Btn::A);
    assert_eq!(a.toast(), Some(Toast::CardUnwritable));
    assert!(a.edit().is_none());
    assert_eq!((a.shelf_stems(), a.selected_stem()), (vec!["Alpha", "Bravo", "Charlie", "Delta"], Some("Alpha")));
}

/// Elsewhere Select held still checks games, and a lone game has nowhere to go.
#[test]
fn only_a_collection_with_two_games_has_an_order() {
    let d = card();
    put(d.path(), "Collections/One.txt", "gba/Alpha\n");
    put(d.path(), "Config/series.txt", "Finished Games\n");
    let finished = vec![game("Alpha"), game("Bravo")];
    let mut a = boot_with(d.path(), SlotState { finished, ..collections() });
    for key in ["collection/One", "auto/finished"] {
        go_to(&mut a, key);
        common::hold(&mut a, Btn::Select, SELECT_HOLD_MS);
        assert!(a.edit().is_none(), "{key}");
    }
    go_to(&mut a, "favorites");
    common::hold(&mut a, Btn::Select, SELECT_HOLD_MS);
    assert!(matches!(a.edit(), Some(Edit::Selecting { .. })));
}

#[test]
fn a_child_takes_nothing() {
    let d = card();
    let state = SlotState { kid_mode: KidMode::OneShelf, kid_shelf: "collection/Mix".into(), ..SlotState::default() };
    let mut a = boot_with(d.path(), state);
    assert_eq!(a.shelf_key(), "collection/Mix");
    common::hold(&mut a, Btn::Select, SELECT_HOLD_MS);
    assert!(a.edit().is_none());
}

// START on a collection.

#[test]
fn start_opens_only_on_a_collection_and_b_goes_back_to_it() {
    let d = card();
    put(d.path(), "Collections/Solo.txt", "gba/Alpha\n");
    let mut a = boot_with(d.path(), collections());
    options(&mut a, 1);
    assert_eq!(a.series_header_view().map(|(name, _)| name).as_deref(), Some("Solo"), "the page says whose it is");
    press(&mut a, Btn::B);
    assert_eq!((labels(&a), a.tick_list_view().unwrap().1), (vec!["Mix".into(), "Solo".into(), "New Collection".into()], 1));
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Start);
    assert_eq!(labels(&a).len(), 3, "nothing to do to the row that makes one");
    press(&mut a, Btn::Up);
    press(&mut a, Btn::Start);
    a.apply(Action::QuickMenu);
    assert!(a.tick_list_view().is_none() && matches!(a.phase(), Phase::Shelf));
}

#[test]
fn a_new_name_takes_the_shelf_and_all_that_was_kept_under_the_old_one() {
    let d = card();
    put(d.path(), "Config/visibility.txt", "shelf=collection/Other\n");
    put(d.path(), "Collections/Other.txt", "gba/Alpha\n");
    let mut a = boot_with(d.path(), SlotState { kid_shelf: "collection/Mix".into(), ..collections() });
    go_to(&mut a, "collection/Mix");
    select(&mut a, "Charlie");
    options(&mut a, 0);
    press(&mut a, Btn::A);
    let kb = a.keyboard().expect("the keyboard");
    assert_eq!((kb.text().as_str(), kb.subtitle()), ("Mix", Some("START renames the collection")));
    write(&mut a, "te");
    press(&mut a, Btn::Start);
    assert!(a.keyboard().is_none());
    assert_eq!((labels(&a), a.tick_list_view().unwrap().1), (vec!["Mixte".into(), "Other".into(), "New Collection".into()], 0));
    press(&mut a, Btn::B);
    assert_eq!((a.shelf_key().as_str(), a.selected_stem()), ("collection/Mixte", Some("Charlie")), "still in front");
    assert_eq!((text(d.path(), "Mixte"), d.path().join("Collections/Mix.txt").exists()), (MIX.into(), false));
    a.flush_state();
    let kept = read_slot_state(d.path());
    assert_eq!(kept.kid_shelf, "collection/Mixte");
    assert_eq!((kept.shelf.as_deref(), kept.collection.as_deref()), (Some("collection/Mixte"), Some("collection/Mixte")));
    rename(&mut a, 1, "s");
    press(&mut a, Btn::B);
    let hidden = Visibility::load(d.path());
    assert!(hidden.shelf_hidden("collection/Others") && !hidden.shelf_hidden("collection/Other"));
    assert_eq!(a.shelf_key(), "collection/Mixte");
}

#[test]
fn a_name_that_cannot_be_leaves_the_old_one() {
    let d = card();
    put(d.path(), "Collections/Mixte.txt", "gba/Alpha\n");
    let mut a = boot_with(d.path(), collections());
    rename(&mut a, 0, "te");
    assert_eq!(a.keyboard().and_then(|kb| kb.subtitle()), Some("Name already taken"));
    write(&mut a, "s");
    assert_eq!(a.keyboard().and_then(|kb| kb.subtitle()), Some("START renames the collection"));
    press(&mut a, Btn::Start);
    assert_eq!(labels(&a), ["Mixte", "Mixtes", "New Collection"]);
    // The same name is no other's.
    options_again(&mut a, 1);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Start);
    assert!(a.keyboard().is_none());
    assert_eq!(text(d.path(), "Mixtes"), MIX);
}

/// START on this row of the list already open.
fn options_again(a: &mut App, row: usize) {
    while a.tick_list_view().unwrap().1 != row {
        press(a, Btn::Down);
    }
    press(a, Btn::Start);
}

#[test]
fn a_full_card_of_collections_can_still_be_renamed() {
    let d = card();
    for i in 1..COLLECTIONS_MAX {
        put(d.path(), &format!("Collections/n{i:02}.txt"), "gba/Alpha\n");
    }
    let mut a = boot_with(d.path(), collections());
    rename(&mut a, 0, "te");
    assert!(a.keyboard().is_none() && labels(&a).contains(&"Mixte".to_string()));
}

#[test]
fn delete_asks_and_b_keeps_it() {
    let d = card();
    let mut a = boot_with(d.path(), collections());
    options(&mut a, 0);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    assert!(a.asks_to_delete_collection());
    for btn in [Btn::A, Btn::Start, Btn::Up, Btn::Left] {
        press(&mut a, btn);
        assert!(a.asks_to_delete_collection(), "{btn:?}");
    }
    press(&mut a, Btn::B);
    assert!(!a.asks_to_delete_collection());
    assert_eq!(labels(&a), ["Rename", "Delete", "Collection Cover"]);
    assert_eq!((text(d.path(), "Mix"), copies(d.path())), (MIX.into(), vec![]));
}

fn delete(a: &mut App, row: usize) {
    options(a, row);
    press(a, Btn::Down);
    press(a, Btn::A);
    press(a, Btn::X);
}

#[test]
fn deleted_its_games_stay_and_a_copy_is_kept() {
    let d = card();
    put(d.path(), "Config/visibility.txt", "shelf=collection/Mix\nshelf=nes\n");
    let mut a = boot_with(d.path(), SlotState { kid_shelf: "collection/Mix".into(), ..collections() });
    delete(&mut a, 0);
    assert_eq!(labels(&a), ["New Collection"]);
    assert!(!d.path().join("Collections/Mix.txt").exists());
    assert_eq!(copies(d.path()), [MIX]);
    for stem in ["Alpha", "Bravo", "Charlie", "Delta"] {
        assert!(d.path().join(format!("Games/GBA/{stem}.gba")).is_file(), "{stem}");
    }
    let hidden = Visibility::load(d.path());
    assert!(!hidden.shelf_hidden("collection/Mix") && hidden.shelf_hidden("nes"));
    a.flush_state();
    assert_eq!(read_slot_state(d.path()).kid_shelf, KID_SHELF_ALL);
}

/// Its shelf in front goes with it, and nothing remembers it.
#[test]
fn deleted_from_its_own_shelf_another_one_comes() {
    let d = card();
    let mut a = boot_with(d.path(), collections());
    go_to(&mut a, "collection/Mix");
    delete(&mut a, 0);
    press(&mut a, Btn::B);
    assert!(matches!(a.phase(), Phase::Shelf));
    assert_eq!(a.shelf_key(), "favorites");
    a.flush_state();
    let kept = read_slot_state(d.path());
    assert_eq!((kept.shelf.as_deref(), kept.collection), (Some("favorites"), None));
}

#[test]
fn with_no_copy_nothing_is_deleted() {
    let d = card();
    put(d.path(), "Backups", "a file where the folder should be");
    let mut a = boot_with(d.path(), collections());
    delete(&mut a, 0);
    assert_eq!((text(d.path(), "Mix"), a.toast()), (MIX.into(), Some(Toast::CardUnwritable)));
    assert!(!a.asks_to_delete_collection());
    assert_eq!(labels(&a), ["Mix", "New Collection"]);
}
