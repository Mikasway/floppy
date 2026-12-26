//! The shelves of the statuses, To Try, Playing and On Hold: their boxes in Auto Collections, which
//! tick on their own at the first game, and what is on them.

mod common;

use std::path::Path;

use common::tmp_root_with_carts;
use slot::app::{App, Phase};
use slot::status_list::Mark;
use slot_input::{Action, Btn};
use slot_store::GameStatus::{OnHold, Playing, ToTry};
use slot_store::{write_slot_state, KidMode, Platform, Recent, ShelfMode, SlotState};
use slot_ui::QuickRow;
use tempfile::TempDir;

const TRY: Mark = Mark::Status(ToTry);
const NOW: Mark = Mark::Status(Playing);
const HOLD: Mark = Mark::Status(OnHold);
const THREE: [&str; 3] = ["To Try", "Playing", "On Hold"];

fn put(root: &Path, name: &str, body: &str) {
    std::fs::create_dir_all(root.join("Config")).unwrap();
    std::fs::write(root.join("Config").join(name), body).unwrap();
}

fn file(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join("Config").join(name)).unwrap_or_default()
}

fn card() -> TempDir {
    tmp_root_with_carts(&["Alpha", "Bravo", "Charlie"])
}

fn game(stem: &str) -> Recent {
    Recent { platform: Platform::Gba, stem: stem.into() }
}

/// Only the collections on the row, so that R1 goes through each of them.
fn collections() -> SlotState {
    SlotState { shelf_mode: ShelfMode::Collections, favorites: vec![game("Alpha")], ..SlotState::default() }
}

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    App::boot(root)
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

/// The shelf in front. Alone on the wall it says no name: its key then.
fn front(a: &App) -> String {
    a.shelf_platform_name().map_or_else(|| a.shelf_key(), str::to_string)
}

fn walk(a: &mut App, step: Btn) -> Vec<String> {
    let mut seen = Vec::new();
    for _ in 0..24 {
        let name = front(a);
        if seen.contains(&name) {
            break;
        }
        seen.push(name);
        common::through(a, step);
    }
    seen
}

/// The shelves L1 / R1 go through.
fn wall(a: &mut App) -> Vec<String> {
    walk(a, Btn::R1)
}

fn go_to(a: &mut App, shelf: &str) {
    for _ in 0..24 {
        if front(a) == shelf {
            return;
        }
        common::through(a, Btn::R1);
    }
    panic!("no {shelf} shelf");
}

fn select(a: &mut App, stem: &str) {
    for _ in 0..12 {
        if a.selected_stem() == Some(stem) {
            return;
        }
        press(a, Btn::Right);
        settle(a);
    }
    panic!("no {stem} on {:?}", a.shelf_platform_name());
}

fn choose(a: &mut App, mark: Mark) {
    for _ in Mark::ALL {
        if a.status_view().expect("the list is open").1 == mark {
            return press(a, Btn::A);
        }
        press(a, Btn::Down);
    }
    panic!("no {mark:?} in the list");
}

/// The game in front, marked as the player does.
fn give(a: &mut App, mark: Mark) {
    a.apply(Action::ForgetRecentHold);
    choose(a, mark);
}

/// The boxes of Auto Collections: name, count, ticked.
fn boxes(a: &mut App) -> Vec<(String, usize, bool)> {
    a.apply(Action::QuickMenu);
    for row in [QuickRow::General, QuickRow::AutoCollections] {
        common::reach(a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        press(a, Btn::A);
    }
    let rows = a.auto_list_view().expect("the list is open").0;
    rows.iter().map(|r| (r.label.to_string(), r.count, r.on)).collect()
}

fn row(name: &str, count: usize, on: bool) -> (String, usize, bool) {
    (name.to_string(), count, on)
}

fn toggle(a: &mut App, name: &str) {
    let at = boxes(a).iter().position(|(n, ..)| n == name).unwrap();
    for _ in 0..at {
        press(a, Btn::Down);
    }
    press(a, Btn::A);
    while !matches!(a.phase(), Phase::Shelf) {
        press(a, Btn::B);
        settle(a);
    }
}

#[test]
fn three_boxes_come_after_finished_and_nothing_is_ticked_or_written() {
    let d = card();
    put(d.path(), "status.txt", "playing gba/Bravo\ntry gba/Alpha\nplaying gba/Charlie\nhold gba/Gone\n");
    let mut a = boot_with(d.path(), collections());
    assert_eq!(wall(&mut a), ["favorites"]);
    let rows = boxes(&mut a);
    let want = [row("Completed", 0, false), row("To Try", 1, false), row("Playing", 2, false), row("On Hold", 0, false)];
    assert_eq!(rows, want);
    assert!(!d.path().join("Config/series.txt").exists());
}

#[test]
fn the_first_game_ticks_the_box_of_its_shelf() {
    let d = card();
    put(d.path(), "series.txt", "Castlevania\nFrom a newer slot\n");
    let mut a = boot_with(d.path(), collections());
    give(&mut a, NOW);
    assert_eq!(file(d.path(), "series.txt"), "Castlevania\nFrom a newer slot\nPlaying Games\n");
    assert_eq!(wall(&mut a), ["Favorites", "Playing"]);
    go_to(&mut a, "Playing");
    assert_eq!(a.shelf_stems(), ["Alpha"]);
    drop(a);
    assert_eq!(wall(&mut App::boot(d.path())), ["Playing", "Favorites"], "the last shelf is found again");
}

#[test]
fn the_wall_has_finished_then_the_three_the_last_marked_at_the_end() {
    let d = card();
    put(d.path(), "series.txt", "On Hold Games\nPlaying Games\nTo Try Games\nFinished Games\n");
    put(d.path(), "status.txt", "hold gba/Alpha\nplaying gba/Charlie\n");
    let state = SlotState { shelf_mode: ShelfMode::All, finished: vec![game("Bravo")], ..collections() };
    let mut a = boot_with(d.path(), SlotState { shelf_mode: ShelfMode::Collections, ..state });
    assert_eq!(wall(&mut a), ["Favorites", "Completed", "Playing", "On Hold"], "a ticked one with no game is not there");
    go_to(&mut a, "Favorites");
    give(&mut a, NOW);
    go_to(&mut a, "Playing");
    assert_eq!(a.shelf_stems(), ["Charlie", "Alpha"]);
    assert_eq!(wall(&mut a), ["Playing", "Favorites", "Completed"]);
}

#[test]
fn unticked_it_stays_so_while_it_has_games() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    select(&mut a, "Alpha");
    give(&mut a, TRY);
    toggle(&mut a, "To Try");
    assert_eq!(file(d.path(), "series.txt"), "");
    select(&mut a, "Bravo");
    give(&mut a, TRY);
    assert_eq!(file(d.path(), "series.txt"), "", "not its first game");
    // Emptied, the next one is its first again.
    give(&mut a, Mark::None);
    select(&mut a, "Alpha");
    give(&mut a, Mark::None);
    assert_eq!(file(d.path(), "series.txt"), "");
    give(&mut a, TRY);
    assert_eq!(file(d.path(), "series.txt"), "To Try Games\n");
    // Ticked already, the mark takes no tick off.
    give(&mut a, Mark::None);
    give(&mut a, TRY);
    assert_eq!(file(d.path(), "series.txt"), "To Try Games\n");
}

fn two_favorites() -> SlotState {
    SlotState { favorites: vec![game("Alpha"), game("Bravo")], ..collections() }
}

fn has(a: &mut App, shelf: &str) -> bool {
    wall(a).iter().any(|n| n == shelf)
}

#[test]
fn the_first_finished_ticks_its_box_too_after_a_status_made_the_file() {
    let d = card();
    let mut a = boot_with(d.path(), two_favorites());
    select(&mut a, "Alpha");
    give(&mut a, NOW);
    assert_eq!(file(d.path(), "series.txt"), "Playing Games\n");
    select(&mut a, "Bravo");
    give(&mut a, Mark::Finished);
    assert!(has(&mut a, "Completed"));
    drop(a);
    assert!(has(&mut App::boot(d.path()), "Completed"));
}

#[test]
fn finished_unticked_before_stays_so_at_the_next_one_and_at_start() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState { finished: vec![game("Charlie")], ..two_favorites() });
    assert!(has(&mut a, "Completed"));
    toggle(&mut a, "Completed");
    assert!(!has(&mut a, "Completed"));
    drop(a);
    let mut a = App::boot(d.path());
    select(&mut a, "Alpha");
    give(&mut a, Mark::Finished);
    assert!(!has(&mut a, "Completed"));
    assert_eq!(file(d.path(), "series.txt"), "");
    // A status ticks its own box only.
    select(&mut a, "Bravo");
    give(&mut a, NOW);
    assert_eq!(file(d.path(), "series.txt"), "Playing Games\n");
    drop(a);
    assert!(!has(&mut App::boot(d.path()), "Completed"));
}

#[test]
fn a_finished_shelf_there_by_default_stays_when_a_status_makes_the_file() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState { finished: vec![game("Charlie")], ..collections() });
    assert!(has(&mut a, "Completed"));
    assert!(!d.path().join("Config/series.txt").exists());
    give(&mut a, NOW);
    assert!(has(&mut a, "Completed") && has(&mut a, "Playing"));
    assert_eq!(file(d.path(), "series.txt"), "Finished Games\nPlaying Games\n");
    drop(a);
    let mut a = App::boot(d.path());
    assert!(has(&mut a, "Completed") && has(&mut a, "Playing"));
}

/// The Finished marks came from another console after the start.
#[test]
fn finished_games_just_received_keep_the_shelf_the_next_start_would_give() {
    let d = card();
    let mut a = boot_with(d.path(), collections());
    put(d.path(), "finished.txt", "gba/Charlie\n");
    a.reload_synced();
    give(&mut a, NOW);
    drop(a);
    let mut a = App::boot(d.path());
    assert!(has(&mut a, "Completed") && has(&mut a, "Playing"));
}

/// The parent turns Kid Mode on from the menu and closes it.
fn lock(a: &mut App, step: Btn, mode: KidMode) {
    a.apply(Action::QuickMenu);
    let mut path = vec![QuickRow::KidMode];
    while let Some(parent) = path.last().and_then(|r| r.parent()) {
        path.push(parent);
    }
    for (depth, row) in path.into_iter().rev().enumerate() {
        if depth > 0 {
            press(a, Btn::A);
        }
        common::reach(a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
    }
    press(a, step);
    assert_eq!(a.kid_prompt(), Some(mode));
    press(a, Btn::A);
    while a.quick_menu().is_some() {
        press(a, Btn::B);
    }
}

#[test]
fn a_parent_who_locks_from_one_of_them_leaves_the_child_elsewhere() {
    let d = card();
    put(d.path(), "status.txt", "playing gba/Bravo\n");
    put(d.path(), "series.txt", "Playing Games\n");
    let mut a = boot_with(d.path(), collections());
    go_to(&mut a, "Playing");
    lock(&mut a, Btn::Left, KidMode::Shelves);
    settle(&mut a);
    assert!(a.kid_locked());
    assert_eq!(wall(&mut a), ["favorites"]);
}

#[test]
fn a_game_with_another_status_changes_shelf() {
    let d = card();
    put(d.path(), "series.txt", "Playing Games\n");
    put(d.path(), "status.txt", "playing gba/Alpha\nplaying gba/Bravo\n");
    let mut a = boot_with(d.path(), collections());
    go_to(&mut a, "Playing");
    give(&mut a, HOLD);
    assert_eq!((a.shelf_platform_name(), a.shelf_stems()), (Some("Playing"), vec!["Bravo"]));
    // Its last game gone, the shelf is no more and another is in front.
    give(&mut a, HOLD);
    settle(&mut a);
    assert!(matches!(a.phase(), Phase::Shelf));
    assert!(!a.shelf_stems().is_empty());
    assert_ne!(a.shelf_platform_name(), Some("Playing"));
    go_to(&mut a, "On Hold");
    assert_eq!(a.shelf_stems(), ["Alpha", "Bravo"]);
}

#[test]
fn a_game_marked_while_it_plays_comes_back_to_a_shelf_that_has_it() {
    let d = card();
    put(d.path(), "series.txt", "To Try Games\n");
    put(d.path(), "status.txt", "try gba/Bravo\n");
    let mut a = boot_with(d.path(), collections());
    go_to(&mut a, "To Try");
    a.set_snapshot(common::StubSnapshot::boxed());
    press(&mut a, Btn::A);
    settle(&mut a);
    a.on_core_ready();
    settle(&mut a);
    assert!(matches!(a.phase(), Phase::Playing { .. }), "{:?}", a.phase());
    a.apply(Action::QuickMenu);
    for row in [QuickRow::More, QuickRow::Finished] {
        common::reach(&mut a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
        press(&mut a, Btn::A);
    }
    choose(&mut a, NOW);
    a.apply(Action::QuickMenu);
    settle(&mut a);
    a.apply(Action::Eject);
    settle(&mut a);
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert!(!a.shelf_stems().is_empty());
    assert_eq!(wall(&mut a).iter().filter(|n| THREE.contains(&n.as_str())).collect::<Vec<_>>(), ["Playing"]);
}

#[test]
fn finished_on_another_console_leaves_the_shelf() {
    let d = card();
    put(d.path(), "series.txt", "Playing Games\n");
    put(d.path(), "status.txt", "playing gba/Alpha\nplaying gba/Bravo\n");
    let mut a = boot_with(d.path(), collections());
    put(d.path(), "finished.txt", "gba/Alpha\n");
    a.reload_synced();
    go_to(&mut a, "Playing");
    assert_eq!(a.shelf_stems(), ["Bravo"]);
    assert_eq!(boxes(&mut a)[2], row("Playing", 1, true));
}

#[test]
fn a_film_is_on_no_shelf_and_ticks_nothing() {
    let d = tmp_root_with_carts(&[]);
    std::fs::create_dir_all(d.path().join("Games/GBAV")).unwrap();
    std::fs::write(d.path().join("Games/GBAV/Film.gba"), vec![0u8; 0x200]).unwrap();
    let mut a = boot_with(d.path(), SlotState::default());
    assert_eq!(a.selected_stem(), Some("Film"));
    give(&mut a, TRY);
    assert_eq!(file(d.path(), "status.txt"), "try gbav/Film\n");
    assert_eq!(file(d.path(), "series.txt"), "");
    assert_eq!(boxes(&mut a)[1], row("To Try", 0, false));
}

#[test]
fn what_is_hidden_stays_hidden() {
    let d = card();
    put(d.path(), "visibility.txt", "shelf=auto/playing\ngame=gba/Bravo\n");
    put(d.path(), "status.txt", "try gba/Bravo\n");
    put(d.path(), "series.txt", "To Try Games\n");
    let mut a = boot_with(d.path(), collections());
    assert_eq!(wall(&mut a), ["favorites"], "its only game is hidden");
    give(&mut a, NOW);
    assert_eq!(wall(&mut a), ["favorites"], "the shelf is hidden");
    assert_eq!(boxes(&mut a)[1..3], [row("To Try", 0, true), row("Playing", 1, true)]);
    assert_eq!(file(d.path(), "visibility.txt"), "shelf=auto/playing\ngame=gba/Bravo\n");
}

#[test]
fn a_child_has_the_same_wall_as_before() {
    let d = card();
    let walls = |a: &mut App| {
        let mut all = wall(a);
        for shelf in all.clone() {
            go_to(a, &shelf);
            all.extend(walk(a, Btn::R2));
        }
        all.sort();
        all.dedup();
        all
    };
    for mode in [ShelfMode::All, ShelfMode::Collections] {
        let state = SlotState { shelf_mode: mode, kid_mode: KidMode::Shelves, finished: vec![game("Charlie")], ..collections() };
        put(d.path(), "status.txt", "");
        put(d.path(), "series.txt", "Finished Games\n");
        let before = walls(&mut boot_with(d.path(), state.clone()));
        assert!(before.contains(&"Completed".to_string()), "{before:?}");
        put(d.path(), "status.txt", "try gba/Alpha\nplaying gba/Bravo\n");
        put(d.path(), "series.txt", "Finished Games\nTo Try Games\nPlaying Games\nOn Hold Games\n");
        // Left on one of them by the parent.
        let left = SlotState { shelf: Some("auto/playing".into()), shelf_cart: Some(game("Bravo")), ..state };
        let mut a = boot_with(d.path(), left);
        assert_eq!(walls(&mut a), before, "{mode:?}");
        // Unlocked, they are there.
        a.unlock_kid_mode();
        assert!(walls(&mut a).contains(&"Playing".to_string()));
    }
}

#[test]
fn the_one_shelf_of_a_child_can_be_one_of_them() {
    let d = card();
    put(d.path(), "status.txt", "playing gba/Bravo\n");
    put(d.path(), "series.txt", "Playing Games\n");
    let state = SlotState { kid_mode: KidMode::OneShelf, kid_shelf: "auto/playing".into(), ..SlotState::default() };
    let mut a = boot_with(d.path(), state);
    assert_eq!(wall(&mut a), ["Playing"]);
    assert_eq!(a.shelf_stems(), ["Bravo"]);
}

#[test]
fn a_parent_who_locks_on_one_of_them_leaves_the_child_there() {
    let d = card();
    put(d.path(), "status.txt", "playing gba/Bravo\n");
    put(d.path(), "series.txt", "Playing Games\n");
    let mut a = boot_with(d.path(), SlotState { kid_shelf: "auto/playing".into(), shelf_mode: ShelfMode::All, ..collections() });
    lock(&mut a, Btn::Right, KidMode::OneShelf);
    settle(&mut a);
    assert!(a.kid_locked());
    assert_eq!((a.shelf_key().as_str(), a.shelf_stems()), ("auto/playing", vec!["Bravo"]));
}

/// Its game may be on the other card of the player.
#[test]
fn unticked_it_stays_so_while_its_game_is_off_the_card() {
    let d = card();
    put(d.path(), "status.txt", "playing gba/Gone\n");
    put(d.path(), "series.txt", "Castlevania\n");
    let mut a = boot_with(d.path(), collections());
    give(&mut a, NOW);
    assert_eq!(file(d.path(), "series.txt"), "Castlevania\n");
    assert_eq!(boxes(&mut a)[2], row("Playing", 1, false));
}

#[test]
fn a_ticks_file_that_does_not_read_is_never_written_over() {
    let d = card();
    let odd = b"Castlevania\n\xFF\xFE\n";
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(d.path().join("Config/series.txt"), odd).unwrap();
    let mut a = boot_with(d.path(), collections());
    give(&mut a, NOW);
    assert_eq!(std::fs::read(d.path().join("Config/series.txt")).unwrap(), odd);
    assert_eq!(file(d.path(), "status.txt"), "playing gba/Alpha\n");
}

#[test]
fn a_status_the_card_refuses_ticks_nothing() {
    let d = card();
    let mut a = boot_with(d.path(), collections());
    // A folder where the file goes: it neither reads nor writes.
    std::fs::create_dir_all(d.path().join("Config/status.txt")).unwrap();
    give(&mut a, NOW);
    assert_eq!(file(d.path(), "series.txt"), "");
    assert_eq!(wall(&mut a), ["favorites"]);
}

/// PSP and ports with them.
#[test]
fn every_console_has_its_games_there() {
    for platform in Platform::ALL.into_iter().filter(|p| *p != Platform::Gbav) {
        let d = tmp_root_with_carts(&[]);
        let ext = if platform == Platform::Ps1 { "iso" } else { platform.extensions()[0] };
        let rom = d.path().join(format!("Games/{}/Jeu.{ext}", platform.dir_name()));
        std::fs::create_dir_all(rom.parent().unwrap()).unwrap();
        std::fs::write(rom, vec![0u8; 0x200]).unwrap();
        let mut a = boot_with(d.path(), SlotState::default());
        assert_eq!(a.selected_stem(), Some("Jeu"), "{platform:?}");
        for (mark, line) in [(TRY, "To Try"), (NOW, "Playing"), (HOLD, "On Hold")] {
            give(&mut a, mark);
            let on: Vec<_> = a_shelves(&mut a);
            assert_eq!(on, [line], "{platform:?}");
        }
    }
}

/// Which of the three the stack has, once round.
fn a_shelves(a: &mut App) -> Vec<String> {
    let mut seen = Vec::new();
    for name in wall(a) {
        go_to(a, &name);
        seen.extend(walk(a, Btn::R2));
    }
    seen.sort();
    seen.dedup();
    seen.retain(|n| THREE.contains(&n.as_str()));
    seen
}
