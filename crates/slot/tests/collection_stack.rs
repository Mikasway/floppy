//! The stack of Favorites and the automatic collections: L2 / R2 leaf through it, Show Only
//! Collections flattens it into the row. Hand-made collections (`Collections/*.txt`) are no
//! longer read: their files stay on the card as they are.

mod common;

use std::path::Path;

use common::{tmp_root_with_carts, write_gb_cart};
use slot::app::App;
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, Platform, Recent, ShelfMode, SlotState};
use slot_ui::{QuickRow, QuickValue};
use tempfile::TempDir;

const AOS: &str = "Castlevania - Aria of Sorrow (Europe) (En,Fr,De)";
const HOD: &str = "Castlevania - Harmony of Dissonance (Europe)";
const GS: &str = "Golden Sun (France)";
const GS2: &str = "Golden Sun - L'Age Perdu (France)";

fn gba(stem: &str) -> Recent {
    Recent {
        platform: Platform::Gba,
        stem: stem.into(),
    }
}

fn bare_card() -> TempDir {
    let d = tmp_root_with_carts(&[AOS, HOD, GS, GS2, "Apotris"]);
    write_gb_cart(&d, "Catrap", "CATRAP");
    d
}

/// Castlevania and Golden Sun ticked.
fn card() -> TempDir {
    let d = bare_card();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(d.path().join("Config/series.txt"), "Castlevania\nGolden Sun\n").unwrap();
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

fn one_favorite() -> SlotState {
    SlotState {
        favorites: vec![gba("Apotris")],
        ..SlotState::default()
    }
}

fn collections_mode(state: SlotState) -> SlotState {
    SlotState {
        shelf_mode: ShelfMode::Collections,
        ..state
    }
}

fn press(a: &mut App, btn: Btn) {
    common::through(a, btn);
}

fn name(a: &App) -> Option<String> {
    a.shelf_platform_name().map(str::to_string)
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

fn row(a: &mut App) -> Vec<String> {
    let mut seen = Vec::new();
    for _ in 0..8 {
        press(a, Btn::R1);
        seen.extend(name(a));
    }
    seen
}

fn open_shelf_mode(a: &mut App) {
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::General.position(&[]) {
        press(a, Btn::Down);
    }
    press(a, Btn::A);
    for _ in 0..QuickRow::ShelfMode.position(&a.hidden_rows()) {
        press(a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::ShelfMode));
}

fn flip_shelf_mode(a: &mut App) {
    open_shelf_mode(a);
    press(a, Btn::Right);
    for _ in 0..3 {
        press(a, Btn::B);
    }
}

#[test]
fn r2_on_favorites_shows_the_next_collection_and_wraps() {
    let d = card();
    let mut a = boot_with(d.path(), one_favorite());
    go_to(&mut a, "Favorites");
    press(&mut a, Btn::R2);
    assert_eq!(a.shelf_platform_name(), Some("Castlevania"));
    press(&mut a, Btn::R2);
    assert_eq!(a.shelf_platform_name(), Some("Golden Sun"));
    press(&mut a, Btn::R2);
    assert_eq!(a.shelf_platform_name(), Some("Favorites"));
    press(&mut a, Btn::L2);
    assert_eq!(a.shelf_platform_name(), Some("Golden Sun"));
}

#[test]
fn l2_and_r2_do_nothing_off_the_stack() {
    let d = card();
    let mut a = boot_with(d.path(), one_favorite());
    go_to(&mut a, "Game Boy");
    press(&mut a, Btn::R2);
    assert_eq!(a.shelf_platform_name(), Some("Game Boy"));
    press(&mut a, Btn::L2);
    assert_eq!(a.shelf_platform_name(), Some("Game Boy"));
    assert_eq!(a.toast(), None);
}

#[test]
fn collections_never_join_the_l1_r1_row_in_all_mode() {
    let d = card();
    let mut a = boot_with(d.path(), one_favorite());
    let seen = row(&mut a);
    assert!(
        !seen.iter().any(|n| n == "Castlevania" || n == "Golden Sun"),
        "{seen:?}"
    );
    assert!(seen.iter().any(|n| n == "Favorites"), "{seen:?}");
}

#[test]
fn the_stack_remembers_its_collection_across_shelves_and_reboots() {
    let d = card();
    let mut a = boot_with(d.path(), one_favorite());
    go_to(&mut a, "Favorites");
    press(&mut a, Btn::R2);
    assert_eq!(a.shelf_platform_name(), Some("Castlevania"));
    press(&mut a, Btn::R1);
    assert_ne!(a.shelf_platform_name(), Some("Castlevania"));
    press(&mut a, Btn::L1);
    assert_eq!(a.shelf_platform_name(), Some("Castlevania"));
    press(&mut a, Btn::R1);
    a.flush_state();
    drop(a);
    let mut a = App::boot(d.path());
    go_to(&mut a, "Castlevania");
    press(&mut a, Btn::R2);
    assert_eq!(a.shelf_platform_name(), Some("Golden Sun"));
}

#[test]
fn a_reboot_on_a_collection_comes_back_to_it() {
    let d = card();
    let mut a = boot_with(d.path(), one_favorite());
    go_to(&mut a, "Favorites");
    press(&mut a, Btn::R2);
    a.flush_state();
    drop(a);
    let a = App::boot(d.path());
    assert_eq!(a.shelf_platform_name(), Some("Castlevania"));
}

#[test]
fn with_no_favorites_the_first_collection_takes_their_place() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    let seen = row(&mut a);
    assert!(seen.iter().any(|n| n == "Castlevania"), "{seen:?}");
    assert!(
        !seen.iter().any(|n| n == "Favorites" || n == "Golden Sun"),
        "{seen:?}"
    );
    go_to(&mut a, "Castlevania");
    press(&mut a, Btn::R2);
    assert_eq!(a.shelf_platform_name(), Some("Golden Sun"));
    press(&mut a, Btn::R2);
    assert_eq!(a.shelf_platform_name(), Some("Castlevania"));
}

#[test]
fn unfavoriting_the_last_game_keeps_the_view_on_the_stack() {
    let d = card();
    let mut a = boot_with(d.path(), one_favorite());
    go_to(&mut a, "Favorites");
    press(&mut a, Btn::Y);
    assert_eq!(a.shelf_platform_name(), Some("Castlevania"));
}

#[test]
fn a_card_without_collections_behaves_as_before() {
    let d = bare_card();
    let mut a = boot_with(d.path(), one_favorite());
    go_to(&mut a, "Favorites");
    press(&mut a, Btn::R2);
    assert_eq!(a.shelf_platform_name(), Some("Favorites"));
    assert_eq!(a.toast(), None);
}

#[test]
fn hand_made_collections_are_neither_shown_nor_touched() {
    let d = card();
    let dir = d.path().join("Collections");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Puzzlers.txt"), "gba/Apotris\ngb/Catrap\ngba/Gone\n").unwrap();
    std::fs::write(dir.join("Finished Games.txt"), format!("gba/{HOD}\n")).unwrap();
    std::fs::write(dir.join("order.txt"), "Finished Games\nZ\n").unwrap();
    let before: Vec<(String, Vec<u8>)> = ["Puzzlers.txt", "Finished Games.txt", "order.txt"]
        .iter()
        .map(|f| (f.to_string(), std::fs::read(dir.join(f)).unwrap()))
        .collect();

    let mut a = boot_with(d.path(), one_favorite());
    go_to(&mut a, "Favorites");
    let mut stack = Vec::new();
    for _ in 0..3 {
        press(&mut a, Btn::R2);
        stack.extend(name(&a));
    }
    assert_eq!(stack, ["Castlevania", "Golden Sun", "Favorites"]);
    // Marks, favorites and holds that once wrote collections.
    go_to(&mut a, "Game Boy");
    common::hold(&mut a, Btn::X, 1200);
    press(&mut a, Btn::A);
    assert_eq!(a.mark_of(Platform::Gb, "Catrap"), slot::status_list::Mark::Finished);
    press(&mut a, Btn::Y);
    assert!(a.is_favorite(Platform::Gb, "Catrap"));
    common::hold(&mut a, Btn::Y, slot_input::FAVORITE_HOLD_MS + 200);
    assert!(a.edit().is_none(), "holding Y opens no screen");
    assert!(!a.is_favorite(Platform::Gb, "Catrap"), "a long Y is a favorite too");
    a.flush_state();
    drop(a);

    for (file, bytes) in before {
        assert_eq!(std::fs::read(dir.join(&file)).unwrap(), bytes, "{file} changed");
    }
    let mut left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["Finished Games.txt", "Puzzlers.txt", "order.txt"]);
}

#[test]
fn collections_mode_flattens_collections_into_the_row() {
    let d = card();
    let mut a = boot_with(d.path(), collections_mode(one_favorite()));
    go_to(&mut a, "Favorites");
    let seen = row(&mut a);
    assert_eq!(seen[..3], ["Castlevania", "Golden Sun", "Favorites"], "{seen:?}");
    assert!(
        !seen
            .iter()
            .any(|n| n == "Game Boy Advance" || n == "Game Boy"),
        "{seen:?}"
    );
}

#[test]
fn l2_r2_do_nothing_in_collections_mode() {
    let d = card();
    let mut a = boot_with(d.path(), collections_mode(one_favorite()));
    go_to(&mut a, "Castlevania");
    press(&mut a, Btn::R2);
    assert_eq!(a.shelf_platform_name(), Some("Castlevania"));
    press(&mut a, Btn::L2);
    assert_eq!(a.shelf_platform_name(), Some("Castlevania"));
}

#[test]
fn collections_mode_hides_an_empty_favorites() {
    let d = card();
    let mut a = boot_with(d.path(), collections_mode(SlotState::default()));
    let seen = row(&mut a);
    assert!(
        seen.iter().all(|n| n == "Castlevania" || n == "Golden Sun"),
        "{seen:?}"
    );
}

#[test]
fn changing_shelf_mode_keeps_the_shelf_when_it_still_exists() {
    let d = card();
    let mut a = boot_with(d.path(), one_favorite());
    go_to(&mut a, "Favorites");
    press(&mut a, Btn::R2);
    assert_eq!(a.shelf_platform_name(), Some("Castlevania"));
    flip_shelf_mode(&mut a);
    assert_eq!(a.shelf_platform_name(), Some("Castlevania"));
    flip_shelf_mode(&mut a);
    go_to(&mut a, "Game Boy");
    flip_shelf_mode(&mut a);
    assert_eq!(a.shelf_platform_name(), Some("Favorites"));
}

#[test]
fn leaving_collections_mode_on_favorites_keeps_the_stack_on_favorites() {
    let d = card();
    let mut a = boot_with(
        d.path(),
        collections_mode(SlotState {
            collection: Some("series/Castlevania".into()),
            ..one_favorite()
        }),
    );
    go_to(&mut a, "Favorites");
    flip_shelf_mode(&mut a);
    assert_eq!(a.shelf_platform_name(), Some("Favorites"));
    press(&mut a, Btn::R1);
    press(&mut a, Btn::L1);
    assert_eq!(a.shelf_platform_name(), Some("Favorites"));
}

#[test]
fn the_shelf_mode_row_reads_and_cycles() {
    let d = card();
    let mut a = boot_with(d.path(), one_favorite());
    open_shelf_mode(&mut a);
    assert_eq!(a.quick_value(QuickRow::ShelfMode), Some(QuickValue::All));
    press(&mut a, Btn::Right);
    assert_eq!(
        a.quick_value(QuickRow::ShelfMode),
        Some(QuickValue::Collections)
    );
    assert_eq!(read_slot_state(d.path()).shelf_mode, ShelfMode::Collections);
    press(&mut a, Btn::Right);
    assert_eq!(a.quick_value(QuickRow::ShelfMode), Some(QuickValue::All));
}

#[test]
fn collections_mode_never_boots_onto_a_hidden_system_shelf() {
    let d = card();
    let a = boot_with(
        d.path(),
        SlotState {
            shelf: Some("gba".into()),
            shelf_cart: Some(gba("Apotris")),
            ..collections_mode(one_favorite())
        },
    );
    assert_eq!(a.shelf_platform_name(), Some("Favorites"));
}

/// Castlevania, Golden Sun and Finished ticked, Golden Sun finished.
fn finished_state(state: SlotState) -> SlotState {
    SlotState {
        finished: vec![gba(GS)],
        ..state
    }
}

fn finished_card() -> TempDir {
    let d = bare_card();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(
        d.path().join("Config/series.txt"),
        "Castlevania\nGolden Sun\nFinished Games\n",
    )
    .unwrap();
    d
}

#[test]
fn the_old_finished_collection_as_last_shelf_comes_back_as_completed() {
    let d = finished_card();
    let a = boot_with(
        d.path(),
        finished_state(SlotState {
            shelf: Some("collection/Finished Games".into()),
            shelf_cart: Some(gba(GS)),
            ..one_favorite()
        }),
    );
    assert_eq!(a.shelf_key(), "auto/finished");
    assert_eq!(a.shelf_platform_name(), Some("Completed"));
}

#[test]
fn the_old_finished_collection_as_kid_shelf_comes_back_as_completed() {
    let d = finished_card();
    let a = boot_with(
        d.path(),
        finished_state(SlotState {
            kid_shelf: "Finished Games".into(),
            ..one_favorite()
        }),
    );
    assert_eq!(a.kid_shelf_text(), "Completed");
}

#[test]
fn the_old_finished_collection_on_the_stack_comes_back_as_completed() {
    let d = finished_card();
    let mut a = boot_with(
        d.path(),
        finished_state(SlotState {
            shelf: Some("gb".into()),
            collection: Some("collection/Finished Games".into()),
            ..one_favorite()
        }),
    );
    let stack = ["Favorites", "Castlevania", "Golden Sun", "Completed"];
    for _ in 0..12 {
        if a.shelf_platform_name().is_some_and(|n| stack.contains(&n)) {
            break;
        }
        press(&mut a, Btn::R1);
    }
    assert_eq!(a.shelf_platform_name(), Some("Completed"));
}

#[test]
fn b_in_collections_mode_ends_the_edit_on_a_collection() {
    let d = card();
    let mut a = boot_with(d.path(), collections_mode(one_favorite()));
    go_to(&mut a, "Favorites");
    common::hold(&mut a, Btn::Select, 800);
    press(&mut a, Btn::Select);
    assert!(a.edit().is_some());
    go_to(&mut a, "Game Boy");
    press(&mut a, Btn::B);
    assert!(a.edit().is_none());
    assert!(
        a.shelf_platform_name()
            .is_some_and(|n| ["Favorites", "Castlevania", "Golden Sun"].contains(&n)),
        "landed on {:?}",
        a.shelf_platform_name()
    );
}
