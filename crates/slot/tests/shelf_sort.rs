//! Sort By: what was played is noted, and the shelves follow it.

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{tmp_root_with_carts, write_gb_cart, StubSnapshot};
use slot::app::{App, Phase};
use slot_gfx::{Draw, TexId};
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
    common::to_shelf(a, shelf);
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
fn the_row_has_four_values_kept_after_a_restart_and_the_game_at_the_centre_stays() {
    let d = card();
    put_played(d.path(), "60 1 gba/Zelda\n900 1 gba/Emerald\n");
    let mut a = boot_with(d.path(), SlotState::default());
    pick(&mut a, "Fusion");
    assert_eq!(a.shelf_stems(), BY_NAME);
    open_row(&mut a);
    let mut seen = Vec::new();
    for btn in [Btn::Right, Btn::Right, Btn::Right, Btn::Right, Btn::Left, Btn::Left] {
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
        (QuickValue::RecentlyAdded, BY_NAME.join(" ")),
        (QuickValue::Name, BY_NAME.join(" ")),
        (QuickValue::RecentlyAdded, BY_NAME.join(" ")),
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
    let from = Instant::now();
    let by = from + Duration::from_secs(10);
    while played(d.path()) != ["45 gba/Zelda"] {
        assert!(Instant::now() < by, "{:?}", played(d.path()));
        std::thread::sleep(Duration::from_millis(5));
        a.update(1.0 / 60.0);
    }
    frames(&mut a, 5);
    let waited = from.elapsed().as_secs() + 1;
    eject(&mut a);
    // The game was on the screen while the card was slow: those seconds count too.
    let could: Vec<_> = (0..=waited).map(|s| vec![format!("{} gba/Zelda", 50 + s)]).collect();
    assert!(could.contains(&played(d.path())), "{:?} after {waited} s", played(d.path()));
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
fn favorites_follow_and_recents_and_collections_do_not() {
    let d = card();
    let series = ["Golden Sun (France)", "Golden Sun - L'Age Perdu (France)"];
    for stem in series {
        std::fs::write(d.path().join(format!("Games/GBA/{stem}.gba")), [0u8; 0x100]).unwrap();
    }
    let text = format!("5 1 gb/Wario\n9 1 gba/Fusion\n2 1 gba/{}\n", series[1]);
    put_played(d.path(), &text);
    let old = BY_NAME.iter().chain(&series).map(|stem| format!("gba/{stem}\n")).collect::<String>();
    let added = format!("3 gba/Fusion\n2 gba/Apotris\n{old}gb/Tetris\ngb/Wario\n");
    std::fs::write(d.path().join("Config/added.txt"), added).unwrap();
    let both = vec![game(Platform::Gba, "Apotris"), game(Platform::Gba, "Fusion"), game(Platform::Gb, "Wario")];
    let recents = vec![game(Platform::Gba, "Apotris"), game(Platform::Gb, "Wario"), game(Platform::Gba, "Fusion")];
    std::fs::create_dir_all(d.path().join("Collections")).unwrap();
    for (name, body) in [
        ("Mix", "gba/Apotris\ngba/Fusion\ngb/Wario\n".to_string()),
        ("Golden Sun", format!("gba/{}\ngba/{}\n", series[0], series[1])),
    ] {
        std::fs::write(d.path().join(format!("Collections/{name}.txt")), body).unwrap();
    }
    let state = |sort| SlotState {
        show_recents: true,
        recents: recents.clone(),
        favorites: both.clone(),
        ..sorted(sort)
    };
    for sort in ShelfSort::ALL {
        let mut a = boot_with(d.path(), state(sort));
        let favorites = match sort {
            ShelfSort::Name => ["Apotris", "Fusion", "Wario"],
            ShelfSort::LastPlayed => ["Wario", "Fusion", "Apotris"],
            ShelfSort::PlayTime => ["Fusion", "Wario", "Apotris"],
            ShelfSort::Added => ["Fusion", "Apotris", "Wario"],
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
        go_to(&mut a, "Mix");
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
    let mut a = boot_with(d.path(), state);
    go_to(&mut a, "Favorites");
    assert_eq!(a.shelf_stems(), ["Fusion", "Apotris"]);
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

/// 21 h in Paris on August 12: the day before is 22 h of the 10th to 22 h of the 11th in UTC.
fn at_the_clock(root: &Path, state: SlotState, secs: i64) -> App {
    let state = SlotState { clock_set: true, language_picked: true, ..state };
    write_slot_state(root, &state).unwrap();
    let mut a = common::app_booting_at(root, secs).0;
    a.set_snapshot(StubSnapshot::boxed());
    a
}

#[test]
fn the_reason_goes_with_the_game_and_the_order() {
    std::env::set_var("SLOT_LANG", "en");
    let now = common::CLOCK_IS_SET;
    let d = card();
    put_played(d.path(), &format!("4000 {} gba/Zelda\n9000 0 gba/Fusion\n", now - 60));
    let mut a = at_the_clock(d.path(), sorted(ShelfSort::LastPlayed), now);
    for (stem, says) in [
        ("Zelda", "Played today"),
        ("Fusion", "Already played"),
        ("Emerald", "No play recorded"),
    ] {
        pick(&mut a, stem);
        assert_eq!(a.reason_text().as_deref(), Some(says), "{stem}");
    }
    drop(a);
    let mut a = at_the_clock(d.path(), sorted(ShelfSort::PlayTime), now);
    pick(&mut a, "Zelda");
    assert_eq!(a.reason_text().as_deref(), Some("1 h 06 played"));
    drop(a);
    let mut a = at_the_clock(d.path(), sorted(ShelfSort::Name), now);
    pick(&mut a, "Zelda");
    assert_eq!(a.reason_text(), None);
}

#[test]
fn the_day_is_the_one_of_the_players_city() {
    std::env::set_var("SLOT_LANG", "en");
    let now = common::CLOCK_IS_SET;
    let midnight = |zone: slot_store::Zone| {
        let local = zone.local(now);
        now - local.rem_euclid(86_400)
    };
    for city in ["Europe/Paris", "America/Los_Angeles", "Asia/Tokyo"] {
        let zone = slot_store::Zone::parse(city).unwrap();
        for (at, says) in [(midnight(zone), "Played today"), (midnight(zone) - 1, "Played yesterday")] {
            let d = card();
            put_played(d.path(), &format!("9 {at} gba/Zelda\n"));
            let state = SlotState { zone, ..sorted(ShelfSort::LastPlayed) };
            let mut a = at_the_clock(d.path(), state, now);
            pick(&mut a, "Zelda");
            assert_eq!(a.reason_text().as_deref(), Some(says), "{city}");
        }
    }
}

#[test]
fn a_game_just_played_says_it_before_the_card_has_it() {
    std::env::set_var("SLOT_LANG", "en");
    let d = card();
    put_played(d.path(), "60 1 gba/Zelda\n");
    let mut a = boot_with(d.path(), sorted(ShelfSort::PlayTime));
    let file = d.path().join("Config/played.txt");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir_all(file.join("in the way")).unwrap();
    play(&mut a, "Zelda", 60);
    assert_eq!(a.reason_text().as_deref(), Some("2 min played"));
}

#[test]
fn a_shelf_that_keeps_its_order_gives_no_reason() {
    let d = card();
    put_played(d.path(), "9 1 gba/Fusion\n");
    let fusion = vec![game(Platform::Gba, "Fusion")];
    let state = SlotState {
        show_recents: true,
        recents: fusion.clone(),
        favorites: fusion,
        ..sorted(ShelfSort::LastPlayed)
    };
    let mut a = boot_with(d.path(), state);
    go_to(&mut a, "Recents");
    assert_eq!(a.reason_text(), None);
    for shelf in ["Favorites", "Game Boy", "Game Boy Advance"] {
        go_to(&mut a, shelf);
        assert!(a.reason_text().is_some(), "{shelf}");
    }
}

#[test]
fn a_file_that_does_not_read_gives_no_reason() {
    let d = card();
    std::fs::create_dir_all(d.path().join("Config/played.txt/kept")).unwrap();
    let a = boot_with(d.path(), sorted(ShelfSort::LastPlayed));
    assert_eq!(a.reason_text(), None);
}

/// The faces of the title and of the reason as drawn: their `y` and opacity.
fn words(a: &App) -> [Option<(f32, f32)>; 2] {
    let mut out = Vec::new();
    a.draw(&mut out);
    [900, 902].map(|face| {
        out.iter().find_map(|d| match *d {
            Draw::Tex { tex, y, alpha, .. } if tex == TexId::from_raw(face) => Some((y, alpha)),
            _ => None,
        })
    })
}

#[test]
fn the_reason_is_drawn_with_the_title_or_without_and_by_name_the_title_has_not_moved() {
    let rest = slot_ui::slot_name_y(slot_ui::Canvas::FRAMED) + slot_ui::HINT_H as f32;
    let title_rest = rest - slot_ui::TITLE_LINE_H as f32;
    let settled = |show_titles, reason| {
        let d = card();
        let mut a = boot_with(d.path(), SlotState { show_titles, ..SlotState::default() });
        a.set_shelf_title_face(TexId::from_raw(900), 120, slot_ui::TITLE_LINE_H);
        a.set_shelf_platform_face(TexId::from_raw(901), 80, slot_ui::TITLE_LINE_H);
        a.set_shelf_reason_face(reason);
        // While the shelf says its name, neither is there.
        a.update(0.1);
        assert_eq!(words(&a).map(|w| w.map_or(0.0, |w| w.1)), [0.0; 2]);
        (0..4).for_each(|_| settle(&mut a));
        words(&a)
    };
    let reason = Some((TexId::from_raw(902), 90, 28));
    assert_eq!(settled(true, None), [Some((title_rest, 1.0)), None]);
    let [title, under] = settled(true, reason);
    let (title, under) = (title.expect("no title"), under.expect("no reason"));
    assert!(title.0 < title_rest && title.0 < under.0, "{title:?} {under:?}");
    assert_eq!((title.1, under.1), (1.0, 1.0));
    assert_eq!(settled(false, reason), [None, Some(under)]);
}

/// Hidden on another console, and played longer there, while it is in the slot here: it leaves its
/// shelf once it is ejected, and its time is counted until then.
#[test]
fn a_sync_leaves_the_game_in_the_slot_on_its_shelf() {
    let d = card();
    let mut a = boot_with(d.path(), sorted(ShelfSort::LastPlayed));
    start(&mut a, "Zelda");
    // The start is written by a thread: it must not land over what the sync brings below.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !played(d.path()).iter().any(|l| l.ends_with("gba/Zelda")) {
        assert!(std::time::Instant::now() < deadline, "the start was never written");
        a.tick_ms(1);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    std::fs::write(d.path().join("Config/visibility.txt"), "game=gba/Zelda\n").unwrap();
    put_played(d.path(), "500 1790000000 gba/Fusion\n100 0 gba/Zelda\n");
    a.reload_synced();
    settle(&mut a);
    assert_eq!(a.seated_cart().map(|c| c.stem.as_str()), Some("Zelda"));
    a.apply(Action::Eject);
    settle(&mut a);
    settle(&mut a);
    assert!(a.seated_cart().is_none());
    a.tick_ms(1);
    assert!(!a.shelf_stems().contains(&"Zelda"), "{:?}", a.shelf_stems());
    assert_eq!(a.shelf_stems()[0], "Fusion");
}
