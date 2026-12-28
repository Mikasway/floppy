//! A card from before, when slot made shelves of its own (one a series, one a status): it starts
//! on a shelf that is there, nothing on it is written or erased, and a child whose one shelf was
//! one of those sees no other until a parent picks it.

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{App, Phase};
use slot::empty_shelf::EmptyShelf;
use slot_gfx::{Draw, TexId};
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, KidMode, Platform, Recent, ShelfMode, SlotState};
use slot_ui::QuickRow;
use tempfile::TempDir;

/// Every key slot gave one of its shelves, and the two the Finished collection of before had.
const RETIRED: [&str; 8] = [
    "series/Mario",
    "auto/finished",
    "auto/to-try",
    "auto/playing",
    "auto/on-hold",
    "collection/Finished Games",
    "Finished Games",
    "Jeux terminés",
];

const FILES: [(&str, &str); 6] = [
    ("Config/series.txt", "Finished Games\r\nMario\n-To Try\nnot a series\n"),
    ("Config/status.txt", "playing gba/Alpha\ntry gba/Super Mario Advance\n"),
    ("Collections/Finished Games.txt", "gba/Alpha\r\n\ngba/Gone\n"),
    ("Collections/Jeux terminés.txt", "gba/Mario Kart\n"),
    ("Collections/Mario.txt", "cover=Mario.png\ngba/Mario Kart\ngba/Alpha\n"),
    ("Collections/order.txt", "Mario\n"),
];

fn old_card() -> TempDir {
    let d = tmp_root_with_carts(&["Super Mario Advance", "Mario Kart", "Alpha"]);
    for (rel, body) in FILES {
        let path = d.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    d
}

fn game(stem: &str) -> Recent {
    Recent { platform: Platform::Gba, stem: stem.into() }
}

fn boot_with(root: &Path, state: SlotState) -> App {
    let finished = vec![game("Mario Kart")];
    write_slot_state(root, &SlotState { clock_set: true, finished, ..state }).unwrap();
    app_booting_at(root, CLOCK_IS_SET).0
}

fn reboot(root: &Path) -> App {
    app_booting_at(root, CLOCK_IS_SET).0
}

/// The collections and the marks, byte for byte.
fn kept(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut all = BTreeMap::new();
    for entry in std::fs::read_dir(root.join("Collections")).unwrap() {
        let path = entry.unwrap().path();
        all.insert(path.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read(path).unwrap());
    }
    for name in ["series.txt", "status.txt", "finished.txt"] {
        all.insert(name.into(), std::fs::read(root.join("Config").join(name)).unwrap());
    }
    all
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

/// Every shelf the row goes through, then those behind Favorites.
fn walls(a: &mut App) -> Vec<String> {
    let mut seen = Vec::new();
    for _ in 0..8 {
        seen.push(a.shelf_key());
        common::through(a, Btn::R1);
    }
    for _ in 0..8 {
        if a.shelf_key() == "favorites" {
            break;
        }
        common::through(a, Btn::R1);
    }
    assert_eq!(a.shelf_key(), "favorites");
    for _ in 0..8 {
        common::through(a, Btn::R2);
        seen.push(a.shelf_key());
    }
    seen.sort();
    seen.dedup();
    seen
}

#[test]
fn a_card_left_on_a_shelf_that_is_gone_starts_on_one_that_is_there() {
    for mode in [ShelfMode::All, ShelfMode::Collections] {
        for key in RETIRED {
            let d = old_card();
            let state = SlotState {
                shelf: Some(key.into()),
                shelf_cart: Some(game("Alpha")),
                collection: Some(key.into()),
                shelf_mode: mode,
                favorites: vec![game("Alpha")],
                ..SlotState::default()
            };
            let mut a = boot_with(d.path(), state);
            let before = kept(d.path());
            assert!(matches!(a.phase(), Phase::Shelf), "{key}");
            assert!(!a.shelf_stems().is_empty(), "{key} {mode:?}: on {}", a.shelf_key());
            let walls = walls(&mut a);
            assert!(!walls.iter().any(|k| RETIRED.contains(&k.as_str())), "{key} {mode:?}: {walls:?}");
            assert!(walls.contains(&"collection/Mario".to_string()), "{key} {mode:?}: {walls:?}");
            a.flush_state();
            drop(a);
            reboot(d.path()).flush_state();
            assert_eq!(kept(d.path()), before, "{key} {mode:?}");
        }
    }
}

#[test]
fn nothing_of_before_is_written_or_erased_by_a_new_collection_and_a_new_mark() {
    let d = old_card();
    let mut a = boot_with(d.path(), SlotState { shelf: Some("gba".into()), ..SlotState::default() });
    let before = kept(d.path());
    // Hold Y: the list has the hand-made Mario alone, neither of the two Finished files.
    a.apply(Action::FavoriteHold);
    let (rows, _) = a.tick_list_view().expect("the list");
    let names: Vec<_> = rows.into_iter().map(|r| r.label).collect();
    assert_eq!(names, ["Mario", "New Collection"]);
    press(&mut a, Btn::B);
    a.apply(Action::ForgetRecentHold);
    press(&mut a, Btn::A);
    a.flush_state();
    let after = kept(d.path());
    for name in before.keys().filter(|n| !["status.txt", "finished.txt"].contains(&n.as_str())) {
        assert_eq!(after[name], before[name], "{name}");
    }
    assert_eq!(after.len(), before.len());
}

fn child(key: &str) -> SlotState {
    SlotState { kid_mode: KidMode::OneShelf, kid_shelf: key.into(), ..SlotState::default() }
}

/// The child is shut in with nothing to play, and told who can help.
fn is_shut(a: &App, what: &str) {
    assert!(a.kid_locked(), "{what}");
    assert!(matches!(a.phase(), Phase::Shelf), "{what}: {:?}", a.phase());
    assert_eq!(a.shelf_stems(), [""; 0], "{what}");
    assert_eq!(a.empty_shelf(), Some(EmptyShelf::KidShelfGone), "{what}");
    assert_eq!(
        a.empty_shelf_words(),
        Some(&["This shelf is gone", "A parent unlocks Kid Mode", "and picks another shelf"][..]),
        "{what}"
    );
}

#[test]
fn a_child_whose_shelf_is_gone_gets_no_other() {
    use Btn::*;
    for key in RETIRED {
        let d = old_card();
        let mut a = boot_with(d.path(), child(key));
        is_shut(&a, key);
        for btn in [A, B, X, Y, L1, R1, L2, R2, Up, Down, Left, Right, Start, Select] {
            common::through(&mut a, btn);
            a.update(1.0);
            is_shut(&a, &format!("{key}, {btn:?}"));
            common::hold(&mut a, btn, 2000);
            a.update(1.0);
            is_shut(&a, &format!("{key}, {btn:?} held"));
        }
        a.apply(Action::QuickMenu);
        assert_eq!(a.quick_menu(), None, "{key}");
        a.flush_state();
        drop(a);
        is_shut(&reboot(d.path()), &format!("{key}, after a reboot"));
        assert_eq!(read_slot_state(d.path()).kid_shelf, key, "the choice is the parent's to change");
    }
}

/// The game the child was in ends on the empty shelf too, and is not there to start again.
#[test]
fn a_game_resumed_ends_on_the_empty_shelf() {
    for (stem, there) in [("Alpha", true), ("Gone", false)] {
        let d = old_card();
        let mut a = boot_with(d.path(), SlotState { cart: Some(stem.into()), ..child("series/Mario") });
        if there {
            a.set_snapshot(common::StubSnapshot::boxed());
            a.on_core_ready();
        }
        for _ in 0..200 {
            a.update(0.05);
        }
        assert_eq!(matches!(a.phase(), Phase::Playing { .. }), there, "{stem}: {:?}", a.phase());
        if there {
            // MENU, for a child, takes the game out.
            a.apply(Action::QuickMenu);
            for _ in 0..200 {
                a.update(0.05);
            }
        }
        is_shut(&a, stem);
    }
}

#[test]
fn a_parent_unlocks_from_the_empty_shelf_and_picks_another() {
    for rebooted in [false, true] {
        let d = old_card();
        let mut a = boot_with(d.path(), child("auto/finished"));
        if rebooted {
            a.flush_state();
            drop(a);
            a = reboot(d.path());
        }
        is_shut(&a, "at first");
        // What the four buttons held do.
        assert!(slot::kid::unlock_chord(&[Btn::Start, Btn::Select, Btn::L2, Btn::R2]));
        a.unlock_kid_mode();
        a.update(1.0);
        assert!(!a.kid_locked());
        // The first shelf of the wall, as ever: here the one collection behind Favorites.
        assert_eq!((a.shelf_key().as_str(), a.shelf_stems().len()), ("collection/Mario", 2));

        a.apply(Action::QuickMenu);
        let mut path = vec![QuickRow::KidShelf];
        while let Some(parent) = path.last().and_then(|r| r.parent()) {
            path.push(parent);
        }
        for (depth, step) in path.iter().rev().enumerate() {
            if depth > 0 {
                press(&mut a, Btn::A);
            }
            for _ in 0..step.position(&a.hidden_rows()) {
                press(&mut a, Btn::Down);
            }
        }
        assert_eq!(a.quick_menu(), Some(QuickRow::KidShelf));
        assert_eq!(a.kid_shelf_text(), "Gone");
        press(&mut a, Btn::Right);
        assert_eq!(a.kid_shelf_text(), "All Games");
        while a.kid_shelf_text() != "Mario" {
            press(&mut a, Btn::Right);
            assert_ne!(a.kid_shelf_text(), "All Games", "Mario was never offered");
        }
        a.flush_state();
        drop(a);
        let a = reboot(d.path());
        assert!(a.kid_locked());
        assert_eq!((a.shelf_key().as_str(), a.empty_shelf()), ("collection/Mario", None));
        assert_eq!(a.shelf_stems(), ["Mario Kart", "Alpha"]);
    }
}

/// The choice of before kept with Kid Mode off, then a child given All Games: they wear their marks.
#[test]
fn all_games_picked_after_a_shelf_that_is_gone_keeps_its_checks() {
    let d = old_card();
    let mut a = boot_with(d.path(), SlotState { kid_shelf: "auto/finished".into(), ..SlotState::default() });
    let check = TexId::from_raw(987_654);
    a.set_check_face(check, 16, 16);
    a.apply(Action::QuickMenu);
    for row in [QuickRow::KidMode.parent().unwrap(), QuickRow::KidMode] {
        common::reach(&mut a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        if row != QuickRow::KidMode {
            press(&mut a, Btn::A);
        }
    }
    press(&mut a, Btn::Right);
    assert_eq!(a.kid_prompt(), Some(KidMode::OneShelf));
    press(&mut a, Btn::A);
    common::reach(&mut a, QuickRow::KidShelf, |a| a.quick_menu(), |a| press(a, Btn::Down));
    press(&mut a, Btn::Right);
    assert_eq!(a.kid_shelf_text(), "All Games");
    while a.quick_menu().is_some() {
        press(&mut a, Btn::B);
    }
    a.update(1.0);
    assert!(a.kid_locked());
    assert_eq!((a.shelf_key().as_str(), a.shelf_stems().len()), ("all", 3));
    let mut out = Vec::new();
    a.draw(&mut out);
    let checks = out.iter().filter(|d| matches!(d, Draw::Tex { tex, .. } if *tex == check)).count();
    assert_eq!(checks, 1, "Mario Kart is finished");
}

/// Shelf Mode on Collections once showed the shelves slot made: with none left, the screen says so.
#[test]
fn collections_alone_with_none_left_says_what_to_do() {
    let d = tmp_root_with_carts(&["Super Mario Advance", "Mario Kart"]);
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(d.path().join("Config/series.txt"), "Mario\n").unwrap();
    let state = SlotState {
        shelf_mode: ShelfMode::Collections,
        shelf: Some("series/Mario".into()),
        ..SlotState::default()
    };
    let a = boot_with(d.path(), state);
    assert_eq!(a.empty_shelf(), Some(EmptyShelf::NoCollections));
}

/// X on the shelf, and the same list in game: the five choices, in this order.
#[test]
fn the_five_statuses_are_in_order_on_the_shelf_and_in_game() {
    use slot::status_list::Mark;
    use slot_store::GameStatus::{OnHold, Playing, ToTry};
    let want = [Mark::None, Mark::Status(ToTry), Mark::Status(Playing), Mark::Status(OnHold), Mark::Finished];
    let rows = |a: &mut App| {
        let mut seen = Vec::new();
        while a.status_view().expect("the list").1 != Mark::None {
            press(a, Btn::Down);
        }
        for _ in want {
            seen.push(a.status_view().unwrap().1);
            press(a, Btn::Down);
        }
        assert_eq!(a.status_view().unwrap().1, Mark::None, "five, then round");
        seen
    };
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = common::app_playing_in(d.path(), "Emerald");
    a.apply(Action::QuickMenu);
    for row in [QuickRow::More, QuickRow::Finished] {
        common::reach(&mut a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
        press(&mut a, Btn::A);
    }
    assert_eq!(rows(&mut a), want);
    // On Hold, written in game, read again on the shelf of the next start.
    for _ in 0..3 {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    drop(a);
    assert_eq!(std::fs::read_to_string(d.path().join("Config/status.txt")).unwrap(), "hold gba/Emerald\n");
    let state = SlotState { clock_set: true, ..SlotState::default() };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    assert_eq!(a.mark_of(Platform::Gba, "Emerald"), Mark::Status(OnHold));
    a.apply(Action::ForgetRecentHold);
    assert_eq!(a.status_view(), Some((Mark::Status(OnHold), Mark::Status(OnHold))));
    assert_eq!(rows(&mut a), want);
}
