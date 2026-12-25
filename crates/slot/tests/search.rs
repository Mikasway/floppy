//! Finding a game from the menu: what is found, where it opens, and what never shows.

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::through as press;
use slot::app::App;
use slot::search::{HINT, NOTHING};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, KidMode, Platform, Recent, ShelfMode, SlotState, Visibility};
use slot_ui::{Draw, NetLine, QuickRow, TexId};
use tempfile::TempDir;

const KART: &str = "Mario Kart - Super Circuit (Europe)";
const GOLF: &str = "Mario Golf (USA)";
const ZELDA: &str = "Zelda (Europe)";
const LAND: &str = "Super Mario Land (World)";

/// Two consoles; Zelda is on both, under one name.
fn card() -> TempDir {
    let d = common::tmp_root_with_carts(&[KART, GOLF, ZELDA, "Apotris"]);
    common::write_gb_cart(&d, LAND, "MARIOLAND");
    common::write_gb_cart(&d, ZELDA, "ZELDA");
    d
}

fn game(platform: Platform, stem: &str) -> Recent {
    Recent {
        platform,
        stem: stem.into(),
    }
}

fn boot(root: &Path, state: SlotState) -> App {
    let state = SlotState {
        clock_set: true,
        ..state
    };
    write_slot_state(root, &state).unwrap();
    App::boot(root)
}

fn hide(root: &Path, lines: &str) {
    std::fs::create_dir_all(root.join("Config")).unwrap();
    std::fs::write(root.join("Config/visibility.txt"), lines).unwrap();
}

fn open_keyboard(a: &mut App) {
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::Search.position(&a.hidden_rows()) {
        press(a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::Search));
    press(a, Btn::A);
    assert!(a.keyboard().is_some());
}

/// Moves over the keys to `c` and presses it, as a hand does.
fn type_char(a: &mut App, c: char) {
    if c == ' ' {
        return press(a, Btn::X);
    }
    for _ in 0..5 {
        for _ in 0..11 {
            let kb = a.keyboard().unwrap();
            if kb.label(kb.rows()[kb.row()][kb.col()]) == c.to_string() {
                return press(a, Btn::A);
            }
            press(a, Btn::Right);
        }
        press(a, Btn::Down);
    }
    panic!("no key for {c}");
}

fn type_text(a: &mut App, text: &str) {
    text.chars().for_each(|c| type_char(a, c));
}

fn look_for(a: &mut App, text: &str) {
    open_keyboard(a);
    type_text(a, text);
    press(a, Btn::Start);
}

fn rows(a: &App) -> Vec<(String, String)> {
    let count = a.search().place().map_or(0, |p| p.0);
    let rows = a.search().rows(0, count);
    rows.into_iter().map(|r| (r.title, r.place)).collect()
}

fn titles(a: &App) -> Vec<String> {
    rows(a).into_iter().map(|r| r.0).collect()
}

fn shown(a: &App) -> (String, String) {
    assert_eq!(a.quick_menu(), None, "the menu is still there");
    assert!(a.keyboard().is_none());
    assert!(a.seated_cart().is_none(), "a game was started");
    (
        a.shelf_key(),
        a.selected_stem().unwrap_or_default().to_string(),
    )
}

fn on(shelf: &str, stem: &str) -> (String, String) {
    (shelf.to_string(), stem.to_string())
}

fn key_of(platform: Platform) -> String {
    let d = card();
    let mut a = boot(d.path(), SlotState::default());
    look_for(
        &mut a,
        if platform == Platform::Gb {
            "land"
        } else {
            "golf"
        },
    );
    a.shelf_key()
}

#[test]
fn menu_then_a_opens_the_keyboard_and_y_gives_the_menu_back() {
    let d = card();
    let mut a = boot(d.path(), SlotState::default());
    a.apply(Action::QuickMenu);
    press(&mut a, Btn::A);
    let kb = a.keyboard().expect("the search is the first row");
    assert_eq!(
        (kb.title(), kb.subtitle(), &*kb.text()),
        ("Search", Some(HINT), "")
    );
    press(&mut a, Btn::Y);
    assert!(a.keyboard().is_none());
    assert_eq!(a.quick_menu(), Some(QuickRow::Search));
}

#[test]
fn a_found_game_shows_on_its_console_shelf_and_does_not_start() {
    let d = card();
    // Both are Recents and favorites too: found once, and shown on their console's shelf.
    let both = vec![game(Platform::Gba, KART), game(Platform::Gb, LAND)];
    let state = SlotState {
        recents: both.clone(),
        favorites: both,
        ..SlotState::default()
    };
    let mut a = boot(d.path(), state);
    look_for(&mut a, "mario");
    assert_eq!(
        titles(&a),
        ["Mario Golf", "Mario Kart Super Circuit", "Super Mario Land"]
    );
    press(&mut a, Btn::Up);
    press(&mut a, Btn::A);
    assert_eq!(shown(&a), (key_of(Platform::Gb), LAND.to_string()));
    for _ in 0..90 {
        a.update(1.0 / 60.0);
    }
    shown(&a);
}

#[test]
fn one_name_on_two_consoles_is_two_rows_each_at_its_place() {
    for (downs, platform) in [(0, Platform::Gba), (1, Platform::Gb)] {
        let d = card();
        let mut a = boot(d.path(), SlotState::default());
        look_for(&mut a, "zelda");
        let place = |p: Platform| ("Zelda".to_string(), p.name().to_string());
        assert_eq!(rows(&a), [place(Platform::Gba), place(Platform::Gb)]);
        for _ in 0..downs {
            press(&mut a, Btn::Down);
        }
        press(&mut a, Btn::A);
        assert_eq!(shown(&a), (key_of(platform), ZELDA.to_string()));
    }
}

#[test]
fn two_versions_of_a_game_name_their_region() {
    let d = common::tmp_root_with_carts(&["Wario (Europe)", "Wario (USA)"]);
    let mut a = boot(d.path(), SlotState::default());
    look_for(&mut a, "wario");
    let places: Vec<String> = rows(&a).into_iter().map(|r| r.1).collect();
    assert_eq!(
        places,
        [
            "Game Boy Advance \u{b7} Europe",
            "Game Boy Advance \u{b7} USA"
        ]
    );
}

#[test]
fn a_single_game_opens_the_shelf_at_once() {
    let d = card();
    let mut a = boot(d.path(), SlotState::default());
    look_for(&mut a, "kart");
    assert_eq!(shown(&a), (key_of(Platform::Gba), KART.to_string()));
}

#[test]
fn nothing_typed_does_nothing_and_nothing_found_stays_on_the_keyboard() {
    let d = card();
    let mut a = boot(d.path(), SlotState::default());
    open_keyboard(&mut a);
    for text in ["", "  "] {
        type_text(&mut a, text);
        press(&mut a, Btn::Start);
        let kb = a.keyboard().unwrap();
        assert_eq!((kb.subtitle(), kb.alert()), (Some(HINT), false), "{text:?}");
    }
    for _ in 0..2 {
        press(&mut a, Btn::B);
    }
    type_text(&mut a, "qq");
    // Twice: the hint still comes back after a second refusal.
    for _ in 0..2 {
        press(&mut a, Btn::Start);
        let kb = a.keyboard().unwrap();
        assert_eq!(
            (kb.subtitle(), kb.alert(), &*kb.text()),
            (Some(NOTHING), true, "qq")
        );
    }
    press(&mut a, Btn::Left);
    assert_eq!(
        a.keyboard().unwrap().subtitle(),
        Some(NOTHING),
        "only typing takes it away"
    );
    press(&mut a, Btn::B);
    let kb = a.keyboard().unwrap();
    assert_eq!(
        (kb.subtitle(), kb.alert(), &*kb.text()),
        (Some(HINT), false, "q")
    );
}

#[test]
fn b_goes_back_to_the_keyboard_with_the_text() {
    let d = card();
    let mut a = boot(d.path(), SlotState::default());
    look_for(&mut a, "mario");
    press(&mut a, Btn::B);
    assert_eq!(a.keyboard().unwrap().text(), "mario");
    assert!(!a.search().list_open());
    press(&mut a, Btn::Start);
    assert_eq!(titles(&a).len(), 3);
}

#[test]
fn the_list_goes_round_and_pages() {
    let stems: Vec<String> = (10..30).map(|i| format!("Game {i}")).collect();
    let d = common::tmp_root_with_carts(&stems.iter().map(String::as_str).collect::<Vec<_>>());
    let mut a = boot(d.path(), SlotState::default());
    look_for(&mut a, "game");
    let at = |a: &App| a.search().place().unwrap().1;
    for (btn, want) in [
        (Btn::Up, 19),
        (Btn::Down, 0),
        (Btn::R1, 6),
        (Btn::R1, 12),
        (Btn::R1, 18),
        (Btn::R1, 19),
        (Btn::L1, 13),
    ] {
        press(&mut a, btn);
        assert_eq!(at(&a), want, "{btn:?}");
    }
    // Held, the bar runs down the list as in the menus.
    a.apply(Action::GbaDown(Btn::Up));
    let end = a.now() + 700;
    while a.now() < end {
        a.tick_ms(a.now() + 25);
    }
    a.apply(Action::GbaUp(Btn::Up));
    assert!((1..11).contains(&at(&a)), "{}", at(&a));
}

/// Every game a player comes to with L1 / R1 and L2 / R2.
fn walked(a: &mut App) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    for _ in 0..12 {
        a.apply(Action::NextShelf);
        for _ in 0..6 {
            a.apply(Action::NextCollection);
            seen.extend(a.shelf_stems().into_iter().map(str::to_string));
        }
    }
    seen
}

/// Every game the search shows, one letter or figure after another.
fn searched(root: &Path, all: &[&str]) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    for stem in all {
        let mut a = App::boot(root);
        let word = stem.split([' ', '(']).next().unwrap().to_lowercase();
        look_for(&mut a, &word);
        match a.search().list_open() {
            true => {
                let count = a.search().place().unwrap().0;
                for _ in 0..count {
                    seen.insert(a.search().chosen().unwrap().stem);
                    press(&mut a, Btn::Down);
                }
            }
            false if a.keyboard().is_none() => {
                seen.insert(a.selected_stem().unwrap().to_string());
            }
            false => {}
        }
    }
    seen
}

#[test]
fn the_search_shows_what_the_wall_shows_and_never_more() {
    const ARIA: &str = "Castlevania - Aria of Sorrow (Europe)";
    const HOD: &str = "Castlevania - Harmony of Dissonance (Europe)";
    let all = [KART, GOLF, ZELDA, LAND, "Apotris", ARIA, HOD];
    let own = key_of(Platform::Gba);
    let hidden = [
        String::new(),
        format!("game=gba/{KART}\n"),
        format!("shelf={own}\n"),
        "shelf=favorites\n".to_string(),
        format!("shelf={own}\nshelf=favorites\n"),
        format!("shelf={own}\nshelf=recents\n"),
    ];
    let mut sizes = BTreeSet::new();
    for shelf_mode in [ShelfMode::All, ShelfMode::Collections] {
        for lines in &hidden {
            let d = card();
            for stem in [ARIA, HOD] {
                std::fs::write(common::rom_path(&d, stem), vec![0u8; 0x100]).unwrap();
            }
            hide(d.path(), lines);
            std::fs::write(d.path().join("Config/series.txt"), "Castlevania\n").unwrap();
            let state = SlotState {
                shelf_mode,
                recents: vec![game(Platform::Gba, GOLF)],
                favorites: vec![game(Platform::Gba, "Apotris")],
                ..SlotState::default()
            };
            let mut a = boot(d.path(), state);
            let wall = walked(&mut a);
            drop(a);
            assert_eq!(searched(d.path(), &all), wall, "{shelf_mode:?}, {lines:?}");
            sizes.insert(wall.len());
        }
    }
    assert!(sizes.len() > 3, "the walls are all alike: {sizes:?}");
}

#[test]
fn a_hidden_game_and_a_hidden_shelf_are_not_even_counted() {
    let d = card();
    let own = key_of(Platform::Gb);
    hide(d.path(), &format!("game=gba/{KART}\nshelf={own}\n"));
    assert!(Visibility::load(d.path()).shelf_hidden(&own));
    let mut a = boot(d.path(), SlotState::default());
    open_keyboard(&mut a);
    // Three games answer to "mario": the only one left opens at once.
    type_text(&mut a, "mario");
    press(&mut a, Btn::Start);
    assert_eq!(shown(&a), (key_of(Platform::Gba), GOLF.to_string()));
    look_for(&mut a, "kart");
    assert_eq!(a.keyboard().unwrap().subtitle(), Some(NOTHING));
}

#[test]
fn a_game_of_a_hidden_shelf_shows_in_the_favorites_that_hold_it() {
    let d = card();
    hide(d.path(), &format!("shelf={}\n", key_of(Platform::Gb)));
    let state = SlotState {
        favorites: vec![game(Platform::Gb, LAND)],
        ..SlotState::default()
    };
    let mut a = boot(d.path(), state);
    look_for(&mut a, "land");
    assert_eq!(shown(&a), on("favorites", LAND));
}

#[test]
fn kid_mode_has_no_search() {
    for kid_mode in [KidMode::Shelves, KidMode::OneShelf] {
        let d = card();
        let state = SlotState {
            kid_mode,
            ..SlotState::default()
        };
        let mut a = boot(d.path(), state);
        assert!(a.kid_locked());
        a.apply(Action::QuickMenu);
        press(&mut a, Btn::A);
        assert_eq!(a.quick_menu(), None, "{kid_mode:?}");
        assert!(a.keyboard().is_none(), "{kid_mode:?}");
    }
}

fn faces(a: &mut App) {
    let face = (TexId::from_raw(7), 100, 48);
    let count = a.search().place().unwrap().0;
    let line = NetLine {
        label: [face; 2],
        cuts: Default::default(),
        value: None,
        lock: false,
        bars: None,
    };
    a.set_search_faces(slot::search::Faces {
        lines: vec![line; count],
        legends: None,
    });
}

fn row_x(a: &App) -> f32 {
    let mut out = Vec::new();
    a.draw(&mut out);
    let x = out.iter().find_map(|d| match d {
        Draw::Tex { x, tex, .. } if *tex == TexId::from_raw(7) => Some(*x),
        _ => None,
    });
    x.expect("no row drawn")
}

/// What a sync brings back is the lists; the collections' shelves are put up again.
#[test]
fn a_sync_under_the_open_list_moves_nothing_in_it() {
    let d = common::tmp_root_with_carts(&[KART, GOLF, "Castlevania A", "Castlevania B"]);
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(
        d.path().join("Config/series.txt"),
        "Castlevania\nFinished Games\n",
    )
    .unwrap();
    let mut a = boot(d.path(), SlotState::default());
    look_for(&mut a, "mario");
    let mut theirs = slot_store::read_slot_state(d.path());
    theirs.finished = vec![
        game(Platform::Gba, "Castlevania A"),
        game(Platform::Gba, KART),
    ];
    theirs.favorites = vec![game(Platform::Gba, GOLF)];
    write_slot_state(d.path(), &theirs).unwrap();
    a.reload_synced();
    a.update(1.0 / 60.0);
    assert_eq!(titles(&a).len(), 2);
    press(&mut a, Btn::A);
    assert_eq!(shown(&a), (key_of(Platform::Gba), GOLF.to_string()));
}

#[test]
fn a_game_gone_under_the_open_list_shakes_it_and_the_others_still_open() {
    let d = card();
    let mut a = boot(d.path(), SlotState::default());
    look_for(&mut a, "mario");
    faces(&mut a);
    let still = row_x(&a);
    // Golf leaves the card, and a new game comes before Kart: every place on the shelf moves.
    std::fs::remove_file(common::rom_path(&d, GOLF)).unwrap();
    std::fs::write(common::rom_path(&d, "Aaa"), vec![0u8; 0x100]).unwrap();
    a.queue_rescan(slot_store::scan(d.path()).unwrap());
    a.tick_ms(a.now() + 25);
    press(&mut a, Btn::A);
    assert!(a.search().list_open(), "the list went away");
    assert_eq!(a.quick_menu(), Some(QuickRow::Search));
    let now = a.now();
    assert!(a.refusal_active(now));
    let moved = (0..12).any(|_| {
        a.tick_ms(a.now() + 25);
        row_x(&a) != still
    });
    assert!(moved, "nothing shows the refusal");
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    assert_eq!(shown(&a), (key_of(Platform::Gba), KART.to_string()));
}

#[test]
fn every_game_gone_under_the_keyboard_finds_nothing() {
    let d = card();
    let mut a = boot(d.path(), SlotState::default());
    open_keyboard(&mut a);
    type_text(&mut a, "mario");
    a.queue_rescan(Vec::new());
    a.tick_ms(a.now() + 25);
    press(&mut a, Btn::Start);
    assert_eq!(a.keyboard().unwrap().subtitle(), Some(NOTHING));
}
