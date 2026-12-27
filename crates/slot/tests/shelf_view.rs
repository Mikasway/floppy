//! A shelf shown as a list: chosen shelf by shelf, with its own buttons, and the cartridges back
//! for all that is done with one.

mod common;

use std::path::Path;

use common::{app_booting_at, through, tmp_root_with_carts, write_gb_cart, StubSnapshot, CLOCK_IS_SET};
use slot::app::{App, Phase};
use slot::buttons_here::Does;
use slot_input::{Action, Btn};
use slot_store::{
    make_collection, read_slot_state, write_slot_state, KidMode, Language, Platform, Recent, ShelfSort, ShelfView,
    SlotState,
};
use slot_ui::{QuickRow, QuickValue};
use tempfile::TempDir;

const GAMES: [&str; 5] = ["Amber (USA)", "Apple (Europe) (Rev 1)", "Birch", "Cedar", "Dune"];

fn card() -> TempDir {
    let d = tmp_root_with_carts(&GAMES);
    write_gb_cart(&d, "Tetris (World)", "TETRIS");
    write_gb_cart(&d, "Wario", "WARIO");
    d
}

fn boot(root: &Path) -> App {
    let (mut a, _) = app_booting_at(root, CLOCK_IS_SET);
    a.set_snapshot(StubSnapshot::boxed());
    settle(&mut a);
    a
}

fn boot_with(root: &Path, state: SlotState) -> App {
    let state = SlotState { clock_set: true, language: Language::English, language_picked: true, ..state };
    write_slot_state(root, &state).unwrap();
    boot(root)
}

/// These shelves as lists.
fn lists(shelves: &[&str]) -> SlotState {
    let mut state = SlotState::default();
    shelves.iter().for_each(|s| state.shelf_views.set(s, ShelfView::List));
    state
}

fn settle(a: &mut App) {
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
}

fn go_to(a: &mut App, key: &str) {
    for _ in 0..12 {
        if a.shelf_key() == key {
            return;
        }
        through(a, Btn::R1);
    }
    panic!("never reached {key}, but {}", a.shelf_key());
}

fn open_row(a: &mut App) {
    a.apply(Action::QuickMenu);
    for row in [QuickRow::General, QuickRow::ShelfView] {
        common::reach(a, row, |a| a.quick_menu(), |a| through(a, Btn::Down));
        if row == QuickRow::General {
            through(a, Btn::A);
        }
    }
}

fn close_menu(a: &mut App) {
    through(a, Btn::B);
    through(a, Btn::B);
    assert!(a.quick_menu().is_none());
}

fn name(a: &App) -> &str {
    a.selected_stem().unwrap()
}

fn rows(a: &App) -> Vec<(String, String)> {
    a.list_rows(0, 99).into_iter().map(|r| (r.title, r.place)).collect()
}

#[test]
fn the_row_sets_the_shelf_behind_the_menu_and_no_other() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "gba");
    assert!(!a.list_shown(), "a shelf starts as cartridges");
    open_row(&mut a);
    let mut seen = Vec::new();
    for btn in [Btn::Right, Btn::Right, Btn::Left] {
        seen.push(a.quick_value(QuickRow::ShelfView).unwrap());
        through(&mut a, btn);
    }
    assert_eq!(seen, [QuickValue::Cartridges, QuickValue::List, QuickValue::Grid]);
    assert_eq!(a.quick_value(QuickRow::ShelfView), Some(QuickValue::List));
    assert!(!a.list_shown(), "the menu is over it");
    close_menu(&mut a);
    assert!(a.list_shown());
    go_to(&mut a, "gb");
    assert!(!a.list_shown() && a.shelf_view() == ShelfView::Carts);
    a.flush_state();
    drop(a);
    let mut a = boot(d.path());
    go_to(&mut a, "gba");
    assert!(a.list_shown(), "lost by a restart");
}

#[test]
fn the_grid_moves_by_column_or_row_and_keeps_its_view_on_the_card() {
    let d = card();
    let mut state = SlotState::default();
    state.shelf_views.set("gba", ShelfView::Grid);
    let mut a = boot_with(d.path(), state);
    go_to(&mut a, "gba");
    assert_eq!(a.shelf_view(), ShelfView::Grid);
    assert_eq!(name(&a), GAMES[0]);
    through(&mut a, Btn::Down);
    assert_eq!(name(&a), GAMES[4]);
    through(&mut a, Btn::Right);
    assert_eq!(name(&a), GAMES[0]);
    through(&mut a, Btn::Left);
    assert_eq!(name(&a), GAMES[4]);
    through(&mut a, Btn::Up);
    assert_eq!(name(&a), GAMES[0]);
    assert_eq!(read_slot_state(d.path()).shelf_views.get("gba"), ShelfView::Grid);
    assert_eq!(read_slot_state(d.path()).shelf_views.get("gb"), ShelfView::Carts);
}

#[test]
fn up_and_down_go_through_the_games_left_and_right_through_the_letters() {
    let d = card();
    let mut a = boot_with(d.path(), lists(&["gba"]));
    go_to(&mut a, "gba");
    assert_eq!(name(&a), GAMES[0]);
    for (btn, to) in [
        (Btn::Down, 1),
        (Btn::Down, 2),
        (Btn::Up, 1),
        (Btn::Right, 2),
        (Btn::Right, 3),
        (Btn::Left, 2),
        (Btn::Left, 0),
        // Past an end, the other one.
        (Btn::Up, 4),
        (Btn::Down, 0),
        (Btn::Left, 4),
        (Btn::Right, 0),
    ] {
        through(&mut a, btn);
        assert_eq!(name(&a), GAMES[to], "{btn:?}");
        assert!(a.list_shown());
    }
    // As cartridges, the other way round.
    go_to(&mut a, "gb");
    go_to(&mut a, "gba");
    let mut a = { drop(a); boot_with(d.path(), SlotState::default()) };
    go_to(&mut a, "gba");
    through(&mut a, Btn::Right);
    assert_eq!(name(&a), GAMES[1]);
    through(&mut a, Btn::Down);
    assert_eq!(name(&a), GAMES[2]);
}

/// The menu finds a row's words by its place.
#[test]
fn the_rows_and_the_values_are_in_the_order_of_their_places() {
    for (at, row) in QuickRow::ALL.into_iter().enumerate() {
        assert_eq!(row as usize, at, "{row:?}");
    }
    for (at, value) in QuickValue::ALL.into_iter().enumerate() {
        assert_eq!(value as usize, at, "{value:?}");
    }
}

/// Held, each goes on by itself, and stops when it is let go.
#[test]
fn a_held_direction_goes_on() {
    let stems: Vec<String> = (b'A'..=b'Z').flat_map(|c| (0..4).map(move |n| format!("{} {n}", c as char))).collect();
    let stems: Vec<&str> = stems.iter().map(String::as_str).collect();
    let d = tmp_root_with_carts(&stems);
    for (btn, step) in [(Btn::Down, 1), (Btn::Right, 4)] {
        let mut a = boot_with(d.path(), lists(&["gba"]));
        a.apply(Action::GbaDown(btn));
        for _ in 0..90 {
            a.update(1.0 / 60.0);
        }
        a.apply(Action::GbaUp(btn));
        let at = stems.iter().position(|s| *s == name(&a)).unwrap();
        assert!(at >= 4 * step && at % step == 0, "{btn:?} went to {at}");
        settle(&mut a);
        assert_eq!(stems[at], name(&a), "{btn:?} goes on once let go");
    }
}

/// Checking games, the core picker and a game in the slot are for the cartridges, on the same game;
/// then the list is back.
#[test]
fn what_is_done_with_a_cartridge_shows_the_cartridges_then_gives_the_list_back() {
    let d = card();
    let mut a = boot_with(d.path(), lists(&["gba"]));
    go_to(&mut a, "gba");
    through(&mut a, Btn::Down);

    a.apply(Action::SelectHold);
    assert!(!a.list_shown(), "checking");
    through(&mut a, Btn::Right);
    assert_eq!(name(&a), GAMES[2], "the next cartridge, not the next letter");
    through(&mut a, Btn::Left);
    through(&mut a, Btn::B);
    assert!(a.list_shown() && name(&a) == GAMES[1]);

    a.apply(Action::Insert);
    assert!(!a.list_shown(), "going in");
    a.on_core_ready();
    settle(&mut a);
    assert!(matches!(a.phase(), Phase::Playing { .. }), "{:?}", a.phase());
    a.apply(Action::Eject);
    assert!(!a.list_shown(), "coming out");
    settle(&mut a);
    assert!(a.list_shown() && name(&a) == GAMES[1], "{:?}", a.phase());
}

#[test]
fn a_row_says_the_region_and_on_a_shelf_of_several_consoles_the_console() {
    let d = card();
    let favorites = [(Platform::Gba, GAMES[1]), (Platform::Gb, "Tetris (World)"), (Platform::Gb, "Wario")];
    let favorites = favorites.map(|(platform, stem)| Recent { platform, stem: stem.into() }).to_vec();
    // The names are there when the titles are hidden.
    let state = SlotState { favorites, show_titles: false, ..lists(&["gba", "favorites"]) };
    let mut a = boot_with(d.path(), state);
    let pairs = |all: &[(&str, &str)]| all.iter().map(|(t, p)| (t.to_string(), p.to_string())).collect::<Vec<_>>();
    go_to(&mut a, "gba");
    let gba = [("Amber", "USA"), ("Apple", "Europe, Rev 1"), ("Birch", ""), ("Cedar", ""), ("Dune", "")];
    assert_eq!(rows(&a), pairs(&gba));
    assert_eq!(a.list_rows(1, 2), a.list_rows(0, 9)[1..3]);
    assert_eq!(a.series_header_view().map(|v| v.0).as_deref(), Some("Game Boy Advance"));
    go_to(&mut a, "favorites");
    let favorites = [
        ("Apple", "Game Boy Advance \u{b7} Europe, Rev 1"),
        ("Tetris", "Game Boy \u{b7} World"),
        ("Wario", "Game Boy"),
    ];
    assert_eq!(rows(&a), pairs(&favorites));
}

#[test]
fn by_habit_each_row_says_why_it_is_there_in_the_place_of_the_console() {
    let d = card();
    let played = format!("60 {} gba/Dune\n9000 {} gba/Amber (USA)\n", CLOCK_IS_SET, CLOCK_IS_SET - 86_400);
    std::fs::write(d.path().join("Config/played.txt"), played).unwrap();
    let mut a = boot_with(d.path(), SlotState { shelf_sort: ShelfSort::LastPlayed, ..lists(&["gba"]) });
    go_to(&mut a, "gba");
    let said = rows(&a);
    let said: Vec<(&str, &str)> = said.iter().map(|(t, p)| (t.as_str(), p.as_str())).collect();
    let none = "No play recorded";
    let want = [("Dune", "Played today"), ("Amber", "Played yesterday \u{b7} USA"), ("Apple", "No play recorded \u{b7} Europe, Rev 1")];
    assert_eq!(said, [&want[..], &[("Birch", none), ("Cedar", none)]].concat());
}

/// The file does not grow with collections that are no more, and says nothing of them in between.
#[test]
fn the_view_of_a_collection_that_is_gone_leaves_with_the_next_write() {
    let d = card();
    for name in ["Kept one", "Gone one"] {
        make_collection(d.path(), name, Platform::Gba, "Birch").unwrap_or_else(|_| panic!("{name}"));
    }
    let a = boot_with(d.path(), SlotState::default());
    let keys: Vec<String> = slot_store::read_collections(d.path()).iter().map(|c| format!("collection/{}", c.name)).collect();
    drop(a);
    let state = lists(&[&keys[0], &keys[1], "gba", "favorites", "recents", "collection/Never was"]);
    let mut a = boot_with(d.path(), state);
    go_to(&mut a, "gba");
    let kept = |d: &TempDir| read_slot_state(d.path()).shelf_views;
    open_row(&mut a);
    through(&mut a, Btn::Right);
    assert_eq!(kept(&d), lists(&[&keys[0], &keys[1], "favorites", "recents"]).shelf_views);
    drop(a);
    let gone = slot_store::read_collections(d.path()).into_iter().position(|c| c.name == "Gone one").unwrap();
    let file = walk(d.path()).into_iter().find(|p| p.to_string_lossy().contains("Gone one")).expect("its file");
    std::fs::remove_file(file).unwrap();
    let mut a = boot(d.path());
    go_to(&mut a, "gba");
    open_row(&mut a);
    through(&mut a, Btn::Right);
    assert_eq!(kept(&d), lists(&[&keys[1 - gone], "gba", "favorites", "recents"]).shelf_views);
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let all = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    all.flat_map(|p| if p.is_dir() { walk(&p) } else { vec![p] }).collect()
}

#[test]
fn a_child_sees_the_view_that_was_chosen_and_cannot_change_it() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState { kid_mode: KidMode::Shelves, ..lists(&["gba"]) });
    go_to(&mut a, "gba");
    assert!(a.kid_locked() && a.list_shown());
    through(&mut a, Btn::Down);
    assert_eq!(name(&a), GAMES[1]);
    through(&mut a, Btn::Right);
    assert_eq!(name(&a), GAMES[2]);
    a.apply(Action::QuickMenu);
    assert!(a.quick_menu().is_none() && a.list_shown());
}

#[test]
fn the_music_has_no_view_and_an_empty_shelf_no_list() {
    let d = card();
    std::fs::create_dir_all(d.path().join("Music/Album")).unwrap();
    std::fs::write(d.path().join("Music/Album/01 One.mp3"), [0u8; 64]).unwrap();
    let mut a = boot_with(d.path(), lists(&["gba", "music"]));
    go_to(&mut a, "gba");
    assert!(!a.hidden_rows().contains(&QuickRow::ShelfView));
    go_to(&mut a, "music");
    assert!(!a.list_shown());
    assert!(a.hidden_rows().contains(&QuickRow::ShelfView));
    drop(a);
    let d = tmp_root_with_carts(&[]);
    let a = boot_with(d.path(), lists(&["gba", "recents", "favorites"]));
    assert!(!a.list_shown() && a.empty_shelf().is_some());
}

#[test]
fn a_shelf_of_one_game_is_a_list_of_one() {
    let d = tmp_root_with_carts(&["Birch"]);
    let mut a = boot_with(d.path(), lists(&["gba"]));
    for btn in [Btn::Down, Btn::Up, Btn::Left, Btn::Right] {
        through(&mut a, btn);
        assert_eq!((a.list_place(), name(&a)), (Some((1, 0)), "Birch"));
    }
    assert!(!a.buttons_here().iter().any(|l| matches!(l.does, Does::NextLetter | Does::PreviousLetter)));
}
