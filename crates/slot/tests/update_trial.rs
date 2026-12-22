use std::path::Path;
use std::time::{Duration, Instant};

use slot::update_trial::{drop_copy, rejected, Trial};

fn card(trial: Option<&str>) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("System.prev/files")).unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(d.path().join("System.prev/files/slot"), b"old").unwrap();
    if let Some(t) = trial {
        std::fs::write(d.path().join("System.prev/trial"), t).unwrap();
    }
    d
}

fn on_trial(root: &Path) -> bool {
    root.join("System.prev/trial").exists()
}

fn after(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

#[test]
fn no_trial_without_an_update() {
    assert!(Trial::open(card(None).path()).is_none());
    assert!(Trial::open(tempfile::tempdir().unwrap().path()).is_none());
}

#[test]
fn a_half_done_rollback_is_not_confirmed() {
    assert!(Trial::open(card(Some("back\n")).path()).is_none());
    assert!(Trial::open(card(Some("back again\n")).path()).is_none());
}

#[test]
fn an_odd_trial_can_still_be_confirmed() {
    assert!(Trial::open(card(Some("")).path()).is_some());
}

#[test]
fn the_first_frame_alone_proves_nothing() {
    let d = card(Some("1\n"));
    let mut t = Trial::open(d.path()).unwrap();
    let start = Instant::now();
    assert!(!t.frame(start));
    assert!(!t.frame(start + after(3_000)));
    assert!(on_trial(d.path()));
}

#[test]
fn ten_seconds_of_frames_prove_it() {
    let mut t = Trial::open(card(Some("1\n")).path()).unwrap();
    let start = Instant::now();
    let proved = (0..=700).find(|i| t.frame(start + after(i * 16)));
    assert_eq!(proved, Some(625));
}

#[test]
fn a_freeze_starts_the_wait_again() {
    let mut t = Trial::open(card(Some("1\n")).path()).unwrap();
    let start = Instant::now();
    assert!(!t.frame(start));
    assert!(
        !t.frame(start + after(60_000)),
        "a frozen minute is no proof"
    );
    for ms in (61_000..70_000).step_by(1_000) {
        assert!(!t.frame(start + after(ms)));
    }
    assert!(t.frame(start + after(70_000)));
}

#[test]
fn confirming_ends_the_trial_and_keeps_the_copy() {
    let d = card(Some("2\n"));
    Trial::open(d.path()).unwrap().confirm();
    assert!(!on_trial(d.path()));
    assert!(d.path().join("System.prev/files/slot").is_file());
    assert!(Trial::open(d.path()).is_none());
}

#[test]
fn the_rejected_version_is_read_back() {
    let d = card(None);
    assert_eq!(rejected(d.path()), None);
    std::fs::write(d.path().join("Config/update-rejected"), "3.1.0\n").unwrap();
    assert_eq!(rejected(d.path()).as_deref(), Some("3.1.0"));
    std::fs::write(d.path().join("Config/update-rejected"), "junk").unwrap();
    assert_eq!(rejected(d.path()), None);
}

#[test]
fn a_confirmed_copy_makes_room_and_one_on_trial_stays() {
    let d = card(None);
    drop_copy(d.path());
    assert!(!d.path().join("System.prev").exists());
    let d = card(Some("1\n"));
    drop_copy(d.path());
    assert!(d.path().join("System.prev/files/slot").is_file());
}
