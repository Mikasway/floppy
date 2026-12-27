mod common;

use std::path::Path;

use common::tmp_root_with_carts;
use slot::app::App;
use slot_input::{Btn, FAVORITE_HOLD_MS};
use slot_store::{write_slot_state, Platform, Recent, ShelfMode, SlotState};
use slot_ui::QuickRow;
use tempfile::TempDir;

const AOS: &str = "Castlevania - Aria of Sorrow (Europe) (En,Fr,De)";
const HOD: &str = "Castlevania - Harmony of Dissonance (Europe)";
const CV: &str = "Castlevania (Europe)";
const GS: &str = "Golden Sun (France)";
const GS2: &str = "Golden Sun - L'Age Perdu (France)";
const KIRBY: &str = "Kirby - Nightmare in Dream Land (USA)";

fn game(stem: &str) -> Recent {
    Recent {
        platform: Platform::Gba,
        stem: stem.into(),
    }
}

fn card() -> TempDir {
    tmp_root_with_carts(&[AOS, HOD, CV, GS, GS2, KIRBY, "Apotris"])
}

fn ticks(root: &Path, body: &str) {
    std::fs::create_dir_all(root.join("Config")).unwrap();
    std::fs::write(root.join("Config").join("series.txt"), body).unwrap();
}

fn ticked(root: &Path) -> String {
    std::fs::read_to_string(root.join("Config").join("series.txt")).unwrap_or_default()
}

fn put_collection(root: &Path, name: &str, body: &str) {
    let dir = root.join("Collections");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.txt")), body).unwrap();
    let order = dir.join("order.txt");
    let mut names = std::fs::read_to_string(&order).unwrap_or_default();
    names.push_str(&format!("{name}\n"));
    std::fs::write(order, names).unwrap();
}

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(
        root,
        &SlotState {
            clock_set: true,
            ..state
        },
    )
    .unwrap();
    App::boot(root)
}

/// Show Only Collections, with a favorite so the row has more than one shelf.
fn collections_mode() -> SlotState {
    SlotState {
        shelf_mode: ShelfMode::Collections,
        favorites: vec![game("Apotris")],
        ..SlotState::default()
    }
}

fn press(a: &mut App, btn: Btn) {
    common::through(a, btn);
}

/// The shelves L1 / R1 go through, once round from where the app stands.
fn row(a: &mut App) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..16 {
        press(a, Btn::R1);
        let name = a.shelf_platform_name().unwrap_or_default().to_string();
        if seen.first() == Some(&name) {
            break;
        }
        seen.push(name);
    }
    let at = seen.iter().position(|n| n == "Favorites" || n == "Recents").unwrap_or(0);
    seen.rotate_left(at);
    seen
}

fn go_to(a: &mut App, shelf: &str) {
    for _ in 0..16 {
        if a.shelf_platform_name() == Some(shelf) {
            return;
        }
        press(a, Btn::R1);
    }
    panic!("never reached the {shelf} shelf");
}

fn open_screen(a: &mut App) {
    a.apply(slot_input::Action::QuickMenu);
    for _ in 0..QuickRow::General.position(&[]) {
        press(a, Btn::Down);
    }
    press(a, Btn::A);
    for _ in 0..QuickRow::AutoCollections.position(&a.hidden_rows()) {
        press(a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::AutoCollections));
    press(a, Btn::A);
}

fn listed(a: &App) -> Vec<(String, usize, bool)> {
    let (rows, _) = a.auto_list_view().expect("the screen is open");
    rows.into_iter()
        .map(|r| (r.name.to_string(), r.count, r.on))
        .collect()
}

fn down_to(a: &mut App, name: &str) {
    for _ in 0..listed(a).iter().position(|(n, ..)| n == name).unwrap() {
        press(a, Btn::Down);
    }
}

fn back_to_shelf(a: &mut App) {
    for _ in 0..4 {
        press(a, Btn::B);
    }
}

#[test]
fn the_row_sits_right_after_shelf_mode_and_opens() {
    let at = QuickRow::GENERAL.iter().position(|r| *r == QuickRow::ShelfMode).unwrap();
    assert_eq!(QuickRow::GENERAL[at + 1], QuickRow::AutoCollections);
    assert!(QuickRow::AutoCollections.opens());
    assert_eq!(QuickRow::AutoCollections.label(), "Auto Collections");
}

#[test]
fn the_screen_lists_the_marks_then_each_series_of_two_games_or_more() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    open_screen(&mut a);
    assert_eq!(
        listed(&a),
        [
            ("Finished Games".to_string(), 0, false),
            ("To Try Games".to_string(), 0, false),
            ("Playing Games".to_string(), 0, false),
            ("On Hold Games".to_string(), 0, false),
            ("Castlevania".to_string(), 3, false),
            ("Golden Sun".to_string(), 2, false),
        ],
        "Kirby has one game: not listed"
    );
}

#[test]
fn a_ticks_and_writes_the_file_b_goes_back() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    open_screen(&mut a);
    down_to(&mut a, "Castlevania");
    press(&mut a, Btn::A);
    assert_eq!(ticked(d.path()), "Castlevania\n");
    assert!(listed(&a)[4].2);
    press(&mut a, Btn::L1);
    press(&mut a, Btn::A);
    assert_eq!(ticked(d.path()), "Castlevania\nFinished Games\n");
    press(&mut a, Btn::A);
    assert_eq!(ticked(d.path()), "Castlevania\n");
    press(&mut a, Btn::B);
    assert!(a.auto_list_view().is_none());
    assert_eq!(a.quick_menu(), Some(QuickRow::AutoCollections));
}

#[test]
fn up_and_down_move_and_wrap() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    open_screen(&mut a);
    assert_eq!(a.auto_list_selected(), Some(0));
    press(&mut a, Btn::Up);
    assert_eq!(a.auto_list_selected(), Some(5));
    press(&mut a, Btn::Down);
    assert_eq!(a.auto_list_selected(), Some(0));
    for _ in 0..5 {
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.auto_list_selected(), Some(5));
    press(&mut a, Btn::L1);
    assert_eq!(a.auto_list_selected(), Some(0));
    press(&mut a, Btn::R1);
    assert_eq!(a.auto_list_selected(), Some(5));
}

#[test]
fn a_ticked_series_is_a_shelf_in_release_order() {
    let d = card();
    ticks(d.path(), "Castlevania\n");
    let mut a = boot_with(d.path(), collections_mode());
    go_to(&mut a, "Castlevania");
    let stems = [AOS, HOD, CV];
    let want: Vec<&str> = slot_store::group_series(stems.iter().map(|s| ("gba", *s)))[0]
        .games
        .iter()
        .map(|g| stems[g.index])
        .collect();
    assert_eq!(a.shelf_stems(), want);
    assert_eq!(a.shelf_key(), "series/Castlevania");
}

#[test]
fn the_wall_puts_the_player_s_collections_then_finished_then_series_by_name() {
    let d = card();
    ticks(d.path(), "Golden Sun\nCastlevania\nFinished Games\n");
    put_collection(d.path(), "Puzzlers", "gba/Apotris\n");
    let state = SlotState {
        finished: vec![game(GS)],
        favorites: vec![game("Apotris")],
        ..collections_mode()
    };
    let mut a = boot_with(d.path(), state);
    assert_eq!(
        row(&mut a),
        ["Favorites", "Puzzlers", "Completed", "Castlevania", "Golden Sun"]
    );
}

#[test]
fn in_all_mode_the_auto_shelves_join_the_stack_after_favorites() {
    let d = card();
    ticks(d.path(), "Castlevania\nFinished Games\n");
    put_collection(d.path(), "Puzzlers", "gba/Apotris\n");
    let state = SlotState {
        finished: vec![game(GS)],
        favorites: vec![game("Apotris")],
        ..SlotState::default()
    };
    let mut a = boot_with(d.path(), state);
    go_to(&mut a, "Favorites");
    let mut stack = Vec::new();
    for _ in 0..4 {
        press(&mut a, Btn::R2);
        stack.push(a.shelf_platform_name().unwrap_or_default().to_string());
    }
    assert_eq!(stack, ["Puzzlers", "Completed", "Castlevania", "Favorites"]);
}

#[test]
fn a_ticked_series_with_no_game_left_has_no_shelf_but_keeps_its_tick() {
    let d = card();
    ticks(d.path(), "Zelda\nCastlevania\n");
    let mut a = boot_with(d.path(), collections_mode());
    let seen = row(&mut a);
    assert!(!seen.iter().any(|n| n == "Zelda"), "{seen:?}");
    assert!(seen.iter().any(|n| n == "Castlevania"), "{seen:?}");
    open_screen(&mut a);
    down_to(&mut a, "Golden Sun");
    press(&mut a, Btn::A);
    assert_eq!(ticked(d.path()), "Zelda\nCastlevania\nGolden Sun\n");
}

#[test]
fn a_card_with_finished_marks_and_no_ticks_file_keeps_its_finished_shelf() {
    let d = card();
    put_collection(d.path(), "Finished Games", &format!("gba/{HOD}\ngba/{GS}\n"));
    let state = SlotState {
        finished: vec![game(GS), game(HOD)],
        ..collections_mode()
    };
    let mut a = boot_with(d.path(), state);
    let seen = row(&mut a);
    assert!(!seen.iter().any(|n| n == "Finished Games"), "never the file: {seen:?}");
    go_to(&mut a, "Completed");
    assert_eq!(a.shelf_stems(), [GS, HOD], "the marks, in finished.txt's order");
    assert_eq!(a.shelf_key(), "auto/finished");
    assert!(!d.path().join("Config/series.txt").exists(), "nothing written yet");

    open_screen(&mut a);
    assert_eq!(listed(&a)[0], ("Finished Games".to_string(), 2, true));
    press(&mut a, Btn::A);
    assert_eq!(ticked(d.path()), "", "the untick is written, the file empty");
    back_to_shelf(&mut a);
    a.flush_state();
    drop(a);
    let mut a = App::boot(d.path());
    let seen = row(&mut a);
    assert!(!seen.iter().any(|n| n == "Completed"), "the untick holds: {seen:?}");
    let file = d.path().join("Collections").join("Finished Games.txt");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        format!("gba/{HOD}\ngba/{GS}\n"),
        "the collection's file is left alone"
    );
}

#[test]
fn no_finished_marks_and_no_ticks_file_means_finished_unticked() {
    let d = card();
    let mut a = boot_with(d.path(), collections_mode());
    open_screen(&mut a);
    assert!(!listed(&a)[0].2);
}

#[test]
fn a_finished_mark_reaches_the_ticked_finished_shelf() {
    let d = card();
    ticks(d.path(), "Finished Games\nCastlevania\n");
    let state = SlotState {
        finished: vec![game(GS)],
        ..collections_mode()
    };
    let mut a = boot_with(d.path(), state);
    go_to(&mut a, "Castlevania");
    let first = a.shelf_stems()[0].to_string();
    common::hold(&mut a, Btn::X, 1200);
    // The list opens on Finished.
    press(&mut a, Btn::A);
    assert!(a.edit().is_none());
    go_to(&mut a, "Completed");
    assert_eq!(a.shelf_stems(), [GS, first.as_str()]);
}

#[test]
fn collection_edits_are_not_offered_on_an_auto_shelf() {
    let d = card();
    ticks(d.path(), "Castlevania\n");
    put_collection(d.path(), "Puzzlers", "gba/Apotris\n");
    let mut a = boot_with(d.path(), collections_mode());
    go_to(&mut a, "Castlevania");
    common::hold(&mut a, Btn::Y, FAVORITE_HOLD_MS + 200);
    assert!(a.edit().is_none());
    assert!(a.tick_list_view().is_some(), "a game of a series goes in a collection too");
    press(&mut a, Btn::B);
    press(&mut a, Btn::X);
    assert!(a.edit().is_none(), "no move on a series shelf");
    common::hold(&mut a, Btn::Select, slot_input::SELECT_HOLD_MS + 200);
    assert!(a.edit().is_none(), "no selection on a series shelf");
    let puzzlers = std::fs::read_to_string(d.path().join("Collections").join("Puzzlers.txt"));
    assert_eq!(puzzlers.unwrap(), "gba/Apotris\n");
}

#[test]
fn the_last_shelf_is_remembered_by_series_name() {
    let d = card();
    ticks(d.path(), "Golden Sun\nCastlevania\n");
    let state = SlotState {
        shelf: Some("series/Golden Sun".into()),
        shelf_cart: Some(game(GS2)),
        ..collections_mode()
    };
    let a = boot_with(d.path(), state);
    assert_eq!(a.shelf_key(), "series/Golden Sun");
    assert_eq!(a.shelf_platform_name(), Some("Golden Sun"));
}

#[test]
fn no_file_means_no_auto_shelf() {
    let d = card();
    let mut a = boot_with(d.path(), collections_mode());
    let seen = row(&mut a);
    assert!(
        !seen.iter().any(|n| n == "Castlevania" || n == "Golden Sun"),
        "{seen:?}"
    );
    assert!(!d.path().join("Config").join("series.txt").exists());
}

#[test]
fn a_rescan_during_an_edit_waits_and_b_comes_back_to_the_same_shelf() {
    let d = tmp_root_with_carts(&[GS, "Apotris", "Boktai"]);
    ticks(d.path(), "Golden Sun\n");
    let state = SlotState {
        favorites: vec![game("Boktai")],
        ..SlotState::default()
    };
    let mut a = boot_with(d.path(), state);
    go_to(&mut a, "Game Boy Advance");
    common::hold(&mut a, Btn::Select, slot_input::SELECT_HOLD_MS + 200);
    assert!(a.edit().is_some(), "selecting is open");
    let rom = d.path().join("Games").join(Platform::Gba.dir_name()).join(format!("{GS2}.gba"));
    std::fs::write(rom, vec![0u8; 0x100]).unwrap();
    a.queue_rescan(slot_store::scan(d.path()).unwrap());
    for _ in 0..10 {
        a.update(0.016);
    }
    press(&mut a, Btn::B);
    for _ in 0..60 {
        a.update(0.016);
    }
    assert!(a.edit().is_none());
    assert_eq!(a.shelf_platform_name(), Some("Game Boy Advance"));
    for _ in 0..10 {
        a.update(0.016);
    }
    go_to(&mut a, "Favorites");
    press(&mut a, Btn::R2);
    assert_eq!(a.shelf_key(), "series/Golden Sun", "the rescan came in after the edit");
    assert_eq!(a.shelf_stems().len(), 2);
}

fn select_stem(a: &mut App, stem: &str) {
    for _ in 0..8 {
        if a.selected_stem() == Some(stem) {
            return;
        }
        press(a, Btn::Right);
    }
    panic!("never reached {stem}");
}

fn stack_after_favorites(a: &mut App) -> String {
    go_to(a, "Favorites");
    press(a, Btn::R2);
    a.shelf_key()
}

#[test]
fn a_game_shown_again_in_visibility_brings_its_series_back() {
    let d = tmp_root_with_carts(&[GS, GS2, "Apotris"]);
    ticks(d.path(), "Golden Sun\n");
    let state = SlotState {
        favorites: vec![game("Apotris")],
        ..SlotState::default()
    };
    let mut a = boot_with(d.path(), state);
    assert_eq!(stack_after_favorites(&mut a), "series/Golden Sun");

    go_to(&mut a, "Game Boy Advance");
    select_stem(&mut a, GS2);
    common::hold(&mut a, Btn::Select, 800);
    press(&mut a, Btn::Select);
    press(&mut a, Btn::X);
    press(&mut a, Btn::B);
    assert!(a.edit().is_none());
    assert_eq!(stack_after_favorites(&mut a), "favorites", "one game left: no shelf");

    go_to(&mut a, "Game Boy Advance");
    common::hold(&mut a, Btn::Select, 800);
    press(&mut a, Btn::Select);
    press(&mut a, Btn::A);
    select_stem(&mut a, GS2);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Y);
    press(&mut a, Btn::B);
    assert!(a.edit().is_none());
    assert!(!slot_store::Visibility::load(d.path()).game_hidden(Platform::Gba, GS2));
    assert_eq!(stack_after_favorites(&mut a), "series/Golden Sun");
}

#[test]
fn a_console_shelf_counts_its_finished_games() {
    let d = card();
    let with = |finished| SlotState {
        shelf: Some("gba".into()),
        finished,
        ..SlotState::default()
    };
    let mut a = boot_with(d.path(), with(vec![game(KIRBY), game("Not on this card")]));
    assert_eq!(a.shelf_key(), "gba");
    assert_eq!(a.finished_on_shelf(), Some((1, 7)));
    // Another console finished one more.
    write_slot_state(d.path(), &with(vec![game(KIRBY), game(CV)])).unwrap();
    a.reload_synced();
    assert_eq!(a.finished_on_shelf(), Some((2, 7)));
}
