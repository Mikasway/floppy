mod common;

use common::{app_playing_in, app_playing_with, tmp_root_with_carts, CoreSnapshot};
use slot::app::{App, Phase, UNDO_GRACE_MS};
use slot_input::{Action, Btn};
use slot_store::{Core, Platform, StateRing, RING_MAX};

fn ring(root: &std::path::Path) -> StateRing {
    StateRing::new(root, Platform::Gba, Core::Mgba, "Emerald")
}

fn played_then_loaded_by_mistake(root: &std::path::Path, core: &CoreSnapshot) -> (App, Vec<u8>) {
    let mut a = app_playing_with(root, "Emerald", core.boxed());
    core.run_frame();
    a.apply_at(Action::SaveState, 500);
    for _ in 0..120 {
        core.run_frame();
    }
    let before = core.bytes();
    a.apply_at(Action::LoadState, 1_000);
    assert_ne!(core.bytes(), before, "the load never moved the core");
    (a, before)
}

#[test]
fn a_load_keeps_the_moment_before_on_the_card() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (_a, before) = played_then_loaded_by_mistake(d.path(), &core);
    let kept = ring(d.path())
        .before_load()
        .expect("nothing was kept on the card");
    assert_eq!(std::fs::read(&kept.state).unwrap(), before);
    assert!(
        !std::fs::read(&kept.thumb).unwrap().is_empty(),
        "the moment before has no picture"
    );
}

#[test]
fn it_is_still_there_once_the_undo_has_expired_and_loads_back() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (mut a, before) = played_then_loaded_by_mistake(d.path(), &core);
    let late = 1_000 + UNDO_GRACE_MS + 60_000;
    assert!(!a.undo_available(late));

    a.apply_at(Action::Polaroids, late);
    assert!(matches!(a.phase(), Phase::Polaroids { .. }));
    let at = a
        .polaroid_entries()
        .iter()
        .position(|e| e.is_before_load())
        .expect("the album does not show the moment before the load");
    for _ in 0..at {
        a.apply_at(Action::GbaDown(Btn::Right), late + 10);
    }
    a.apply_at(Action::GbaDown(Btn::A), late + 100);
    assert_eq!(core.bytes(), before);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
}

#[test]
fn it_outlives_the_session() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (mut a, before) = played_then_loaded_by_mistake(d.path(), &core);
    a.apply_at(Action::Eject, 2_000);
    assert!(matches!(a.phase(), Phase::Ejecting { .. }), "{:?}", a.phase());
    // The console only turns off once the eject is written.
    a.settle_saves();
    drop(a);

    let again = CoreSnapshot::new();
    let mut a = app_playing_with(d.path(), "Emerald", again.boxed());
    a.apply_at(Action::Polaroids, 1_000);
    let kept = a
        .polaroid_entries()
        .iter()
        .find(|e| e.is_before_load())
        .expect("the next session does not show the moment before the load");
    assert_eq!(std::fs::read(&kept.state).unwrap(), before);
}

#[test]
fn the_next_load_replaces_it() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (mut a, first) = played_then_loaded_by_mistake(d.path(), &core);
    for _ in 0..30 {
        core.run_frame();
    }
    let second = core.bytes();
    assert_ne!(first, second);
    a.apply_at(Action::LoadState, 1_000 + UNDO_GRACE_MS + 5_000);
    let kept = ring(d.path()).before_load().unwrap();
    assert_eq!(std::fs::read(&kept.state).unwrap(), second);
    a.apply_at(Action::Polaroids, 1_000 + UNDO_GRACE_MS + 6_000);
    assert_eq!(
        a.polaroid_entries()
            .iter()
            .filter(|e| e.is_before_load())
            .count(),
        1
    );
}

#[test]
fn loading_it_back_keeps_the_moment_left_behind() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (mut a, before) = played_then_loaded_by_mistake(d.path(), &core);
    for _ in 0..7 {
        core.run_frame();
    }
    let left = core.bytes();
    let late = 1_000 + UNDO_GRACE_MS + 1_000;
    a.apply_at(Action::Polaroids, late);
    let at = a
        .polaroid_entries()
        .iter()
        .position(|e| e.is_before_load())
        .unwrap();
    for _ in 0..at {
        a.apply_at(Action::GbaDown(Btn::Right), late + 10);
    }
    a.apply_at(Action::GbaDown(Btn::A), late + 100);
    assert_eq!(core.bytes(), before);
    let kept = ring(d.path()).before_load().unwrap();
    assert_eq!(std::fs::read(&kept.state).unwrap(), left);
}

#[test]
fn the_load_shortcut_still_loads_the_last_save() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (mut a, _) = played_then_loaded_by_mistake(d.path(), &core);
    let saved = core.bytes();
    for _ in 0..50 {
        core.run_frame();
    }
    a.apply_at(Action::LoadState, 3_000);
    assert_eq!(core.bytes(), saved);
}

#[test]
fn it_never_pushes_a_save_out_of_the_ten() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let r = ring(d.path());
    for i in 0..RING_MAX {
        r.push(&[i as u8; 64], b"png", &format!("2026-08-09_00-00-{i:02}"))
            .unwrap();
    }
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply_at(Action::LoadState, 1_000);
    assert!(r.before_load().is_some());
    assert_eq!(r.list().unwrap().len(), RING_MAX);
}

#[test]
fn a_save_made_right_after_never_shares_its_date() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply_at(Action::SaveState, 1_000);
    a.apply_at(Action::LoadState, 1_100);
    a.apply_at(Action::SaveState, 1_200);
    let r = ring(d.path());
    let kept = r.before_load().unwrap().stamp;
    assert!(
        r.list().unwrap().iter().all(|e| e.stamp != kept),
        "two polaroids carry the same date"
    );
}

#[test]
fn y_deletes_it_from_the_album_and_from_the_card() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (mut a, _) = played_then_loaded_by_mistake(d.path(), &core);
    a.apply_at(Action::Polaroids, 2_000);
    let at = a
        .polaroid_entries()
        .iter()
        .position(|e| e.is_before_load())
        .unwrap();
    for _ in 0..at {
        a.apply_at(Action::GbaDown(Btn::Right), 2_010);
    }
    a.apply_at(Action::GbaDown(Btn::Y), 2_100);
    a.apply_at(Action::GbaDown(Btn::X), 2_200);
    assert!(ring(d.path()).before_load().is_none());
    assert_eq!(ring(d.path()).list().unwrap().len(), 1);
    assert!(a.polaroid_entries().iter().all(|e| !e.is_before_load()));
}

#[test]
fn it_alone_still_opens_the_album() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (mut a, _) = played_then_loaded_by_mistake(d.path(), &core);
    let r = ring(d.path());
    for e in r.list().unwrap() {
        r.remove(&e.stamp).unwrap();
    }
    a.apply_at(Action::Polaroids, 2_000);
    assert!(
        matches!(a.phase(), Phase::Polaroids { .. }),
        "the moment before the load cannot be reached once the saves are gone"
    );
}

#[test]
fn a_refused_load_keeps_nothing() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply_at(Action::SaveState, 500);
    a.begin_link(0);
    a.apply_at(Action::LoadState, 1_000);
    assert!(ring(d.path()).before_load().is_none());
}

#[test]
fn a_second_load_right_after_the_first_does_not_lose_the_game() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (mut a, before) = played_then_loaded_by_mistake(d.path(), &core);
    core.run_frame();
    a.apply_at(Action::LoadState, 3_000);
    a.apply_at(Action::Polaroids, 4_000);
    a.apply_at(Action::GbaDown(Btn::Right), 4_100);
    a.apply_at(Action::GbaDown(Btn::A), 4_200);
    let kept = ring(d.path()).before_load().expect("nothing is kept");
    assert_eq!(
        std::fs::read(&kept.state).unwrap(),
        before,
        "loading again replaced the game that was lost with a state just loaded"
    );
}

#[test]
fn the_one_kept_is_always_dated_after_the_one_it_replaces() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let r = ring(d.path());
    r.keep_before_load(&[1u8; 64], b"old", "2099-01-01_00-00-00")
        .unwrap();
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply_at(Action::SaveState, 500);
    a.apply_at(Action::LoadState, 1_000);
    let kept = r.before_load().unwrap();
    assert!(
        kept.stamp.as_str() > "2099-01-01_00-00-00",
        "a clock set back dated the new one before the old: {}",
        kept.stamp
    );
    assert_eq!(std::fs::read(&kept.state).unwrap(), [9u8; 1024]);
}

#[test]
fn a_save_or_a_reset_in_between_does_not_reopen_the_way_to_lose_it() {
    for between in [Action::SaveState, Action::Reset] {
        let d = tmp_root_with_carts(&["Emerald"]);
        let core = CoreSnapshot::new();
        let (mut a, before) = played_then_loaded_by_mistake(d.path(), &core);
        core.run_frame();
        a.apply_at(between, 5_000);
        a.apply_at(Action::LoadState, 8_000);
        let kept = ring(d.path()).before_load().expect("nothing is kept");
        assert_eq!(
            std::fs::read(&kept.state).unwrap(),
            before,
            "{between:?} then a load replaced the game that was lost"
        );
    }
}

#[test]
fn undoing_the_load_lets_the_next_one_keep_its_own_moment() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (mut a, _) = played_then_loaded_by_mistake(d.path(), &core);
    a.undo(2_000);
    for _ in 0..40 {
        core.run_frame();
    }
    let later = core.bytes();
    a.apply_at(Action::LoadState, 3_000);
    let kept = ring(d.path()).before_load().unwrap();
    assert_eq!(std::fs::read(&kept.state).unwrap(), later);
}

#[test]
fn one_dated_at_the_end_of_time_is_replaced_not_an_alarm() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let r = ring(d.path());
    r.keep_before_load(&[1u8; 64], b"old", "9999-12-31_23-59-59")
        .unwrap();
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply_at(Action::SaveState, 500);
    a.apply_at(Action::LoadState, 1_000);
    let kept = r.before_load().unwrap();
    assert_eq!(std::fs::read(&kept.state).unwrap(), [9u8; 1024]);
    assert_ne!(kept.stamp, "9999-12-31_23-59-59");
    a.tick_ms(5_000);
    assert!(!a.card_alarm(), "replacing it raised the card alarm");
}

#[test]
fn undoing_a_reset_made_after_the_load_does_not_reopen_the_way_to_lose_it() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (mut a, before) = played_then_loaded_by_mistake(d.path(), &core);
    core.run_frame();
    a.apply_at(Action::Reset, 5_000);
    a.undo(7_000);
    assert_ne!(core.bytes(), before, "undoing the reset is not the lost game");
    a.apply_at(Action::LoadState, 9_000);
    let kept = ring(d.path()).before_load().expect("nothing is kept");
    assert_eq!(std::fs::read(&kept.state).unwrap(), before);
}

#[test]
fn undoing_a_second_load_does_not_reopen_the_way_to_lose_it() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (mut a, before) = played_then_loaded_by_mistake(d.path(), &core);
    core.run_frame();
    a.apply_at(Action::LoadState, 5_000);
    a.undo(7_000);
    assert_ne!(core.bytes(), before, "undoing the second load is not the lost game");
    a.apply_at(Action::LoadState, 9_000);
    let kept = ring(d.path()).before_load().expect("nothing is kept");
    assert_eq!(std::fs::read(&kept.state).unwrap(), before);
}

#[test]
fn loads_tried_one_after_the_other_keep_the_very_first_moment() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (mut a, before) = played_then_loaded_by_mistake(d.path(), &core);
    for at in [21_000, 41_000, 61_000] {
        core.run_frame();
        a.apply_at(Action::LoadState, at);
        let kept = ring(d.path()).before_load().expect("nothing is kept");
        assert_eq!(
            std::fs::read(&kept.state).unwrap(),
            before,
            "the load at {at} ms replaced the game that was lost"
        );
    }
}

/// The new one is whole on the card and only the old one would not go: the card alarm rings,
/// and the next load still leaves the new one alone.
#[cfg(windows)]
#[test]
fn an_old_one_that_will_not_go_does_not_cost_the_new_one() {
    use std::os::windows::fs::OpenOptionsExt;
    let d = tmp_root_with_carts(&["Emerald"]);
    let r = ring(d.path());
    r.keep_before_load(&[1u8; 64], b"old", "2020-01-01_00-00-00")
        .unwrap();
    let old = r.before_load().unwrap();
    // Read sharing only: the file can be neither removed nor renamed while this is open.
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&old.state)
        .unwrap();
    let core = CoreSnapshot::new();
    let (mut a, before) = played_then_loaded_by_mistake(d.path(), &core);
    assert!(old.state.exists(), "the old one went: the test proves nothing");
    core.run_frame();
    a.apply_at(Action::LoadState, 5_000);
    drop(held);
    let kept = r.before_load().expect("nothing is kept");
    assert_eq!(std::fs::read(&kept.state).unwrap(), before);
}

#[test]
fn a_load_right_after_a_link_keeps_what_the_link_left() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let (mut a, _) = played_then_loaded_by_mistake(d.path(), &core);
    a.begin_link(0);
    for _ in 0..30 {
        core.run_frame();
    }
    a.end_link();
    let traded = core.bytes();

    a.apply_at(Action::LoadState, 5_000);
    assert_ne!(core.bytes(), traded, "the load never moved the core");
    let kept = ring(d.path()).before_load().expect("nothing is kept");
    assert_eq!(
        std::fs::read(&kept.state).unwrap(),
        traded,
        "what the link left is nowhere on the card"
    );
}
