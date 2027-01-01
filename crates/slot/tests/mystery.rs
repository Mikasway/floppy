//! The mystery box: a game never started goes in by itself, and after five minutes of play a
//! question keeps it or goes on to the next. Nothing stops the game but an answer.

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{boot, reach, tmp_root_with_carts, write_gb_cart, StubSnapshot};
use slot::app::mystery::{DEAF_MS, TRY_SECS};
use slot::app::{App, Phase};
use slot_input::{Action, Btn, Context};
use slot_store::{
    write_slot_state, GameStatus, GameStatuses, Platform, PlayLog, Recent, SlotState, Turn,
};
use slot_ui::QuickRow;

fn game(stem: &str) -> Recent {
    Recent { platform: Platform::Gba, stem: stem.into() }
}

fn played(root: &Path, stems: &[&str]) {
    let turns: Vec<Turn> = stems.iter().map(|s| Turn { game: game(s), secs: 5, at: None }).collect();
    PlayLog::write(root, &[], &turns).unwrap();
}

fn run(a: &mut App, ms: u64) {
    for _ in 0..ms / 10 {
        a.update(0.01);
    }
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn booted(root: &Path) -> App {
    let mut a = boot(root);
    a.set_snapshot(StubSnapshot::boxed());
    run(&mut a, 3000);
    a
}

fn open(a: &mut App) {
    a.apply(Action::QuickMenu);
    reach(a, QuickRow::General, |a| a.quick_menu(), |a| press(a, Btn::Down));
    press(a, Btn::A);
    reach(a, QuickRow::MysteryBox, |a| a.quick_menu(), |a| press(a, Btn::Down));
    press(a, Btn::A);
}

/// The game goes in to the end.
fn seat(a: &mut App) -> String {
    assert!(matches!(a.phase(), Phase::Inserting { .. }), "{:?}", a.phase());
    a.on_core_ready();
    run(a, 3000);
    match a.phase() {
        Phase::Playing { cart } => cart.clone(),
        other => panic!("not playing: {other:?}"),
    }
}

/// `secs` more on the screen, a frame a second.
fn play(a: &mut App, at: &mut Instant, secs: u64) {
    a.count_play(*at);
    for _ in 0..secs {
        *at += Duration::from_secs(1);
        a.count_play(*at);
    }
    run(a, 10);
}

fn asked(root: &Path) -> (App, String) {
    let mut a = booted(root);
    open(&mut a);
    let stem = seat(&mut a);
    play(&mut a, &mut Instant::now(), TRY_SECS);
    assert!(a.mystery_asks());
    (a, stem)
}

fn past_deaf(a: &mut App) {
    run(a, DEAF_MS + 20);
}

#[test]
fn it_starts_the_one_game_never_played() {
    let d = tmp_root_with_carts(&["Amber", "Birch", "Cedar"]);
    played(d.path(), &["Amber", "Cedar"]);
    let mut a = booted(d.path());
    open(&mut a);
    assert_eq!(seat(&mut a), "Birch");
}

#[test]
fn a_save_a_state_or_a_status_says_the_game_is_known() {
    let stems = ["Amber", "Birch", "Cedar", "Dune", "Ember", "Fjord"];
    let d = tmp_root_with_carts(&stems);
    let root = d.path();
    std::fs::create_dir_all(root.join("Saves/GBA")).unwrap();
    std::fs::write(root.join("Saves/GBA/Amber.sav"), b"x").unwrap();
    std::fs::write(root.join("Saves/GBA/Fjord.srm"), b"x").unwrap();
    std::fs::create_dir_all(root.join("States/GBA/gpsp/Birch")).unwrap();
    GameStatuses::give(root, Platform::Gba, "Cedar", Some(GameStatus::OnHold)).unwrap();
    GameStatuses::give(root, Platform::Gba, "Dune", Some(GameStatus::ToTry)).unwrap();
    played(root, &["Ember"]);
    let mut a = booted(root);
    open(&mut a);
    assert_eq!(seat(&mut a), "Dune");
}

#[test]
fn no_game_left_is_said_and_a_button_goes_back_to_the_menu() {
    let d = tmp_root_with_carts(&["Amber"]);
    played(d.path(), &["Amber"]);
    let mut a = booted(d.path());
    open(&mut a);
    assert!(a.mystery_empty());
    run(&mut a, 2000);
    assert!(a.mystery_empty(), "it went by itself");
    press(&mut a, Btn::B);
    assert!(!a.mystery_empty());
    assert_eq!(a.quick_menu(), Some(QuickRow::MysteryBox));
}

/// Kid Mode locks as the menu closes, and the box is a way out of the menu.
#[test]
fn the_shelf_of_a_child_is_the_only_one_drawn_from() {
    for shelf in ["gba", slot_store::KID_SHELF_PICKED] {
        drawn_from_the_shelf_of_a_child(shelf);
    }
}

fn drawn_from_the_shelf_of_a_child(shelf: &str) {
    let d = tmp_root_with_carts(&["Amber"]);
    std::fs::create_dir_all(d.path().join("Collections")).unwrap();
    std::fs::write(d.path().join("Collections/Kid Games.txt"), "gba/Amber\n").unwrap();
    write_gb_cart(&d, "Birch", "BIRCH");
    played(d.path(), &["Amber"]);
    let state = SlotState { clock_set: true, kid_shelf: shelf.into(), ..Default::default() };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    a.set_snapshot(StubSnapshot::boxed());
    run(&mut a, 3000);
    a.apply(Action::QuickMenu);
    reach(&mut a, QuickRow::General, |a| a.quick_menu(), |a| press(a, Btn::Down));
    press(&mut a, Btn::A);
    reach(&mut a, QuickRow::KidMode, |a| a.quick_menu(), |a| press(a, Btn::Down));
    press(&mut a, Btn::Right);
    press(&mut a, Btn::A);
    reach(&mut a, QuickRow::MysteryBox, |a| a.quick_menu(), |a| press(a, Btn::Down));
    press(&mut a, Btn::A);
    assert!(a.mystery_empty(), "{:?}", a.phase());
    assert!(a.kid_locked());
    press(&mut a, Btn::B);
    assert!(matches!(a.phase(), Phase::Shelf));
    assert_eq!(a.selected_stem(), Some("Amber"));
}

#[test]
fn psp_games_and_ports_are_never_drawn() {
    let d = tmp_root_with_carts(&[]);
    for (dir, file) in [("PSP", "Lumines.iso"), ("PORTS", "Doom.sh")] {
        let dir = d.path().join("Games").join(dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(file), [0; 64]).unwrap();
    }
    let mut a = booted(d.path());
    open(&mut a);
    assert!(a.mystery_empty(), "{:?}", a.phase());
}

#[test]
fn the_question_comes_at_five_minutes_of_play_and_holds_the_game() {
    let d = tmp_root_with_carts(&["Amber"]);
    let mut a = booted(d.path());
    open(&mut a);
    seat(&mut a);
    let mut at = Instant::now();
    play(&mut a, &mut at, TRY_SECS - 2);
    assert!(!a.mystery_asks(), "early");
    // A minute in the menu does not count.
    a.apply(Action::QuickMenu);
    play(&mut a, &mut at, 60);
    assert!(!a.mystery_asks(), "the menu counted");
    a.apply(Action::QuickMenu);
    run(&mut a, 1000);
    assert!(a.in_game_menu().is_none());
    play(&mut a, &mut at, 4);
    assert!(a.mystery_asks());
    assert!(a.held(), "the game goes on behind the question");
    assert_eq!(a.input_context(), Context::Menu);
    // Left alone, it neither goes nor stops the game.
    run(&mut a, 60_000);
    assert!(a.mystery_asks() && matches!(a.phase(), Phase::Playing { .. }));
}

#[test]
fn a_button_of_the_game_pressed_as_it_comes_is_no_answer() {
    for btn in [Btn::A, Btn::B] {
        let d = tmp_root_with_carts(&["Amber", "Birch"]);
        let (mut a, _) = asked(d.path());
        press(&mut a, btn);
        assert!(a.mystery_asks(), "{btn:?}");
        assert!(matches!(a.phase(), Phase::Playing { .. }), "{btn:?}");
    }
}

#[test]
fn kept_the_game_goes_on_and_is_not_asked_about_again() {
    let d = tmp_root_with_carts(&["Amber", "Birch"]);
    let (mut a, stem) = asked(d.path());
    past_deaf(&mut a);
    press(&mut a, Btn::A);
    assert!(!a.mystery_asks() && !a.held());
    play(&mut a, &mut Instant::now(), TRY_SECS);
    assert!(!a.mystery_asks());
    assert!(matches!(a.phase(), Phase::Playing { cart } if *cart == stem));
}

#[test]
fn next_saves_the_game_and_starts_another_until_none_is_left() {
    let d = tmp_root_with_carts(&["Amber", "Birch"]);
    let (mut a, first) = asked(d.path());
    past_deaf(&mut a);
    press(&mut a, Btn::B);
    assert!(matches!(a.phase(), Phase::Ejecting { .. }));
    for _ in 0..1000 {
        if matches!(a.phase(), Phase::Inserting { .. }) {
            break;
        }
        run(&mut a, 10);
    }
    let resume = |stem: &str| {
        let cores = std::fs::read_dir(d.path().join("States/GBA")).unwrap();
        cores.flatten().any(|c| c.path().join(stem).join("resume.state").is_file())
    };
    assert!(resume(&first), "the first game was not saved");
    let second = seat(&mut a);
    assert_ne!(first, second);

    play(&mut a, &mut Instant::now(), TRY_SECS);
    past_deaf(&mut a);
    press(&mut a, Btn::B);
    run(&mut a, 5000);
    assert!(a.mystery_empty());
    assert!(resume(&second));
    press(&mut a, Btn::B);
    assert!(matches!(a.phase(), Phase::Shelf));
}

#[test]
fn a_game_the_player_ejects_ends_it() {
    let d = tmp_root_with_carts(&["Amber", "Birch"]);
    let mut a = booted(d.path());
    open(&mut a);
    seat(&mut a);
    a.apply(Action::Eject);
    run(&mut a, 5000);
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    // Started again by hand, it is a game like any other.
    press(&mut a, Btn::A);
    seat(&mut a);
    play(&mut a, &mut Instant::now(), TRY_SECS);
    assert!(!a.mystery_asks());
}

#[test]
fn asleep_the_question_waits_for_the_player() {
    let d = tmp_root_with_carts(&["Amber"]);
    let (mut a, _) = asked(d.path());
    a.apply(Action::LidClose);
    run(&mut a, 2000);
    assert!(!a.mystery_asks());
    a.apply(Action::LidOpen);
    run(&mut a, 100);
    assert!(a.mystery_asks() && a.held());
}
