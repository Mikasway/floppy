//! Y held on the shelf puts a game in the player's collections, and each has its shelf.

mod common;

use std::path::Path;

use common::{tmp_root_with_carts, write_gb_cart};
use slot::app::{App, Phase};
use slot_input::{Action, Btn, FAVORITE_HOLD_MS, LIFT_HOLD_MS};
use slot_store::{
    write_slot_state, KidMode, Platform, Recent, ShelfMode, SlotState, WallpaperPick,
    COLLECTIONS_MAX, COLLECTION_BYTES_MAX, COLLECTION_LETTERS,
};
use slot_ui::{QuickRow, Toast};
use tempfile::TempDir;

fn put(root: &Path, file: &str, text: impl AsRef<[u8]>) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn text(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join("Collections").join(format!("{name}.txt"))).unwrap_or_default()
}

fn game(stem: &str) -> Recent {
    Recent { platform: Platform::Gba, stem: stem.into() }
}

fn card() -> TempDir {
    let d = tmp_root_with_carts(&["Alpha", "Bravo", "Charlie"]);
    write_gb_cart(&d, "Catrap", "CATRAP");
    d
}

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    App::boot(root)
}

/// Only the collections on the row, so that R1 goes through each of them.
fn row_of_collections() -> SlotState {
    SlotState { shelf_mode: ShelfMode::Collections, favorites: vec![game("Alpha")], ..SlotState::default() }
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn settle(a: &mut App) {
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
}

fn hold_y(a: &mut App) {
    common::hold(a, Btn::Y, FAVORITE_HOLD_MS);
}

/// The open list: name, count, ticked.
fn rows(a: &App) -> Vec<(String, Option<usize>, Option<bool>)> {
    let (rows, _) = a.tick_list_view().expect("the list is open");
    rows.into_iter().map(|r| (r.label, r.count, r.on)).collect()
}

fn row(name: &str, count: usize, on: bool) -> (String, Option<usize>, Option<bool>) {
    (name.into(), Some(count), Some(on))
}

fn new_row() -> (String, Option<usize>, Option<bool>) {
    ("New Collection".into(), None, None)
}

fn at(a: &App) -> usize {
    a.tick_list_view().expect("the list is open").1
}

fn closed(a: &App) -> bool {
    a.tick_list_view().is_none() && matches!(a.phase(), Phase::Shelf)
}

fn go_to(a: &mut App, key: &str) {
    for _ in 0..80 {
        if a.shelf_key() == key {
            return;
        }
        common::through(a, Btn::R1);
    }
    panic!("no {key} shelf");
}

fn keys(a: &mut App, step: Btn) -> Vec<String> {
    let mut seen = Vec::new();
    while !seen.contains(&a.shelf_key()) {
        seen.push(a.shelf_key());
        common::through(a, step);
    }
    seen
}

fn select(a: &mut App, stem: &str) {
    for _ in 0..12 {
        if a.selected_stem() == Some(stem) {
            return;
        }
        press(a, Btn::Right);
        settle(a);
    }
    panic!("no {stem} on {}", a.shelf_key());
}

fn key(a: &mut App, label: &str) {
    for _ in 0..a.keyboard().unwrap().rows().len() {
        let kb = a.keyboard().unwrap();
        let caps = kb.rows()[kb.row()];
        if let Some(col) = caps.iter().position(|cap| kb.label(*cap) == label) {
            while a.keyboard().unwrap().col() != col {
                press(a, Btn::Right);
            }
            return press(a, Btn::A);
        }
        press(a, Btn::Down);
    }
    panic!("no key {label}");
}

fn write(a: &mut App, text: &str) {
    for ch in text.chars() {
        match ch {
            ' ' => press(a, Btn::X),
            c => key(a, &c.to_string()),
        }
    }
}

/// Down to the last row, then A.
fn open_keyboard(a: &mut App) {
    press(a, Btn::Up);
    assert_eq!(at(a), rows(a).len() - 1);
    press(a, Btn::A);
    assert!(a.keyboard().is_some());
}

#[test]
fn y_held_makes_a_first_collection_with_the_game_in_front() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState { favorites: vec![game("Alpha")], ..SlotState::default() });
    go_to(&mut a, "gba");
    select(&mut a, "Bravo");
    hold_y(&mut a);
    assert_eq!(rows(&a), [new_row()]);
    assert!(!a.is_favorite(Platform::Gba, "Bravo"), "held, it is no favorite");
    assert!(!d.path().join("Collections").exists(), "a look made a folder");
    press(&mut a, Btn::A);
    write(&mut a, "rpg du soir");
    press(&mut a, Btn::Start);
    assert!(a.keyboard().is_none());
    assert_eq!((rows(&a), at(&a)), (vec![row("rpg du soir", 1, true), new_row()], 0));
    assert_eq!(text(d.path(), "rpg du soir"), "gba/Bravo\n");
    press(&mut a, Btn::B);
    assert!(closed(&a));
    assert_eq!(a.shelf_key(), "gba", "the shelf in front has not moved");
    go_to(&mut a, "favorites");
    assert_eq!(keys(&mut a, Btn::R2), ["favorites", "collection/rpg du soir"]);
    common::through(&mut a, Btn::R2);
    assert_eq!((a.shelf_platform_name(), a.shelf_stems()), (Some("rpg du soir"), vec!["Bravo"]));
}

#[test]
fn a_short_y_is_still_the_favorite_and_the_wait_is_that_of_x() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    let stem = a.selected_stem().unwrap().to_string();
    common::hold(&mut a, Btn::Y, LIFT_HOLD_MS - 1);
    assert!(closed(&a));
    assert!(a.is_favorite(Platform::Gba, &stem));
    common::hold(&mut a, Btn::Y, LIFT_HOLD_MS);
    assert!(a.tick_list_view().is_some());
    assert!(a.is_favorite(Platform::Gba, &stem));
}

#[test]
fn a_ticks_and_unticks_and_the_list_stays_open() {
    let d = card();
    put(d.path(), "Collections/Courses.txt", "gba/Alpha\ngba/Gone\n");
    put(d.path(), "Collections/Été.txt", "gb/Catrap\n");
    let mut a = boot_with(d.path(), row_of_collections());
    go_to(&mut a, "favorites");
    hold_y(&mut a);
    assert_eq!(rows(&a), [row("Courses", 1, true), row("Été", 1, false), new_row()], "a game not on the card is not counted");
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    assert_eq!((rows(&a)[1].clone(), at(&a)), (row("Été", 2, true), 1));
    assert_eq!(text(d.path(), "Été"), "gb/Catrap\ngba/Alpha\n");
    press(&mut a, Btn::Up);
    press(&mut a, Btn::A);
    assert_eq!(rows(&a)[0], row("Courses", 0, false));
    assert_eq!(text(d.path(), "Courses"), "gba/Gone\n");
    a.apply(Action::QuickMenu);
    assert!(closed(&a));
    // Consoles together, in the order they came; the empty one has no shelf and stays in the list.
    assert_eq!(keys(&mut a, Btn::R1), ["favorites", "collection/Été"]);
    go_to(&mut a, "collection/Été");
    assert_eq!(a.shelf_stems(), ["Catrap", "Alpha"]);
    drop(a);
    let mut a = App::boot(d.path());
    go_to(&mut a, "collection/Été");
    assert_eq!(a.shelf_stems(), ["Catrap", "Alpha"], "the same at the next start");
}

/// The shelf goes away under its own list, which stays on the game.
#[test]
fn the_last_game_taken_out_of_the_shelf_in_front() {
    let d = card();
    put(d.path(), "Collections/Mix.txt", "gba/Bravo\n");
    let mut a = boot_with(d.path(), row_of_collections());
    go_to(&mut a, "collection/Mix");
    hold_y(&mut a);
    press(&mut a, Btn::A);
    assert_eq!(rows(&a), [row("Mix", 0, false), new_row()]);
    assert_eq!(a.shelf_key(), "favorites");
    press(&mut a, Btn::A);
    assert_eq!(text(d.path(), "Mix"), "gba/Bravo\n", "put back: the list is still about it");
    press(&mut a, Btn::B);
    assert!(closed(&a));
}

/// One game of every console, PSP and ports with them, which slot does not play itself.
#[test]
fn every_console_goes_in_a_collection() {
    for platform in Platform::ALL {
        let d = tmp_root_with_carts(&[]);
        let ext = if platform == Platform::Ps1 { "iso" } else { platform.extensions()[0] };
        put(d.path(), &format!("Games/{}/Jeu.{ext}", platform.dir_name()), vec![0u8; 0x200]);
        put(d.path(), "Collections/Mix.txt", "");
        let mut a = boot_with(d.path(), SlotState { shelf_mode: ShelfMode::All, ..SlotState::default() });
        assert_eq!(a.selected_stem(), Some("Jeu"), "{platform:?}");
        hold_y(&mut a);
        press(&mut a, Btn::A);
        assert_eq!(rows(&a), [row("Mix", 1, true), new_row()], "{platform:?}");
        assert_eq!(text(d.path(), "Mix"), format!("{}/Jeu\n", platform.dir_name().to_lowercase()));
        press(&mut a, Btn::B);
        let mut a = boot_with(d.path(), row_of_collections());
        go_to(&mut a, "collection/Mix");
        assert_eq!((a.shelf_key().as_str(), a.shelf_stems()), ("collection/Mix", vec!["Jeu"]), "{platform:?}");
        hold_y(&mut a);
        press(&mut a, Btn::A);
        assert_eq!(text(d.path(), "Mix"), "", "{platform:?}");
    }
}

#[test]
fn a_name_that_cannot_be_stays_at_the_keyboard_and_says_why() {
    let d = card();
    put(d.path(), "Collections/Mix.txt", "gba/Alpha\n");
    let mut a = boot_with(d.path(), SlotState::default());
    hold_y(&mut a);
    open_keyboard(&mut a);
    let says = |a: &App| a.keyboard().unwrap().subtitle().unwrap().to_string();
    assert_eq!(says(&a), "START creates the collection");
    press(&mut a, Btn::Start);
    assert_eq!(says(&a), "Name not allowed");
    write(&mut a, "mi");
    assert_eq!(says(&a), "START creates the collection", "told off no more once it changes");
    write(&mut a, "x");
    press(&mut a, Btn::Start);
    assert_eq!(says(&a), "Name already taken");
    write(&mut a, "te ");
    press(&mut a, Btn::Start);
    assert!(a.keyboard().is_none());
    assert_eq!(rows(&a).len(), 3);
    assert!(d.path().join("Collections/mixte.txt").is_file(), "the space at the end is not in the name");
    assert_eq!(text(d.path(), "Mix"), "gba/Alpha\n");
}

#[test]
fn a_name_stops_at_forty_letters() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    hold_y(&mut a);
    press(&mut a, Btn::A);
    write(&mut a, &"a".repeat(COLLECTION_LETTERS + 2));
    press(&mut a, Btn::Start);
    assert_eq!(rows(&a)[0].0, "a".repeat(COLLECTION_LETTERS));
}

#[test]
fn past_the_last_collection_the_new_one_is_refused() {
    let d = card();
    for i in 0..COLLECTIONS_MAX {
        put(d.path(), &format!("Collections/n{i:02}.txt"), "gba/Alpha\n");
    }
    let mut a = boot_with(d.path(), SlotState::default());
    hold_y(&mut a);
    assert_eq!(rows(&a).len(), COLLECTIONS_MAX + 1);
    press(&mut a, Btn::R1);
    assert_eq!(at(&a), 6);
    press(&mut a, Btn::L1);
    press(&mut a, Btn::Up);
    press(&mut a, Btn::A);
    assert!(a.keyboard().is_none() && a.refusal_active(a.now()));
}

/// A folder where the file is: it neither reads nor is written.
#[test]
fn the_card_that_refuses_changes_nothing_and_says_so() {
    let d = card();
    put(d.path(), "Collections/Mix.txt", "gba/Alpha\n");
    let mut a = boot_with(d.path(), row_of_collections());
    go_to(&mut a, "favorites");
    hold_y(&mut a);
    let path = d.path().join("Collections/Mix.txt");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    press(&mut a, Btn::A);
    assert_eq!((rows(&a)[0].clone(), a.toast()), (row("Mix", 1, true), Some(Toast::CardUnwritable)));
    press(&mut a, Btn::B);
    go_to(&mut a, "collection/Mix");

    let d = card();
    put(d.path(), "Collections", "a file where the folder should be");
    let mut a = boot_with(d.path(), SlotState::default());
    hold_y(&mut a);
    press(&mut a, Btn::A);
    write(&mut a, "mix");
    press(&mut a, Btn::Start);
    let kb = a.keyboard().expect("still at the keyboard");
    assert_eq!((kb.text().as_str(), kb.subtitle()), ("mix", Some("Collection not saved")));
}

#[test]
fn a_file_that_does_not_read_is_absent_and_left_alone() {
    let d = card();
    put(d.path(), "Collections/Gros.txt", "x".repeat(COLLECTION_BYTES_MAX + 1));
    put(d.path(), "Collections/Mix.txt", "gba/Alpha\n");
    let mut a = boot_with(d.path(), row_of_collections());
    assert_eq!(keys(&mut a, Btn::R1).iter().filter(|k| k.starts_with("collection/")).count(), 1);
    hold_y(&mut a);
    assert_eq!(rows(&a).len(), 2);
    assert_eq!(text(d.path(), "Gros").len(), COLLECTION_BYTES_MAX + 1);
}

/// Hidden, it leaves the shelf and not the file; shown again, it is back in its place.
#[test]
fn a_hidden_game_keeps_its_place() {
    let d = card();
    put(d.path(), "Collections/Mix.txt", "gba/Charlie\ngba/Bravo\ngba/Alpha\n");
    put(d.path(), "Config/visibility.txt", "game=gba/Bravo\n");
    let mut a = boot_with(d.path(), row_of_collections());
    go_to(&mut a, "collection/Mix");
    assert_eq!(a.shelf_stems(), ["Charlie", "Alpha"]);
    hold_y(&mut a);
    assert_eq!(rows(&a)[0], row("Mix", 2, true));
    press(&mut a, Btn::A);
    press(&mut a, Btn::A);
    assert_eq!(text(d.path(), "Mix"), "gba/Bravo\ngba/Alpha\ngba/Charlie\n");
    put(d.path(), "Config/visibility.txt", "");
    let mut a = boot_with(d.path(), row_of_collections());
    go_to(&mut a, "collection/Mix");
    assert_eq!(a.shelf_stems(), ["Bravo", "Alpha", "Charlie"]);
}

/// Named as a shelf slot once made, or as one of its own, a collection is a collection like another.
#[test]
fn a_collection_comes_after_favorites_by_name_and_mixes_with_no_shelf_of_the_same_name() {
    let d = tmp_root_with_carts(&["Super Mario Advance", "Mario Kart", "Alpha"]);
    for (name, body) in [("Mario", "gba/Alpha\n"), ("Completed", "gba/Alpha\n"), ("Favorites", "gba/Mario Kart\n")] {
        put(d.path(), &format!("Collections/{name}.txt"), body);
    }
    for name in ["Mario", "Finished Games", "Favorites"] {
        put(d.path(), &format!("Wallpapers/Collections/{name}.png"), "png");
    }
    let state = SlotState { finished: vec![game("Alpha")], wallpaper: WallpaperPick::None, ..row_of_collections() };
    let mut a = boot_with(d.path(), state);
    go_to(&mut a, "favorites");
    assert_eq!(keys(&mut a, Btn::R1), ["favorites", "collection/Completed", "collection/Favorites", "collection/Mario"]);
    let behind = [
        ("collection/Mario", Some("Collections/Mario.png")),
        ("collection/Completed", None),
        ("collection/Favorites", Some("Collections/Favorites.png")),
        ("favorites", None),
    ];
    for (shelf, picture) in behind {
        go_to(&mut a, shelf);
        assert_eq!(a.shown_wallpaper().as_deref(), picture, "{shelf}");
    }
    go_to(&mut a, "collection/Mario");
    assert_eq!(a.shelf_stems(), ["Alpha"]);
    a.flush_state();
    assert_eq!(text(d.path(), "Mario"), "gba/Alpha\n");
}

#[test]
fn the_finished_files_of_before_are_ignored_and_left_there() {
    let d = card();
    let old = [("Finished Games", "gba/Alpha\n"), ("Jeux terminés", "gba/Bravo\n"), ("order", "Mix\n")];
    for (name, body) in old {
        put(d.path(), &format!("Collections/{name}.txt"), body);
    }
    put(d.path(), "Collections/Mix.txt", "gba/Alpha\n");
    let mut a = boot_with(d.path(), row_of_collections());
    hold_y(&mut a);
    assert_eq!(rows(&a).len(), 2);
    press(&mut a, Btn::B);
    a.flush_state();
    for (name, body) in old {
        assert_eq!(text(d.path(), name), body);
    }
}

#[test]
fn a_child_sees_the_same_wall_and_has_no_list() {
    let d = card();
    for mode in [ShelfMode::All, ShelfMode::Collections] {
        let state = SlotState { shelf_mode: mode, kid_mode: KidMode::Shelves, ..row_of_collections() };
        let walls = |a: &mut App| {
            let mut all = keys(a, Btn::R1);
            for shelf in all.clone() {
                go_to(a, &shelf);
                all.extend(keys(a, Btn::R2));
            }
            all.sort();
            all.dedup();
            all
        };
        let _ = std::fs::remove_file(d.path().join("Collections/Mix.txt"));
        let before = walls(&mut boot_with(d.path(), state.clone()));
        put(d.path(), "Collections/Mix.txt", "gba/Alpha\n");
        // Left on it by the parent.
        let left = SlotState { shelf: Some("collection/Mix".into()), shelf_cart: Some(game("Alpha")), ..state };
        let mut a = boot_with(d.path(), left);
        assert_eq!(walls(&mut a), before, "{mode:?}");
        hold_y(&mut a);
        assert!(closed(&a));
        a.unlock_kid_mode();
        assert!(walls(&mut a).contains(&"collection/Mix".to_string()));
    }
}

#[test]
fn a_parent_who_locks_from_a_collection_leaves_the_child_elsewhere() {
    let d = card();
    put(d.path(), "Collections/Mix.txt", "gba/Bravo\n");
    let mut a = boot_with(d.path(), row_of_collections());
    go_to(&mut a, "collection/Mix");
    a.apply(Action::QuickMenu);
    let mut path = vec![QuickRow::KidMode];
    while let Some(parent) = path.last().and_then(|r| r.parent()) {
        path.push(parent);
    }
    for (depth, row) in path.into_iter().rev().enumerate() {
        if depth > 0 {
            press(&mut a, Btn::A);
        }
        common::reach(&mut a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
    }
    press(&mut a, Btn::Left);
    assert_eq!(a.kid_prompt(), Some(KidMode::Shelves));
    press(&mut a, Btn::A);
    while a.quick_menu().is_some() {
        press(&mut a, Btn::B);
    }
    settle(&mut a);
    assert!(a.kid_locked());
    assert_eq!(keys(&mut a, Btn::R1), ["favorites"]);
}

/// The shelves are held by place while games are picked: what a rescan brings waits for the end.
#[test]
fn a_rescan_during_an_edit_waits_and_b_comes_back_to_the_same_shelf() {
    let d = card();
    put(d.path(), "Collections/Mix.txt", "gba/Bravo\ngba/Delta\n");
    let mut a = boot_with(d.path(), SlotState { favorites: vec![game("Alpha")], ..SlotState::default() });
    go_to(&mut a, "gba");
    common::hold(&mut a, Btn::Select, slot_input::SELECT_HOLD_MS + 200);
    assert!(a.edit().is_some(), "selecting is open");
    let rom = d.path().join("Games").join(Platform::Gba.dir_name()).join("Delta.gba");
    std::fs::write(rom, vec![0u8; 0x100]).unwrap();
    a.queue_rescan(slot_store::scan(d.path()).unwrap());
    settle(&mut a);
    press(&mut a, Btn::B);
    settle(&mut a);
    assert!(a.edit().is_none());
    assert_eq!(a.shelf_key(), "gba");
    settle(&mut a);
    go_to(&mut a, "favorites");
    common::through(&mut a, Btn::R2);
    assert_eq!((a.shelf_key().as_str(), a.shelf_stems()), ("collection/Mix", vec!["Bravo", "Delta"]));
}

#[test]
fn the_one_shelf_of_a_child_can_be_a_collection() {
    let d = card();
    put(d.path(), "Collections/Mix.txt", "gba/Bravo\ngb/Catrap\n");
    let state = SlotState { kid_mode: KidMode::OneShelf, kid_shelf: "collection/Mix".into(), ..SlotState::default() };
    let mut a = boot_with(d.path(), state.clone());
    assert_eq!((keys(&mut a, Btn::R1), a.shelf_stems()), (vec!["collection/Mix".to_string()], vec!["Bravo", "Catrap"]));
    a.unlock_kid_mode();
    assert_eq!(a.kid_shelf_text(), "Mix");
    assert!(a.kid_shelf_choices().contains(&"collection/Mix".to_string()));
    // Emptied, the child has no other.
    put(d.path(), "Collections/Mix.txt", "");
    assert!(boot_with(d.path(), state).shelf_stems().is_empty());
}

#[test]
fn a_console_put_to_sleep_wakes_on_the_shelf() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    hold_y(&mut a);
    press(&mut a, Btn::A);
    write(&mut a, "mix");
    a.apply(Action::LidClose);
    a.update(0.016);
    a.apply(Action::LidOpen);
    a.update(0.016);
    assert!(closed(&a) && a.keyboard().is_none());
    assert!(!d.path().join("Collections").exists());
}

/// Checking games keeps its own buttons, and an empty shelf has no game to put anywhere.
#[test]
fn no_list_while_games_are_checked_nor_without_a_game() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    a.apply(Action::SelectHold);
    a.apply(Action::FavoriteHold);
    assert!(a.edit().is_some() && a.tick_list_view().is_none());
    let empty = tmp_root_with_carts(&[]);
    let mut a = boot_with(empty.path(), SlotState::default());
    a.apply(Action::FavoriteHold);
    assert!(closed(&a));
    // The shelf of the music has no game either.
    put(d.path(), "Music/Album/One.wav", b"");
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "music");
    a.apply(Action::FavoriteHold);
    assert!(closed(&a));
}

#[test]
fn the_covers_to_choose_from_are_in_one_order_accents_or_not() {
    let d = card();
    put(d.path(), "Collections/Mix.txt", "gba/Alpha\n");
    for file in ["Vallon.png", "Vallée au crépuscule.png", "Zoo.png", "Collections/abbaye.png", "Collections/École.png", "Collections/Fjord.png"] {
        put(d.path(), &format!("Wallpapers/{file}"), "png");
    }
    let mut a = boot_with(d.path(), SlotState::default());
    hold_y(&mut a);
    for btn in [Btn::Start, Btn::Up, Btn::A] {
        press(&mut a, btn);
    }
    let ours = ["abbaye", "École", "Fjord", "Vallée au crépuscule", "Vallon", "Zoo"].map(|n| format!("{n}.png"));
    let seen: Vec<_> = rows(&a).into_iter().map(|r| r.0).filter(|n| ours.contains(n)).collect();
    assert_eq!(seen, ours);
    let all: Vec<_> = rows(&a).into_iter().map(|r| r.0).collect();
    let to = all.iter().position(|n| n == &ours[3]).unwrap();
    for _ in 0..to {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    assert_eq!(text(d.path(), "Mix"), "gba/Alpha\ncover=Vallée au crépuscule.png\n");
}

#[test]
fn what_a_cut_write_left_goes_at_the_next_start() {
    let d = card();
    for left in ["Collections/.Mix.txt.1.0.tmp", "Wallpapers/Collections/.Cover-1-0.png.1.0.tmp"] {
        put(d.path(), left, "half");
    }
    put(d.path(), "Collections/Mix.txt", "gba/Alpha\n");
    slot::root::sweep_temps(d.path());
    assert!(!d.path().join("Collections/.Mix.txt.1.0.tmp").exists());
    assert!(!d.path().join("Wallpapers/Collections/.Cover-1-0.png.1.0.tmp").exists());
    assert_eq!(text(d.path(), "Mix"), "gba/Alpha\n");
}
