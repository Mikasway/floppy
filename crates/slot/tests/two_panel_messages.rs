#![cfg(feature = "nds")]
//! What is said over a game on a console with two panels: on the top one, where the game is, as a
//! console with one panel says it. A DS game keeps its own way.

mod common;

use std::path::Path;

use common::{app_booting_at, tmp_root_with_carts, StubSnapshot, CLOCK_IS_SET};
use slot::app::{App, BottomSource, Phase};
use slot::screen::Screen;
use slot_gfx::Draw;
use slot_input::Action;
use slot_store::{write_slot_state, SlotState};
use slot_ui::{TexId, Toast};

const FACES: usize = 1000;

fn face(t: Toast) -> TexId {
    TexId::from_raw(FACES + t.index())
}

/// Emerald being played, on one panel or two of the same size.
fn playing(root: &Path, two: bool) -> App {
    let state = SlotState { clock_set: true, cart: Some("Emerald".into()), ..SlotState::default() };
    write_slot_state(root, &state).unwrap();
    let (mut a, _) = app_booting_at(root, CLOCK_IS_SET);
    a.set_two_panels(two);
    a.set_panel((1024, 768));
    if root.join("Games/NDS/Emerald.nds").exists() {
        a.set_platform(slot_store::Platform::Nds);
    }
    a.set_toast_faces(Toast::all().into_iter().map(face).collect());
    a.set_snapshot(StubSnapshot::boxed());
    a.on_core_ready();
    a.set_game_ready(true);
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Playing { .. }), "{:?}", a.phase());
    a
}

fn gba() -> tempfile::TempDir {
    tmp_root_with_carts(&["Emerald"])
}

fn ds() -> tempfile::TempDir {
    let d = tmp_root_with_carts(&[]);
    std::fs::create_dir_all(d.path().join("Games/NDS")).unwrap();
    std::fs::write(d.path().join("Games/NDS/Emerald.nds"), [0; 0x200]).unwrap();
    d
}

/// A file is where the folder of its states should be.
fn refuse_states(root: &Path, console: &str) {
    let states = root.join("States").join(console);
    let _ = std::fs::remove_dir_all(&states);
    std::fs::create_dir_all(root.join("States")).unwrap();
    std::fs::write(states, b"").unwrap();
}

fn pass(a: &mut App, ms: u64) {
    for _ in 0..ms / 100 {
        let now = a.now();
        a.tick_ms(now + 100);
        a.finish_writes();
    }
}

fn drawn(a: &App, screen: Screen) -> Vec<Draw> {
    let mut out = Vec::new();
    a.draw_screen(screen, &mut out);
    out
}

fn times(list: &[Draw], t: Toast) -> usize {
    let is = |d: &&Draw| matches!(d, Draw::Tex { tex, .. } if *tex == face(t));
    list.iter().filter(is).count()
}

fn same_as_one_panel(one: &App, two: &App, what: &str) {
    assert_eq!(drawn(two, Screen::Top), drawn(one, Screen::Top), "{what}");
    assert_eq!(drawn(two, Screen::Bottom), [], "{what}: on the bottom panel, which is off");
    assert_eq!(two.bottom_source(), BottomSource::Black, "{what}");
}

#[test]
fn a_message_is_said_over_the_game_as_on_one_panel() {
    let (d, e) = (gba(), gba());
    let (mut one, mut two) = (playing(d.path(), false), playing(e.path(), true));
    same_as_one_panel(&one, &two, "nothing to say");
    for a in [&mut one, &mut two] {
        a.apply(Action::SaveState);
        pass(a, 300);
    }
    let said = two.toast().expect("a state saved says so");
    assert_eq!(times(&drawn(&two, Screen::Top), said), 1, "{said:?} is not over the game");
    same_as_one_panel(&one, &two, "a state saved");
}

#[test]
fn the_alarm_of_the_card_is_over_the_game_as_on_one_panel() {
    let (d, e) = (gba(), gba());
    let (mut one, mut two) = (playing(d.path(), false), playing(e.path(), true));
    for (a, root) in [(&mut one, d.path()), (&mut two, e.path())] {
        refuse_states(root, "GBA");
        a.apply(Action::SaveState);
        pass(a, 300);
    }
    assert_eq!(two.toast(), Some(Toast::StateWaits));
    assert_eq!(times(&drawn(&two, Screen::Top), Toast::StateWaits), 1);
    same_as_one_panel(&one, &two, "a state that waits, and the alarm");
    for a in [&mut one, &mut two] {
        pass(a, 4_000);
    }
    assert_eq!(two.toast(), None);
    let alarm = two.alarm_toast().expect("the card refused a state");
    assert_eq!(times(&drawn(&two, Screen::Top), alarm), 1, "no alarm over the game");
    same_as_one_panel(&one, &two, "the alarm alone");
}

#[test]
fn a_screenshot_is_taken_without_what_is_said_over_it() {
    let (d, e) = (gba(), gba());
    let (mut one, mut two) = (playing(d.path(), false), playing(e.path(), true));
    for a in [&mut one, &mut two] {
        a.apply(Action::SaveState);
        pass(a, 300);
        a.apply(Action::Screenshot);
        assert!(a.shot_requested());
    }
    let top = drawn(&two, Screen::Top);
    let at = top.iter().position(|d| matches!(d, Draw::Capture)).expect("no picture is taken");
    let said = two.toast().expect("said");
    assert_eq!((times(&top[..at], said), times(&top[at..], said)), (0, 1));
    same_as_one_panel(&one, &two, "a screenshot");
}

#[test]
fn paused_the_alarm_is_said_once_over_the_menu() {
    let d = gba();
    let mut a = playing(d.path(), true);
    refuse_states(d.path(), "GBA");
    a.apply(Action::SaveState);
    pass(&mut a, 300);
    a.apply(Action::QuickMenu);
    pass(&mut a, 4_000);
    assert!(a.in_game_menu().is_some());
    let alarm = a.alarm_toast().expect("the card refused a state");
    assert_eq!(times(&drawn(&a, Screen::Bottom), alarm), 1, "not over the menu");
    assert_eq!(times(&drawn(&a, Screen::Top), alarm), 0, "said twice");
}

#[test]
fn a_ds_game_says_it_as_before() {
    let (d, e) = (ds(), ds());
    let (mut one, mut two) = (playing(d.path(), false), playing(e.path(), true));
    for (a, root) in [(&mut one, d.path()), (&mut two, e.path())] {
        refuse_states(root, "NDS");
        a.apply(Action::SaveState);
        pass(a, 300);
    }
    let top = drawn(&two, Screen::Top);
    assert_eq!(times(&top, Toast::StateWaits), 1);
    assert_eq!(top, drawn(&one, Screen::Top));
    assert_eq!(drawn(&two, Screen::Bottom), []);
}
