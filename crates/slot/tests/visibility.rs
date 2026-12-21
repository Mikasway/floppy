//! Visibility (Select held, then Select): hide and show games, hide and show shelves. These
//! pin how it behaves, whatever else the shelf editing does.

mod common;

use std::path::Path;

use common::{tmp_root_with_carts, write_gb_cart};
use slot::app::App;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Platform, Recent, SlotState, Visibility};
use tempfile::TempDir;

fn game(platform: Platform, stem: &str) -> Recent {
    Recent {
        platform,
        stem: stem.into(),
    }
}

fn card() -> TempDir {
    let d = tmp_root_with_carts(&["Apotris", "Drill Dozer"]);
    write_gb_cart(&d, "Catrap", "CATRAP");
    d
}

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(
        root,
        &SlotState {
            clock_set: true,
            ..state
        },
    )
    .expect("write slot.state");
    App::boot(root)
}

fn press(a: &mut App, btn: Btn) {
    common::through(a, btn);
}

fn go_to(a: &mut App, shelf: &str) {
    for _ in 0..12 {
        if a.shelf_platform_name() == Some(shelf) {
            return;
        }
        press(a, Btn::R1);
    }
    panic!("never reached the {shelf} shelf");
}

fn open_visibility(a: &mut App) {
    common::hold(a, Btn::Select, 800);
    press(a, Btn::Select);
}

fn said(a: &App) -> Option<String> {
    a.collection_said().map(|(_, text)| text.to_string())
}

fn favorites(list: &[(Platform, &str)]) -> SlotState {
    SlotState {
        favorites: list.iter().map(|(p, s)| game(*p, s)).collect(),
        ..SlotState::default()
    }
}

#[test]
fn select_held_then_select_opens_visibility_and_says_so() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    common::hold(&mut a, Btn::Select, 800);
    assert!(a.edit().is_some());
    assert_eq!(a.picked_count(), Some(1), "the cart in front starts checked");
    press(&mut a, Btn::Select);
    assert_eq!(said(&a).as_deref(), Some("Visibility"));
    assert!(a.edit().is_some());
}

#[test]
fn x_hides_the_checked_games_everywhere_and_writes_the_file() {
    let d = card();
    let mut a = boot_with(
        d.path(),
        favorites(&[(Platform::Gba, "Apotris"), (Platform::Gb, "Catrap")]),
    );
    go_to(&mut a, "Game Boy Advance");
    assert_eq!(a.selected_stem(), Some("Apotris"));
    open_visibility(&mut a);
    press(&mut a, Btn::X);
    assert_eq!(said(&a).as_deref(), Some("Games hidden"));
    assert_eq!(a.picked_count(), Some(0), "the checks are cleared once hidden");
    assert!(Visibility::load(d.path()).game_hidden(Platform::Gba, "Apotris"));
    // Still on the shelf while Visibility is open.
    assert_eq!(a.shelf_stems(), ["Apotris", "Drill Dozer"]);
    press(&mut a, Btn::B);
    assert!(a.edit().is_none());
    assert_eq!(a.shelf_stems(), ["Drill Dozer"]);
    go_to(&mut a, "Favorites");
    assert_eq!(a.shelf_stems(), ["Catrap"]);
    assert_eq!(slot_store::scan(d.path()).unwrap().len(), 3, "no ROM removed");
}

#[test]
fn a_hidden_game_comes_back_in_visibility_and_y_shows_it_after_a_reboot() {
    let d = card();
    let mut hidden = Visibility::default();
    hidden.set_game(&game(Platform::Gba, "Apotris"), true);
    hidden.save(d.path()).unwrap();

    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    assert_eq!(a.shelf_stems(), ["Drill Dozer"]);
    open_visibility(&mut a);
    assert_eq!(a.shelf_stems(), ["Apotris", "Drill Dozer"]);
    press(&mut a, Btn::A); // Unchecks Drill Dozer.
    press(&mut a, Btn::Left);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Y);
    assert_eq!(said(&a).as_deref(), Some("Games shown"));
    press(&mut a, Btn::B);
    assert_eq!(a.shelf_stems(), ["Apotris", "Drill Dozer"]);
    assert!(!Visibility::load(d.path()).game_hidden(Platform::Gba, "Apotris"));
}

#[test]
fn start_hides_a_system_shelf_and_start_again_shows_it() {
    let d = card();
    let mut a = boot_with(d.path(), favorites(&[(Platform::Gba, "Drill Dozer")]));
    go_to(&mut a, "Game Boy Advance");
    open_visibility(&mut a);
    press(&mut a, Btn::Start);
    assert_eq!(said(&a).as_deref(), Some("Shelf hidden"));
    assert!(Visibility::load(d.path()).shelf_hidden("gba"));
    press(&mut a, Btn::B);
    assert_ne!(a.shelf_platform_name(), Some("Game Boy Advance"));
    for _ in 0..12 {
        press(&mut a, Btn::R1);
        assert_ne!(a.shelf_platform_name(), Some("Game Boy Advance"));
    }

    open_visibility(&mut a);
    go_to(&mut a, "Game Boy Advance");
    press(&mut a, Btn::Start);
    assert_eq!(said(&a).as_deref(), Some("Shelf shown"));
    press(&mut a, Btn::B);
    assert_eq!(a.shelf_platform_name(), Some("Game Boy Advance"));
    assert!(!Visibility::load(d.path()).shelf_hidden("gba"));
}

#[test]
fn start_on_favorites_hides_nothing() {
    let d = card();
    let mut a = boot_with(d.path(), favorites(&[(Platform::Gba, "Drill Dozer")]));
    go_to(&mut a, "Favorites");
    open_visibility(&mut a);
    press(&mut a, Btn::Start);
    assert_eq!(said(&a).as_deref(), Some("Visibility"));
    press(&mut a, Btn::B);
    assert_eq!(a.shelf_platform_name(), Some("Favorites"));
    assert!(!Visibility::load(d.path()).has_hidden_shelves());
}

#[test]
fn select_ends_visibility_like_b() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    open_visibility(&mut a);
    press(&mut a, Btn::Select);
    assert!(a.edit().is_none());
    assert_eq!(a.shelf_platform_name(), Some("Game Boy Advance"));
}

#[test]
fn ending_on_a_shelf_just_hidden_lands_elsewhere() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy");
    open_visibility(&mut a);
    press(&mut a, Btn::Start);
    press(&mut a, Btn::Select);
    assert!(a.edit().is_none());
    assert_ne!(a.shelf_platform_name(), Some("Game Boy"));
    assert_ne!(a.shelf_key(), "gb");
}

#[test]
fn an_entirely_hidden_library_can_be_recovered() {
    let d = card();
    let mut hidden = Visibility::default();
    for cart in slot_store::scan(d.path()).unwrap() {
        hidden.set_game(&game(cart.platform, &cart.stem), true);
    }
    hidden.save(d.path()).unwrap();

    let mut a = boot_with(d.path(), SlotState::default());
    assert_eq!(a.carts().count(), 0);
    open_visibility(&mut a);
    assert_eq!(a.carts().count(), 3);
    assert!(a.selected_stem().is_some());
    press(&mut a, Btn::A);
    press(&mut a, Btn::Y);
    press(&mut a, Btn::B);
    assert_eq!(a.carts().count(), 1);
}

#[test]
fn x_and_y_without_visibility_write_no_visibility() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    common::hold(&mut a, Btn::Select, 800);
    a.apply(Action::ForgetRecent);
    a.apply(Action::Favorite);
    press(&mut a, Btn::B);
    assert!(!d.path().join("Config/visibility.txt").exists());
    assert_eq!(a.shelf_stems(), ["Apotris", "Drill Dozer"]);
}
