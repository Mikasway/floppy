//! A state that takes seconds, as the Dreamcast's 46 MB do: the screen stands still while the card
//! takes it. What is said of it counts from the picture after, and a slow console says it first.

mod common;

use common::{app_playing_in, tmp_root_with_carts, Loaded, StubSnapshot};
use slot::app::App;
use slot_input::{Action, Btn};
use slot_store::{Core, Platform, StateRing};
use slot_ui::{Toast, HUD_MS};

const FRAME: f32 = 1.0 / 60.0;
/// What the card took, that the next picture counts all at once.
const SLOW: f32 = 4.0;

fn playing(platform: Platform) -> (tempfile::TempDir, App) {
    if platform == Platform::Gba {
        let d = tmp_root_with_carts(&["Emerald"]);
        let a = app_playing_in(d.path(), "Emerald");
        return (d, a);
    }
    let d = tmp_root_with_carts(&[]);
    let game = d.path().join("Games/DC/Emerald.gdi");
    std::fs::create_dir_all(game.parent().unwrap()).unwrap();
    common::ready_dreamcast(d.path(), &game);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.set_platform(platform);
    a.set_core(Core::Nodosumi);
    (d, a)
}

fn kept(d: &tempfile::TempDir, a: &App, platform: Platform) -> usize {
    StateRing::new(d.path(), platform, a.core(), "Emerald").list().unwrap().len()
}

fn frames(a: &mut App, n: u32) {
    for _ in 0..n {
        a.update(FRAME);
    }
}

/// Up to the picture that did the work, whose time the next one counts.
fn frames_while(a: &mut App, said: Toast) {
    for _ in 0..10 {
        if a.toast() != Some(said) {
            return;
        }
        a.update(FRAME);
    }
    panic!("{said:?} never ends");
}

#[test]
fn what_a_slow_card_did_is_still_said_on_the_picture_after() {
    let (_d, mut a) = playing(Platform::Gba);
    for (action, said) in
        [(Action::SaveState, Toast::StateSaved), (Action::LoadState, Toast::StateLoaded)]
    {
        a.apply(action);
        a.update(SLOW);
        assert_eq!(a.toast(), Some(said), "gone before it was drawn");
        a.update(HUD_MS as f32 / 1000.0);
        assert_eq!(a.toast(), None, "it stays");
    }
}

#[test]
fn a_refusal_that_took_long_is_still_shown_on_the_picture_after() {
    let (_d, mut a) = playing(Platform::Gba);
    a.apply(Action::LoadState);
    a.update(SLOW);
    assert!(a.refusal_active(a.now()));
}

#[test]
fn the_dreamcast_says_it_is_saving_before_the_screen_stands_still() {
    let (d, mut a) = playing(Platform::Dc);
    a.apply(Action::SaveState);
    a.apply(Action::GbaUp(Btn::L1));
    a.update(FRAME);
    assert_eq!(a.toast(), Some(Toast::StateSaving));
    assert_eq!(kept(&d, &a, Platform::Dc), 0, "saved before a picture said so");
    frames_while(&mut a, Toast::StateSaving);
    assert_eq!(kept(&d, &a, Platform::Dc), 1);
    a.update(SLOW);
    assert_eq!(a.toast(), Some(Toast::StateSaved));

    a.apply(Action::LoadState);
    a.update(FRAME);
    assert_eq!(a.toast(), Some(Toast::StateLoading));
    frames_while(&mut a, Toast::StateLoading);
    a.update(SLOW);
    assert_eq!(a.toast(), Some(Toast::StateLoaded));
}

#[test]
fn a_state_asked_for_is_kept_when_the_game_is_left_at_once() {
    for leave in [Action::Eject, Action::LidClose, Action::QuickMenu] {
        let (d, mut a) = playing(Platform::Dc);
        a.apply(Action::SaveState);
        a.apply(leave);
        assert_eq!(kept(&d, &a, Platform::Dc), 1, "{leave:?}");
    }
}

#[test]
fn a_poweroff_keeps_the_state_asked_for() {
    let (d, mut a) = playing(Platform::Dc);
    a.apply(Action::SaveState);
    a.settle_saves();
    assert_eq!(kept(&d, &a, Platform::Dc), 1);
}

#[test]
fn a_load_with_nothing_to_load_is_refused_at_once() {
    let (_d, mut a) = playing(Platform::Dc);
    a.apply(Action::LoadState);
    assert_eq!(a.toast(), None);
    assert!(a.refusal_active(a.now()));
}

#[test]
fn a_write_cut_short_leaves_the_state_before_it() {
    let (d, mut a) = playing(Platform::Dc);
    a.apply(Action::SaveState);
    frames(&mut a, 5);
    let ring = StateRing::new(d.path(), Platform::Dc, a.core(), "Emerald");
    let first = ring.list().unwrap().remove(0);
    let bytes = std::fs::read(&first.state).unwrap();
    // The card refuses the second: its folder is gone from under it.
    a.apply(Action::SaveState);
    let dir = first.state.parent().unwrap().to_owned();
    std::fs::rename(&dir, dir.with_extension("away")).unwrap();
    std::fs::write(&dir, b"no folder").unwrap();
    frames(&mut a, 5);
    assert_ne!(a.toast(), Some(Toast::StateSaved), "a state the card refused is called saved");
    let kept = dir.with_extension("away").join(first.state.file_name().unwrap());
    assert_eq!(std::fs::read(kept).unwrap(), bytes);
}

/// The album has the start of the session too, which is no state of the player's.
#[test]
fn a_moment_slot_kept_is_said_to_load_from_the_album() {
    let (d, mut a) = playing(Platform::Dc);
    let loaded = watched(&mut a);
    let ring = StateRing::new(d.path(), Platform::Dc, a.core(), "Emerald");
    ring.keep_before_load(b"before", b"png", "2026-12-29_10-00-00").unwrap();
    a.apply(Action::Polaroids);
    a.apply(Action::GbaDown(Btn::A));
    a.apply(Action::GbaUp(Btn::A));
    a.update(FRAME);
    assert_eq!(a.toast(), Some(Toast::StateLoading));
    assert!(loaded.lock().unwrap().is_none(), "loaded before a picture said so");
    frames_while(&mut a, Toast::StateLoading);
    a.update(SLOW);
    assert_eq!(a.toast(), Some(Toast::StateLoaded));
    assert_eq!(loaded.lock().unwrap().as_deref(), Some(&b"before"[..]));
}

/// A flat battery and a stop write the resume state with no action of the player's.
#[test]
fn a_load_asked_for_is_in_the_resume_state_of_a_stop() {
    let (_d, mut a) = playing(Platform::Dc);
    a.apply(Action::SaveState);
    frames(&mut a, 5);
    let loaded = watched(&mut a);
    a.apply(Action::LoadState);
    assert!(loaded.lock().unwrap().is_none());
    a.flush_resume();
    assert!(loaded.lock().unwrap().is_some(), "the load is lost");
}

#[test]
fn an_undo_refused_after_a_wait_is_still_said() {
    let (d, mut a) = playing(Platform::Gba);
    a.apply(Action::SaveState);
    let state = StateRing::new(d.path(), Platform::Gba, a.core(), "Emerald").list().unwrap().remove(0).state;
    std::fs::write(state.with_extension("keep"), b"").unwrap();
    a.update(3.0);
    a.undo(a.now());
    a.update(SLOW);
    assert!(a.toast().is_some() || a.refusal_active(a.now()));
}

fn watched(a: &mut App) -> Loaded {
    let (snapshot, loaded) = StubSnapshot::pair();
    a.set_snapshot(snapshot);
    loaded
}
