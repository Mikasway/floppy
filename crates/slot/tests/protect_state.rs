//! START in the album of the states: a protected save is pushed out by no other, and nothing
//! takes it away until START gives it back.

mod common;

use std::path::Path;

use common::{app_playing_in, app_playing_with, tmp_root_with_carts, CoreSnapshot};
use slot::app::{App, Phase, UNDO_GRACE_MS};
use slot_input::{Action, Btn};
use slot_store::{Core, Moment, Platform, StateRing, PROTECTED_MAX, RING_MAX};
use slot_ui::Toast;
use tempfile::TempDir;

fn day(n: usize) -> String {
    format!("2020-01-{n:02}_10-00-00")
}

fn ring(root: &Path) -> StateRing {
    StateRing::new(root, Platform::Gba, Core::Mgba, "Emerald")
}

/// `n` saves on the card, the first `kept` of them protected, and the game in play.
fn playing(n: usize, kept: usize) -> (TempDir, StateRing, App) {
    let d = tmp_root_with_carts(&["Emerald"]);
    let r = ring(d.path());
    for i in 1..=n {
        r.put_back(&(i as u64).to_le_bytes(), b"", &day(i)).unwrap();
        if i <= kept {
            assert!(r.protect(&day(i)).unwrap());
        }
    }
    let a = app_playing_in(d.path(), "Emerald");
    (d, r, a)
}

/// Opens the album at `now`, on the polaroid of `stamp`.
fn at(a: &mut App, stamp: &str, now: u64) {
    a.apply_at(Action::Polaroids, now);
    let i = a.polaroid_entries().iter().position(|e| e.stamp == stamp).expect("not in the album");
    for _ in 0..i {
        a.apply_at(Action::GbaDown(Btn::Right), now);
    }
}

fn press(a: &mut App, b: Btn, now: u64) {
    a.apply_at(Action::GbaDown(b), now);
}

fn protected(r: &StateRing) -> Vec<String> {
    let all = r.list().unwrap().into_iter();
    all.filter(|e| e.protected).map(|e| e.stamp).collect()
}

#[test]
fn start_protects_the_save_on_screen_and_gives_it_back() {
    let (_d, r, mut a) = playing(3, 0);
    at(&mut a, &day(2), 1_000);
    press(&mut a, Btn::Start, 1_100);
    assert_eq!((protected(&r), a.toast()), (vec![day(2)], Some(Toast::StateProtected)));
    assert!(a.polaroid_entries()[1].protected, "the album does not show it");
    assert_eq!(a.polaroid_stamp(), Some(&day(2)[..]), "the album moved");
    press(&mut a, Btn::Start, 1_200);
    assert_eq!((protected(&r), a.toast()), (vec![], Some(Toast::StateUnprotected)));
    assert!(!a.polaroid_entries()[1].protected);
}

#[test]
fn the_eleventh_save_pushes_out_the_oldest_not_protected_and_its_undo_brings_that_one_back() {
    let (_d, r, mut a) = playing(RING_MAX + 1, 1);
    let before = r.list().unwrap();
    let old = r.read(&day(2)).unwrap();
    a.apply_at(Action::SaveState, 1_000);
    let left: Vec<_> = r.list().unwrap().into_iter().map(|e| e.stamp).collect();
    assert_eq!(left.len(), RING_MAX + 1);
    assert!(left.contains(&day(1)) && !left.contains(&day(2)), "{left:?}");
    a.undo(1_500);
    assert_eq!(r.list().unwrap(), before);
    assert_eq!(r.read(&day(2)).unwrap(), old);
}

/// Three given back at once make thirteen that may go: a save still costs one, and its undo
/// brings it back.
#[test]
fn a_save_after_some_were_given_back_costs_one_and_its_undo_loses_none() {
    let (_d, r, mut a) = playing(RING_MAX + 3, 3);
    for n in 1..=3 {
        at(&mut a, &day(n), 1_000);
        press(&mut a, Btn::Start, 1_000);
        press(&mut a, Btn::B, 1_000);
    }
    let before = r.list().unwrap();
    assert!(before.iter().all(|e| !e.protected));
    a.apply_at(Action::SaveState, 2_000);
    let left = r.list().unwrap();
    assert_eq!(left.len(), before.len());
    assert!(!left.iter().any(|e| e.stamp == day(1)));
    a.undo(2_500);
    assert_eq!(r.list().unwrap(), before);
}

#[test]
fn y_does_not_delete_a_protected_save() {
    let (_d, r, mut a) = playing(2, 1);
    at(&mut a, &day(1), 1_000);
    press(&mut a, Btn::Y, 1_100);
    assert!(!a.delete_prompt(), "it asks");
    assert_eq!(a.toast(), Some(Toast::StateProtected), "nothing says why");
    assert!(a.refusal_active(1_100));
    press(&mut a, Btn::X, 1_200);
    assert_eq!(r.list().unwrap().len(), 2);
    // Given back, it goes as the others do.
    at_again(&mut a, 2_000);
    press(&mut a, Btn::Start, 2_100);
    press(&mut a, Btn::Y, 2_200);
    assert!(a.delete_prompt());
    press(&mut a, Btn::X, 2_300);
    assert_eq!(r.list().unwrap().len(), 1);
}

/// The album on the save of the first day, open or not.
fn at_again(a: &mut App, now: u64) {
    if !matches!(a.phase(), Phase::Polaroids { .. }) {
        at(a, &day(1), now);
    }
}

#[test]
fn past_ten_it_is_refused_and_nothing_is_lost() {
    let (_d, r, mut a) = playing(PROTECTED_MAX + 2, PROTECTED_MAX);
    let before = r.list().unwrap();
    at(&mut a, &day(PROTECTED_MAX + 1), 1_000);
    press(&mut a, Btn::Start, 1_100);
    assert_eq!(a.toast(), Some(Toast::ProtectedFull));
    assert!(a.refusal_active(1_100));
    assert_eq!(r.list().unwrap(), before);
    assert!(!a.card_alarm(), "the card is blamed");
}

#[test]
fn undoing_a_save_does_not_take_it_once_protected() {
    let (_d, r, mut a) = playing(RING_MAX, 0);
    a.apply_at(Action::SaveState, 1_000);
    let new = r.list().unwrap()[0].stamp.clone();
    at(&mut a, &new, 1_100);
    press(&mut a, Btn::Start, 1_200);
    press(&mut a, Btn::X, 1_300);
    assert_eq!(protected(&r), std::slice::from_ref(&new), "the undo took it");
    assert_eq!(a.toast(), Some(Toast::StateProtected));
    assert!(matches!(a.phase(), Phase::Polaroids { .. }), "the album closed");
    // Given back in time, the undo is still there, with the one the save pushed out.
    press(&mut a, Btn::Start, 1_400);
    press(&mut a, Btn::X, 1_000 + UNDO_GRACE_MS);
    let left: Vec<_> = r.list().unwrap().into_iter().map(|e| e.stamp).collect();
    assert!(!left.contains(&new) && left.contains(&day(1)), "{left:?}");
}

#[test]
fn the_moments_slot_keeps_are_not_protected() {
    let (d, r, mut a) = playing(1, 0);
    for (moment, n) in Moment::ALL.into_iter().zip([20, 21]) {
        r.keep_moment(moment, b"s", b"", &day(n)).unwrap();
        at(&mut a, &day(n), 1_000);
        press(&mut a, Btn::Start, 1_100);
        assert_eq!(a.toast(), None, "{moment:?}");
        assert!(a.refusal_active(1_100), "{moment:?}");
        a.tick_ms(1_150);
        assert!(!a.card_alarm(), "{moment:?}: the card is blamed");
        press(&mut a, Btn::B, 1_200);
    }
    let dir = std::fs::read_dir(d.path().join("States/GBA/mgba/Emerald")).unwrap();
    assert!(!dir.flatten().any(|f| f.path().extension().is_some_and(|e| e == "keep")));
}

#[test]
fn a_card_that_refuses_the_mark_says_so_and_shows_none() {
    let (d, _r, mut a) = playing(2, 0);
    at(&mut a, &day(2), 1_000);
    // The card is gone from under the album.
    std::fs::remove_dir_all(d.path().join("States")).unwrap();
    press(&mut a, Btn::Start, 1_100);
    a.tick_ms(1_200);
    assert!(a.card_alarm());
    assert!(!a.polaroid_entries()[0].protected);
}

#[test]
fn a_protected_save_loads_as_the_others() {
    let (d, r, _) = playing(2, 2);
    let core = CoreSnapshot::new();
    let mut a = app_playing_with(d.path(), "Emerald", core.boxed());
    at(&mut a, &day(1), 1_000);
    press(&mut a, Btn::A, 1_100);
    assert_eq!(core.bytes(), 1u64.to_le_bytes());
    a.apply_at(Action::LoadState, 1_200);
    assert_eq!(core.bytes(), 2u64.to_le_bytes(), "the newest is skipped");
    assert_eq!(protected(&r).len(), 2);
}
