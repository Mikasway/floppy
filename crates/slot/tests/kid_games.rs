//! The games a parent picks one by one for the child: Kid Games in Kid Shelf, and its list.

mod common;

use std::path::Path;

use common::{app_booting_at, tmp_root_with_carts, write_gb_cart, StubSnapshot, CLOCK_IS_SET};
use slot::app::{App, Phase};
use slot::empty_shelf::EmptyShelf;
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, KidMode, SlotState, KID_SHELF_PICKED};
use slot_ui::QuickRow;
use tempfile::TempDir;

const LIST: &str = "Collections/Kid Games.txt";

fn card(list: Option<&[u8]>) -> TempDir {
    let d = tmp_root_with_carts(&["Emerald", "Fusion", "Metroid (Europe)", "Metroid (USA)"]);
    write_gb_cart(&d, "Emerald", "EMERALD");
    if let Some(list) = list {
        std::fs::create_dir_all(d.path().join("Collections")).unwrap();
        std::fs::write(d.path().join(LIST), list).unwrap();
    }
    d
}

fn boot(root: &Path, shelf: &str, cart: Option<&str>) -> App {
    let state = SlotState {
        clock_set: true,
        language_picked: true,
        kid_mode: KidMode::OneShelf,
        kid_shelf: shelf.into(),
        cart: cart.map(str::to_string),
        ..SlotState::default()
    };
    write_slot_state(root, &state).unwrap();
    let (mut a, _clock) = app_booting_at(root, CLOCK_IS_SET);
    a.set_snapshot(StubSnapshot::boxed());
    a
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn go(a: &mut App, row: QuickRow) {
    common::reach(a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
}

fn rows(a: &App) -> Vec<(String, bool)> {
    let (rows, _) = a.tick_list_view().expect("the list is open");
    rows.into_iter().map(|r| (r.label, r.on.unwrap())).collect()
}

fn list(d: &TempDir) -> String {
    std::fs::read_to_string(d.path().join(LIST)).unwrap()
}

#[test]
fn a_parent_picks_the_games_one_by_one_and_the_child_has_these_only() {
    let d = card(None);
    write_slot_state(d.path(), &SlotState { clock_set: true, language_picked: true, ..SlotState::default() }).unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.apply(Action::QuickMenu);
    go(&mut a, QuickRow::General);
    press(&mut a, Btn::A);
    go(&mut a, QuickRow::KidMode);
    press(&mut a, Btn::Right);
    press(&mut a, Btn::A);
    assert!(a.hidden_rows().contains(&QuickRow::KidGames), "All Games has nothing to choose");
    go(&mut a, QuickRow::KidShelf);
    press(&mut a, Btn::Right);
    assert_eq!(read_slot_state(d.path()).kid_shelf, KID_SHELF_PICKED);
    assert_eq!(a.kid_shelf_text(), "Kid Games");
    assert!(!d.path().join(LIST).exists(), "nothing is made before a game is picked");

    go(&mut a, QuickRow::KidGames);
    press(&mut a, Btn::A);
    let names = ["Emerald (GB)", "Emerald (GBA)", "Fusion (GBA)", "Metroid (Europe) (GBA)", "Metroid (USA) (GBA)"];
    assert_eq!(rows(&a), names.map(|n| (n.to_string(), false)));
    press(&mut a, Btn::A);
    press(&mut a, Btn::Right);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Up);
    press(&mut a, Btn::A);
    assert_eq!(list(&d), "gb/Emerald\ngba/Fusion\ngba/Emerald\n");
    press(&mut a, Btn::A);
    assert_eq!(list(&d), "gb/Emerald\ngba/Fusion\n");
    assert_eq!(rows(&a).iter().map(|r| r.1).collect::<Vec<_>>(), [true, false, true, false, false]);

    // Back in the menu, then out of it: the lock closes on these two.
    press(&mut a, Btn::B);
    assert!(a.tick_list_view().is_none());
    assert_eq!(a.quick_menu(), Some(QuickRow::KidGames));
    a.apply(Action::QuickMenu);
    while a.quick_menu().is_some() {
        press(&mut a, Btn::B);
    }
    a.update(1.0);
    assert!(a.kid_locked());
    assert_eq!(a.shelf_stems(), ["Emerald", "Fusion"]);
    assert_eq!(a.selected_cart().unwrap().platform, slot_store::Platform::Gb);

    // And after a restart.
    a.flush_state();
    let (a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert!(a.kid_locked());
    assert_eq!(a.shelf_stems(), ["Emerald", "Fusion"]);
}

#[test]
fn left_and_right_go_from_letter_to_letter() {
    let d = card(None);
    let mut a = boot(d.path(), KID_SHELF_PICKED, None);
    a.unlock_kid_mode();
    a.apply(Action::QuickMenu);
    go(&mut a, QuickRow::General);
    press(&mut a, Btn::A);
    go(&mut a, QuickRow::KidGames);
    press(&mut a, Btn::A);
    let mut at = |btn| {
        press(&mut a, btn);
        a.tick_list_view().unwrap().1
    };
    let went = [Btn::Right, Btn::Right, Btn::Right, Btn::Left, Btn::Left, Btn::Left, Btn::Up, Btn::Down, Btn::R1, Btn::L1];
    assert_eq!(went.map(&mut at), [2, 3, 4, 2, 0, 0, 4, 0, 4, 0]);
}

/// No list, an empty one, one that names no game of the card, or that does not read: nothing opens.
#[test]
fn a_list_with_no_game_opens_nothing() {
    for list in [None, Some(&b""[..]), Some(b"gba/Gone\n"), Some(b"\xff\xfeg\0b\0a\0/\0F\0")] {
        let d = card(list);
        let mut a = boot(d.path(), KID_SHELF_PICKED, Some("Emerald"));
        assert!(matches!(a.phase(), Phase::Shelf), "{list:?}: {:?}", a.phase());
        assert_eq!(a.empty_shelf(), Some(EmptyShelf::NoKidGames), "{list:?}");
        for btn in [Btn::L1, Btn::R1, Btn::L2, Btn::R2, Btn::A, Btn::Menu, Btn::Y] {
            common::through(&mut a, btn);
            assert_eq!(a.shelf_stems(), [""; 0], "{list:?}, {btn:?}");
        }
        a.unlock_kid_mode();
        assert!(!a.shelf_stems().is_empty(), "{list:?}: the parent has the wall back");
    }
}

#[test]
fn a_game_off_the_list_does_not_resume() {
    for (cart, plays) in [("Fusion", true), ("Emerald", false)] {
        let d = card(Some(b"gba/Fusion\n"));
        let a = boot(d.path(), KID_SHELF_PICKED, Some(cart));
        assert_eq!(!matches!(a.phase(), Phase::Shelf), plays, "{cart}: {:?}", a.phase());
        assert_eq!(a.shelf_stems(), ["Fusion"]);
    }
}

/// A card that had this collection as its shelf before the list was there keeps it.
#[test]
fn a_collection_of_that_name_stays_the_shelf_it_was() {
    let d = card(Some(b"gba/Fusion\n"));
    let a = boot(d.path(), "collection/Kid Games", None);
    assert_eq!(a.shelf_stems(), ["Fusion"]);
    assert!(a.kid_shelf_choices().contains(&"collection/Kid Games".to_string()));
    let a = boot(d.path(), "all", None);
    assert_eq!(a.kid_shelf_choices()[..2], ["all", KID_SHELF_PICKED]);
    assert!(!a.kid_shelf_choices().contains(&"collection/Kid Games".to_string()), "it would be there twice");
}

/// A file the parent named in small letters is the same list.
#[test]
fn the_list_is_found_whatever_its_capitals() {
    let d = card(None);
    std::fs::create_dir_all(d.path().join("Collections")).unwrap();
    std::fs::write(d.path().join("Collections/kid games.txt"), "gba/Fusion\n").unwrap();
    assert_eq!(boot(d.path(), KID_SHELF_PICKED, None).shelf_stems(), ["Fusion"]);
}

fn settings(d: &TempDir) -> App {
    let mut a = boot(d.path(), "all", None);
    a.unlock_kid_mode();
    a.update(1.0);
    a.apply(Action::QuickMenu);
    go(&mut a, QuickRow::General);
    press(&mut a, Btn::A);
    go(&mut a, QuickRow::KidShelf);
    a
}

/// Empty, the list is a choice like the others: right goes past it.
#[test]
fn right_goes_through_every_shelf_with_the_list_empty() {
    let d = card(None);
    let mut a = settings(&d);
    let choices = a.kid_shelf_choices();
    assert!(choices.len() > 3, "{choices:?}");
    for want in choices.iter().skip(1).chain([&choices[0]]) {
        press(&mut a, Btn::Right);
        assert_eq!(read_slot_state(d.path()).kid_shelf, *want);
    }
}

/// The list cannot be made, and the card is well: it is said, with no alarm for the card.
#[test]
fn a_list_that_cannot_be_made_is_no_fault_of_the_card() {
    for full in [true, false] {
        let d = card(if full { None } else { Some(b"\xff\xfeg\0b\0a\0/\0F\0") });
        std::fs::create_dir_all(d.path().join("Collections")).unwrap();
        for i in 0..if full { slot_store::COLLECTIONS_MAX } else { 0 } {
            std::fs::write(d.path().join(format!("Collections/C{i}.txt")), "gba/Fusion\n").unwrap();
        }
        let mut a = settings(&d);
        press(&mut a, Btn::Right);
        go(&mut a, QuickRow::KidGames);
        press(&mut a, Btn::A);
        press(&mut a, Btn::A);
        assert!(rows(&a).iter().all(|r| !r.1), "nothing was picked");
        let said = if full { "64 collections at most" } else { "Collection not saved" };
        assert_eq!(a.collection_said().map(|(_, text)| text), Some(said));
        assert_ne!(a.toast(), Some(slot_ui::Toast::CardUnwritable));
    }
}
