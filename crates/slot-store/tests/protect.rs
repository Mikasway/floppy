//! The states the player protects: never pushed out, never counted among the ten.

use slot_store::{Core, Moment, Platform, StateRing, PROTECTED_MAX, RING_MAX};
use tempfile::{tempdir, TempDir};

fn day(n: usize) -> String {
    format!("2026-01-{n:02}_10-00-00")
}

fn ring() -> (TempDir, StateRing) {
    let d = tempdir().unwrap();
    let r = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Emerald");
    (d, r)
}

fn with(days: std::ops::RangeInclusive<usize>) -> (TempDir, StateRing) {
    let (d, r) = ring();
    for n in days {
        r.push(&[n as u8], b"png", &day(n)).unwrap();
    }
    (d, r)
}

fn days(r: &StateRing) -> Vec<String> {
    r.list().unwrap().into_iter().map(|e| e.stamp).collect()
}

fn files(d: &TempDir, ext: &str) -> usize {
    let dir = std::fs::read_dir(d.path().join("States/GBA/mgba/Emerald")).unwrap();
    dir.flatten().filter(|f| f.path().extension().is_some_and(|e| e == ext)).count()
}

#[test]
fn a_save_pushes_out_the_oldest_that_is_not_protected() {
    let (d, r) = with(1..=RING_MAX);
    assert!(r.protect(&day(1)).unwrap());
    assert!(!r.is_full().unwrap(), "it still takes one of the ten places");
    assert_eq!(r.next_out().unwrap(), None);
    r.push(b"s", b"png", &day(11)).unwrap();
    assert_eq!(r.list().unwrap().len(), RING_MAX + 1, "one went with room left");
    assert_eq!(r.next_out().unwrap().unwrap().stamp, day(2));
    r.push(b"s", b"png", &day(12)).unwrap();
    let left = days(&r);
    assert!(left.contains(&day(1)) && !left.contains(&day(2)), "{left:?}");
    assert_eq!(r.read(&day(1)).unwrap().0, [1], "its bytes changed");
    assert_eq!((files(&d, "state"), files(&d, "png"), files(&d, "keep")), (11, 11, 1));
}

#[test]
fn the_mark_is_read_back_and_taken_away() {
    let (d, r) = with(1..=3);
    r.protect(&day(2)).unwrap();
    let marked = |r: &StateRing| -> Vec<bool> { r.list().unwrap().iter().map(|e| e.protected).collect() };
    let again = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Emerald");
    assert_eq!(marked(&again), [false, true, false]);
    r.unprotect(&day(2)).unwrap();
    r.unprotect(&day(2)).unwrap();
    assert_eq!(marked(&r), [false; 3]);
    assert_eq!(files(&d, "keep"), 0);
}

#[test]
fn a_game_has_ten_at_most_and_the_next_one_changes_nothing() {
    let (d, r) = ring();
    for n in 1..=PROTECTED_MAX + 1 {
        r.push(b"s", b"png", &day(n)).unwrap();
        assert_eq!(r.protect(&day(n)).unwrap(), n <= PROTECTED_MAX, "{n}");
    }
    assert_eq!((r.list().unwrap().len(), files(&d, "keep")), (PROTECTED_MAX + 1, PROTECTED_MAX));
    // One that already is stays so.
    assert!(r.protect(&day(1)).unwrap());
    assert!(r.unprotect(&day(1)).is_ok() && r.protect(&day(11)).unwrap());
}

#[test]
fn given_back_they_go_one_at_a_time() {
    let (_d, r) = ring();
    for n in 1..=3 {
        r.push(b"old", b"png", &day(n)).unwrap();
        r.protect(&day(n)).unwrap();
    }
    for n in 4..=13 {
        r.push(b"s", b"png", &day(n)).unwrap();
    }
    for n in 1..=3 {
        r.unprotect(&day(n)).unwrap();
    }
    assert_eq!(r.next_out().unwrap().unwrap().stamp, day(1));
    r.push(b"s", b"png", &day(14)).unwrap();
    let left = days(&r);
    assert!(!left.contains(&day(1)) && left.contains(&day(2)) && left.contains(&day(3)), "{left:?}");
}

#[test]
fn a_state_goes_with_its_mark_and_a_mark_alone_is_nothing() {
    let (d, r) = with(1..=2);
    r.protect(&day(1)).unwrap();
    r.remove(&day(1)).unwrap();
    assert_eq!(files(&d, "keep"), 0);
    // Its state was taken off the card by hand.
    r.protect(&day(2)).unwrap();
    let dir = d.path().join("States/GBA/mgba/Emerald");
    std::fs::remove_file(dir.join(format!("{}.state", day(2)))).unwrap();
    assert!(r.list().unwrap().is_empty());
    for n in 3..=2 + PROTECTED_MAX {
        r.push(b"s", b"png", &day(n)).unwrap();
        assert!(r.protect(&day(n)).unwrap(), "a mark alone took a place");
    }
    // Another state of the same date does not inherit it.
    r.push(b"new", b"png", &day(2)).unwrap();
    assert!(!r.list().unwrap().iter().any(|e| e.stamp == day(2) && e.protected));
}

#[test]
fn only_a_state_that_is_there_is_protected() {
    let (d, r) = with(1..=1);
    r.write_resume(b"left").unwrap();
    r.keep_moment(Moment::SessionStart, b"s", b"png", &day(5)).unwrap();
    for name in ["resume", "../x", "session-start_2026-01-05_10-00-00", &day(5)] {
        assert!(r.protect(name).is_err(), "{name}");
    }
    assert!(r.unprotect("../x").is_err());
    assert_eq!(files(&d, "keep"), 0);
}
