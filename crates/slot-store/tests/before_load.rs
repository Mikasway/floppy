use std::path::PathBuf;

use slot_store::{Core, Platform, StateRing, RING_MAX};
use tempfile::tempdir;

const FIRST: &str = "2026-08-09_14-00-00";
const SECOND: &str = "2026-08-09_15-00-00";

fn ring(root: &std::path::Path) -> (StateRing, PathBuf) {
    (
        StateRing::new(root, Platform::Gba, Core::Mgba, "Emerald"),
        root.join("States/GBA/mgba/Emerald"),
    )
}

#[test]
fn the_moment_before_a_load_is_kept_with_its_picture_and_its_date() {
    let d = tempdir().unwrap();
    let (r, _) = ring(d.path());
    assert!(r.before_load().is_none());
    r.keep_before_load(&[7u8; 64], b"png", FIRST).unwrap();
    let kept = r.before_load().expect("nothing was kept");
    assert_eq!(kept.stamp, FIRST);
    assert!(kept.is_before_load());
    assert_eq!(std::fs::read(&kept.state).unwrap(), [7u8; 64]);
    assert_eq!(std::fs::read(&kept.thumb).unwrap(), b"png");
}

#[test]
fn only_the_last_one_is_kept() {
    let d = tempdir().unwrap();
    let (r, dir) = ring(d.path());
    r.keep_before_load(&[1u8; 64], b"one", FIRST).unwrap();
    r.keep_before_load(&[2u8; 64], b"two", SECOND).unwrap();
    let kept = r.before_load().unwrap();
    assert_eq!(kept.stamp, SECOND);
    assert_eq!(std::fs::read(&kept.state).unwrap(), [2u8; 64]);
    assert_eq!(
        std::fs::read_dir(dir).unwrap().count(),
        2,
        "the one before was left on the card"
    );
}

#[test]
fn it_takes_no_place_among_the_ten() {
    let d = tempdir().unwrap();
    let (r, _) = ring(d.path());
    r.keep_before_load(&[7u8; 64], b"png", FIRST).unwrap();
    assert!(r.list().unwrap().is_empty());
    for i in 0..RING_MAX + 2 {
        r.push(&[i as u8; 8], b"png", &format!("2026-08-10_00-00-{i:02}"))
            .unwrap();
    }
    assert_eq!(r.list().unwrap().len(), RING_MAX);
    assert_eq!(
        r.before_load().map(|e| e.stamp),
        Some(FIRST.to_string()),
        "saving pushed the moment before the load out"
    );
    assert!(r.list().unwrap().iter().all(|e| !e.is_before_load()));
}

#[test]
fn a_write_that_fails_leaves_the_one_before_readable() {
    let d = tempdir().unwrap();
    let (r, dir) = ring(d.path());
    r.keep_before_load(&[1u8; 64], b"one", FIRST).unwrap();
    std::fs::create_dir(dir.join(format!("before-load_{SECOND}.state"))).unwrap();
    assert!(r.keep_before_load(&[2u8; 64], b"two", SECOND).is_err());
    let kept = r.before_load().expect("the one before was lost");
    assert_eq!(kept.stamp, FIRST);
    assert_eq!(std::fs::read(&kept.state).unwrap(), [1u8; 64]);
    assert_eq!(std::fs::read(&kept.thumb).unwrap(), b"one");
}

#[test]
fn power_lost_after_the_picture_leaves_the_one_before_readable() {
    let d = tempdir().unwrap();
    let (r, dir) = ring(d.path());
    r.keep_before_load(&[1u8; 64], b"one", FIRST).unwrap();
    std::fs::write(dir.join(format!("before-load_{SECOND}.png")), b"two").unwrap();
    std::fs::write(
        dir.join(format!(".before-load_{SECOND}.state.1.0.tmp")),
        [2u8; 10],
    )
    .unwrap();
    let kept = r.before_load().expect("the one before was lost");
    assert_eq!(kept.stamp, FIRST);
    assert_eq!(std::fs::read(&kept.state).unwrap(), [1u8; 64]);
}

#[test]
fn power_lost_before_the_old_one_is_removed_shows_the_new_one() {
    let d = tempdir().unwrap();
    let (r, dir) = ring(d.path());
    r.keep_before_load(&[1u8; 64], b"one", FIRST).unwrap();
    std::fs::write(dir.join(format!("before-load_{SECOND}.png")), b"two").unwrap();
    std::fs::write(dir.join(format!("before-load_{SECOND}.state")), [2u8; 64]).unwrap();
    assert_eq!(r.before_load().map(|e| e.stamp), Some(SECOND.to_string()));
    r.keep_before_load(&[3u8; 64], b"three", "2026-08-09_16-00-00")
        .unwrap();
    assert_eq!(
        std::fs::read_dir(dir).unwrap().count(),
        2,
        "the leftovers of the cut write stayed on the card"
    );
}

#[test]
fn a_whole_write_leaves_only_what_it_wrote_whatever_the_dates() {
    let d = tempdir().unwrap();
    let (r, _) = ring(d.path());
    r.keep_before_load(&[1u8; 64], b"one", SECOND).unwrap();
    r.keep_before_load(&[2u8; 64], b"two", FIRST).unwrap();
    let kept = r.before_load().unwrap();
    assert_eq!(std::fs::read(&kept.state).unwrap(), [2u8; 64]);
}

#[test]
fn removing_it_takes_the_picture_too_and_is_quiet_when_there_is_none() {
    let d = tempdir().unwrap();
    let (r, dir) = ring(d.path());
    r.remove_moment(slot_store::Moment::BeforeLoad).unwrap();
    r.keep_before_load(&[1u8; 64], b"one", FIRST).unwrap();
    r.remove_moment(slot_store::Moment::BeforeLoad).unwrap();
    assert!(r.before_load().is_none());
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), 0);
}

#[test]
fn a_name_that_is_not_a_date_is_never_taken_for_it() {
    let d = tempdir().unwrap();
    let (r, dir) = ring(d.path());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("before-load_../../x.state"), b"x").ok();
    std::fs::write(dir.join("before-load_nope.state"), b"x").unwrap();
    assert!(r.before_load().is_none());
    assert!(r.keep_before_load(b"s", b"t", "../escape").is_err());
}

#[test]
fn a_state_that_cannot_be_written_leaves_no_picture_behind() {
    let d = tempdir().unwrap();
    let (r, dir) = ring(d.path());
    std::fs::create_dir_all(&dir).unwrap();
    for hour in 15..18 {
        let stamp = format!("2026-08-09_{hour}-00-00");
        let blocked = dir.join(format!("before-load_{stamp}.state"));
        std::fs::create_dir(&blocked).unwrap();
        assert!(r.keep_before_load(&[2u8; 64], b"two", &stamp).is_err());
        assert!(!dir.join(format!("before-load_{stamp}.png")).exists());
    }
}

#[test]
fn a_folder_by_its_name_neither_fails_a_write_nor_blocks_a_removal() {
    let d = tempdir().unwrap();
    let (r, dir) = ring(d.path());
    std::fs::create_dir_all(dir.join("before-load_2020-01-01_00-00-00.state")).unwrap();
    r.keep_before_load(&[1u8; 64], b"one", FIRST).unwrap();
    assert_eq!(r.before_load().map(|e| e.stamp), Some(FIRST.to_string()));
    r.remove_moment(slot_store::Moment::BeforeLoad).unwrap();
    assert!(r.before_load().is_none());
}
