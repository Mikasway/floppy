//! Sort By: what was played is noted, and the shelves follow it.

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{tmp_root_with_carts, write_gb_cart, StubSnapshot};
use slot::app::{App, Phase};
use slot_input::{Action, Btn};
use slot_store::{
    read_slot_state, write_slot_state, KidMode, Platform, Recent, ShelfMode, ShelfSort, SlotState,
};
use slot_ui::{QuickRow, QuickValue};
use tempfile::TempDir;

const BY_NAME: [&str; 5] = ["Advance Wars", "Apotris", "Emerald", "Fusion", "Zelda"];

fn card() -> TempDir {
    let d = tmp_root_with_carts(&BY_NAME);
    write_gb_cart(&d, "Tetris", "TETRIS");
    write_gb_cart(&d, "Wario", "WARIO");
    d
}

fn game(platform: Platform, stem: &str) -> Recent {
    Recent { platform, stem: stem.into() }
}

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    let mut a = App::boot(root);
    a.set_snapshot(StubSnapshot::boxed());
    a
}

fn sorted(sort: ShelfSort) -> SlotState {
    SlotState { shelf_sort: sort, ..SlotState::default() }
}

fn put_played(root: &Path, text: &str) {
    std::fs::write(root.join("Config/played.txt"), text).unwrap();
}

/// `seconds console/name` of each line of the file: the date is the clock's.
fn played(root: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(root.join("Config/played.txt")).unwrap_or_default();
    let line = |l: &str| {
        let words: Vec<&str> = l.splitn(3, ' ').collect();
        format!("{} {}", words[0], words[2])
    };
    text.lines().map(line).collect()
}

fn settle(a: &mut App) {
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
}

fn press(a: &mut App, btn: Btn) {
    common::through(a, btn);
}

fn pick(a: &mut App, stem: &str) {
    for _ in 0..40 {
        if a.selected_stem() == Some(stem) {
            return;
        }
        press(a, Btn::Right);
    }
    panic!("{stem} is not on this shelf");
}

fn go_to(a: &mut App, shelf: &str) {
    for _ in 0..20 {
        if a.shelf_platform_name() == Some(shelf) {
            return;
        }
        press(a, Btn::R1);
    }
    panic!("never reached {shelf}");
}

fn start(a: &mut App, stem: &str) {
    pick(a, stem);
    a.apply(Action::Insert);
    a.on_core_ready();
    settle(a);
    assert!(matches!(a.phase(), Phase::Playing { .. }), "{:?}", a.phase());
}

/// `secs` of frames, one a second.
fn frames(a: &mut App, secs: u64) {
    let now = Instant::now();
    for s in 0..=secs {
        a.count_play(now + Duration::from_secs(s));
    }
    // The next real frame is before the last of these: it counts nothing.
    a.update(1.0 / 60.0);
}

fn eject(a: &mut App) {
    a.apply(Action::Eject);
    settle(a);
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    a.settle_habits();
}

fn play(a: &mut App, stem: &str, secs: u64) {
    start(a, stem);
    frames(a, secs);
    eject(a);
}

fn open_row(a: &mut App) {
    a.apply(Action::QuickMenu);
    for row in [QuickRow::General, QuickRow::SortBy] {
        common::reach(a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        if row == QuickRow::General {
            press(a, Btn::A);
        }
    }
}

#[test]
fn the_row_has_three_values_kept_after_a_restart_and_the_game_at_the_centre_stays() {
    let d = card();
    put_played(d.path(), "60 1 gba/Zelda\n900 1 gba/Emerald\n");
    let mut a = boot_with(d.path(), SlotState::default());
    pick(&mut a, "Fusion");
    assert_eq!(a.shelf_stems(), BY_NAME);
    open_row(&mut a);
    let mut seen = Vec::new();
    for btn in [Btn::Right, Btn::Right, Btn::Right, Btn::Left] {
        seen.push((a.quick_value(QuickRow::SortBy).unwrap(), a.shelf_stems().join(" ")));
        press(&mut a, btn);
        assert_eq!(a.selected_stem(), Some("Fusion"));
    }
    let last = "Zelda Emerald Advance Wars Apotris Fusion";
    let time = "Emerald Zelda Advance Wars Apotris Fusion";
    let want = [
        (QuickValue::Name, BY_NAME.join(" ")),
        (QuickValue::LastPlayed, last.into()),
        (QuickValue::PlayTime, time.into()),
        (QuickValue::Name, BY_NAME.join(" ")),
    ];
    assert_eq!(seen, want);
    assert_eq!(a.quick_value(QuickRow::SortBy), Some(QuickValue::PlayTime));
    a.flush_state();
    drop(a);
    assert_eq!(read_slot_state(d.path()).shelf_sort, ShelfSort::PlayTime);
    assert_eq!(App::boot(d.path()).shelf_stems().join(" "), time);
}

#[test]
fn a_card_with_nothing_noted_starts_from_its_recents() {
    let d = card();
    let recents = vec![game(Platform::Gba, "Zelda"), game(Platform::Gb, "Wario")];
    let a = boot_with(d.path(), SlotState { recents, ..sorted(ShelfSort::LastPlayed) });
    assert_eq!(a.shelf_stems()[..2], ["Zelda", "Advance Wars"]);
    assert!(!d.path().join("Config/played.txt").exists());
}

#[test]
fn the_shelf_is_in_order_while_the_game_plays_and_does_not_move_on_the_way_back() {
    let d = card();
    let mut a = boot_with(d.path(), sorted(ShelfSort::LastPlayed));
    play(&mut a, "Emerald", 10);
    start(&mut a, "Zelda");
    let want = ["Zelda", "Emerald", "Advance Wars", "Apotris", "Fusion"];
    assert_eq!(a.shelf_stems(), want, "not in order behind the game");
    a.apply(Action::Eject);
    for _ in 0..120 {
        assert_eq!((a.shelf_stems(), a.selected_stem()), (want.to_vec(), Some("Zelda")));
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Shelf));
}

#[test]
fn by_time_the_order_is_right_as_soon_as_the_game_comes_out() {
    let d = card();
    put_played(d.path(), "50 1 gba/Emerald\n");
    let mut a = boot_with(d.path(), sorted(ShelfSort::PlayTime));
    start(&mut a, "Zelda");
    assert_eq!(a.shelf_stems()[0], "Emerald");
    frames(&mut a, 90);
    a.apply(Action::Eject);
    assert_eq!(a.shelf_stems()[..2], ["Zelda", "Emerald"]);
    settle(&mut a);
    assert_eq!((a.shelf_stems()[0], a.selected_stem()), ("Zelda", Some("Zelda")));
    a.settle_habits();
    assert_eq!(played(d.path()), ["90 gba/Zelda", "50 gba/Emerald"]);
}

#[test]
fn a_menu_and_a_sleep_are_not_played() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    start(&mut a, "Zelda");
    frames(&mut a, 20);
    a.apply(Action::QuickMenu);
    assert!(a.in_game_menu().is_some());
    frames(&mut a, 300);
    a.apply(Action::QuickMenu);
    assert!(a.in_game_menu().is_none());
    frames(&mut a, 5);
    a.apply(Action::PowerTap);
    assert!(matches!(a.phase(), Phase::Doze { .. }), "{:?}", a.phase());
    assert_eq!(played(d.path()), ["25 gba/Zelda"], "the sleep did not wait for the card");
    frames(&mut a, 300);
    a.apply(Action::PowerTap);
    frames(&mut a, 5);
    eject(&mut a);
    assert_eq!(played(d.path()), ["30 gba/Zelda"]);
}

#[test]
fn the_time_is_on_the_card_every_minute() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    start(&mut a, "Zelda");
    frames(&mut a, 45);
    a.tick_ms(a.now() + 60_000);
    let by = Instant::now() + Duration::from_secs(10);
    while played(d.path()) != ["45 gba/Zelda"] {
        assert!(Instant::now() < by, "{:?}", played(d.path()));
        std::thread::sleep(Duration::from_millis(5));
        a.update(1.0 / 60.0);
    }
    frames(&mut a, 5);
    eject(&mut a);
    assert_eq!(played(d.path()), ["50 gba/Zelda"]);
}

#[test]
fn a_card_that_refuses_costs_no_time_and_the_next_write_has_it_all() {
    let d = card();
    let mut a = boot_with(d.path(), sorted(ShelfSort::LastPlayed));
    let file = d.path().join("Config/played.txt");
    std::fs::create_dir_all(file.join("in the way")).unwrap();
    play(&mut a, "Zelda", 40);
    play(&mut a, "Emerald", 20);
    assert_eq!(a.shelf_stems()[..2], ["Emerald", "Zelda"]);
    std::fs::remove_dir_all(&file).unwrap();
    a.settle_habits();
    a.settle_habits();
    let lines = played(d.path());
    assert_eq!(lines[..2], ["20 gba/Emerald", "40 gba/Zelda"]);
}

#[test]
fn a_file_that_does_not_read_leaves_the_shelf_by_name() {
    let d = card();
    std::fs::create_dir_all(d.path().join("Config/played.txt/kept")).unwrap();
    let recents = vec![game(Platform::Gba, "Zelda")];
    let a = boot_with(d.path(), SlotState { recents, ..sorted(ShelfSort::LastPlayed) });
    assert_eq!(a.shelf_stems(), BY_NAME);
}

#[test]
fn favorites_follow_and_recents_finished_and_series_do_not() {
    let d = card();
    let series = ["Golden Sun (France)", "Golden Sun - L'Age Perdu (France)"];
    for stem in series {
        std::fs::write(d.path().join(format!("Games/GBA/{stem}.gba")), [0u8; 0x100]).unwrap();
    }
    let text = format!("5 1 gb/Wario\n9 1 gba/Fusion\n2 1 gba/{}\n", series[1]);
    put_played(d.path(), &text);
    let both = vec![game(Platform::Gba, "Apotris"), game(Platform::Gba, "Fusion"), game(Platform::Gb, "Wario")];
    let recents = vec![game(Platform::Gba, "Apotris"), game(Platform::Gb, "Wario"), game(Platform::Gba, "Fusion")];
    std::fs::write(d.path().join("Config/series.txt"), "Finished Games\nGolden Sun\n").unwrap();
    let state = |sort| SlotState {
        show_recents: true,
        recents: recents.clone(),
        favorites: both.clone(),
        finished: both.clone(),
        ..sorted(sort)
    };
    for sort in ShelfSort::ALL {
        let mut a = boot_with(d.path(), state(sort));
        let favorites = match sort {
            ShelfSort::Name => ["Apotris", "Fusion", "Wario"],
            ShelfSort::LastPlayed => ["Wario", "Fusion", "Apotris"],
            ShelfSort::PlayTime => ["Fusion", "Wario", "Apotris"],
        };
        for (shelf, want) in [
            ("Recents", ["Apotris", "Wario", "Fusion"]),
            ("Favorites", favorites),
        ] {
            go_to(&mut a, shelf);
            assert_eq!(a.shelf_stems(), want, "{shelf}, {sort:?}");
        }
        drop(a);
        let state = SlotState { shelf_mode: ShelfMode::Collections, ..state(sort) };
        let mut a = boot_with(d.path(), state);
        go_to(&mut a, "Completed");
        assert_eq!(a.shelf_stems(), ["Apotris", "Fusion", "Wario"], "{sort:?}");
        go_to(&mut a, "Golden Sun");
        assert_eq!(a.shelf_stems(), series, "{sort:?}");
    }
}

#[test]
fn with_collections_alone_the_favorites_still_follow() {
    let d = card();
    put_played(d.path(), "9 1 gba/Fusion\n");
    let favorites = vec![game(Platform::Gba, "Apotris"), game(Platform::Gba, "Fusion")];
    let state = SlotState { favorites, shelf_mode: ShelfMode::Collections, ..sorted(ShelfSort::LastPlayed) };
    assert_eq!(boot_with(d.path(), state).shelf_stems(), ["Fusion", "Apotris"]);
}

#[test]
fn the_kids_one_shelf_follows_and_their_time_counts() {
    let d = card();
    put_played(d.path(), "5 1 gb/Wario\n9 1 gba/Fusion\n");
    let state = SlotState { kid_mode: KidMode::OneShelf, ..sorted(ShelfSort::LastPlayed) };
    let mut a = boot_with(d.path(), state);
    assert_eq!(a.shelf_stems()[..3], ["Wario", "Fusion", "Advance Wars"]);
    start(&mut a, "Zelda");
    frames(&mut a, 12);
    // The menu's button ejects for them.
    a.apply(Action::QuickMenu);
    settle(&mut a);
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    a.settle_habits();
    assert_eq!(a.shelf_stems()[..3], ["Zelda", "Wario", "Fusion"]);
    assert_eq!(played(d.path())[0], "12 gba/Zelda");
}

#[test]
fn down_leaves_the_played_games_for_the_first_letter() {
    let d = card();
    put_played(d.path(), "5 1 gba/Zelda\n9 1 gba/Fusion\n");
    let mut a = boot_with(d.path(), sorted(ShelfSort::LastPlayed));
    pick(&mut a, "Zelda");
    press(&mut a, Btn::Down);
    assert_eq!(a.selected_stem(), Some("Advance Wars"));
    press(&mut a, Btn::Down);
    assert_eq!(a.selected_stem(), Some("Emerald"));
    press(&mut a, Btn::Up);
    press(&mut a, Btn::Up);
    assert_eq!(a.selected_stem(), Some("Zelda"));
}
