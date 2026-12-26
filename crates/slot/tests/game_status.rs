//! X held on the shelf and Game Status in the menu give a game its status, from the same list.

mod common;

use std::path::Path;

use common::{app_playing_in, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot::status_list::Mark;
use slot_input::{Action, Btn};
use slot_store::GameStatus::{OnHold, Playing, ToTry};
use slot_store::{read_slot_state, write_slot_state, GameStatuses, KidMode, Platform, Recent, SlotState};
use slot_ui::{QuickRow, Toast};
use tempfile::TempDir;

const TRY: Mark = Mark::Status(ToTry);
const NOW: Mark = Mark::Status(Playing);
const HOLD: Mark = Mark::Status(OnHold);

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    App::boot(root)
}

fn shelf() -> (TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let a = boot_with(d.path(), SlotState::default());
    (d, a)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn file(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join("Config").join(name)).unwrap_or_default()
}

fn hold_x(a: &mut App) {
    a.apply(Action::ForgetRecentHold);
}

/// Down to `mark` in the open list, then A.
fn choose(a: &mut App, mark: Mark) {
    for _ in Mark::ALL {
        if a.status_view().expect("the list is open").1 == mark {
            return press(a, Btn::A);
        }
        press(a, Btn::Down);
    }
    panic!("no {mark:?} in the list");
}

fn closed(a: &App) -> bool {
    a.status_view().is_none() && matches!(a.phase(), Phase::Shelf)
}

fn mark(a: &App) -> Mark {
    a.mark_of(Platform::Gba, a.selected_stem().unwrap())
}

#[test]
fn x_held_then_a_finishes_a_game_as_before() {
    let (d, mut a) = shelf();
    let stem = a.selected_stem().unwrap().to_string();
    hold_x(&mut a);
    assert_eq!(a.status_view(), Some((Mark::None, Mark::Finished)));
    assert_eq!(file(d.path(), "finished.txt"), "", "nothing before A");
    press(&mut a, Btn::A);
    assert!(closed(&a));
    assert_eq!((mark(&a), a.toast()), (Mark::Finished, Some(Toast::Finished)));
    assert_eq!(file(d.path(), "finished.txt"), format!("gba/{stem}\n"));
    assert_eq!(a.finished_on_shelf(), Some((1, 2)));
    assert!(!d.path().join("Config/status.txt").exists());
}

#[test]
fn the_list_opens_on_the_status_the_game_has() {
    let (d, mut a) = shelf();
    let stem = a.selected_stem().unwrap().to_string();
    for (to, toast, line) in [
        (TRY, Toast::ToTry, "try"),
        (NOW, Toast::Playing, "playing"),
        (HOLD, Toast::OnHold, "hold"),
    ] {
        hold_x(&mut a);
        choose(&mut a, to);
        assert_eq!((mark(&a), a.toast()), (to, Some(toast)));
        assert_eq!(file(d.path(), "status.txt"), format!("{line} gba/{stem}\n"));
        hold_x(&mut a);
        assert_eq!(a.status_view(), Some((to, to)));
        press(&mut a, Btn::B);
    }
    hold_x(&mut a);
    choose(&mut a, Mark::None);
    assert_eq!((mark(&a), a.toast()), (Mark::None, Some(Toast::NoStatus)));
    assert_eq!(file(d.path(), "status.txt") + &file(d.path(), "finished.txt"), "");
    // Up from the first row comes round to the last.
    hold_x(&mut a);
    choose(&mut a, TRY);
    hold_x(&mut a);
    press(&mut a, Btn::Up);
    press(&mut a, Btn::Up);
    assert_eq!(a.status_view(), Some((TRY, Mark::Finished)));
}

#[test]
fn b_and_menu_close_the_list_and_change_nothing() {
    let (d, mut a) = shelf();
    hold_x(&mut a);
    choose(&mut a, NOW);
    let had = file(d.path(), "status.txt");
    for close in [Action::GbaDown(Btn::B), Action::QuickMenu] {
        hold_x(&mut a);
        press(&mut a, Btn::Down);
        a.apply(close);
        assert!(closed(&a), "{close:?}");
        assert_eq!((mark(&a), file(d.path(), "status.txt")), (NOW, had.clone()), "{close:?}");
    }
    assert_eq!(file(d.path(), "finished.txt"), "");
}

#[test]
fn a_game_has_one_mark_in_one_file() {
    let (d, mut a) = shelf();
    let stem = a.selected_stem().unwrap().to_string();
    for (to, status, finished) in [
        (HOLD, format!("hold gba/{stem}\n"), String::new()),
        (Mark::Finished, String::new(), format!("gba/{stem}\n")),
        (TRY, format!("try gba/{stem}\n"), String::new()),
        (Mark::Finished, String::new(), format!("gba/{stem}\n")),
        (Mark::None, String::new(), String::new()),
    ] {
        hold_x(&mut a);
        choose(&mut a, to);
        assert_eq!(mark(&a), to);
        assert_eq!((file(d.path(), "status.txt"), file(d.path(), "finished.txt")), (status, finished), "{to:?}");
    }
}

/// `finished.txt` is synced: ticked and unticked from the list, it has the bytes the shelf wrote
/// when X held was the tick itself, which is what `toggle_finished` then the card still do.
#[test]
fn the_finished_list_is_written_as_before() {
    let had = [(Platform::Gb, "Tetris"), (Platform::Gba, "Fusion"), (Platform::Snes, "Gone")];
    let had = had.map(|(platform, stem)| Recent { platform, stem: stem.into() });
    let state = SlotState { finished: had.to_vec(), clock_set: true, ..SlotState::default() };
    let (new, old) = (tmp_root_with_carts(&["Emerald", "Fusion"]), tmp_root_with_carts(&["Emerald", "Fusion"]));
    let mut a = boot_with(new.path(), state.clone());
    write_slot_state(old.path(), &state).unwrap();
    for turn in 0..6 {
        let stem = a.selected_stem().unwrap().to_string();
        let to = if mark(&a) == Mark::Finished { [Mark::None, NOW][turn % 2] } else { Mark::Finished };
        hold_x(&mut a);
        choose(&mut a, to);
        let mut before = read_slot_state(old.path());
        before.toggle_finished(Platform::Gba, &stem);
        write_slot_state(old.path(), &before).unwrap();
        let [new, old] = [&new, &old].map(|d| std::fs::read(d.path().join("Config/finished.txt")).unwrap());
        assert_eq!(new, old, "turn {turn}, {stem} to {to:?}");
        if turn % 2 == 0 {
            common::through(&mut a, Btn::Right);
        }
    }
}

#[test]
fn finished_from_another_console_wins_and_the_rest_comes_back_with_it_gone() {
    let (d, mut a) = shelf();
    let stem = a.selected_stem().unwrap().to_string();
    hold_x(&mut a);
    choose(&mut a, HOLD);
    std::fs::write(d.path().join("Config/finished.txt"), format!("gba/{stem}\n")).unwrap();
    a.reload_synced();
    assert_eq!(mark(&a), Mark::Finished);
    std::fs::write(d.path().join("Config/finished.txt"), "").unwrap();
    a.reload_synced();
    assert_eq!(mark(&a), HOLD);
}

#[test]
fn the_card_that_refuses_keeps_the_old_status_and_says_so() {
    let (d, mut a) = shelf();
    let stem = a.selected_stem().unwrap().to_string();
    let path = d.path().join("Config/status.txt");
    // A folder in its place: it neither reads nor is written.
    std::fs::create_dir(&path).unwrap();
    hold_x(&mut a);
    choose(&mut a, NOW);
    assert_eq!((mark(&a), a.toast()), (Mark::None, Some(Toast::CardUnwritable)));
    // Finished has nothing to do with that file: on, then off.
    for (to, left) in [(Mark::Finished, format!("gba/{stem}\n")), (Mark::None, String::new())] {
        hold_x(&mut a);
        choose(&mut a, to);
        assert_eq!((mark(&a), file(d.path(), "finished.txt")), (to, left));
    }
    // From Finished to a status the card refuses: still Finished.
    hold_x(&mut a);
    choose(&mut a, Mark::Finished);
    hold_x(&mut a);
    choose(&mut a, TRY);
    assert_eq!((mark(&a), a.toast()), (Mark::Finished, Some(Toast::CardUnwritable)));
    assert_eq!(file(d.path(), "finished.txt"), format!("gba/{stem}\n"));
    assert!(path.is_dir());
}

#[test]
fn a_finished_mark_the_card_refused_keeps_the_line_of_the_status() {
    let (d, mut a) = shelf();
    hold_x(&mut a);
    choose(&mut a, NOW);
    let had = file(d.path(), "status.txt");
    let list = d.path().join("Config/finished.txt");
    let _ = std::fs::remove_file(&list);
    std::fs::create_dir(&list).unwrap();
    hold_x(&mut a);
    choose(&mut a, Mark::Finished);
    assert_eq!(mark(&a), Mark::Finished);
    assert_eq!(file(d.path(), "status.txt"), had, "no mark at all were the power cut now");
}

#[test]
fn recents_and_a_child_have_no_list() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let game = Recent { platform: Platform::Gba, stem: "Emerald".into() };
    let state = SlotState { show_recents: true, recents: vec![game], ..SlotState::default() };
    let mut a = boot_with(d.path(), state.clone());
    assert_eq!(a.shelf_platform_name(), Some("Recents"));
    hold_x(&mut a);
    assert!(closed(&a));
    // Off Recents, which has no list of its own.
    let state = SlotState { show_recents: false, ..state };
    let mut a = boot_with(d.path(), SlotState { kid_mode: KidMode::Shelves, ..state });
    assert_ne!(a.shelf_platform_name(), Some("Recents"));
    assert!(a.selected_stem().is_some());
    hold_x(&mut a);
    assert!(closed(&a));
    assert_eq!(file(d.path(), "finished.txt"), "");
}

/// One game of every console, PSP and ports with them: slot does not play these two itself, and
/// their shelf is the only place their status is given.
#[test]
fn every_console_has_the_list() {
    for platform in Platform::ALL {
        let d = tmp_root_with_carts(&[]);
        let ext = if platform == Platform::Ps1 { "iso" } else { platform.extensions()[0] };
        let game = d.path().join(format!("Games/{}/Jeu.{ext}", platform.dir_name()));
        std::fs::create_dir_all(game.parent().unwrap()).unwrap();
        std::fs::write(game, vec![0u8; 0x200]).unwrap();
        let mut a = boot_with(d.path(), SlotState::default());
        assert_eq!(a.selected_stem(), Some("Jeu"), "{platform:?}");
        for to in [NOW, Mark::Finished] {
            hold_x(&mut a);
            choose(&mut a, to);
            assert_eq!(a.mark_of(platform, "Jeu"), to, "{platform:?}");
        }
        assert_eq!(file(d.path(), "finished.txt"), format!("{}/Jeu\n", platform.dir_name().to_lowercase()));
    }
}

#[test]
fn the_menu_shows_the_status_and_opens_the_same_list() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply(Action::QuickMenu);
    for row in [QuickRow::More, QuickRow::Finished] {
        common::reach(&mut a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
        press(&mut a, Btn::A);
    }
    assert_eq!(a.status_view(), Some((Mark::None, Mark::Finished)));
    choose(&mut a, NOW);
    assert_eq!((a.status_view(), a.in_game_menu()), (None, Some(QuickRow::Finished)));
    assert_eq!(a.quick_value(QuickRow::Finished), Some(NOW.value()));
    assert_eq!(file(d.path(), "status.txt"), "playing gba/Emerald\n");
    // Left and Right open it too, B only leaves the list, MENU leaves it all.
    for (open, close, left) in [
        (Btn::Left, Action::GbaDown(Btn::B), Some(QuickRow::Finished)),
        (Btn::Right, Action::QuickMenu, None),
    ] {
        press(&mut a, open);
        assert_eq!(a.status_view(), Some((NOW, NOW)));
        assert!(matches!(a.phase(), Phase::Playing { .. }));
        a.apply(close);
        assert_eq!((a.status_view(), a.in_game_menu()), (None, left));
    }
    assert_eq!(file(d.path(), "status.txt"), "playing gba/Emerald\n");
}

#[test]
fn a_console_put_to_sleep_wakes_on_the_shelf() {
    let (d, mut a) = shelf();
    hold_x(&mut a);
    a.apply(Action::LidClose);
    a.update(0.016);
    a.apply(Action::LidOpen);
    a.update(0.016);
    assert!(closed(&a));
    assert_eq!(file(d.path(), "finished.txt"), "");
}

#[test]
fn the_status_is_there_at_the_next_start() {
    let (d, mut a) = shelf();
    let stem = a.selected_stem().unwrap().to_string();
    hold_x(&mut a);
    choose(&mut a, HOLD);
    drop(a);
    assert_eq!(App::boot(d.path()).mark_of(Platform::Gba, &stem), HOLD);
    GameStatuses::give(d.path(), Platform::Gba, &stem, Some(ToTry)).unwrap();
    assert_eq!(App::boot(d.path()).mark_of(Platform::Gba, &stem), TRY);
}
